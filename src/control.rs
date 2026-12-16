//! Safe, allowlisted TCP port 52999 hardware query and control client for XREAL 1S / One series.
//!
//! Strictly excludes dangerous operations (firmware flashing, reboot, shutdown, storage wipe,
//! audio protocol switching). All state-changing writes require `[glasses_control] enabled = true`.

use crate::discovery::{DEFAULT_CONTROL_PORT, discover_links};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpSocket, TcpStream};
use tokio::time::timeout;

const IO_TIMEOUT: Duration = Duration::from_secs(2);

// Verified XREAL 1S port 52999 message IDs (from 0xcaff/xr-tools, Skarian/one-xr, kevindurb/xreal-linux)
mod msg {
    pub const GET_PRODUCT_NAME: u16 = 10230;
    pub const GET_SW_VERSION: u16 = 10013;
    pub const GET_SYSTEM_VERSION: u16 = 10027;
    pub const GET_HW_VERSION: u16 = 10028;
    pub const GET_DSP_VERSION: u16 = 10029;
    pub const GET_ID: u16 = 10025;

    pub const GET_BRIGHTNESS_COUNT: u16 = 10010;
    pub const GET_BRIGHTNESS: u16 = 10011;
    pub const SET_BRIGHTNESS: u16 = 10012;

    pub const GET_EC_COUNT: u16 = 10021;
    pub const GET_EC_LEVEL: u16 = 10022;
    pub const SET_EC_LEVEL: u16 = 10023;
    pub const GET_EC_VALUE: u16 = 10119;

    pub const GET_COLOR_TEMP_COUNT: u16 = 10270;
    pub const GET_COLOR_TEMP: u16 = 10271;
    pub const SET_COLOR_TEMP: u16 = 10272;

    pub const GET_INPUT_MODE: u16 = 10273;
    pub const SET_INPUT_MODE: u16 = 10274;

    pub const GET_ULTRAWIDE: u16 = 10277;
    pub const SET_ULTRAWIDE: u16 = 10278;

    pub const RECENTER: u16 = 10279;

    pub const GET_EIS_ENABLE: u16 = 0x28a6;
    pub const SET_EIS_ENABLE: u16 = 0x28a7;

    pub const GET_PROXIMITY_ENABLE: u16 = 10008;
    pub const SET_PROXIMITY_ENABLE: u16 = 10009;

    pub const GET_SLEEP_TIME: u16 = 10005;
    pub const GET_SLEEP_LEVEL_COUNT: u16 = 10245;
    pub const GET_SLEEP_LEVEL: u16 = 10246;
    pub const SET_SLEEP_LEVEL: u16 = 10247;

    pub const GET_AUDIO_PROTOCOL: u16 = 10091;
    pub const GET_AUDIO_VOLUME_PCT: u16 = 10218;
    pub const GET_CHIP_TEMP: u16 = 10121;
}

/// Official XREAL OSD electrochromic dimming level names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DimmerMode {
    Clear = 0,
    Shade = 1,
    Theater = 2,
}

impl DimmerMode {
    pub fn from_level(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Clear),
            1 => Some(Self::Shade),
            2 => Some(Self::Theater),
            _ => None,
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "0" | "clear" | "lightest" => Some(Self::Clear),
            "1" | "shade" | "middle" | "balanced" => Some(Self::Shade),
            "2" | "theater" | "theatre" | "dimmest" | "dark" => Some(Self::Theater),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Shade => "shade",
            Self::Theater => "theater",
        }
    }
}

/// Official XREAL OSD Auto Shutdown timeout levels (0..=5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoShutdown {
    #[serde(rename = "30s")]
    Sec30 = 0,
    #[serde(rename = "5m")]
    Min5 = 1,
    #[serde(rename = "10m")]
    Min10 = 2,
    #[serde(rename = "20m")]
    Min20 = 3,
    #[serde(rename = "1h")]
    Hour1 = 4,
    #[serde(rename = "never")]
    Never = 5,
}

impl AutoShutdown {
    pub fn from_level(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Sec30),
            1 => Some(Self::Min5),
            2 => Some(Self::Min10),
            3 => Some(Self::Min20),
            4 => Some(Self::Hour1),
            5 => Some(Self::Never),
            _ => None,
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "0" | "30s" | "30" => Some(Self::Sec30),
            "1" | "5m" | "5min" | "300" => Some(Self::Min5),
            "2" | "10m" | "10min" | "600" => Some(Self::Min10),
            "3" | "20m" | "20min" | "1200" => Some(Self::Min20),
            "4" | "1h" | "60m" | "3600" => Some(Self::Hour1),
            "5" | "never" | "off" => Some(Self::Never),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sec30 => "30s",
            Self::Min5 => "5m",
            Self::Min10 => "10m",
            Self::Min20 => "20m",
            Self::Hour1 => "1h",
            Self::Never => "never",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlassesState {
    pub connected: bool,
    pub product_name: Option<String>,
    pub sw_version: Option<String>,
    pub system_version: Option<String>,
    pub hw_version: Option<String>,
    pub dsp_version: Option<String>,
    pub serial_id: Option<String>,

    pub brightness: Option<u8>,
    pub brightness_levels: Option<u8>,
    pub dimmer: Option<DimmerMode>,
    pub dimmer_levels: Option<u8>,
    pub dimmer_raw: Option<u8>,
    pub color_temp: Option<u8>,
    pub color_temp_levels: Option<u8>,

    pub ultrawide: Option<bool>,
    pub stabilizer: Option<bool>,
    pub mode_3d: Option<bool>,

    pub auto_shutdown: Option<AutoShutdown>,
    pub auto_shutdown_secs: Option<u32>,
    pub auto_shutdown_levels: Option<u8>,
    pub proximity_sleep: Option<bool>,

    pub audio_protocol: Option<String>,
    pub amp_volume_pct: Option<u8>,
    pub chip_temp_c: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassesCommand {
    Brightness(u8),
    Dimmer(DimmerMode),
    ColorTemp(u8),
    UltraWide(bool),
    Stabilizer(bool),
    Mode3d(bool),
    AutoShutdown(AutoShutdown),
    ProximitySleep(bool),
    Recenter,
}

pub struct GlassesControlClient {
    stream: TcpStream,
    next_tx: u32,
}

impl GlassesControlClient {
    pub async fn connect_discovered() -> Result<Self, String> {
        let links = discover_links(DEFAULT_CONTROL_PORT);
        if links.is_empty() {
            return Err("No XREAL glasses USB network link (vendor 3318) found".to_string());
        }
        let mut last_err = String::new();
        for link in links {
            match Self::connect_addr(Some(link.local_ip), link.peer_ip, DEFAULT_CONTROL_PORT).await
            {
                Ok(client) => return Ok(client),
                Err(e) => last_err = format!("{} ({}): {e}", link.peer_ip, link.interface),
            }
        }
        Err(format!("Failed to connect to port {DEFAULT_CONTROL_PORT}: {last_err}"))
    }

    pub async fn connect_addr(
        local_ip: Option<Ipv4Addr>,
        peer_ip: Ipv4Addr,
        port: u16,
    ) -> Result<Self, std::io::Error> {
        let sock = TcpSocket::new_v4()?;
        if let Some(lip) = local_ip {
            sock.bind(SocketAddr::V4(SocketAddrV4::new(lip, 0)))?;
        }
        let remote = SocketAddr::V4(SocketAddrV4::new(peer_ip, port));
        let stream = timeout(IO_TIMEOUT, sock.connect(remote))
            .await
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "connect timeout"))??;
        let _ = stream.set_nodelay(true);
        Ok(Self { stream, next_tx: 1 })
    }

    /// Fetch the full live read-only hardware state snapshot from port 52999.
    pub async fn query_state(&mut self) -> GlassesState {
        let mut st = GlassesState {
            connected: true,
            ..Default::default()
        };

        st.product_name = self.get_string(msg::GET_PRODUCT_NAME).await.ok();
        st.sw_version = self.get_string(msg::GET_SW_VERSION).await.ok();
        st.system_version = self.get_string(msg::GET_SYSTEM_VERSION).await.ok();
        st.hw_version = self.get_string(msg::GET_HW_VERSION).await.ok();
        st.dsp_version = self.get_string(msg::GET_DSP_VERSION).await.ok();
        st.serial_id = self.get_string(msg::GET_ID).await.ok();

        st.brightness_levels = self.get_u32(msg::GET_BRIGHTNESS_COUNT).await.ok().map(|v| v as u8);
        st.brightness = self.get_u32(msg::GET_BRIGHTNESS).await.ok().map(|v| v as u8);
        st.dimmer_levels = self.get_u32(msg::GET_EC_COUNT).await.ok().map(|v| v as u8);
        st.dimmer = self
            .get_u32(msg::GET_EC_LEVEL)
            .await
            .ok()
            .and_then(|v| DimmerMode::from_level(v as u8));
        st.dimmer_raw = self.get_u32(msg::GET_EC_VALUE).await.ok().map(|v| v as u8);

        st.color_temp_levels = self
            .get_u32(msg::GET_COLOR_TEMP_COUNT)
            .await
            .ok()
            .map(|v| v as u8);
        st.color_temp = self.get_u32(msg::GET_COLOR_TEMP).await.ok().map(|v| v as u8);

        st.ultrawide = self.get_u32(msg::GET_ULTRAWIDE).await.ok().map(|v| v != 0);
        st.stabilizer = self.get_u32(msg::GET_EIS_ENABLE).await.ok().map(|v| v != 0);
        st.mode_3d = self.get_u32(msg::GET_INPUT_MODE).await.ok().map(|v| v != 0);

        st.auto_shutdown_levels = self
            .get_u32(msg::GET_SLEEP_LEVEL_COUNT)
            .await
            .ok()
            .map(|v| v as u8);
        st.auto_shutdown = self
            .get_u32(msg::GET_SLEEP_LEVEL)
            .await
            .ok()
            .and_then(|v| AutoShutdown::from_level(v as u8));
        st.auto_shutdown_secs = self.get_u32(msg::GET_SLEEP_TIME).await.ok();
        st.proximity_sleep = self
            .get_u32(msg::GET_PROXIMITY_ENABLE)
            .await
            .ok()
            .map(|v| v != 0);

        st.audio_protocol = self.get_u32(msg::GET_AUDIO_PROTOCOL).await.ok().map(|v| {
            match v {
                0 => "UAC".to_string(),
                1 => "DP".to_string(),
                other => format!("mode-{other}"),
            }
        });
        st.amp_volume_pct = self
            .get_u32(msg::GET_AUDIO_VOLUME_PCT)
            .await
            .ok()
            .map(|v| v as u8);
        st.chip_temp_c = self.get_f32(msg::GET_CHIP_TEMP).await.ok();

        st
    }

    /// Fast single-property brightness read (`(level, max_level)`, typically <5 ms).
    pub async fn get_brightness(&mut self) -> Result<(u8, u8), String> {
        let level = self.get_u32(msg::GET_BRIGHTNESS).await? as u8;
        let max_level = self
            .get_u32(msg::GET_BRIGHTNESS_COUNT)
            .await
            .ok()
            .and_then(|c| (c > 0).then(|| (c - 1) as u8))
            .unwrap_or(9);
        Ok((level.min(max_level), max_level))
    }

    /// Step brightness by `delta` (`-1`, `+1`, etc.), clamped to `0..=max_level`.
    /// Returns `(new_level, max_level)`.
    pub async fn step_brightness(&mut self, delta: i8) -> Result<(u8, u8), String> {
        let (cur, max_level) = self.get_brightness().await?;
        let next = (cur as i16 + delta as i16).clamp(0, max_level as i16) as u8;
        if next != cur {
            self.set_numeric(msg::SET_BRIGHTNESS, next as u64).await?;
        }
        Ok((next, max_level))
    }

    /// Step electrochromic dimming (`Clear <-> Shade <-> Theater`), clamped to `0..=2`.
    pub async fn step_dimmer(&mut self, delta: i8) -> Result<DimmerMode, String> {
        let cur = self.get_u32(msg::GET_EC_LEVEL).await? as i16;
        let next_lvl = (cur + delta as i16).clamp(0, 2) as u8;
        let mode = DimmerMode::from_level(next_lvl).unwrap_or(DimmerMode::Theater);
        if next_lvl as i16 != cur {
            self.set_numeric(msg::SET_EC_LEVEL, mode as u64).await?;
        }
        Ok(mode)
    }

    /// Execute one allowlisted safe hardware control command.
    pub async fn execute(&mut self, cmd: GlassesCommand) -> Result<(), String> {
        match cmd {
            GlassesCommand::Brightness(v) => {
                if v > 9 {
                    return Err("brightness must be 0..=9".into());
                }
                self.set_numeric(msg::SET_BRIGHTNESS, v as u64).await
            }
            GlassesCommand::Dimmer(mode) => self.set_numeric(msg::SET_EC_LEVEL, mode as u64).await,
            GlassesCommand::ColorTemp(v) => {
                if v > 8 {
                    return Err("color_temp must be 0..=8".into());
                }
                self.set_numeric(msg::SET_COLOR_TEMP, v as u64).await
            }
            GlassesCommand::UltraWide(on) => {
                self.set_numeric(msg::SET_ULTRAWIDE, u64::from(on)).await
            }
            GlassesCommand::Stabilizer(on) => {
                self.set_numeric(msg::SET_EIS_ENABLE, u64::from(on)).await
            }
            GlassesCommand::Mode3d(on) => {
                self.set_numeric(msg::SET_INPUT_MODE, u64::from(on)).await
            }
            GlassesCommand::AutoShutdown(level) => {
                self.set_numeric(msg::SET_SLEEP_LEVEL, level as u64).await
            }
            GlassesCommand::ProximitySleep(on) => {
                self.set_numeric(msg::SET_PROXIMITY_ENABLE, u64::from(on))
                    .await
            }
            GlassesCommand::Recenter => {
                let inner = self.transaction(msg::RECENTER, &[0x18, 0x00]).await?;
                check_status_ok(&inner)
            }
        }
    }

    async fn get_u32(&mut self, magic: u16) -> Result<u32, String> {
        let inner = self.transaction(magic, &[0x18, 0x00]).await?;
        check_status_ok(&inner)?;
        Ok(find_varint_field(&inner, 2).unwrap_or(0) as u32)
    }

    async fn get_f32(&mut self, magic: u16) -> Result<f32, String> {
        let inner = self.transaction(magic, &[0x18, 0x00]).await?;
        check_status_ok(&inner)?;
        find_f32_field(&inner, 2).ok_or_else(|| format!("missing float field in 0x{magic:04x}"))
    }

    async fn get_string(&mut self, magic: u16) -> Result<String, String> {
        let inner = self.transaction(magic, &[0x18, 0x00]).await?;
        check_status_ok(&inner)?;
        let bytes = find_bytes_field(&inner, 2)
            .ok_or_else(|| format!("missing string field in 0x{magic:04x}"))?;
        String::from_utf8(bytes.to_vec()).map_err(|e| format!("invalid utf8: {e}"))
    }

    async fn set_numeric(&mut self, magic: u16, value: u64) -> Result<(), String> {
        let req = encode_set_numeric_request(value);
        let inner = self.transaction(magic, &req).await?;
        check_status_ok(&inner)
    }

    async fn transaction(&mut self, magic: u16, body: &[u8]) -> Result<Vec<u8>, String> {
        let tx_id = self.next_tx;
        self.next_tx = self.next_tx.wrapping_add(1).max(1);

        let mut frame = Vec::with_capacity(10 + body.len());
        frame.extend_from_slice(&magic.to_be_bytes());
        frame.extend_from_slice(&((body.len() + 4) as u32).to_be_bytes());
        frame.extend_from_slice(&(tx_id | 0x8000_0000).to_be_bytes());
        frame.extend_from_slice(body);

        timeout(IO_TIMEOUT, self.stream.write_all(&frame))
            .await
            .map_err(|_| format!("write timeout for 0x{magic:04x}"))?
            .map_err(|e| format!("write error: {e}"))?;

        // Read frames until we see our matching magic + tx_id (skip unsolicited 0x278a temp frames).
        for _ in 0..16 {
            let mut hdr = [0u8; 6];
            timeout(IO_TIMEOUT, self.stream.read_exact(&mut hdr))
                .await
                .map_err(|_| format!("read timeout waiting for 0x{magic:04x}"))?
                .map_err(|e| format!("read error: {e}"))?;
            let rmagic = u16::from_be_bytes([hdr[0], hdr[1]]);
            let rlen = u32::from_be_bytes([hdr[2], hdr[3], hdr[4], hdr[5]]) as usize;
            if rlen > 1_048_576 {
                return Err(format!("invalid response length {rlen} for 0x{rmagic:04x}"));
            }
            let mut payload = vec![0u8; rlen];
            timeout(IO_TIMEOUT, self.stream.read_exact(&mut payload))
                .await
                .map_err(|_| format!("payload timeout for 0x{rmagic:04x}"))?
                .map_err(|e| format!("payload read error: {e}"))?;

            if rmagic == magic && payload.len() >= 4 {
                let rtx = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]])
                    & 0x7FFF_FFFF;
                if rtx == tx_id {
                    return unwrap_response_envelope(&payload[4..]);
                }
            }
        }
        Err(format!("did not receive response for 0x{magic:04x}"))
    }
}

/// Encode `SetPropertyRequest<SetNumericProperty>`:
/// outer field 3 (len-delimited, tag `0x1a`), inner field 1 (varint, tag `0x08`) + value.
pub fn encode_set_numeric_request(value: u64) -> Vec<u8> {
    let mut val_bytes = Vec::new();
    encode_varint(value, &mut val_bytes);
    let mut out = Vec::with_capacity(3 + val_bytes.len());
    out.push(0x1a);
    encode_varint((1 + val_bytes.len()) as u64, &mut out);
    out.push(0x08);
    out.extend_from_slice(&val_bytes);
    out
}

fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

fn decode_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    while *pos < buf.len() && shift < 64 {
        let b = buf[*pos];
        *pos += 1;
        val |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Some(val);
        }
        shift += 7;
    }
    None
}

/// Unwrap outer protobuf envelope: field 4 (tag `0x22`, len-delimited).
pub fn unwrap_response_envelope(payload: &[u8]) -> Result<Vec<u8>, String> {
    let mut pos = 0;
    let Some(tag) = decode_varint(payload, &mut pos) else {
        return Err("empty response payload".into());
    };
    if tag != 0x22 {
        return Err(format!("unexpected outer envelope tag 0x{tag:x}"));
    }
    let Some(len) = decode_varint(payload, &mut pos) else {
        return Err("truncated envelope length".into());
    };
    let end = pos.saturating_add(len as usize);
    if end > payload.len() {
        return Err("envelope extends past payload".into());
    }
    Ok(payload[pos..end].to_vec())
}

fn check_status_ok(inner: &[u8]) -> Result<(), String> {
    if let Some(status) = find_varint_field(inner, 1) {
        if status != 0 {
            return Err(format!("glasses rejected command (status={status})"));
        }
    }
    Ok(())
}

fn find_varint_field(buf: &[u8], target: u64) -> Option<u64> {
    let mut pos = 0;
    while pos < buf.len() {
        let tag = decode_varint(buf, &mut pos)?;
        let fnum = tag >> 3;
        let wt = tag & 7;
        match wt {
            0 => {
                let v = decode_varint(buf, &mut pos)?;
                if fnum == target {
                    return Some(v);
                }
            }
            2 => {
                let len = decode_varint(buf, &mut pos)? as usize;
                pos = pos.checked_add(len)?;
            }
            5 => pos = pos.checked_add(4)?,
            1 => pos = pos.checked_add(8)?,
            _ => return None,
        }
    }
    None
}

fn find_f32_field(buf: &[u8], target: u64) -> Option<f32> {
    let mut pos = 0;
    while pos < buf.len() {
        let tag = decode_varint(buf, &mut pos)?;
        let fnum = tag >> 3;
        let wt = tag & 7;
        match wt {
            0 => {
                decode_varint(buf, &mut pos)?;
            }
            2 => {
                let len = decode_varint(buf, &mut pos)? as usize;
                pos = pos.checked_add(len)?;
            }
            5 => {
                if pos + 4 > buf.len() {
                    return None;
                }
                let val = f32::from_le_bytes(buf[pos..pos + 4].try_into().ok()?);
                pos += 4;
                if fnum == target {
                    return Some(val);
                }
            }
            1 => pos = pos.checked_add(8)?,
            _ => return None,
        }
    }
    None
}

fn find_bytes_field<'a>(buf: &'a [u8], target: u64) -> Option<&'a [u8]> {
    let mut pos = 0;
    while pos < buf.len() {
        let tag = decode_varint(buf, &mut pos)?;
        let fnum = tag >> 3;
        let wt = tag & 7;
        match wt {
            0 => {
                decode_varint(buf, &mut pos)?;
            }
            2 => {
                let len = decode_varint(buf, &mut pos)? as usize;
                let end = pos.checked_add(len)?;
                if end > buf.len() {
                    return None;
                }
                let slice = &buf[pos..end];
                pos = end;
                if fnum == target {
                    return Some(slice);
                }
            }
            5 => pos = pos.checked_add(4)?,
            1 => pos = pos.checked_add(8)?,
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_set_numeric_property_correctly() {
        assert_eq!(encode_set_numeric_request(0), vec![0x1a, 0x02, 0x08, 0x00]);
        assert_eq!(encode_set_numeric_request(2), vec![0x1a, 0x02, 0x08, 0x02]);
        assert_eq!(encode_set_numeric_request(9), vec![0x1a, 0x02, 0x08, 0x09]);
    }

    #[test]
    fn decodes_real_xreal_1s_responses() {
        // Real response from NRGlassesGetSWVersion: 22 16 12 14 "1.9.1.20260914175625"
        let mut sw = vec![0x22, 0x16, 0x12, 0x14];
        sw.extend_from_slice(b"1.9.1.20260914175625");
        let inner = unwrap_response_envelope(&sw).unwrap();
        check_status_ok(&inner).unwrap();
        assert_eq!(
            std::str::from_utf8(find_bytes_field(&inner, 2).unwrap()).unwrap(),
            "1.9.1.20260914175625"
        );

        // Real response for value 0: 22 00
        let zero = unwrap_response_envelope(&[0x22, 0x00]).unwrap();
        check_status_ok(&zero).unwrap();
        assert_eq!(find_varint_field(&zero, 2).unwrap_or(0), 0);

        // Real error 5004 response: 22 03 08 8c 27
        let err = unwrap_response_envelope(&[0x22, 0x03, 0x08, 0x8c, 0x27]).unwrap();
        let msg = check_status_ok(&err).unwrap_err();
        assert!(msg.contains("5004"), "unexpected error: {msg}");
    }

    #[test]
    fn parses_official_dimmer_and_shutdown_names() {
        assert_eq!(DimmerMode::parse_str("Clear"), Some(DimmerMode::Clear));
        assert_eq!(DimmerMode::parse_str("shade"), Some(DimmerMode::Shade));
        assert_eq!(DimmerMode::parse_str("Theater"), Some(DimmerMode::Theater));
        assert_eq!(AutoShutdown::parse_str("10m"), Some(AutoShutdown::Min10));
        assert_eq!(AutoShutdown::parse_str("never"), Some(AutoShutdown::Never));
    }
}
