# Skilzz GameCube USB Adapter Driver – Build Guide

## One-time prerequisites

### 1. ViGEm Bus Driver (required by both C++ and Rust builds)
Download and install from:
https://github.com/nefarius/ViGEmBus/releases
(pick the latest `.exe` installer)

---

## C++ build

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

## Rust build

### Tools needed
- Rust toolchain (https://rustup.rs)
  Make sure the `x86_64-pc-windows-msvc` target is installed (default on Windows).

### Build steps
```powershell
cd "rust"
cargo build --release
```

Binary: `rust\target\release\skilzz_gc_driver.exe`

### Run
```powershell
# Normal mode
.\target\release\skilzz_gc_driver.exe

# Test / calibration mode
.\target\release\skilzz_gc_driver.exe --test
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
Skilzz gamecube driver controller/
├── diagnose_buttons.ps1       calibration tool (run first!)
├── read_hid.ps1               raw HID dump (diagnostic)
├── BUILDING.md                this file
│
├── cpp/
│   ├── CMakeLists.txt
│   └── src/
│       ├── main.cpp           entry point + main loop
│       ├── hid_reader.hpp     Windows HID API wrapper
│       ├── gc_mapping.hpp     report parser + XInput mapping
│       └── vigem_output.hpp   ViGEm virtual controller wrapper
│
└── rust/
    ├── Cargo.toml
    └── src/
        ├── main.rs            entry point + main loop
        ├── hid_reader.rs      hidapi wrapper
        ├── gc_mapping.rs      report parser + XInput mapping
        └── vigem_output.rs    vigem-client wrapper
```

---

## How it works

```
GC Adapter HID device  (8-byte input report @ VID_0B43 / PID_0005)
        │
        │  Windows HID API / hidapi crate
        ▼
  hid_reader  ──►  GcRawReport { buttons, dpad, sticks, trigger }
        │
        │  gc_mapping
        ▼
  XInputReport / XGamepad  { wButtons, triggers, thumb_lx/ly/rx/ry }
        │
        │  ViGEm Bus Driver (kernel) + ViGEmClient (user-mode)
        ▼
  Virtual Xbox 360 Controller  ←── any game sees this as a standard pad
```

## Known limitations

- **One analog trigger channel**: the adapter exposes only `l_trigger` (byte 7).
  The R trigger is mapped from the digital `R_dig` bit only.
  If byte 7 encodes both triggers as 4-bit nibbles on your unit, update
  `MapGcToXInput` / `map_gc_to_xinput` accordingly after running `diagnose_buttons.ps1`.

- **No rumble**: the output report (5 bytes) is not yet decoded.
  Add rumble by writing to the device via `HidReader::WriteReport` / `HidDevice::write`.
