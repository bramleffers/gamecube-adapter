//! hid_reader.rs
//! Opens the Gamecube USB Adaptor (VID 0x0B43 / PID 0x0005) and provides a
//! blocking `read_report()` call for the main driver loop.

use hidapi::{HidApi, HidDevice, HidError};

/// VID / PID of the Skilzz Gamecube USB Adaptor.
pub const GC_VID: u16 = 0x0B43;
pub const GC_PID: u16 = 0x0005;

/// Raw 8-byte HID input report.
///
/// Layout (confirmed idle = `00 00 00 80 80 80 80 00`):
///
/// | Byte | Field         | Notes                                         |
/// |------|---------------|-----------------------------------------------|
/// | 0    | Report ID     | Always 0x00                                   |
/// | 1    | Buttons       | A=b0 B=b1 X=b2 Y=b3 Z=b4 R_dig=b5 L_dig=b6 Start=b7 |
/// | 2    | D-pad hat     | bits 3:0 → 0=N 1=NE 2=E 3=SE 4=S 5=SW 6=W 7=NW; ≥8=neutral |
/// | 3    | Left X        | 0x00=left  0x80=center  0xFF=right            |
/// | 4    | Left Y        | 0x00=up    0x80=center  0xFF=down (inverted)  |
/// | 5    | C-stick X     | same scale                                    |
/// | 6    | C-stick Y     | same scale (inverted)                         |
/// | 7    | L trigger     | 0x00=off → 0xFF=fully pressed                 |
///
/// Run `diagnose_buttons.ps1` to confirm bit positions for your unit.
#[derive(Debug, Clone, Copy, Default)]
pub struct GcRawReport {
    pub report_id: u8,
    pub buttons:   u8,
    pub dpad:      u8,
    pub left_x:    u8,
    pub left_y:    u8,
    pub cstick_x:  u8,
    pub cstick_y:  u8,
    pub l_trigger: u8,
}

impl GcRawReport {
    pub fn from_bytes(buf: &[u8; 8]) -> Self {
        Self {
            report_id: buf[0],
            buttons:   buf[1],
            dpad:      buf[2],
            left_x:    buf[3],
            left_y:    buf[4],
            cstick_x:  buf[5],
            cstick_y:  buf[6],
            l_trigger: buf[7],
        }
    }
}

/// Thin wrapper around `HidDevice` that knows how to open the GC adapter.
pub struct HidReader {
    api: HidApi,
}

impl HidReader {
    pub fn new() -> Result<Self, HidError> {
        Ok(Self { api: HidApi::new()? })
    }

    /// Block until the adapter is found, then return an open `HidDevice`.
    pub fn open(&self) -> Result<HidDevice, HidError> {
        self.api.open(GC_VID, GC_PID)
    }

    /// Read one 8-byte report from an already-opened device.
    /// Returns `None` if the device disconnected.
    /// `Ok(0)` from read_timeout means the poll timed out with no data –
    /// we treat that as "retry" rather than disconnect.
    pub fn read_report(device: &HidDevice) -> Option<GcRawReport> {
        let mut buf = [0u8; 8];
        loop {
            match device.read_timeout(&mut buf, 1000) {
                // 8 bytes: hidapi included the 0x00 report-ID byte at buf[0]
                Ok(8) => return Some(GcRawReport::from_bytes(&buf)),
                // 7 bytes: windows-native hidapi stripped the report-ID byte;
                // buf[0] is already the buttons byte.
                Ok(7) => return Some(GcRawReport {
                    report_id: 0x00,
                    buttons:   buf[0],
                    dpad:      buf[1],
                    left_x:    buf[2],
                    left_y:    buf[3],
                    cstick_x:  buf[4],
                    cstick_y:  buf[5],
                    l_trigger: buf[6],
                }),
                Ok(0) => continue,  // poll timeout, no data yet – retry
                Ok(n) => {
                    eprintln!("[HID] unexpected read size: {} bytes", n);
                    return None;
                }
                Err(e) => {
                    eprintln!("[HID] read error: {}", e);
                    return None;
                }
            }
        }
    }
}
