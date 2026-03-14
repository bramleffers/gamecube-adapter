//! gc_mapping.rs
//! Translates a `GcRawReport` into a platform-agnostic `GamepadState`.
//!
//! No platform-specific dependencies live here — all of those sit in `output/`.

use crate::hid_reader::GcRawReport;

// ── Button bit positions in HID report byte 1 ────────────────────────────────
// Edit these if diagnose_buttons.ps1 shows a different order for your unit.
pub mod gc_btn {
    pub const A:     u8 = 0;
    pub const B:     u8 = 1;
    pub const X:     u8 = 2;
    pub const Y:     u8 = 3;
    pub const Z:     u8 = 4;   // → mapped to RB (Right Shoulder)
    pub const R_DIG: u8 = 5;   // digital R trigger → Right Thumb click
    pub const L_DIG: u8 = 6;   // digital L trigger → LB (Left Shoulder)
    pub const START: u8 = 7;
}

// ── Generic button bitmask constants (XInput-compatible bit layout) ───────────
// These match XINPUT_GAMEPAD_* values exactly, making the Windows conversion
// a no-op cast.  Linux/macOS output modules decode these flags individually.
#[allow(dead_code)]
pub mod btn {
    pub const DPAD_UP:    u16 = 0x0001;
    pub const DPAD_DOWN:  u16 = 0x0002;
    pub const DPAD_LEFT:  u16 = 0x0004;
    pub const DPAD_RIGHT: u16 = 0x0008;
    pub const START:      u16 = 0x0010;
    pub const BACK:       u16 = 0x0020;
    pub const LTHUMB:     u16 = 0x0040;
    pub const RTHUMB:     u16 = 0x0080;
    pub const LB:         u16 = 0x0100;
    pub const RB:         u16 = 0x0200;
    // 0x0400 / 0x0800 reserved in XInput
    pub const A:          u16 = 0x1000;
    pub const B:          u16 = 0x2000;
    pub const X:          u16 = 0x4000;
    pub const Y:          u16 = 0x8000;
}

// ── Platform-agnostic gamepad state ──────────────────────────────────────────
/// Ready-to-send gamepad state produced by `map_gc_to_gamepad`.
/// Each output backend (ViGEm / uinput / IOKit) consumes this type.
#[derive(Default, Clone, Copy, Debug)]
pub struct GamepadState {
    /// Button bitmask — use `btn::*` constants to decode.
    pub buttons: u16,
    /// Left  stick X: −32768 (left)  .. +32767 (right)
    pub lx: i16,
    /// Left  stick Y: −32768 (down)  .. +32767 (up)
    pub ly: i16,
    /// Right stick X (C-stick)
    pub rx: i16,
    /// Right stick Y (C-stick)
    pub ry: i16,
    /// Left  trigger: 0 = off, 255 = fully pressed
    pub lt: u8,
    /// Right trigger: 0 = off, 255 = fully pressed
    pub rt: u8,
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Convert a raw GC axis byte (0x00–0xFF, centre = 0x80) to an XInput i16.
/// Pass `invert = true` for Y axes (GC 0x00 = full-up → XInput +32767).
fn axis(raw: u8, invert: bool) -> i16 {
    let v = raw as i32 - 128;
    let v = if invert { -v } else { v };
    (v * 258).clamp(-32768, 32767) as i16
}

/// Convert a GC hat-switch nibble to a `btn::DPAD_*` bitmask.
fn hat_bits(hat: u8) -> u16 {
    match hat & 0x0F {
        0 => btn::DPAD_UP,
        1 => btn::DPAD_UP    | btn::DPAD_RIGHT,
        2 => btn::DPAD_RIGHT,
        3 => btn::DPAD_DOWN  | btn::DPAD_RIGHT,
        4 => btn::DPAD_DOWN,
        5 => btn::DPAD_DOWN  | btn::DPAD_LEFT,
        6 => btn::DPAD_LEFT,
        7 => btn::DPAD_UP    | btn::DPAD_LEFT,
        _ => 0, // neutral
    }
}

// ── Main mapping ──────────────────────────────────────────────────────────────
/// GameCube → generic XInput-compatible mapping:
///
/// | GC button   | Generic btn:: constant |
/// |-------------|------------------------|
/// | A           | btn::A                 |
/// | B           | btn::B                 |
/// | X           | btn::X                 |
/// | Y           | btn::Y                 |
/// | Z           | btn::RB                |
/// | L (digital) | btn::LB                |
/// | R (digital) | btn::RTHUMB            |
/// | Start       | btn::START             |
/// | L analog    | lt (0–255)             |
/// | Left stick  | lx / ly               |
/// | C-stick     | rx / ry               |
/// | D-pad       | DPAD_UP/DOWN/LEFT/RIGHT|
pub fn map_gc_to_gamepad(gc: &GcRawReport) -> GamepadState {
    let bit = |b: u8| -> bool { (gc.buttons >> b) & 1 == 1 };

    let mut buttons = hat_bits(gc.dpad & 0x0F);
    if bit(gc_btn::A)     { buttons |= btn::A; }
    if bit(gc_btn::B)     { buttons |= btn::B; }
    if bit(gc_btn::X)     { buttons |= btn::X; }
    if bit(gc_btn::Y)     { buttons |= btn::Y; }
    if bit(gc_btn::Z)     { buttons |= btn::RB; }
    if bit(gc_btn::L_DIG) { buttons |= btn::LB; }
    if bit(gc_btn::R_DIG) { buttons |= btn::RTHUMB; }
    if bit(gc_btn::START) { buttons |= btn::START; }

    GamepadState {
        buttons,
        lx: axis(gc.left_x,   false),
        ly: axis(gc.left_y,   true),
        rx: axis(gc.cstick_x, false),
        ry: axis(gc.cstick_y, true),
        lt: gc.l_trigger,
        rt: 0, // adapter exposes only one analog trigger channel
    }
}

// ── Debug / test helper ───────────────────────────────────────────────────────
pub fn print_report(r: &GcRawReport) {
    print!(
        "RAW: {:02X} {:02X} {:02X} {:02X} {:02X} {:02X} {:02X} {:02X}  |  ",
        r.report_id, r.buttons, r.dpad,
        r.left_x, r.left_y, r.cstick_x, r.cstick_y, r.l_trigger
    );

    let bit = |b: u8| if (r.buttons >> b) & 1 == 1 { '1' } else { '0' };
    let hat_names = ["N","NE","E","SE","S","SW","W","NW","---"];
    let hat_str   = hat_names.get((r.dpad & 0x0F) as usize).unwrap_or(&"---");

    println!(
        "A={} B={} X={} Y={} Z={} R={} L={} Start={}  Dpad={}  \
         LX={:3} LY={:3}  CX={:3} CY={:3}  LT={:3}",
        bit(gc_btn::A), bit(gc_btn::B), bit(gc_btn::X), bit(gc_btn::Y),
        bit(gc_btn::Z), bit(gc_btn::R_DIG), bit(gc_btn::L_DIG), bit(gc_btn::START),
        hat_str,
        r.left_x, r.left_y, r.cstick_x, r.cstick_y, r.l_trigger,
    );
}
