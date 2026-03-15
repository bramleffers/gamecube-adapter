# Changelog

All notable changes to this project will be documented in this file.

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
