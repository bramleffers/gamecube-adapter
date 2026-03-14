# Skilzz GameCube USB Adapter Driver

Reads a **Gamecube USB Adaptor** (VID `0x0B43` / PID `0x0005`) and presents
it to the OS as a standard gamepad, so any game that supports a controller
works out of the box — no Dolphin, no special config.

---

## Architecture overview

```
Physical hardware
  └─ Gamecube USB Adaptor  (VID 0x0B43 / PID 0x0005)
       │   8-byte HID report @ ~125 Hz
       ▼
rust/src/hid_reader.rs       Opens device, reads reports, handles 7/8-byte quirk
       │   GcRawReport { buttons, dpad, left_x, left_y, cstick_x, cstick_y, l_trigger }
       ▼
rust/src/gc_mapping.rs       Translates GcRawReport → GamepadState (platform-agnostic)
       │   GamepadState { buttons: u16, lx, ly, rx, ry: i16, lt, rt: u8 }
       ▼
rust/src/output/             Platform virtual gamepad backends
  ├─ windows.rs   ──► ViGEm Bus → virtual Xbox 360 controller
  ├─ linux.rs     ──► Linux uinput → /dev/input/eventN  (SDL2 / Steam / games see it as a gamepad)
  └─ macos.rs     ──► IOKit IOHIDUserDevice → virtual HID gamepad

rust/src/gui.rs              egui/eframe live visualizer (all platforms)
  └─ overlay_config.cfg      persisted stick-position calibration (next to exe)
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
| L analog    | Left Trigger (0–255)|
| Left stick  | Left Stick         |
| C-stick     | Right Stick        |
| D-pad       | D-pad              |

### HID report layout (8 bytes)

| Byte | Field      | Notes                                       |
|------|------------|---------------------------------------------|
| 0    | Report ID  | 0x00 (may be stripped by OS HID layer → 7 bytes) |
| 1    | Buttons    | A=b0 B=b1 X=b2 Y=b3 Z=b4 R_dig=b5 L_dig=b6 Start=b7 |
| 2    | D-pad hat  | 0=N 1=NE 2=E 3=SE 4=S 5=SW 6=W 7=NW ≥8=neutral |
| 3    | Left X     | 0x00=left  0x80=centre  0xFF=right          |
| 4    | Left Y     | 0x00=up    0x80=centre  0xFF=down (inverted)|
| 5    | C-stick X  | same scale                                  |
| 6    | C-stick Y  | same scale (inverted)                       |
| 7    | L trigger  | 0x00=off → 0xFF=full                        |

---

## Platform setup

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

---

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

#### Games / SDL2

The driver creates a virtual HID gamepad via `IOHIDUserDevice`.
SDL2-based games (Steam, most emulators) detect it automatically.
You may need to configure button mappings in-game on first use.

---

## CLI flags

| Flag     | Effect                                           |
|----------|--------------------------------------------------|
| *(none)* | Normal mode — virtual gamepad, runs until Ctrl-C |
| `--gui`  | Opens the live egui controller visualizer        |
| `--test` | Prints raw HID bytes to stdout (no virtual pad)  |

---

## GUI visualizer

Run with `--gui` to open a window showing the controller state in real time.

- Click **⚙** (top-right corner) to open the **Overlay Adjust** panel.
- Drag sliders to correct stick-dot positions if they look off.
- Click **Save** (or just close the window) — settings persist to
  `gc_overlay.cfg` next to the executable.

---

## Repository layout

```
README.md
Launch GC Driver.bat        Windows launcher
launch.sh                   Linux / macOS launcher
rust/
  Cargo.toml
  src/
    main.rs                 Entry point, CLI flags, thread setup
    hid_reader.rs           HID device open + report parsing
    gc_mapping.rs           GcRawReport → GamepadState mapping
    gui.rs                  egui/eframe visualizer + overlay calibration
    output/
      mod.rs                GamepadOutput trait + platform factory
      windows.rs            ViGEm (Windows)
      linux.rs              uinput (Linux)
      macos.rs              IOKit IOHIDUserDevice (macOS)
    vigem_output.rs         Deprecated — safe to delete
  assets/
    gc_controller.png       NintendoSpy GCN Indigo skin (CC licensed)
    skin.xml                Button coordinate reference
```

---

## Contributing

PRs welcome — especially:
- Adapter support for other GC USB adapters (different VID/PID)
- Button remapping config file
- Rumble / force feedback support
