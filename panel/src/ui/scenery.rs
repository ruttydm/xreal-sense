//! What is drawn rather than written: the view through the glasses, the parallax styles and the
//! horizon. All of it takes its colours from the theme.

use rune::{Color, El, LineCap, Path, Shape, ShapeGradient, Spring, canvas_with, col, el, row, text};

use crate::model::{COLOR_STANDARD, Glasses, Pose, Style};
use crate::theme::{GLIDE, LABEL, Look, digits};

/// Fills its parent, under what comes after it.
fn behind(e: El) -> El {
    e.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
}

/// Colours of the outdoors in this theme. It is day there in dark themes too: that is what the
/// lenses are for.
struct Outdoors {
    sky: Color,
    low_sky: Color,
    sun: Color,
    far: Color,
    near: Color,
}

impl Outdoors {
    fn of(l: &Look) -> Self {
        let p = l.palette;
        let light = Color::WHITE;
        Self {
            sky: p.blue.mix(light, 0.30),
            low_sky: p.yellow.mix(light, 0.62),
            sun: p.yellow.mix(light, 0.80),
            far: p.green.mix(p.blue, 0.45).mix(light, 0.22),
            near: p.green.mix(Color::BLACK, 0.30),
        }
    }
}

fn hills(size: [f32; 2], o: &Outdoors) -> Shape {
    let [w, h] = size;
    let ridge = |points: [[f32; 2]; 7]| {
        let at = |[x, y]: [f32; 2]| [x * w, y * h];
        Path::new()
            .move_to([0.0, h])
            .line_to(at(points[0]))
            .cubic_to(at(points[1]), at(points[2]), at(points[3]))
            .cubic_to(at(points[4]), at(points[5]), at(points[6]))
            .line_to([w, h])
            .close()
    };
    let far = [[0.0, 0.62], [0.16, 0.36], [0.28, 0.50], [0.44, 0.64], [0.62, 0.80], [0.78, 0.34], [1.0, 0.54]];
    let near = [[0.0, 0.84], [0.22, 0.66], [0.40, 0.92], [0.58, 0.82], [0.74, 0.72], [0.88, 0.70], [1.0, 0.80]];
    Shape::new().fill_path(&ridge(far), o.far).fill_path(&ridge(near), o.near)
}

fn landscape(l: &Look) -> El {
    let o = Outdoors::of(l);
    behind(el().key("outdoors").a11y_hidden())
        .gradient(o.sky, o.low_sky)
        .child(
            behind(canvas_with({
                let sun = o.sun;
                move |[w, h], _| {
                    let r = h * 0.11;
                    Shape::new().rounded_rect([w * 0.74 - r, h * 0.26 - r, 2.0 * r, 2.0 * r], r, sun)
                }
            }))
            .key("sun"),
        )
        .child(behind(canvas_with(move |size, _| hills(size, &o))).key("hills"))
}

/// The world, the lenses that darken it, and the screen that hangs in front of it.
pub fn view_through(l: &Look, g: &Glasses, resolution: Option<String>) -> El {
    let shade = match g.dimmer.as_deref() {
        Some("theater") => 0.90,
        Some("shade") => 0.58,
        _ => 0.0,
    };
    let bright = g.brightness.map_or(1.0, |b| b as f32 / g.brightness_max() as f32);
    let wide = g.ultrawide == Some(true);
    let stereo = g.mode_3d == Some(true);

    let height = 0.88 * g.screen_size_pct.unwrap_or(100) as f32;
    let width = if wide { height * 21.0 / 9.0 } else { height * 1.6 };
    let glow = l.palette.blue.mix(Color::WHITE, 0.6).alpha(0.10 + 0.30 * bright);
    let screen = |key: &'static str| {
        el().key(key)
            .size(width, height)
            .radius(5.0)
            .motion(GLIDE)
            .fill(Color::BLACK)
            .clip_rounded(5.0)
            .child(behind(el().key("picture")).opacity(0.35 + 0.65 * bright).child(tiny_desktop(l, g)))
    };
    let mut hung = el().key("hung").motion(GLIDE).center();
    if stereo {
        // The left eye's picture, a little to the side.
        hung = hung.child(screen("other-eye").pin(Some(-7.0), Some(-3.0), None, None).opacity(0.5));
    }
    hung = hung.child(el().key("glow").radius(5.0).shadow(0.0, 26.0, glow).child(screen("screen")));

    let mut stage = el()
        .key("view")
        .role("img")
        .label("What the glasses show now")
        .h(148.0)
        .w_full()
        .center()
        .radius(11.0)
        .clip_rounded(11.0)
        .child(landscape(l))
        .child(
            behind(el().key("lens").a11y_hidden())
                .fill(Color::srgb(0x05070a).alpha(shade))
                .motion(Spring::new(0.5, 0.0)),
        )
        .child(hung);
    if let Some(r) = resolution {
        stage = stage.child(
            row()
                .key("resolution")
                .pin(None, None, Some(8.0), Some(8.0))
                .h(20.0)
                .px(8.0)
                .items_center()
                .radius(6.0)
                .fill(Color::BLACK.alpha(0.5))
                .child(text(r).key("text").font(digits(LABEL)).color(Color::WHITE.alpha(0.92))),
        );
    }
    stage
}

/// A few windows in the theme's colours, tinted as warm or cool as the glasses are set.
fn tiny_desktop(l: &Look, g: &Glasses) -> El {
    let p = l.palette;
    let level = g.color_temp.unwrap_or(COLOR_STANDARD) as f32 - COLOR_STANDARD as f32;
    let tint = if level < 0.0 { Color::srgb(0xff8a2a) } else { Color::srgb(0x4a9bff) };
    let line = |key: &'static str, share: f32, c: Color| el().key(key).h(3.0).w_frac(share).radius(1.5).fill(c);
    let window = |key: &'static str| {
        col().key(key).grow(1.0).min_w(0.0).padding(6.0).gap(4.0).radius(3.0).fill(p.background.mix(p.foreground, 0.07))
    };
    let ink = |a| p.foreground.alpha(a);
    let left = window("editor")
        .child(line("1", 0.44, p.accent))
        .child(line("2", 0.78, ink(0.45)))
        .child(line("3", 0.62, ink(0.30)))
        .child(line("4", 0.70, p.green.alpha(0.8)))
        .child(line("5", 0.36, ink(0.30)))
        .child(line("6", 0.55, p.yellow.alpha(0.8)));
    let right = col()
        .key("right")
        .grow(0.7)
        .min_w(0.0)
        .gap(4.0)
        .child(window("top").child(line("1", 0.56, p.orange)).child(line("2", 0.80, ink(0.35))))
        .child(window("bottom").child(line("1", 0.70, ink(0.35))).child(line("2", 0.40, p.red.alpha(0.8))));
    behind(col().key("desktop"))
        .fill(p.deep)
        .child(row().key("bar").h(6.0).px(5.0).items_center().child(line("clock", 0.12, ink(0.5))))
        .child(row().key("windows").grow(1.0).min_h(0.0).px(4.0).pb(4.0).gap(4.0).child(left).child(right))
        .child(behind(el().key("tint")).fill(tint.alpha(level.abs() * 0.045)).motion(GLIDE))
}

/// What a parallax style looks like, small.
pub fn style_picture(l: &Look, style: Style) -> El {
    let p = l.palette;
    let night = p.deep.mix(Color::BLACK, if l.dark { 0.35 } else { 0.86 });
    let base = behind(el().key("picture").a11y_hidden());
    match style {
        Style::Wallpaper => base.child(landscape(l)),
        Style::WallpaperGrid => {
            let line = Color::WHITE.alpha(0.42);
            base.child(landscape(l)).child(
                behind(canvas_with(move |[w, h], _| {
                    let step = 13.0;
                    let mut s = Shape::new();
                    for i in 1..(w / step) as usize + 1 {
                        s = s.line([i as f32 * step, 0.0], [i as f32 * step, h], 0.75, LineCap::Butt, line);
                    }
                    for i in 1..(h / step) as usize + 1 {
                        s = s.line([0.0, i as f32 * step], [w, i as f32 * step], 0.75, LineCap::Butt, line);
                    }
                    s
                }))
                .key("grid"),
            )
        }
        Style::VoidStars => {
            let (far, near) = (Color::WHITE.alpha(0.5), p.blue.mix(Color::WHITE, 0.7));
            base.fill(night).child(
                behind(canvas_with(move |[w, h], _| {
                    // Scattered the same way every time.
                    (0..34u32).fold(Shape::new(), |s, i| {
                        let spread = |k: u32| (i.wrapping_mul(k).wrapping_add(k / 3) % 997) as f32 / 997.0;
                        let r = if i % 6 == 0 { 1.1 } else { 0.6 };
                        let at = [spread(613) * w - r, spread(271) * h - r, 2.0 * r, 2.0 * r];
                        s.rounded_rect(at, r, if i % 6 == 0 { near } else { far })
                    })
                }))
                .key("stars"),
            )
        }
        Style::CyberGrid => {
            let (line, sun, rim) = (p.accent, p.orange, p.yellow);
            base.fill(night).child(
                behind(canvas_with(move |[w, h], _| {
                    let horizon = h * 0.56;
                    let r = h * 0.27;
                    let disc = [w / 2.0 - r, horizon - r * 1.25, 2.0 * r, 2.0 * r];
                    let mut s = Shape::new()
                        .rounded_rect_gradient(disc, r, ShapeGradient::vertical(rim, sun))
                        .rect([0.0, horizon, w, h - horizon], night)
                        .line([0.0, horizon], [w, horizon], 1.0, LineCap::Butt, line);
                    for i in -7..=7 {
                        let x = w / 2.0 + i as f32 * w * 0.055;
                        let to = w / 2.0 + i as f32 * w * 0.24;
                        s = s.line([x, horizon], [to, h], 0.75, LineCap::Butt, line.alpha(0.7));
                    }
                    for k in [0.16_f32, 0.38, 0.70] {
                        let y = horizon + (h - horizon) * k;
                        s = s.line([0.0, y], [w, y], 0.75, LineCap::Butt, line.alpha(0.7));
                    }
                    s
                }))
                .key("horizon"),
            )
        }
    }
}

/// How the head is held against the horizon. A dot on the rim is where it is turned to.
pub fn horizon(l: &Look, pose: Option<&Pose>) -> El {
    const D: f32 = 168.0;
    /// Points for a degree of pitch.
    const DEGREE: f32 = 2.0;
    let quick = Spring::new(0.16, 0.0);
    let a = pose.map(|p| p.euler_deg).unwrap_or_default();
    let turned = pose.map_or(0.0, |p| p.relative_deg.yaw as f32).to_radians();
    let (sky, ground) = (l.accent.alpha(0.30), l.ink.alpha(0.06));
    let (line, rung) = (l.ink.alpha(0.75), l.ink.alpha(0.30));

    // One shape, larger than the disc, that turns and slides under it.
    let world = canvas_with(move |[w, h], _| {
        let (cx, cy) = (w / 2.0, h / 2.0);
        let mut s = Shape::new().rect([0.0, 0.0, w, cy], sky).rect([0.0, cy, w, cy], ground).line(
            [0.0, cy],
            [w, cy],
            1.25,
            LineCap::Butt,
            line,
        );
        for i in (-6..=6).filter(|i| *i != 0) {
            let y = cy - i as f32 * 10.0 * DEGREE;
            let half = if i % 3 == 0 { 26.0 } else { 14.0 };
            s = s.line([cx - half, y], [cx + half, y], 1.0, LineCap::Round, rung);
        }
        s
    });
    let size = D * 2.6;
    let slide = (a.pitch as f32).clamp(-60.0, 60.0) * DEGREE;
    let (sin, cos) = (-(a.roll as f32).to_radians()).sin_cos();
    let corner = (D - size) / 2.0;
    let world = world
        .key("world")
        .size(size, size)
        .absolute(corner, corner)
        // Down along the horizon's own upright.
        .offset(-sin * slide, cos * slide)
        .rotate(-(a.roll as f32).to_radians())
        .motion(quick);

    let mark = if pose.is_some() { l.warn } else { l.ink.alpha(0.3) };
    let center = behind(canvas_with(move |[w, h], _| {
        let (cx, cy) = (w / 2.0, h / 2.0);
        Shape::new()
            .line([cx - 34.0, cy], [cx - 12.0, cy], 2.0, LineCap::Round, mark)
            .line([cx + 12.0, cy], [cx + 34.0, cy], 2.0, LineCap::Round, mark)
            .rounded_rect([cx - 2.0, cy - 2.0, 4.0, 4.0], 2.0, mark)
    }))
    .key("center");

    let (rim, dot) = (D / 2.0 + 9.0, 7.0);
    let at = |r: f32| r + rim * turned.sin() - dot / 2.0;
    let up = |r: f32| r - rim * turned.cos() - dot / 2.0;
    el().key("horizon")
        .role("img")
        .label(format!("Yaw {:.0}, pitch {:.0}, roll {:.0} degrees", a.yaw, a.pitch, a.roll))
        .size(D + 26.0, D + 26.0)
        .center()
        .child(
            el().key("disc")
                .size(D, D)
                .radius(D / 2.0)
                .fill(l.card)
                .clip_rounded(D / 2.0)
                .opacity(if pose.is_some() { 1.0 } else { 0.4 })
                .children(pose.is_some().then_some(world))
                .child(center),
        )
        .children(pose.is_some().then(|| {
            el().key("turned")
                .size(dot, dot)
                .radius(dot / 2.0)
                .fill(l.warn)
                .absolute(at((D + 26.0) / 2.0), up((D + 26.0) / 2.0))
                .motion(quick)
        }))
}
