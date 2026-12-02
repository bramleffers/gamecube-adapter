//! output/mod.rs
//! Platform-agnostic `GamepadOutput` trait + platform factory function.
//!
//! Each platform backend lives in its own sub-module and is compiled only
//! for the relevant target:
//!
//!   windows.rs  — ViGEm Bus (Windows 10/11)
//!   linux.rs    — Linux uinput kernel module
//!   macos.rs    — IOKit HIDUserDevice stub (prints warning)

use crate::gc_mapping::GamepadState;

// ── Trait ─────────────────────────────────────────────────────────────────────

/// Implemented by every virtual-gamepad backend.
pub trait GamepadOutput: Send {
    /// Push a new input snapshot to the OS virtual controller.
    fn update(&mut self, state: &GamepadState) -> Result<(), String>;

    /// Latest rumble strength a game asked for (0 = off, 255 = max).
    /// Backends without force-feedback support always return 0.
    fn rumble_level(&self) -> u8 { 0 }
}

// ── Platform sub-modules ──────────────────────────────────────────────────────

#[cfg(windows)]
pub mod windows;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "macos")]
pub mod macos;

// ── Factory ───────────────────────────────────────────────────────────────────

/// Create and connect the appropriate virtual gamepad for the current OS.
/// Returns `Err` with a human-readable message when the backend is unavailable.
pub fn create() -> Result<Box<dyn GamepadOutput>, String> {
    #[cfg(windows)]
    {
        windows::VigemOutput::new()
            .map(|o| Box::new(o) as Box<dyn GamepadOutput>)
    }

    #[cfg(target_os = "linux")]
    {
        linux::UinputOutput::new()
            .map(|o| Box::new(o) as Box<dyn GamepadOutput>)
    }

    #[cfg(target_os = "macos")]
    {
        macos::MacosOutput::new()
            .map(|o| Box::new(o) as Box<dyn GamepadOutput>)
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        Err("Virtual gamepad output is not supported on this platform.".into())
    }
}
