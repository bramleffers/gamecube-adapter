#pragma once
// hid_reader.hpp
// Opens the Gamecube USB Adaptor (VID_0B43 / PID_0005) using the Windows HID
// API and provides a blocking ReadReport() call for the main driver loop.

#include "gc_report.hpp"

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
// GCRawReport and its byte layout live in gc_report.hpp (portable, no Windows).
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
