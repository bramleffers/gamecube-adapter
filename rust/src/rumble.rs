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

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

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
#[derive(Default)]
pub struct RumbleShared {
    /// Strength the game last requested (0–255).
    pub game: AtomicU8,
    /// Strength from the GUI "hold to rumble" test control (0–255).
    pub test: AtomicU8,
    /// Whether the motor is switched on right now (for display).
    pub motor_on: AtomicBool,
}

impl RumbleShared {
    /// Effective strength: the stronger of the game request and the GUI test.
    pub fn level(&self) -> u8 {
        self.game.load(Ordering::Relaxed).max(self.test.load(Ordering::Relaxed))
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
    }
}
