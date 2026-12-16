//! Main `xreal-sense` background daemon loop.
//!
//! Lifecycle:
//! - Binds `$XDG_RUNTIME_DIR/xreal-sense.sock` immediately (even when glasses are unplugged).
//! - Parks on Linux `NETLINK_ROUTE` with zero CPU when no XREAL USB Ethernet link is present.
//! - On plug-in, discovers the link by USB vendor `3318`, connects TCP to port `52998`
//!   (preferring `cdc_ncm`, falling back to `cdc_ether`), decodes IMU/Mag frames, updates
//!   Madgwick sensor fusion and worn state, broadcasts JSON lines, and triggers configured
//!   take-off / put-on desktop actions.
//! - On unplug, cleanly resets state without firing a false take-off lock, then returns to idle.

use crate::actions::{
    AudioManager, IdleManager, ParallaxManager, run_disconnect_cleanup, run_initial_worn_actions,
    run_put_on_actions, run_take_off_actions,
};
use crate::config::AppConfig;
use crate::discovery::{
    NetlinkWatcher, XrealLink, discover_links, is_xreal_usb_net_present,
};
use crate::fusion::{FusionConfig, SensorFusion};
use crate::ipc::{
    DaemonControl, DeviceInfo, EventMessage, IpcHub, PROTOCOL_VERSION, PoseSnapshot, SocketGuard,
    StateMessage, bind_socket, now_unix_ms, serve_socket,
};
use crate::protocol::{ReportType, StreamParser};
use crate::worn::{WornDetector, WornState, WornTransition};
use std::net::{SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::net::{TcpSocket, TcpStream};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;

pub async fn run_daemon(mut cfg: AppConfig, config_path: Option<PathBuf>) -> Result<(), String> {
    let sock_path = cfg.resolved_socket_path();
    let listener = bind_socket(&sock_path).await?;
    let _sock_guard = SocketGuard(sock_path.clone());

    let (hub, mut ctrl_rx) = IpcHub::new(cfg.daemon.publish_hz);
    let (shut_tx, mut shut_rx) = watch::channel(false);
    let idle = Arc::new(IdleManager::new(cfg.idle.clone()));
    let audio = Arc::new(AudioManager::new(cfg.audio.clone()));
    let parallax = Arc::new(ParallaxManager::new());
    idle.cleanup_stale().await;
    parallax.cleanup_stale().await;

    let server_handle = tokio::spawn(serve_socket(listener, hub.clone(), shut_rx.clone()));

    eprintln!(
        "xreal-sense: listening on {} (waiting for USB vendor 3318)",
        sock_path.display()
    );

    // Install graceful SIGINT / SIGTERM handler
    let shut_sig = shut_tx.clone();
    tokio::spawn(async move {
        let mut sigterm = signal(SignalKind::terminate()).ok();
        let mut sigint = signal(SignalKind::interrupt()).ok();
        tokio::select! {
            _ = async {
                if let Some(ref mut s) = sigterm { s.recv().await; } else { std::future::pending::<()>().await; }
            } => {}
            _ = async {
                if let Some(ref mut s) = sigint { s.recv().await; } else { std::future::pending::<()>().await; }
            } => {}
        }
        let _ = shut_sig.send(true);
    });

    let netlink = NetlinkWatcher::new();
    let mut backoff_ms = 250u64;

    loop {
        if *shut_rx.borrow() {
            break;
        }

        // Handle any pending control commands while disconnected (especially live config reload).
        while let Ok(cmd) = ctrl_rx.try_recv() {
            if matches!(cmd, DaemonControl::ReloadConfig) {
                reload_config_in_place(
                    &mut cfg,
                    config_path.as_deref(),
                    &idle,
                    &audio,
                    &parallax,
                    &hub,
                    None,
                )
                .await;
            }
        }

        let links = discover_links(cfg.daemon.imu_port);
        if links.is_empty() {
            backoff_ms = 250;
            // If the USB interface exists but NetworkManager hasn't finished DHCP yet,
            // wake on netlink OR a short fallback check; if completely unplugged, release any
            // lingering idle/audio ownership and park purely on netlink.
            if is_xreal_usb_net_present() {
                tokio::select! {
                    _ = shut_rx.changed() => break,
                    _ = netlink.wait_event() => {}
                    Some(cmd) = ctrl_rx.recv() => {
                        if matches!(cmd, DaemonControl::ReloadConfig) {
                            reload_config_in_place(&mut cfg, config_path.as_deref(), &idle, &audio, &parallax, &hub, None).await;
                        }
                    }
                    _ = tokio::time::sleep(Duration::from_millis(400)) => {}
                }
            } else {
                parallax.stop().await;
                let cleaned = run_disconnect_cleanup(&idle, &audio).await;
                if !cleaned.is_empty() {
                    eprintln!("xreal-sense: unplug cleanup executed: {}", cleaned.join(", "));
                }
                tokio::select! {
                    _ = shut_rx.changed() => break,
                    _ = netlink.wait_event() => {}
                    Some(cmd) = ctrl_rx.recv() => {
                        if matches!(cmd, DaemonControl::ReloadConfig) {
                            reload_config_in_place(&mut cfg, config_path.as_deref(), &idle, &audio, &parallax, &hub, None).await;
                        }
                    }
                }
            }
            continue;
        }

        // Attempt to connect to the preferred link first, falling back to alternates (e.g. cdc_ether).
        let mut connected_pair: Option<(XrealLink, TcpStream)> = None;
        for link in links {
            match connect_link(&link).await {
                Ok(stream) => {
                    connected_pair = Some((link, stream));
                    break;
                }
                Err(e) => {
                    eprintln!(
                        "xreal-sense: connect {}:{} via {} ({}) failed: {e}",
                        link.peer_ip, link.port, link.interface, link.driver
                    );
                }
            }
        }

        let Some((link, stream)) = connected_pair else {
            // Glasses are plugged in but port isn't ready yet; short capped backoff + netlink wake.
            let wait = Duration::from_millis(backoff_ms);
            backoff_ms = (backoff_ms * 2).min(2000);
            tokio::select! {
                _ = shut_rx.changed() => break,
                _ = netlink.wait_event() => { backoff_ms = 250; }
                _ = tokio::time::sleep(wait) => {}
            }
            continue;
        };

        backoff_ms = 250;
        eprintln!(
            "xreal-sense: connected to {} ({}:{}) on {} ({}) -> {}:{}",
            link.product,
            link.vendor_id,
            link.product_id,
            link.interface,
            link.driver,
            link.peer_ip,
            link.port
        );

        run_connected_session(
            &mut cfg,
            config_path.as_deref(),
            &link,
            stream,
            &hub,
            &idle,
            &audio,
            &parallax,
            &mut ctrl_rx,
            &mut shut_rx,
        )
        .await;

        eprintln!("xreal-sense: disconnected from {}", link.interface);
        hub.set_state(StateMessage::disconnected(), true);
        hub.emit_event(EventMessage::new(
            "disconnected",
            false,
            Some(WornState::Unknown),
            None,
            Some(link.interface),
        ));

        // On real physical unplug, release idle inhibit, stop parallax & restore laptop speakers immediately.
        // On a transient TCP hiccup while USB is still attached, avoid momentarily bouncing audio/parallax.
        if !is_xreal_usb_net_present() {
            parallax.stop().await;
            let cleaned = run_disconnect_cleanup(&idle, &audio).await;
            if !cleaned.is_empty() {
                eprintln!("xreal-sense: unplug cleanup executed: {}", cleaned.join(", "));
            }
        }

        // Brief pause before probing again so an intentional unplug settles cleanly.
        tokio::select! {
            _ = shut_rx.changed() => break,
            _ = tokio::time::sleep(Duration::from_millis(300)) => {}
        }
    }

    parallax.stop().await;
    if idle.release().await {
        eprintln!("xreal-sense: released idle inhibit on shutdown");
    }
    let _ = shut_tx.send(true);
    let _ = server_handle.await;
    eprintln!("xreal-sense: shutdown complete");
    Ok(())
}

async fn connect_link(link: &XrealLink) -> Result<TcpStream, std::io::Error> {
    let sock = TcpSocket::new_v4()?;
    // Bind local IP so routing deterministically uses this USB link-local interface without CAP_NET_RAW.
    let local_addr = SocketAddr::V4(SocketAddrV4::new(link.local_ip, 0));
    sock.bind(local_addr)?;
    let remote_addr = SocketAddr::V4(SocketAddrV4::new(link.peer_ip, link.port));
    let stream = timeout(Duration::from_secs(2), sock.connect(remote_addr))
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "connect timeout"))??;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

async fn reload_config_in_place(
    cfg: &mut AppConfig,
    config_path: Option<&Path>,
    idle: &Arc<IdleManager>,
    audio: &Arc<AudioManager>,
    parallax: &Arc<ParallaxManager>,
    hub: &Arc<IpcHub>,
    worn: Option<&mut WornDetector>,
) {
    match AppConfig::load(config_path) {
        Ok(next) => {
            let (connected, worn_state, currently_worn) = match worn {
                Some(w) => {
                    w.update_config(next.worn.clone());
                    let snap = w.snapshot();
                    (true, Some(snap.state), snap.worn)
                }
                None => (false, None, false),
            };
            idle.apply_config(next.idle.clone(), currently_worn).await;
            parallax.sync(&next.parallax, connected).await;
            let (prev_audio, next_audio) = audio.update_config(next.audio.clone());
            if !prev_audio && next_audio && currently_worn {
                let audio_clone = audio.clone();
                tokio::spawn(async move {
                    let ran = audio_clone.route_to_glasses().await;
                    if !ran.is_empty() {
                        eprintln!(
                            "xreal-sense: audio follow-me routed after config reload: {}",
                            ran.join(", ")
                        );
                    }
                });
            }
            hub.set_default_publish_hz(next.daemon.publish_hz);
            *cfg = next;
            eprintln!("xreal-sense: reloaded configuration");
            hub.emit_event(EventMessage::new(
                "config_reloaded",
                connected,
                worn_state,
                None,
                None,
            ));
        }
        Err(e) => {
            eprintln!("xreal-sense: config reload failed: {e}");
        }
    }
}

async fn run_connected_session(
    cfg: &mut AppConfig,
    config_path: Option<&Path>,
    link: &XrealLink,
    mut stream: TcpStream,
    hub: &Arc<IpcHub>,
    idle: &Arc<IdleManager>,
    audio: &Arc<AudioManager>,
    parallax: &Arc<ParallaxManager>,
    ctrl_rx: &mut mpsc::UnboundedReceiver<DaemonControl>,
    shut_rx: &mut watch::Receiver<bool>,
) {
    parallax.sync(&cfg.parallax, true).await;
    let mut parser = StreamParser::new();
    let mut fusion = SensorFusion::new(FusionConfig::from(&cfg.fusion));
    let mut worn = WornDetector::new(cfg.worn.clone(), now_unix_ms());

    let mut device_id: Option<u64> = None;
    let mut latest_mag: Option<[f32; 3]> = None;
    let mut latest_pose: Option<PoseSnapshot> = None;

    let mut hz_window_start = Instant::now();
    let mut hz_window_count = 0u64;
    let mut measured_hz = 0.0f64;

    // Internal broadcast cadence dynamically scales with the fastest active subscriber (up to 120 Hz),
    // while each client throttles to its own subscribed `rate_hz` and 0-listener periods skip serialization.
    let init_interval = Duration::from_secs_f64(1.0 / hub.effective_broadcast_hz());
    let mut last_publish = Instant::now() - init_interval;
    let read_timeout = Duration::from_secs_f64(cfg.daemon.read_timeout_secs.clamp(0.5, 10.0));

    let make_device = |dev_id: Option<u64>, hz: f64| DeviceInfo {
        vendor_id: link.vendor_id.clone(),
        product_id: link.product_id.clone(),
        product: link.product.clone(),
        interface: link.interface.clone(),
        driver: link.driver.clone(),
        peer: format!("{}:{}", link.peer_ip, link.port),
        device_id: dev_id,
        imu_hz: (hz * 10.0).round() / 10.0,
    };

    // Publish immediate connected state & event
    hub.set_state(
        StateMessage {
            v: PROTOCOL_VERSION,
            msg_type: "state",
            ts_ms: now_unix_ms(),
            connected: true,
            device: Some(make_device(None, 0.0)),
            worn: worn.snapshot(),
            pose: None,
        },
        true,
    );
    hub.emit_event(EventMessage::new(
        "connected",
        true,
        Some(WornState::Unknown),
        None,
        Some(format!("{}:{} ({})", link.peer_ip, link.port, link.interface)),
    ));

    let mut buf = [0u8; 8192];
    let mut last_rx = Instant::now();
    let mut watchdog = tokio::time::interval(Duration::from_secs(1));
    watchdog.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        // Handle any pending IPC control commands (recenter / recalibrate).
        while let Ok(cmd) = ctrl_rx.try_recv() {
            match cmd {
                DaemonControl::Recenter => {
                    fusion.recenter();
                    hub.emit_event(EventMessage::new(
                        "recentered",
                        true,
                        Some(worn.snapshot().state),
                        None,
                        None,
                    ));
                }
                DaemonControl::Recalibrate => {
                    fusion.recalibrate();
                    hub.emit_event(EventMessage::new(
                        "recalibrated",
                        true,
                        Some(worn.snapshot().state),
                        None,
                        None,
                    ));
                }
                DaemonControl::ReloadConfig => {
                    reload_config_in_place(
                        cfg,
                        config_path,
                        idle,
                        audio,
                        parallax,
                        hub,
                        Some(&mut worn),
                    )
                    .await;
                }
            }
        }

        let n = tokio::select! {
            biased;
            res = stream.read(&mut buf) => match res {
                Ok(0) => break, // clean EOF
                Ok(n) => {
                    last_rx = Instant::now();
                    n
                }
                Err(e) => {
                    eprintln!("xreal-sense: TCP read error on {}: {e}", link.interface);
                    break;
                }
            },
            _ = watchdog.tick() => {
                if last_rx.elapsed() >= read_timeout {
                    eprintln!(
                        "xreal-sense: stream stalled for {:.1}s on {}, reconnecting",
                        read_timeout.as_secs_f64(),
                        link.interface
                    );
                    break;
                }
                continue;
            }
            _ = shut_rx.changed() => {
                if *shut_rx.borrow() {
                    return;
                }
                continue;
            }
        };

        parser.push(&buf[..n]);
        let now_ms = now_unix_ms();
        let mut state_dirty_event = false;

        while let Some(report) = parser.next_report() {
            if device_id.is_none() && report.device_id != 0 {
                device_id = Some(report.device_id);
            }

            match report.report_type {
                ReportType::Magnetometer => {
                    latest_mag = Some(report.mag);
                }
                ReportType::Imu => {
                    hz_window_count += 1;
                    let fused = fusion.update(
                        report.hmd_time_nanos,
                        report.gyro,
                        report.accel,
                        report.temperature_c,
                    );

                    if let Some(transition) = worn.update_imu(
                        report.hmd_time_nanos,
                        fused.gyro_rad_s,
                        fused.accel_m_s2,
                        now_ms,
                    ) {
                        state_dirty_event = true;
                        handle_worn_transition(cfg, hub, idle, audio, transition);
                    }

                    latest_pose = Some(PoseSnapshot::from_fused(fused, latest_mag));
                }
                ReportType::Unknown(_) => {}
            }
        }

        let hz_elapsed = hz_window_start.elapsed().as_secs_f64();
        if hz_elapsed >= 1.0 {
            measured_hz = hz_window_count as f64 / hz_elapsed;
            hz_window_count = 0;
            hz_window_start = Instant::now();
        }

        let broadcast_interval = Duration::from_secs_f64(1.0 / hub.effective_broadcast_hz());
        if state_dirty_event || last_publish.elapsed() >= broadcast_interval {
            last_publish = Instant::now();
            hub.set_state(
                StateMessage {
                    v: PROTOCOL_VERSION,
                    msg_type: "state",
                    ts_ms: now_ms,
                    connected: true,
                    device: Some(make_device(device_id, measured_hz)),
                    worn: worn.snapshot(),
                    pose: latest_pose.clone(),
                },
                true,
            );
        }
    }
}

fn handle_worn_transition(
    cfg: &AppConfig,
    hub: &Arc<IpcHub>,
    idle: &Arc<IdleManager>,
    audio: &Arc<AudioManager>,
    transition: WornTransition,
) {
    let (prev, next, label) = match transition {
        WornTransition::InitialWorn => (WornState::Unknown, WornState::Worn, "initial_worn"),
        WornTransition::InitialNotWorn => {
            (WornState::Unknown, WornState::NotWorn, "initial_not_worn")
        }
        WornTransition::TakenOff => (WornState::Worn, WornState::NotWorn, "taken_off"),
        WornTransition::PutOn => (WornState::NotWorn, WornState::Worn, "put_on"),
    };

    eprintln!("xreal-sense: worn transition {prev:?} -> {next:?} ({label})");
    hub.emit_event(EventMessage::new(
        "worn_changed",
        true,
        Some(next),
        Some(prev),
        Some(label.to_string()),
    ));

    match transition {
        WornTransition::TakenOff => {
            let take_off_cfg = cfg.actions.on_take_off.clone();
            let hub_clone = hub.clone();
            let idle_clone = idle.clone();
            let audio_clone = audio.clone();
            tokio::spawn(async move {
                let ran = run_take_off_actions(&take_off_cfg, &idle_clone, &audio_clone).await;
                if !ran.is_empty() {
                    eprintln!("xreal-sense: take-off actions executed: {}", ran.join(", "));
                    hub_clone.emit_event(EventMessage::new(
                        "actions_executed",
                        true,
                        Some(WornState::NotWorn),
                        None,
                        Some(ran.join(",")),
                    ));
                }
            });
        }
        WornTransition::PutOn => {
            let put_on_cfg = cfg.actions.on_put_on.clone();
            let hub_clone = hub.clone();
            let idle_clone = idle.clone();
            let audio_clone = audio.clone();
            tokio::spawn(async move {
                let ran = run_put_on_actions(&put_on_cfg, &idle_clone, &audio_clone).await;
                if !ran.is_empty() {
                    eprintln!("xreal-sense: put-on actions executed: {}", ran.join(", "));
                    hub_clone.emit_event(EventMessage::new(
                        "actions_executed",
                        true,
                        Some(WornState::Worn),
                        None,
                        Some(ran.join(",")),
                    ));
                }
            });
        }
        WornTransition::InitialWorn => {
            let hub_clone = hub.clone();
            let idle_clone = idle.clone();
            let audio_clone = audio.clone();
            tokio::spawn(async move {
                let ran = run_initial_worn_actions(&idle_clone, &audio_clone).await;
                if !ran.is_empty() {
                    eprintln!(
                        "xreal-sense: initial-worn actions executed: {}",
                        ran.join(", ")
                    );
                    hub_clone.emit_event(EventMessage::new(
                        "actions_executed",
                        true,
                        Some(WornState::Worn),
                        None,
                        Some(ran.join(",")),
                    ));
                }
            });
        }
        WornTransition::InitialNotWorn => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{PRIMARY_MAGIC, REPORT_BODY_LEN, REPORT_FRAME_LEN};
    use std::net::Ipv4Addr;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::{TcpListener, UnixStream};

    fn make_imu_frame(ts_ns: u64, gyro: [f32; 3], accel: [f32; 3]) -> [u8; REPORT_FRAME_LEN] {
        let mut frame = [0u8; REPORT_FRAME_LEN];
        frame[0..2].copy_from_slice(&PRIMARY_MAGIC);
        frame[2..6].copy_from_slice(&(REPORT_BODY_LEN as u32).to_be_bytes());
        let body = &mut frame[6..];
        body[0x00..0x08].copy_from_slice(&0x00fe_49f8u64.to_le_bytes());
        body[0x08..0x10].copy_from_slice(&ts_ns.to_le_bytes());
        body[0x18..0x1c].copy_from_slice(&0x0Bu32.to_le_bytes());
        body[0x1c..0x20].copy_from_slice(&gyro[0].to_le_bytes());
        body[0x20..0x24].copy_from_slice(&gyro[1].to_le_bytes());
        body[0x24..0x28].copy_from_slice(&gyro[2].to_le_bytes());
        body[0x28..0x2c].copy_from_slice(&accel[0].to_le_bytes());
        body[0x2c..0x30].copy_from_slice(&accel[1].to_le_bytes());
        body[0x30..0x34].copy_from_slice(&accel[2].to_le_bytes());
        body[0x40..0x44].copy_from_slice(&33.0f32.to_le_bytes());
        frame
    }

    #[tokio::test]
    async fn end_to_end_tcp_stream_to_unix_socket() {
        let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tcp_addr = tcp_listener.local_addr().unwrap();

        // Spawn mock glasses streaming 200ms dead still (initial_not_worn), then pickup -> worn,
        // then dead still -> taken_off (using shortened test delays and NO desktop side-effects).
        let producer = tokio::spawn(async move {
            let (mut sock, _) = tcp_listener.accept().await.unwrap();
            let mut ts = 1_000_000u64;
            let mut batch = Vec::with_capacity(REPORT_FRAME_LEN * 50);

            // 0.6s dead still -> settles InitialNotWorn (initial_decide_secs = 0.3)
            for _ in 0..600 {
                batch.extend_from_slice(&make_imu_frame(ts, [0.001, -0.001, 0.0], [0.0, -9.81, 0.0]));
                ts += 1_000_000;
                if batch.len() >= REPORT_FRAME_LEN * 50 {
                    sock.write_all(&batch).await.unwrap();
                    batch.clear();
                }
            }
            // 0.5s pickup -> PutOn (on_delay_secs = 0.2)
            for _ in 0..500 {
                batch.extend_from_slice(&make_imu_frame(ts, [0.05, -0.30, 0.0], [0.0, -9.81, 0.0]));
                ts += 1_000_000;
                if batch.len() >= REPORT_FRAME_LEN * 50 {
                    sock.write_all(&batch).await.unwrap();
                    batch.clear();
                }
            }
            // 1.5s dead still -> clears 1.0s sliding window + crosses 0.3s off_delay_secs -> TakenOff
            for _ in 0..1500 {
                batch.extend_from_slice(&make_imu_frame(ts, [0.0, 0.0, 0.0], [0.0, -9.81, 0.0]));
                ts += 1_000_000;
                if batch.len() >= REPORT_FRAME_LEN * 50 {
                    sock.write_all(&batch).await.unwrap();
                    batch.clear();
                }
            }
            if !batch.is_empty() {
                sock.write_all(&batch).await.unwrap();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        });

        let sock_path = std::env::temp_dir().join(format!(
            "xreal-sense-e2e-{}.sock",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&sock_path);
        let listener = bind_socket(&sock_path).await.unwrap();
        let _guard = SocketGuard(sock_path.clone());

        let mut cfg = AppConfig::default();
        cfg.worn.initial_decide_secs = 0.3;
        cfg.worn.on_delay_secs = 0.2;
        cfg.worn.off_delay_secs = 0.3;
        // Disable real desktop side-effects in tests!
        cfg.actions.on_take_off.lock_screen = false;
        cfg.actions.on_take_off.pause_media = false;
        cfg.actions.on_take_off.laptop_screen_on = false;
        cfg.actions.on_put_on.laptop_screen_off_if_auto = false;
        cfg.idle.inhibit_while_worn = false;
        cfg.audio.follow_me = false;
        cfg.parallax.enabled = false;

        let (hub, mut ctrl_rx) = IpcHub::new(60.0);
        let idle = Arc::new(IdleManager::with_marker_path(
            cfg.idle.clone(),
            std::env::temp_dir().join(format!("xreal-sense-e2e-{}.idle", std::process::id())),
        ));
        let audio = Arc::new(AudioManager::new(cfg.audio.clone()));
        let parallax = Arc::new(ParallaxManager::with_marker_path(
            std::env::temp_dir().join(format!("xreal-sense-e2e-{}.glass", std::process::id())),
        ));
        let (shut_tx, mut shut_rx) = watch::channel(false);
        let server_task = tokio::spawn(serve_socket(listener, hub.clone(), shut_rx.clone()));

        // Subscribe to events on the Unix socket before starting the session
        let client = UnixStream::connect(&sock_path).await.unwrap();
        let (cr, mut cw) = client.into_split();
        cw.write_all(b"{\"cmd\":\"subscribe\",\"events_only\":true}\n")
            .await
            .unwrap();

        let link = XrealLink {
            interface: "lo".into(),
            driver: "cdc_ncm".into(),
            vendor_id: "3318".into(),
            product_id: "043e".into(),
            product: "XREAL 1S".into(),
            local_ip: Ipv4Addr::LOCALHOST,
            peer_ip: Ipv4Addr::LOCALHOST,
            port: tcp_addr.port(),
        };
        let stream = TcpStream::connect(tcp_addr).await.unwrap();
        let session_hub = hub.clone();
        let session_task = tokio::spawn(async move {
            run_connected_session(
                &mut cfg,
                None,
                &link,
                stream,
                &session_hub,
                &idle,
                &audio,
                &parallax,
                &mut ctrl_rx,
                &mut shut_rx,
            )
            .await;
        });

        let mut reader = BufReader::new(cr);
        let mut events = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut line = String::new();
        while Instant::now() < deadline {
            line.clear();
            let Ok(Ok(n)) = timeout(Duration::from_millis(400), reader.read_line(&mut line)).await
            else {
                break;
            };
            if n == 0 {
                break;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                if v["type"] == "event" && v["event"] == "worn_changed" {
                    events.push(v["detail"].as_str().unwrap_or("").to_string());
                    if events.len() >= 3 {
                        break;
                    }
                }
            }
        }

        assert_eq!(events, vec!["initial_not_worn", "put_on", "taken_off"]);

        // Verify live pose was populated too
        let snap: serde_json::Value = serde_json::from_str(&hub.current_state_json()).unwrap();
        assert_eq!(snap["connected"], true);
        assert_eq!(snap["device"]["device_id"], 0x00fe_49f8u64);
        assert!(snap["pose"]["euler_deg"]["yaw"].as_f64().is_some());

        let _ = shut_tx.send(true);
        let _ = producer.await;
        let _ = session_task.await;
        let _ = server_task.await;
    }
}
