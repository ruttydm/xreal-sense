//! The panel's state, and everything that can be done to it.
//!
//! A change shows at once, goes out as a [`Command`], and is then replaced by what the source
//! itself says. If it failed, that puts the control back.

use rune::{LiveRegion, TextEdit, Tx};

use crate::model::{Config, Display, Glasses, Live, Profiles, Sensitivity, on_off};
use crate::system::{Answer, Command, First, GLIDE, HIDDEN_HZ, MOVING_HZ, QUIET_HZ, REPLUG, Source, System};
use crate::theme::{Look, Palette};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Glasses,
    Desktop,
    Profiles,
    Automation,
    Sensors,
}

impl Tab {
    pub const ALL: [Self; 5] = [Self::Glasses, Self::Desktop, Self::Profiles, Self::Automation, Self::Sensors];

    pub fn name(self) -> &'static str {
        match self {
            Self::Glasses => "Glasses",
            Self::Desktop => "Desktop",
            Self::Profiles => "Profiles",
            Self::Automation => "Automation",
            Self::Sensors => "Sensors",
        }
    }

    /// `--tab`, with the names the Qt panel had.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "glasses" | "optics" => Self::Glasses,
            "desktop" | "display" | "parallax" => Self::Desktop,
            "profiles" | "profile" => Self::Profiles,
            "sense" | "automation" => Self::Automation,
            "sensors" | "telemetry" | "info" => Self::Sensors,
            _ => return None,
        })
    }
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    until: f64,
}

/// Where commands go.
pub enum Out {
    System(System),
    /// Scenes and tests change nothing.
    Kept(Vec<Command>),
}

pub struct State {
    pub tab: Tab,
    pub look: Look,
    pub glasses: Option<Glasses>,
    pub display: Option<Display>,
    pub config: Option<Config>,
    pub profiles: Option<Profiles>,
    /// `None` while the daemon doesn't answer.
    pub live: Option<Live>,
    /// Mode changes that the glasses are still busy with.
    pub replugging: u32,
    pub toast: Option<Toast>,
    pub name: TextEdit,
    pub note: TextEdit,
    /// The profile whose deletion waits for a second click.
    pub deleting: Option<String>,
    pub out: Out,
    hidden: bool,
}

impl State {
    pub fn new(first: First, out: Out, tab: Tab) -> Self {
        let mut s = Self {
            tab,
            look: Look::new(first.palette.unwrap_or_default()),
            glasses: None,
            display: None,
            config: None,
            profiles: None,
            // Said to be missing only once the socket has been tried.
            live: Some(Live::default()),
            replugging: 0,
            toast: None,
            name: TextEdit::new(""),
            note: TextEdit::new(""),
            deleting: None,
            out,
            hidden: false,
        };
        for answer in first.answers {
            s.learn(answer);
        }
        s
    }

    // What comes in. Each says whether it changed anything that shows.

    pub fn learn(&mut self, answer: Answer) -> bool {
        fn put<T: PartialEq>(slot: &mut Option<T>, new: T) -> bool {
            let changed = slot.as_ref() != Some(&new);
            *slot = Some(new);
            changed
        }
        match answer {
            Answer::Glasses(g) => put(&mut self.glasses, g),
            Answer::Display(d) => put(&mut self.display, d),
            Answer::Config(c) => put(&mut self.config, c),
            Answer::Profiles(p) => put(&mut self.profiles, p),
        }
    }

    pub fn hear(&mut self, live: Option<Live>) -> bool {
        let shown = |l: &Option<Live>| l.as_ref().map(|l| (l.connected, l.worn.state.clone()));
        let changed = match self.tab {
            Tab::Sensors => self.live != live,
            _ => shown(&self.live) != shown(&live),
        };
        self.live = live;
        changed && !self.hidden
    }

    pub fn set_palette(&mut self, palette: Palette, tx: &mut Tx) -> bool {
        let changed = self.look.palette != palette;
        if changed {
            self.look = Look::new(palette);
            tx.color_motion(rune::tok::motion::CALM);
        }
        changed
    }

    pub fn say(&mut self, text: String, error: bool, tx: &mut Tx) -> bool {
        tx.announce(text.clone(), if error { LiveRegion::Assertive } else { LiveRegion::Polite });
        self.show_toast(text, error);
        if let Some(t) = &mut self.toast {
            t.until = tx.clock() + if error { 6.0 } else { 2.6 };
            tx.wake_at(t.until);
        }
        true
    }
    pub fn show_toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast { text: text.into(), error, until: f64::INFINITY });
    }

    pub fn tick(&mut self, tx: &mut Tx) -> bool {
        let over = self.toast.as_ref().is_some_and(|t| tx.clock() >= t.until);
        if over {
            self.toast = None;
        }
        over
    }

    /// From here on changes are real. What the first read missed is asked for again.
    pub fn connect(&mut self, system: System) {
        let missing = [
            (self.glasses.is_none(), Source::Glasses),
            (self.display.is_none(), Source::Display),
            (self.config.is_none(), Source::Config),
            (self.profiles.is_none(), Source::Profiles),
        ];
        system.read(&missing.into_iter().filter(|(is, _)| *is).map(|(_, source)| source).collect::<Vec<_>>());
        // Pressed before the first frame was through: hardly possible, but then it counts.
        if let Out::Kept(early) = std::mem::replace(&mut self.out, Out::System(system.clone())) {
            for command in early {
                system.run(command);
            }
        }
        self.pace();
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.pace();
    }

    fn pace(&self) {
        if let Out::System(system) = &self.out {
            system.set_rate(match (self.hidden, self.tab) {
                (true, _) => HIDDEN_HZ,
                (false, Tab::Sensors) => MOVING_HZ,
                _ => QUIET_HZ,
            });
        }
    }

    // What to know.

    pub fn plugged_in(&self) -> bool {
        self.glasses.as_ref().is_some_and(|g| g.connected)
    }
    pub fn control_allowed(&self) -> bool {
        self.flag("glasses_control.enabled") != Some(false)
    }
    /// Whether the settings in the glasses can be changed now.
    pub fn in_reach(&self) -> bool {
        self.plugged_in() && self.control_allowed()
    }
    pub fn flag(&self, key: &str) -> Option<bool> {
        self.config.as_ref()?.flag(key)
    }
    pub fn number(&self, key: &str) -> Option<f64> {
        self.config.as_ref()?.number(key)
    }

    // What to do.

    fn run(&mut self, command: Command) {
        let replugs = command.replugs();
        let added = match &mut self.out {
            Out::System(system) => system.run(command),
            Out::Kept(kept) => {
                kept.push(command);
                true
            }
        };
        if replugs && added {
            self.replugging += 1;
        }
    }

    pub fn show(&mut self, tab: Tab) {
        self.tab = tab;
        self.deleting = None;
        self.pace();
    }

    pub fn refresh(&mut self) {
        if let Out::System(system) = &self.out {
            system.read(&Source::ALL);
        }
    }

    fn set_glasses(&mut self, setting: &str, value: &str, assume: impl FnOnce(&mut Glasses)) {
        if let Some(g) = &mut self.glasses {
            assume(g);
        }
        let args = ["glasses", "set", setting, value];
        self.run(Command::new("xreal-sense", &args, &[Source::Glasses]).sets());
    }
    /// The same for a setting that makes the glasses reconnect as another display.
    fn set_mode(&mut self, setting: &str, value: &str, assume: impl FnOnce(&mut Glasses)) {
        if let Some(g) = &mut self.glasses {
            assume(g);
        }
        let args = ["glasses", "set", setting, value];
        self.run(Command::new("xreal-sense", &args, &Source::ALL).sets().settles(REPLUG));
    }

    pub fn set_brightness(&mut self, level: u32) {
        if self.glasses.as_ref().is_some_and(|g| g.brightness != Some(level)) {
            self.set_glasses("brightness", &level.to_string(), |g| g.brightness = Some(level));
        }
    }
    pub fn set_color_temp(&mut self, level: u32) {
        if self.glasses.as_ref().is_some_and(|g| g.color_temp != Some(level)) {
            self.set_glasses("color-temp", &level.to_string(), |g| g.color_temp = Some(level));
        }
    }
    /// While `done` is false a hand is still moving it, and only the panel follows.
    pub fn set_screen_size(&mut self, pct: u32, done: bool) {
        if let Some(g) = &mut self.glasses {
            let per_pct = g.screen_diagonal_in.zip(g.screen_size_pct).map(|(i, p)| i as f32 / p.max(1) as f32);
            g.screen_diagonal_in = per_pct.map(|i| (i * pct as f32).round() as u32);
            g.screen_size_pct = Some(pct);
        }
        if done {
            self.move_screen("size", &pct.to_string());
        }
    }
    pub fn set_screen_distance(&mut self, m: f64, done: bool) {
        if let Some(g) = &mut self.glasses {
            // How large that looks is for the glasses to say.
            g.screen_diagonal_in = None;
            g.screen_distance_m = Some(m);
        }
        if done {
            self.move_screen("distance", &format!("{m:.1}"));
        }
    }
    fn move_screen(&mut self, setting: &str, value: &str) {
        let args = ["glasses", "set", setting, value];
        self.run(Command::new("xreal-sense", &args, &[Source::Glasses]).sets().settles(GLIDE));
    }
    pub fn set_dimmer(&mut self, mode: &str) {
        self.set_glasses("dimmer", mode, |g| g.dimmer = Some(mode.into()));
    }
    pub fn set_stabilizer(&mut self, on: bool) {
        self.set_glasses("stabilizer", on_off(on), |g| g.stabilizer = Some(on));
    }
    pub fn set_auto_shutdown(&mut self, after: &str) {
        self.set_glasses("auto-shutdown", after, |g| g.auto_shutdown = Some(after.into()));
    }
    pub fn set_proximity_sleep(&mut self, on: bool) {
        self.set_glasses("proximity-sleep", on_off(on), |g| g.proximity_sleep = Some(on));
    }
    pub fn set_ultrawide(&mut self, on: bool) {
        self.set_mode("ultrawide", on_off(on), |g| g.ultrawide = Some(on));
    }
    pub fn set_3d(&mut self, on: bool) {
        self.set_mode("mode-3d", on_off(on), |g| g.mode_3d = Some(on));
    }

    pub fn recenter(&mut self) {
        let args: &[&str] = if self.in_reach() { &["glasses", "recenter"] } else { &["recenter"] };
        self.run(Command::new("xreal-sense", args, &[]).done("Recentered"));
    }
    pub fn recalibrate(&mut self) {
        let command = Command::new("xreal-sense", &["recalibrate"], &[]);
        self.run(command.done("Calibrating. Keep the glasses still for a moment."));
    }

    pub fn set_flag(&mut self, key: &str, on: bool) {
        self.set_config(key, if on { "true" } else { "false" }, on);
    }
    pub fn set_number(&mut self, key: &str, value: f64) {
        self.set_config(key, &value.to_string(), value);
    }
    /// Parallax depth. Each change is written to the daemon's config, so only the last of a drag is.
    pub fn set_strength(&mut self, value: f32, done: bool) {
        let value = (value as f64 * 10.0).round() / 10.0;
        if let Some(c) = &mut self.config {
            c.assume("parallax.strength", value);
        }
        if done {
            self.set_number("parallax.strength", value);
        }
    }
    pub fn set_text(&mut self, key: &str, value: &str) {
        self.set_config(key, value, value);
    }
    fn set_config(&mut self, key: &str, value: &str, assumed: impl Into<serde_json::Value>) {
        if let Some(c) = &mut self.config {
            c.assume(key, assumed);
        }
        self.run(Command::new("xreal-sense", &["config", "set", key, value], &[Source::Config]).sets());
    }
    pub fn set_sensitivity(&mut self, to: Sensitivity) {
        if let Some(c) = &mut self.config {
            c.assume("worn.still_gyro_rms", to.still_gyro_rms());
            if to == Sensitivity::Reclined {
                c.assume("worn.off_delay_secs", 8.0);
            }
        }
        let args = ["config", "set", "worn.preset", to.id()];
        self.run(Command::new("xreal-sense", &args, &[Source::Config]).sets());
    }

    fn set_display(&mut self, args: &[&str], assume: impl FnOnce(&mut Display)) {
        if let Some(d) = &mut self.display {
            assume(d);
        }
        self.run(Command::new("xreal", args, &[Source::Display]).sets());
    }
    pub fn set_laptop_screen(&mut self, on: bool) {
        self.set_display(&["laptop", on_off(on)], |d| d.laptop = Some(on_off(on).into()));
    }
    pub fn set_mirror(&mut self, on: bool) {
        self.set_display(&["mirror", on_off(on)], |d| d.mirror = Some(on_off(on).into()));
    }
    pub fn set_glasses_only(&mut self, on: bool) {
        self.set_display(&["auto", on_off(on)], |d| d.auto = Some(on_off(on).into()));
    }
    pub fn set_scale(&mut self, scale: &str) {
        self.set_display(&["scale", scale], |d| d.scale = scale.parse().ok());
    }
    pub fn set_rate(&mut self, rate: &str) {
        self.set_display(&["rate", rate], |d| d.rate_pref = Some(rate.into()));
    }

    pub fn apply_profile(&mut self, id: &str) {
        let Some(p) = &mut self.profiles else { return };
        p.active = Some(id.into());
        let done = format!("{} applied", p.name(id));
        let command = Command::new("xreal-sense", &["profile", "apply", id], &Source::ALL);
        self.run(command.done(done).settles(REPLUG));
    }
    /// Puts the settings of this moment into a profile that exists.
    pub fn update_profile(&mut self, id: &str) {
        let Some(p) = self.profiles.as_ref().and_then(|p| p.profiles.get(id)) else { return };
        let (name, note) = (if p.name.is_empty() { id.to_owned() } else { p.name.clone() }, p.description.clone());
        self.save(&name, &note, Some(id), format!("{name} updated"));
    }
    pub fn save_new_profile(&mut self) {
        let (name, note) = (self.name.text.trim().to_owned(), self.note.text.trim().to_owned());
        if name.is_empty() {
            return;
        }
        self.save(&name, &note, None, format!("{name} saved"));
        self.name = TextEdit::new("");
        self.note = TextEdit::new("");
    }
    fn save(&mut self, name: &str, note: &str, id: Option<&str>, done: String) {
        let mut args = vec!["profile", "save", name];
        if !note.is_empty() {
            args.extend(["--description", note]);
        }
        if let Some(id) = id {
            args.extend(["--id", id]);
        }
        self.run(Command::new("xreal-sense", &args, &[Source::Profiles]).done(done));
    }
    pub fn delete_profile(&mut self, id: &str) {
        self.deleting = None;
        let Some(p) = &mut self.profiles else { return };
        let done = format!("{} deleted", p.name(id));
        p.profiles.remove(id);
        self.run(Command::new("xreal-sense", &["profile", "delete", id], &[Source::Profiles]).done(done));
    }
}
