//! The rows and controls every page is made of.

use rune::{Color, El, Icon, Transition, Tx, col, el, icon, row, text};
use rune_kit::{ControlSize, Slider};

use crate::state::State;
use crate::theme::{BODY, GLIDE, LABEL, Look, NOTE, SECTION, STRONG, digits};

/// The height of a segmented choice, a button and the like.
pub const CONTROL: f32 = 26.0;
const ROW: f32 = 36.0;
pub const OUT_OF_REACH: f32 = 0.45;

/// A card of rows under a quiet heading.
pub fn section(l: &Look, key: &str, title: &str, rows: impl IntoIterator<Item = El>) -> El {
    col()
        .key(key)
        .role("group")
        .label(title)
        .gap(6.0)
        .child(text(title).key("title").font(SECTION).color(l.muted).pl(12.0).a11y_hidden())
        .child(card(l).children(rows))
}

pub fn card(l: &Look) -> El {
    col().key("card").padding(4.0).radius(11.0).fill(l.card)
}

/// What a setting is called, and what it does where that isn't plain from the name.
fn name(l: &Look, title: &str, note: &str) -> El {
    let mut lines = col().key("name").grow(1.0).min_w(0.0).py(8.0).gap(1.0).a11y_hidden();
    lines = lines.child(text(title).key("title").font(BODY).color(l.ink).truncate());
    if !note.is_empty() {
        lines = lines.child(text(note).key("note").font(NOTE).color(l.muted).wrap());
    }
    lines
}

fn bare_row(key: &str) -> El {
    row().key(key).min_h(ROW).px(8.0).gap(16.0).items_center().radius(8.0)
}

/// A setting that is on or off. The whole row switches it. `None` is not known.
pub fn toggle(
    l: &Look,
    key: &str,
    title: &str,
    note: &str,
    on: Option<bool>,
    enabled: bool,
    set: impl Fn(&mut State, bool) + 'static,
) -> El {
    let enabled = enabled && on.is_some();
    let on = on.unwrap_or(false);
    let r = bare_row(key)
        .role("switch")
        .label(title)
        .description(note)
        .checked(on)
        .disabled(!enabled)
        .child(name(l, title, note))
        .child(switch(l, on));
    if !enabled {
        return r.opacity(OUT_OF_REACH);
    }
    r.opacity(1.0).focusable(true).hover(l.hover).press(l.press).on_press(move |s: &mut State| set(s, !on))
}

fn switch(l: &Look, on: bool) -> El {
    const SIZE: (f32, f32) = (34.0, 20.0);
    const KNOB: f32 = 14.0;
    let inset = (SIZE.1 - KNOB) / 2.0;
    el().key("switch")
        .a11y_hidden()
        .size(SIZE.0, SIZE.1)
        .radius(SIZE.1 / 2.0)
        .fill(if on { l.accent } else { l.ink.alpha(if l.dark { 0.17 } else { 0.2 }) })
        .motion(GLIDE)
        .child(
            el().key("knob")
                .size(KNOB, KNOB)
                .absolute(if on { SIZE.0 - KNOB - inset } else { inset }, inset)
                .radius(KNOB / 2.0)
                .fill(if on && l.dark {
                    l.on_accent
                } else if l.dark {
                    l.ink
                } else {
                    Color::WHITE
                })
                .shadow(1.0, 2.0, Color::BLACK.alpha(0.18)),
        )
}

/// A setting that is one of a few. The mark glides to the chosen one; nothing is marked while it isn't known.
pub fn choice<V: PartialEq + Clone + 'static>(
    l: &Look,
    key: &str,
    title: &str,
    note: &str,
    options: &[(V, &str)],
    current: Option<&V>,
    enabled: bool,
    set: impl Fn(&mut State, &V) + Clone + 'static,
) -> El {
    const PAD: f32 = 2.0;
    let widest = options.iter().map(|(_, name)| rune::text::measure(name, &[], LABEL, None).0).fold(0.0, f32::max);
    let each = (widest + 18.0).max(36.0).ceil();
    let chosen = current.and_then(|c| options.iter().position(|(v, _)| v == c));

    let mut names = row().key("options");
    for (i, (value, name)) in options.iter().enumerate() {
        let is = chosen == Some(i);
        let mut option = el()
            .key(*name)
            .role("radio")
            .label(*name)
            .checked(is)
            .disabled(!enabled)
            .size(each, CONTROL - 2.0 * PAD)
            .center()
            .radius(6.0)
            .child(text(*name).key("name").font(digits(LABEL)).color(if is { l.ink } else { l.muted }).a11y_hidden());
        if enabled {
            let (set, value) = (set.clone(), value.clone());
            option = option.focusable(true).focus_selected(is).hover(if is { Color::TRANSPARENT } else { l.hover });
            option = option.on_press(move |s: &mut State| {
                if !is {
                    set(s, &value);
                }
            });
        }
        names = names.child(option);
    }

    let dim = if enabled { 1.0 } else { OUT_OF_REACH };
    let mut all = el()
        .key("choice")
        .role("radiogroup")
        .label(title)
        .focus_group()
        .size(each * options.len() as f32 + 2.0 * PAD, CONTROL)
        .padding(PAD)
        .radius(8.0)
        .fill(l.well)
        .motion(GLIDE)
        .opacity(dim);
    if let Some(i) = chosen {
        all = all.child(
            el().key("mark")
                .a11y_hidden()
                .size(each, CONTROL - 2.0 * PAD)
                .absolute(PAD + i as f32 * each, PAD)
                .radius(6.0)
                .fill(l.raised)
                .shadow(1.0, 2.0, Color::BLACK.alpha(if l.dark { 0.25 } else { 0.12 }))
                .transition(Transition::opacity()),
        );
    }
    // With too little room beside the name, the options go below it.
    let name = name(l, title, note).pr(16.0).min_w(148.0).flex_basis(148.0).opacity(dim);
    bare_row(key).gap(0.0).flex_wrap().child(name).child(all.my((ROW - CONTROL) / 2.0).child(names))
}

pub struct Range {
    pub value: Option<f32>,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub shown: String,
    pub enabled: bool,
}

/// A setting on a scale. `set` hears every step of a drag, and `true` with the last.
pub fn slider(l: &Look, key: &str, title: &str, r: Range, set: impl Fn(&mut State, f32, bool) + 'static) -> El {
    let enabled = r.enabled && r.value.is_some();
    let track = Slider::new(format!("{key}-slider"), r.value.unwrap_or(r.min))
        .range(r.min..=r.max)
        .step(r.step)
        .label(title)
        .hide_label()
        .value_text(r.shown.clone())
        .control_size(ControlSize::Small)
        .fill()
        .on_change(set);
    // The kit dims what is disabled by itself, so the row only does its texts.
    let dim = if enabled { 1.0 } else { OUT_OF_REACH };
    bare_row(key)
        .child(text(title).key("title").font(BODY).color(l.ink).w(104.0).opacity(dim).a11y_hidden())
        .child(row().key("track").grow(1.0).min_w(60.0).child(track.disabled(!enabled).build(&l.kit)))
        .child(
            text(if r.value.is_some() { r.shown } else { "–".into() })
                .key("value")
                .font(digits(LABEL))
                .color(l.muted)
                .w(74.0)
                .align(rune::Align::End)
                .opacity(dim)
                .a11y_hidden(),
        )
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Main,
    Danger,
}

pub fn button(
    l: &Look,
    key: impl Into<String>,
    name: &str,
    picture: Option<&'static Icon>,
    tone: Tone,
    enabled: bool,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let (fill, ink) = match tone {
        Tone::Plain => (l.well, l.ink),
        Tone::Main => (l.accent, l.on_accent),
        Tone::Danger => (l.bad.alpha(0.16), if l.dark { l.bad.mix(l.ink, 0.25) } else { l.bad.mix(Color::BLACK, 0.2) }),
    };
    let mut b = row()
        .key(key.into())
        .role("button")
        .label(name)
        .disabled(!enabled)
        .h(CONTROL)
        .px(11.0)
        .gap(6.0)
        .center()
        .radius(8.0)
        .fill(fill)
        .opacity(if enabled { 1.0 } else { OUT_OF_REACH });
    if let Some(i) = picture {
        b = b.child(icon(i, 14.0).key("icon").color(ink)).pl(9.0);
    }
    b = b.child(text(name).key("name").font(LABEL).color(ink).a11y_hidden());
    if enabled {
        b = b.focusable(true).hover(ink.alpha(0.08)).press(ink.alpha(0.14)).press_scale(0.98).on_press(press);
    }
    b
}

pub fn icon_button(
    l: &Look,
    key: impl Into<String>,
    name: &str,
    picture: &'static Icon,
    enabled: bool,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let b = el()
        .key(key.into())
        .role("button")
        .label(name)
        .help(name)
        .disabled(!enabled)
        .size(CONTROL, CONTROL)
        .center()
        .radius(8.0)
        .child(icon(picture, 15.0).key("icon").color(l.muted));
    if !enabled {
        return b.opacity(OUT_OF_REACH);
    }
    b.opacity(1.0).focusable(true).hover(l.hover).press(l.press).on_press(press)
}

/// A fact: what it is, and its value.
pub fn fact(l: &Look, name: &str, value: impl Into<String>) -> El {
    let value = value.into();
    row()
        .key(name)
        .h(24.0)
        .px(8.0)
        .gap(12.0)
        .items_center()
        .justify_between()
        .child(text(name).key("name").font(LABEL).color(l.muted))
        .child(text(value).key("value").font(digits(LABEL)).color(l.ink).truncate_middle().selectable(true))
}

/// Why something can't be changed now, with the way out if there is one.
pub fn notice(l: &Look, key: &str, picture: &'static Icon, title: &str, note: &str, way_out: Option<El>) -> El {
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(text(title).key("title").font(STRONG).color(l.ink).wrap())
        .child(text(note).key("note").font(NOTE).color(l.muted).wrap());
    row()
        .key(key)
        .px(12.0)
        .py(10.0)
        .gap(12.0)
        .items_center()
        .radius(11.0)
        .fill(l.card)
        .child(icon(picture, 18.0).key("icon").color(l.muted))
        .child(words)
        .children(way_out)
}

/// Rows that are only there while the one above is on.
pub fn folded(key: &str, open: bool, rows: impl IntoIterator<Item = El>) -> El {
    let fold = col().key(key).animated_height_auto(open, GLIDE).children(rows);
    if open { fold } else { fold.inert() }
}
