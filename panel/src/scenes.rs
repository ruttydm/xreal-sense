//! States to draw without glasses: `xreal-panel --scene worn --snap out.png`.

use serde_json::json;

use crate::model::{Config, Display, Glasses, Live, Profiles};
use crate::state::{Out, State, Tab};
use crate::system::{Answer, First};
use crate::theme::Palette;

pub const ALL: &[(&str, fn(&mut State))] = &[
    ("worn", |s| *s = worn(Tab::Glasses)),
    ("worn-desktop", |s| *s = worn(Tab::Desktop)),
    ("worn-profiles", |s| *s = worn(Tab::Profiles)),
    ("worn-automation", |s| *s = worn(Tab::Automation)),
    ("worn-sensors", |s| *s = worn(Tab::Sensors)),
    ("ultrawide", |s| {
        *s = worn(Tab::Glasses);
        let g = s.glasses.as_mut().expect("plugged in");
        (g.ultrawide, g.dimmer, g.color_temp, g.brightness) = (Some(true), Some("clear".into()), Some(1), Some(5));
    }),
    ("3d", |s| {
        *s = worn(Tab::Glasses);
        let g = s.glasses.as_mut().expect("plugged in");
        (g.mode_3d, g.dimmer, g.screen_size_pct) = (Some(true), Some("theater".into()), Some(125));
    }),
    ("locked", |s| {
        *s = worn(Tab::Glasses);
        s.config.as_mut().expect("read").assume("glasses_control.enabled", false);
    }),
    ("old-firmware", |s| {
        *s = worn(Tab::Glasses);
        let g = s.glasses.as_mut().expect("plugged in");
        (g.screen_size_pct, g.screen_distance_m, g.screen_diagonal_in) = (None, None, None);
    }),
    ("deleting", |s| {
        *s = worn(Tab::Profiles);
        s.deleting = Some("current".into());
        s.name = rune::TextEdit::new("Train");
    }),
    ("no-profiles", |s| {
        *s = worn(Tab::Profiles);
        s.profiles = Some(Profiles::default());
    }),
    ("unplugged", |s| *s = unplugged(Tab::Glasses)),
    ("unplugged-desktop", |s| *s = unplugged(Tab::Desktop)),
    ("unplugged-sensors", |s| *s = unplugged(Tab::Sensors)),
    ("no-daemon", |s| {
        *s = unplugged(Tab::Sensors);
        s.live = None;
    }),
    ("error", |s| {
        *s = worn(Tab::Glasses);
        s.show_toast("glasses control failed: status 5001 (busy)", true);
    }),
    ("said", |s| {
        *s = worn(Tab::Profiles);
        s.show_toast("Holo applied", false);
    }),
];

pub fn blank() -> State {
    State::new(First::default(), Out::Kept(Vec::new()), Tab::default())
}

fn read<T: serde::de::DeserializeOwned>(v: serde_json::Value) -> T {
    serde_json::from_value(v).expect("as the commands print it")
}

/// `XREAL_PANEL_COLORS` names a saved `omarchy theme color --all`, to draw in another theme.
fn palette() -> Option<Palette> {
    let file = std::env::var_os("XREAL_PANEL_COLORS")?;
    Some(Palette::parse(&std::fs::read_to_string(file).ok()?))
}

fn state(tab: Tab, glasses: Glasses, display: Display, live: Live) -> State {
    let answers = vec![
        Answer::Glasses(glasses),
        Answer::Display(display),
        Answer::Config(Config(config())),
        Answer::Profiles(read(profiles())),
    ];
    let mut s = State::new(First { palette: palette(), answers }, Out::Kept(Vec::new()), tab);
    s.live = Some(live);
    s
}

pub fn unplugged(tab: Tab) -> State {
    let display = read(json!({"connected": false, "laptop": "on", "mirror": "off", "auto": "on"}));
    state(tab, Glasses::default(), display, Live::default())
}

pub fn worn(tab: Tab) -> State {
    let glasses = read(json!({
        "connected": true, "product_name": "XREAL 1S", "sw_version": "1.9.1.20260914175625", "system_version": "13.0.4",
        "hw_version": "GF_6", "dsp_version": "2.4.1", "serial_id": "1S0000000000", "brightness": 7, "brightness_levels": 10,
        "dimmer": "shade", "dimmer_levels": 3, "dimmer_raw": 128, "color_temp": 4, "color_temp_levels": 9,
        "screen_size_pct": 100, "screen_size_min_pct": 80, "screen_size_max_pct": 130, "screen_distance_m": 4.0,
        "screen_distance_min_m": 1.0, "screen_distance_max_m": 10.0, "screen_diagonal_in": 171, "ultrawide": false,
        "stabilizer": true, "mode_3d": false, "auto_shutdown": "10m", "auto_shutdown_secs": 600, "proximity_sleep": true,
        "audio_protocol": "UAC", "amp_volume_pct": 65, "chip_temp_c": 46.0
    }));
    let display = read(json!({
        "connected": true, "output": "DP-1", "width": 1920, "height": 1200, "refresh": 120, "scale": 1.25,
        "logical": "1536x960", "aspect": "16:10", "laptop": "off", "mirror": "off", "auto": "on", "ratePref": "max",
        "rates": [120, 90, 60]
    }));
    let live = read(json!({
        "connected": true,
        "device": {"product": "XREAL 1S", "interface": "enu1i1", "peer": "169.254.2.1:52998", "imu_hz": 1000.0},
        "worn": {"state": "worn", "confidence": 0.95, "source": "motion", "motion": {
            "gyro_rms": 0.0132, "raw_gyro_rms": 0.0184, "accel_std": 0.0537, "angle_excursion_deg": 0.46,
            "still_secs": 0.0, "upside_down": false}},
        "pose": {"euler_deg": {"yaw": -5.5, "pitch": 9.2, "roll": -11.7},
            "relative_deg": {"yaw": 24.0, "pitch": -0.6, "roll": -1.0}, "temperature_c": 41.5, "calibrated": true}
    }));
    state(tab, glasses, display, live)
}

fn config() -> serde_json::Value {
    json!({
        "worn": {"enabled": true, "off_delay_secs": 5.0, "still_gyro_rms": 0.0022, "move_gyro_rms": 0.03},
        "actions": {
            "on_take_off": {"lock_screen": true, "pause_media": true, "laptop_screen_on": true},
            "on_put_on": {"laptop_screen_off_if_auto": true}},
        "idle": {"inhibit_while_worn": true},
        "audio": {"follow_me": true, "switch_mic": false},
        "glasses_control": {"enabled": true},
        "parallax": {"enabled": true, "style": "void_stars", "tracking": "spring", "strength": 1.0, "tile_shadows": true,
            "floating_glass": false, "invert": false, "animate": true, "animation_speed": 0.5}
    })
}

fn profiles() -> serde_json::Value {
    json!({"active": "holo", "profiles": {
        "current": {"name": "Current", "description": "Default live XREAL 1S settings", "brightness": 9, "dimmer": "theater",
            "color_temp": 4, "ultrawide": false, "stabilizer": true, "scale": "1.25", "rate": "max", "lock_screen": true,
            "omarchy_theme": "gruvbox"},
        "holo": {"name": "Holo", "description": "Clear lenses + xreal-holo AR theme + animated Cyber Horizon", "brightness": 9,
            "dimmer": "clear", "color_temp": 4, "screen_size_pct": 110, "screen_distance_m": 3.5, "ultrawide": false,
            "stabilizer": true, "scale": "1.25", "rate": "max", "lock_screen": true, "parallax_enabled": true,
            "parallax_style": "cyber_grid", "omarchy_theme": "xreal-holo"}
    }})
}
