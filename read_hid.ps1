Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
using System.Collections.Generic;

public class HidEnum {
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
    [DllImport("hid.dll", SetLastError=true)]
    public static extern bool HidD_GetPreparsedData(SafeFileHandle h, out IntPtr pp);
    [DllImport("hid.dll", SetLastError=true)]
    public static extern bool HidD_FreePreparsedData(IntPtr pp);
    [DllImport("hid.dll", SetLastError=true)]
    public static extern int HidP_GetCaps(IntPtr pp, out HIDP_CAPS caps);
    [DllImport("hid.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    public static extern bool HidD_GetProductString(SafeFileHandle h, System.Text.StringBuilder buf, uint len);

    [StructLayout(LayoutKind.Sequential)]
    public struct SP_DIID { public uint sz; public Guid g; public uint f; public IntPtr r; }

    [StructLayout(LayoutKind.Sequential)]
    public struct HIDP_CAPS {
        public ushort Usage; public ushort UsagePage;
        public ushort InputReportByteLength; public ushort OutputReportByteLength; public ushort FeatureReportByteLength;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst=17)] public ushort[] Reserved;
        public ushort NumberLinkCollectionNodes;
        public ushort NumberInputButtonCaps; public ushort NumberInputValueCaps; public ushort NumberInputDataIndices;
        public ushort NumberOutputButtonCaps; public ushort NumberOutputValueCaps; public ushort NumberOutputDataIndices;
        public ushort NumberFeatureButtonCaps; public ushort NumberFeatureValueCaps; public ushort NumberFeatureDataIndices;
    }

    public static string[] GetHidPaths(string filter) {
        var hidGuid = default(Guid);
        HidD_GetHidGuid(out hidGuid);
        var set = SetupDiGetClassDevs(ref hidGuid, IntPtr.Zero, IntPtr.Zero, 0x12);
        var list = new List<string>();
        var iface = new SP_DIID(); iface.sz = (uint)Marshal.SizeOf(iface);
        for (uint i = 0; SetupDiEnumDeviceInterfaces(set, IntPtr.Zero, ref hidGuid, i, ref iface); i++) {
            uint req = 0;
            SetupDiGetDeviceInterfaceDetail(set, ref iface, IntPtr.Zero, 0, out req, IntPtr.Zero);
            var buf = Marshal.AllocHGlobal((int)req);
            Marshal.WriteInt32(buf, IntPtr.Size == 8 ? 8 : 5);
            if (SetupDiGetDeviceInterfaceDetail(set, ref iface, buf, req, out req, IntPtr.Zero)) {
                var path = Marshal.PtrToStringUni(buf + 4);
                if (path != null && path.ToLower().Contains(filter.ToLower())) list.Add(path);
            }
            Marshal.FreeHGlobal(buf);
        }
        SetupDiDestroyDeviceInfoList(set);
        return list.ToArray();
    }
}
"@

$paths = [HidEnum]::GetHidPaths("0b43")
Write-Host "Found $($paths.Length) path(s) for VID_0B43"

foreach ($p in $paths) {
    Write-Host ""
    Write-Host "=== Device Path ==="
    Write-Host $p

    $handle = [HidEnum]::CreateFileW($p, [int]0x80000000, 3, [IntPtr]::Zero, 3, 0, [IntPtr]::Zero)
    if ($handle -and -not $handle.IsInvalid) {
        Write-Host "Opened successfully!"

        # Get product string
        $prod = New-Object System.Text.StringBuilder 256
        [HidEnum]::HidD_GetProductString($handle, $prod, 256) | Out-Null
        Write-Host "Product: $prod"

        # Get capabilities
        $pp = [IntPtr]::Zero
        if ([HidEnum]::HidD_GetPreparsedData($handle, [ref]$pp)) {
            $caps = New-Object HidEnum+HIDP_CAPS
            [HidEnum]::HidP_GetCaps($pp, [ref]$caps) | Out-Null
            Write-Host "Usage Page: 0x$($caps.UsagePage.ToString('X4'))  Usage: 0x$($caps.Usage.ToString('X4'))"
            Write-Host "Input  report: $($caps.InputReportByteLength) bytes  ($($caps.NumberInputButtonCaps) btn caps, $($caps.NumberInputValueCaps) val caps)"
            Write-Host "Output report: $($caps.OutputReportByteLength) bytes"
            [HidEnum]::HidD_FreePreparsedData($pp) | Out-Null
        }

        Write-Host "Reading 5 input reports (wiggle the controller)..."
        $buf = New-Object byte[] 8
        for ($i = 0; $i -lt 5; $i++) {
            $read = [uint32]0
            $ok = [HidEnum]::ReadFile($handle, $buf, 8, [ref]$read, [IntPtr]::Zero)
            if ($ok) {
                $hex = ($buf | ForEach-Object { $_.ToString("X2") }) -join " "
                Write-Host "  [$i] $hex"
            } else {
                $err = [System.Runtime.InteropServices.Marshal]::GetLastWin32Error()
                Write-Host "  ReadFile failed with error: $err"
                break
            }
        }
        $handle.Close()
    } else {
        $err = [System.Runtime.InteropServices.Marshal]::GetLastWin32Error()
        Write-Host "CreateFile failed: error $err"
    }
}
