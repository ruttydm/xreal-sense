//! What the panel knows, as `xreal-sense`, `xreal` and the daemon's socket report it.
//!
//! Everything a source may leave out is an `Option`: the panel shows a gap for what it doesn't
//! know instead of a made-up default.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

/// `xreal-sense glasses status`: the settings held by the glasses themselves.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Glasses {
    pub connected: bool,
    pub product_name: Option<String>,
    pub serial_id: Option<String>,
    pub hw_version: Option<String>,
    pub sw_version: Option<String>,
    pub system_version: Option<String>,
    pub dsp_version: Option<String>,
    pub brightness: Option<u32>,
    pub brightness_levels: Option<u32>,
    pub dimmer: Option<String>,
    pub dimmer_raw: Option<u32>,
    pub color_temp: Option<u32>,
    pub color_temp_levels: Option<u32>,
    /// How large the screen hangs and how far away. Firmware that can't change it says nothing.
    pub screen_size_pct: Option<u32>,
    pub screen_size_min_pct: Option<u32>,
    pub screen_size_max_pct: Option<u32>,
    pub screen_distance_m: Option<f64>,
    pub screen_distance_min_m: Option<f64>,
    pub screen_distance_max_m: Option<f64>,
    pub screen_diagonal_in: Option<u32>,
    pub ultrawide: Option<bool>,
    pub stabilizer: Option<bool>,
    pub mode_3d: Option<bool>,
    pub auto_shutdown: Option<String>,
    pub proximity_sleep: Option<bool>,
    pub audio_protocol: Option<String>,
    pub amp_volume_pct: Option<f64>,
    pub chip_temp_c: Option<f64>,
}

impl Glasses {
    pub fn brightness_max(&self) -> u32 {
        self.brightness_levels.unwrap_or(10).max(2) - 1
    }
    pub fn color_temp_max(&self) -> u32 {
        self.color_temp_levels.unwrap_or(9).max(2) - 1
    }
}

/// `xreal status`: how Hyprland drives the glasses and the laptop's own screen.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Display {
    pub connected: bool,
    pub width: u32,
    pub height: u32,
    pub refresh: u32,
    pub scale: Option<f64>,
    pub laptop: Option<String>,
    pub mirror: Option<String>,
    pub auto: Option<String>,
    pub rate_pref: Option<String>,
    pub rates: Vec<u32>,
}

/// `on` or `off`, as `xreal status` writes its switches.
pub fn is_on(value: &Option<String>) -> Option<bool> {
    value.as_deref().map(|v| v == "on")
}
pub fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// `xreal-sense config get --json`, read by the same dotted keys that `config set` takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config(pub Value);

impl Config {
    fn at(&self, key: &str) -> Option<&Value> {
        key.split('.').try_fold(&self.0, |v, part| v.get(part))
    }
    pub fn flag(&self, key: &str) -> Option<bool> {
        self.at(key)?.as_bool()
    }
    pub fn number(&self, key: &str) -> Option<f64> {
        self.at(key)?.as_f64()
    }
    pub fn text(&self, key: &str) -> Option<&str> {
        self.at(key)?.as_str()
    }

    /// Shows a change before the daemon has confirmed it. Keys it never reported stay unknown.
    pub fn assume(&mut self, key: &str, value: impl Into<Value>) {
        let found = key.split('.').try_fold(&mut self.0, |v, part| v.get_mut(part));
        if let Some(slot) = found {
            *slot = value.into();
        }
    }

    /// The name of the sensitivity preset in use. The daemon stores only the numbers it stands for.
    pub fn sensitivity(&self) -> Option<Sensitivity> {
        let still = self.number("worn.still_gyro_rms")?;
        Sensitivity::ALL.into_iter().find(|s| (s.still_gyro_rms() - still).abs() < 5e-5)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sensitivity {
    Strict,
    Normal,
    Reclined,
}

impl Sensitivity {
    pub const ALL: [Self; 3] = [Self::Strict, Self::Normal, Self::Reclined];

    pub fn id(self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Normal => "normal",
            Self::Reclined => "reclined",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Strict => "Desk",
            Self::Normal => "Normal",
            Self::Reclined => "Reclined",
        }
    }
    /// As `Config::set` in `src/config.rs` fills them in.
    pub fn still_gyro_rms(self) -> f64 {
        match self {
            Self::Strict => 0.0014,
            Self::Normal => 0.0022,
            Self::Reclined => 0.0016,
        }
    }
}

/// `xreal-sense profile list --json`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Profiles {
    pub active: Option<String>,
    pub profiles: BTreeMap<String, Profile>,
}

impl Profiles {
    pub fn active_name(&self) -> Option<&str> {
        let id = self.active.as_deref().filter(|id| !id.is_empty())?;
        Some(self.name(id))
    }
    pub fn name<'a>(&'a self, id: &'a str) -> &'a str {
        self.profiles.get(id).map(|p| p.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub description: String,
    pub brightness: Option<u32>,
    pub dimmer: Option<String>,
    pub color_temp: Option<u32>,
    pub screen_size_pct: Option<u32>,
    pub screen_distance_m: Option<f64>,
    pub ultrawide: Option<bool>,
    pub stabilizer: Option<bool>,
    pub mode_3d: Option<bool>,
    pub scale: Option<String>,
    pub rate: Option<String>,
    pub lock_screen: Option<bool>,
    pub parallax_enabled: Option<bool>,
    pub parallax_style: Option<String>,
    pub omarchy_theme: Option<String>,
}

impl Profile {
    /// What applying it changes, in the order someone would notice.
    pub fn summary(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(d) = &self.dimmer {
            out.push(format!("{} lenses", capitalized(d)));
        }
        out.extend(self.brightness.map(|b| format!("Brightness {b}")));
        if let Some(t) = self.color_temp.filter(|t| *t != COLOR_STANDARD) {
            out.push(color_name(t));
        }
        out.extend(self.screen_size_pct.map(|p| format!("Size {p}%")));
        out.extend(self.screen_distance_m.map(|m| format!("{m:.1} m away")));
        if self.ultrawide == Some(true) {
            out.push("UltraWide".into());
        }
        if self.mode_3d == Some(true) {
            out.push("3D".into());
        }
        if let Some(on) = self.stabilizer {
            out.push(if on { "Stabilized" } else { "No stabilizer" }.into());
        }
        out.extend(self.scale.as_ref().map(|s| format!("{}×", s.replace("1.333", "1.33"))));
        out.extend(self.rate.as_ref().filter(|r| *r != "max").map(|r| format!("{r} Hz")));
        if self.lock_screen == Some(false) {
            out.push("No auto-lock".into());
        }
        if self.parallax_enabled == Some(true) {
            let style = self.parallax_style.as_deref().unwrap_or("wallpaper");
            out.push(Style::named(style).map_or_else(|| style.to_owned(), |s| s.name().to_owned()));
        }
        out.extend(self.omarchy_theme.as_ref().filter(|t| !t.is_empty()).map(|t| format!("{t} theme")));
        out
    }
}

/// What the parallax layer draws behind the windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Wallpaper,
    WallpaperGrid,
    VoidStars,
    CyberGrid,
}

impl Style {
    pub const ALL: [Self; 4] = [Self::Wallpaper, Self::WallpaperGrid, Self::VoidStars, Self::CyberGrid];

    pub fn id(self) -> &'static str {
        match self {
            Self::Wallpaper => "wallpaper",
            Self::WallpaperGrid => "wallpaper_grid",
            Self::VoidStars => "void_stars",
            Self::CyberGrid => "cyber_grid",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Wallpaper => "Wallpaper",
            Self::WallpaperGrid => "Wallpaper + grid",
            Self::VoidStars => "Void Stars",
            Self::CyberGrid => "Cyber Horizon",
        }
    }
    pub fn named(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// The middle colour temperature. Lower is warmer.
pub const COLOR_STANDARD: u32 = 4;

pub fn color_name(level: u32) -> String {
    match level.cmp(&COLOR_STANDARD) {
        std::cmp::Ordering::Equal => "Standard".into(),
        std::cmp::Ordering::Less => format!("Warm {}", COLOR_STANDARD - level),
        std::cmp::Ordering::Greater => format!("Cool {}", level - COLOR_STANDARD),
    }
}

fn capitalized(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// One `"type": "state"` line from the daemon.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Live {
    pub connected: bool,
    pub device: Option<Device>,
    pub worn: Worn,
    pub pose: Option<Pose>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Device {
    pub product: Option<String>,
    pub interface: Option<String>,
    pub peer: Option<String>,
    pub imu_hz: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Worn {
    pub state: String,
    pub source: String,
    pub confidence: f64,
    pub motion: Option<Motion>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Motion {
    pub gyro_rms: f64,
    pub raw_gyro_rms: f64,
    pub accel_std: f64,
    pub angle_excursion_deg: f64,
    pub still_secs: f64,
    pub upside_down: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Pose {
    pub euler_deg: Angles,
    pub relative_deg: Angles,
    pub temperature_c: Option<f64>,
    pub calibrated: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Angles {
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unplugged_glasses_report_nothing_but_that() {
        let g: Glasses =
            serde_json::from_str(r#"{"connected":false,"product_name":null,"brightness":null,"mode_3d":null}"#)
                .unwrap();
        assert_eq!(g, Glasses::default());
    }

    #[test]
    fn config_is_read_and_changed_by_its_dotted_keys() {
        let mut c = Config(serde_json::json!({"worn": {"still_gyro_rms": 0.0016}, "audio": {"follow_me": true}}));
        assert_eq!(c.flag("audio.follow_me"), Some(true));
        assert_eq!(c.flag("audio.switch_mic"), None);
        assert_eq!(c.sensitivity(), Some(Sensitivity::Reclined));
        c.assume("audio.follow_me", false);
        c.assume("audio.switch_mic", true);
        assert_eq!(c.flag("audio.follow_me"), Some(false));
        assert_eq!(c.flag("audio.switch_mic"), None, "never reported, so never invented");
        c.assume("worn.still_gyro_rms", 0.005);
        assert_eq!(c.sensitivity(), None, "hand-tuned");
    }

    #[test]
    fn a_profile_says_what_it_changes() {
        let p: Profile = serde_json::from_str(
            r#"{"name":"Holo","dimmer":"clear","brightness":9,"color_temp":2,"screen_size_pct":110,"screen_distance_m":3.5,"ultrawide":false,"stabilizer":true,
                "scale":"1.333","rate":"max","lock_screen":true,"parallax_enabled":true,"parallax_style":"cyber_grid",
                "omarchy_theme":"xreal-holo"}"#,
        )
        .unwrap();
        assert_eq!(
            p.summary(),
            [
                "Clear lenses",
                "Brightness 9",
                "Warm 2",
                "Size 110%",
                "3.5 m away",
                "Stabilized",
                "1.33×",
                "Cyber Horizon",
                "xreal-holo theme"
            ]
        );
    }
}
