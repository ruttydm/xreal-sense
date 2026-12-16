//! Desktop integration actions triggered on take-off and put-on transitions.
//!
//! Integrates cleanly with existing `~/.local/bin/xreal`, Omarchy (`omarchy system lock`,
//! `omarchy-hyprland-toggle-enabled`), and MPRIS media players (`playerctl`, falling back
//! to `busctl --user` if `playerctl` is not installed).

use crate::config::{PutOnActions, TakeOffActions};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

const CMD_TIMEOUT: Duration = Duration::from_secs(5);

/// Execute configured take-off actions in safe order:
/// 1. Pause media
/// 2. Turn laptop screen on (so the laptop display is ready on wake/unlock)
/// 3. Lock the screen
///
/// Returns the names of actions that were executed.
pub async fn run_take_off_actions(cfg: &TakeOffActions) -> Vec<String> {
    let mut ran = Vec::new();

    if cfg.pause_media {
        if pause_all_media().await {
            ran.push("pause_media".to_string());
        }
    }

    if cfg.laptop_screen_on && !cfg.laptop_on_command.is_empty() {
        if run_cmd(&cfg.laptop_on_command).await {
            ran.push("laptop_screen_on".to_string());
        }
    }

    if cfg.lock_screen && !cfg.lock_command.is_empty() {
        if run_cmd(&cfg.lock_command).await {
            ran.push("lock_screen".to_string());
        }
    }

    ran
}

/// Execute configured put-on actions:
/// Turn the laptop screen off if `xreal` auto mode is enabled and mirror mode is off.
pub async fn run_put_on_actions(cfg: &PutOnActions) -> Vec<String> {
    let mut ran = Vec::new();

    if cfg.laptop_screen_off_if_auto && !cfg.laptop_off_command.is_empty() {
        if xreal_auto_enabled() && !is_mirror_enabled().await {
            if run_cmd(&cfg.laptop_off_command).await {
                ran.push("laptop_screen_off".to_string());
            }
        }
    }

    ran
}

/// Mirrors `~/.local/bin/xreal`'s `auto_enabled()` helper: reads `$XDG_STATE_HOME/xreal/auto`,
/// defaulting to `on` if absent.
pub fn xreal_auto_enabled() -> bool {
    let state_dir = env::var("XDG_STATE_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
            PathBuf::from(home).join(".local").join("state")
        });
    let path = state_dir.join("xreal").join("auto");
    match fs::read_to_string(path) {
        Ok(val) => val.trim() == "on",
        Err(_) => true,
    }
}

async fn is_mirror_enabled() -> bool {
    let res = timeout(
        CMD_TIMEOUT,
        Command::new("omarchy-hyprland-toggle-enabled")
            .arg("internal-monitor-mirror")
            .status(),
    )
    .await;
    matches!(res, Ok(Ok(status)) if status.success())
}

/// Pause all active media players. Tries `playerctl -a pause` first; if `playerctl` is absent,
/// pauses every `org.mpris.MediaPlayer2.*` bus name via `busctl --user`.
async fn pause_all_media() -> bool {
    match timeout(CMD_TIMEOUT, Command::new("playerctl").args(["-a", "pause"]).status()).await {
        Ok(Ok(st)) if st.success() => return true,
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(Ok(_)) => {
            // playerctl exists, probably no active players; treat as handled.
            return true;
        }
        _ => {}
    }

    // Fallback: pause all MPRIS2 players over the session D-Bus using `busctl --user`.
    let list = timeout(
        CMD_TIMEOUT,
        Command::new("busctl")
            .args(["--user", "list", "--no-legend", "--acquired"])
            .output(),
    )
    .await;

    let Ok(Ok(out)) = list else {
        return false;
    };
    if !out.status.success() {
        return false;
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut paused_any = false;
    for line in stdout.lines() {
        let Some(name) = line.split_whitespace().next() else {
            continue;
        };
        if !name.starts_with("org.mpris.MediaPlayer2.") {
            continue;
        }
        let call = timeout(
            CMD_TIMEOUT,
            Command::new("busctl")
                .args([
                    "--user",
                    "call",
                    name,
                    "/org/mpris/MediaPlayer2",
                    "org.mpris.MediaPlayer2.Player",
                    "Pause",
                ])
                .status(),
        )
        .await;
        if matches!(call, Ok(Ok(st)) if st.success()) {
            paused_any = true;
        }
    }
    paused_any
}

async fn run_cmd(argv: &[String]) -> bool {
    let Some((prog, args)) = argv.split_first() else {
        return false;
    };
    match timeout(CMD_TIMEOUT, Command::new(prog).args(args).status()).await {
        Ok(Ok(status)) => {
            if !status.success() {
                eprintln!(
                    "xreal-sense: action `{}` exited with {}",
                    argv.join(" "),
                    status
                );
            }
            status.success()
        }
        Ok(Err(e)) => {
            eprintln!("xreal-sense: failed to spawn `{}`: {e}", argv.join(" "));
            false
        }
        Err(_) => {
            eprintln!("xreal-sense: action `{}` timed out", argv.join(" "));
            false
        }
    }
}
