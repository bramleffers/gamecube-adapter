//! output/windows.rs
//! Virtual Xbox 360 controller via ViGEm Bus (Windows-only).
//!
//! Prerequisites:
//!   ViGEm Bus Driver — https://github.com/nefarius/ViGEmBus/releases

use vigem_client::{Client, TargetId, Xbox360Wired, XButtons, XGamepad};

use super::GamepadOutput;
use crate::gc_mapping::GamepadState;

pub struct VigemOutput {
    pad: Xbox360Wired<Client>,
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

        Ok(Self { pad })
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
}
