//! The five pages.

use rune::{Color, El, TextEdit, col, el, icon, row, text};
use rune_kit::TextInput;

use super::parts::{
    CONTROL, Range, Tone, button, card, choice, fact, folded, icon_button, notice, section, slider, toggle,
};
use super::{icons, scenery};
use crate::model::{Pose, Profile, Sensitivity, Style, color_name, is_on};
use crate::state::State;
use crate::theme::{BODY, GLIDE, LABEL, Look, NOTE, STRONG, digits};

fn owned(options: &[(&str, &'static str)]) -> Vec<(String, &'static str)> {
    options.iter().map(|(value, name)| ((*value).to_owned(), *name)).collect()
}

pub fn glasses(s: &State) -> Vec<El> {
    let l = &s.look;
    let unknown = Default::default();
    let g = s.glasses.as_ref().filter(|g| g.connected).unwrap_or(&unknown);
    let reach = s.in_reach();

    let first = if !s.plugged_in() {
        notice(
            l,
            "unplugged",
            &icons::PLUG,
            "The glasses aren't connected",
            "Plug them in to change what is on this page. Profiles and automation can be edited without them.",
            None,
        )
    } else {
        let d = s.display.as_ref().filter(|d| d.connected);
        let resolution = d.map(|d| format!("{} × {}  ·  {} Hz", d.width, d.height, d.refresh));
        scenery::view_through(l, g, resolution)
    };
    let locked = (s.plugged_in() && !s.control_allowed()).then(|| {
        let allow =
            button(l, "allow", "Allow", None, Tone::Main, true, |s, _| s.set_flag("glasses_control.enabled", true));
        notice(
            l,
            "locked",
            &icons::LOCK,
            "Changing the glasses is turned off",
            "Everything here is read-only until you allow it.",
            Some(allow),
        )
    });

    let brightness = Range {
        value: g.brightness.map(|b| b as f32),
        min: 0.0,
        max: g.brightness_max() as f32,
        step: 1.0,
        shown: g.brightness.map(|b| b.to_string()).unwrap_or_default(),
        enabled: reach,
    };
    let color = Range {
        value: g.color_temp.map(|t| t as f32),
        min: 0.0,
        max: g.color_temp_max() as f32,
        step: 1.0,
        shown: g.color_temp.map(color_name).unwrap_or_default(),
        enabled: reach,
    };
    let lenses = owned(&[("clear", "Clear"), ("shade", "Shade"), ("theater", "Theater")]);
    let picture = section(
        l,
        "picture",
        "Picture",
        [
            slider(l, "brightness", "Brightness", brightness, |s, v, _| s.set_brightness(v.round() as u32)),
            slider(l, "color", "Color", color, |s, v, _| s.set_color_temp(v.round() as u32)),
            choice(l, "lenses", "Lenses", "", &lenses, g.dimmer.as_ref(), reach, |s, v| s.set_dimmer(v)),
        ],
    );

    let modes = [(false, "2D"), (true, "3D side by side")];
    let mut hung = Vec::new();
    if let (Some(size), Some(away)) = (g.screen_size_pct, g.screen_distance_m) {
        let inches = g.screen_diagonal_in.map(|i| format!(" · {i}\u{2033}")).unwrap_or_default();
        let size = Range {
            value: Some(size as f32),
            min: g.screen_size_min_pct.unwrap_or(80) as f32,
            max: g.screen_size_max_pct.unwrap_or(130) as f32,
            step: 1.0,
            shown: format!("{size}%{inches}"),
            enabled: reach,
        };
        let away = Range {
            value: Some(away as f32),
            min: g.screen_distance_min_m.unwrap_or(1.0) as f32,
            max: g.screen_distance_max_m.unwrap_or(10.0) as f32,
            step: 0.1,
            shown: format!("{away:.1} m"),
            enabled: reach,
        };
        hung.push(slider(l, "size", "Size", size, |s, v, done| s.set_screen_size(v.round() as u32, done)));
        hung.push(slider(l, "distance", "Distance", away, |s, v, done| {
            s.set_screen_distance((v as f64 * 10.0).round() / 10.0, done)
        }));
    }
    let screen = section(
        l,
        "screen",
        "Screen",
        hung.into_iter().chain([
            toggle(
                l,
                "ultrawide",
                "UltraWide",
                "21:9 instead of 16:10. The screen goes away for about two seconds.",
                g.ultrawide,
                reach,
                State::set_ultrawide,
            ),
            toggle(
                l,
                "stabilizer",
                "Stabilizer",
                "Smooths small shakes while the screen follows you",
                g.stabilizer,
                reach,
                State::set_stabilizer,
            ),
            choice(l, "input", "Input", "", &modes, g.mode_3d.as_ref(), reach, |s, v| s.set_3d(*v)),
        ]),
    );

    let times =
        owned(&[("30s", "30 s"), ("5m", "5 m"), ("10m", "10 m"), ("20m", "20 m"), ("1h", "1 h"), ("never", "Never")]);
    let power = section(
        l,
        "power",
        "Power",
        [
            choice(l, "off-after", "Turn off after", "", &times, g.auto_shutdown.as_ref(), reach, |s, v| {
                s.set_auto_shutdown(v)
            }),
            toggle(
                l,
                "sleep",
                "Sleep when taken off",
                "Uses the glasses' own proximity sensor",
                g.proximity_sleep,
                reach,
                State::set_proximity_sleep,
            ),
        ],
    );
    let mut page = vec![first];
    page.extend(locked);
    page.extend([picture, screen, power]);
    page
}

pub fn desktop(s: &State) -> Vec<El> {
    let l = &s.look;
    let d = s.display.clone().unwrap_or_default();
    let on = d.connected;

    let scales = owned(&[("1", "1×"), ("1.25", "1.25×"), ("1.333", "1.33×"), ("1.5", "1.5×")]);
    let near = |v: &str| d.scale.is_some_and(|s| v.parse::<f64>().is_ok_and(|v| (v - s).abs() < 0.02));
    let scale = scales.iter().find(|(v, _)| on && near(v)).map(|(v, _)| v.clone());

    // A saved rate this mode doesn't have still says so, since it counts again in another mode.
    let saved = d.rate_pref.clone().filter(|_| on);
    let mut offered: Vec<String> = d.rates.iter().map(u32::to_string).collect();
    offered.extend(saved.clone().filter(|r| r != "max" && !offered.contains(r)));
    let names: Vec<String> = offered.iter().map(|r| format!("{r} Hz")).collect();
    let mut rates = vec![("max".to_owned(), "Fastest")];
    rates.extend(offered.iter().cloned().zip(names.iter().map(String::as_str)));

    let size = if on {
        let scale = d.scale.unwrap_or(1.0);
        format!("Room for {:.0} × {:.0} points", d.width as f64 / scale, d.height as f64 / scale)
    } else {
        "Needs the glasses connected".into()
    };
    let screens = section(
        l,
        "screens",
        "Screens",
        [
            toggle(
                l,
                "laptop",
                "Laptop screen",
                "Keep it on beside the glasses",
                is_on(&d.laptop),
                on,
                State::set_laptop_screen,
            ),
            toggle(
                l,
                "mirror",
                "Mirror",
                "Show the laptop's screen in the glasses",
                is_on(&d.mirror),
                on,
                State::set_mirror,
            ),
            toggle(
                l,
                "glasses-only",
                "Only the glasses",
                "Turn the laptop screen off when the glasses connect or go on",
                is_on(&d.auto),
                true,
                State::set_glasses_only,
            ),
            choice(l, "scale", "Scale", &size, &scales, scale.as_ref(), on, |s, v| s.set_scale(v)),
            choice(l, "rate", "Refresh rate", "", &rates, saved.as_ref(), on, |s, v| s.set_rate(v)),
        ],
    );
    vec![screens, depth(s)]
}

fn depth(s: &State) -> El {
    let l = &s.look;
    let flag = |key: &str| s.flag(&format!("parallax.{key}"));
    let open = flag("enabled") == Some(true);
    let style = s.config.as_ref().and_then(|c| c.text("parallax.style")).and_then(Style::named);
    let tracking = s.config.as_ref().and_then(|c| c.text("parallax.tracking")).map(str::to_owned);
    let feels = owned(&[("spring", "Springs back"), ("anchor", "Stays put")]);
    let speeds = [(0.25, "Calm"), (0.5, "Smooth"), (1.0, "Lively")];
    let speed = s.number("parallax.animation_speed");
    let strength = s.number("parallax.strength").map(|v| v as f32);

    let mut styles = row().key("styles").role("radiogroup").label("Background").focus_group().gap(8.0).px(8.0).py(6.0);
    for v in Style::ALL {
        styles = styles.child(style_tile(l, v, style == Some(v)));
    }

    let more = folded(
        "more",
        open,
        [
            styles,
            slider(
                l,
                "strength",
                "Amount",
                Range {
                    value: strength,
                    min: 0.2,
                    max: 2.0,
                    step: 0.1,
                    shown: strength.map(|v| format!("{v:.1}×")).unwrap_or_default(),
                    enabled: true,
                },
                |s, v, done| s.set_strength(v, done),
            ),
            choice(l, "tracking", "When you hold still", "", &feels, tracking.as_ref(), true, |s, v| {
                s.set_text("parallax.tracking", v)
            }),
            toggle(l, "animate", "Moving background", "", flag("animate"), true, |s, on| {
                s.set_flag("parallax.animate", on)
            }),
            folded(
                "speed-fold",
                flag("animate") == Some(true),
                [choice(l, "speed", "Speed", "", &speeds, speed.as_ref(), true, |s, v| {
                    s.set_number("parallax.animation_speed", *v)
                })],
            ),
            toggle(l, "shadows", "Window shadows", "They shift with your head", flag("tile_shadows"), true, |s, on| {
                s.set_flag("parallax.tile_shadows", on)
            }),
            toggle(
                l,
                "glass",
                "Floating windows",
                "Wider gaps, rounder corners and slightly clear windows while depth is on",
                flag("floating_glass"),
                true,
                |s, on| s.set_flag("parallax.floating_glass", on),
            ),
            toggle(
                l,
                "invert",
                "Reverse direction",
                "Like a floating picture instead of a window to look through",
                flag("invert"),
                true,
                |s, on| s.set_flag("parallax.invert", on),
            ),
        ],
    );
    let switch = toggle(
        l,
        "enabled",
        "Depth behind windows",
        "A background that moves with your head, on the glasses only",
        flag("enabled"),
        true,
        |s, on| s.set_flag("parallax.enabled", on),
    );
    section(l, "depth", "Depth", [switch, more])
}

fn style_tile(l: &Look, style: Style, is: bool) -> El {
    let ring = if is { l.accent } else { Color::TRANSPARENT };
    col()
        .key(style.id())
        .role("radio")
        .label(style.name())
        .checked(is)
        .focusable(true)
        .focus_selected(is)
        .grow(1.0)
        .min_w(0.0)
        .gap(5.0)
        .items_center()
        .on_press(move |s: &mut State| {
            if !is {
                s.set_text("parallax.style", style.id());
            }
        })
        .child(
            el().key("frame").w_full().h(62.0).radius(9.0).outline(2.0, 1.5, ring).child(
                el().key("clip")
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .radius(9.0)
                    .clip_rounded(9.0)
                    .child(scenery::style_picture(l, style)),
            ),
        )
        .child(
            text(style.name())
                .key("name")
                .font(NOTE)
                .color(if is { l.ink } else { l.muted })
                .max_w_full()
                .align(rune::Align::Center)
                .wrap()
                .a11y_hidden(),
        )
}

fn field(l: &Look, key: &str, hint: &str, edit: &TextEdit, lens: fn(&mut State) -> &mut TextEdit) -> El {
    let input = TextInput::new(edit).label(hint).placeholder(hint).width(None).height(30.0);
    input.on_edit(lens).on_submit(|s: &mut State, _| s.save_new_profile()).build(&l.kit).key(key)
}

pub fn profiles(s: &State) -> Vec<El> {
    let l = &s.look;
    let named = !s.name.text.trim().is_empty();
    let save = section(
        l,
        "new",
        "Keep the current settings as a profile",
        [col()
            .key("form")
            .padding(6.0)
            .child(
                row()
                    .key("line")
                    .gap(6.0)
                    .items_center()
                    .child(field(l, "new-name", "Name", &s.name, |s| &mut s.name).grow(1.0).min_w(0.0))
                    .child(button(l, "save", "Save", Some(&icons::SAVE), Tone::Main, named, |s, _| {
                        s.save_new_profile()
                    })),
            )
            .child(folded(
                "note-fold",
                named,
                [col().key("below").pt(6.0).child(field(l, "new-note", "Note, if you like", &s.note, |s| &mut s.note))],
            ))],
    );

    let Some(p) = &s.profiles else { return vec![save] };
    if p.profiles.is_empty() {
        let note = "Set things up the way you like them, then save that here to come back to it in one click.";
        return vec![save, notice(l, "none", &icons::PROFILES, "No profiles yet", note, None)];
    }
    let list = col()
        .key("list")
        .gap(8.0)
        .children(p.profiles.iter().map(|(id, profile)| profile_card(s, id, profile, p.active.as_deref() == Some(id))));
    vec![save, list]
}

/// Facts in one line of text that only breaks between two of them.
fn told_together(facts: Vec<String>) -> String {
    let whole: Vec<String> = facts.iter().map(|f| f.replace(' ', "\u{a0}")).collect();
    whole.join("\u{a0}\u{a0}·\u{a0} ")
}

fn profile_card(s: &State, id: &str, p: &Profile, active: bool) -> El {
    let l = &s.look;
    let name = if p.name.is_empty() { id } else { &p.name };
    let with = |f: fn(&mut State, &str)| {
        let id = id.to_owned();
        move |s: &mut State, _: &mut rune::Tx| f(s, &id)
    };
    let mut head = row()
        .key("head")
        .gap(8.0)
        .items_center()
        .child(text(name.to_owned()).key("name").font(STRONG).color(l.ink).truncate());
    if active {
        head = head.child(
            row()
                .key("active")
                .h(18.0)
                .px(7.0)
                .gap(4.0)
                .items_center()
                .radius(6.0)
                .fill(l.accent.alpha(0.18))
                .child(icon(&icons::CHECK, 11.0).key("icon").color(l.accent))
                .child(text("Active").key("text").font(NOTE).color(l.ink)),
        );
    }
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(3.0)
        .child(head)
        .children(
            (!p.description.is_empty())
                .then(|| text(p.description.clone()).key("note").font(BODY).color(l.muted).wrap()),
        )
        .child(text(told_together(p.summary())).key("summary").font(NOTE).color(l.muted).wrap());

    let asking = s.deleting.as_deref() == Some(id);
    let actions = if asking {
        row()
            .key("sure")
            .gap(6.0)
            .items_center()
            .child(button(l, "keep", "Keep", None, Tone::Plain, true, |s, _| s.deleting = None))
            .child(button(l, "delete-now", "Delete", None, Tone::Danger, true, with(State::delete_profile)))
    } else {
        row()
            .key("actions")
            .gap(2.0)
            .items_center()
            .child(icon_button(
                l,
                "delete",
                &format!("Delete {name}"),
                &icons::TRASH,
                true,
                with(|s, id| s.deleting = Some(id.into())),
            ))
            .child(icon_button(
                l,
                "update",
                &format!("Save the current settings into {name}"),
                &icons::SAVE,
                true,
                with(State::update_profile),
            ))
            .child(el().key("space").w(4.0))
            .child(button(
                l,
                "apply",
                if active { "Apply again" } else { "Apply" },
                None,
                Tone::Plain,
                true,
                with(State::apply_profile),
            ))
    };
    card(l)
        .key(format!("profile-{id}"))
        .role("group")
        .label(name.to_owned())
        .motion(GLIDE)
        .child(row().key("row").px(10.0).py(8.0).gap(12.0).items_center().child(words).child(actions))
}

pub fn automation(s: &State) -> Vec<El> {
    let l = &s.look;
    let row_for = |key: &'static str, title: &str, note: &str| {
        toggle(l, key, title, note, s.flag(key), true, move |s, on| s.set_flag(key, on))
    };
    let detecting = s.flag("worn.enabled") == Some(true);
    let senses = Sensitivity::ALL.map(|v| (v, v.name()));
    let sense = s.config.as_ref().and_then(|c| c.sensitivity());
    let delays = [(3.0, "3 s"), (5.0, "5 s"), (8.0, "8 s"), (10.0, "10 s"), (15.0, "15 s")];
    let delay = s.number("worn.off_delay_secs");
    let sense_note = match sense {
        Some(Sensitivity::Strict) => "Notices the smallest movement, for glasses that lie on a desk",
        Some(Sensitivity::Normal) => "Fits most chairs and desks",
        Some(Sensitivity::Reclined) => "For lying back and hardly moving. Waits 8 seconds.",
        None => "Set by hand in config.toml",
    };
    vec![
        section(
            l,
            "worn",
            "Noticing that you wear them",
            [
                row_for("worn.enabled", "Notice when the glasses go on and off", "By the small movements of your head"),
                folded(
                    "worn-more",
                    detecting,
                    [
                        choice(l, "sensitivity", "Sensitivity", sense_note, &senses, sense.as_ref(), true, |s, v| {
                            s.set_sensitivity(*v)
                        }),
                        choice(
                            l,
                            "delay",
                            "Wait before acting",
                            "How long they lie still first",
                            &delays,
                            delay.as_ref(),
                            true,
                            |s, v| s.set_number("worn.off_delay_secs", *v),
                        ),
                    ],
                ),
            ],
        ),
        section(
            l,
            "off",
            "When you take them off",
            [
                row_for("actions.on_take_off.lock_screen", "Lock the screen", ""),
                row_for("actions.on_take_off.pause_media", "Pause what is playing", ""),
                row_for("actions.on_take_off.laptop_screen_on", "Turn the laptop screen on", ""),
            ],
        ),
        section(
            l,
            "on",
            "While you wear them",
            [
                row_for(
                    "actions.on_put_on.laptop_screen_off_if_auto",
                    "Turn the laptop screen off",
                    "If “Only the glasses” is on and the screen isn't mirrored",
                ),
                row_for("idle.inhibit_while_worn", "Stay awake", "No screensaver or idle lock"),
                row_for("audio.follow_me", "Play sound in the glasses", "Leaves Bluetooth and headphones alone"),
                row_for("audio.switch_mic", "Use their microphone too", "Off keeps the laptop's own"),
            ],
        ),
        section(
            l,
            "access",
            "Access",
            [row_for(
                "glasses_control.enabled",
                "Allow changing the glasses",
                "Picture, screen and sleep settings only. Firmware, storage and power can never be touched.",
            )],
        ),
    ]
}

pub fn sensors(s: &State, width: f32) -> Vec<El> {
    let l = &s.look;
    let live = s.live.clone().unwrap_or_default();
    let pose = live.pose.as_ref().filter(|_| live.connected);
    if !live.connected && !s.plugged_in() {
        let (picture, title, note) = if s.live.is_some() {
            (&icons::PLUG, "The glasses aren't connected", "Plug them in to see how they move and how they are doing.")
        } else {
            (&icons::WARNING, "xreal-sense isn't running", "Start it with: systemctl --user start xreal-sense")
        };
        return vec![notice(l, "unplugged", picture, title, note, None)];
    }

    let buttons = row()
        .key("buttons")
        .gap(6.0)
        .child(button(l, "center", "Recenter", Some(&icons::RECENTER), Tone::Plain, live.connected, |s, _| {
            s.recenter()
        }))
        .child(button(l, "calibrate", "Calibrate", None, Tone::Plain, live.connected, |s, _| s.recalibrate()));
    let told = col().key("angles").min_w(0.0).gap(12.0).child(angles(l, pose)).child(buttons);
    let head = card(l).key("head").child(if width > 460.0 {
        row().key("both").padding(8.0).gap(20.0).items_center().child(scenery::horizon(l, pose)).child(told.grow(1.0))
    } else {
        col().key("both").padding(8.0).gap(14.0).items_center().child(scenery::horizon(l, pose)).child(told.w_full())
    });

    let mut page = vec![head, motion(s)];
    let (readings, device) = facts(s);
    let readings = section(l, "readings", "Readings", readings);
    let device = section(l, "device", "Device", device);
    if width > 560.0 {
        let half = |e: El| e.grow(1.0).flex_basis(0.0).min_w(0.0);
        page.push(row().key("facts").gap(12.0).items_start().child(half(readings)).child(half(device)));
    } else {
        page.extend([readings, device]);
    }
    page
}

fn angles(l: &Look, pose: Option<&Pose>) -> El {
    let (a, r) = pose.map(|p| (p.euler_deg, p.relative_deg)).unwrap_or_default();
    let cell = |key: &str, words: String, style, color| {
        text(words).key(key).font(digits(style)).color(color).w(84.0).align(rune::Align::End)
    };
    let line = |name: &'static str, now: f64, since: f64| {
        let show = |v: f64| if pose.is_some() { format!("{v:+.1}°") } else { "–".into() };
        row()
            .key(name)
            .h(26.0)
            .items_center()
            .child(text(name).key("name").font(BODY).color(l.muted).grow(1.0))
            .child(cell("now", show(now), STRONG, l.ink))
            .child(cell("since", show(since), LABEL, l.muted))
    };
    col()
        .key("table")
        .child(
            row()
                .key("heads")
                .h(18.0)
                .child(el().key("space").grow(1.0))
                .child(cell("now", "Now".into(), NOTE, l.muted))
                .child(cell("since", "From center".into(), NOTE, l.muted)),
        )
        .child(line("Yaw", a.yaw, r.yaw))
        .child(line("Pitch", a.pitch, r.pitch))
        .child(line("Roll", a.roll, r.roll))
}

/// How much the glasses move, against what counts as lying still.
fn motion(s: &State) -> El {
    let l = &s.look;
    let m = s.live.as_ref().and_then(|v| v.worn.motion.clone()).unwrap_or_default();
    let still = s.number("worn.still_gyro_rms").unwrap_or(0.0022);
    // The small values are the ones that matter.
    let share = |v: f64| ((v / 0.05).clamp(0.0, 1.0).sqrt()) as f32;
    let moving = m.gyro_rms >= still;
    let verdict = match s.live.as_ref().map(|v| v.worn.state.as_str()) {
        Some("worn") => "Worn",
        Some("not_worn") => "Not worn",
        _ => "Not sure yet",
    };
    let how = if moving { "moving".into() } else { format!("still for {:.0} s", m.still_secs) };
    let meter = el()
        .key("meter")
        .role("meter")
        .label("Movement")
        .h(8.0)
        .radius(4.0)
        .fill(l.well)
        .motion(rune::Spring::new(0.14, 0.0))
        .child(el().key("level").h(8.0).w_frac(share(m.gyro_rms).max(0.012)).radius(4.0).fill(if moving {
            l.good
        } else {
            l.muted
        }))
        .child(
            el().key("still")
                .pin_frac(Some(share(still)), None, None, None)
                .top_frac(-0.5)
                .size(2.0, 16.0)
                .radius(1.0)
                .fill(l.warn),
        );
    section(
        l,
        "motion",
        "Movement",
        [col()
            .key("body")
            .px(8.0)
            .pt(8.0)
            .pb(10.0)
            .gap(12.0)
            .child(
                row()
                    .key("words")
                    .h(CONTROL - 8.0)
                    .items_center()
                    .justify_between()
                    .child(text(verdict).key("verdict").font(STRONG).color(l.ink))
                    .child(text(how).key("how").font(digits(LABEL)).color(l.muted)),
            )
            .child(meter)
            .child(
                text("Left of the mark counts as lying still. How far right it sits is the sensitivity under Automation.")
                    .key("note")
                    .font(NOTE)
                    .color(l.muted)
                    .wrap(),
            )],
    )
}

fn facts(s: &State) -> (Vec<El>, Vec<El>) {
    let l = &s.look;
    let live = s.live.clone().unwrap_or_default();
    let m = live.worn.motion.unwrap_or_default();
    let d = live.device.unwrap_or_default();
    let g = s.glasses.clone().unwrap_or_default();
    let told = |v: Option<String>| v.filter(|v| !v.is_empty()).unwrap_or_else(|| "–".into());
    let degrees = |v: Option<f64>| told(v.map(|v| format!("{v:.0} °C")));
    let calibrated = live.pose.as_ref().map(|p| if p.calibrated { "Done" } else { "Under way" }.to_owned());
    let sound = g.audio_protocol.map(|a| match g.amp_volume_pct {
        Some(v) => format!("{a}, {v:.0}%"),
        None => a,
    });
    let link = d.interface.map(|i| match &d.peer {
        Some(p) => format!("{i}, {p}"),
        None => i,
    });
    let readings = vec![
        fact(l, "Gyro", format!("{:.4} rad/s", m.gyro_rms)),
        fact(l, "Gyro, unfiltered", format!("{:.4} rad/s", m.raw_gyro_rms)),
        fact(l, "Acceleration", format!("{:.3} m/s²", m.accel_std)),
        fact(l, "Swing", format!("{:.2}°", m.angle_excursion_deg)),
        fact(l, "Upside down", if m.upside_down { "Yes" } else { "No" }),
        fact(l, "Sensor rate", told(d.imu_hz.map(|v| format!("{v:.0} Hz")))),
        fact(l, "Sensor", degrees(live.pose.as_ref().and_then(|p| p.temperature_c))),
        fact(l, "Calibration", told(calibrated)),
        fact(l, "X1 chip", degrees(g.chip_temp_c)),
    ];
    let device = vec![
        fact(l, "Model", super::product(s)),
        fact(l, "Serial", told(g.serial_id)),
        fact(l, "Hardware", told(g.hw_version)),
        fact(l, "Firmware", told(g.sw_version)),
        fact(l, "System", told(g.system_version)),
        fact(l, "DSP", told(g.dsp_version)),
        fact(l, "Sound", told(sound)),
        fact(l, "Link", told(link)),
        fact(l, "Worn", format!("{:.0}% sure, by {}", live.worn.confidence * 100.0, live.worn.source)),
    ];
    (readings, device)
}
