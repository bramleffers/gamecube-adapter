# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

## [1.3.0] - 2026-12-02

### Fixed
- Rust: button mapping corrected against a real adapter. Z and L click were swapped,
  the D-pad is a bitmask (not a hat switch; idle `0x00` was read as Up, so D-pad Up was
  always held), and byte 7 holds both analog triggers (L = high nibble, R = low nibble)
- GUI visualizer shows the D-pad and both trigger bars with the corrected layout
- C++ (Windows driver): the same three fixes (D-pad bits, Z/L click, both analog
  triggers). The report struct moved to a portable `gc_report.hpp`, and the unit
  tests now include the real `gc_mapping.hpp` instead of a duplicated copy that
  could drift; the CMake test target got the include paths it needs.

### Added
- Rumble on Windows: game rumble requests (ViGEm notification) drive the adapter motor
  (output report bit 0 of byte 3); strength is emulated by switching the motor on for a
  share of the input reports, and the motor is switched off on exit/disconnect
- Rumble on Linux: the uinput pad advertises `FF_RUMBLE`; uploads, erases and play/stop
  from games drive the adapter motor (tested with `fftest` and an end-to-end uinput test)
- Rumble to the adapter verified on macOS (GUI hold-to-rumble and strength slider);
  game rumble on macOS still waits for the virtual gamepad
- GUI rumble bar: motor state, game strength, and a hold-to-rumble test with strength slider
- `docs/PROTOCOL.md`: input/output report reference and porting notes for Linux/macOS rumble
- GUI controller test: hold A to rumble at the test strength, hold L / R to lower /
  raise it (checkbox "Controller test" in the rumble bar)
- `moonlight/`: SDL controller mapping for the adapter plus an installer (LaunchAgent)
  so Moonlight on macOS uses the adapter directly, without the driver. Tested in-game
  through Moonlight 6.2, Sunshine and a Switch emulator.

### Changed
- Rumble runs on a steady 8 ms clock instead of once per input report. The adapter
  sends only ~7 reports/s while the controller is idle, which made holding L / R take
  seconds to react and could make low rumble strengths pulse.
- GUI redraws at 60 fps only while input changes or the motor runs, 20 fps otherwise
  (idle CPU from ~55 % to ~2 % of one core on Windows)
- GUI rumble bar: the motor state no longer misses a pulsing motor, "Intensity now"
  shows what is sent (game, mouse or controller test), and the bar uses dark widgets
  so it stays readable on a light system theme
- License changed from MIT to GPL-3.0-or-later. Versions up to 1.2.0 stay available
  under MIT.
- GUI: the photo with overlay dots is replaced by a vector GameCube controller ported
  from the [Lichii](https://gitlab.com/FermataRest/Lichii) input preview (Eden / yuzu,
  GPL-3.0-or-later). It shows every button, the D-pad, both sticks and both analog
  triggers, and shakes while the rumble motor runs. The overlay calibration
  (`gc_overlay.cfg`, gear panel) is gone; the vector drawing needs none.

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
