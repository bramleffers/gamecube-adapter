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
/// | 1    | Buttons       | A=b0 B=b1 X=b2 Y=b3 L_dig=b4 R_dig=b5 Z=b6 Start=b7 |
/// | 2    | D-pad bitmask | Left=0x01 Right=0x02 Down=0x04 Up=0x08; 0x00=neutral |
/// | 3    | Left X        | 0x00=left  0x80=center  0xFF=right            |
/// | 4    | Left Y        | 0x00=up    0x80=center  0xFF=down (inverted)  |
/// | 5    | C-stick X     | same scale                                    |
/// | 6    | C-stick Y     | same scale (inverted)                         |
/// | 7    | Triggers      | high nibble = L analog, low nibble = R analog (0x0–0xF) |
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
    /// Parse an 8-byte HID report buffer into a `GcRawReport`.
    ///
    /// On non-macOS platforms this is the primary parsing path for 8-byte reads
    /// (where buf[0] is the report ID).  On macOS the report ID is stripped by
    /// IOHIDManager, so `read_report()` constructs the struct directly — but
    /// this function is still available for tests and offline parsing.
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

// ── Tests ────────────────────────────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_bytes_idle() {
        // Idle report: 00 00 00 80 80 80 80 00
        let buf = [0x00, 0x00, 0x00, 0x80, 0x80, 0x80, 0x80, 0x00];
        let r = GcRawReport::from_bytes(&buf);
        assert_eq!(r.report_id, 0x00);
        assert_eq!(r.buttons, 0x00);
        assert_eq!(r.dpad, 0x00);
        assert_eq!(r.left_x, 0x80);
        assert_eq!(r.left_y, 0x80);
        assert_eq!(r.cstick_x, 0x80);
        assert_eq!(r.cstick_y, 0x80);
        assert_eq!(r.l_trigger, 0x00);
    }

    #[test]
    fn from_bytes_all_buttons_pressed() {
        let buf = [0x00, 0xFF, 0x00, 0x80, 0x80, 0x80, 0x80, 0xFF];
        let r = GcRawReport::from_bytes(&buf);
        assert_eq!(r.buttons, 0xFF);
        assert_eq!(r.l_trigger, 0xFF);
    }

    #[test]
    fn from_bytes_stick_extremes() {
        // Left stick full right + down, C-stick full left + up
        let buf = [0x00, 0x00, 0x08, 0xFF, 0xFF, 0x00, 0x00, 0x00];
        let r = GcRawReport::from_bytes(&buf);
        assert_eq!(r.left_x, 0xFF);
        assert_eq!(r.left_y, 0xFF);
        assert_eq!(r.cstick_x, 0x00);
        assert_eq!(r.cstick_y, 0x00);
    }

    #[test]
    fn default_is_zeroed() {
        let r = GcRawReport::default();
        assert_eq!(r.report_id, 0);
        assert_eq!(r.buttons, 0);
        assert_eq!(r.dpad, 0);
        assert_eq!(r.left_x, 0);
        assert_eq!(r.left_y, 0);
        assert_eq!(r.cstick_x, 0);
        assert_eq!(r.cstick_y, 0);
        assert_eq!(r.l_trigger, 0);
    }

    #[test]
    fn vid_pid_constants() {
        assert_eq!(GC_VID, 0x0B43);
        assert_eq!(GC_PID, 0x0005);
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

    /// Wait at most `timeout_ms` for one 8-byte report from an opened device.
    ///
    /// The adapter only sends ~7 reports per second while nothing changes (and
    /// ~125 per second while sticks or buttons move), so anything that must run
    /// on a steady clock (rumble, hold timers) polls with a short timeout and
    /// treats `Idle` as "state unchanged". A read error means disconnected.
    ///
    /// ## Platform quirk
    ///
    /// On **Windows**, hidapi may include the 0x00 report-ID at buf[0] (8 bytes)
    /// or strip it (7 bytes), depending on the backend.
    ///
    /// On **macOS**, IOHIDManager *always* strips the report-ID for devices
    /// whose report ID is 0.  When the underlying HID report is 8 bytes
    /// (including the report-ID), macOS delivers **7 data bytes**.  However,
    /// hidapi may zero-pad to 8 bytes in some configurations — those 8 bytes
    /// do NOT start with the report ID, so we must parse from buf[0] on macOS
    /// regardless of length.
    pub fn poll_report(device: &HidDevice, timeout_ms: i32) -> Poll {
        let mut buf = [0u8; 8];
        {
            match device.read_timeout(&mut buf, timeout_ms) {
                Ok(n @ 7..=8) => {
                    // macOS IOHIDManager always strips the report-ID byte for
                    // report-ID-0 devices, so data starts at buf[0] whether we
                    // got 7 or 8 bytes.  On Windows, 8 bytes means buf[0] is
                    // the report ID and data starts at buf[1].
                    #[cfg(target_os = "macos")]
                    {
                        let _ = n; // used only for the match arm
                        return Poll::Report(GcRawReport {
                            report_id: 0x00,
                            buttons:   buf[0],
                            dpad:      buf[1],
                            left_x:    buf[2],
                            left_y:    buf[3],
                            cstick_x:  buf[4],
                            cstick_y:  buf[5],
                            l_trigger: buf[6],
                        });
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        if n == 8 {
                            return Poll::Report(GcRawReport::from_bytes(&buf));
                        } else {
                            return Poll::Report(GcRawReport {
                                report_id: 0x00,
                                buttons:   buf[0],
                                dpad:      buf[1],
                                left_x:    buf[2],
                                left_y:    buf[3],
                                cstick_x:  buf[4],
                                cstick_y:  buf[5],
                                l_trigger: buf[6],
                            });
                        }
                    }
                }
                Ok(0) => Poll::Idle,  // timeout, no new report
                Ok(n) => {
                    eprintln!("[HID] unexpected read size: {} bytes", n);
                    Poll::Disconnected
                }
                Err(e) => {
                    eprintln!("[HID] read error: {}", e);
                    Poll::Disconnected
                }
            }
        }
    }
}

/// Result of [`HidReader::poll_report`].
pub enum Poll {
    Report(GcRawReport),
    Idle,
    Disconnected,
}
