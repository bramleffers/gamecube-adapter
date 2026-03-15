//! output/macos.rs
//! Virtual gamepad via macOS IOKit `IOHIDUserDevice`.
//!
//! Creates a user-space HID gamepad that appears as a standard controller
//! to SDL2, Steam, and most macOS games.  No kernel extension required.
//!
//! # Requirements
//! - macOS 10.9+ (IOHIDUserDevice is user-space, available since 10.6)
//! - May require Input Monitoring permission on macOS 13+
//!   (System Settings → Privacy & Security → Input Monitoring → add Terminal)
//!
//! # HID report layout (13 bytes, no report ID)
//!
//! | Bytes  | Field          | Format                              |
//! |--------|----------------|-------------------------------------|
//! | 0–1    | Buttons        | 16-bit LE bitmask (see below)       |
//! | 2      | Hat switch     | Low nibble: 0–7 direction, F=center |
//! | 3–4    | Left stick X   | i16 LE  (−32768 … +32767)           |
//! | 5–6    | Left stick Y   | i16 LE  (positive = down, HID spec) |
//! | 7–8    | Right stick X  | i16 LE                              |
//! | 9–10   | Right stick Y  | i16 LE  (positive = down)           |
//! | 11     | Left trigger   | u8  (0–255)                         |
//! | 12     | Right trigger  | u8  (0–255)                         |
//!
//! Button bits (standard gamepad order):
//!   0=A  1=B  2=X  3=Y  4=LB  5=RB  6=Back  7=Start  8=LThumb  9=RThumb

use std::os::raw::c_void;
use std::ptr;

use super::GamepadOutput;
use crate::gc_mapping::{btn, GamepadState};

// ── Core Foundation / IOKit raw FFI ──────────────────────────────────────────
// Minimal bindings — no crate dependencies needed on macOS.

type CFAllocatorRef = *const c_void;
type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFDataRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFMutableDictionaryRef = *mut c_void;
type CFNumberRef = *const c_void;
type CFIndex = isize;
type IOReturn = i32;
type IOHIDUserDeviceRef = *mut c_void;

const K_CF_ALLOCATOR_DEFAULT: CFAllocatorRef = ptr::null();
const K_IO_RETURN_SUCCESS: IOReturn = 0;
const K_CF_NUMBER_INT32_TYPE: CFIndex = 3; // kCFNumberSInt32Type
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;

    fn CFDictionaryCreateMutable(
        allocator: CFAllocatorRef,
        capacity: CFIndex,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFMutableDictionaryRef;

    fn CFDictionarySetValue(
        dict: CFMutableDictionaryRef,
        key: CFTypeRef,
        value: CFTypeRef,
    );

    fn CFDataCreate(
        allocator: CFAllocatorRef,
        bytes: *const u8,
        length: CFIndex,
    ) -> CFDataRef;

    fn CFStringCreateWithCString(
        allocator: CFAllocatorRef,
        c_str: *const u8,
        encoding: u32,
    ) -> CFStringRef;

    fn CFNumberCreate(
        allocator: CFAllocatorRef,
        the_type: CFIndex,
        value_ptr: *const c_void,
    ) -> CFNumberRef;

    fn CFRelease(cf: CFTypeRef);
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOHIDUserDeviceCreate(
        allocator: CFAllocatorRef,
        properties: CFDictionaryRef,
    ) -> IOHIDUserDeviceRef;

    fn IOHIDUserDeviceHandleReport(
        device: IOHIDUserDeviceRef,
        report: *const u8,
        report_length: CFIndex,
    ) -> IOReturn;
}

// ── HID Report Descriptor ────────────────────────────────────────────────────
// Standard gamepad: 16 buttons + hat switch + 2 sticks (i16) + 2 triggers (u8)

#[rustfmt::skip]
const HID_DESCRIPTOR: &[u8] = &[
    0x05, 0x01,        // Usage Page (Generic Desktop)
    0x09, 0x05,        // Usage (Game Pad)
    0xA1, 0x01,        // Collection (Application)

    // ── 16 buttons ──────────────────────────────────────────────────────
    0x05, 0x09,        //   Usage Page (Button)
    0x19, 0x01,        //   Usage Minimum (Button 1)
    0x29, 0x10,        //   Usage Maximum (Button 16)
    0x15, 0x00,        //   Logical Minimum (0)
    0x25, 0x01,        //   Logical Maximum (1)
    0x95, 0x10,        //   Report Count (16)
    0x75, 0x01,        //   Report Size (1)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)

    // ── Hat switch (D-pad) ──────────────────────────────────────────────
    0x05, 0x01,        //   Usage Page (Generic Desktop)
    0x09, 0x39,        //   Usage (Hat switch)
    0x15, 0x00,        //   Logical Minimum (0)
    0x25, 0x07,        //   Logical Maximum (7)
    0x35, 0x00,        //   Physical Minimum (0)
    0x46, 0x3B, 0x01,  //   Physical Maximum (315)
    0x65, 0x14,        //   Unit (Degrees)
    0x75, 0x04,        //   Report Size (4)
    0x95, 0x01,        //   Report Count (1)
    0x81, 0x42,        //   Input (Data, Variable, Absolute, Null State)

    // ── 4-bit padding (byte-align after hat) ────────────────────────────
    0x75, 0x04,        //   Report Size (4)
    0x95, 0x01,        //   Report Count (1)
    0x81, 0x01,        //   Input (Constant)

    // ── Left stick X, Y ─────────────────────────────────────────────────
    0x05, 0x01,        //   Usage Page (Generic Desktop)
    0x09, 0x30,        //   Usage (X)
    0x09, 0x31,        //   Usage (Y)
    0x16, 0x00, 0x80,  //   Logical Minimum (−32768)
    0x26, 0xFF, 0x7F,  //   Logical Maximum (+32767)
    0x75, 0x10,        //   Report Size (16)
    0x95, 0x02,        //   Report Count (2)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)

    // ── Right stick Rx, Ry ──────────────────────────────────────────────
    0x09, 0x33,        //   Usage (Rx)
    0x09, 0x34,        //   Usage (Ry)
    0x16, 0x00, 0x80,  //   Logical Minimum (−32768)
    0x26, 0xFF, 0x7F,  //   Logical Maximum (+32767)
    0x75, 0x10,        //   Report Size (16)
    0x95, 0x02,        //   Report Count (2)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)

    // ── Triggers Z, Rz ─────────────────────────────────────────────────
    0x09, 0x32,        //   Usage (Z)   — left trigger
    0x09, 0x35,        //   Usage (Rz)  — right trigger
    0x15, 0x00,        //   Logical Minimum (0)
    0x26, 0xFF, 0x00,  //   Logical Maximum (255)
    0x75, 0x08,        //   Report Size (8)
    0x95, 0x02,        //   Report Count (2)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)

    0xC0,              // End Collection
];

const REPORT_SIZE: usize = 13;

// ── Public output backend ────────────────────────────────────────────────────

pub struct MacosOutput {
    device: IOHIDUserDeviceRef,
}

// Safety: IOHIDUserDeviceHandleReport is documented as thread-safe.
unsafe impl Send for MacosOutput {}

impl MacosOutput {
    pub fn new() -> Result<Self, String> {
        let device = unsafe { create_virtual_gamepad()? };
        Ok(Self { device })
    }
}

impl Drop for MacosOutput {
    fn drop(&mut self) {
        if !self.device.is_null() {
            unsafe { CFRelease(self.device as CFTypeRef) };
        }
    }
}

impl GamepadOutput for MacosOutput {
    fn update(&mut self, state: &GamepadState) -> Result<(), String> {
        let report = build_report(state);
        let ret = unsafe {
            IOHIDUserDeviceHandleReport(
                self.device,
                report.as_ptr(),
                REPORT_SIZE as CFIndex,
            )
        };
        if ret != K_IO_RETURN_SUCCESS {
            Err(format!("IOHIDUserDeviceHandleReport: IOReturn 0x{ret:08X}"))
        } else {
            Ok(())
        }
    }
}

// ── Device creation ──────────────────────────────────────────────────────────

unsafe fn create_virtual_gamepad() -> Result<IOHIDUserDeviceRef, String> {
    // Build the device properties dictionary
    let props = CFDictionaryCreateMutable(
        K_CF_ALLOCATOR_DEFAULT,
        0,
        &kCFTypeDictionaryKeyCallBacks as *const _ as *const c_void,
        &kCFTypeDictionaryValueCallBacks as *const _ as *const c_void,
    );
    if props.is_null() {
        return Err("macOS: CFDictionaryCreateMutable returned null".into());
    }

    // HID report descriptor (required)
    dict_set_data(props, b"ReportDescriptor\0", HID_DESCRIPTOR);

    // Device metadata (helps SDL2 / Game Controller framework identify us)
    dict_set_i32(props, b"VendorID\0", 0x0B43);    // Skilzz vendor ID
    dict_set_i32(props, b"ProductID\0", 0x5047);    // 0x5047 = "GP" (virtual GamePad)
    dict_set_str(props, b"Product\0", b"Skilzz GameCube Controller\0");
    dict_set_str(props, b"Transport\0", b"USB\0");

    // Create the virtual HID device
    let device = IOHIDUserDeviceCreate(K_CF_ALLOCATOR_DEFAULT, props as CFDictionaryRef);
    CFRelease(props as CFTypeRef);

    if device.is_null() {
        return Err(
            "macOS: IOHIDUserDeviceCreate failed.\n\
             \n\
             Possible causes:\n\
             → Input Monitoring permission not granted\n\
               (System Settings → Privacy & Security → Input Monitoring → add Terminal)\n\
             → Running in a sandboxed environment\n\
             \n\
             The GUI visualizer (--gui) and test mode (--test) still work without this.\n\
             For game input without virtual gamepad, try:\n\
             → AntiMicroX  https://github.com/AntiMicroX/antimicrox\n\
             → Controlly   https://controlly.app"
                .into(),
        );
    }

    Ok(device)
}

// ── Report builder ───────────────────────────────────────────────────────────

fn build_report(s: &GamepadState) -> [u8; REPORT_SIZE] {
    let mut r = [0u8; REPORT_SIZE];

    // Bytes 0–1: remapped button bitmask (standard gamepad order, LE)
    let btns = remap_buttons(s.buttons);
    r[0] = (btns & 0xFF) as u8;
    r[1] = ((btns >> 8) & 0xFF) as u8;

    // Byte 2: hat switch (low nibble) — D-pad directions → 0..7, neutral → 0xF
    r[2] = dpad_to_hat(s.buttons);

    // Bytes 3–4: left stick X (i16 LE)
    let [lx0, lx1] = s.lx.to_le_bytes();
    r[3] = lx0;
    r[4] = lx1;

    // Bytes 5–6: left stick Y (i16 LE, negated — HID Y-positive = down)
    let ly_neg = -(s.ly as i32).clamp(-32767, 32767) as i16;
    let [ly0, ly1] = ly_neg.to_le_bytes();
    r[5] = ly0;
    r[6] = ly1;

    // Bytes 7–8: right stick X
    let [rx0, rx1] = s.rx.to_le_bytes();
    r[7] = rx0;
    r[8] = rx1;

    // Bytes 9–10: right stick Y (negated)
    let ry_neg = -(s.ry as i32).clamp(-32767, 32767) as i16;
    let [ry0, ry1] = ry_neg.to_le_bytes();
    r[9] = ry0;
    r[10] = ry1;

    // Bytes 11–12: triggers
    r[11] = s.lt;
    r[12] = s.rt;

    r
}

/// Remap XInput button bitmask → standard HID gamepad button order.
/// D-pad bits are stripped (handled by the hat switch).
fn remap_buttons(xb: u16) -> u16 {
    let mut hid: u16 = 0;
    if xb & btn::A      != 0 { hid |= 1 << 0; }  // Button 1  — A (south)
    if xb & btn::B      != 0 { hid |= 1 << 1; }  // Button 2  — B (east)
    if xb & btn::X      != 0 { hid |= 1 << 2; }  // Button 3  — X (west)
    if xb & btn::Y      != 0 { hid |= 1 << 3; }  // Button 4  — Y (north)
    if xb & btn::LB     != 0 { hid |= 1 << 4; }  // Button 5  — Left bumper
    if xb & btn::RB     != 0 { hid |= 1 << 5; }  // Button 6  — Right bumper
    if xb & btn::BACK   != 0 { hid |= 1 << 6; }  // Button 7  — Back / Select
    if xb & btn::START  != 0 { hid |= 1 << 7; }  // Button 8  — Start
    if xb & btn::LTHUMB != 0 { hid |= 1 << 8; }  // Button 9  — Left stick click
    if xb & btn::RTHUMB != 0 { hid |= 1 << 9; }  // Button 10 — Right stick click
    hid
}

/// Convert XInput D-pad button bits → HID hat switch value.
fn dpad_to_hat(xb: u16) -> u8 {
    let u = xb & btn::DPAD_UP    != 0;
    let d = xb & btn::DPAD_DOWN  != 0;
    let l = xb & btn::DPAD_LEFT  != 0;
    let r = xb & btn::DPAD_RIGHT != 0;
    match (u, r, d, l) {
        (true,  false, false, false) => 0, // N
        (true,  true,  false, false) => 1, // NE
        (false, true,  false, false) => 2, // E
        (false, true,  true,  false) => 3, // SE
        (false, false, true,  false) => 4, // S
        (false, false, true,  true)  => 5, // SW
        (false, false, false, true)  => 6, // W
        (true,  false, false, true)  => 7, // NW
        _ => 0x0F, // neutral (outside logical max → null state)
    }
}

// ── Core Foundation helpers ──────────────────────────────────────────────────

/// Set a CFData value on a mutable dictionary.
unsafe fn dict_set_data(dict: CFMutableDictionaryRef, key: &[u8], bytes: &[u8]) {
    let k = cfstr(key);
    let v = CFDataCreate(K_CF_ALLOCATOR_DEFAULT, bytes.as_ptr(), bytes.len() as CFIndex);
    CFDictionarySetValue(dict, k as CFTypeRef, v as CFTypeRef);
    CFRelease(k as CFTypeRef);
    CFRelease(v as CFTypeRef);
}

/// Set a CFNumber (i32) value on a mutable dictionary.
unsafe fn dict_set_i32(dict: CFMutableDictionaryRef, key: &[u8], val: i32) {
    let k = cfstr(key);
    let v = CFNumberCreate(
        K_CF_ALLOCATOR_DEFAULT,
        K_CF_NUMBER_INT32_TYPE,
        &val as *const i32 as *const c_void,
    );
    CFDictionarySetValue(dict, k as CFTypeRef, v as CFTypeRef);
    CFRelease(k as CFTypeRef);
    CFRelease(v as CFTypeRef);
}

/// Set a CFString value on a mutable dictionary.
unsafe fn dict_set_str(dict: CFMutableDictionaryRef, key: &[u8], val: &[u8]) {
    let k = cfstr(key);
    let v = cfstr(val);
    CFDictionarySetValue(dict, k as CFTypeRef, v as CFTypeRef);
    CFRelease(k as CFTypeRef);
    CFRelease(v as CFTypeRef);
}

/// Create a CFString from a NUL-terminated byte slice.
unsafe fn cfstr(s: &[u8]) -> CFStringRef {
    CFStringCreateWithCString(K_CF_ALLOCATOR_DEFAULT, s.as_ptr(), K_CF_STRING_ENCODING_UTF8)
}

// ── Tests ────────────────────────────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;

    // ── remap_buttons tests ──────────────────────────────────────────────────

    #[test]
    fn remap_no_buttons() {
        assert_eq!(remap_buttons(0), 0);
    }

    #[test]
    fn remap_a_button() {
        assert_eq!(remap_buttons(btn::A), 1 << 0);
    }

    #[test]
    fn remap_b_button() {
        assert_eq!(remap_buttons(btn::B), 1 << 1);
    }

    #[test]
    fn remap_x_button() {
        assert_eq!(remap_buttons(btn::X), 1 << 2);
    }

    #[test]
    fn remap_y_button() {
        assert_eq!(remap_buttons(btn::Y), 1 << 3);
    }

    #[test]
    fn remap_lb() {
        assert_eq!(remap_buttons(btn::LB), 1 << 4);
    }

    #[test]
    fn remap_rb() {
        assert_eq!(remap_buttons(btn::RB), 1 << 5);
    }

    #[test]
    fn remap_back() {
        assert_eq!(remap_buttons(btn::BACK), 1 << 6);
    }

    #[test]
    fn remap_start() {
        assert_eq!(remap_buttons(btn::START), 1 << 7);
    }

    #[test]
    fn remap_lthumb() {
        assert_eq!(remap_buttons(btn::LTHUMB), 1 << 8);
    }

    #[test]
    fn remap_rthumb() {
        assert_eq!(remap_buttons(btn::RTHUMB), 1 << 9);
    }

    #[test]
    fn remap_all_buttons() {
        let all_xinput = btn::A | btn::B | btn::X | btn::Y
            | btn::LB | btn::RB | btn::BACK | btn::START
            | btn::LTHUMB | btn::RTHUMB;
        let remapped = remap_buttons(all_xinput);
        // All 10 HID buttons should be set
        assert_eq!(remapped, 0x03FF);
    }

    #[test]
    fn remap_strips_dpad() {
        // D-pad bits should NOT appear in remapped output
        let dpad = btn::DPAD_UP | btn::DPAD_DOWN | btn::DPAD_LEFT | btn::DPAD_RIGHT;
        assert_eq!(remap_buttons(dpad), 0);
    }

    // ── dpad_to_hat tests ────────────────────────────────────────────────────

    #[test]
    fn dpad_neutral() {
        assert_eq!(dpad_to_hat(0), 0x0F);
    }

    #[test]
    fn dpad_north() {
        assert_eq!(dpad_to_hat(btn::DPAD_UP), 0);
    }

    #[test]
    fn dpad_northeast() {
        assert_eq!(dpad_to_hat(btn::DPAD_UP | btn::DPAD_RIGHT), 1);
    }

    #[test]
    fn dpad_east() {
        assert_eq!(dpad_to_hat(btn::DPAD_RIGHT), 2);
    }

    #[test]
    fn dpad_southeast() {
        assert_eq!(dpad_to_hat(btn::DPAD_DOWN | btn::DPAD_RIGHT), 3);
    }

    #[test]
    fn dpad_south() {
        assert_eq!(dpad_to_hat(btn::DPAD_DOWN), 4);
    }

    #[test]
    fn dpad_southwest() {
        assert_eq!(dpad_to_hat(btn::DPAD_DOWN | btn::DPAD_LEFT), 5);
    }

    #[test]
    fn dpad_west() {
        assert_eq!(dpad_to_hat(btn::DPAD_LEFT), 6);
    }

    #[test]
    fn dpad_northwest() {
        assert_eq!(dpad_to_hat(btn::DPAD_UP | btn::DPAD_LEFT), 7);
    }

    #[test]
    fn dpad_conflicting_is_neutral() {
        // Up + Down simultaneously → neutral
        assert_eq!(dpad_to_hat(btn::DPAD_UP | btn::DPAD_DOWN), 0x0F);
        // All four → neutral
        assert_eq!(
            dpad_to_hat(btn::DPAD_UP | btn::DPAD_DOWN | btn::DPAD_LEFT | btn::DPAD_RIGHT),
            0x0F
        );
    }

    // ── build_report tests ───────────────────────────────────────────────────

    #[test]
    fn report_size() {
        let gs = GamepadState::default();
        let r = build_report(&gs);
        assert_eq!(r.len(), REPORT_SIZE);
        assert_eq!(r.len(), 13);
    }

    #[test]
    fn report_idle() {
        let gs = GamepadState::default();
        let r = build_report(&gs);
        // All zeros except hat should be neutral (0x0F)
        assert_eq!(r[0], 0); // buttons low
        assert_eq!(r[1], 0); // buttons high
        assert_eq!(r[2], 0x0F); // hat neutral
        assert_eq!(r[3], 0); // lx low
        assert_eq!(r[4], 0); // lx high
        assert_eq!(r[5], 0); // ly low
        assert_eq!(r[6], 0); // ly high
        assert_eq!(r[7], 0); // rx low
        assert_eq!(r[8], 0); // rx high
        assert_eq!(r[9], 0); // ry low
        assert_eq!(r[10], 0); // ry high
        assert_eq!(r[11], 0); // lt
        assert_eq!(r[12], 0); // rt
    }

    #[test]
    fn report_a_button() {
        let gs = GamepadState { buttons: btn::A, ..Default::default() };
        let r = build_report(&gs);
        assert_eq!(r[0] & 1, 1); // HID button 1 (bit 0)
    }

    #[test]
    fn report_sticks_le() {
        let gs = GamepadState {
            lx: 0x1234_u16 as i16,
            ly: 0,
            rx: -1,
            ..Default::default()
        };
        let r = build_report(&gs);
        // lx = 0x1234 → LE bytes: 0x34, 0x12
        assert_eq!(r[3], 0x34);
        assert_eq!(r[4], 0x12);
        // rx = -1 → 0xFFFF LE → 0xFF, 0xFF
        assert_eq!(r[7], 0xFF);
        assert_eq!(r[8], 0xFF);
    }

    #[test]
    fn report_y_negated() {
        let gs = GamepadState { ly: 100, ..Default::default() };
        let r = build_report(&gs);
        // ly=100 → negated = -100 → i16 LE
        let ly_out = i16::from_le_bytes([r[5], r[6]]);
        assert_eq!(ly_out, -100);
    }

    #[test]
    fn report_triggers() {
        let gs = GamepadState { lt: 200, rt: 50, ..Default::default() };
        let r = build_report(&gs);
        assert_eq!(r[11], 200);
        assert_eq!(r[12], 50);
    }

    #[test]
    fn report_dpad_south() {
        let gs = GamepadState { buttons: btn::DPAD_DOWN, ..Default::default() };
        let r = build_report(&gs);
        assert_eq!(r[2], 4); // hat = S
    }

    // ── HID descriptor sanity check ──────────────────────────────────────────

    #[test]
    fn hid_descriptor_not_empty() {
        assert!(HID_DESCRIPTOR.len() > 50);
    }

    #[test]
    fn hid_descriptor_starts_with_usage_page() {
        assert_eq!(HID_DESCRIPTOR[0], 0x05); // Usage Page
        assert_eq!(HID_DESCRIPTOR[1], 0x01); // Generic Desktop
    }

    #[test]
    fn hid_descriptor_ends_with_end_collection() {
        assert_eq!(*HID_DESCRIPTOR.last().unwrap(), 0xC0); // End Collection
    }
}
