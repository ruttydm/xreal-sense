//! Configuration loader (`~/.config/xreal-sense/config.toml`) with sane defaults.

use crate::discovery::DEFAULT_IMU_PORT;
use crate::fusion::FusionConfig;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub daemon: DaemonConfig,
    pub fusion: FusionSettings,
    pub worn: WornConfig,
    pub actions: ActionsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DaemonConfig {
    /// Unix socket path. Defaults to `$XDG_RUNTIME_DIR/xreal-sense.sock`.
    pub socket_path: Option<PathBuf>,
    /// TCP port on the glasses for the IMU stream (default 52998).
    pub imu_port: u16,
    /// Default state publish frequency to streaming socket subscribers (Hz).
    pub publish_hz: f64,
    /// TCP read stall timeout (seconds) before treating the stream as disconnected.
    pub read_timeout_secs: f64,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            socket_path: None,
            imu_port: DEFAULT_IMU_PORT,
            publish_hz: 30.0,
            read_timeout_secs: 2.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FusionSettings {
    pub beta: f64,
    pub mount_pitch_deg: f64,
    pub initial_cal_samples: usize,
    pub zupt_std_threshold: f64,
}

impl Default for FusionSettings {
    fn default() -> Self {
        let d = FusionConfig::default();
        Self {
            beta: d.beta,
            mount_pitch_deg: d.mount_pitch_deg,
            initial_cal_samples: d.initial_cal_samples,
            zupt_std_threshold: d.zupt_std_threshold,
        }
    }
}

impl From<&FusionSettings> for FusionConfig {
    fn from(s: &FusionSettings) -> Self {
        Self {
            beta: s.beta,
            mount_pitch_deg: s.mount_pitch_deg,
            initial_cal_samples: s.initial_cal_samples,
            zupt_std_threshold: s.zupt_std_threshold,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WornConfig {
    /// Master switch for worn detection & its desktop actions.
    pub enabled: bool,
    /// Continuous dead-stillness (seconds) before marking taken off.
    pub off_delay_secs: f64,
    /// Shorter stillness delay (seconds) when glasses are laid clearly upside down.
    pub upside_down_off_delay_secs: f64,
    /// Sustained movement (seconds) before marking put on.
    pub on_delay_secs: f64,
    /// Initial stillness window (seconds) after connect to settle `unknown -> not_worn` without locking.
    pub initial_decide_secs: f64,
    /// Gyro RMS threshold (rad/s) at or below which glasses count as dead still.
    pub still_gyro_rms: f64,
    /// Gyro RMS threshold (rad/s) at or above which pickup/head movement triggers put-on.
    pub move_gyro_rms: f64,
    /// Accelerometer std-dev threshold (m/s^2) for dead stillness.
    pub still_accel_std: f64,
    /// Net integrated angular excursion over 1s (deg) below which glasses count as dead still.
    pub still_angle_excursion_deg: f64,
    /// Net integrated angular excursion over 1s (deg) required for pickup/put-on (rejects desk typing vibration).
    pub move_angle_excursion_deg: f64,
}

impl Default for WornConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            off_delay_secs: 5.0,
            upside_down_off_delay_secs: 2.5,
            on_delay_secs: 0.6,
            initial_decide_secs: 1.5,
            // Calibrated on live XREAL 1S: resting 50ms-averaged gyro RMS = 0.00035..0.00085 rad/s,
            // calmly worn in reclined chair = ~0.007..0.017 rad/s.
            still_gyro_rms: 0.0022,
            move_gyro_rms: 0.030,
            still_accel_std: 0.045,
            still_angle_excursion_deg: 0.18,
            move_angle_excursion_deg: 1.2,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionsConfig {
    pub on_take_off: TakeOffActions,
    pub on_put_on: PutOnActions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TakeOffActions {
    pub lock_screen: bool,
    pub pause_media: bool,
    pub laptop_screen_on: bool,
    pub lock_command: Vec<String>,
    pub laptop_on_command: Vec<String>,
}

impl Default for TakeOffActions {
    fn default() -> Self {
        Self {
            lock_screen: true,
            pause_media: true,
            laptop_screen_on: true,
            lock_command: vec!["omarchy".into(), "system".into(), "lock".into()],
            laptop_on_command: vec!["xreal".into(), "laptop".into(), "on".into()],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PutOnActions {
    pub laptop_screen_off_if_auto: bool,
    pub laptop_off_command: Vec<String>,
}

impl Default for PutOnActions {
    fn default() -> Self {
        Self {
            laptop_screen_off_if_auto: true,
            laptop_off_command: vec!["xreal".into(), "laptop".into(), "off".into()],
        }
    }
}

impl AppConfig {
    pub fn default_config_path() -> PathBuf {
        if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("xreal-sense").join("config.toml");
            }
        }
        let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home)
            .join(".config")
            .join("xreal-sense")
            .join("config.toml")
    }

    pub fn default_socket_path() -> PathBuf {
        if let Ok(rt) = env::var("XDG_RUNTIME_DIR") {
            if !rt.is_empty() {
                return PathBuf::from(rt).join("xreal-sense.sock");
            }
        }
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/tmp/xreal-sense-{uid}.sock"))
    }

    pub fn resolved_socket_path(&self) -> PathBuf {
        self.daemon
            .socket_path
            .clone()
            .unwrap_or_else(Self::default_socket_path)
    }

    /// Load configuration from `path` if provided, else the default XDG config path.
    /// Missing default config file returns `AppConfig::default()`.
    pub fn load(explicit_path: Option<&Path>) -> Result<Self, String> {
        let path = explicit_path
            .map(Path::to_path_buf)
            .unwrap_or_else(Self::default_config_path);

        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<AppConfig>(&text)
                .map_err(|e| format!("Failed to parse {}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && explicit_path.is_none() => {
                Ok(Self::default())
            }
            Err(e) => Err(format!("Failed to read {}: {e}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_partial_toml_with_defaults() {
        let raw = r#"
[worn]
off_delay_secs = 8.0

[actions.on_take_off]
lock_screen = false
"#;
        let cfg: AppConfig = toml::from_str(raw).unwrap();
        assert_eq!(cfg.worn.off_delay_secs, 8.0);
        assert_eq!(cfg.worn.on_delay_secs, 0.6);
        assert!(!cfg.actions.on_take_off.lock_screen);
        assert!(cfg.actions.on_take_off.pause_media);
        assert!(cfg.actions.on_take_off.laptop_screen_on);
        assert!(cfg.actions.on_put_on.laptop_screen_off_if_auto);
    }
}
