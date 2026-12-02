#pragma once
// gc_report.hpp
// The adapter's 8-byte HID input report. No Windows headers, so the mapping in
// gc_mapping.hpp and its unit tests build on any OS.

#include <cstdint>

// Layout measured on the Skilzz adapter (2026-11-20) and confirmed by its HID
// report descriptor (12 buttons, axes X/Y/Rz/Z, then Rx/Ry as 4-bit values):
//
//  Byte 0  Report ID     always 0x00
//  Byte 1  Buttons       A=b0 B=b1 X=b2 Y=b3 L_dig=b4 R_dig=b5 Z=b6 Start=b7
//  Byte 2  D-pad bits    Left=0x01 Right=0x02 Down=0x04 Up=0x08 (HID buttons 9-12)
//                        0x00 = released, a diagonal sets two bits. Not a hat
//                        switch: reading 0x00 as "north" held D-pad Up forever.
//  Byte 3  Left  stick X 0x00=left  0x80=centre  0xFF=right
//  Byte 4  Left  stick Y 0x00=up    0x80=centre  0xFF=down
//  Byte 5  C-stick X     same scale
//  Byte 6  C-stick Y     same scale
//  Byte 7  Triggers      high nibble = L analog, low nibble = R analog, 0-15 each
//
// The L/R clicks (b4/b5) only set at the end of the analog travel.
// Run diagnose_buttons.ps1 to check your own unit.
#pragma pack(push, 1)
struct GCRawReport {
    uint8_t report_id;
    uint8_t buttons;
    uint8_t dpad;
    uint8_t left_x;
    uint8_t left_y;
    uint8_t cstick_x;
    uint8_t cstick_y;
    uint8_t triggers;   // high nibble L, low nibble R

    // Analog triggers, 0-15 scaled to 0-255.
    uint8_t LAnalog() const { return static_cast<uint8_t>((triggers >> 4) * 17); }
    uint8_t RAnalog() const { return static_cast<uint8_t>((triggers & 0x0F) * 17); }
};
#pragma pack(pop)
static_assert(sizeof(GCRawReport) == 8, "report size mismatch");
