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

use evdev::{
    uinput::{VirtualDevice, VirtualDeviceBuilder},
    AbsoluteAxisType, AbsInfo, AttributeSet, EventType, InputEvent, Key, UinputAbsSetup,
};

use super::GamepadOutput;
use crate::gc_mapping::{btn, GamepadState};

pub struct UinputOutput {
    device: VirtualDevice,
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
        let signed = AbsInfo {
            value: 0, minimum: -32767, maximum: 32767, fuzz: 16, flat: 128, resolution: 0,
        };
        // Helper: trigger axis (0–255)
        let trigger = AbsInfo {
            value: 0, minimum: 0, maximum: 255, fuzz: 0, flat: 0, resolution: 0,
        };
        // Helper: hat axis (−1 / 0 / +1)
        let hat = AbsInfo {
            value: 0, minimum: -1, maximum: 1, fuzz: 0, flat: 0, resolution: 0,
        };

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
            .build()
            .map_err(|e| format!("uinput build: {e}"))?;

        Ok(Self { device })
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
        let sync = InputEvent::new(EventType::SYNCHRONIZE, 0, 0);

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

        self.device.emit(&events)
            .map_err(|e| format!("uinput emit: {e}"))
    }
}
