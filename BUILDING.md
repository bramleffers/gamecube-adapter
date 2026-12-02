# Skilzz GameCube USB Adapter Driver – Build Guide

## Platform support

| Platform | HID Reading | GUI Visualizer | Virtual Gamepad |
|----------|-------------|----------------|-----------------|
| Windows  | ✅ Win32 HID API | ✅ eframe/egui | ✅ ViGEm (Xbox 360) |
| Linux    | ✅ hidraw   | ✅ eframe/egui | ✅ uinput |
| macOS    | ✅ IOHIDManager | ✅ eframe/egui | ✅ IOHIDUserDevice |

## One-time prerequisites

### Windows
- **ViGEm Bus Driver** (required for virtual gamepad):
  https://github.com/nefarius/ViGEmBus/releases
  (pick the latest `.exe` installer)

### macOS
- **Xcode Command Line Tools**: `xcode-select --install`
- **Input Monitoring permission** (for virtual gamepad):
  System Settings → Privacy & Security → Input Monitoring → add Terminal/iTerm

### Linux
- **uinput module**: `sudo modprobe uinput`
- **User access**: `sudo usermod -aG input $USER` + udev rule (see below)

---

## C++ build (Windows only)

### Tools needed
- Visual Studio 2022 (or Build Tools for Visual Studio 2022) with the **"Desktop development with C++"** workload
- CMake ≥ 3.20 (bundled with VS or install from https://cmake.org)
- Git (FetchContent pulls ViGEmClient automatically)

### Build steps
```powershell
cd "cpp"
cmake -B build -G "Visual Studio 17 2022" -A x64
cmake --build build --config Release
```

The binary will be at `cpp\build\Release\skilzz_gc_driver.exe`.

### Run
```powershell
# Normal mode (creates virtual Xbox 360 controller)
.\build\Release\skilzz_gc_driver.exe

# Test / calibration mode (prints raw HID bytes, no virtual controller)
.\build\Release\skilzz_gc_driver.exe --test
```

---

## Rust build (Windows, Linux, macOS)

### Tools needed
- Rust toolchain (https://rustup.rs)
- Platform-specific:
  - **Windows**: MSVC target (default with rustup)
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`)
  - **Linux**: `libudev-dev` (Debian/Ubuntu) or `systemd-devel` (Fedora)

### Build steps
```bash
cd rust
cargo build --release
```

Binary location:
- **Windows**: `rust\target\release\skilzz_gc_driver.exe`
- **macOS**: `rust/target/release/skilzz_gc_driver`
- **Linux**: `rust/target/release/skilzz_gc_driver`

### Run
```bash
# Normal mode (creates virtual gamepad)
./target/release/skilzz_gc_driver

# GUI mode (live controller visualizer + virtual gamepad)
./target/release/skilzz_gc_driver --gui

# Test mode (raw HID dump, no virtual controller)
./target/release/skilzz_gc_driver --test
```

### Quick launch (Linux/macOS)
```bash
# From the repo root — auto-builds if needed
./launch.sh         # normal mode
./launch.sh --gui   # GUI mode
./launch.sh --test  # test mode
```

---

## Calibration – verify button mapping

Before running in normal mode, confirm that button bits match your unit:

```powershell
# From the repo root
powershell -ExecutionPolicy Bypass -File diagnose_buttons.ps1
```

Press each GC button ONE AT A TIME and note which bit in byte 1 changes.
Then update the constants:

- **C++** → `cpp/src/gc_mapping.hpp`, namespace `GcBit`
- **Rust** → `rust/src/gc_mapping.rs`, module `gc_btn`

---

## Project structure

```
gamecube-adapter/
├── launch.sh                  quick launcher (Linux/macOS)
├── Launch GC Driver.bat       quick launcher (Windows)
├── diagnose_buttons.ps1       calibration tool (Windows)
├── read_hid.ps1               raw HID dump (Windows diagnostic)
├── BUILDING.md                this file
├── README.md
│
├── cpp/                       C++ implementation (Windows only)
│   ├── CMakeLists.txt
│   └── src/
│       ├── main.cpp           entry point + main loop
│       ├── hid_reader.hpp     Windows HID API wrapper
│       ├── gc_mapping.hpp     report parser + XInput mapping
│       └── vigem_output.hpp   ViGEm virtual controller wrapper
│
└── rust/                      Rust implementation (Windows, Linux, macOS)
    ├── Cargo.toml
    ├── assets/
    │   ├── gc_controller.png  NintendoSpy GCN Indigo skin (CC-licensed), macOS app icon
    │   └── skin.xml           NintendoSpy reference coordinates
    └── src/
        ├── main.rs            entry point, CLI flags, threading
        ├── hid_reader.rs      hidapi wrapper (cross-platform)
        ├── gc_mapping.rs      report parser + GamepadState mapping
        ├── rumble.rs          rumble strength → motor on/off, output report
        ├── gui.rs             eframe/egui live controller visualizer
        ├── gc_drawing.rs      vector GameCube controller (ported from Lichii, GPL)
        ├── gc_shapes.rs       controller outline coordinates (generated)
        └── output/
            ├── mod.rs         GamepadOutput trait + platform factory
            ├── windows.rs     ViGEm virtual Xbox 360 controller
            ├── linux.rs       uinput virtual gamepad
            └── macos.rs       IOKit IOHIDUserDevice virtual gamepad
```

---

## How it works

```
GC Adapter HID device  (8-byte input report @ VID_0B43 / PID_0005)
        │
        │  hidapi crate (IOHIDManager / hidraw / Win32 HID API)
        ▼
  hid_reader  ──►  GcRawReport { buttons, dpad, sticks, trigger }
        │
        │  gc_mapping (platform-agnostic)
        ▼
  GamepadState  { buttons, lx/ly, rx/ry, lt/rt }
        │
        │  Platform-specific output backend:
        │    Windows → ViGEm Bus (virtual Xbox 360)
        │    Linux   → uinput (virtual evdev gamepad)
        │    macOS   → IOHIDUserDevice (virtual HID gamepad)
        ▼
  Virtual Controller  ←── any game sees this as a standard gamepad
```

## Report format and rumble

The full input/output report layout (buttons, D-pad bitmask, both analog triggers in
byte 7, rumble on bit 0 of output byte 3) is documented in
[docs/PROTOCOL.md](docs/PROTOCOL.md).

## Known limitations

- **Analog triggers are 4-bit**: byte 7 carries L (high nibble) and R (low nibble),
  so each trigger has 16 steps.
- **Rumble is on/off**: the motor has no strength setting. The Rust driver emulates
  strength by switching it on for a share of the input reports; rumble is implemented on Windows only so far (see
  [docs/PROTOCOL.md](docs/PROTOCOL.md#porting-rumble) for Linux/macOS).
- **The C++ build** still uses the old mapping (hat-switch D-pad, swapped Z/L, single
  trigger) and has no rumble.
