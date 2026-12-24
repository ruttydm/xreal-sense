//! The window: a sidebar on a quiet ground, and one page on a card beside it.

mod icons;
mod pages;
mod parts;
mod scenery;

use rune::{Color, Cx, El, Icon, ScrollSpec, Transition, col, el, icon, row, text};
use rune_kit::ScrollBar;

use crate::state::{State, Tab};
use crate::theme::{BODY, GLIDE, LABEL, NOTE, STRONG, TITLE};
use parts::{OUT_OF_REACH, icon_button};

const GUTTER: f32 = 6.0;
const SIDEBAR: f32 = 178.0;
/// Below this width the sidebar shows its icons only.
const NARROW: f32 = 640.0;
const RAIL: f32 = 46.0;
/// Lines get hard to follow beyond it.
const PAGE: f32 = 660.0;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let l = &s.look;
    cx.foreground(l.ink);
    // Else it would land on some button of the sidebar when its page goes.
    cx.no_focus_rescue();
    let narrow = cx.window_width() < NARROW;

    let page = match s.tab {
        Tab::Glasses => pages::glasses(s),
        Tab::Desktop => pages::desktop(s),
        Tab::Profiles => pages::profiles(s),
        Tab::Automation => pages::automation(s),
        Tab::Sensors => pages::sensors(s, cx.window_width() - if narrow { RAIL } else { SIDEBAR }),
    };
    let sheet = col().key("sheet").grow(1.0).min_w(0.0).min_h(0.0).radius(12.0).fill(l.page).clip_rounded(12.0).child(
        // Keyed by the tab, so that each page starts at its top.
        col()
            .key(s.tab.name())
            .role("main")
            .label(s.tab.name())
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .items_center()
            .px(16.0)
            .py(16.0)
            .child(col().key("page").w_full().max_w(PAGE).gap(16.0).children(page))
            .transition(Transition::asymmetric(Transition::opacity(), Transition::none()))
            .scroll_bar(&l.kit),
    );

    el().key("window")
        .size(cx.window_width(), cx.window_height())
        .fill(l.chrome)
        .child(sidebar(s, narrow))
        .child(row().key("body").grow(1.0).min_w(0.0).py(GUTTER).pr(GUTTER).child(sheet))
        .children(toast(s, narrow))
}

fn sidebar(s: &State, narrow: bool) -> El {
    let l = &s.look;
    let mut bar = col()
        .key("sidebar")
        .w(if narrow { RAIL } else { SIDEBAR })
        .h_full()
        .px(if narrow { 7.0 } else { 8.0 })
        .pt(if narrow { 10.0 } else { 14.0 })
        .pb(8.0)
        .gap(12.0);
    bar = bar.child(identity(s, narrow)).child(tabs(s, narrow)).child(el().key("space").grow(1.0));
    let reach = s.live.as_ref().is_some_and(|v| v.connected) || s.in_reach();
    let recenter = |s: &mut State, _: &mut rune::Tx| s.recenter();
    let refresh = |s: &mut State, _: &mut rune::Tx| s.refresh();
    bar.child(if narrow {
        col()
            .key("actions")
            .items_center()
            .gap(2.0)
            .child(icon_button(l, "recenter", "Recenter", &icons::RECENTER, reach, recenter))
            .child(icon_button(l, "refresh", "Refresh", &icons::REFRESH, true, refresh))
    } else {
        let wide = row()
            .key("recenter")
            .role("button")
            .label("Recenter")
            .grow(1.0)
            .h(28.0)
            .px(9.0)
            .gap(9.0)
            .items_center()
            .radius(8.0)
            .child(icon(&icons::RECENTER, 15.0).key("icon").color(l.muted))
            .child(text("Recenter").key("name").font(BODY).color(l.ink).a11y_hidden());
        row()
            .key("actions")
            .items_center()
            .gap(4.0)
            .child(if reach {
                wide.focusable(true).hover(l.hover).press(l.press).on_press(recenter)
            } else {
                wide.disabled(true).opacity(OUT_OF_REACH)
            })
            .child(icon_button(l, "refresh", "Refresh", &icons::REFRESH, true, refresh))
    })
}

/// How the glasses are, in one word, and the colour of the light beside it.
fn status(s: &State) -> (&'static str, Color) {
    let l = &s.look;
    match &s.live {
        _ if s.replugging > 0 => ("Switching", l.warn),
        None => ("Daemon not running", l.bad),
        Some(live) if live.connected || s.plugged_in() => match live.worn.state.as_str() {
            "worn" => ("Worn", l.good),
            "not_worn" => ("Not worn", l.warn),
            _ => ("Connected", l.good),
        },
        Some(_) => ("Not connected", l.muted),
    }
}

fn identity(s: &State, narrow: bool) -> El {
    let l = &s.look;
    let (words, light) = status(s);
    let dot = el().key("light").size(7.0, 7.0).radius(3.5).fill(light);
    if narrow {
        return el().key("identity").role("status").label(words).help(words).h(22.0).center().child(dot);
    }
    col()
        .key("identity")
        .role("status")
        .label(format!("{}: {words}", product(s)))
        .px(9.0)
        .gap(2.0)
        .child(text(product(s)).key("product").font(TITLE).color(l.ink).truncate().a11y_hidden())
        .child(
            row()
                .key("status")
                .gap(7.0)
                .items_center()
                .a11y_hidden()
                .child(dot)
                .child(text(words).key("words").font(LABEL).color(l.muted).truncate()),
        )
}

pub fn product(s: &State) -> String {
    let told = s.glasses.as_ref().and_then(|g| g.product_name.clone());
    let device = || s.live.as_ref()?.device.as_ref()?.product.clone();
    told.or_else(device).unwrap_or_else(|| "XREAL glasses".into())
}

fn tabs(s: &State, narrow: bool) -> El {
    const H: f32 = 30.0;
    const GAP: f32 = 2.0;
    let l = &s.look;
    let at = Tab::ALL.iter().position(|t| *t == s.tab).unwrap_or(0) as f32;
    let mut list = col().key("list").gap(GAP);
    for tab in Tab::ALL {
        let is = tab == s.tab;
        let picture: &'static Icon = match tab {
            Tab::Glasses => &icons::GLASSES,
            Tab::Desktop => &icons::DESKTOP,
            Tab::Profiles => &icons::PROFILES,
            Tab::Automation => &icons::AUTOMATION,
            Tab::Sensors => &icons::SENSORS,
        };
        let mut item = row()
            .key(tab.name())
            .role("tab")
            .label(tab.name())
            .a11y_selected(is)
            .focus_selected(is)
            .h(H)
            .px(9.0)
            .gap(9.0)
            .items_center()
            .radius(8.0)
            .focusable(true)
            .hover(if is { Color::TRANSPARENT } else { l.hover })
            .on_press(move |s: &mut State| s.show(tab))
            .child(icon(picture, 15.0).key("icon").color(if is { l.accent } else { l.muted }));
        if narrow {
            item = item.px(0.0).justify_center().help(tab.name());
        } else {
            let style = if is { STRONG } else { BODY };
            item = item.child(text(tab.name()).key("name").font(style).color(l.ink).a11y_hidden());
            let active = s.profiles.as_ref().and_then(|p| p.active_name()).filter(|_| tab == Tab::Profiles);
            item = item.children(active.map(|name| {
                let name = text(name.to_owned()).key("active").font(NOTE).color(l.muted).truncate();
                row().key("end").grow(1.0).min_w(0.0).justify_end().child(name)
            }));
        }
        list = list.child(item);
    }
    el().key("tabs")
        .role("tablist")
        .label("Pages")
        .focus_group()
        .motion(GLIDE)
        .child(
            el().key("mark")
                .a11y_hidden()
                .pin(Some(0.0), Some(at * (H + GAP)), Some(0.0), None)
                .h(H)
                .radius(8.0)
                .fill(l.ink.alpha(if l.dark { 0.09 } else { 0.08 })),
        )
        .child(list.w_full())
}

fn toast(s: &State, narrow: bool) -> Option<El> {
    let l = &s.look;
    let t = s.toast.as_ref()?;
    let (picture, light): (&'static Icon, Color) =
        if t.error { (&icons::WARNING, l.bad) } else { (&icons::CHECK, l.good) };
    let ground = l.page.mix(l.ink, if l.dark { 0.12 } else { 0.0 });
    let pill = row()
        .key("toast")
        .max_w_frac(0.86)
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .items_center()
        .radius(11.0)
        .fill(ground)
        .shadow(6.0, 22.0, Color::BLACK.alpha(if l.dark { 0.45 } else { 0.18 }))
        .shadow(0.0, 1.0, Color::BLACK.alpha(0.2))
        .child(icon(picture, 15.0).key("icon").color(light))
        .child(text(t.text.clone()).key("text").font(BODY).color(l.ink).wrap())
        .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()));
    Some(
        row()
            .key("toasts")
            .pin(Some(if narrow { RAIL } else { SIDEBAR }), None, Some(0.0), Some(18.0))
            .justify_center()
            .child(pill),
    )
}
