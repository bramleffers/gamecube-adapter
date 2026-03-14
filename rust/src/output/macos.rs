//! output/macos.rs
//! Virtual gamepad stub for macOS.
//!
//! # Current status
//! Virtual gamepad creation on macOS requires calling `IOHIDUserDeviceCreate`
//! from Apple's IOKit framework.  Unlike Windows (ViGEm) and Linux (uinput),
//! there is no mature Rust crate wrapping this API yet.
//!
//! # What still works on macOS
//! • HID reading from the GC adapter — fully functional
//! • The GUI visualizer (`--gui` flag) — fully functional
//! • `--test` mode (raw HID dump) — fully functional
//!
//! # Workarounds for macOS users
//! 1. **Joystick Doctor** (free) — verifies the adapter is seen as a HID device
//! 2. **AntiMicroX** — maps GC button events to keyboard/mouse for games
//! 3. **Controlly** — routes HID input to a virtual MFi gamepad
//!
//! # Future implementation path
//! The full implementation will use:
//!   `IOHIDUserDeviceCreate(kCFAllocatorDefault, device_properties)`
//! exposed via the `io-kit-sys` crate.  A HID report descriptor matching
//! the XInput gamepad layout must be embedded.  No kernel extension is needed
//! (this is a user-space HID device, available since macOS 10.x).

use super::GamepadOutput;
use crate::gc_mapping::GamepadState;

pub struct MacosOutput;

impl MacosOutput {
    pub fn new() -> Result<Self, String> {
        Err(
            "Virtual gamepad output is not yet implemented on macOS.\n\
             \n\
             The GUI visualizer (--gui) and test mode (--test) still work.\n\
             \n\
             For game input, consider:\n\
             → AntiMicroX  https://github.com/AntiMicroX/antimicrox\n\
             → Controlly   https://controlly.app\n\
             \n\
             A future release will implement IOHIDUserDevice support.\n\
             Contributions welcome — see output/macos.rs for details."
                .into(),
        )
    }
}

impl GamepadOutput for MacosOutput {
    fn update(&mut self, _state: &GamepadState) -> Result<(), String> {
        Ok(()) // stub — never called because new() always returns Err
    }
}
