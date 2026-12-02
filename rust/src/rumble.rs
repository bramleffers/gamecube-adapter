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
use std::time::{Duration, Instant};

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

/// Rumble update interval. The adapter sends ~125 reports/s only while input
/// changes (about 7/s when idle), so rumble runs on its own clock instead.
pub const TICK: Duration = Duration::from_millis(8);

/// Fixed-rate clock for the rumble loop.
pub struct Ticker {
    next: Instant,
}

impl Ticker {
    pub fn new() -> Self {
        Self { next: Instant::now() + TICK }
    }

    /// Milliseconds to wait for a report before the next tick is due.
    pub fn wait_ms(&self) -> i32 {
        // Round up: a 0 ms wait would spin through the last millisecond of each tick.
        let left = self.next.saturating_duration_since(Instant::now()).as_micros().div_ceil(1000);
        left.min(TICK.as_millis()) as i32
    }

    /// True once per tick. Skips missed ticks instead of bursting to catch up.
    pub fn due(&mut self) -> bool {
        let now = Instant::now();
        if now < self.next {
            return false;
        }
        self.next += TICK;
        if self.next <= now {
            self.next = now + TICK;
        }
        true
    }
}

/// How long L or R must be held before the strength starts to change, so a
/// normal press does not change it.
pub const LONG_PRESS: Duration = Duration::from_millis(300);
/// Strength change per second while L or R is held (0→100 % in 2 s).
pub const RAMP_PER_SEC: f32 = 128.0;

/// Controller test: hold A to rumble at the test strength; hold L to lower and
/// R to raise that strength. Time based, so it works at any report rate.
#[derive(Default)]
pub struct PadTest {
    l_since: Option<Instant>,
    r_since: Option<Instant>,
    last: Option<Instant>,
    /// Fraction of a strength step carried over between updates.
    carry: f32,
}

impl PadTest {
    /// `a`, `l`, `r`: whether A, L and R are held right now.
    pub fn update(&mut self, shared: &RumbleShared, a: bool, l: bool, r: bool, now: Instant) {
        if !shared.pad_test.load(Ordering::Relaxed) {
            *self = Self::default();
            shared.pad.store(0, Ordering::Relaxed);
            return;
        }
        let dt = self.last.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32().min(0.5));
        self.last = Some(now);
        self.l_since = if l { Some(self.l_since.unwrap_or(now)) } else { None };
        self.r_since = if r { Some(self.r_since.unwrap_or(now)) } else { None };
        let long = |since: Option<Instant>| since.is_some_and(|t| now - t >= LONG_PRESS);

        let dir = match (long(self.l_since) && !r, long(self.r_since) && !l) {
            (true, false) => -1.0,
            (false, true) => 1.0,
            _ => 0.0,
        };
        let mut s = shared.strength.load(Ordering::Relaxed);
        if dir != 0.0 {
            self.carry += dir * RAMP_PER_SEC * dt;
            let steps = self.carry.trunc();
            self.carry -= steps;
            s = (s as f32 + steps).clamp(0.0, 255.0) as u8;
            shared.strength.store(s, Ordering::Relaxed);
        } else {
            self.carry = 0.0;
        }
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

// ── Force-feedback effects (Linux uinput) ────────────────────────────────────

/// One uploaded `FF_RUMBLE` effect.
#[derive(Clone, Copy, Debug)]
struct FfEffect {
    /// `max(strong, weak) >> 8`, 0–255.
    level: u8,
    /// Play time per repetition; `ZERO` = until stopped.
    length: Duration,
    /// Wait before each repetition starts.
    delay: Duration,
}

#[derive(Clone, Copy, Debug)]
struct FfPlay {
    started: Instant,
    count: u32,
}

/// Bookkeeping for force-feedback rumble effects on a uinput device: what the
/// game uploaded (`UI_FF_UPLOAD` / `UI_FF_ERASE`) and which effects it is
/// playing (`EV_FF` events). `level(now)` gives the strength to send to the
/// motor right now. No OS types, so it is tested on every platform.
#[derive(Default, Debug)]
pub struct FfEffects {
    effects: std::collections::HashMap<i16, FfEffect>,
    playing: std::collections::HashMap<i16, FfPlay>,
}

impl FfEffects {
    /// Store (or replace) an effect. Replacing keeps it playing, as the kernel does.
    pub fn upload(&mut self, id: i16, strong: u16, weak: u16, length_ms: u16, delay_ms: u16) {
        let level = (strong.max(weak) >> 8) as u8;
        self.effects.insert(id, FfEffect {
            level,
            length: Duration::from_millis(length_ms as u64),
            delay:  Duration::from_millis(delay_ms as u64),
        });
    }

    pub fn erase(&mut self, id: i16) {
        self.effects.remove(&id);
        self.playing.remove(&id);
    }

    /// `EV_FF` event for effect `id`: value > 0 = play that many times, 0 = stop.
    pub fn play(&mut self, id: i16, count: i32, now: Instant) {
        if count > 0 && self.effects.contains_key(&id) {
            self.playing.insert(id, FfPlay { started: now, count: count as u32 });
        } else {
            self.playing.remove(&id);
        }
    }

    /// Strongest effect that is vibrating at `now` (0 = off).
    pub fn level(&self, now: Instant) -> u8 {
        self.playing
            .iter()
            .filter_map(|(id, p)| {
                let e = self.effects.get(id)?;
                let t = now.saturating_duration_since(p.started);
                let on = if e.length.is_zero() {
                    t >= e.delay
                } else {
                    let cycle = e.delay + e.length;
                    let rep = t.as_nanos() / cycle.as_nanos();
                    let into = t - cycle * rep as u32;
                    rep < p.count as u128 && into >= e.delay
                };
                on.then_some(e.level)
            })
            .max()
            .unwrap_or(0)
    }

    /// Stop everything (device closed by the game, driver exit).
    pub fn clear(&mut self) {
        self.effects.clear();
        self.playing.clear();
    }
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

    /// Drive a PadTest at 125 Hz for `ms` milliseconds from `*t`.
    fn hold(p: &mut PadTest, s: &RumbleShared, t: &mut Instant, ms: u64, a: bool, l: bool, r: bool) {
        for _ in 0..ms / 8 {
            *t += TICK;
            p.update(s, a, l, r, *t);
        }
    }

    #[test]
    fn pad_test_a_rumbles_at_strength() {
        let s = RumbleShared::default();
        let mut p = PadTest::default();
        let mut t = Instant::now();
        s.strength.store(100, Ordering::Relaxed);
        hold(&mut p, &s, &mut t, 16, true, false, false);
        assert_eq!(s.pad.load(Ordering::Relaxed), 100);
        hold(&mut p, &s, &mut t, 16, false, false, false);
        assert_eq!(s.pad.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn pad_test_long_press_changes_strength() {
        let s = RumbleShared::default();
        let mut p = PadTest::default();
        let mut t = Instant::now();
        s.strength.store(128, Ordering::Relaxed);
        // A short press does nothing.
        hold(&mut p, &s, &mut t, 280, false, true, false);
        assert_eq!(s.strength.load(Ordering::Relaxed), 128);
        // Released and pressed again: the timer restarts.
        hold(&mut p, &s, &mut t, 16, false, false, false);
        hold(&mut p, &s, &mut t, 280, false, true, false);
        assert_eq!(s.strength.load(Ordering::Relaxed), 128);
        // Held on: ~128 steps per second down.
        hold(&mut p, &s, &mut t, 520, false, true, false);
        let low = s.strength.load(Ordering::Relaxed);
        assert!((60..=80).contains(&low), "after ~0.5 s of ramp: {low}");
        hold(&mut p, &s, &mut t, 3000, false, true, false);
        assert_eq!(s.strength.load(Ordering::Relaxed), 0);
        // R raises it, up to 255.
        hold(&mut p, &s, &mut t, 3000, false, false, true);
        assert_eq!(s.strength.load(Ordering::Relaxed), 255);
        // Holding both does nothing.
        hold(&mut p, &s, &mut t, 2000, false, true, true);
        assert_eq!(s.strength.load(Ordering::Relaxed), 255);
    }

    #[test]
    fn pad_test_ramp_ignores_update_rate() {
        // Same 1.3 s hold, at 125 Hz and at the adapter's idle ~7 Hz.
        let run = |step_ms: u64| {
            let s = RumbleShared::default();
            let mut p = PadTest::default();
            let mut t = Instant::now();
            s.strength.store(255, Ordering::Relaxed);
            p.update(&s, false, true, false, t);
            for _ in 0..1300 / step_ms {
                t += Duration::from_millis(step_ms);
                p.update(&s, false, true, false, t);
            }
            s.strength.load(Ordering::Relaxed) as i32
        };
        let (fast, slow) = (run(8), run(140));
        assert!((fast - slow).abs() <= 20, "125 Hz {fast} vs 7 Hz {slow}");
        assert!(fast < 140, "should have ramped ~1 s worth: {fast}");
    }

    #[test]
    fn pad_test_off_clears_level() {
        let s = RumbleShared::default();
        let mut p = PadTest::default();
        let t = Instant::now();
        p.update(&s, true, false, false, t);
        assert!(s.pad.load(Ordering::Relaxed) > 0);
        s.pad_test.store(false, Ordering::Relaxed);
        p.update(&s, true, false, false, t);
        assert_eq!(s.pad.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn ticker_wait_is_bounded() {
        let t = Ticker::new();
        assert!((0..=8).contains(&t.wait_ms()));
    }

    // ── FfEffects ──

    fn ms(n: u64) -> Duration { Duration::from_millis(n) }

    #[test]
    fn ff_uses_stronger_motor() {
        let mut f = FfEffects::default();
        let t = Instant::now();
        f.upload(0, 0x8000, 0xFFFF, 0, 0);
        f.play(0, 1, t);
        assert_eq!(f.level(t), 255);
        f.upload(0, 0x4000, 0x1000, 0, 0); // update while playing
        assert_eq!(f.level(t), 0x40);
    }

    #[test]
    fn ff_not_playing_until_ev_ff() {
        let mut f = FfEffects::default();
        let t = Instant::now();
        f.upload(1, 0xFFFF, 0, 0, 0);
        assert_eq!(f.level(t), 0);
        f.play(2, 1, t); // unknown id is ignored
        assert_eq!(f.level(t), 0);
    }

    #[test]
    fn ff_length_and_stop() {
        let mut f = FfEffects::default();
        let t = Instant::now();
        f.upload(0, 0xFFFF, 0, 200, 0);
        f.play(0, 1, t);
        assert_eq!(f.level(t + ms(199)), 255);
        assert_eq!(f.level(t + ms(200)), 0);
        f.play(0, 1, t);
        f.play(0, 0, t + ms(10)); // stop
        assert_eq!(f.level(t + ms(50)), 0);
    }

    #[test]
    fn ff_delay_and_repeat() {
        let mut f = FfEffects::default();
        let t = Instant::now();
        f.upload(0, 0xFFFF, 0, 100, 50); // cycle = 50 off + 100 on
        f.play(0, 2, t);
        assert_eq!(f.level(t + ms(20)), 0);
        assert_eq!(f.level(t + ms(60)), 255);
        assert_eq!(f.level(t + ms(170)), 0);   // second delay
        assert_eq!(f.level(t + ms(210)), 255); // second play
        assert_eq!(f.level(t + ms(310)), 0);   // both repetitions done
    }

    #[test]
    fn ff_strongest_of_several_and_erase() {
        let mut f = FfEffects::default();
        let t = Instant::now();
        f.upload(0, 0x3000, 0, 0, 0);
        f.upload(1, 0, 0xA000, 0, 0);
        f.play(0, 1, t);
        f.play(1, 1, t);
        assert_eq!(f.level(t), 0xA0);
        f.erase(1);
        assert_eq!(f.level(t), 0x30);
        f.clear();
        assert_eq!(f.level(t), 0);
    }
}
