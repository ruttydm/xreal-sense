use clap::{Parser, Subcommand};
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::time::timeout;
use xreal_sense::config::AppConfig;
use xreal_sense::control::{
    AutoShutdown, DimmerMode, GlassesCommand, GlassesControlClient, GlassesState, ScreenStepResult,
    dm_to_m, execute_when_ready, parse_distance_dm, parse_screen_step, parse_size_pct,
};
use xreal_sense::daemon::run_daemon;
use xreal_sense::probe::{ProbeOptions, default_probe_port, run_probe};
use xreal_sense::profiles::{ProfileStore, apply_profile, capture_live_profile, slugify_profile_id};

#[derive(Parser)]
#[command(
    name = "xreal-sense",
    version,
    about = "Background IMU sensor & worn-detection service for XREAL 1S / One series glasses"
)]
struct Cli {
    /// Override path to Unix socket (default: $XDG_RUNTIME_DIR/xreal-sense.sock)
    #[arg(long, global = true)]
    socket: Option<PathBuf>,

    /// Override path to config.toml (default: ~/.config/xreal-sense/config.toml)
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the background daemon
    Daemon,
    /// Print current glasses sensor and worn status from the running daemon
    Status {
        /// Human-readable summary instead of JSON
        #[arg(long, short = 'H')]
        human: bool,
        /// Pretty-print JSON output
        #[arg(long)]
        pretty: bool,
    },
    /// Stream live JSON lines (or human readout) from the running daemon
    Watch {
        /// Target update rate in Hz (0 for events only)
        #[arg(long)]
        rate: Option<f64>,
        /// Only emit discrete events (connected, disconnected, worn_changed, ...)
        #[arg(long)]
        events_only: bool,
        /// Live human-readable single-line readout instead of JSON lines
        #[arg(long, short = 'H')]
        human: bool,
    },
    /// Zero the relative yaw/pitch/roll orientation reference on the running daemon
    Recenter,
    /// Reset online gyro bias estimation on the running daemon
    Recalibrate,
    /// Read or update configuration (`xreal-sense config [get|set]`)
    Config {
        #[command(subcommand)]
        action: Option<ConfigCmd>,
    },
    /// Query or safely control XREAL 1S hardware settings over TCP port 52999
    Glasses {
        #[command(subcommand)]
        action: GlassesCmd,
    },
    /// Manage named presets (optics, spatial mode, display & automation)
    Profile {
        #[command(subcommand)]
        action: ProfileCmd,
    },
    /// Read-only live diagnostic probe directly against the glasses' TCP stream
    Probe {
        /// Capture duration in seconds
        #[arg(long, short = 'd', default_value_t = 5.0)]
        duration: f64,
        /// Optional explicit glasses IPv4 (default: auto-discover USB vendor 3318)
        #[arg(long)]
        host: Option<Ipv4Addr>,
        /// TCP port (default: 52998)
        #[arg(long, default_value_t = default_probe_port())]
        port: u16,
        /// Also passively listen on port 52999 (strictly read-only, 0 bytes written)
        #[arg(long)]
        sniff_control: bool,
        /// Optional file path to save raw TCP bytes for offline inspection
        #[arg(long)]
        raw_dump: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ConfigCmd {
    /// Print effective configuration as TOML (default) or JSON
    Get {
        /// Output JSON instead of TOML
        #[arg(long)]
        json: bool,
    },
    /// Update a config key, save config.toml, and hot-reload the running daemon
    Set {
        /// Dotted key (e.g. worn.off_delay_secs, idle.inhibit_while_worn, worn.preset)
        key: String,
        /// New value (boolean, number, or preset name)
        value: String,
    },
}

#[derive(Subcommand)]
enum GlassesCmd {
    /// Query live XREAL 1S hardware settings and device info over port 52999
    Status {
        /// Human-readable summary instead of JSON
        #[arg(long, short = 'H')]
        human: bool,
        /// Pretty-print JSON output
        #[arg(long)]
        pretty: bool,
    },
    /// Set one allowlisted glasses hardware setting
    Set {
        /// Setting: brightness, dimmer, color-temp, size, distance, ultrawide, stabilizer, mode-3d, auto-shutdown, proximity-sleep
        setting: String,
        /// Target value (e.g. 0..9, clear|shade|theater, 0..8, 80..130 (% size), 1..10 (m distance), on|off, 30s|5m|10m|20m|1h|never)
        value: String,
        /// Show Omarchy native OSD feedback after applying (brightness / dimmer / size / distance)
        #[arg(long)]
        osd: bool,
    },
    /// Step a numeric glasses setting cleanly (ideal for keyboard brightness keys)
    Step {
        /// Setting: brightness, dimmer, size (5 % steps) or distance (0.5 m steps)
        setting: String,
        /// Direction/target: up, down, min, max, or an amount (brightness +1, size -10, distance +0.1)
        #[arg(allow_negative_numbers = true)]
        direction: String,
        /// Show Omarchy native OSD feedback
        #[arg(long)]
        osd: bool,
    },
    /// Recenter the glasses' X1 spatial screen and host relative pose
    Recenter,
}

#[derive(Subcommand)]
enum ProfileCmd {
    /// List saved profiles
    List {
        /// Output JSON instead of a human-readable summary
        #[arg(long)]
        json: bool,
    },
    /// Capture current live glasses, display, and automation settings as a named profile
    Save {
        /// Display name for the profile (e.g. "Current", "Theater", "Deep Work")
        name: String,
        /// Optional short description
        #[arg(long, short = 'd', default_value = "")]
        description: String,
        /// Optional explicit slug ID (default: derived from name)
        #[arg(long)]
        id: Option<String>,
    },
    /// Apply a saved profile (only writes changed hardware/display settings)
    Apply {
        /// Profile ID or name
        id: String,
    },
    /// Delete a saved profile
    Delete {
        /// Profile ID
        id: String,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    let cfg_path = cli
        .config
        .clone()
        .unwrap_or_else(AppConfig::default_config_path);

    let mut cfg = match AppConfig::load(cli.config.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("xreal-sense: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(sock) = cli.socket {
        cfg.daemon.socket_path = Some(sock);
    }
    let sock_path = cfg.resolved_socket_path();

    let res = match cli.command {
        Commands::Daemon => run_daemon(cfg, cli.config).await,
        Commands::Status { human, pretty } => cmd_status(&sock_path, human, pretty).await,
        Commands::Watch {
            rate,
            events_only,
            human,
        } => cmd_watch(&sock_path, rate, events_only, human).await,
        Commands::Recenter => cmd_simple(&sock_path, "recenter").await,
        Commands::Recalibrate => cmd_simple(&sock_path, "recalibrate").await,
        Commands::Config { action } => cmd_config(action, &mut cfg, &cfg_path, &sock_path).await,
        Commands::Glasses { action } => cmd_glasses(action, &cfg, &sock_path).await,
        Commands::Profile { action } => cmd_profile(action, &mut cfg, &cfg_path, &sock_path).await,
        Commands::Probe {
            duration,
            host,
            port,
            sniff_control,
            raw_dump,
        } => {
            run_probe(ProbeOptions {
                duration_secs: duration,
                host,
                port,
                sniff_control,
                raw_dump,
            })
            .await
        }
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xreal-sense: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn connect_daemon(sock_path: &PathBuf) -> Result<UnixStream, String> {
    timeout(Duration::from_secs(2), UnixStream::connect(sock_path))
        .await
        .map_err(|_| format!("Timed out connecting to {}", sock_path.display()))?
        .map_err(|e| {
            format!(
                "Cannot connect to daemon at {} ({e}). Is xreal-sense.service running?",
                sock_path.display()
            )
        })
}

async fn cmd_status(sock_path: &PathBuf, human: bool, pretty: bool) -> Result<(), String> {
    let stream = connect_daemon(sock_path).await?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    timeout(Duration::from_secs(2), reader.read_line(&mut line))
        .await
        .map_err(|_| "Timed out reading status from daemon".to_string())?
        .map_err(|e| format!("Read error: {e}"))?;

    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err("Daemon closed connection without returning status".to_string());
    }

    if human {
        let v: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON: {e}"))?;
        print_human_status(&v);
    } else if pretty {
        let v: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON: {e}"))?;
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
    } else {
        println!("{trimmed}");
    }
    Ok(())
}

async fn cmd_watch(
    sock_path: &PathBuf,
    rate: Option<f64>,
    events_only: bool,
    human: bool,
) -> Result<(), String> {
    let stream = connect_daemon(sock_path).await?;
    let (r, mut w) = stream.into_split();
    let mut reader = BufReader::new(r);

    if events_only || rate.is_some() {
        let sub = serde_json::json!({
            "cmd": "subscribe",
            "events_only": events_only,
            "rate_hz": rate,
        });
        let payload = format!("{sub}\n");
        w.write_all(payload.as_bytes())
            .await
            .map_err(|e| format!("Write error: {e}"))?;
    }

    let mut line = String::new();
    let mut stdout = std::io::stdout();
    loop {
        line.clear();
        let n = tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            res = reader.read_line(&mut line) => res.map_err(|e| format!("Read error: {e}"))?,
        };
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if human {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                match v["type"].as_str() {
                    Some("ack") => continue,
                    Some("event") => {
                        println!(
                            "\n[event] {} worn={} detail={}",
                            v["event"].as_str().unwrap_or("?"),
                            v["worn"].as_str().unwrap_or("-"),
                            v["detail"].as_str().unwrap_or("-"),
                        );
                    }
                    Some("state") => {
                        print_human_inline(&v);
                        let _ = stdout.flush();
                    }
                    _ => {}
                }
            }
        } else {
            // Skip internal subscribe ack when streaming NDJSON so every output line is state/event.
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if v["type"].as_str() == Some("ack") {
                    continue;
                }
            }
            if writeln!(stdout, "{trimmed}").is_err() {
                break; // broken pipe
            }
            let _ = stdout.flush();
        }
    }
    if human {
        println!();
    }
    Ok(())
}

async fn cmd_simple(sock_path: &PathBuf, cmd: &str) -> Result<(), String> {
    let stream = connect_daemon(sock_path).await?;
    let (r, mut w) = stream.into_split();
    let mut reader = BufReader::new(r);

    let req = format!("{{\"cmd\":\"{cmd}\"}}\n");
    w.write_all(req.as_bytes())
        .await
        .map_err(|e| format!("Write error: {e}"))?;

    let mut line = String::new();
    for _ in 0..8 {
        line.clear();
        let n = timeout(Duration::from_secs(2), reader.read_line(&mut line))
            .await
            .map_err(|_| "Timed out waiting for daemon ack".to_string())?
            .map_err(|e| format!("Read error: {e}"))?;
        if n == 0 {
            break;
        }
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
            if v["type"].as_str() == Some("ack") && v["cmd"].as_str() == Some(cmd) {
                if v["ok"].as_bool() == Some(true) {
                    println!("{{\"ok\":true,\"cmd\":\"{cmd}\"}}");
                    return Ok(());
                }
                return Err(v["error"]
                    .as_str()
                    .unwrap_or("command failed")
                    .to_string());
            }
        }
    }
    Err("Did not receive ack from daemon".to_string())
}

async fn try_notify_daemon(sock_path: &PathBuf, cmd: &str) -> bool {
    let Ok(stream) = connect_daemon(sock_path).await else {
        return false;
    };
    let (r, mut w) = stream.into_split();
    let mut reader = BufReader::new(r);
    let req = format!("{{\"cmd\":\"{cmd}\"}}\n");
    if w.write_all(req.as_bytes()).await.is_err() {
        return false;
    }
    let mut line = String::new();
    for _ in 0..8 {
        line.clear();
        match timeout(Duration::from_secs(1), reader.read_line(&mut line)).await {
            Ok(Ok(n)) if n > 0 => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                    if v["type"].as_str() == Some("ack") && v["cmd"].as_str() == Some(cmd) {
                        return v["ok"].as_bool() == Some(true);
                    }
                }
            }
            _ => break,
        }
    }
    false
}

async fn cmd_config(
    action: Option<ConfigCmd>,
    cfg: &mut AppConfig,
    cfg_path: &std::path::Path,
    sock_path: &PathBuf,
) -> Result<(), String> {
    match action {
        None | Some(ConfigCmd::Get { json: false }) => {
            let s = toml::to_string_pretty(cfg)
                .map_err(|e| format!("Failed to serialize config: {e}"))?;
            print!("{s}");
            Ok(())
        }
        Some(ConfigCmd::Get { json: true }) => {
            let s = serde_json::to_string(cfg)
                .map_err(|e| format!("Failed to serialize config: {e}"))?;
            println!("{s}");
            Ok(())
        }
        Some(ConfigCmd::Set { key, value }) => {
            cfg.set_key(&key, &value)?;
            cfg.save(cfg_path)?;
            // The config no longer matches the applied profile, so stop marking it active.
            let store_path = ProfileStore::default_path();
            if let Ok(mut store) = ProfileStore::load(&store_path) {
                if store.active.take().is_some() {
                    let _ = store.save(&store_path);
                }
            }
            let reloaded = try_notify_daemon(sock_path, "reload_config").await;
            let out = serde_json::json!({
                "ok": true,
                "key": key,
                "value": value,
                "reloaded": reloaded,
                "config": cfg,
            });
            println!("{out}");
            Ok(())
        }
    }
}

fn brightness_to_pct(level: u8, max_level: u8) -> u8 {
    let steps = (max_level as u32) + 1;
    let pct = (((level as u32) + 1) * 100 + steps / 2) / steps;
    pct.clamp(10, 100) as u8
}

async fn show_brightness_osd(level: u8, max_level: u8) {
    let pct = brightness_to_pct(level, max_level);
    spawn_detached("omarchy", &["osd", "-i", "brightness", "-p", &pct.to_string()]);
}

async fn show_dimmer_osd(mode: DimmerMode) {
    let (label, pct) = match mode {
        DimmerMode::Clear => ("XREAL Dimmer: Clear", "33"),
        DimmerMode::Shade => ("XREAL Dimmer: Shade", "67"),
        DimmerMode::Theater => ("XREAL Dimmer: Theater", "100"),
    };
    spawn_detached("omarchy", &["osd", "-i", "brightness", "-m", label, "-p", pct]);
}

/// Default hotkey step for the spatial screen size (percent) and distance (decimetres).
const SIZE_STEP_PCT: i32 = 5;
const DISTANCE_STEP_DM: i32 = 5;

/// Size / distance OSD, with a bar for where the value sits between its limits when known.
fn show_screen_osd(label: &str, step: Option<ScreenStepResult>) {
    let mut args = vec!["osd", "-i", "display", "-m", label];
    let pct = step.map(|r| {
        let span = r.max.saturating_sub(r.min).max(1) as u32;
        let pos = r.value.clamp(r.min, r.max) - r.min;
        (pos as u32 * 100 / span).to_string()
    });
    if let Some(ref p) = pct {
        args.extend(["-p", p.as_str()]);
    }
    spawn_detached("omarchy", &args);
}

/// Start a helper without waiting for it, so OSD rendering never blocks the next key repeat.
fn spawn_detached(prog: &str, args: &[&str]) {
    let _ = std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

struct CtrlLock(Option<std::fs::File>);

impl Drop for CtrlLock {
    fn drop(&mut self) {
        if let Some(ref f) = self.0 {
            use std::os::unix::io::AsRawFd;
            unsafe {
                libc::flock(f.as_raw_fd(), libc::LOCK_UN);
            }
        }
    }
}

/// Serialize concurrent hardware step commands (e.g. holding down a keyboard brightness key)
/// so rapid key repeats step cleanly without racing on read-modify-write.
fn acquire_ctrl_lock() -> CtrlLock {
    open_ctrl_lock(libc::LOCK_EX).unwrap_or(CtrlLock(None))
}

/// For key-repeat steps: wait briefly for the lock, otherwise drop this repeat. A held key then
/// coalesces into the steps the glasses can actually keep up with instead of a backlog that
/// keeps stepping after the key is released.
fn try_ctrl_lock(wait: std::time::Duration) -> Option<CtrlLock> {
    let deadline = std::time::Instant::now() + wait;
    loop {
        if let Some(l) = open_ctrl_lock(libc::LOCK_EX | libc::LOCK_NB) {
            return Some(l);
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
}

fn open_ctrl_lock(op: libc::c_int) -> Option<CtrlLock> {
    use std::os::unix::io::AsRawFd;
    let dir = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = dir.join("xreal-sense-ctrl.lock");
    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
    {
        let rc = unsafe { libc::flock(file.as_raw_fd(), op) };
        if rc != 0 {
            return None;
        }
        return Some(CtrlLock(Some(file)));
    }
    // Can't open the lock file at all: run unserialized rather than refuse to work.
    Some(CtrlLock(None))
}

fn parse_bool_arg(val: &str) -> Result<bool, String> {
    match val.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "on" | "yes" | "3d" | "sbs" => Ok(true),
        "false" | "0" | "off" | "no" | "2d" => Ok(false),
        _ => Err(format!("invalid boolean value '{val}'")),
    }
}

async fn cmd_glasses(
    action: GlassesCmd,
    cfg: &AppConfig,
    sock_path: &PathBuf,
) -> Result<(), String> {
    match action {
        GlassesCmd::Status { human, pretty } => {
            let _lock = acquire_ctrl_lock();
            let state = match GlassesControlClient::connect_discovered().await {
                Ok(mut client) => client.query_state().await,
                Err(_) => GlassesState::default(),
            };
            if human {
                print_human_glasses(&state);
            } else if pretty {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&state).unwrap_or_else(|_| "{}".into())
                );
            } else {
                println!(
                    "{}",
                    serde_json::to_string(&state).unwrap_or_else(|_| "{}".into())
                );
            }
            Ok(())
        }
        GlassesCmd::Set {
            setting,
            value,
            osd,
        } => {
            if !cfg.glasses_control.enabled {
                return Err(
                    "glasses_control is disabled in config.toml ([glasses_control] enabled = false)"
                        .into(),
                );
            }
            let _lock = acquire_ctrl_lock();
            let key = setting.trim().to_ascii_lowercase();
            let cmd = match key.as_str() {
                "brightness" => {
                    let v = value
                        .trim()
                        .parse::<u8>()
                        .map_err(|_| format!("invalid brightness '{value}' (expected 0..=9)"))?;
                    GlassesCommand::Brightness(v)
                }
                "dimmer" | "dimming" | "ec" => {
                    let m = DimmerMode::parse_str(&value).ok_or_else(|| {
                        format!("invalid dimmer '{value}' (expected clear, shade, theater, or 0..2)")
                    })?;
                    GlassesCommand::Dimmer(m)
                }
                "color-temp" | "color_temp" | "colortemp" => {
                    let v = value
                        .trim()
                        .parse::<u8>()
                        .map_err(|_| format!("invalid color-temp '{value}' (expected 0..=8)"))?;
                    GlassesCommand::ColorTemp(v)
                }
                "size" | "screen-size" | "screen_size" => {
                    GlassesCommand::ScreenSize(parse_size_pct(&value)?)
                }
                "distance" | "screen-distance" | "screen_distance" => {
                    GlassesCommand::ScreenDistance(parse_distance_dm(&value)?)
                }
                "ultrawide" | "ultra-wide" => GlassesCommand::UltraWide(parse_bool_arg(&value)?),
                "stabilizer" | "eis" => GlassesCommand::Stabilizer(parse_bool_arg(&value)?),
                "mode-3d" | "mode_3d" | "3d" => GlassesCommand::Mode3d(parse_bool_arg(&value)?),
                "auto-shutdown" | "auto_shutdown" | "sleep" => {
                    let l = AutoShutdown::parse_str(&value).ok_or_else(|| {
                        format!(
                            "invalid auto-shutdown '{value}' (expected 30s, 5m, 10m, 20m, 1h, or never)"
                        )
                    })?;
                    GlassesCommand::AutoShutdown(l)
                }
                "proximity-sleep" | "proximity_sleep" | "proximity" => {
                    GlassesCommand::ProximitySleep(parse_bool_arg(&value)?)
                }
                other => {
                    return Err(format!(
                        "unknown setting '{other}' (supported: brightness, dimmer, color-temp, size, distance, ultrawide, stabilizer, mode-3d, auto-shutdown, proximity-sleep)"
                    ));
                }
            };

            // Mode switches, size and distance wait out the glasses' "busy" window after an
            // ultrawide / 3D switch instead of failing.
            execute_when_ready(cmd).await?;
            drop(_lock);
            if osd {
                match cmd {
                    GlassesCommand::Brightness(v) => show_brightness_osd(v, 9).await,
                    GlassesCommand::Dimmer(m) => show_dimmer_osd(m).await,
                    GlassesCommand::ScreenSize(pct) => {
                        show_screen_osd(&format!("XREAL size: {pct}%"), None);
                    }
                    GlassesCommand::ScreenDistance(dm) => {
                        show_screen_osd(&format!("XREAL distance: {:.1} m", dm_to_m(dm)), None);
                    }
                    _ => {}
                }
            }
            let out = serde_json::json!({
                "ok": true,
                "setting": key,
                "value": value,
            });
            println!("{out}");
            Ok(())
        }
        GlassesCmd::Step {
            setting,
            direction,
            osd,
        } => {
            if !cfg.glasses_control.enabled {
                return Err(
                    "glasses_control is disabled in config.toml ([glasses_control] enabled = false)"
                        .into(),
                );
            }
            let Some(_lock) = try_ctrl_lock(std::time::Duration::from_millis(120)) else {
                // Another step is still talking to the glasses: skip this key repeat.
                println!("{}", serde_json::json!({ "ok": true, "skipped": "busy" }));
                return Ok(());
            };
            let key = setting.trim().to_ascii_lowercase();
            let dir = direction.trim().to_ascii_lowercase();
            let mut client = GlassesControlClient::connect_discovered().await?;
            match key.as_str() {
                "brightness" => {
                    let (level, max_level) = match dir.as_str() {
                        "up" | "+1" | "+" | "inc" => client.step_brightness(1).await?,
                        "down" | "-1" | "-" | "dec" => client.step_brightness(-1).await?,
                        "max" => {
                            let (_, m) = client.get_brightness().await?;
                            client.execute(GlassesCommand::Brightness(m)).await?;
                            (m, m)
                        }
                        "min" => {
                            let (_, m) = client.get_brightness().await?;
                            client.execute(GlassesCommand::Brightness(0)).await?;
                            (0, m)
                        }
                        other => {
                            let delta = other.parse::<i8>().map_err(|_| {
                                format!("invalid step direction '{direction}' (use up, down, min, max, +1, -1)")
                            })?;
                            client.step_brightness(delta).await?
                        }
                    };
                    if osd {
                        show_brightness_osd(level, max_level).await;
                    }
                    let out = serde_json::json!({
                        "ok": true,
                        "setting": "brightness",
                        "level": level,
                        "max": max_level,
                        "percent": brightness_to_pct(level, max_level),
                    });
                    println!("{out}");
                    Ok(())
                }
                "dimmer" | "dimming" | "ec" => {
                    let mode = match dir.as_str() {
                        "up" | "+1" | "+" | "darker" => client.step_dimmer(1).await?,
                        "down" | "-1" | "-" | "lighter" | "clearer" => client.step_dimmer(-1).await?,
                        "min" | "clear" => {
                            client.execute(GlassesCommand::Dimmer(DimmerMode::Clear)).await?;
                            DimmerMode::Clear
                        }
                        "max" | "theater" => {
                            client.execute(GlassesCommand::Dimmer(DimmerMode::Theater)).await?;
                            DimmerMode::Theater
                        }
                        _ => {
                            return Err(format!(
                                "invalid step direction '{direction}' (use up, down, min, max)"
                            ));
                        }
                    };
                    if osd {
                        show_dimmer_osd(mode).await;
                    }
                    let out = serde_json::json!({
                        "ok": true,
                        "setting": "dimmer",
                        "value": mode.as_str(),
                    });
                    println!("{out}");
                    Ok(())
                }
                "size" | "screen-size" | "screen_size" => {
                    let step = parse_screen_step(&dir, SIZE_STEP_PCT, 1.0)?;
                    let r = client.step_screen_size(step).await?;
                    if osd {
                        let inches = r.diagonal_in.map(|i| format!(" · {i}\"")).unwrap_or_default();
                        show_screen_osd(&format!("XREAL size: {}%{inches}", r.value), Some(r));
                    }
                    let out = serde_json::json!({
                        "ok": true,
                        "setting": "size",
                        "percent": r.value,
                        "min": r.min,
                        "max": r.max,
                        "diagonal_in": r.diagonal_in,
                    });
                    println!("{out}");
                    Ok(())
                }
                "distance" | "screen-distance" | "screen_distance" => {
                    let step = parse_screen_step(&dir, DISTANCE_STEP_DM, 10.0)?;
                    let r = client.step_screen_distance(step).await?;
                    let meters = dm_to_m(r.value);
                    if osd {
                        show_screen_osd(&format!("XREAL distance: {meters:.1} m"), Some(r));
                    }
                    let out = serde_json::json!({
                        "ok": true,
                        "setting": "distance",
                        "meters": meters,
                        "min": dm_to_m(r.min),
                        "max": dm_to_m(r.max),
                    });
                    println!("{out}");
                    Ok(())
                }
                other => Err(format!(
                    "unsupported step setting '{other}' (supported: brightness, dimmer, size, distance)"
                )),
            }
        }
        GlassesCmd::Recenter => {
            if !cfg.glasses_control.enabled {
                return Err(
                    "glasses_control is disabled in config.toml ([glasses_control] enabled = false)"
                        .into(),
                );
            }
            let lock = acquire_ctrl_lock();
            let mut client = GlassesControlClient::connect_discovered().await?;
            client.execute(GlassesCommand::Recenter).await?;
            drop(client);
            drop(lock);
            let daemon_ok = try_notify_daemon(sock_path, "recenter").await;
            let out = serde_json::json!({
                "ok": true,
                "cmd": "recenter",
                "daemon_recentered": daemon_ok,
            });
            println!("{out}");
            Ok(())
        }
    }
}

async fn cmd_profile(
    action: ProfileCmd,
    cfg: &mut AppConfig,
    cfg_path: &std::path::Path,
    sock_path: &PathBuf,
) -> Result<(), String> {
    let store_path = ProfileStore::default_path();
    let mut store = ProfileStore::load(&store_path)?;

    match action {
        ProfileCmd::List { json } => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string(&store).unwrap_or_else(|_| "{}".into())
                );
            } else if store.profiles.is_empty() {
                println!("No profiles saved yet. Save your live settings with:");
                println!("  xreal-sense profile save \"Current\"");
            } else {
                for (id, p) in &store.profiles {
                    let marker = if store.active.as_deref() == Some(id.as_str()) {
                        "*"
                    } else {
                        " "
                    };
                    let mut chips = Vec::new();
                    if let Some(b) = p.brightness {
                        chips.push(format!("bri {b}/9"));
                    }
                    if let Some(d) = p.dimmer {
                        chips.push(d.as_str().to_string());
                    }
                    if let Some(sz) = p.screen_size_pct {
                        chips.push(format!("size {sz}%"));
                    }
                    if let Some(m) = p.screen_distance_m {
                        chips.push(format!("{m:.1} m"));
                    }
                    if let Some(uw) = p.ultrawide {
                        chips.push(if uw { "21:9".into() } else { "16:10".into() });
                    }
                    if let Some(st) = p.stabilizer {
                        chips.push(if st { "stab on".into() } else { "stab off".into() });
                    }
                    if let Some(ref sc) = p.scale {
                        chips.push(format!("{sc}x"));
                    }
                    if let Some(ref r) = p.rate {
                        chips.push(r.clone());
                    }
                    if let Some(ref th) = p.omarchy_theme {
                        chips.push(format!("theme {th}"));
                    }
                    if p.parallax_enabled == Some(true) {
                        chips.push(format!(
                            "3D {}",
                            p.parallax_style.as_deref().unwrap_or("wallpaper")
                        ));
                    }
                    println!(
                        "{marker} {id:16} {:18} [{}]{}",
                        p.name,
                        chips.join(" · "),
                        if p.description.is_empty() {
                            String::new()
                        } else {
                            format!(" — {}", p.description)
                        }
                    );
                }
            }
            Ok(())
        }
        ProfileCmd::Save {
            name,
            description,
            id,
        } => {
            let slug = id
                .map(|s| slugify_profile_id(&s))
                .unwrap_or_else(|| slugify_profile_id(&name));
            if slug.is_empty() {
                return Err("profile name must contain at least one letter or digit".into());
            }
            let live_glasses = match GlassesControlClient::connect_discovered().await {
                Ok(mut client) => Some(client.query_state().await),
                Err(_) => None,
            };
            let profile =
                capture_live_profile(name, description, cfg, live_glasses.as_ref()).await;
            store.profiles.insert(slug.clone(), profile.clone());
            store.active = Some(slug.clone());
            store.save(&store_path)?;
            let out = serde_json::json!({
                "ok": true,
                "id": slug,
                "captured_glasses": live_glasses.is_some(),
                "profile": profile,
            });
            println!("{out}");
            Ok(())
        }
        ProfileCmd::Apply { id } => {
            let resolved_id = if store.profiles.contains_key(&id) {
                id
            } else {
                let target_slug = slugify_profile_id(&id);
                store
                    .profiles
                    .iter()
                    .find(|(k, p)| {
                        **k == target_slug || p.name.eq_ignore_ascii_case(id.trim())
                    })
                    .map(|(k, _)| k.clone())
                    .ok_or_else(|| format!("profile '{id}' not found"))?
            };

            let profile = store.profiles[&resolved_id].clone();
            let applied = apply_profile(&profile, cfg, cfg_path).await?;
            let reloaded = if applied.iter().any(|s| s == "config") {
                try_notify_daemon(sock_path, "reload_config").await
            } else {
                false
            };
            store.active = Some(resolved_id.clone());
            store.save(&store_path)?;
            let out = serde_json::json!({
                "ok": true,
                "id": resolved_id,
                "name": profile.name,
                "applied": applied,
                "reloaded": reloaded,
            });
            println!("{out}");
            Ok(())
        }
        ProfileCmd::Delete { id } => {
            if store.profiles.remove(&id).is_none() {
                return Err(format!("profile '{id}' not found"));
            }
            if store.active.as_deref() == Some(id.as_str()) {
                store.active = None;
            }
            store.save(&store_path)?;
            let out = serde_json::json!({
                "ok": true,
                "deleted": id,
            });
            println!("{out}");
            Ok(())
        }
    }
}

fn print_human_glasses(st: &GlassesState) {
    if !st.connected {
        println!("XREAL Glasses: disconnected");
        return;
    }
    println!(
        "Device       : {} (HW {}, ID {})",
        st.product_name.as_deref().unwrap_or("XREAL"),
        st.hw_version.as_deref().unwrap_or("?"),
        st.serial_id.as_deref().unwrap_or("?"),
    );
    println!(
        "Firmware     : SW {} | System {} | DSP {}",
        st.sw_version.as_deref().unwrap_or("?"),
        st.system_version.as_deref().unwrap_or("?"),
        st.dsp_version.as_deref().unwrap_or("?"),
    );
    println!(
        "Optics       : brightness={}/{} | dimmer={} (raw {}) | color_temp={}/{}",
        st.brightness.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
        st.brightness_levels.map(|v| (v.saturating_sub(1)).to_string()).unwrap_or_else(|| "9".into()),
        st.dimmer.map(|d| d.as_str()).unwrap_or("?"),
        st.dimmer_raw.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
        st.color_temp.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
        st.color_temp_levels.map(|v| (v.saturating_sub(1)).to_string()).unwrap_or_else(|| "8".into()),
    );
    println!(
        "Spatial      : ultrawide={} | stabilizer={} | mode={}",
        st.ultrawide.map(|b| if b { "on" } else { "off" }).unwrap_or("?"),
        st.stabilizer.map(|b| if b { "on" } else { "off" }).unwrap_or("?"),
        st.mode_3d.map(|b| if b { "3D SBS" } else { "2D" }).unwrap_or("?"),
    );
    println!(
        "Screen       : size={}{} | distance={}",
        st.screen_size_pct.map(|v| format!("{v}%")).unwrap_or_else(|| "?".into()),
        st.screen_diagonal_in.map(|v| format!(" ({v}\")")).unwrap_or_default(),
        st.screen_distance_m.map(|v| format!("{v:.1} m")).unwrap_or_else(|| "?".into()),
    );
    println!(
        "Power/Audio  : auto_shutdown={} | proximity_sleep={} | audio={} ({}%) | X1={:.1}°C",
        st.auto_shutdown.map(|a| a.as_str()).unwrap_or("?"),
        st.proximity_sleep.map(|b| if b { "on" } else { "off" }).unwrap_or("?"),
        st.audio_protocol.as_deref().unwrap_or("?"),
        st.amp_volume_pct.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
        st.chip_temp_c.unwrap_or(0.0),
    );
}

fn print_human_status(v: &serde_json::Value) {
    let connected = v["connected"].as_bool().unwrap_or(false);
    if !connected {
        println!("XREAL Sense: disconnected");
        return;
    }
    let dev = &v["device"];
    println!(
        "Device : {} ({}:{}) on {} ({}) -> {} ({:.1} Hz)",
        dev["product"].as_str().unwrap_or("XREAL"),
        dev["vendor_id"].as_str().unwrap_or("?"),
        dev["product_id"].as_str().unwrap_or("?"),
        dev["interface"].as_str().unwrap_or("?"),
        dev["driver"].as_str().unwrap_or("?"),
        dev["peer"].as_str().unwrap_or("?"),
        dev["imu_hz"].as_f64().unwrap_or(0.0),
    );
    let worn = &v["worn"];
    println!(
        "Worn   : {} (source={}, confidence={:.0}%)",
        worn["state"].as_str().unwrap_or("unknown"),
        worn["source"].as_str().unwrap_or("none"),
        worn["confidence"].as_f64().unwrap_or(0.0) * 100.0,
    );
    if let Some(m) = worn["motion"].as_object() {
        println!(
            "Motion : gyro_rms={:.4} rad/s  accel_std={:.4} m/s²  excursion={:.2}°/s  still={:.1}s",
            m.get("gyro_rms").and_then(|x| x.as_f64()).unwrap_or(0.0),
            m.get("accel_std").and_then(|x| x.as_f64()).unwrap_or(0.0),
            m.get("angle_excursion_deg")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0),
            m.get("still_secs").and_then(|x| x.as_f64()).unwrap_or(0.0),
        );
    }
    if let Some(p) = v["pose"].as_object() {
        let e = &p["euler_deg"];
        let r = &p["relative_deg"];
        println!(
            "Pose   : yaw={:+6.1}° pitch={:+6.1}° roll={:+6.1}°  (rel: {:+6.1}°, {:+6.1}°, {:+6.1}°)  temp={:.1}°C  cal={}",
            e["yaw"].as_f64().unwrap_or(0.0),
            e["pitch"].as_f64().unwrap_or(0.0),
            e["roll"].as_f64().unwrap_or(0.0),
            r["yaw"].as_f64().unwrap_or(0.0),
            r["pitch"].as_f64().unwrap_or(0.0),
            r["roll"].as_f64().unwrap_or(0.0),
            p.get("temperature_c").and_then(|x| x.as_f64()).unwrap_or(0.0),
            p.get("calibrated").and_then(|x| x.as_bool()).unwrap_or(false),
        );
    }
}

fn print_human_inline(v: &serde_json::Value) {
    if !v["connected"].as_bool().unwrap_or(false) {
        print!("\rdisconnected                                                                    ");
        return;
    }
    let worn = v["worn"]["state"].as_str().unwrap_or("?");
    let e = &v["pose"]["euler_deg"];
    let hz = v["device"]["imu_hz"].as_f64().unwrap_or(0.0);
    let gyro_rms = v["worn"]["motion"]["gyro_rms"].as_f64().unwrap_or(0.0);
    print!(
        "\r{:8} | yaw {:+6.1}° pitch {:+6.1}° roll {:+6.1}° | rms {:.4} | {:6.1} Hz   ",
        worn,
        e["yaw"].as_f64().unwrap_or(0.0),
        e["pitch"].as_f64().unwrap_or(0.0),
        e["roll"].as_f64().unwrap_or(0.0),
        gyro_rms,
        hz,
    );
}
