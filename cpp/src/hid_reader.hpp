#pragma once
// hid_reader.hpp
// Opens the Gamecube USB Adaptor (VID_0B43 / PID_0005) using the Windows HID
// API and provides a blocking ReadReport() call for the main driver loop.

#include <Windows.h>
#include <hidsdi.h>
#include <setupapi.h>
#include <array>
#include <stdexcept>
#include <string>

#pragma comment(lib, "hid.lib")
#pragma comment(lib, "setupapi.lib")

// ─── Constants ────────────────────────────────────────────────────────────────
inline constexpr USHORT GC_VID = 0x0B43;
inline constexpr USHORT GC_PID = 0x0005;
inline constexpr DWORD  GC_REPORT_LEN = 8;   // includes report-ID byte

// ─── Raw 8-byte HID input report ──────────────────────────────────────────────
// Layout (verified against live device, idle = 00 00 00 80 80 80 80 00):
//
//  Byte 0  Report ID         always 0x00
//  Byte 1  Buttons (mask)    A=b0 B=b1 X=b2 Y=b3 Z=b4 R_dig=b5 L_dig=b6 Start=b7
//  Byte 2  D-pad             hat nibble in bits 3:0  (0=N 1=NE 2=E 3=SE 4=S
//                            5=SW 6=W 7=NW 0x0F/0x00=neutral) + high bits spare
//  Byte 3  Left  stick X     0x00=left  0x80=center  0xFF=right
//  Byte 4  Left  stick Y     0x00=up    0x80=center  0xFF=down  (inverted in GC)
//  Byte 5  C-stick X         same scale as left stick
//  Byte 6  C-stick Y         same scale
//  Byte 7  L-trigger analog  0x00=off   0xFF=fully pressed
//
// NOTE: Run diagnose_buttons.ps1 to confirm exact bit positions for your unit.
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
static_assert(sizeof(GCRawReport) == GC_REPORT_LEN, "report size mismatch");

// ─── HidReader ────────────────────────────────────────────────────────────────
class HidReader {
public:
    HidReader() = default;
    ~HidReader() { Close(); }

    HidReader(const HidReader&)            = delete;
    HidReader& operator=(const HidReader&) = delete;

    // Returns true if the adapter is currently open.
    bool IsOpen() const { return handle_ != INVALID_HANDLE_VALUE; }

    // Scans the HID device list and opens the first matching VID/PID.
    // Returns true on success.
    bool Open() {
        Close();

        GUID hidGuid{};
        HidD_GetHidGuid(&hidGuid);

        HDEVINFO devInfo = SetupDiGetClassDevs(&hidGuid, nullptr, nullptr,
                                               DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if (devInfo == INVALID_HANDLE_VALUE) return false;

        SP_DEVICE_INTERFACE_DATA ifaceData{};
        ifaceData.cbSize = sizeof(ifaceData);

        for (DWORD idx = 0;
             SetupDiEnumDeviceInterfaces(devInfo, nullptr, &hidGuid, idx, &ifaceData);
             ++idx)
        {
            DWORD required = 0;
            SetupDiGetDeviceInterfaceDetail(devInfo, &ifaceData, nullptr, 0, &required, nullptr);

            auto* detail = reinterpret_cast<SP_DEVICE_INTERFACE_DETAIL_DATA*>(
                operator new(required));
            detail->cbSize = sizeof(SP_DEVICE_INTERFACE_DETAIL_DATA);

            bool gotDetail = SetupDiGetDeviceInterfaceDetail(
                devInfo, &ifaceData, detail, required, &required, nullptr);
            std::wstring path = gotDetail ? detail->DevicePath : L"";
            operator delete(detail);

            if (!gotDetail) continue;

            HANDLE h = CreateFileW(path.c_str(),
                                   GENERIC_READ | GENERIC_WRITE,
                                   FILE_SHARE_READ | FILE_SHARE_WRITE,
                                   nullptr, OPEN_EXISTING, 0, nullptr);
            if (h == INVALID_HANDLE_VALUE) continue;

            HIDD_ATTRIBUTES attrs{};
            attrs.Size = sizeof(attrs);
            HidD_GetAttributes(h, &attrs);

            if (attrs.VendorID == GC_VID && attrs.ProductID == GC_PID) {
                handle_ = h;
                SetupDiDestroyDeviceInfoList(devInfo);
                return true;
            }
            CloseHandle(h);
        }

        SetupDiDestroyDeviceInfoList(devInfo);
        return false;
    }

    void Close() {
        if (handle_ != INVALID_HANDLE_VALUE) {
            CloseHandle(handle_);
            handle_ = INVALID_HANDLE_VALUE;
        }
    }

    // Blocking read.  Fills *report and returns true on success.
    // Returns false if the device was disconnected.
    bool ReadReport(GCRawReport& report) {
        DWORD bytesRead = 0;
        BOOL ok = ReadFile(handle_,
                           &report, GC_REPORT_LEN,
                           &bytesRead, nullptr);
        return ok && bytesRead == GC_REPORT_LEN;
    }

    // Write an output report (e.g. rumble).
    // buf must be exactly GC_OUTPUT_LEN bytes (5 bytes for this adapter).
    bool WriteReport(const uint8_t* buf, DWORD len) {
        DWORD written = 0;
        return WriteFile(handle_, buf, len, &written, nullptr) && written == len;
    }

private:
    HANDLE handle_ = INVALID_HANDLE_VALUE;
};
