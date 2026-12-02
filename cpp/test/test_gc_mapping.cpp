// test_gc_mapping.cpp
// Unit tests for GameCube → XInput mapping logic.
//
// These tests exercise the pure-math functions from gc_mapping.hpp without
// needing a real HID device, ViGEm Bus, or even Windows. The ViGEm/XUSB types
// are stubbed out below on every OS (GC_PORTABLE_TYPES), so the tests compile
// and run anywhere, also on Windows without the ViGEm SDK.
//
// Build & run:
//   Windows (MSVC):  cmake --build build --target gc_mapping_tests && ctest
//   Cross-platform:  g++ -std=c++17 -I../src -o test_gc_mapping test_gc_mapping.cpp && ./test_gc_mapping

#include <cassert>
#include <cstdio>
#include <cstdint>
#include <cmath>
#include <cstring>

// ── Portable stubs for Windows / ViGEm types ────────────────────────────────
// The driver gets these from <Windows.h> and <ViGEm/Client.h>.
// For test purposes we only need the struct layout and button constants.
#define GC_PORTABLE_TYPES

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

// The real mapping, without its <Windows.h> / ViGEm includes (GC_PORTABLE_TYPES).
// Earlier versions duplicated the mapping here, so these tests checked a copy
// instead of the code the driver runs.
#include "gc_mapping.hpp"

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
    r.dpad      = 0x00; // released
    r.left_x    = 0x80;
    r.left_y    = 0x80;
    r.cstick_x  = 0x80;
    r.cstick_y  = 0x80;
    r.triggers  = 0x00;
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
// DpadToXInput tests (byte values measured on the adapter)
// ═══════════════════════════════════════════════════════════════════════════════

TEST(dpad_released_is_no_direction) {
    ASSERT_EQ(DpadToXInput(0x00), 0);
}

TEST(dpad_single_directions) {
    ASSERT_EQ(DpadToXInput(0x08), XUSB_GAMEPAD_DPAD_UP);
    ASSERT_EQ(DpadToXInput(0x02), XUSB_GAMEPAD_DPAD_RIGHT);
    ASSERT_EQ(DpadToXInput(0x04), XUSB_GAMEPAD_DPAD_DOWN);
    ASSERT_EQ(DpadToXInput(0x01), XUSB_GAMEPAD_DPAD_LEFT);
}

TEST(dpad_diagonals) {
    ASSERT_EQ(DpadToXInput(0x0A), (USHORT)(XUSB_GAMEPAD_DPAD_UP   | XUSB_GAMEPAD_DPAD_RIGHT));
    ASSERT_EQ(DpadToXInput(0x09), (USHORT)(XUSB_GAMEPAD_DPAD_UP   | XUSB_GAMEPAD_DPAD_LEFT));
    ASSERT_EQ(DpadToXInput(0x06), (USHORT)(XUSB_GAMEPAD_DPAD_DOWN | XUSB_GAMEPAD_DPAD_RIGHT));
    ASSERT_EQ(DpadToXInput(0x05), (USHORT)(XUSB_GAMEPAD_DPAD_DOWN | XUSB_GAMEPAD_DPAD_LEFT));
}

TEST(dpad_high_nibble_ignored) {
    ASSERT_EQ(DpadToXInput(0xF0), 0);
    ASSERT_EQ(DpadToXInput(0xF8), XUSB_GAMEPAD_DPAD_UP);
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

TEST(mapping_dpad_idle_holds_nothing) {
    auto x = MapGcToXInput(idle_report());
    ASSERT_EQ(x.wButtons & (XUSB_GAMEPAD_DPAD_UP | XUSB_GAMEPAD_DPAD_DOWN |
                            XUSB_GAMEPAD_DPAD_LEFT | XUSB_GAMEPAD_DPAD_RIGHT), 0);
}

TEST(mapping_dpad_up) {
    auto gc = idle_report();
    gc.dpad = GcDpad::UP;
    auto x = MapGcToXInput(gc);
    ASSERT_NE(x.wButtons & XUSB_GAMEPAD_DPAD_UP, 0);
    ASSERT_EQ(x.wButtons & XUSB_GAMEPAD_DPAD_DOWN, 0);
}

TEST(mapping_dpad_down) {
    auto gc = idle_report();
    gc.dpad = GcDpad::DOWN;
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

TEST(mapping_l_trigger_is_high_nibble) {
    auto gc = idle_report();
    gc.triggers = 0xD0;          // L at 13 of 15
    auto x = MapGcToXInput(gc);
    ASSERT_EQ(x.bLeftTrigger, 221);
    ASSERT_EQ(x.bRightTrigger, 0);
}

TEST(mapping_r_trigger_is_low_nibble) {
    auto gc = idle_report();
    gc.triggers = 0x06;          // R at 6 of 15: used to leak into L as 6
    auto x = MapGcToXInput(gc);
    ASSERT_EQ(x.bLeftTrigger, 0);
    ASSERT_EQ(x.bRightTrigger, 102);
}

TEST(mapping_both_triggers_full) {
    auto gc = idle_report();
    gc.triggers = 0xFF;
    auto x = MapGcToXInput(gc);
    ASSERT_EQ(x.bLeftTrigger, 255);
    ASSERT_EQ(x.bRightTrigger, 255);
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
    ASSERT_EQ(r.triggers, 0);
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
    ASSERT_EQ(r.triggers,  0xAB);
    ASSERT_EQ(r.LAnalog(), 0xA * 17);
    ASSERT_EQ(r.RAnalog(), 0xB * 17);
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
    ASSERT_EQ(GcBit::L_DIG, 4);   // measured: was swapped with Z
    ASSERT_EQ(GcBit::R_DIG, 5);
    ASSERT_EQ(GcBit::Z,     6);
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
