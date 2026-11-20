# diagnose_buttons.ps1
# ─────────────────────────────────────────────────────────────────────────────
# Reads raw HID reports from the Gamecube USB Adaptor and prints them with
# per-bit diff highlighting so you can determine the exact button mapping.
#
# How to use:
#   1. Run this script while the adapter is plugged in but idle.
#   2. Press ONE button at a time and watch which bit changes.
#   3. Write down which bit in which byte corresponds to each GC button.
#   4. Update the constants in:
#        cpp/src/gc_mapping.hpp   (namespace GcBit)
#        rust/src/gc_mapping.rs  (mod gc_btn)
# ─────────────────────────────────────────────────────────────────────────────

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
using System.Collections.Generic;

public class HidDiag {
    [DllImport("hid.dll")] public static extern void HidD_GetHidGuid(out Guid g);
    [DllImport("setupapi.dll", CharSet=CharSet.Auto, SetLastError=true)]
    public static extern IntPtr SetupDiGetClassDevs(ref Guid g, IntPtr e, IntPtr h, uint f);
    [DllImport("setupapi.dll", SetLastError=true)]
    public static extern bool SetupDiEnumDeviceInterfaces(IntPtr set, IntPtr data, ref Guid g, uint idx, ref SP_DIID d);
    [DllImport("setupapi.dll", CharSet=CharSet.Auto, SetLastError=true)]
    public static extern bool SetupDiGetDeviceInterfaceDetail(IntPtr set, ref SP_DIID iface, IntPtr detail, uint size, out uint req, IntPtr dev);
    [DllImport("setupapi.dll", SetLastError=true)]
    public static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    public static extern SafeFileHandle CreateFileW(string name, int access, uint share, IntPtr sec, uint disp, uint flags, IntPtr tmpl);
    [DllImport("kernel32.dll", SetLastError=true)]
    public static extern bool ReadFile(SafeFileHandle h, byte[] buf, uint n, out uint read, IntPtr ovl);

    [StructLayout(LayoutKind.Sequential)]
    public struct SP_DIID { public uint sz; public Guid g; public uint f; public IntPtr r; }

    public static string GetHidPath(string filter) {
        var hidGuid = default(Guid);
        HidD_GetHidGuid(out hidGuid);
        var set = SetupDiGetClassDevs(ref hidGuid, IntPtr.Zero, IntPtr.Zero, 0x12);
        var iface = new SP_DIID(); iface.sz = (uint)Marshal.SizeOf(iface);
        for (uint i = 0; SetupDiEnumDeviceInterfaces(set, IntPtr.Zero, ref hidGuid, i, ref iface); i++) {
            uint req = 0;
            SetupDiGetDeviceInterfaceDetail(set, ref iface, IntPtr.Zero, 0, out req, IntPtr.Zero);
            var buf = Marshal.AllocHGlobal((int)req);
            Marshal.WriteInt32(buf, IntPtr.Size == 8 ? 8 : 5);
            string path = null;
            if (SetupDiGetDeviceInterfaceDetail(set, ref iface, buf, req, out req, IntPtr.Zero))
                path = Marshal.PtrToStringUni(buf + 4);
            Marshal.FreeHGlobal(buf);
            if (path != null && path.ToLower().Contains(filter.ToLower())) {
                SetupDiDestroyDeviceInfoList(set);
                return path;
            }
        }
        SetupDiDestroyDeviceInfoList(set);
        return null;
    }
}
'@

$path = [HidDiag]::GetHidPath("0b43")
if (-not $path) {
    Write-Host "[FAIL] Gamecube USB Adaptor not found. Is it plugged in?" -ForegroundColor Red
    exit 1
}
Write-Host "[OK] Device: $path" -ForegroundColor Green

$handle = [HidDiag]::CreateFileW($path, [int]0x80000000, 3, [IntPtr]::Zero, 3, 0, [IntPtr]::Zero)
if ($handle.IsInvalid) {
    Write-Host "[FAIL] Could not open device." -ForegroundColor Red
    exit 1
}

Write-Host ""
Write-Host "Reading reports. Press GC buttons ONE AT A TIME to see which bits change."
Write-Host "Byte layout:  [0]=ReportID  [1]=Buttons  [2]=Dpad  [3]=LX  [4]=LY  [5]=CX  [6]=CY  [7]=LTrigger"
Write-Host "Press Ctrl-C to stop."
Write-Host ""

$prev = New-Object byte[] 8
$buf  = New-Object byte[] 8
$first = $true

while ($true) {
    $read = [uint32]0
    $ok = [HidDiag]::ReadFile($handle, $buf, 8, [ref]$read, [IntPtr]::Zero)
    if (-not $ok) { Write-Host "[!!] Device disconnected."; break }

    # Only print when something changes
    $changed = $false
    for ($i = 0; $i -lt 8; $i++) { if ($buf[$i] -ne $prev[$i]) { $changed = $true; break } }

    if ($changed -or $first) {
        $first = $false
        $hex = ""
        for ($i = 0; $i -lt 8; $i++) {
            if ($buf[$i] -ne $prev[$i]) {
                $hex += " [" + $buf[$i].ToString("X2") + "]"   # highlight changed bytes
            } else {
                $hex += "  " + $buf[$i].ToString("X2") + " "
            }
        }

        # Decode button bits
        $btnByte = $buf[1]
        # D-pad is one bit per direction (Left=1 Right=2 Down=4 Up=8), 0 = released
        $dpadStr = ""
        if ($buf[2] -band 0x08) { $dpadStr += "U" }
        if ($buf[2] -band 0x04) { $dpadStr += "D" }
        if ($buf[2] -band 0x01) { $dpadStr += "L" }
        if ($buf[2] -band 0x02) { $dpadStr += "R" }
        if ($dpadStr -eq "") { $dpadStr = "-" }
        $bits = ""
        for ($b = 0; $b -lt 8; $b++) {
            $bitVal = if (($btnByte -shr $b) -band 1) { "1" } else { "0" }
            $bits += "b$b=$bitVal "
        }

        Write-Host "$hex  |  $bits  dpad=$dpadStr  LX=$($buf[3])  LY=$($buf[4])  CX=$($buf[5])  CY=$($buf[6])  LT=$($buf[7])"
        [Array]::Copy($buf, $prev, 8)
    }
}
$handle.Close()
