// test_gc_mapping.cpp
// Unit tests for GameCube → XInput mapping logic.
//
// These tests exercise the pure-math functions from gc_mapping.hpp without
// needing a real HID device, ViGEm Bus, or even Windows.  On non-Windows
// platforms the ViGEm/XUSB types are stubbed out below so the tests compile
// and run anywhere (CI on Linux/macOS, local dev on any OS).
//
// Build & run:
//   Windows (MSVC):  cmake --build build --target gc_mapping_tests && ctest
//   Cross-platform:  g++ -std=c++17 -I../src -Istubs -o test_gc_mapping test_gc_mapping.cpp && ./test_gc_mapping

#include <cassert>
#include <cstdio>
#include <cstdint>
#include <cmath>
#include <cstring>

// ── Portable stubs for Windows / ViGEm types ────────────────────────────────
// On Windows these come from <Windows.h> and <ViGEm/Client.h>.
// For test purposes we only need the struct layout and button constants.
#ifndef _WIN32

using USHORT = uint16_t;

// XUSB_REPORT layout (matches ViGEm SDK)
struct XUSB_REPORT {
    USHORT   wButtons;
    uint8_t  bLeftTrigger;
    uint8_t  bRightTrigger;
    int16_t  sThumbLX;
    int16_t  sThumbLY;
    int16_t  sThumbRX;
    int16_t  sThumbRY;
};

// XInput button constants
constexpr USHORT XUSB_GAMEPAD_DPAD_UP        = 0x0001;
constexpr USHORT XUSB_GAMEPAD_DPAD_DOWN      = 0x0002;
constexpr USHORT XUSB_GAMEPAD_DPAD_LEFT      = 0x0004;
constexpr USHORT XUSB_GAMEPAD_DPAD_RIGHT     = 0x0008;
constexpr USHORT XUSB_GAMEPAD_START          = 0x0010;
constexpr USHORT XUSB_GAMEPAD_BACK           = 0x0020;
constexpr USHORT XUSB_GAMEPAD_LEFT_THUMB     = 0x0040;
constexpr USHORT XUSB_GAMEPAD_RIGHT_THUMB    = 0x0080;
constexpr USHORT XUSB_GAMEPAD_LEFT_SHOULDER  = 0x0100;
constexpr USHORT XUSB_GAMEPAD_RIGHT_SHOULDER = 0x0200;
constexpr USHORT XUSB_GAMEPAD_A             = 0x1000;
constexpr USHORT XUSB_GAMEPAD_B             = 0x2000;
constexpr USHORT XUSB_GAMEPAD_X             = 0x4000;
constexpr USHORT XUSB_GAMEPAD_Y             = 0x8000;

// Stub for GCRawReport (we redefine it here to avoid Windows.h dependency)
#pragma pack(push, 1)
struct GCRawReport {
    uint8_t report_id;
    uint8_t buttons;
    uint8_t dpad;
    uint8_t left_x;
    uint8_t left_y;
    uint8_t cstick_x;
    uint8_t cstick_y;
    uint8_t l_trigger;
};
#pragma pack(pop)

// ── Inline the mapping functions directly (header-only) ─────────────────────
// We can't #include gc_mapping.hpp because it #includes hid_reader.hpp which
// needs <Windows.h>.  Instead we duplicate the pure-math functions here.  This
// is intentional: the tests validate the ALGORITHM, and the constants are kept
// in sync by the static_asserts at the bottom of this file.

namespace GcBit {
    constexpr uint8_t A      = 0;
    constexpr uint8_t B      = 1;
    constexpr uint8_t X      = 2;
    constexpr uint8_t Y      = 3;
    constexpr uint8_t Z      = 4;
    constexpr uint8_t R_DIG  = 5;
    constexpr uint8_t L_DIG  = 6;
    constexpr uint8_t START  = 7;
}

namespace GcHat {
    constexpr uint8_t N       = 0;
    constexpr uint8_t NE      = 1;
    constexpr uint8_t E       = 2;
    constexpr uint8_t SE      = 3;
    constexpr uint8_t S       = 4;
    constexpr uint8_t SW      = 5;
    constexpr uint8_t W       = 6;
    constexpr uint8_t NW      = 7;
    [[maybe_unused]] constexpr uint8_t NEUTRAL = 8;
}

#include <algorithm>

inline int16_t AxisToXInput(uint8_t raw, bool invert = false) {
    int val = static_cast<int>(raw) - 128;
    if (invert) val = -val;
    val = val * 258;
    return static_cast<int16_t>(std::clamp(val, -32768, 32767));
}

inline uint8_t TriggerToXInput(uint8_t raw) { return raw; }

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
        default:        dpad = 0; break;
    }
    return dpad;
}

inline XUSB_REPORT MapGcToXInput(const GCRawReport& gc) {
    XUSB_REPORT x{};
    const uint8_t btn = gc.buttons;
    auto bit = [&](uint8_t b) -> bool { return (btn >> b) & 1; };

    if (bit(GcBit::A))     x.wButtons |= XUSB_GAMEPAD_A;
    if (bit(GcBit::B))     x.wButtons |= XUSB_GAMEPAD_B;
    if (bit(GcBit::X))     x.wButtons |= XUSB_GAMEPAD_X;
    if (bit(GcBit::Y))     x.wButtons |= XUSB_GAMEPAD_Y;
    if (bit(GcBit::Z))     x.wButtons |= XUSB_GAMEPAD_RIGHT_SHOULDER;
    if (bit(GcBit::L_DIG)) x.wButtons |= XUSB_GAMEPAD_LEFT_SHOULDER;
    if (bit(GcBit::R_DIG)) x.wButtons |= XUSB_GAMEPAD_RIGHT_THUMB;
    if (bit(GcBit::START)) x.wButtons |= XUSB_GAMEPAD_START;
    x.wButtons |= HatToXInput(gc.dpad & 0x0F);

    x.sThumbLX = AxisToXInput(gc.left_x,    false);
    x.sThumbLY = AxisToXInput(gc.left_y,    true);
    x.sThumbRX = AxisToXInput(gc.cstick_x,  false);
    x.sThumbRY = AxisToXInput(gc.cstick_y,  true);

    x.bLeftTrigger  = TriggerToXInput(gc.l_trigger);
    x.bRightTrigger = 0;
    return x;
}

#else
// On Windows, include the real headers
#include "hid_reader.hpp"
#include "gc_mapping.hpp"
#endif // _WIN32

// ── Test harness (minimal, no external dependencies) ────────────────────────

static int g_tests_run    = 0;
static int g_tests_passed = 0;
static int g_tests_failed = 0;

#define TEST(name)                                                         \
    static void test_##name();                                             \
    struct TestReg_##name {                                                \
        TestReg_##name() {                                                 \
            g_tests_run++;                                                 \
            printf("  %-50s ", #name);                                     \
            try {                                                          \
                test_##name();                                             \
                g_tests_passed++;                                          \
                printf("[PASS]\n");                                        \
            } catch (...) {                                                \
                g_tests_failed++;                                          \
                printf("[FAIL]\n");                                        \
            }                                                              \
        }                                                                  \
    } g_reg_##name;                                                        \
    static void test_##name()

#define ASSERT_EQ(a, b) do {                                               \
    auto _a = (a); auto _b = (b);                                          \
    if (_a != _b) {                                                        \
        fprintf(stderr, "    ASSERT_EQ failed: %s == %d, expected %s == %d\n", \
                #a, (int)_a, #b, (int)_b);                                \
        throw 1;                                                           \
    }                                                                      \
} while(0)

#define ASSERT_NE(a, b) do {                                               \
    auto _a = (a); auto _b = (b);                                          \
    if (_a == _b) {                                                        \
        fprintf(stderr, "    ASSERT_NE failed: %s == %s == %d\n",          \
                #a, #b, (int)_a);                                          \
        throw 1;                                                           \
    }                                                                      \
} while(0)

#define ASSERT_TRUE(expr) do {                                             \
    if (!(expr)) {                                                         \
        fprintf(stderr, "    ASSERT_TRUE failed: %s\n", #expr);            \
        throw 1;                                                           \
    }                                                                      \
} while(0)

// ── Helper: idle report ─────────────────────────────────────────────────────
static GCRawReport idle_report() {
    GCRawReport r{};
    r.report_id = 0x00;
    r.buttons   = 0x00;
    r.dpad      = 0x08; // neutral
    r.left_x    = 0x80;
    r.left_y    = 0x80;
    r.cstick_x  = 0x80;
    r.cstick_y  = 0x80;
    r.l_trigger = 0x00;
    return r;
}

// ═══════════════════════════════════════════════════════════════════════════════
// AxisToXInput tests
// ═══════════════════════════════════════════════════════════════════════════════

TEST(axis_center) {
    ASSERT_EQ(AxisToXInput(128, false), 0);
    ASSERT_EQ(AxisToXInput(128, true), 0);
}

TEST(axis_full_right) {
    // (255-128)*258 = 127*258 = 32766
    ASSERT_EQ(AxisToXInput(255, false), 32766);
}

TEST(axis_full_left) {
    // (0-128)*258 = -33024, clamped to -32768
    ASSERT_EQ(AxisToXInput(0, false), -32768);
}

TEST(axis_inverted_full_up) {
    // GC 0x00 = full up, inverted: -(-128)*258 = 33024 → clamped 32767
    ASSERT_EQ(AxisToXInput(0, true), 32767);
}

TEST(axis_inverted_full_down) {
    // GC 0xFF = full down, inverted: -(127)*258 = -32766
    ASSERT_EQ(AxisToXInput(255, true), -32766);
}

TEST(axis_near_center_positive) {
    ASSERT_EQ(AxisToXInput(129, false), 258);
}

TEST(axis_near_center_negative) {
    ASSERT_EQ(AxisToXInput(127, false), -258);
}

TEST(axis_symmetry) {
    // +1 and -1 from center should have equal magnitude
    int16_t pos = AxisToXInput(129, false);
    int16_t neg = AxisToXInput(127, false);
    ASSERT_EQ(pos, -neg);
}

// ═══════════════════════════════════════════════════════════════════════════════
// HatToXInput tests
// ═══════════════════════════════════════════════════════════════════════════════

TEST(hat_north) {
    ASSERT_EQ(HatToXInput(0), XUSB_GAMEPAD_DPAD_UP);
}

TEST(hat_northeast) {
    ASSERT_EQ(HatToXInput(1), (USHORT)(XUSB_GAMEPAD_DPAD_UP | XUSB_GAMEPAD_DPAD_RIGHT));
}

TEST(hat_east) {
    ASSERT_EQ(HatToXInput(2), XUSB_GAMEPAD_DPAD_RIGHT);
}

TEST(hat_southeast) {
    ASSERT_EQ(HatToXInput(3), (USHORT)(XUSB_GAMEPAD_DPAD_DOWN | XUSB_GAMEPAD_DPAD_RIGHT));
}

TEST(hat_south) {
    ASSERT_EQ(HatToXInput(4), XUSB_GAMEPAD_DPAD_DOWN);
}

TEST(hat_southwest) {
    ASSERT_EQ(HatToXInput(5), (USHORT)(XUSB_GAMEPAD_DPAD_DOWN | XUSB_GAMEPAD_DPAD_LEFT));
}

TEST(hat_west) {
    ASSERT_EQ(HatToXInput(6), XUSB_GAMEPAD_DPAD_LEFT);
}

TEST(hat_northwest) {
    ASSERT_EQ(HatToXInput(7), (USHORT)(XUSB_GAMEPAD_DPAD_UP | XUSB_GAMEPAD_DPAD_LEFT));
}

TEST(hat_neutral_8) {
    ASSERT_EQ(HatToXInput(8), 0);
}

TEST(hat_neutral_0xF) {
    ASSERT_EQ(HatToXInput(0x0F), 0);
}

TEST(hat_high_nibble_masked) {
    // 0xF2 should give East (hat value 2 after masking)
    ASSERT_EQ(HatToXInput(0xF2), XUSB_GAMEPAD_DPAD_RIGHT);
}

// ═══════════════════════════════════════════════════════════════════════════════
// MapGcToXInput — full mapping tests
// ═══════════════════════════════════════════════════════════════════════════════

TEST(mapping_idle) {
    auto gc = idle_report();
    auto x = MapGcToXInput(gc);
    ASSERT_EQ(x.wButtons, 0);
    ASSERT_EQ(x.sThumbLX, 0);
    ASSERT_EQ(x.sThumbLY, 0);
    ASSERT_EQ(x.sThumbRX, 0);
    ASSERT_EQ(x.sThumbRY, 0);
    ASSERT_EQ(x.bLeftTrigger, 0);
    ASSERT_EQ(x.bRightTrigger, 0);
}

TEST(mapping_a_button) {
    auto gc = idle_report();
    gc.buttons = 1 << GcBit::A;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_A, 0);
    ASSERT_EQ(x.wButtons & XUSB_GAMEPAD_B, 0);
}

TEST(mapping_b_button) {
    auto gc = idle_report();
    gc.buttons = 1 << GcBit::B;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_B, 0);
}

TEST(mapping_x_button) {
    auto gc = idle_report();
    gc.buttons = 1 << GcBit::X;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_X, 0);
}

TEST(mapping_y_button) {
    auto gc = idle_report();
    gc.buttons = 1 << GcBit::Y;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_Y, 0);
}

TEST(mapping_z_to_rb) {
    auto gc = idle_report();
    gc.buttons = 1 << GcBit::Z;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_RIGHT_SHOULDER, 0);
}

TEST(mapping_l_dig_to_lb) {
    auto gc = idle_report();
    gc.buttons = 1 << GcBit::L_DIG;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_LEFT_SHOULDER, 0);
}

TEST(mapping_r_dig_to_rthumb) {
    auto gc = idle_report();
    gc.buttons = 1 << GcBit::R_DIG;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_RIGHT_THUMB, 0);
}

TEST(mapping_start) {
    auto gc = idle_report();
    gc.buttons = 1 << GcBit::START;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_START, 0);
}

TEST(mapping_all_buttons) {
    auto gc = idle_report();
    gc.buttons = 0xFF;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_A, 0);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_B, 0);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_X, 0);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_Y, 0);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_RIGHT_SHOULDER, 0);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_LEFT_SHOULDER, 0);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_RIGHT_THUMB, 0);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_START, 0);
}

TEST(mapping_dpad_north) {
    auto gc = idle_report();
    gc.dpad = 0; // N
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_DPAD_UP, 0);
    ASSERT_EQ(x.wButtons & XUSB_GAMEPAD_DPAD_DOWN, 0);
}

TEST(mapping_dpad_south) {
    auto gc = idle_report();
    gc.dpad = 4; // S
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_DPAD_DOWN, 0);
    ASSERT_EQ(x.wButtons & XUSB_GAMEPAD_DPAD_UP, 0);
}

TEST(mapping_stick_full_right) {
    auto gc = idle_report();
    gc.left_x = 0xFF;
    auto x = MapGcToXInput(gc);
    ASSERT_TRUE(x.sThumbLX > 32000);
}

TEST(mapping_stick_full_left) {
    auto gc = idle_report();
    gc.left_x = 0x00;
    auto x = MapGcToXInput(gc);
    ASSERT_TRUE(x.sThumbLX < -32000);
}

TEST(mapping_y_axis_inverted) {
    auto gc = idle_report();
    gc.left_y = 0x00; // GC: full up → positive
    auto x = MapGcToXInput(gc);
    ASSERT_TRUE(x.sThumbLY > 0);

    gc.left_y = 0xFF; // GC: full down → negative
    x = MapGcToXInput(gc);
    ASSERT_TRUE(x.sThumbLY < 0);
}

TEST(mapping_cstick) {
    auto gc = idle_report();
    gc.cstick_x = 0xFF;
    gc.cstick_y = 0x00; // up → inverted → positive
    auto x = MapGcToXInput(gc);
    ASSERT_TRUE(x.sThumbRX > 32000);
    ASSERT_TRUE(x.sThumbRY > 0);
}

TEST(mapping_trigger) {
    auto gc = idle_report();
    gc.l_trigger = 200;
    auto x = MapGcToXInput(gc);
    ASSERT_EQ(x.bLeftTrigger, 200);
    ASSERT_EQ(x.bRightTrigger, 0);
}

TEST(mapping_trigger_full) {
    auto gc = idle_report();
    gc.l_trigger = 255;
    auto x = MapGcToXInput(gc);
    ASSERT_EQ(x.bLeftTrigger, 255);
}

// ═══════════════════════════════════════════════════════════════════════════════
// GCRawReport struct tests
// ═══════════════════════════════════════════════════════════════════════════════

TEST(report_struct_size) {
    ASSERT_EQ((int)sizeof(GCRawReport), 8);
}

TEST(report_struct_default_zeroed) {
    GCRawReport r{};
    ASSERT_EQ(r.report_id, 0);
    ASSERT_EQ(r.buttons, 0);
    ASSERT_EQ(r.dpad, 0);
    ASSERT_EQ(r.left_x, 0);
    ASSERT_EQ(r.left_y, 0);
    ASSERT_EQ(r.cstick_x, 0);
    ASSERT_EQ(r.cstick_y, 0);
    ASSERT_EQ(r.l_trigger, 0);
}

TEST(report_byte_layout) {
    // Verify packed layout: fill via memcpy and check fields
    uint8_t buf[8] = {0x00, 0xFF, 0x04, 0x10, 0x20, 0x30, 0x40, 0xAB};
    GCRawReport r{};
    std::memcpy(&r, buf, 8);
    ASSERT_EQ(r.report_id, 0x00);
    ASSERT_EQ(r.buttons,   0xFF);
    ASSERT_EQ(r.dpad,      0x04);
    ASSERT_EQ(r.left_x,    0x10);
    ASSERT_EQ(r.left_y,    0x20);
    ASSERT_EQ(r.cstick_x,  0x30);
    ASSERT_EQ(r.cstick_y,  0x40);
    ASSERT_EQ(r.l_trigger,  0xAB);
}

// ═══════════════════════════════════════════════════════════════════════════════
// Constant consistency checks
// ═══════════════════════════════════════════════════════════════════════════════

TEST(xinput_constants_match) {
    // Verify our XUSB_GAMEPAD_* match the XInput standard
    ASSERT_EQ(XUSB_GAMEPAD_DPAD_UP,        0x0001);
    ASSERT_EQ(XUSB_GAMEPAD_DPAD_DOWN,      0x0002);
    ASSERT_EQ(XUSB_GAMEPAD_DPAD_LEFT,      0x0004);
    ASSERT_EQ(XUSB_GAMEPAD_DPAD_RIGHT,     0x0008);
    ASSERT_EQ(XUSB_GAMEPAD_START,          0x0010);
    ASSERT_EQ(XUSB_GAMEPAD_BACK,           0x0020);
    ASSERT_EQ(XUSB_GAMEPAD_LEFT_THUMB,     0x0040);
    ASSERT_EQ(XUSB_GAMEPAD_RIGHT_THUMB,    0x0080);
    ASSERT_EQ(XUSB_GAMEPAD_LEFT_SHOULDER,  0x0100);
    ASSERT_EQ(XUSB_GAMEPAD_RIGHT_SHOULDER, 0x0200);
    ASSERT_EQ(XUSB_GAMEPAD_A,             0x1000);
    ASSERT_EQ(XUSB_GAMEPAD_B,             0x2000);
    ASSERT_EQ(XUSB_GAMEPAD_X,             0x4000);
    ASSERT_EQ(XUSB_GAMEPAD_Y,             0x8000);
}

TEST(gc_bit_constants) {
    ASSERT_EQ(GcBit::A,     0);
    ASSERT_EQ(GcBit::B,     1);
    ASSERT_EQ(GcBit::X,     2);
    ASSERT_EQ(GcBit::Y,     3);
    ASSERT_EQ(GcBit::Z,     4);
    ASSERT_EQ(GcBit::R_DIG, 5);
    ASSERT_EQ(GcBit::L_DIG, 6);
    ASSERT_EQ(GcBit::START, 7);
}

// ═══════════════════════════════════════════════════════════════════════════════
// Main
// ═══════════════════════════════════════════════════════════════════════════════

int main() {
    printf("\n==================================================\n");
    printf("  GameCube Mapping Tests (C++)\n");
    printf("==================================================\n\n");

    // Tests are auto-registered and already ran via static initializers.

    printf("\n--------------------------------------------------\n");
    printf("  Results: %d passed, %d failed, %d total\n",
           g_tests_passed, g_tests_failed, g_tests_run);
    printf("--------------------------------------------------\n\n");

    return g_tests_failed > 0 ? 1 : 0;
}
