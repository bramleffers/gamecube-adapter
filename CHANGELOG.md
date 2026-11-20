# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

### Added
- `moonlight/`: SDL controller mapping for the adapter plus an installer (LaunchAgent)
  so Moonlight on macOS uses the adapter directly, without the driver. Tested in-game
  through Moonlight 6.2, Sunshine and a Switch emulator.

### Fixed
- Rust: the D-pad byte is decoded as one bit per direction (Left 0x01, Right 0x02,
  Down 0x04, Up 0x08; 0x00 released), as measured on the Skilzz adapter. It was read
  as a hat switch, so the resting value 0x00 held D-pad Up for as long as the driver
  ran. Applies to the virtual gamepad, `--test` output and the GUI visualizer.
- Rust: Z and the digital L click were swapped (L click = bit 4, Z = bit 6).
- Rust: the trigger byte holds both analog triggers (high nibble L, low nibble R,
  0-15 each). It was read as one L trigger 0-255, so R leaked into L as 1-15 and
  the virtual gamepad's right trigger was always 0. Both are now scaled to 0-255;
  the GUI shows an R analog bar.
- C++ (Windows driver): the same three fixes (D-pad bits, Z/L click, both analog
  triggers). The report struct moved to a portable `gc_report.hpp`, and the unit
  tests now include the real `gc_mapping.hpp` instead of a duplicated copy that
  could drift; the CMake test target got the include paths it needs.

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
