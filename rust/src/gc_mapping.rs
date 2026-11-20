//! gc_mapping.rs
//! Translates a `GcRawReport` into a platform-agnostic `GamepadState`.
//!
//! No platform-specific dependencies live here — all of those sit in `output/`.

use crate::hid_reader::GcRawReport;

// ── Button bit positions in HID report byte 1 ────────────────────────────────
// Edit these if diagnose_buttons.ps1 shows a different order for your unit.
// Measured on the Skilzz adapter 2026-11-20: the L/R clicks only set at the end
// of the analog travel (L with the high trigger nibble at 14-15, R with the low
// nibble at 15); Z comes on its own. Before that, Z and L_DIG were swapped.
pub mod gc_btn {
    pub const A:     u8 = 0;
    pub const B:     u8 = 1;
    pub const X:     u8 = 2;
    pub const Y:     u8 = 3;
    pub const L_DIG: u8 = 4;   // digital L click → LB (Left Shoulder)
    pub const R_DIG: u8 = 5;   // digital R click → Right Thumb click
    pub const Z:     u8 = 6;   // → mapped to RB (Right Shoulder)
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

/// D-pad bits in the adapter's D-pad byte, in the GameCube controller's own
/// order. Measured on the Skilzz adapter (2026-11-20, macOS): 0x00 at rest,
/// one bit per direction, two bits for a diagonal. It is not a hat switch:
/// reading 0x00 as "north" held D-pad Up for as long as the driver ran.
pub mod gc_dpad {
    pub const LEFT:  u8 = 0x01;
    pub const RIGHT: u8 = 0x02;
    pub const DOWN:  u8 = 0x04;
    pub const UP:    u8 = 0x08;
}

/// Convert the adapter's D-pad bits to a `btn::DPAD_*` bitmask.
fn dpad_bits(raw: u8) -> u16 {
    let mut bits = 0;
    if raw & gc_dpad::UP    != 0 { bits |= btn::DPAD_UP; }
    if raw & gc_dpad::DOWN  != 0 { bits |= btn::DPAD_DOWN; }
    if raw & gc_dpad::LEFT  != 0 { bits |= btn::DPAD_LEFT; }
    if raw & gc_dpad::RIGHT != 0 { bits |= btn::DPAD_RIGHT; }
    bits
}

/// Short D-pad label for logs: "U", "UR", "DL", … or "-" at rest.
pub fn dpad_label(raw: u8) -> String {
    let mut s = String::new();
    if raw & gc_dpad::UP    != 0 { s.push('U'); }
    if raw & gc_dpad::DOWN  != 0 { s.push('D'); }
    if raw & gc_dpad::LEFT  != 0 { s.push('L'); }
    if raw & gc_dpad::RIGHT != 0 { s.push('R'); }
    if s.is_empty() { s.push('-'); }
    s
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
/// | L analog    | lt (0–255, from 0–15)  |
/// | R analog    | rt (0–255, from 0–15)  |
/// | Left stick  | lx / ly               |
/// | C-stick     | rx / ry               |
/// | D-pad       | DPAD_UP/DOWN/LEFT/RIGHT|
pub fn map_gc_to_gamepad(gc: &GcRawReport) -> GamepadState {
    let bit = |b: u8| -> bool { (gc.buttons >> b) & 1 == 1 };

    let mut buttons = dpad_bits(gc.dpad);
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
        lt: gc.l_analog(),
        rt: gc.r_analog(),
    }
}

// ── Debug / test helper ───────────────────────────────────────────────────────
pub fn print_report(r: &GcRawReport) {
    print!(
        "RAW: {:02X} {:02X} {:02X} {:02X} {:02X} {:02X} {:02X} {:02X}  |  ",
        r.report_id, r.buttons, r.dpad,
        r.left_x, r.left_y, r.cstick_x, r.cstick_y, r.triggers
    );

    let bit = |b: u8| if (r.buttons >> b) & 1 == 1 { '1' } else { '0' };
    let dpad_str = dpad_label(r.dpad);

    println!(
        "A={} B={} X={} Y={} Z={} R={} L={} Start={}  Dpad={}  \
         LX={:3} LY={:3}  CX={:3} CY={:3}  LT={:3} RT={:3}",
        bit(gc_btn::A), bit(gc_btn::B), bit(gc_btn::X), bit(gc_btn::Y),
        bit(gc_btn::Z), bit(gc_btn::R_DIG), bit(gc_btn::L_DIG), bit(gc_btn::START),
        dpad_str,
        r.left_x, r.left_y, r.cstick_x, r.cstick_y, r.l_analog(), r.r_analog(),
    );
}

// ── Tests ────────────────────────────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid_reader::GcRawReport;

    // ── axis() tests ─────────────────────────────────────────────────────────

    #[test]
    fn axis_center() {
        // 0x80 (128) is centre → 0
        assert_eq!(axis(128, false), 0);
        assert_eq!(axis(128, true), 0);
    }

    #[test]
    fn axis_full_right() {
        // 0xFF (255) → (255-128)*258 = 127*258 = 32766
        assert_eq!(axis(255, false), 32766);
    }

    #[test]
    fn axis_full_left() {
        // 0x00 (0) → (0-128)*258 = -128*258 = -33024, clamped to -32768
        assert_eq!(axis(0, false), -32768);
    }

    #[test]
    fn axis_inverted_full_up() {
        // GC 0x00 = full-up; inverted: -(-128)*258 = +33024, clamped to +32767
        assert_eq!(axis(0, true), 32767);
    }

    #[test]
    fn axis_inverted_full_down() {
        // GC 0xFF = full-down; inverted: -(127)*258 = -32766
        assert_eq!(axis(255, true), -32766);
    }

    #[test]
    fn axis_near_center() {
        // 129 → (129-128)*258 = 258
        assert_eq!(axis(129, false), 258);
        // 127 → (127-128)*258 = -258
        assert_eq!(axis(127, false), -258);
    }

    #[test]
    fn axis_symmetry() {
        // Check near-centre symmetry: +1 and -1 from center should be ~equal magnitude
        let pos = axis(129, false);
        let neg = axis(127, false);
        assert_eq!(pos, -neg);
    }

    // ── dpad_bits() tests (values measured on the adapter) ────────────────────

    #[test]
    fn dpad_rest_is_no_direction() {
        assert_eq!(dpad_bits(0x00), 0);
    }

    #[test]
    fn dpad_single_directions() {
        assert_eq!(dpad_bits(0x08), btn::DPAD_UP);
        assert_eq!(dpad_bits(0x02), btn::DPAD_RIGHT);
        assert_eq!(dpad_bits(0x04), btn::DPAD_DOWN);
        assert_eq!(dpad_bits(0x01), btn::DPAD_LEFT);
    }

    #[test]
    fn dpad_diagonals() {
        assert_eq!(dpad_bits(0x0A), btn::DPAD_UP   | btn::DPAD_RIGHT);
        assert_eq!(dpad_bits(0x09), btn::DPAD_UP   | btn::DPAD_LEFT);
        assert_eq!(dpad_bits(0x06), btn::DPAD_DOWN | btn::DPAD_RIGHT);
        assert_eq!(dpad_bits(0x05), btn::DPAD_DOWN | btn::DPAD_LEFT);
    }

    #[test]
    fn dpad_high_nibble_ignored() {
        assert_eq!(dpad_bits(0xF0), 0);
        assert_eq!(dpad_bits(0xF8), btn::DPAD_UP);
    }

    #[test]
    fn dpad_labels() {
        assert_eq!(dpad_label(0x00), "-");
        assert_eq!(dpad_label(0x08), "U");
        assert_eq!(dpad_label(0x0A), "UR");
        assert_eq!(dpad_label(0x05), "DL");
    }

    // ── map_gc_to_gamepad() tests ────────────────────────────────────────────

    fn idle_report() -> GcRawReport {
        GcRawReport {
            report_id: 0x00,
            buttons: 0x00,
            dpad: 0x00, // released
            left_x: 0x80,
            left_y: 0x80,
            cstick_x: 0x80,
            cstick_y: 0x80,
            triggers: 0x00,
        }
    }

    #[test]
    fn mapping_idle() {
        let gs = map_gc_to_gamepad(&idle_report());
        assert_eq!(gs.buttons, 0);
        assert_eq!(gs.lx, 0);
        assert_eq!(gs.ly, 0);
        assert_eq!(gs.rx, 0);
        assert_eq!(gs.ry, 0);
        assert_eq!(gs.lt, 0);
        assert_eq!(gs.rt, 0);
    }

    #[test]
    fn mapping_a_button() {
        let mut r = idle_report();
        r.buttons = 1 << gc_btn::A;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::A, 0);
        // No other face buttons should be set
        assert_eq!(gs.buttons & btn::B, 0);
        assert_eq!(gs.buttons & btn::X, 0);
        assert_eq!(gs.buttons & btn::Y, 0);
    }

    #[test]
    fn mapping_b_button() {
        let mut r = idle_report();
        r.buttons = 1 << gc_btn::B;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::B, 0);
    }

    #[test]
    fn mapping_x_button() {
        let mut r = idle_report();
        r.buttons = 1 << gc_btn::X;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::X, 0);
    }

    #[test]
    fn mapping_y_button() {
        let mut r = idle_report();
        r.buttons = 1 << gc_btn::Y;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::Y, 0);
    }

    #[test]
    fn mapping_z_to_rb() {
        let mut r = idle_report();
        r.buttons = 1 << gc_btn::Z;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::RB, 0);
    }

    #[test]
    fn mapping_l_dig_to_lb() {
        let mut r = idle_report();
        r.buttons = 1 << gc_btn::L_DIG;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::LB, 0);
    }

    #[test]
    fn mapping_r_dig_to_rthumb() {
        let mut r = idle_report();
        r.buttons = 1 << gc_btn::R_DIG;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::RTHUMB, 0);
    }

    #[test]
    fn mapping_start() {
        let mut r = idle_report();
        r.buttons = 1 << gc_btn::START;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::START, 0);
    }

    #[test]
    fn mapping_all_buttons() {
        let mut r = idle_report();
        r.buttons = 0xFF; // all 8 bits
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::A, 0);
        assert_ne!(gs.buttons & btn::B, 0);
        assert_ne!(gs.buttons & btn::X, 0);
        assert_ne!(gs.buttons & btn::Y, 0);
        assert_ne!(gs.buttons & btn::RB, 0);
        assert_ne!(gs.buttons & btn::LB, 0);
        assert_ne!(gs.buttons & btn::RTHUMB, 0);
        assert_ne!(gs.buttons & btn::START, 0);
    }

    #[test]
    fn mapping_dpad_idle_holds_nothing() {
        let gs = map_gc_to_gamepad(&idle_report());
        let any_dpad = btn::DPAD_UP | btn::DPAD_DOWN | btn::DPAD_LEFT | btn::DPAD_RIGHT;
        assert_eq!(gs.buttons & any_dpad, 0);
    }

    #[test]
    fn mapping_dpad_up() {
        let mut r = idle_report();
        r.dpad = gc_dpad::UP;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::DPAD_UP, 0);
        assert_eq!(gs.buttons & btn::DPAD_DOWN, 0);
    }

    #[test]
    fn mapping_dpad_down() {
        let mut r = idle_report();
        r.dpad = gc_dpad::DOWN;
        let gs = map_gc_to_gamepad(&r);
        assert_ne!(gs.buttons & btn::DPAD_DOWN, 0);
        assert_eq!(gs.buttons & btn::DPAD_UP, 0);
    }

    #[test]
    fn mapping_stick_full_right() {
        let mut r = idle_report();
        r.left_x = 0xFF;
        let gs = map_gc_to_gamepad(&r);
        assert!(gs.lx > 32000, "lx should be near max: {}", gs.lx);
    }

    #[test]
    fn mapping_stick_full_left() {
        let mut r = idle_report();
        r.left_x = 0x00;
        let gs = map_gc_to_gamepad(&r);
        assert!(gs.lx < -32000, "lx should be near min: {}", gs.lx);
    }

    #[test]
    fn mapping_y_axis_inverted() {
        let mut r = idle_report();
        r.left_y = 0x00; // GC: full up → positive in GamepadState
        let gs = map_gc_to_gamepad(&r);
        assert!(gs.ly > 0, "ly should be positive for GC up (0x00): {}", gs.ly);

        r.left_y = 0xFF; // GC: full down → negative in GamepadState
        let gs = map_gc_to_gamepad(&r);
        assert!(gs.ly < 0, "ly should be negative for GC down (0xFF): {}", gs.ly);
    }

    #[test]
    fn mapping_cstick() {
        let mut r = idle_report();
        r.cstick_x = 0xFF;
        r.cstick_y = 0x00; // up
        let gs = map_gc_to_gamepad(&r);
        assert!(gs.rx > 32000);
        assert!(gs.ry > 0, "ry should be positive for C-stick up: {}", gs.ry);
    }

    #[test]
    fn mapping_l_trigger_is_high_nibble() {
        let mut r = idle_report();
        r.triggers = 0xD0; // L at 13 of 15
        let gs = map_gc_to_gamepad(&r);
        assert_eq!(gs.lt, 221);
        assert_eq!(gs.rt, 0);
    }

    #[test]
    fn mapping_r_trigger_is_low_nibble() {
        let mut r = idle_report();
        r.triggers = 0x06; // R at 6 of 15: used to leak into lt as 6
        let gs = map_gc_to_gamepad(&r);
        assert_eq!(gs.lt, 0);
        assert_eq!(gs.rt, 102);
    }

    #[test]
    fn mapping_both_triggers_full() {
        let mut r = idle_report();
        r.triggers = 0xFF;
        let gs = map_gc_to_gamepad(&r);
        assert_eq!((gs.lt, gs.rt), (255, 255));
    }

    #[test]
    fn button_bits_as_measured() {
        assert_eq!(gc_btn::L_DIG, 4);
        assert_eq!(gc_btn::R_DIG, 5);
        assert_eq!(gc_btn::Z, 6);
    }

    // ── btn:: constants sanity checks ────────────────────────────────────────

    #[test]
    fn btn_constants_match_xinput() {
        // XInput standard bit positions
        assert_eq!(btn::DPAD_UP, 0x0001);
        assert_eq!(btn::DPAD_DOWN, 0x0002);
        assert_eq!(btn::DPAD_LEFT, 0x0004);
        assert_eq!(btn::DPAD_RIGHT, 0x0008);
        assert_eq!(btn::START, 0x0010);
        assert_eq!(btn::BACK, 0x0020);
        assert_eq!(btn::LTHUMB, 0x0040);
        assert_eq!(btn::RTHUMB, 0x0080);
        assert_eq!(btn::LB, 0x0100);
        assert_eq!(btn::RB, 0x0200);
        assert_eq!(btn::A, 0x1000);
        assert_eq!(btn::B, 0x2000);
        assert_eq!(btn::X, 0x4000);
        assert_eq!(btn::Y, 0x8000);
    }

    #[test]
    fn btn_no_overlap() {
        // Verify no two button constants share bits
        let all = [
            btn::DPAD_UP, btn::DPAD_DOWN, btn::DPAD_LEFT, btn::DPAD_RIGHT,
            btn::START, btn::BACK, btn::LTHUMB, btn::RTHUMB,
            btn::LB, btn::RB, btn::A, btn::B, btn::X, btn::Y,
        ];
        for i in 0..all.len() {
            for j in (i + 1)..all.len() {
                assert_eq!(
                    all[i] & all[j], 0,
                    "btn constants overlap: 0x{:04X} & 0x{:04X}",
                    all[i], all[j]
                );
            }
        }
    }

    // ── gc_btn:: constants sanity checks ─────────────────────────────────────

    #[test]
    fn gc_btn_fit_in_byte() {
        assert!(gc_btn::A < 8);
        assert!(gc_btn::B < 8);
        assert!(gc_btn::X < 8);
        assert!(gc_btn::Y < 8);
        assert!(gc_btn::Z < 8);
        assert!(gc_btn::R_DIG < 8);
        assert!(gc_btn::L_DIG < 8);
        assert!(gc_btn::START < 8);
    }

    #[test]
    fn gc_btn_all_unique() {
        let bits = [
            gc_btn::A, gc_btn::B, gc_btn::X, gc_btn::Y,
            gc_btn::Z, gc_btn::R_DIG, gc_btn::L_DIG, gc_btn::START,
        ];
        let mut seen = 0u8;
        for &b in &bits {
            let mask = 1u8 << b;
            assert_eq!(seen & mask, 0, "gc_btn bit {} used twice", b);
            seen |= mask;
        }
        // All 8 bits should be used
        assert_eq!(seen, 0xFF, "not all 8 button bits are assigned");
    }

    // ── GamepadState tests ───────────────────────────────────────────────────

    #[test]
    fn gamepad_state_default() {
        let gs = GamepadState::default();
        assert_eq!(gs.buttons, 0);
        assert_eq!(gs.lx, 0);
        assert_eq!(gs.ly, 0);
        assert_eq!(gs.rx, 0);
        assert_eq!(gs.ry, 0);
        assert_eq!(gs.lt, 0);
        assert_eq!(gs.rt, 0);
    }

    #[test]
    fn gamepad_state_copy() {
        let mut gs = GamepadState::default();
        gs.buttons = 0xFFFF;
        gs.lx = -10000;
        let copy = gs;
        assert_eq!(copy.buttons, gs.buttons);
        assert_eq!(copy.lx, gs.lx);
    }
}
