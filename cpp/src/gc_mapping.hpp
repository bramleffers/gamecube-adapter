#pragma once
// gc_mapping.hpp
// Translates a raw GCRawReport into an XUSB_REPORT (Xbox 360 / XInput layout).
// All button bit positions are named constants – adjust them after running
// diagnose_buttons.ps1 if your unit differs.

#include "hid_reader.hpp"
#include <ViGEm/Client.h>   // for XUSB_REPORT / XUSB_GAMEPAD_* constants
#include <cstdint>
#include <algorithm>

// ─── Button bit positions (byte 1 of the HID report) ─────────────────────────
// Adjust these if diagnose_buttons.ps1 shows a different order.
namespace GcBit {
    constexpr uint8_t A      = 0;   // byte 1
    constexpr uint8_t B      = 1;
    constexpr uint8_t X      = 2;
    constexpr uint8_t Y      = 3;
    constexpr uint8_t Z      = 4;   // → mapped to XInput Right Shoulder
    constexpr uint8_t R_DIG  = 5;   // digital right trigger
    constexpr uint8_t L_DIG  = 6;   // digital left trigger  → XInput Left Shoulder
    constexpr uint8_t START  = 7;
}

// ─── D-pad hat switch values (byte 2, bits 3:0) ───────────────────────────────
// Encoding used by most single-port USB GC adapters.
// Neutral = any value ≥ 8 (often 0 or 0x0F depending on firmware).
namespace GcHat {
    constexpr uint8_t N       = 0;
    constexpr uint8_t NE      = 1;
    constexpr uint8_t E       = 2;
    constexpr uint8_t SE      = 3;
    constexpr uint8_t S       = 4;
    constexpr uint8_t SW      = 5;
    constexpr uint8_t W       = 6;
    constexpr uint8_t NW      = 7;
    constexpr uint8_t NEUTRAL = 8;   // also covers 0x0F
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

// GC trigger: uint8 0..255 → XInput trigger: uint8 0..255  (no change)
inline uint8_t TriggerToXInput(uint8_t raw) { return raw; }

// ─── Hat switch → XInput DPAD bitmask ────────────────────────────────────────
inline USHORT HatToXInput(uint8_t hat) {
    USHORT dpad = 0;
    switch (hat & 0x0F) {
        case GcHat::N:  dpad = XUSB_GAMEPAD_DPAD_UP;                              break;
        case GcHat::NE: dpad = XUSB_GAMEPAD_DPAD_UP   | XUSB_GAMEPAD_DPAD_RIGHT; break;
        case GcHat::E:  dpad = XUSB_GAMEPAD_DPAD_RIGHT;                           break;
        case GcHat::SE: dpad = XUSB_GAMEPAD_DPAD_DOWN  | XUSB_GAMEPAD_DPAD_RIGHT; break;
        case GcHat::S:  dpad = XUSB_GAMEPAD_DPAD_DOWN;                            break;
        case GcHat::SW: dpad = XUSB_GAMEPAD_DPAD_DOWN  | XUSB_GAMEPAD_DPAD_LEFT;  break;
        case GcHat::W:  dpad = XUSB_GAMEPAD_DPAD_LEFT;                            break;
        case GcHat::NW: dpad = XUSB_GAMEPAD_DPAD_UP   | XUSB_GAMEPAD_DPAD_LEFT;  break;
        default:        dpad = 0; break;   // neutral (8, 0xF, 0x0)
    }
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
//   GC L analog → XInput Left  Trigger  (0-255)
//   GC Left stick → XInput Left  Stick
//   GC C-stick   → XInput Right Stick
//   GC D-pad     → XInput D-pad
//
// NOTE: XInput Back / Left-Thumb / Right-Thumb have no natural GC equivalent.
//       They are left unmapped and can be assigned to combos later.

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
    x.wButtons |= HatToXInput(gc.dpad & 0x0F);

    // Analog sticks
    // Y-axis is inverted: GC 0x00 = full-up → XInput +32767
    x.sThumbLX = AxisToXInput(gc.left_x,    false);
    x.sThumbLY = AxisToXInput(gc.left_y,    true);   // inverted
    x.sThumbRX = AxisToXInput(gc.cstick_x,  false);
    x.sThumbRY = AxisToXInput(gc.cstick_y,  true);   // inverted

    // Triggers
    x.bLeftTrigger  = TriggerToXInput(gc.l_trigger);
    x.bRightTrigger = 0;   // this adapter exposes only one analog trigger

    return x;
}

// ─── Debug helper ─────────────────────────────────────────────────────────────
// Print a raw report as hex + decoded labels.  Call from main with --test flag.
#include <cstdio>
inline void PrintReport(const GCRawReport& r) {
    printf("RAW: %02X %02X %02X %02X %02X %02X %02X %02X\n",
           r.report_id, r.buttons, r.dpad,
           r.left_x, r.left_y, r.cstick_x, r.cstick_y, r.l_trigger);

    auto bit = [&](uint8_t b) -> char { return ((r.buttons >> b) & 1) ? '1' : '0'; };
    printf("  A=%c B=%c X=%c Y=%c Z=%c R=%c L=%c Start=%c\n",
           bit(GcBit::A), bit(GcBit::B), bit(GcBit::X), bit(GcBit::Y),
           bit(GcBit::Z), bit(GcBit::R_DIG), bit(GcBit::L_DIG), bit(GcBit::START));

    uint8_t hat = r.dpad & 0x0F;
    const char* hatNames[] = {"N","NE","E","SE","S","SW","W","NW","---"};
    printf("  Dpad=%s  LX=%3d LY=%3d  CX=%3d CY=%3d  LT=%3d\n",
           hat <= 8 ? hatNames[hat] : "---",
           r.left_x, r.left_y, r.cstick_x, r.cstick_y, r.l_trigger);
}
