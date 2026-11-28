//! output/windows.rs
//! Virtual Xbox 360 controller via ViGEm Bus (Windows-only).
//!
//! Prerequisites:
//!   ViGEm Bus Driver — https://github.com/nefarius/ViGEmBus/releases

use std::sync::{Arc, atomic::{AtomicU8, Ordering}};

use vigem_client::{Client, TargetId, Xbox360Wired, XButtons, XGamepad};

use super::GamepadOutput;
use crate::gc_mapping::GamepadState;

pub struct VigemOutput {
    pad: Xbox360Wired<Client>,
    /// Strongest of the two XInput motors the game last requested.
    rumble: Arc<AtomicU8>,
}

impl VigemOutput {
    pub fn new() -> Result<Self, String> {
        let client = Client::connect().map_err(|e| {
            format!(
                "Could not connect to ViGEm Bus: {e}\n\
                 → Download & install the driver from:\n  \
                   https://github.com/nefarius/ViGEmBus/releases"
            )
        })?;

        // IMPORTANT: Do NOT use Nintendo GC VID/PID (0x057E/0x0337) here.
        // Windows would load Dolphin's WinUSB driver for the virtual device,
        // causing repeated USB bus resets that disconnect the physical adapter.
        let mut pad = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);

        pad.plugin().map_err(|e| format!("vigem plugin: {e}"))?;
        pad.wait_ready().map_err(|e| format!("vigem wait_ready: {e}"))?;

        // Rumble: ViGEm hands us every XInputSetState a game sends to the
        // virtual pad. The thread ends by itself when the pad is unplugged.
        let rumble = Arc::new(AtomicU8::new(0));
        match pad.request_notification() {
            Ok(req) => {
                let level = Arc::clone(&rumble);
                req.spawn_thread(move |_, n| {
                    level.store(n.large_motor.max(n.small_motor), Ordering::Relaxed);
                });
            }
            Err(e) => eprintln!("[WARN] Rumble unavailable (vigem notification): {e}"),
        }

        Ok(Self { pad, rumble })
    }
}

impl GamepadOutput for VigemOutput {
    fn update(&mut self, state: &GamepadState) -> Result<(), String> {
        // The btn:: bitmask intentionally matches XInput bit positions exactly,
        // so the cast is a no-op and requires no per-button translation.
        let gamepad = XGamepad {
            buttons:       XButtons { raw: state.buttons },
            thumb_lx:      state.lx,
            thumb_ly:      state.ly,
            thumb_rx:      state.rx,
            thumb_ry:      state.ry,
            left_trigger:  state.lt,
            right_trigger: state.rt,
        };
        self.pad.update(&gamepad)
            .map_err(|e| format!("vigem update: {e}"))
    }

    fn rumble_level(&self) -> u8 {
        self.rumble.load(Ordering::Relaxed)
    }
}
