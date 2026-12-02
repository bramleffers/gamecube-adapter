# Skilzz GameCube USB Adapter – HID protocol

Reference for every platform backend (Windows, Linux, macOS). All values below were
measured on a real adapter with a first-party GameCube controller.

## Device

| Property            | Value                                   |
|---------------------|-----------------------------------------|
| USB ID              | `0B43:0005`                             |
| HID usage           | Generic Desktop (0x01) / Joystick (0x04) |
| Input report        | 8 bytes (report ID `0x00` + 7 data bytes), ~125 Hz |
| Output report       | 5 bytes (report ID `0x00` + 4 data bytes) |
| Feature report      | none                                    |

Report ID handling differs per platform: hidapi on Windows may return 8 bytes (with
the report ID) or 7 bytes (without); macOS always strips it. See
`HidReader::read_report` in `rust/src/hid_reader.rs`.

## Report rate

Measured on Windows (2026-12-02): with the controller untouched the adapter sent
**21 input reports in 3 s (~7/s)**, all identical. While sticks or buttons move it
sends ~125/s. So "no report" does not mean "no change" and does not mean "gone":

- Read with a short timeout (`HidReader::poll_report(device, ms)` → `Report` /
  `Idle` / `Disconnected`) and keep the last report as the current state.
- Anything timed (rumble steps, button hold timers) must run on a clock, never count
  reports. Counting reports made a 300 ms hold take ~5 s when idle.

Measured on macOS (2026-12-02, MacBook Pro M2 Max, via a USB-C hub): **46 identical
idle reports in 6.9 s (~6.6/s)**, the same as Windows.

Linux (hidraw) is not measured yet; the code works either way, but it is worth one
measurement per platform.

## Input report (adapter → host)

Idle: `00 00 00 80 80 80 80 00`

| Byte | Content        | Encoding |
|------|----------------|----------|
| 0    | Report ID      | always `0x00` |
| 1    | Buttons        | bitmask, see below |
| 2    | D-pad          | bitmask, see below; `0x00` = nothing pressed |
| 3    | Main stick X   | `0x00` left · `0x80` centre · `0xFF` right |
| 4    | Main stick Y   | `0x00` up · `0x80` centre · `0xFF` down |
| 5    | C-stick X      | same as byte 3 |
| 6    | C-stick Y      | same as byte 4 |
| 7    | Analog L and R | high nibble = L, low nibble = R, each `0x0`–`0xF` |

### Byte 1 – buttons

| Bit | Mask   | Button |
|-----|--------|--------|
| 0   | `0x01` | A |
| 1   | `0x02` | B |
| 2   | `0x04` | X |
| 3   | `0x08` | Y |
| 4   | `0x10` | L click (trigger pressed all the way) |
| 5   | `0x20` | R click (trigger pressed all the way) |
| 6   | `0x40` | Z |
| 7   | `0x80` | Start |

### Byte 2 – D-pad

A plain bitmask, **not** a hat switch. Diagonals set two bits.

| Mask   | Direction |
|--------|-----------|
| `0x01` | Left  |
| `0x02` | Right |
| `0x04` | Down  |
| `0x08` | Up    |

Examples: Down+Right = `0x06`, Down+Left = `0x05`.

### Byte 7 – analog triggers

Both triggers share one byte at 4-bit resolution.

| Value | Meaning |
|-------|---------|
| `F0`  | L fully pressed, R released |
| `0F`  | L released, R fully pressed |
| `B5`  | L at 11/15, R at 5/15 |

Scale a nibble to 0–255 with `nibble * 17`.

## Output report (host → adapter): rumble

| Byte | Content |
|------|---------|
| 0    | Report ID `0x00` |
| 1    | unused |
| 2    | unused |
| 3    | **bit 0 = motor on/off** |
| 4    | unused |

Motor on: `00 00 00 01 00` · motor off: `00 00 00 00 00`

Measured (each pattern held 2 s):

| Report           | Vibrates |
|------------------|----------|
| `00 00 00 01 00` | yes |
| `00 00 00 FF 00` | yes |
| `00 00 00 20 00`, `40`, `80`, `C0` | no (bit 0 clear) |
| `00 00 00 00 FF` | no |
| `00 01 00 00 00`, `00 00 01 00 00` | no |

The byte value does not set the strength. Like the original console, the motor is
either on or off.

### Rumble strength

Games ask for a strength between 0 and 255 (two motors on Xbox; use the larger).
The driver turns that into a fast on/off pattern:

1. Decide on/off **once every 8 ms on a fixed clock** (`Ticker`), not once per input
   report: the adapter sends ~125 reports/s only while input changes and about 7/s
   when the controller is idle (see [Report rate](#report-rate)).
2. Spread the on-steps evenly with an accumulator: add `level` each step; when the
   total reaches 255, the motor is on for that step and 255 is subtracted.
   50 % gives on/off/on/off, 25 % gives one on-step in four.
3. `level = 0` → always off (and reset the accumulator); `level ≥ 250` → always on.
4. Send an output report **only when the on/off state changes**.
5. Always send motor-off when the driver exits or the adapter disconnects.

The motor's inertia turns the fast pattern into a weaker, steady vibration. A slower
fixed 48 ms window was tried first and felt like separate pulses at lower strengths.

Reference implementation: `rust/src/rumble.rs` (`Modulator`, `RumbleSync`).

## Mapping to a virtual gamepad

What the Windows backend (ViGEm, virtual Xbox 360 pad) sends. Other platforms should
expose the same controls.

| GameCube               | Xbox 360 / XInput |
|------------------------|-------------------|
| A / B / X / Y          | A / B / X / Y |
| Z                      | RB |
| Start                  | Start |
| L analog / L click     | LT / LB |
| R analog / R click     | RT / right-stick click |
| D-pad                  | D-pad |
| Main stick             | Left stick (Y inverted: up = positive) |
| C-stick                | Right stick (Y inverted) |
| Rumble request         | motor on/off pattern (above) |

Shared code that every backend can reuse:

- `rust/src/gc_mapping.rs` – input report → `GamepadState`
- `rust/src/rumble.rs` – strength → motor on/off, output report

## Porting rumble

Each backend implements `GamepadOutput::rumble_level()` (0–255). The HID thread
already passes that value to `RumbleSync`, so a backend only has to **receive the
game's rumble request**.

| Platform | Receive the game's request | Status |
|----------|----------------------------|--------|
| Windows  | ViGEm notification (`request_notification`, feature `unstable_xtarget_notification`) → `max(large_motor, small_motor)` | done |
| Linux    | uinput device with `EV_FF` + `FF_RUMBLE` (16 effect slots); a reader thread answers `UI_FF_UPLOAD` / `UI_FF_ERASE`, keeps each effect's magnitude, and on `EV_FF` play/stop reports `max(strong, weak) >> 8` while the effect plays (`replay.length` / `delay` / repeat count respected). Bookkeeping: `rumble.rs` `FfEffects` | done (tested against the kernel, 2026-12-02) |
| macOS    | virtual device needs an output report in its HID descriptor and a set-report callback on the `IOHIDUserDevice`; turn the received report into a 0–255 level | to do (virtual output itself is not done yet; rumble to the adapter from the GUI works) |

Writing the output report to the adapter goes through hidapi (`HidDevice::write` with
the 5-byte report) on every platform. Verified on Windows and macOS (2026-12-02: GUI
**Hold to rumble** and the test-strength slider work, no Input Monitoring permission
needed). On Linux the user needs write access to the adapter's hidraw node (same udev
rule as for reading).

### What is already shared (no platform work)

All of this lives in cross-platform code and runs on Linux and macOS as soon as the
driver builds there:

| Piece | Where | Notes |
|-------|-------|-------|
| Strength → on/off pattern | `rumble.rs` `Modulator`, `RumbleSync` | per 8 ms tick |
| Steady 8 ms clock | `rumble.rs` `Ticker` + `HidReader::poll_report` | used by both the normal loop and the GUI's HID thread in `main.rs` |
| Controller test (GUI): hold A = rumble, hold L / R ≥ 300 ms = weaker / stronger (0→100 % in 2 s) | `rumble.rs` `PadTest`, called from the GUI HID thread | time based; L/R count as held when clicked or pressed ≥ 12/15 |
| GUI rumble bar: motor state, "Intensity now", game %, test strength, Hold to rumble, Controller test checkbox | `gui.rs` | motor state counts on-steps between frames (`RumbleShared::on_steps`) |
| Vector controller drawing, idle repaint at 20 fps / 60 fps while busy | `gui.rs`, `gc_drawing.rs` | GUI idle CPU went from ~55 % to ~2 % of a core on Windows |

### Plan per platform

**Linux**

Done 2026-12-02 on Debian 13 (Proxmox host, kernel 7.0.14):

1. ~~Build on Linux and run the unit tests (`cargo test`).~~ Builds without warnings;
   all tests pass.
2. Measure the idle report rate. **Still to do**: needs the adapter on a Linux
   machine (it was on the Mac during this test).
3. GUI controller test (hold A, hold L / R) and the rumble bar. **Still to do**, same
   reason; the GUI code is shared with Windows and macOS, where it works.
4. ~~Game rumble~~ in `output/linux.rs`: the uinput device advertises `FF_RUMBLE`, the
   fd is non-blocking, and a thread `poll()`s it and handles uploads, erases and
   `EV_FF` play/stop. The game is never left waiting on an upload.
5. ~~Test with `fftest`~~: `fftest /dev/input/eventN` on the running driver lists
   "Rumble" with 16 simultaneous effects; both rumble effects upload (other effect
   types are refused by the kernel). End to end test that acts as a game
   (upload, play, update while playing, stop, `replay.length`, erase):

   ```
   sudo cargo test -- --ignored uinput_ff
   ```

   Remaining: one real game (SDL) with the adapter attached.

**macOS**

1. ~~Build and run `cargo test`; measure the idle report rate.~~ Done 2026-12-02:
   92/92 tests pass, idle rate ~6.6/s.
2. ~~GUI controller test as for Linux.~~ Done 2026-12-02: Hold to rumble and the
   strength slider work (steady, weaker vibration at lower strengths). Writing the
   output report goes through IOHIDManager via hidapi and needs no Input Monitoring.
3. Game rumble (still to do) depends on the virtual gamepad first: `output/macos.rs`
   (`IOHIDUserDevice`) must work as an input device. Then add an output report to its
   HID descriptor, register a set-report callback, and turn the received report into a
   0–255 level for `rumble_level()`. Whether games on macOS send rumble to a generic
   HID gamepad at all (GameController framework) still needs checking.

## How to re-measure

- `skilzz_gc_driver --test` prints every input report (raw bytes + decoded buttons,
  D-pad and both trigger values).
- The GUI (`--gui`) has a rumble bar at the bottom: motor state, the intensity being
  sent right now (and what the game asks for), and a **Hold to rumble** button with a
  test-strength slider.
- With **Controller test** on (GUI only), hold **A** on the controller to rumble at the
  test strength, hold **L** to lower it and **R** to raise it (after ~300 ms, then
  0→100 % in about 2 s). Turn it off while playing if A should not rumble.
