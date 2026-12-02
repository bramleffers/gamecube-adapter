#pragma once
// gc_mapping.hpp
// Translates a raw GCRawReport into an XUSB_REPORT (Xbox 360 / XInput layout).
// All button bit positions are named constants – adjust them after running
// diagnose_buttons.ps1 if your unit differs.
//
// On Windows the XUSB_* types come from ViGEm. The unit tests (any OS) define
// GC_PORTABLE_TYPES plus USHORT, XUSB_REPORT and the XUSB_GAMEPAD_* constants
// first, so they build without the ViGEm SDK.

#include "gc_report.hpp"
#if defined(_WIN32) && !defined(GC_PORTABLE_TYPES)
#include <Windows.h>
#include <ViGEm/Client.h>   // for XUSB_REPORT / XUSB_GAMEPAD_* constants
#endif
#include <cstdint>
#include <cstdio>
#include <algorithm>

// ─── Button bit positions (byte 1 of the HID report) ─────────────────────────
// Measured on the Skilzz adapter 2026-11-20: the L/R clicks only set at the end
// of the analog travel; Z comes on its own. Z and L_DIG used to be swapped.
namespace GcBit {
    constexpr uint8_t A      = 0;   // byte 1
    constexpr uint8_t B      = 1;
    constexpr uint8_t X      = 2;
    constexpr uint8_t Y      = 3;
    constexpr uint8_t L_DIG  = 4;   // digital L click → XInput Left Shoulder
    constexpr uint8_t R_DIG  = 5;   // digital R click → XInput Right Thumb
    constexpr uint8_t Z      = 6;   // → XInput Right Shoulder
    constexpr uint8_t START  = 7;
}

// ─── D-pad bits (byte 2) ──────────────────────────────────────────────────────
// One bit per direction, 0x00 = released, a diagonal sets two bits.
namespace GcDpad {
    constexpr uint8_t LEFT  = 0x01;
    constexpr uint8_t RIGHT = 0x02;
    constexpr uint8_t DOWN  = 0x04;
    constexpr uint8_t UP    = 0x08;
}

// ─── Axis helpers ─────────────────────────────────────────────────────────────
// GC raw axis:  uint8  0..255, centre = 0x80 (128)
// XInput axis:  int16  -32768..+32767, centre = 0

inline int16_t AxisToXInput(uint8_t raw, bool invert = false) {
    int val = static_cast<int>(raw) - 128;          // -128 .. +127
    if (invert) val = -val;
    // Scale to int16: multiply by 258 ≈ 32767/127
    val = val * 258;
    return static_cast<int16_t>(std::clamp(val, -32768, 32767));
}

// ─── D-pad bits → XInput DPAD bitmask ────────────────────────────────────────
inline USHORT DpadToXInput(uint8_t bits) {
    USHORT dpad = 0;
    if (bits & GcDpad::UP)    dpad |= XUSB_GAMEPAD_DPAD_UP;
    if (bits & GcDpad::DOWN)  dpad |= XUSB_GAMEPAD_DPAD_DOWN;
    if (bits & GcDpad::LEFT)  dpad |= XUSB_GAMEPAD_DPAD_LEFT;
    if (bits & GcDpad::RIGHT) dpad |= XUSB_GAMEPAD_DPAD_RIGHT;
    return dpad;
}

// ─── Main mapping function ────────────────────────────────────────────────────
// GameCube → Xbox 360 layout:
//   GC A        → XInput A
//   GC B        → XInput B
//   GC X        → XInput X
//   GC Y        → XInput Y
//   GC Z        → XInput Right Shoulder (RB)
//   GC L (dig)  → XInput Left Shoulder  (LB)
//   GC R (dig)  → XInput Right Thumb    (click) — no perfect analogue
//   GC Start    → XInput Start
//   GC L analog → XInput Left  Trigger  (0-255, from 16 steps)
//   GC R analog → XInput Right Trigger  (0-255, from 16 steps)
//   GC Left stick → XInput Left  Stick
//   GC C-stick   → XInput Right Stick
//   GC D-pad     → XInput D-pad
//
// NOTE: XInput Back / Left-Thumb have no natural GC equivalent and stay unmapped.

inline XUSB_REPORT MapGcToXInput(const GCRawReport& gc) {
    XUSB_REPORT x{};

    const uint8_t btn = gc.buttons;
    auto bit = [&](uint8_t b) -> bool { return (btn >> b) & 1; };

    // Face buttons
    if (bit(GcBit::A))     x.wButtons |= XUSB_GAMEPAD_A;
    if (bit(GcBit::B))     x.wButtons |= XUSB_GAMEPAD_B;
    if (bit(GcBit::X))     x.wButtons |= XUSB_GAMEPAD_X;
    if (bit(GcBit::Y))     x.wButtons |= XUSB_GAMEPAD_Y;

    // Shoulder / Z
    if (bit(GcBit::Z))     x.wButtons |= XUSB_GAMEPAD_RIGHT_SHOULDER;
    if (bit(GcBit::L_DIG)) x.wButtons |= XUSB_GAMEPAD_LEFT_SHOULDER;
    if (bit(GcBit::R_DIG)) x.wButtons |= XUSB_GAMEPAD_RIGHT_THUMB;   // best fit

    // Start (GameCube has no Select/Back)
    if (bit(GcBit::START)) x.wButtons |= XUSB_GAMEPAD_START;

    // D-pad
    x.wButtons |= DpadToXInput(gc.dpad);

    // Analog sticks
    // Y-axis is inverted: GC 0x00 = full-up → XInput +32767
    x.sThumbLX = AxisToXInput(gc.left_x,    false);
    x.sThumbLY = AxisToXInput(gc.left_y,    true);   // inverted
    x.sThumbRX = AxisToXInput(gc.cstick_x,  false);
    x.sThumbRY = AxisToXInput(gc.cstick_y,  true);   // inverted

    // Triggers: both analog, one nibble each
    x.bLeftTrigger  = gc.LAnalog();
    x.bRightTrigger = gc.RAnalog();

    return x;
}

// ─── Debug helper ─────────────────────────────────────────────────────────────
// Print a raw report as hex + decoded labels.  Call from main with --test flag.
inline void PrintReport(const GCRawReport& r) {
    printf("RAW: %02X %02X %02X %02X %02X %02X %02X %02X\n",
           r.report_id, r.buttons, r.dpad,
           r.left_x, r.left_y, r.cstick_x, r.cstick_y, r.triggers);

    auto bit = [&](uint8_t b) -> char { return ((r.buttons >> b) & 1) ? '1' : '0'; };
    printf("  A=%c B=%c X=%c Y=%c Z=%c R=%c L=%c Start=%c\n",
           bit(GcBit::A), bit(GcBit::B), bit(GcBit::X), bit(GcBit::Y),
           bit(GcBit::Z), bit(GcBit::R_DIG), bit(GcBit::L_DIG), bit(GcBit::START));

    char dpad[5] = {0};
    int n = 0;
    if (r.dpad & GcDpad::UP)    dpad[n++] = 'U';
    if (r.dpad & GcDpad::DOWN)  dpad[n++] = 'D';
    if (r.dpad & GcDpad::LEFT)  dpad[n++] = 'L';
    if (r.dpad & GcDpad::RIGHT) dpad[n++] = 'R';
    if (n == 0) dpad[0] = '-';
    printf("  Dpad=%s  LX=%3d LY=%3d  CX=%3d CY=%3d  LT=%3d RT=%3d\n",
           dpad, r.left_x, r.left_y, r.cstick_x, r.cstick_y,
           r.LAnalog(), r.RAnalog());
}
