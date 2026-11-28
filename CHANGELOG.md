# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

### Fixed
- Rust: button mapping corrected against a real adapter — Z and L click were swapped,
  the D-pad is a bitmask (not a hat switch; idle `0x00` was read as Up, so D-pad Up was
  always held), and byte 7 holds both analog triggers (L = high nibble, R = low nibble)
- GUI visualizer shows the D-pad and both trigger bars with the corrected layout

### Added
- Rumble on Windows: game rumble requests (ViGEm notification) drive the adapter motor
  (output report bit 0 of byte 3); strength is emulated by switching the motor on for a
  share of the input reports, and the motor is switched off on exit/disconnect
- GUI rumble bar: motor state, game strength, and a hold-to-rumble test with strength slider
- `docs/PROTOCOL.md`: input/output report reference and porting notes for Linux/macOS rumble

## [1.0.0] - 2026-03-15

### Added
- Cross-platform Rust driver (Windows, macOS, Linux)
- Windows-only C++ driver
- GUI controller visualizer with calibration persistence
- `--test` mode for raw HID report debugging
- `--gui` mode for live controller visualization
- `--version` and `--help` flags
- Unit test suite: 80 Rust tests + 42 C++ tests
- MIT license

### Fixed
- C++ driver: removed Nintendo VID/PID from virtual controller identity to prevent
  USB bus reset conflicts with Dolphin's WinUSB driver (now uses standard Xbox 360 identity)
- Rust: `GcRawReport::from_bytes()` now available on all platforms (previously excluded macOS)

### Platform support
| Platform | HID Reading | Virtual Gamepad | GUI Visualizer |
|----------|-------------|-----------------|----------------|
| Windows  | Win32 HID API | ViGEm (Xbox 360) | egui/eframe |
| macOS    | IOHIDManager | IOHIDUserDevice | egui/eframe |
| Linux    | hidraw | uinput | egui/eframe |
