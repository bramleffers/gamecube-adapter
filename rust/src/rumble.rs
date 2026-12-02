//! rumble.rs
//! Rumble (force feedback) for the Skilzz GameCube USB adapter.
//!
//! ## Protocol (measured on a real VID_0B43/PID_0005 unit)
//!
//! The adapter accepts a 5-byte HID **output** report: report ID `0x00` + 4 data bytes.
//! Only **bit 0 of byte 3** drives the motor:
//!
//! | Report                | Motor |
//! |-----------------------|-------|
//! | `00 00 00 01 00`      | on    |
//! | `00 00 00 FF 00`      | on    |
//! | `00 00 00 80 00`      | off (bit 0 clear) |
//! | `00 00 00 00 FF`      | off (byte 4 unused) |
//! | `00 00 00 00 00`      | off   |
//!
//! The value of the byte does not change strength: like the original GameCube
//! controller the motor is on/off only.
//!
//! ## Intensity
//!
//! Strength (0–255, what a game requests) is emulated by switching the motor
//! on for `level / 255` of the input reports, spread as evenly as possible
//! (error diffusion). The decision is made once per input report (~125 Hz,
//! every 8 ms) — the adapter's own update rate — so 50 % is on/off/on/off and
//! 25 % is one report in four. The motor's inertia smooths this into a weaker,
//! steady vibration. A slower fixed window (e.g. 48 ms) was tried first and
//! was felt as distinct pulses.
//!
//! See `docs/PROTOCOL.md` for the full description for other platforms.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use hidapi::{HidDevice, HidError};

/// Levels at or above this run the motor continuously.
pub const FULL_LEVEL: u8 = 250;

/// Build the 5-byte rumble output report (report ID 0x00 + 4 data bytes).
pub fn rumble_report(on: bool) -> [u8; 5] {
    [0x00, 0x00, 0x00, if on { 0x01 } else { 0x00 }, 0x00]
}

/// Turns a strength (0–255) into an on/off decision per step, so that over
/// time the motor is on for `level / 255` of the steps, spread evenly.
#[derive(Default)]
pub struct Modulator {
    acc: u16,
}

impl Modulator {
    /// Decide the motor state for the next step (one input report).
    pub fn step(&mut self, level: u8) -> bool {
        match level {
            0 => { self.acc = 0; false }
            l if l >= FULL_LEVEL => true,
            l => {
                self.acc += l as u16;
                if self.acc >= 255 { self.acc -= 255; true } else { false }
            }
        }
    }
}

/// Rumble state shared between the virtual-gamepad side, the GUI and the
/// HID thread that owns the adapter.
pub struct RumbleShared {
    /// Strength the game last requested (0–255).
    pub game: AtomicU8,
    /// Strength from the GUI "hold to rumble" test control (0–255).
    pub test: AtomicU8,
    /// Strength from the controller test (A held) (0–255).
    pub pad: AtomicU8,
    /// Test strength, set by the GUI slider and by holding L / R (0–255).
    pub strength: AtomicU8,
    /// Controller test on: A = rumble, hold L = weaker, hold R = stronger.
    pub pad_test: AtomicBool,
    /// Whether the motor is switched on right now.
    pub motor_on: AtomicBool,
    /// Number of input reports with the motor on, so a display that samples
    /// slower than 125 Hz still sees a motor that is pulsing.
    pub on_steps: AtomicU32,
}

impl Default for RumbleShared {
    fn default() -> Self {
        Self {
            game: AtomicU8::new(0),
            test: AtomicU8::new(0),
            pad: AtomicU8::new(0),
            strength: AtomicU8::new(255),
            pad_test: AtomicBool::new(true),
            motor_on: AtomicBool::new(false),
            on_steps: AtomicU32::new(0),
        }
    }
}

impl RumbleShared {
    /// Effective strength: the strongest of game request, GUI test and pad test.
    pub fn level(&self) -> u8 {
        self.game.load(Ordering::Relaxed)
            .max(self.test.load(Ordering::Relaxed))
            .max(self.pad.load(Ordering::Relaxed))
    }

    /// Record the motor state decided for one input report.
    pub fn record(&self, on: bool) {
        self.motor_on.store(on, Ordering::Relaxed);
        if on {
            self.on_steps.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Reports an L/R trigger must be held before the strength starts to change
/// (~300 ms at 125 Hz), so a normal press does not change it.
pub const LONG_PRESS_REPORTS: u16 = 38;

/// Controller test: hold A to rumble at the test strength; hold L to lower and
/// R to raise that strength (one step per input report, 0→100 % in about 2 s).
#[derive(Default)]
pub struct PadTest {
    l_held: u16,
    r_held: u16,
}

impl PadTest {
    /// `a`, `l`, `r`: whether A, L and R are held in this report.
    pub fn update(&mut self, shared: &RumbleShared, a: bool, l: bool, r: bool) {
        if !shared.pad_test.load(Ordering::Relaxed) {
            *self = Self::default();
            shared.pad.store(0, Ordering::Relaxed);
            return;
        }
        self.l_held = if l { self.l_held.saturating_add(1) } else { 0 };
        self.r_held = if r { self.r_held.saturating_add(1) } else { 0 };
        let mut s = shared.strength.load(Ordering::Relaxed);
        if self.l_held >= LONG_PRESS_REPORTS && self.r_held == 0 {
            s = s.saturating_sub(1);
        }
        if self.r_held >= LONG_PRESS_REPORTS && self.l_held == 0 {
            s = s.saturating_add(1);
        }
        shared.strength.store(s, Ordering::Relaxed);
        shared.pad.store(if a { s } else { 0 }, Ordering::Relaxed);
    }
}

/// Drives the adapter motor from a strength level. Call once per input
/// report. Only writes an output report when the on/off state changes.
#[derive(Default)]
pub struct RumbleSync {
    sent: Option<bool>,
    modulator: Modulator,
}

impl RumbleSync {
    /// Returns whether the motor is on after this call.
    pub fn apply(&mut self, device: &HidDevice, level: u8) -> bool {
        let on = self.modulator.step(level);
        if self.sent != Some(on) {
            if let Err(e) = set_motor(device, on) {
                eprintln!("[HID] rumble write failed: {e}");
            }
            // Record it even on failure so a broken write is not retried at 125 Hz.
            self.sent = Some(on);
        }
        on
    }

    /// Switch the motor off (used on exit / disconnect).
    pub fn stop(&mut self, device: &HidDevice) {
        if self.sent != Some(false) {
            let _ = set_motor(device, false);
            self.sent = Some(false);
        }
    }
}

/// Write one rumble output report.
pub fn set_motor(device: &HidDevice, on: bool) -> Result<(), HidError> {
    device.write(&rumble_report(on)).map(|_| ())
}

// ── Tests ────────────────────────────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_layout() {
        assert_eq!(rumble_report(true),  [0x00, 0x00, 0x00, 0x01, 0x00]);
        assert_eq!(rumble_report(false), [0x00, 0x00, 0x00, 0x00, 0x00]);
    }

    /// Run `n` steps at `level`, return the on/off sequence.
    fn run(level: u8, n: usize) -> Vec<bool> {
        let mut m = Modulator::default();
        (0..n).map(|_| m.step(level)).collect()
    }

    #[test]
    fn off_and_full() {
        assert!(run(0, 100).iter().all(|&on| !on));
        assert!(run(255, 100).iter().all(|&on| on));
        assert!(run(FULL_LEVEL, 100).iter().all(|&on| on));
    }

    #[test]
    fn duty_tracks_level() {
        for (level, want) in [(64u8, 0.25f32), (128, 0.50), (192, 0.75)] {
            let seq = run(level, 1020);
            let duty = seq.iter().filter(|&&on| on).count() as f32 / seq.len() as f32;
            assert!((duty - want).abs() < 0.02, "level {level}: duty {duty}");
        }
    }

    #[test]
    fn half_alternates() {
        // 50 % must not bunch up into long on/off runs (that is felt as pulsing)
        let seq = run(128, 40);
        for w in seq.windows(3) {
            assert!(!(w[0] == w[1] && w[1] == w[2]), "run of 3 at 50%: {seq:?}");
        }
    }

    #[test]
    fn quarter_never_two_on_in_a_row() {
        let seq = run(64, 100);
        for w in seq.windows(2) {
            assert!(!(w[0] && w[1]), "two on-steps in a row at 25%");
        }
    }

    #[test]
    fn shared_level_is_max() {
        let s = RumbleShared::default();
        s.game.store(40, Ordering::Relaxed);
        s.test.store(200, Ordering::Relaxed);
        assert_eq!(s.level(), 200);
        s.test.store(0, Ordering::Relaxed);
        assert_eq!(s.level(), 40);
        s.pad.store(90, Ordering::Relaxed);
        assert_eq!(s.level(), 90);
    }

    #[test]
    fn pad_test_a_rumbles_at_strength() {
        let s = RumbleShared::default();
        let mut p = PadTest::default();
        s.strength.store(100, Ordering::Relaxed);
        p.update(&s, true, false, false);
        assert_eq!(s.pad.load(Ordering::Relaxed), 100);
        p.update(&s, false, false, false);
        assert_eq!(s.pad.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn pad_test_long_press_changes_strength() {
        let s = RumbleShared::default();
        let mut p = PadTest::default();
        s.strength.store(100, Ordering::Relaxed);
        // A short press does nothing.
        for _ in 0..LONG_PRESS_REPORTS - 1 { p.update(&s, false, true, false); }
        assert_eq!(s.strength.load(Ordering::Relaxed), 100);
        // Holding on lowers it one step per report, down to 0.
        for _ in 0..10 { p.update(&s, false, true, false); }
        assert_eq!(s.strength.load(Ordering::Relaxed), 90);
        for _ in 0..500 { p.update(&s, false, true, false); }
        assert_eq!(s.strength.load(Ordering::Relaxed), 0);
        // R raises it, up to 255.
        for _ in 0..(LONG_PRESS_REPORTS as usize + 600) { p.update(&s, false, false, true); }
        assert_eq!(s.strength.load(Ordering::Relaxed), 255);
        // Holding both does nothing.
        for _ in 0..200 { p.update(&s, false, true, true); }
        assert_eq!(s.strength.load(Ordering::Relaxed), 255);
    }

    #[test]
    fn pad_test_off_clears_level() {
        let s = RumbleShared::default();
        let mut p = PadTest::default();
        p.update(&s, true, false, false);
        assert!(s.pad.load(Ordering::Relaxed) > 0);
        s.pad_test.store(false, Ordering::Relaxed);
        p.update(&s, true, false, false);
        assert_eq!(s.pad.load(Ordering::Relaxed), 0);
    }
}
