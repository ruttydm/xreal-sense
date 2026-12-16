//! XREAL 1S / One series TCP port 52998 binary telemetry stream parser.
//!
//! Prior art:
//! - `0xcaff/xr-tools` (`packages/xreal_one_driver/src/proto/net/reports.rs`)
//! - `Skarian/one-xr` (`OneXrReportMessageParser.kt`)
//! - `SamiMitwalli/One-Pro-IMU-Retriever-Demo` (`src/imu_reader.py`)
//!
//! Wire framing on TCP `169.254.2.1:52998` (also exposed on `169.254.1.1:52998`):
//! - Bytes `0..2`: Magic `[0x28, 0x36]` (current XREAL One / 1S firmware) or `[0x27, 0x36]` (alt)
//! - Bytes `2..6`: Payload body length as big-endian `u32` (`0x00000080` = 128 bytes for reports)
//! - Bytes `6..134`: 128-byte little-endian report body (total frame size = 134 bytes)
//!
//! Report body layout (offsets relative to byte 6 of the frame):
//! - `0x00..0x08`: `device_id` (`u64` LE)
//! - `0x08..0x10`: `hmd_time_nanos_device` (`u64` LE, monotonic device clock in nanoseconds)
//! - `0x10..0x18`: `reserved_10` (`u64` LE, purpose under investigation)
//! - `0x18..0x1c`: `report_type` (`u32` LE: `0x0B` = IMU, `0x04` = Magnetometer)
//! - `0x1c..0x20`: `gx` (`f32` LE, rad/s)
//! - `0x20..0x24`: `gy` (`f32` LE, rad/s)
//! - `0x24..0x28`: `gz` (`f32` LE, rad/s)
//! - `0x28..0x2c`: `ax` (`f32` LE, m/s^2)
//! - `0x2c..0x30`: `ay` (`f32` LE, m/s^2)
//! - `0x30..0x34`: `az` (`f32` LE, m/s^2)
//! - `0x34..0x38`: `mx` (`f32` LE, magnetometer X when `report_type == 0x04`)
//! - `0x38..0x3c`: `my` (`f32` LE)
//! - `0x3c..0x40`: `mz` (`f32` LE)
//! - `0x40..0x44`: `temperature_c` (`f32` LE, degrees Celsius)
//! - `0x44`: `imu_id` (`u8`)
//! - `0x45..0x48`: `frame_id` (`[u8; 3]`, 24-bit incrementing frame counter)
//! - `0x48..0x80`: 56 trailing bytes (contains sensor marker / firmware metadata / footer)

use serde::Serialize;

pub const PRIMARY_MAGIC: [u8; 2] = [0x28, 0x36];
pub const ALT_MAGIC: [u8; 2] = [0x27, 0x36];
pub const HEADER_LEN: usize = 6;
pub const REPORT_BODY_LEN: usize = 128;
pub const REPORT_FRAME_LEN: usize = HEADER_LEN + REPORT_BODY_LEN;

/// Maximum buffered bytes before dropping stale data to prevent unbounded growth.
const MAX_PENDING_BYTES: usize = 131_072;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportType {
    Imu,
    Magnetometer,
    Unknown(u32),
}

impl ReportType {
    pub fn from_wire(raw: u32) -> Self {
        match raw {
            0x0000_000B => Self::Imu,
            0x0000_0004 => Self::Magnetometer,
            other => Self::Unknown(other),
        }
    }

    pub fn to_wire(self) -> u32 {
        match self {
            Self::Imu => 0x0000_000B,
            Self::Magnetometer => 0x0000_0004,
            Self::Unknown(v) => v,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ReportMessage {
    pub magic: [u8; 2],
    pub device_id: u64,
    pub hmd_time_nanos: u64,
    pub reserved_10: u64,
    pub report_type: ReportType,
    pub gyro: [f32; 3],
    pub accel: [f32; 3],
    pub mag: [f32; 3],
    pub temperature_c: f32,
    pub imu_id: u8,
    pub frame_id: [u8; 3],
    /// Raw trailing bytes (`body[0x48..0x80]`) preserved for diagnostics and probing.
    pub tail: [u8; 56],
}

impl ReportMessage {
    /// Decode a 128-byte report body (excluding the 6-byte magic+length header).
    pub fn decode_body(magic: [u8; 2], body: &[u8]) -> Option<Self> {
        if body.len() != REPORT_BODY_LEN {
            return None;
        }
        let u64_le = |off: usize| -> u64 {
            u64::from_le_bytes(body[off..off + 8].try_into().unwrap())
        };
        let u32_le = |off: usize| -> u32 {
            u32::from_le_bytes(body[off..off + 4].try_into().unwrap())
        };
        let f32_le = |off: usize| -> f32 {
            f32::from_le_bytes(body[off..off + 4].try_into().unwrap())
        };

        let report_type = ReportType::from_wire(u32_le(0x18));
        let mut tail = [0u8; 56];
        tail.copy_from_slice(&body[0x48..0x80]);

        Some(Self {
            magic,
            device_id: u64_le(0x00),
            hmd_time_nanos: u64_le(0x08),
            reserved_10: u64_le(0x10),
            report_type,
            gyro: [f32_le(0x1c), f32_le(0x20), f32_le(0x24)],
            accel: [f32_le(0x28), f32_le(0x2c), f32_le(0x30)],
            mag: [f32_le(0x34), f32_le(0x38), f32_le(0x3c)],
            temperature_c: f32_le(0x40),
            imu_id: body[0x44],
            frame_id: [body[0x45], body[0x46], body[0x47]],
            tail,
        })
    }

    /// 24-bit little-endian frame counter extracted from `frame_id`.
    pub fn frame_counter(&self) -> u32 {
        (self.frame_id[0] as u32)
            | ((self.frame_id[1] as u32) << 8)
            | ((self.frame_id[2] as u32) << 16)
    }

    /// Returns true if all active float fields are finite (guards against stream glitches).
    pub fn is_finite(&self) -> bool {
        match self.report_type {
            ReportType::Imu => {
                self.gyro.iter().all(|v| v.is_finite())
                    && self.accel.iter().all(|v| v.is_finite())
                    && self.temperature_c.is_finite()
            }
            ReportType::Magnetometer => self.mag.iter().all(|v| v.is_finite()),
            ReportType::Unknown(_) => true,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct StreamDiagnostics {
    pub parsed_reports: u64,
    pub imu_reports: u64,
    pub mag_reports: u64,
    pub unknown_report_types: u64,
    pub non_finite_reports: u64,
    pub invalid_lengths: u64,
    pub dropped_bytes: u64,
}

/// Resynchronizing streaming framer for the TCP port 52998 binary report stream.
pub struct StreamParser {
    buf: Vec<u8>,
    pub stats: StreamDiagnostics,
}

impl Default for StreamParser {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamParser {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(8192),
            stats: StreamDiagnostics::default(),
        }
    }

    pub fn push(&mut self, chunk: &[u8]) {
        self.buf.extend_from_slice(chunk);
        if self.buf.len() > MAX_PENDING_BYTES {
            let keep = MAX_PENDING_BYTES.max(HEADER_LEN);
            let drop = self.buf.len() - keep;
            self.buf.drain(..drop);
            self.stats.dropped_bytes += drop as u64;
        }
    }

    /// Extract the next valid framed `ReportMessage` from the internal buffer, if complete.
    pub fn next_report(&mut self) -> Option<ReportMessage> {
        loop {
            if self.buf.len() < HEADER_LEN {
                return None;
            }

            let Some(pos) = find_magic(&self.buf) else {
                // Keep the very last byte in case it is the first byte (0x28/0x27) of a split header.
                let drop = self.buf.len().saturating_sub(1);
                if drop > 0 {
                    self.buf.drain(..drop);
                    self.stats.dropped_bytes += drop as u64;
                }
                return None;
            };

            if pos > 0 {
                self.buf.drain(..pos);
                self.stats.dropped_bytes += pos as u64;
                if self.buf.len() < HEADER_LEN {
                    return None;
                }
            }

            let magic = [self.buf[0], self.buf[1]];
            let body_len =
                u32::from_be_bytes([self.buf[2], self.buf[3], self.buf[4], self.buf[5]]) as usize;

            if body_len != REPORT_BODY_LEN {
                // False magic match inside payload or unexpected packet length: skip 1 byte and resync.
                self.stats.invalid_lengths += 1;
                self.stats.dropped_bytes += 1;
                self.buf.drain(..1);
                continue;
            }

            let frame_len = HEADER_LEN + body_len;
            if self.buf.len() < frame_len {
                return None;
            }

            let report = ReportMessage::decode_body(magic, &self.buf[HEADER_LEN..frame_len]);
            self.buf.drain(..frame_len);

            if let Some(report) = report {
                if !report.is_finite() {
                    self.stats.non_finite_reports += 1;
                    continue;
                }
                self.stats.parsed_reports += 1;
                match report.report_type {
                    ReportType::Imu => self.stats.imu_reports += 1,
                    ReportType::Magnetometer => self.stats.mag_reports += 1,
                    ReportType::Unknown(_) => self.stats.unknown_report_types += 1,
                }
                return Some(report);
            }
        }
    }
}

fn find_magic(buf: &[u8]) -> Option<usize> {
    if buf.len() < 2 {
        return None;
    }
    for i in 0..buf.len() - 1 {
        let b0 = buf[i];
        let b1 = buf[i + 1];
        if (b0 == PRIMARY_MAGIC[0] || b0 == ALT_MAGIC[0]) && b1 == PRIMARY_MAGIC[1] {
            return Some(i);
        }
    }
    None
}

/// Passive framer for unsolicited port 52999 control frames (`magic: u16 BE`, `len: u32 BE`, `body`).
/// Strictly read-only: used by `xreal-sense probe --sniff-control` without ever writing a byte.
#[derive(Debug, Clone)]
pub struct ControlFrame {
    pub magic: u16,
    pub body: Vec<u8>,
}

pub struct ControlStreamParser {
    buf: Vec<u8>,
}

impl Default for ControlStreamParser {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlStreamParser {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(4096),
        }
    }

    pub fn push(&mut self, chunk: &[u8]) {
        self.buf.extend_from_slice(chunk);
        if self.buf.len() > MAX_PENDING_BYTES {
            let drop = self.buf.len() - MAX_PENDING_BYTES;
            self.buf.drain(..drop);
        }
    }

    pub fn next_frame(&mut self) -> Option<ControlFrame> {
        loop {
            if self.buf.len() < HEADER_LEN {
                return None;
            }
            let magic = u16::from_be_bytes([self.buf[0], self.buf[1]]);
            let len =
                u32::from_be_bytes([self.buf[2], self.buf[3], self.buf[4], self.buf[5]]) as usize;
            // Control magics observed on XREAL One series live in 0x2700..=0x28ff with small payloads.
            if !(0x2700..=0x28ff).contains(&magic) || len > 65_536 {
                self.buf.drain(..1);
                continue;
            }
            if self.buf.len() < HEADER_LEN + len {
                return None;
            }
            let body = self.buf[HEADER_LEN..HEADER_LEN + len].to_vec();
            self.buf.drain(..HEADER_LEN + len);
            return Some(ControlFrame { magic, body });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_report_frame(
        magic: [u8; 2],
        device_id: u64,
        ts_ns: u64,
        report_type: u32,
        gyro: [f32; 3],
        accel: [f32; 3],
        mag: [f32; 3],
        temp_c: f32,
    ) -> Vec<u8> {
        let mut frame = Vec::with_capacity(REPORT_FRAME_LEN);
        frame.extend_from_slice(&magic);
        frame.extend_from_slice(&(REPORT_BODY_LEN as u32).to_be_bytes());
        let mut body = [0u8; REPORT_BODY_LEN];
        body[0x00..0x08].copy_from_slice(&device_id.to_le_bytes());
        body[0x08..0x10].copy_from_slice(&ts_ns.to_le_bytes());
        body[0x18..0x1c].copy_from_slice(&report_type.to_le_bytes());
        body[0x1c..0x20].copy_from_slice(&gyro[0].to_le_bytes());
        body[0x20..0x24].copy_from_slice(&gyro[1].to_le_bytes());
        body[0x24..0x28].copy_from_slice(&gyro[2].to_le_bytes());
        body[0x28..0x2c].copy_from_slice(&accel[0].to_le_bytes());
        body[0x2c..0x30].copy_from_slice(&accel[1].to_le_bytes());
        body[0x30..0x34].copy_from_slice(&accel[2].to_le_bytes());
        body[0x34..0x38].copy_from_slice(&mag[0].to_le_bytes());
        body[0x38..0x3c].copy_from_slice(&mag[1].to_le_bytes());
        body[0x3c..0x40].copy_from_slice(&mag[2].to_le_bytes());
        body[0x40..0x44].copy_from_slice(&temp_c.to_le_bytes());
        body[0x44] = 1;
        body[0x45..0x48].copy_from_slice(&[0x34, 0x12, 0x00]);
        frame.extend_from_slice(&body);
        frame
    }

    #[test]
    fn parses_real_xreal_1s_header_prefix() {
        // First 24 bytes captured from the user's XREAL 1S on 169.254.2.1:52998:
        // 28 36 00 00 00 80 f8 49 fe 00 00 00 00 00 36 1a b4 4e ca 00 00 00 da 2b ...
        let real_prefix: [u8; 24] = [
            0x28, 0x36, 0x00, 0x00, 0x00, 0x80, 0xf8, 0x49, 0xfe, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x36, 0x1a, 0xb4, 0x4e, 0xca, 0x00, 0x00, 0x00, 0xda, 0x2b,
        ];
        let mut frame = vec![0u8; REPORT_FRAME_LEN];
        frame[..24].copy_from_slice(&real_prefix);
        // Mark as IMU report and insert plausible gravity + temperature
        frame[6 + 0x18..6 + 0x1c].copy_from_slice(&0x0Bu32.to_le_bytes());
        frame[6 + 0x2c..6 + 0x30].copy_from_slice(&9.81f32.to_le_bytes());
        frame[6 + 0x40..6 + 0x44].copy_from_slice(&32.5f32.to_le_bytes());

        let mut parser = StreamParser::new();
        parser.push(&frame);
        let msg = parser.next_report().expect("valid XREAL 1S frame");
        assert_eq!(msg.magic, [0x28, 0x36]);
        assert_eq!(msg.device_id, 0x0000_0000_00fe_49f8);
        assert_eq!(msg.hmd_time_nanos, 0x0000_00ca_4eb4_1a36); // ~868.903s uptime
        assert_eq!(msg.report_type, ReportType::Imu);
        assert!((msg.accel[1] - 9.81).abs() < 1e-5);
        assert!((msg.temperature_c - 32.5).abs() < 1e-5);
    }

    #[test]
    fn resyncs_across_garbage_and_split_chunks_and_alt_magic() {
        let f1 = build_report_frame(
            PRIMARY_MAGIC,
            42,
            1_000_000,
            0x0B,
            [0.1, -0.2, 0.3],
            [0.0, 9.81, 0.0],
            [0.0; 3],
            35.0,
        );
        let f2 = build_report_frame(
            ALT_MAGIC,
            42,
            2_000_000,
            0x04,
            [0.0; 3],
            [0.0; 3],
            [10.0, 20.0, 30.0],
            35.5,
        );

        let mut wire = vec![0xDE, 0xAD, 0x28, 0x36, 0x00, 0x00, 0x00, 0x01]; // garbage + false magic
        wire.extend_from_slice(&f1);
        wire.extend_from_slice(&[0xFF, 0xEE]);
        wire.extend_from_slice(&f2);

        let mut parser = StreamParser::new();
        let mut out = Vec::new();
        // Feed 7 bytes at a time to stress chunk boundary splitting.
        for chunk in wire.chunks(7) {
            parser.push(chunk);
            while let Some(r) = parser.next_report() {
                out.push(r);
            }
        }

        assert_eq!(out.len(), 2);
        assert_eq!(out[0].report_type, ReportType::Imu);
        assert!((out[0].gyro[0] - 0.1).abs() < 1e-6);
        assert_eq!(out[0].frame_counter(), 0x1234);
        assert_eq!(out[1].report_type, ReportType::Magnetometer);
        assert!((out[1].mag[2] - 30.0).abs() < 1e-6);
        assert_eq!(parser.stats.imu_reports, 1);
        assert_eq!(parser.stats.mag_reports, 1);
        assert_eq!(parser.stats.invalid_lengths, 1);
    }

    #[test]
    fn skips_non_finite_imu_samples() {
        let bad = build_report_frame(
            PRIMARY_MAGIC,
            1,
            100,
            0x0B,
            [f32::NAN, 0.0, 0.0],
            [0.0, 9.81, 0.0],
            [0.0; 3],
            30.0,
        );
        let good = build_report_frame(
            PRIMARY_MAGIC,
            1,
            200,
            0x0B,
            [0.0, 0.0, 0.0],
            [0.0, 9.81, 0.0],
            [0.0; 3],
            30.0,
        );
        let mut parser = StreamParser::new();
        parser.push(&bad);
        parser.push(&good);
        let msg = parser.next_report().expect("should yield good frame");
        assert_eq!(msg.hmd_time_nanos, 200);
        assert_eq!(parser.stats.non_finite_reports, 1);
    }
}
