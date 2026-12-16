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
use xreal_sense::daemon::run_daemon;
use xreal_sense::probe::{ProbeOptions, default_probe_port, run_probe};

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
    /// Print effective configuration as TOML
    Config,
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

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();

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
        Commands::Daemon => run_daemon(cfg).await,
        Commands::Status { human, pretty } => cmd_status(&sock_path, human, pretty).await,
        Commands::Watch {
            rate,
            events_only,
            human,
        } => cmd_watch(&sock_path, rate, events_only, human).await,
        Commands::Recenter => cmd_simple(&sock_path, "recenter").await,
        Commands::Recalibrate => cmd_simple(&sock_path, "recalibrate").await,
        Commands::Config => {
            match toml::to_string_pretty(&cfg) {
                Ok(s) => {
                    print!("{s}");
                    Ok(())
                }
                Err(e) => Err(format!("Failed to serialize config: {e}")),
            }
        }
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
