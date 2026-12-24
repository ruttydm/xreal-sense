//! Presses the real controls and looks at the commands that would have run.

use std::time::Duration;

use rune::{Env, Key, KeyEvent, Mods, Runtime};

use crate::model::Glasses;
use crate::state::{Out, State, Tab};
use crate::system::{Answer, GLIDE, REPLUG, Source};
use crate::{app, scenes};

const WINDOW: (f32, f32) = (820.0, 1400.0);

fn panel(s: State) -> Runtime<State> {
    sized(s, WINDOW)
}

fn sized(s: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = app().headless_runtime(size, Env::new(true, 1.0));
    rt.state = s;
    rt.frame(0.1);
    rt
}

/// The commands since the last time this was asked.
fn sent(rt: &mut Runtime<State>) -> Vec<String> {
    let Out::Kept(kept) = &mut rt.state.out else { panic!("a test must not run commands") };
    kept.drain(..).map(|c| format!("{} {}", c.program, c.args.join(" "))).collect()
}

fn key(rt: &mut Runtime<State>, key: Key) {
    let ctrl = matches!(key, Key::Command(_));
    rt.key(KeyEvent { key, mods: Mods { cmd: ctrl, ctrl, ..Mods::default() } });
    rt.frame(0.1);
}

#[test]
fn each_control_sends_its_command() {
    let glasses = [
        ("lenses", "radio", "Theater", "xreal-sense glasses set dimmer theater"),
        ("page/screen", "switch", "UltraWide", "xreal-sense glasses set ultrawide on"),
        ("page/screen", "switch", "Stabilizer", "xreal-sense glasses set stabilizer off"),
        ("input", "radio", "3D side by side", "xreal-sense glasses set mode-3d on"),
        ("off-after", "radio", "Never", "xreal-sense glasses set auto-shutdown never"),
        ("off-after", "radio", "30 s", "xreal-sense glasses set auto-shutdown 30s"),
        ("power", "switch", "Sleep when taken off", "xreal-sense glasses set proximity-sleep off"),
        ("actions", "button", "Recenter", "xreal-sense glasses recenter"),
    ];
    let desktop = [
        ("screens", "switch", "Laptop screen", "xreal laptop on"),
        ("screens", "switch", "Mirror", "xreal mirror on"),
        ("screens", "switch", "Only the glasses", "xreal auto off"),
        ("scale", "radio", "1.33×", "xreal scale 1.333"),
        ("rate", "radio", "90 Hz", "xreal rate 90"),
        ("styles", "radio", "Cyber Horizon", "xreal-sense config set parallax.style cyber_grid"),
        ("tracking", "radio", "Stays put", "xreal-sense config set parallax.tracking anchor"),
        ("speed", "radio", "Lively", "xreal-sense config set parallax.animation_speed 1"),
        ("depth", "switch", "Moving background", "xreal-sense config set parallax.animate false"),
        ("depth", "switch", "Window shadows", "xreal-sense config set parallax.tile_shadows false"),
        ("depth", "switch", "Floating windows", "xreal-sense config set parallax.floating_glass true"),
        ("depth", "switch", "Reverse direction", "xreal-sense config set parallax.invert true"),
        ("depth", "switch", "Depth behind windows", "xreal-sense config set parallax.enabled false"),
    ];
    let automation = [
        ("sensitivity", "radio", "Reclined", "xreal-sense config set worn.preset reclined"),
        ("delay", "radio", "10 s", "xreal-sense config set worn.off_delay_secs 10"),
        ("off", "switch", "Lock the screen", "xreal-sense config set actions.on_take_off.lock_screen false"),
        ("off", "switch", "Pause what is playing", "xreal-sense config set actions.on_take_off.pause_media false"),
        (
            "off",
            "switch",
            "Turn the laptop screen on",
            "xreal-sense config set actions.on_take_off.laptop_screen_on false",
        ),
        (
            "on",
            "switch",
            "Turn the laptop screen off",
            "xreal-sense config set actions.on_put_on.laptop_screen_off_if_auto false",
        ),
        ("on", "switch", "Stay awake", "xreal-sense config set idle.inhibit_while_worn false"),
        ("on", "switch", "Play sound in the glasses", "xreal-sense config set audio.follow_me false"),
        ("on", "switch", "Use their microphone too", "xreal-sense config set audio.switch_mic true"),
        ("worn", "switch", "Notice when the glasses go on and off", "xreal-sense config set worn.enabled false"),
        ("access", "switch", "Allow changing the glasses", "xreal-sense config set glasses_control.enabled false"),
    ];
    let sensors = [
        ("head", "button", "Recenter", "xreal-sense glasses recenter"),
        ("head", "button", "Calibrate", "xreal-sense recalibrate"),
    ];
    let pages: [(Tab, &[(&str, &str, &str, &str)]); 4] =
        [(Tab::Glasses, &glasses), (Tab::Desktop, &desktop), (Tab::Automation, &automation), (Tab::Sensors, &sensors)];
    for (tab, controls) in pages {
        let mut rt = panel(scenes::worn(tab));
        for (within, role, name, command) in controls {
            rt.click_by_role_in(within, role, name);
            assert_eq!(sent(&mut rt), [*command], "{name}");
        }
    }
}

#[test]
fn what_is_chosen_already_is_not_sent_again() {
    let mut rt = panel(scenes::worn(Tab::Glasses));
    rt.click_by_role_in("lenses", "radio", "Shade");
    rt.click_by_role_in("input", "radio", "2D");
    assert!(sent(&mut rt).is_empty());
}

#[test]
fn nothing_in_the_glasses_can_be_changed_out_of_reach() {
    let mut locked = scenes::worn(Tab::Glasses);
    locked.config.as_mut().unwrap().assume("glasses_control.enabled", false);
    for s in [scenes::unplugged(Tab::Glasses), locked] {
        let mut rt = panel(s);
        for (role, name) in
            [("switch", "UltraWide"), ("switch", "Stabilizer"), ("radio", "Theater"), ("radio", "Never")]
        {
            let _ = rt.try_click_by_role_in("page", role, name);
        }
        for slider in ["brightness", "color"] {
            let (x, y) = rt.find(&format!("{slider}/track")).unwrap();
            drag(&mut rt, (x, y), (x + 60.0, y));
        }
        assert!(sent(&mut rt).is_empty());
    }
}

#[test]
fn a_locked_panel_can_be_unlocked_on_the_spot() {
    let mut s = scenes::worn(Tab::Glasses);
    s.config.as_mut().unwrap().assume("glasses_control.enabled", false);
    let mut rt = panel(s);
    rt.click_by_role("button", "Allow");
    assert_eq!(sent(&mut rt), ["xreal-sense config set glasses_control.enabled true"]);
    rt.click_by_role("radio", "Theater");
    assert_eq!(sent(&mut rt), ["xreal-sense glasses set dimmer theater"]);
}

fn drag(rt: &mut Runtime<State>, from: (f32, f32), to: (f32, f32)) {
    rt.pointer_down(from.0, from.1);
    rt.frame(0.05);
    for i in 1..=10 {
        let t = i as f32 / 10.0;
        rt.pointer_move(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        rt.frame(0.05);
    }
    rt.pointer_up(to.0, to.1);
    rt.frame(0.05);
}

#[test]
fn the_screen_moves_once_a_drag_is_over() {
    let mut rt = panel(scenes::worn(Tab::Glasses));
    for (slider, to) in [("size", "size 1"), ("distance", "distance 7.")] {
        let (x, y) = rt.find(&format!("{slider}/track")).unwrap();
        drag(&mut rt, (x, y), (x + 60.0, y));
        let commands = sent(&mut rt);
        assert_eq!(commands.len(), 1, "{commands:?}");
        assert!(commands[0].starts_with(&format!("xreal-sense glasses set {to}")), "{commands:?}");
    }
    let g = rt.state.glasses.as_ref().unwrap();
    assert!(g.screen_size_pct.is_some_and(|p| (106..=130).contains(&p)), "{:?}", g.screen_size_pct);
}

#[test]
fn brightness_follows_the_hand() {
    let mut rt = panel(scenes::worn(Tab::Glasses));
    let (x, y) = rt.find("brightness/track").unwrap();
    drag(&mut rt, (x, y), (x - 150.0, y));
    let commands = sent(&mut rt);
    assert!(commands.len() > 2, "{commands:?}");
    assert!(commands.iter().all(|c| c.starts_with("xreal-sense glasses set brightness ")), "{commands:?}");
    let last = rt.state.glasses.as_ref().unwrap().brightness.unwrap();
    assert_eq!(commands.last().unwrap(), &format!("xreal-sense glasses set brightness {last}"));
}

#[test]
fn how_long_the_glasses_need_depends_on_what_changes() {
    let mut rt = panel(scenes::worn(Tab::Glasses));
    rt.state.set_screen_size(110, true);
    rt.state.set_3d(true);
    rt.state.set_dimmer("clear");
    let Out::Kept(kept) = &rt.state.out else { unreachable!() };
    assert_eq!(kept.iter().map(|c| c.settles).collect::<Vec<_>>(), [GLIDE, REPLUG, Duration::ZERO]);
    assert_eq!(rt.state.replugging, 1);
}

#[test]
fn a_profile_is_saved_with_its_note() {
    let mut rt = panel(scenes::worn(Tab::Profiles));
    rt.click("new-name");
    for c in "Night train".chars() {
        key(&mut rt, Key::Text(c.into()));
    }
    rt.click("new-note");
    key(&mut rt, Key::Text("Dim".into()));
    key(&mut rt, Key::Enter);
    assert_eq!(sent(&mut rt), ["xreal-sense profile save Night train --description Dim"]);
    assert!(rt.state.name.text.is_empty() && rt.state.note.text.is_empty());
}

#[test]
fn profiles_are_applied_updated_and_deleted() {
    let mut rt = panel(scenes::worn(Tab::Profiles));
    rt.click_by_role_in("profile-current", "button", "Apply");
    assert_eq!(sent(&mut rt), ["xreal-sense profile apply current"]);
    assert_eq!(rt.state.profiles.as_ref().unwrap().active.as_deref(), Some("current"));

    rt.click_by_role_in("profile-current", "button", "Save the current settings into Current");
    assert_eq!(
        sent(&mut rt),
        ["xreal-sense profile save Current --description Default live XREAL 1S settings --id current"]
    );

    // Deleting takes a second click, and Escape is a no.
    rt.click_by_role("button", "Delete Current");
    assert!(sent(&mut rt).is_empty());
    key(&mut rt, Key::Escape);
    assert!(rt.state.deleting.is_none());
    rt.click_by_role("button", "Delete Current");
    rt.click_by_role("button", "Delete");
    assert_eq!(sent(&mut rt), ["xreal-sense profile delete current"]);
    assert!(rt.find("profile-current").is_none());
}

#[test]
fn a_command_that_failed_puts_the_control_back() {
    let mut rt = panel(scenes::worn(Tab::Glasses));
    let before: Glasses = rt.state.glasses.clone().unwrap();
    rt.click_by_role("radio", "Theater");
    assert_ne!(rt.state.glasses.as_ref(), Some(&before));
    let Out::Kept(kept) = &rt.state.out else { unreachable!() };
    assert!(kept[0].reads.contains(&Source::Glasses));
    assert!(rt.state.learn(Answer::Glasses(before)));
    rt.frame(1.0);
    assert!(rt.find_by_role("radio", "Shade").is_ok());
}

#[test]
fn keys_switch_pages() {
    let mut rt = panel(scenes::worn(Tab::Glasses));
    for (digit, tab) in ['2', '3', '4', '5', '1'].into_iter().zip([
        Tab::Desktop,
        Tab::Profiles,
        Tab::Automation,
        Tab::Sensors,
        Tab::Glasses,
    ]) {
        key(&mut rt, Key::Command(digit));
        assert_eq!(rt.state.tab, tab);
    }
    key(&mut rt, Key::Command('6'));
    assert_eq!(rt.state.tab, Tab::Glasses);
    rt.click_by_role("tab", "Sensors");
    assert_eq!(rt.state.tab, Tab::Sensors);
}

/// In every scene: nothing sticks out of the page, and what a setting is called and does is there in full.
fn every_scene_fits(size: (f32, f32)) {
    for (name, set) in scenes::ALL {
        let mut s = scenes::blank();
        set(&mut s);
        let mut rt = sized(s, size);
        rt.frame(1.0);
        let sheet =
            rt.elements().into_iter().find(|e| e.key.as_deref() == Some("sheet")).expect("there is a page").rect;
        for e in rt.elements() {
            let at = format!("{} in {name} at {size:?}", e.path);
            let picture = e.path.contains("/view/") || e.path.contains("/disc/");
            if e.path.contains("/page/") && !picture {
                let (left, right) = (e.rect[0], e.rect[0] + e.rect[2]);
                assert!(left >= sheet[0] && right <= sheet[0] + sheet[2] + 0.5, "{at} sticks out: {:?}", e.rect);
            }
            // What a setting is called and does must be there in full.
            let is_name = matches!(e.key.as_deref(), Some("title" | "note" | "words"));
            assert!(!(is_name && e.text_cut), "{at} is cut: {:?}", e.text);
        }
    }
}

#[test]
fn every_scene_fits_the_smallest_window() {
    every_scene_fits((480.0, 420.0));
}

#[test]
fn every_scene_fits_where_the_sidebar_opens() {
    every_scene_fits((640.0, 480.0));
}

#[test]
fn every_scene_fits_the_first_window() {
    every_scene_fits((820.0, 740.0));
}

#[test]
fn every_scene_fits_a_whole_screen() {
    every_scene_fits((1512.0, 940.0));
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key)
}

#[test]
fn a_choice_is_made_from_the_keyboard() {
    let mut rt = panel(scenes::worn(Tab::Glasses));
    while focused(&rt).as_deref() != Some("Shade") {
        key(&mut rt, Key::Tab);
        assert_ne!(focused(&rt).as_deref(), Some("Clear"), "Tab goes to the chosen one");
    }
    key(&mut rt, Key::Right);
    assert_eq!(sent(&mut rt), ["xreal-sense glasses set dimmer theater"]);
}

#[test]
fn focus_does_not_jump_when_the_page_changes() {
    let mut rt = panel(scenes::worn(Tab::Glasses));
    rt.focus_by_role("switch", "UltraWide");
    key(&mut rt, Key::Command('2'));
    assert_eq!(focused(&rt), None);
}
