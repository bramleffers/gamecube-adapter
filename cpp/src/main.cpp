// main.cpp  –  Skilzz GameCube USB Adapter driver (C++ / Win32 / ViGEm)
//
// Usage:
//   skilzz_gc_driver.exe           normal mode – runs until Ctrl-C
//   skilzz_gc_driver.exe --test    test mode   – prints raw HID bytes to console
//
// Prerequisites:
//   1. ViGEm Bus Driver installed:
//      https://github.com/nefarius/ViGEmBus/releases
//   2. Gamecube USB Adaptor (VID_0B43 / PID_0005) plugged in

#include "hid_reader.hpp"
#include "gc_mapping.hpp"
#include "vigem_output.hpp"

#include <Windows.h>
#include <cstdio>
#include <cstring>
#include <atomic>
#include <chrono>
#include <thread>

// ─── Graceful shutdown on Ctrl-C ─────────────────────────────────────────────
static std::atomic<bool> g_running{true};

BOOL WINAPI CtrlHandler(DWORD event) {
    if (event == CTRL_C_EVENT || event == CTRL_CLOSE_EVENT) {
        g_running = false;
        return TRUE;
    }
    return FALSE;
}

// ─── Version ────────────────────────────────────────────────────────────────
#ifndef GC_DRIVER_VERSION
#define GC_DRIVER_VERSION "1.0.0"
#endif

// ─── Entry point ─────────────────────────────────────────────────────────────
int main(int argc, char* argv[]) {
    // Check for --version / --help before anything else
    for (int i = 1; i < argc; ++i) {
        if (std::strcmp(argv[i], "--version") == 0 || std::strcmp(argv[i], "-V") == 0) {
            printf("skilzz_gc_driver %s\n", GC_DRIVER_VERSION);
            return 0;
        }
        if (std::strcmp(argv[i], "--help") == 0 || std::strcmp(argv[i], "-h") == 0) {
            printf("Skilzz GameCube USB Adapter Driver v%s\n\n", GC_DRIVER_VERSION);
            printf("USAGE:\n  skilzz_gc_driver.exe [OPTIONS]\n\n");
            printf("OPTIONS:\n");
            printf("  --test       Print raw HID reports to stdout (no virtual gamepad)\n");
            printf("  --version    Print version and exit\n");
            printf("  --help       Print this help message\n");
            return 0;
        }
    }

    bool testMode = (argc >= 2 && std::strcmp(argv[1], "--test") == 0);

    SetConsoleCtrlHandler(CtrlHandler, TRUE);

    printf("==============================================\n");
    printf("  Skilzz GameCube USB Adapter Driver v%s (C++)\n", GC_DRIVER_VERSION);
    printf("  VID_0B43 / PID_0005\n");
    if (testMode)
        printf("  [TEST MODE – printing raw HID reports]\n");
    printf("==============================================\n\n");

    // ── ViGEm setup (skip in test mode) ──────────────────────────────────────
    VigemOutput vigem;
    if (!testMode) {
        try {
            vigem.Init();
            printf("[OK] ViGEm Bus connected – virtual Xbox 360 controller created.\n");
        } catch (const std::exception& e) {
            fprintf(stderr, "[FATAL] %s\n", e.what());
            return 1;
        }
    }

    // ── Main loop ─────────────────────────────────────────────────────────────
    HidReader reader;

    while (g_running) {
        // ── (Re)connect to the adapter ────────────────────────────────────────
        if (!reader.IsOpen()) {
            printf("[...] Waiting for Gamecube USB Adaptor (VID_%04X/PID_%04X)...\n",
                   GC_VID, GC_PID);

            while (g_running && !reader.Open()) {
                std::this_thread::sleep_for(std::chrono::milliseconds(1000));
            }
            if (!g_running) break;
            printf("[OK] Adapter connected.\n");
        }

        // ── Read one report ───────────────────────────────────────────────────
        GCRawReport report{};
        if (!reader.ReadReport(report)) {
            printf("[!!] Adapter disconnected.\n");
            reader.Close();
            continue;
        }

        if (testMode) {
            // Print raw + decoded to console for calibration
            PrintReport(report);
        } else {
            // Map to XInput and push to ViGEm
            XUSB_REPORT xinput = MapGcToXInput(report);
            vigem.Update(xinput);
        }
    }

    printf("\n[--] Shutting down.\n");
    reader.Close();
    vigem.Shutdown();
    return 0;
}
