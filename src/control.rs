//! Safe, allowlisted TCP port 52999 hardware query and control client for XREAL 1S / One series.
//!
//! Strictly excludes dangerous operations (firmware flashing, reboot, shutdown, storage wipe,
//! audio protocol switching). All state-changing writes require `[glasses_control] enabled = true`.

use crate::discovery::{DEFAULT_CONTROL_PORT, discover_links};
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpSocket, TcpStream};
use tokio::time::timeout;

const IO_TIMEOUT: Duration = Duration::from_secs(2);

/// Status the glasses answer for a few seconds after an ultrawide / 3D switch.
const STATUS_BUSY: u64 = 5001;
/// How long to keep retrying through that busy window (~5 s measured on the 1S).
const BUSY_WAIT: Duration = Duration::from_secs(12);
/// The glasses animate size and distance changes over 500 ms.
const SCREEN_SETTLE: Duration = Duration::from_millis(600);

/// Fallback spatial-screen limits (firmware config), used when the glasses don't report their own.
const SIZE_LIMITS_PCT: (u16, u16) = (80, 130);
const SIZE_LIMITS_ULTRAWIDE_PCT: (u16, u16) = (85, 120);
const DISTANCE_LIMITS_DM: (u16, u16) = (10, 100);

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

    // Spatial screen size ("diagonal FOV factor", 1.0 = fills the view) and distance ("depth", metres).
    // Names from XREAL's own libnr_driver.so; size/distance get+set also used by GarfDev/xreal-one-control-panel.
    pub const GET_SCREEN_SIZE_RANGE: u16 = 0x289c;
    pub const GET_SCREEN_SIZE: u16 = 0x289d;
    pub const SET_SCREEN_SIZE: u16 = 0x289e;
    pub const GET_SCREEN_DISTANCE_RANGE: u16 = 0x289f;
    pub const GET_SCREEN_DISTANCE: u16 = 0x28a0;
    pub const SET_SCREEN_DISTANCE: u16 = 0x28a1;
    pub const GET_SCREEN_DIAGONAL_INCHES: u16 = 0x28b9;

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

    /// Spatial screen size in percent (`100` fills the view). 2D, 3D and ultrawide each keep their own.
    pub screen_size_pct: Option<u16>,
    pub screen_size_min_pct: Option<u16>,
    pub screen_size_max_pct: Option<u16>,
    pub screen_distance_m: Option<f64>,
    pub screen_distance_min_m: Option<f64>,
    pub screen_distance_max_m: Option<f64>,
    /// Simulated diagonal, as shown in the glasses' own menu.
    pub screen_diagonal_in: Option<u16>,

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
    /// Spatial screen size in percent.
    ScreenSize(u16),
    /// Spatial screen distance in decimetres (the glasses' finest step is 0.1 m).
    ScreenDistance(u16),
    AutoShutdown(AutoShutdown),
    ProximitySleep(bool),
    Recenter,
}

impl GlassesCommand {
    /// Commands the glasses reject as busy right after an ultrawide / 3D switch.
    pub fn waits_when_busy(self) -> bool {
        matches!(
            self,
            Self::UltraWide(_) | Self::Mode3d(_) | Self::ScreenSize(_) | Self::ScreenDistance(_)
        )
    }
}

/// Target of a relative size / distance change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenStep {
    By(i32),
    Min,
    Max,
}

impl ScreenStep {
    /// Resolve against the current value. A current value outside the limits (the glasses allow
    /// that in 2D after a distance change) never moves against the requested direction.
    fn resolve(self, current: u16, (min, max): (u16, u16)) -> u16 {
        match self {
            Self::Min => min,
            Self::Max => max,
            Self::By(d) if (d > 0 && current >= max) || (d < 0 && current <= min) => current,
            Self::By(d) => (current as i32)
                .saturating_add(d)
                .clamp(min as i32, max as i32) as u16,
        }
    }
}

/// Result of a size / distance step: the new value, its limits, and the resulting diagonal if known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenStepResult {
    pub value: u16,
    pub min: u16,
    pub max: u16,
    pub diagonal_in: Option<u16>,
}

/// Parse a screen size such as `110` or `110%` into percent.
pub fn parse_size_pct(s: &str) -> Result<u16, String> {
    parse_scaled(s.trim().trim_end_matches('%'), 1.0)
        .and_then(|v| u16::try_from(v).ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| format!("invalid size '{s}' (expected a percentage such as 100)"))
}

/// Parse a screen distance such as `4`, `4.5` or `4.5m` into decimetres.
pub fn parse_distance_dm(s: &str) -> Result<u16, String> {
    parse_scaled(s.trim().trim_end_matches(['m', 'M']), 10.0)
        .and_then(|v| u16::try_from(v).ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| format!("invalid distance '{s}' (expected metres such as 4 or 4.5)"))
}

/// Parse a step: `up` / `down` (by `default_step`), `min`, `max`, or a signed amount.
/// `scale` converts the typed unit to the internal one (percent: 1, metres to decimetres: 10).
pub fn parse_screen_step(s: &str, default_step: i32, scale: f64) -> Result<ScreenStep, String> {
    let t = s.trim().to_ascii_lowercase();
    match t.as_str() {
        "up" | "+" | "inc" => Ok(ScreenStep::By(default_step)),
        "down" | "-" | "dec" => Ok(ScreenStep::By(-default_step)),
        "min" => Ok(ScreenStep::Min),
        "max" => Ok(ScreenStep::Max),
        other => parse_scaled(other.trim_end_matches(['%', 'm']), scale)
            .filter(|v| *v != 0)
            .map(ScreenStep::By)
            .ok_or_else(|| {
                format!("invalid step '{s}' (use up, down, min, max, or an amount such as +5 or -0.5)")
            }),
    }
}

fn parse_scaled(s: &str, scale: f64) -> Option<i32> {
    let v = s.trim().parse::<f64>().ok()? * scale;
    (v.is_finite() && v.abs() <= 10_000.0).then(|| v.round() as i32)
}

pub fn dm_to_m(dm: u16) -> f64 {
    dm as f64 / 10.0
}

pub fn m_to_dm(m: f64) -> u16 {
    (m * 10.0).round().clamp(1.0, 10_000.0) as u16
}

fn is_busy_error(e: &str) -> bool {
    e.contains(&format!("(status={STATUS_BUSY})"))
}

/// Run `op` again while the glasses answer "busy" after a mode switch.
pub async fn retry_while_busy<T, F, Fut>(mut op: F) -> Result<T, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, String>>,
{
    let deadline = tokio::time::Instant::now() + BUSY_WAIT;
    loop {
        match op().await {
            Err(e) if is_busy_error(&e) && tokio::time::Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
            res => return res,
        }
    }
}

/// Connect and run one command, waiting out the busy window for commands it affects.
pub async fn execute_when_ready(cmd: GlassesCommand) -> Result<(), String> {
    let run = || async move {
        GlassesControlClient::connect_discovered()
            .await?
            .execute(cmd)
            .await
    };
    if cmd.waits_when_busy() {
        retry_while_busy(run).await
    } else {
        run().await
    }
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

        // Last, and only while the size getter answers, so firmware without these commands
        // still reports everything above.
        if let Ok(pct) = self.get_screen_size_pct().await {
            st.screen_size_pct = Some(pct);
            let (min, max) = self.screen_size_limits().await;
            st.screen_size_min_pct = Some(min);
            st.screen_size_max_pct = Some(max);
            if let Ok(dm) = self.get_screen_distance_dm().await {
                st.screen_distance_m = Some(dm_to_m(dm));
                let (min, max) = self.screen_distance_limits().await;
                st.screen_distance_min_m = Some(dm_to_m(min));
                st.screen_distance_max_m = Some(dm_to_m(max));
            }
            st.screen_diagonal_in = self.get_screen_diagonal_in().await;
        }

        st
    }

    pub async fn get_screen_size_pct(&mut self) -> Result<u16, String> {
        let f = self.get_f32(msg::GET_SCREEN_SIZE).await?;
        to_units(f, 100.0).ok_or_else(|| format!("implausible screen size factor {f}"))
    }

    pub async fn get_screen_distance_dm(&mut self) -> Result<u16, String> {
        let m = self.get_f32(msg::GET_SCREEN_DISTANCE).await?;
        to_units(m, 10.0).ok_or_else(|| format!("implausible screen distance {m} m"))
    }

    async fn get_screen_diagonal_in(&mut self) -> Option<u16> {
        self.get_f32(msg::GET_SCREEN_DIAGONAL_INCHES)
            .await
            .ok()
            .and_then(|v| to_units(v, 1.0))
    }

    /// Allowed size in percent for the current mode, as reported by the glasses.
    async fn screen_size_limits(&mut self) -> (u16, u16) {
        if let Some(r) = self.get_range(msg::GET_SCREEN_SIZE_RANGE, 100.0).await {
            return r;
        }
        match self.get_u32(msg::GET_ULTRAWIDE).await {
            Ok(v) if v != 0 => SIZE_LIMITS_ULTRAWIDE_PCT,
            _ => SIZE_LIMITS_PCT,
        }
    }

    /// Allowed distance in decimetres for the current mode, as reported by the glasses.
    async fn screen_distance_limits(&mut self) -> (u16, u16) {
        self.get_range(msg::GET_SCREEN_DISTANCE_RANGE, 10.0)
            .await
            .unwrap_or(DISTANCE_LIMITS_DM)
    }

    /// Step the spatial screen size (percent).
    pub async fn step_screen_size(&mut self, step: ScreenStep) -> Result<ScreenStepResult, String> {
        let cur = self.get_screen_size_pct().await?;
        let (min, max) = self.screen_size_limits().await;
        let inches = self.get_screen_diagonal_in().await;
        let value = step.resolve(cur, (min, max));
        if value != cur {
            self.set_f32(msg::SET_SCREEN_SIZE, value as f32 / 100.0).await?;
        }
        Ok(ScreenStepResult {
            value,
            min,
            max,
            // Reading it back now would catch the resize animation; the diagonal is linear in size.
            diagonal_in: inches
                .map(|i| (i as f64 * value as f64 / cur.max(1) as f64).round() as u16),
        })
    }

    /// Step the spatial screen distance (decimetres).
    pub async fn step_screen_distance(
        &mut self,
        step: ScreenStep,
    ) -> Result<ScreenStepResult, String> {
        let cur = self.get_screen_distance_dm().await?;
        let (min, max) = self.screen_distance_limits().await;
        let value = step.resolve(cur, (min, max));
        if value != cur {
            self.set_f32(msg::SET_SCREEN_DISTANCE, dm_to_m(value) as f32)
                .await?;
        }
        Ok(ScreenStepResult {
            value,
            min,
            max,
            diagonal_in: None,
        })
    }

    /// Bring size and distance to a saved setup, clamped to what the current mode allows.
    /// Distance goes first: in 2D, changing it also changes the size.
    pub async fn apply_screen_geometry(
        &mut self,
        size_pct: Option<u16>,
        distance_dm: Option<u16>,
    ) -> Result<Vec<String>, String> {
        let mut applied = Vec::new();
        if let Some(want) = distance_dm {
            let (min, max) = self.screen_distance_limits().await;
            let want = want.clamp(min, max);
            if self.get_screen_distance_dm().await? != want {
                self.set_f32(msg::SET_SCREEN_DISTANCE, dm_to_m(want) as f32)
                    .await?;
                applied.push(format!("screen_distance={}m", dm_to_m(want)));
                if size_pct.is_some() {
                    tokio::time::sleep(SCREEN_SETTLE).await;
                }
            }
        }
        if let Some(want) = size_pct {
            let (min, max) = self.screen_size_limits().await;
            let want = want.clamp(min, max);
            if self.get_screen_size_pct().await? != want {
                self.set_f32(msg::SET_SCREEN_SIZE, want as f32 / 100.0).await?;
                applied.push(format!("screen_size={want}%"));
            }
        }
        Ok(applied)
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
            GlassesCommand::ScreenSize(pct) => {
                let (min, max) = self.screen_size_limits().await;
                if !(min..=max).contains(&pct) {
                    return Err(format!("size must be {min}..={max} % in the current mode"));
                }
                self.set_f32(msg::SET_SCREEN_SIZE, pct as f32 / 100.0).await
            }
            GlassesCommand::ScreenDistance(dm) => {
                let (min, max) = self.screen_distance_limits().await;
                if !(min..=max).contains(&dm) {
                    return Err(format!(
                        "distance must be {}..={} m in the current mode",
                        dm_to_m(min),
                        dm_to_m(max)
                    ));
                }
                self.set_f32(msg::SET_SCREEN_DISTANCE, dm_to_m(dm) as f32)
                    .await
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

    /// Read a `{ min, max }` float pair, or `None` if the glasses don't give a sane one.
    async fn get_range(&mut self, magic: u16, scale: f32) -> Option<(u16, u16)> {
        let inner = self.transaction(magic, &[0x18, 0x00]).await.ok()?;
        check_status_ok(&inner).ok()?;
        let min = to_units(find_f32_field(&inner, 2)?, scale)?;
        let max = to_units(find_f32_field(&inner, 3)?, scale)?;
        (min <= max).then_some((min, max))
    }

    async fn set_f32(&mut self, magic: u16, value: f32) -> Result<(), String> {
        let inner = self
            .transaction(magic, &encode_set_float_request(value))
            .await?;
        check_status_ok(&inner)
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

/// Encode a float property write: outer field 3 (tag `0x1a`), inner field 1 (fixed32, tag `0x0d`).
pub fn encode_set_float_request(value: f32) -> Vec<u8> {
    let mut out = vec![0x1a, 0x05, 0x0d];
    out.extend_from_slice(&value.to_le_bytes());
    out
}

/// Convert a float from the glasses to a whole number of `1 / scale` units; `None` if it can't be real.
fn to_units(v: f32, scale: f32) -> Option<u16> {
    let u = (v * scale).round();
    (u.is_finite() && (1.0..=10_000.0).contains(&u)).then_some(u as u16)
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

    #[test]
    fn encodes_float_property_as_little_endian_fixed32() {
        // Frame body documented for a 4.0 m distance write: 1a 05 0d <f32 LE>
        assert_eq!(
            encode_set_float_request(4.0),
            vec![0x1a, 0x05, 0x0d, 0x00, 0x00, 0x80, 0x40]
        );
    }

    #[test]
    fn parses_screen_size_distance_and_steps() {
        assert_eq!(parse_size_pct("110"), Ok(110));
        assert_eq!(parse_size_pct(" 95% "), Ok(95));
        assert_eq!(parse_distance_dm("4"), Ok(40));
        assert_eq!(parse_distance_dm("4.5m"), Ok(45));
        for bad in ["", "0", "-5", "big", "nan", "inf", "1e9"] {
            assert!(parse_size_pct(bad).is_err(), "size {bad:?}");
            assert!(parse_distance_dm(bad).is_err(), "distance {bad:?}");
        }
        assert_eq!(parse_screen_step("up", 5, 1.0), Ok(ScreenStep::By(5)));
        assert_eq!(parse_screen_step("-10%", 5, 1.0), Ok(ScreenStep::By(-10)));
        assert_eq!(parse_screen_step("+0.5", 5, 10.0), Ok(ScreenStep::By(5)));
        assert_eq!(parse_screen_step("max", 5, 1.0), Ok(ScreenStep::Max));
        assert!(parse_screen_step("0", 5, 1.0).is_err());
        assert!(parse_screen_step("sideways", 5, 1.0).is_err());
    }

    #[test]
    fn steps_clamp_and_never_reverse() {
        let lim = (80, 130);
        assert_eq!(ScreenStep::By(5).resolve(100, lim), 105);
        assert_eq!(ScreenStep::By(5).resolve(128, lim), 130);
        assert_eq!(ScreenStep::By(-5).resolve(81, lim), 80);
        // 2D screens moved closer can exceed the maximum: "up" must not shrink them.
        assert_eq!(ScreenStep::By(5).resolve(200, lim), 200);
        assert_eq!(ScreenStep::By(-5).resolve(200, lim), 130);
        assert_eq!(ScreenStep::Max.resolve(90, lim), 130);
    }

    /// Minimal stand-in for port 52999, covering only the spatial-screen commands.
    #[derive(Debug, Clone)]
    struct FakeGlasses {
        size: f32,
        distance: f32,
        ultrawide: bool,
        /// Report limits (firmware 2.x) or reject the range getters.
        ranges: bool,
        /// 2D behaviour: the screen keeps its physical size, so the size factor follows distance.
        size_follows_distance: bool,
        /// Number of writes to answer with status 5001 first.
        busy_writes: u32,
        writes: Vec<(u16, f32)>,
    }

    impl Default for FakeGlasses {
        fn default() -> Self {
            Self {
                size: 1.0,
                distance: 4.0,
                ultrawide: false,
                ranges: true,
                size_follows_distance: false,
                busy_writes: 0,
                writes: Vec::new(),
            }
        }
    }

    impl FakeGlasses {
        fn answer(&mut self, magic: u16, body: &[u8]) -> Vec<u8> {
            let float = |f: u8, v: f32| {
                let mut b = vec![(f << 3) | 5];
                b.extend_from_slice(&v.to_le_bytes());
                b
            };
            let status = |code: u64| {
                let mut b = vec![0x08];
                encode_varint(code, &mut b);
                b
            };
            let is_set = magic == msg::SET_SCREEN_SIZE || magic == msg::SET_SCREEN_DISTANCE;
            if is_set {
                assert_eq!(body[..3], [0x1a, 0x05, 0x0d], "float setter framing");
                if self.busy_writes > 0 {
                    self.busy_writes -= 1;
                    return status(STATUS_BUSY);
                }
                let v = f32::from_le_bytes(body[3..7].try_into().unwrap());
                self.writes.push((magic, v));
                if magic == msg::SET_SCREEN_SIZE {
                    self.size = v;
                } else {
                    if self.size_follows_distance {
                        self.size *= self.distance / v;
                    }
                    self.distance = v;
                }
                return Vec::new();
            }
            // A getter body sent to a setter would write 0 on real glasses.
            assert_eq!(body, [0x18, 0x00], "getter framing");
            let range = |lo: f32, hi: f32| [float(2, lo), float(3, hi)].concat();
            match magic {
                msg::GET_SCREEN_SIZE => float(2, self.size),
                msg::GET_SCREEN_DISTANCE => float(2, self.distance),
                msg::GET_SCREEN_DIAGONAL_INCHES => float(2, 38.5 * self.size * self.distance),
                msg::GET_SCREEN_SIZE_RANGE if self.ranges && self.ultrawide => range(0.85, 1.2),
                msg::GET_SCREEN_SIZE_RANGE if self.ranges => range(0.8, 1.3),
                msg::GET_SCREEN_DISTANCE_RANGE if self.ranges => range(1.0, 10.0),
                msg::GET_ULTRAWIDE if self.ultrawide => vec![0x10, 0x01],
                msg::GET_ULTRAWIDE => Vec::new(),
                _ => status(5004),
            }
        }
    }

    type Shared = std::sync::Arc<std::sync::Mutex<FakeGlasses>>;

    async fn fake_glasses(state: FakeGlasses) -> (GlassesControlClient, Shared) {
        let shared: Shared = std::sync::Arc::new(std::sync::Mutex::new(state));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv = shared.clone();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut hdr = [0u8; 10];
            while sock.read_exact(&mut hdr).await.is_ok() {
                let magic = u16::from_be_bytes([hdr[0], hdr[1]]);
                let len = u32::from_be_bytes(hdr[2..6].try_into().unwrap()) as usize;
                let mut body = vec![0u8; len - 4];
                sock.read_exact(&mut body).await.unwrap();
                let nested = srv.lock().unwrap().answer(magic, &body);
                let mut out = magic.to_be_bytes().to_vec();
                out.extend_from_slice(&((nested.len() + 6) as u32).to_be_bytes());
                out.extend_from_slice(&[hdr[6] & 0x7f, hdr[7], hdr[8], hdr[9], 0x22, nested.len() as u8]);
                out.extend_from_slice(&nested);
                sock.write_all(&out).await.unwrap();
            }
        });
        let client = GlassesControlClient::connect_addr(None, Ipv4Addr::LOCALHOST, port)
            .await
            .unwrap();
        (client, shared)
    }

    #[tokio::test]
    async fn status_reports_screen_geometry_and_limits() {
        let (mut c, _) = fake_glasses(FakeGlasses::default()).await;
        let st = c.query_state().await;
        assert_eq!(st.screen_size_pct, Some(100));
        assert_eq!((st.screen_size_min_pct, st.screen_size_max_pct), (Some(80), Some(130)));
        assert_eq!(st.screen_distance_m, Some(4.0));
        assert_eq!(
            (st.screen_distance_min_m, st.screen_distance_max_m),
            (Some(1.0), Some(10.0))
        );
        assert_eq!(st.screen_diagonal_in, Some(154));
    }

    #[tokio::test]
    async fn rejects_values_outside_the_current_modes_limits_without_writing() {
        for ranges in [true, false] {
            let (mut c, fake) = fake_glasses(FakeGlasses {
                ultrawide: true,
                ranges,
                ..Default::default()
            })
            .await;
            let e = c.execute(GlassesCommand::ScreenSize(130)).await.unwrap_err();
            assert!(e.contains("85..=120"), "{e}");
            let e = c.execute(GlassesCommand::ScreenDistance(105)).await.unwrap_err();
            assert!(e.contains("1..=10"), "{e}");
            assert!(fake.lock().unwrap().writes.is_empty());

            c.execute(GlassesCommand::ScreenSize(120)).await.unwrap();
            c.execute(GlassesCommand::ScreenDistance(25)).await.unwrap();
            assert_eq!(
                fake.lock().unwrap().writes,
                vec![(msg::SET_SCREEN_SIZE, 1.2), (msg::SET_SCREEN_DISTANCE, 2.5)]
            );
        }
    }

    #[tokio::test]
    async fn steps_size_and_distance() {
        let (mut c, fake) = fake_glasses(FakeGlasses::default()).await;
        let r = c.step_screen_size(ScreenStep::By(10)).await.unwrap();
        assert_eq!((r.value, r.min, r.max, r.diagonal_in), (110, 80, 130, Some(169)));
        let r = c.step_screen_distance(ScreenStep::By(-5)).await.unwrap();
        assert_eq!((r.value, r.min, r.max), (35, 10, 100));
        c.step_screen_size(ScreenStep::Max).await.unwrap();
        // Already at the limit: nothing more is written.
        c.step_screen_size(ScreenStep::By(5)).await.unwrap();
        assert_eq!(fake.lock().unwrap().writes.len(), 3);
    }

    #[tokio::test]
    async fn applies_distance_before_size_and_skips_unchanged() {
        let (mut c, fake) = fake_glasses(FakeGlasses {
            size_follows_distance: true,
            ..Default::default()
        })
        .await;
        // Size already reads 100 %, but moving the screen changes it, so it must be written again.
        let applied = c.apply_screen_geometry(Some(100), Some(80)).await.unwrap();
        assert_eq!(applied, ["screen_distance=8m", "screen_size=100%"]);
        {
            let f = fake.lock().unwrap();
            assert_eq!((f.size, f.distance), (1.0, 8.0));
        }
        assert!(c.apply_screen_geometry(Some(100), Some(80)).await.unwrap().is_empty());
        // A saved size beyond the limits is brought into range instead of failing the profile.
        assert_eq!(
            c.apply_screen_geometry(Some(260), None).await.unwrap(),
            ["screen_size=130%"]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn retries_only_while_busy() {
        let calls = std::cell::Cell::new(0);
        let res = retry_while_busy(|| async {
            calls.set(calls.get() + 1);
            if calls.get() < 4 {
                return check_status_ok(&[0x08, 0x89, 0x27]).map(|_| 0);
            }
            Ok(calls.get())
        })
        .await;
        assert_eq!(res, Ok(4));

        calls.set(0);
        let res: Result<(), String> = retry_while_busy(|| async {
            calls.set(calls.get() + 1);
            Err("glasses rejected command (status=5004)".into())
        })
        .await;
        assert!(res.is_err());
        assert_eq!(calls.get(), 1);

        // Gives up after the busy window instead of hanging.
        let res: Result<(), String> =
            retry_while_busy(|| async { check_status_ok(&[0x08, 0x89, 0x27]) }).await;
        assert!(res.unwrap_err().contains("5001"));
    }

    #[tokio::test]
    async fn surfaces_busy_status_from_a_write() {
        let (mut c, _) = fake_glasses(FakeGlasses {
            busy_writes: 1,
            ..Default::default()
        })
        .await;
        let e = c.execute(GlassesCommand::ScreenSize(110)).await.unwrap_err();
        assert!(is_busy_error(&e), "{e}");
        c.execute(GlassesCommand::ScreenSize(110)).await.unwrap();
    }
}
