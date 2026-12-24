//! The Omarchy theme, and the colours made from it.

use rune::color::hex;
use rune::tok::TextStyle;
use rune::{Color, tok::motion};
use rune_kit::{Kit, PaletteFocus, PaletteSeed};

/// The colours taken from the theme as they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Color,
    pub deep: Color,
    pub foreground: Color,
    pub accent: Color,
    pub green: Color,
    pub yellow: Color,
    pub red: Color,
    pub blue: Color,
    pub orange: Color,
}

/// Gruvbox, for a desktop without Omarchy.
impl Default for Palette {
    fn default() -> Self {
        Self::parse("")
    }
}

impl Palette {
    pub fn read() -> Option<Self> {
        let out = std::process::Command::new("omarchy").args(["theme", "color", "--all"]).output().ok()?;
        out.status.success().then(|| Self::parse(&String::from_utf8_lossy(&out.stdout)))
    }

    /// `omarchy theme color --all`: a name and a colour on each line, with a tab between them.
    pub fn parse(all: &str) -> Self {
        let pick = |name: &str, fallback: &str| {
            let found = all.lines().filter_map(|l| l.split_once('\t')).find(|(n, _)| n.trim() == name);
            found.and_then(|(_, v)| hex(v.trim())).or_else(|| hex(fallback)).unwrap_or(Color::BLACK)
        };
        Self {
            background: pick("background", "#282828"),
            deep: pick("dark_background", "#1e1e1e"),
            foreground: pick("foreground", "#d4be98"),
            accent: pick("accent", "#7daea3"),
            green: pick("green", "#a9b665"),
            yellow: pick("yellow", "#d8a657"),
            red: pick("red", "#ea6962"),
            blue: pick("blue", "#7daea3"),
            orange: pick("orange", "#e1875c"),
        }
    }
}

/// What the views paint with. One quiet surface holds the page; cards on it are a hint of light
/// and nothing has a line around it.
pub struct Look {
    pub kit: Kit,
    pub palette: Palette,
    pub dark: bool,
    /// Around the page: the window and its sidebar.
    pub chrome: Color,
    pub page: Color,
    pub card: Color,
    /// What a choice or a slider lies in.
    pub well: Color,
    /// The chosen one in it.
    pub raised: Color,
    pub hover: Color,
    pub press: Color,
    pub ink: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

impl Look {
    pub fn new(palette: Palette) -> Self {
        let p = palette;
        let ink = p.foreground;
        let seed = PaletteSeed { bg: p.background, fg: ink, accent: p.accent };
        let mut kit = Kit::from_palette_focus(seed, PaletteFocus::Accent);
        let dark = ink.luminance() > p.background.luminance();
        let muted = kit.c.text_muted;
        let on_accent = readable_on(p.accent, [p.background, ink, Color::WHITE, Color::BLACK]);
        let well = ink.alpha(if dark { 0.09 } else { 0.08 });
        kit.c.layer_03 = well;
        kit.c.knob = Color::WHITE;
        kit.c.knob_on = Color::WHITE;
        Self {
            dark,
            chrome: p.deep,
            page: p.background,
            card: ink.alpha(if dark { 0.045 } else { 0.04 }),
            well,
            raised: if dark { p.background.mix(ink, 0.20) } else { p.background },
            hover: ink.alpha(0.05),
            press: ink.alpha(0.09),
            ink,
            muted,
            accent: p.accent,
            on_accent,
            good: p.green,
            warn: p.yellow,
            bad: p.red,
            kit,
            palette,
        }
    }
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance(), b.luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The first of `inks` that can be read on `fill`, or else the best of them.
fn readable_on(fill: Color, inks: [Color; 4]) -> Color {
    let readable = inks.into_iter().find(|ink| contrast(*ink, fill) >= 4.5);
    readable.unwrap_or_else(|| {
        inks.into_iter().max_by(|a, b| contrast(*a, fill).total_cmp(&contrast(*b, fill))).expect("four inks")
    })
}

pub const TITLE: TextStyle = TextStyle::new(14.0, 600.0);
pub const BODY: TextStyle = TextStyle::new(13.0, 450.0).lh(18.0);
pub const STRONG: TextStyle = TextStyle::new(13.0, 550.0).lh(18.0);
pub const LABEL: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0);
pub const SECTION: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
pub const NOTE: TextStyle = TextStyle::new(11.5, 420.0).lh(15.0);

/// Digits that keep their place while they change.
pub const fn digits(style: TextStyle) -> TextStyle {
    TextStyle { features: "'tnum' 1", ..style }
}

pub const GLIDE: rune::Spring = motion::SNAPPY;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_can_be_read_in_dark_and_light_themes() {
        for all in [
            "",
            "background\t#eff1f5\ndark_background\t#e3e4e8\nforeground\t#4c4f69\naccent\t#1e66f5",
            "background\t#ffffff\ndark_background\t#f5f5f5\nforeground\t#000000\naccent\t#6e6e6e",
            "background\t#000000\ndark_background\t#090909\nforeground\t#ffffff\naccent\t#8d8d8d",
        ] {
            let l = Look::new(Palette::parse(all));
            for ground in [l.page, l.chrome] {
                assert!(contrast(l.ink, ground) >= 4.5, "{all}");
                assert!(contrast(l.muted, ground) >= 3.9, "{all}: {}", contrast(l.muted, ground));
            }
            assert!(contrast(l.on_accent, l.accent) >= 4.5, "{all}");
        }
    }
}
