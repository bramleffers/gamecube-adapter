# Skilzz GameCube USB Adapter Driver

Use a **Nintendo GameCube controller** on any modern game — Windows, macOS, and Linux.
No Dolphin, no special config. Just plug in the Skilzz adapter and play.

![GameCube controller with Skilzz adapter](img/Skillzz%20Gamecube%20adapter%20-%205.jpeg)

---

## What is this?

The **Skilzz GameCube USB Adapter** is a third-party USB bridge that lets you plug a
standard GameCube controller into any computer. This driver reads the adapter's raw
HID reports and creates a **virtual gamepad** that the OS and games see as a standard
controller — no emulator required.

| | |
|---|---|
| ![GameCube controller](img/Skillzz%20Gamecube%20adapter%20-%204.jpeg) | ![Skilzz adapter](img/Skillzz%20Gamecube%20adapter%20-%205.jpeg) |
| *Nintendo GameCube controller* | *Skilzz USB adapter (translucent blue)* |

---

## Hardware

The adapter uses a **Cypress CY7C63001A-PC** USB controller — a low-speed USB 1.1
microcontroller that translates the GameCube controller's proprietary serial protocol
into standard 8-byte HID reports over USB.

| | |
|---|---|
| ![PCB front — Cypress CY7C63001A-PC](img/Skillzz%20Gamecube%20adapter%20-%201.jpeg) | ![PCB back — solder side](img/Skillzz%20Gamecube%20adapter%20-%202.jpeg) |
| *PCB front — Cypress CY7C63001A-PC chip, crystal, passives* | *PCB back — through-hole solder joints* |

![PCB side angle](img/Skillzz%20Gamecube%20adapter%20-%203.jpeg)

**Adapter specs:**
- **USB ID:** VID `0x0B43` / PID `0x0005`
- **Controller:** Cypress CY7C63001A-PC (USB 1.1 low-speed)
- **Report rate:** ~125 Hz (8 ms interval)
- **Report size:** 8 bytes (report ID + 7 data bytes)
- **Connector:** GameCube controller port → USB-A

---

## Platform support

| Platform | HID Reading | Virtual Gamepad | GUI Visualizer |
|----------|-------------|-----------------|----------------|
| Windows  | Win32 HID API | ViGEm (Xbox 360) | egui/eframe |
| macOS    | IOHIDManager | IOHIDUserDevice | egui/eframe |
| Linux    | hidraw | uinput | egui/eframe |

---

## Quick start

### Windows

1. Install **ViGEm Bus Driver** (one-time):
   <https://github.com/nefarius/ViGEmBus/releases>

2. Double-click **`Launch GC Driver.bat`** before starting your game.

3. The driver creates a virtual Xbox 360 controller.
   Any XInput game (FlatOut 2, most Steam games) will detect it automatically.

**Build from source (optional):**
```
cd rust
cargo build --release
```

### macOS

#### Prerequisites (one-time setup)

```bash
# 1. Install Xcode Command Line Tools (provides system headers + linker)
xcode-select --install

# 2. Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

#### Permissions

The virtual gamepad requires **Input Monitoring** permission:
**System Settings → Privacy & Security → Input Monitoring → add Terminal** (or iTerm/Alacritty)

Without this, the driver falls back to GUI-only mode (HID reading + visualizer still work).

#### Running

```bash
# Build + run (first time builds ~1 min)
bash launch.sh

# GUI mode (visualizer + virtual gamepad):
bash launch.sh --gui

# Test mode (raw HID dump):
bash launch.sh --test
```

### Linux

#### Prerequisites (one-time setup)

```bash
# 1. Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# 2. Install hidapi/libusb dev headers
sudo apt install libhidapi-dev libudev-dev    # Debian/Ubuntu
sudo dnf install hidapi-devel systemd-devel   # Fedora

# 3. Allow uinput access (no root needed after this + re-login)
sudo usermod -aG input $USER
echo 'KERNEL=="uinput", GROUP="input", MODE="0660"' \
  | sudo tee /etc/udev/rules.d/99-uinput.rules
sudo udevadm control --reload-rules && sudo udevadm trigger

# 4. Allow hidraw access to the adapter (no root for HID either)
echo 'SUBSYSTEM=="hidraw", ATTRS{idVendor}=="0b43", ATTRS{idProduct}=="0005", MODE="0666"' \
  | sudo tee /etc/udev/rules.d/99-gc-adapter.rules
sudo udevadm control --reload-rules && sudo udevadm trigger

# Log out and back in so group membership takes effect.
```

#### Running

```bash
# Build + run (first time builds ~1 min)
bash launch.sh

# Or run directly after building:
./rust/target/release/skilzz_gc_driver

# GUI mode:
./rust/target/release/skilzz_gc_driver --gui

# Test mode (raw HID dump — no virtual gamepad needed):
./rust/target/release/skilzz_gc_driver --test
```

#### Steam / games

The virtual device appears under `/dev/input/eventN` as a standard Linux
gamepad.  SDL2 (which Steam and most modern Linux games use) picks it up
automatically.  In Steam, go to **Big Picture → Controller Settings** and
enable **Generic Gamepad Support** if needed.

---

## CLI flags

| Flag        | Effect                                           |
|-------------|--------------------------------------------------|
| *(none)*    | Normal mode — virtual gamepad, runs until Ctrl-C |
| `--gui`     | Opens the live egui controller visualizer        |
| `--test`    | Prints raw HID bytes to stdout (no virtual pad)  |
| `--version` | Print version and exit                           |
| `--help`    | Print help message                               |

---

## GUI visualizer

Run with `--gui` to open a window showing the controller state in real time.

- A vector GameCube controller lights up every button, the D-pad and both
  trigger clicks, moves both sticks, and pushes the L/R triggers down with the
  analog value (percentages top-left and top-right).
- The controller drawing is ported from the input preview of the
  [Lichii](https://gitlab.com/FermataRest/Lichii) emulator (Eden / yuzu, GPL).
- The bottom bar shows rumble: motor state, the strength the game asks for, and a
  **Hold to rumble** button with a strength slider. The drawing shakes while the
  motor runs.

---

## Architecture

```
Physical hardware
  └─ Skilzz USB Adapter  (Cypress CY7C63001A-PC, VID 0x0B43 / PID 0x0005)
       │   8-byte HID report @ ~125 Hz
       ▼
rust/src/hid_reader.rs       Opens device, reads reports, handles platform byte quirks
       │   GcRawReport { buttons, dpad, left_x, left_y, cstick_x, cstick_y, l_trigger }
       ▼
rust/src/gc_mapping.rs       Translates GcRawReport → GamepadState (platform-agnostic)
       │   GamepadState { buttons: u16, lx, ly, rx, ry: i16, lt, rt: u8 }
       ▼
rust/src/output/             Platform virtual gamepad backends
  ├─ windows.rs   ──► ViGEm Bus → virtual Xbox 360 controller
  ├─ linux.rs     ──► Linux uinput → /dev/input/eventN
  └─ macos.rs     ──► IOKit IOHIDUserDevice → virtual HID gamepad

rust/src/gui.rs              egui/eframe live visualizer (all platforms)
  └─ gc_drawing.rs           vector controller drawing (coordinates in gc_shapes.rs)
```

### Button mapping

| GameCube    | XInput / Linux     |
|-------------|--------------------|
| A           | A (south)          |
| B           | B (east)           |
| X           | X (north)          |
| Y           | Y (west)           |
| Z           | Right Shoulder RB  |
| L (digital) | Left Shoulder LB   |
| R (digital) | Right Thumb click  |
| Start       | Start              |
| L analog    | Left Trigger (0-255)|
| R analog    | Right Trigger (0-255)|
| Left stick  | Left Stick         |
| C-stick     | Right Stick        |
| D-pad       | D-pad              |

### HID report layout (8 bytes)

| Byte | Field      | Notes                                       |
|------|------------|---------------------------------------------|
| 0    | Report ID  | 0x00 (stripped by macOS/some Windows backends → 7 bytes) |
| 1    | Buttons    | A=b0 B=b1 X=b2 Y=b3 L_dig=b4 R_dig=b5 Z=b6 Start=b7 |
| 2    | D-pad      | bitmask: Left=0x01 Right=0x02 Down=0x04 Up=0x08; 0x00=neutral |
| 3    | Left X     | 0x00=left  0x80=centre  0xFF=right          |
| 4    | Left Y     | 0x00=up    0x80=centre  0xFF=down (inverted) |
| 5    | C-stick X  | same scale                                  |
| 6    | C-stick Y  | same scale (inverted)                        |
| 7    | Triggers   | high nibble = L, low nibble = R (0x0–0xF each) |

Full reference, including the rumble output report: [docs/PROTOCOL.md](docs/PROTOCOL.md).

---

## Repository layout

```
README.md
BUILDING.md                 Detailed build guide
CHANGELOG.md                Version history
LICENSE                     GPL-3.0 license
Launch GC Driver.bat        Windows launcher
launch.sh                   Linux / macOS launcher
img/                        Hardware reference photos
.github/workflows/ci.yml    CI (GitHub Actions)
rust/
  Cargo.toml
  src/
    main.rs                 Entry point, CLI flags, thread setup
    hid_reader.rs           HID device open + report parsing (+ tests)
    gc_mapping.rs           GcRawReport → GamepadState mapping (+ tests)
    gui.rs                  egui/eframe visualizer + rumble bar
    gc_drawing.rs           vector GameCube controller (ported from Lichii)
    gc_shapes.rs            controller outline coordinates (generated)
    rumble.rs               rumble strength → motor on/off, output report
    output/
      mod.rs                GamepadOutput trait + platform factory
      windows.rs            ViGEm (Windows)
      linux.rs              uinput (Linux)
      macos.rs              IOKit IOHIDUserDevice (macOS) (+ tests)
  assets/
    gc_controller.png       NintendoSpy GCN Indigo skin (CC licensed), macOS app icon
    skin.xml                NintendoSpy button coordinate reference
cpp/
  CMakeLists.txt
  src/                      C++ implementation (Windows only)
  test/
    test_gc_mapping.cpp     42 portable unit tests
```

---

## Testing

### Rust tests

```bash
cd rust
cargo test
```

Tests cover:
- Axis conversion (center, extremes, inversion, clamping, symmetry)
- Hat switch / D-pad translation (all 8 directions + neutral)
- Full GC → GamepadState mapping (every button, sticks, triggers)
- macOS HID report builder (byte layout, endianness, Y-axis negation)
- Constant consistency (XInput bit positions, no overlap, gc_btn uniqueness)
- Struct parsing (`GcRawReport::from_bytes`, defaults)

### C++ tests (42 tests)

```bash
# Cross-platform (no Windows SDK required):
cd cpp/test
g++ -std=c++17 -Wall -Wextra -Werror -o test_gc_mapping test_gc_mapping.cpp
./test_gc_mapping

# Via CMake (Windows):
cd cpp
cmake -B build -G "Visual Studio 17 2022" -A x64
cmake --build build --config Release
ctest --test-dir build -C Release
```

Tests cover the same mapping logic as Rust: axis conversion, hat switch, full
mapping, struct layout, and constant validation.

---

## Known limitations

- **4-bit analog triggers**: byte 7 carries both triggers, 16 steps each.
- **Rumble is on/off** in hardware; strength is emulated. Rumble works on Windows
  only so far (see [docs/PROTOCOL.md](docs/PROTOCOL.md#porting-rumble)).
- **The C++ build** still uses the old mapping and has no rumble.

## License

GPL-3.0-or-later — see [LICENSE](LICENSE).

The controller drawing in `rust/src/gc_drawing.rs` and `rust/src/gc_shapes.rs` is
ported from [Lichii](https://gitlab.com/FermataRest/Lichii)
(Copyright 2020 yuzu Emulator Project, Copyright 2026 Eden Emulator Project), which is
licensed GPL-3.0-or-later. Versions up to 1.2.0 of this project were released under MIT.

## Contributing

PRs welcome — especially:
- Adapter support for other GC USB adapters (different VID/PID)
- Button remapping config file
- Rumble / force feedback support
