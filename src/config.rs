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
    pub idle: IdleConfig,
    pub audio: AudioConfig,
    pub glasses_control: GlassesControlConfig,
    pub parallax: ParallaxConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ParallaxConfig {
    /// Enable the GPU head-tracked 3D parallax background layer (`xreal-parallax`) on the XREAL display.
    pub enabled: bool,
    /// Visual style: "wallpaper", "wallpaper_grid", "void_stars", or "cyber_grid".
    pub style: String,
    /// Head-tracking mode: "spring" (drift-free elastic return) or "anchor" (relative yaw/pitch).
    pub tracking: String,
    /// Parallax depth multiplier (0.2..=2.0).
    pub strength: f64,
    /// Draw live head-parallaxed cast drop-shadows beneath Hyprland tiled/floating windows.
    pub tile_shadows: bool,
    /// Opt-in subtle Hyprland gaps/rounding/inactive-translucency boost while parallax is active.
    pub floating_glass: bool,
    /// Invert parallax direction ("window into world" vs "floating canvas").
    pub invert: bool,
    /// Subtle continuous animation (forward horizon glide, cosmic star drift, ambient dust).
    pub animate: bool,
    /// Animation speed multiplier (0.1..=2.0, default 0.5 = calm glide).
    pub animation_speed: f64,
}

impl Default for ParallaxConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            style: "wallpaper".to_string(),
            tracking: "spring".to_string(),
            strength: 1.0,
            tile_shadows: true,
            floating_glass: false,
            invert: false,
            animate: true,
            animation_speed: 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlassesControlConfig {
    /// Allow safe, allowlisted display/optics/power control writes over TCP port 52999.
    pub enabled: bool,
}

impl Default for GlassesControlConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IdleConfig {
    /// Prevent Omarchy's idle screensaver/lock while the glasses are actively worn.
    /// Always releases on take-off, unplug, or daemon exit, and respects manual Stay Awake.
    pub inhibit_while_worn: bool,
}

impl Default for IdleConfig {
    fn default() -> Self {
        Self {
            inhibit_while_worn: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    /// Automatically route audio to XREAL speakers on put-on and back to laptop speakers
    /// on take-off/unplug. Never overrides Bluetooth, AirPlay, wired headphones, or external USB DACs.
    pub follow_me: bool,
    /// Also route default microphone input to the glasses when worn (default: false, keep laptop mic).
    pub switch_mic: bool,
    /// Case-insensitive substring matching the glasses' PipeWire sink/source name.
    pub xreal_sink_match: String,
    /// Fallback internal laptop speaker sink name when restoring on take-off/unplug.
    pub laptop_sink: String,
    /// Fallback internal laptop mic source name when `switch_mic = true`.
    pub laptop_source: String,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            follow_me: true,
            switch_mic: false,
            xreal_sink_match: "XREAL".to_string(),
            laptop_sink: "audio_effect.j316-convolver".to_string(),
            laptop_source: "omarchy_asahi_mic".to_string(),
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

    /// Persist configuration atomically to `path`.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
        }
        let body = toml::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, body).map_err(|e| format!("Failed to write {}: {e}", tmp.display()))?;
        fs::rename(&tmp, path).map_err(|e| format!("Failed to replace {}: {e}", path.display()))?;
        Ok(())
    }

    /// Update a single dotted key (used by `xreal-sense config set <key> <value>` and UIs).
    pub fn set_key(&mut self, key: &str, value: &str) -> Result<(), String> {
        let parse_bool = |v: &str| -> Result<bool, String> {
            match v.trim().to_ascii_lowercase().as_str() {
                "true" | "1" | "on" | "yes" => Ok(true),
                "false" | "0" | "off" | "no" => Ok(false),
                _ => Err(format!("invalid boolean '{v}'")),
            }
        };
        let parse_f64 = |v: &str| -> Result<f64, String> {
            v.trim()
                .parse::<f64>()
                .map_err(|_| format!("invalid number '{v}'"))
        };

        match key {
            "worn.enabled" => self.worn.enabled = parse_bool(value)?,
            "worn.off_delay_secs" => self.worn.off_delay_secs = parse_f64(value)?.clamp(1.0, 120.0),
            "worn.on_delay_secs" => self.worn.on_delay_secs = parse_f64(value)?.clamp(0.1, 10.0),
            "worn.still_gyro_rms" => self.worn.still_gyro_rms = parse_f64(value)?.clamp(0.0005, 0.05),
            "worn.move_gyro_rms" => self.worn.move_gyro_rms = parse_f64(value)?.clamp(0.005, 0.5),
            "worn.preset" => match value.trim().to_ascii_lowercase().as_str() {
                "strict" => {
                    self.worn.still_gyro_rms = 0.0014;
                    self.worn.still_accel_std = 0.038;
                    self.worn.still_angle_excursion_deg = 0.12;
                }
                "normal" => {
                    self.worn.still_gyro_rms = 0.0022;
                    self.worn.still_accel_std = 0.045;
                    self.worn.still_angle_excursion_deg = 0.18;
                }
                "reclined" => {
                    self.worn.still_gyro_rms = 0.0016;
                    self.worn.still_accel_std = 0.040;
                    self.worn.still_angle_excursion_deg = 0.14;
                    self.worn.off_delay_secs = 8.0;
                }
                _ => return Err("worn.preset must be strict, normal, or reclined".into()),
            },
            "actions.on_take_off.lock_screen" => {
                self.actions.on_take_off.lock_screen = parse_bool(value)?
            }
            "actions.on_take_off.pause_media" => {
                self.actions.on_take_off.pause_media = parse_bool(value)?
            }
            "actions.on_take_off.laptop_screen_on" => {
                self.actions.on_take_off.laptop_screen_on = parse_bool(value)?
            }
            "actions.on_put_on.laptop_screen_off_if_auto" => {
                self.actions.on_put_on.laptop_screen_off_if_auto = parse_bool(value)?
            }
            "idle.inhibit_while_worn" => self.idle.inhibit_while_worn = parse_bool(value)?,
            "audio.follow_me" => self.audio.follow_me = parse_bool(value)?,
            "audio.switch_mic" => self.audio.switch_mic = parse_bool(value)?,
            "glasses_control.enabled" => self.glasses_control.enabled = parse_bool(value)?,
            "parallax.enabled" => self.parallax.enabled = parse_bool(value)?,
            "parallax.style" => {
                let s = value.trim().to_ascii_lowercase();
                match s.as_str() {
                    "wallpaper" | "wallpaper_grid" | "void_stars" | "cyber_grid" => {
                        self.parallax.style = s;
                    }
                    _ => {
                        return Err(
                            "parallax.style must be wallpaper, wallpaper_grid, void_stars, or cyber_grid"
                                .into(),
                        );
                    }
                }
            }
            "parallax.tracking" => {
                let t = value.trim().to_ascii_lowercase();
                match t.as_str() {
                    "spring" | "anchor" => self.parallax.tracking = t,
                    _ => return Err("parallax.tracking must be spring or anchor".into()),
                }
            }
            "parallax.strength" => self.parallax.strength = parse_f64(value)?.clamp(0.2, 2.0),
            "parallax.tile_shadows" => self.parallax.tile_shadows = parse_bool(value)?,
            "parallax.floating_glass" => self.parallax.floating_glass = parse_bool(value)?,
            "parallax.invert" => self.parallax.invert = parse_bool(value)?,
            "parallax.animate" => self.parallax.animate = parse_bool(value)?,
            "parallax.animation_speed" => {
                self.parallax.animation_speed = parse_f64(value)?.clamp(0.1, 2.0)
            }
            other => return Err(format!("unknown config key '{other}'")),
        }
        Ok(())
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
        assert!(cfg.idle.inhibit_while_worn);
        assert!(cfg.audio.follow_me);
        assert!(!cfg.audio.switch_mic);
        assert!(!cfg.parallax.enabled);
        assert_eq!(cfg.parallax.style, "wallpaper");
        assert_eq!(cfg.parallax.tracking, "spring");
    }

    #[test]
    fn validates_parallax_config_keys() {
        let mut cfg = AppConfig::default();
        cfg.set_key("parallax.enabled", "true").unwrap();
        cfg.set_key("parallax.style", "cyber_grid").unwrap();
        cfg.set_key("parallax.tracking", "anchor").unwrap();
        cfg.set_key("parallax.strength", "1.5").unwrap();
        cfg.set_key("parallax.tile_shadows", "false").unwrap();
        cfg.set_key("parallax.floating_glass", "true").unwrap();
        cfg.set_key("parallax.invert", "true").unwrap();
        cfg.set_key("parallax.animate", "false").unwrap();
        cfg.set_key("parallax.animation_speed", "0.8").unwrap();
        assert!(cfg.parallax.enabled);
        assert_eq!(cfg.parallax.style, "cyber_grid");
        assert_eq!(cfg.parallax.tracking, "anchor");
        assert!((cfg.parallax.strength - 1.5).abs() < 1e-9);
        assert!(!cfg.parallax.tile_shadows);
        assert!(cfg.parallax.floating_glass);
        assert!(cfg.parallax.invert);
        assert!(!cfg.parallax.animate);
        assert!((cfg.parallax.animation_speed - 0.8).abs() < 1e-9);
        assert!(cfg.set_key("parallax.style", "bogus").is_err());
        assert!(cfg.set_key("parallax.tracking", "bogus").is_err());
    }
}
