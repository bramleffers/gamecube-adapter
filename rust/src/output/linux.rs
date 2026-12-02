//! output/linux.rs
//! Virtual gamepad via the Linux `uinput` kernel module (evdev crate).
//!
//! Requirements:
//!   • The `uinput` kernel module must be loaded:  sudo modprobe uinput
//!   • Your user needs write access to /dev/uinput.
//!     Either run as root, or add yourself to the 'input' group and set udev rule:
//!       echo 'KERNEL=="uinput", GROUP="input", MODE="0660"' \
//!         | sudo tee /etc/udev/rules.d/99-uinput.rules
//!       sudo udevadm control --reload-rules && sudo udevadm trigger
//!       sudo usermod -aG input $USER   # then log out/in
//!
//! Rumble: the device advertises `FF_RUMBLE`. A reader thread answers the
//! game's `UI_FF_UPLOAD` / `UI_FF_ERASE` requests and follows its `EV_FF`
//! play/stop events; `rumble_level()` reports `max(strong, weak) >> 8` of the
//! effects playing right now (see `rumble::FfEffects`).

use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use evdev::{
    uinput::{VirtualDevice, VirtualDeviceBuilder},
    AbsoluteAxisType, AbsInfo, AttributeSet, EventType, FFEffectKind, FFEffectType,
    InputEvent, InputEventKind, Key, UInputEventType, UinputAbsSetup,
};

use super::GamepadOutput;
use crate::gc_mapping::{btn, GamepadState};
use crate::rumble::FfEffects;

/// Effects a game may upload at once (SDL needs 1, most games fewer than 4).
const FF_EFFECTS_MAX: u32 = 16;

pub struct UinputOutput {
    device: Arc<Mutex<VirtualDevice>>,
    effects: Arc<Mutex<FfEffects>>,
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}

impl UinputOutput {
    pub fn new() -> Result<Self, String> {
        let mut keys = AttributeSet::<Key>::new();
        for k in [
            Key::BTN_SOUTH,   // A
            Key::BTN_EAST,    // B
            Key::BTN_NORTH,   // X
            Key::BTN_WEST,    // Y
            Key::BTN_TL,      // LB
            Key::BTN_TR,      // RB
            Key::BTN_THUMBR,  // R-digital (thumb-click)
            Key::BTN_START,
        ] {
            keys.insert(k);
        }

        // Helper: symmetric signed axis
        let signed = AbsInfo::new(0, -32767, 32767, 16, 128, 0);
        // Helper: trigger axis (0–255)
        let trigger = AbsInfo::new(0, 0, 255, 0, 0, 0);
        // Helper: hat axis (−1 / 0 / +1)
        let hat = AbsInfo::new(0, -1, 1, 0, 0, 0);

        let mut ff = AttributeSet::<FFEffectType>::new();
        ff.insert(FFEffectType::FF_RUMBLE);

        let device = VirtualDeviceBuilder::new()
            .map_err(|e| format!("uinput open: {e}"))?
            .name("Skilzz GameCube Controller")
            .with_keys(&keys)
            .map_err(|e| format!("uinput keys: {e}"))?
            // Left stick
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisType::ABS_X,  signed))
            .map_err(|e| format!("uinput ABS_X: {e}"))?
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisType::ABS_Y,  signed))
            .map_err(|e| format!("uinput ABS_Y: {e}"))?
            // C-stick (right stick)
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisType::ABS_RX, signed))
            .map_err(|e| format!("uinput ABS_RX: {e}"))?
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisType::ABS_RY, signed))
            .map_err(|e| format!("uinput ABS_RY: {e}"))?
            // Triggers
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisType::ABS_Z,  trigger))
            .map_err(|e| format!("uinput ABS_Z: {e}"))?
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisType::ABS_RZ, trigger))
            .map_err(|e| format!("uinput ABS_RZ: {e}"))?
            // D-pad as hat axes (standard Linux gamepad convention; SDL2 / Steam picks these up)
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisType::ABS_HAT0X, hat))
            .map_err(|e| format!("uinput ABS_HAT0X: {e}"))?
            .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisType::ABS_HAT0Y, hat))
            .map_err(|e| format!("uinput ABS_HAT0Y: {e}"))?
            // Rumble
            .with_ff(&ff)
            .map_err(|e| format!("uinput FF: {e}"))?
            .with_ff_effects_max(FF_EFFECTS_MAX)
            .build()
            .map_err(|e| format!("uinput build: {e}"))?;

        // The reader thread polls the fd itself, so reads must never block
        // while it holds the lock that update() also needs.
        let fd = device.as_raw_fd();
        // SAFETY: plain fcntl on a valid fd we own.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }

        let device  = Arc::new(Mutex::new(device));
        let effects = Arc::new(Mutex::new(FfEffects::default()));
        let stop    = Arc::new(AtomicBool::new(false));
        let reader  = {
            let (device, effects, stop) = (device.clone(), effects.clone(), stop.clone());
            std::thread::Builder::new()
                .name("uinput-ff".into())
                .spawn(move || ff_reader(fd, &device, &effects, &stop))
                .map_err(|e| format!("uinput FF thread: {e}"))?
        };

        Ok(Self { device, effects, stop, reader: Some(reader) })
    }
}

/// Answer FF uploads/erases and follow play/stop until `stop` is set.
fn ff_reader(
    fd: i32,
    device: &Mutex<VirtualDevice>,
    effects: &Mutex<FfEffects>,
    stop: &AtomicBool,
) {
    let upload = InputEventKind::UInput(UInputEventType::UI_FF_UPLOAD.0);
    let erase  = InputEventKind::UInput(UInputEventType::UI_FF_ERASE.0);

    while !stop.load(Ordering::Relaxed) {
        // Wait up to 100 ms for a request without holding the device lock.
        let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid pollfd.
        if unsafe { libc::poll(&mut pfd, 1, 100) } <= 0 {
            continue;
        }

        let mut dev = device.lock().unwrap();
        let events: Vec<_> = match dev.fetch_events() {
            Ok(it) => it.collect(),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(e) => {
                eprintln!("[FF] uinput read failed, rumble off: {e}");
                effects.lock().unwrap().clear();
                return;
            }
        };

        for ev in events {
            let kind = ev.kind();
            if kind == upload {
                match dev.process_ff_upload(ev) {
                    Ok(mut up) => {
                        let data = up.effect();
                        if let FFEffectKind::Rumble { strong_magnitude, weak_magnitude } = data.kind {
                            effects.lock().unwrap().upload(
                                up.effect_id(),
                                strong_magnitude,
                                weak_magnitude,
                                data.replay.length,
                                data.replay.delay,
                            );
                        } else {
                            up.set_retval(-libc::EINVAL); // only FF_RUMBLE is advertised
                        }
                        // Dropping `up` ends the upload and wakes the game.
                    }
                    Err(e) => eprintln!("[FF] upload failed: {e}"),
                }
            } else if kind == erase {
                match dev.process_ff_erase(ev) {
                    Ok(er) => effects.lock().unwrap().erase(er.effect_id() as i16),
                    Err(e) => eprintln!("[FF] erase failed: {e}"),
                }
            } else if let InputEventKind::ForceFeedback(id) = kind {
                effects.lock().unwrap().play(id as i16, ev.value(), Instant::now());
            }
        }
    }
}

impl Drop for UinputOutput {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.reader.take() {
            let _ = t.join();
        }
    }
}

impl GamepadOutput for UinputOutput {
    fn update(&mut self, s: &GamepadState) -> Result<(), String> {
        let press = |key: Key, down: bool| -> InputEvent {
            InputEvent::new(EventType::KEY, key.code(), i32::from(down))
        };
        let abs = |axis: AbsoluteAxisType, val: i32| -> InputEvent {
            InputEvent::new(EventType::ABSOLUTE, axis.0, val)
        };
        let sync = InputEvent::new(EventType::SYNCHRONIZATION, 0, 0);

        // D-pad → hat axes
        let hat_x: i32 = if s.buttons & btn::DPAD_RIGHT != 0 { 1 }
                         else if s.buttons & btn::DPAD_LEFT != 0 { -1 }
                         else { 0 };
        let hat_y: i32 = if s.buttons & btn::DPAD_DOWN != 0 { 1 }
                         else if s.buttons & btn::DPAD_UP != 0 { -1 }
                         else { 0 };

        let events = [
            // Buttons
            press(Key::BTN_SOUTH,  s.buttons & btn::A      != 0),
            press(Key::BTN_EAST,   s.buttons & btn::B      != 0),
            press(Key::BTN_NORTH,  s.buttons & btn::X      != 0),
            press(Key::BTN_WEST,   s.buttons & btn::Y      != 0),
            press(Key::BTN_TL,     s.buttons & btn::LB     != 0),
            press(Key::BTN_TR,     s.buttons & btn::RB     != 0),
            press(Key::BTN_THUMBR, s.buttons & btn::RTHUMB != 0),
            press(Key::BTN_START,  s.buttons & btn::START  != 0),
            // Sticks
            abs(AbsoluteAxisType::ABS_X,  s.lx as i32),
            abs(AbsoluteAxisType::ABS_Y,  -(s.ly as i32)), // Y is inverted in Linux ABS convention
            abs(AbsoluteAxisType::ABS_RX, s.rx as i32),
            abs(AbsoluteAxisType::ABS_RY, -(s.ry as i32)),
            // Triggers
            abs(AbsoluteAxisType::ABS_Z,  s.lt as i32),
            abs(AbsoluteAxisType::ABS_RZ, s.rt as i32),
            // D-pad hat
            abs(AbsoluteAxisType::ABS_HAT0X, hat_x),
            abs(AbsoluteAxisType::ABS_HAT0Y, hat_y),
            // Sync packet (required — tells the kernel the report is complete)
            sync,
        ];

        self.device.lock().unwrap().emit(&events)
            .map_err(|e| format!("uinput emit: {e}"))
    }

    fn rumble_level(&self) -> u8 {
        self.effects.lock().unwrap().level(Instant::now())
    }
}

// ── Tests ────────────────────────────────────────────────────────────────────
// Needs write access to /dev/uinput, so it is ignored by default:
//   cargo test -- --ignored uinput_ff
#[cfg(test)]
mod tests {
    use super::*;
    use evdev::{Device, FFEffectData, FFReplay, FFTrigger};
    use std::time::Duration;

    fn wait_for(out: &UinputOutput, want: impl Fn(u8) -> bool) -> u8 {
        let t = Instant::now();
        loop {
            let l = out.rumble_level();
            if want(l) || t.elapsed() > Duration::from_secs(2) {
                return l;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    #[ignore]
    fn uinput_ff_round_trip() {
        let out = UinputOutput::new().expect("needs /dev/uinput access");
        let node = out.device.lock().unwrap()
            .enumerate_dev_nodes_blocking().unwrap()
            .filter_map(Result::ok)
            .find(|p| p.to_string_lossy().contains("event"))
            .expect("event node");
        std::thread::sleep(Duration::from_millis(200)); // let udev settle
        let mut game = Device::open(&node).unwrap();
        assert!(game.supported_ff().unwrap().contains(FFEffectType::FF_RUMBLE));

        let rumble = |strong, weak, length| FFEffectData {
            direction: 0,
            trigger: FFTrigger::default(),
            replay: FFReplay { length, delay: 0 },
            kind: FFEffectKind::Rumble { strong_magnitude: strong, weak_magnitude: weak },
        };

        // Upload blocks until the reader thread answers it.
        let mut fx = game.upload_ff_effect(rumble(0x2000, 0xC000, 0)).unwrap();
        assert_eq!(out.rumble_level(), 0, "not playing yet");
        fx.play(1).unwrap();
        assert_eq!(wait_for(&out, |l| l > 0), 0xC0);

        // Update while playing.
        fx.update(rumble(0xFFFF, 0, 0)).unwrap();
        assert_eq!(wait_for(&out, |l| l == 0xFF), 0xFF);

        fx.stop().unwrap();
        assert_eq!(wait_for(&out, |l| l == 0), 0);

        // replay.length ends the effect by itself.
        fx.update(rumble(0x8000, 0, 150)).unwrap();
        fx.play(1).unwrap();
        assert_eq!(wait_for(&out, |l| l > 0), 0x80);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(out.rumble_level(), 0, "stopped after 150 ms");

        // Erase (drop) while playing → off.
        fx.play(1).unwrap();
        assert_eq!(wait_for(&out, |l| l > 0), 0x80);
        drop(fx);
        assert_eq!(wait_for(&out, |l| l == 0), 0);
    }
}
