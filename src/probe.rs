//! Strictly read-only diagnostic probe for verifying the XREAL 1S wire format,
//! coordinate axes, noise floor, unknown/trailing byte mutations, and any unsolicited
//! control-port frames on port 52999 (ZERO bytes are ever written to the glasses).

use crate::discovery::{DEFAULT_CONTROL_PORT, DEFAULT_IMU_PORT, discover_links};
use crate::protocol::{ControlStreamParser, ReportType, StreamParser};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::net::TcpSocket;
use tokio::time::timeout;

#[derive(Default)]
struct AxisStats {
    count: u64,
    sum: [f64; 3],
    sum_sq: [f64; 3],
    min: [f64; 3],
    max: [f64; 3],
}

impl AxisStats {
    fn push(&mut self, v: [f32; 3]) {
        if self.count == 0 {
            self.min = [v[0] as f64, v[1] as f64, v[2] as f64];
            self.max = self.min;
        }
        self.count += 1;
        for i in 0..3 {
            let x = v[i] as f64;
            self.sum[i] += x;
            self.sum_sq[i] += x * x;
            if x < self.min[i] {
                self.min[i] = x;
            }
            if x > self.max[i] {
                self.max[i] = x;
            }
        }
    }

    fn mean(&self) -> [f64; 3] {
        if self.count == 0 {
            return [0.0; 3];
        }
        let n = self.count as f64;
        [self.sum[0] / n, self.sum[1] / n, self.sum[2] / n]
    }

    fn std(&self) -> [f64; 3] {
        if self.count == 0 {
            return [0.0; 3];
        }
        let n = self.count as f64;
        let m = self.mean();
        let mut out = [0.0; 3];
        for i in 0..3 {
            out[i] = (self.sum_sq[i] / n - m[i] * m[i]).max(0.0).sqrt();
        }
        out
    }
}

pub struct ProbeOptions {
    pub duration_secs: f64,
    pub host: Option<Ipv4Addr>,
    pub port: u16,
    pub sniff_control: bool,
    pub raw_dump: Option<PathBuf>,
}

pub async fn run_probe(opts: ProbeOptions) -> Result<(), String> {
    let (link_opt, peer_ip, local_ip) = if let Some(h) = opts.host {
        (None, h, None)
    } else {
        let links = discover_links(opts.port);
        if links.is_empty() {
            return Err(
                "No XREAL USB network link (vendor 3318) discovered. Plug in the glasses or pass --host <ip>."
                    .to_string(),
            );
        }
        println!("Discovered XREAL links:");
        for l in &links {
            println!(
                "  - {} ({}) {}:{} '{}' local={} peer={}",
                l.interface, l.driver, l.vendor_id, l.product_id, l.product, l.local_ip, l.peer_ip
            );
        }
        let chosen = links[0].clone();
        let p = chosen.peer_ip;
        let loc = Some(chosen.local_ip);
        (Some(chosen), p, loc)
    };

    let stream = connect_readonly(local_ip, peer_ip, opts.port)
        .await
        .map_err(|e| format!("Failed to connect read-only to {peer_ip}:{}: {e}", opts.port))?;

    println!(
        "Connected read-only to {peer_ip}:{} (duration {:.1}s)...",
        opts.port, opts.duration_secs
    );

    // Optional passive read-only listener on control port 52999 (ZERO bytes written).
    let control_handle = if opts.sniff_control {
        let ctrl_local = local_ip;
        let ctrl_peer = peer_ip;
        let dur = Duration::from_secs_f64(opts.duration_secs);
        Some(tokio::spawn(async move {
            sniff_control_readonly(ctrl_local, ctrl_peer, DEFAULT_CONTROL_PORT, dur).await
        }))
    } else {
        None
    };

    let mut dump_file = match opts.raw_dump {
        Some(ref p) => Some(
            File::create(p)
                .map_err(|e| format!("Failed to create raw dump {}: {e}", p.display()))?,
        ),
        None => None,
    };

    let mut stream = stream;
    let mut parser = StreamParser::new();
    let mut gyro_stats = AxisStats::default();
    let mut accel_stats = AxisStats::default();
    let mut mag_stats = AxisStats::default();
    let mut report_types: BTreeMap<u32, u64> = BTreeMap::new();
    let mut magics: BTreeMap<[u8; 2], u64> = BTreeMap::new();

    let mut first_tail: Option<[u8; 56]> = None;
    let mut tail_changed_mask = [0u8; 56];
    let mut first_reserved_10: Option<u64> = None;
    let mut reserved_10_changed = false;
    let mut first_ts_ns: Option<u64> = None;
    let mut last_ts_ns: Option<u64> = None;
    let mut device_id: Option<u64> = None;
    let mut temp_sum = 0.0f64;
    let mut temp_count = 0u64;
    let mut first_raw_hex: Option<String> = None;

    let start = Instant::now();
    let deadline = start + Duration::from_secs_f64(opts.duration_secs);
    let mut buf = [0u8; 4096];

    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match timeout(remaining.min(Duration::from_millis(500)), stream.read(&mut buf)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                if first_raw_hex.is_none() {
                    let preview_len = n.min(134);
                    let hex: Vec<String> =
                        buf[..preview_len].iter().map(|b| format!("{b:02x}")).collect();
                    first_raw_hex = Some(hex.join(" "));
                }
                if let Some(ref mut f) = dump_file {
                    let _ = f.write_all(&buf[..n]);
                }
                parser.push(&buf[..n]);
                while let Some(r) = parser.next_report() {
                    *magics.entry(r.magic).or_insert(0) += 1;
                    *report_types.entry(r.report_type.to_wire()).or_insert(0) += 1;
                    if device_id.is_none() {
                        device_id = Some(r.device_id);
                    }
                    if first_ts_ns.is_none() {
                        first_ts_ns = Some(r.hmd_time_nanos);
                    }
                    last_ts_ns = Some(r.hmd_time_nanos);

                    match first_reserved_10 {
                        None => first_reserved_10 = Some(r.reserved_10),
                        Some(v) if v != r.reserved_10 => reserved_10_changed = true,
                        _ => {}
                    }

                    match first_tail {
                        None => first_tail = Some(r.tail),
                        Some(ref base) => {
                            for i in 0..56 {
                                tail_changed_mask[i] |= base[i] ^ r.tail[i];
                            }
                        }
                    }

                    match r.report_type {
                        ReportType::Imu => {
                            gyro_stats.push(r.gyro);
                            accel_stats.push(r.accel);
                            temp_sum += r.temperature_c as f64;
                            temp_count += 1;
                        }
                        ReportType::Magnetometer => {
                            mag_stats.push(r.mag);
                        }
                        ReportType::Unknown(_) => {}
                    }
                }
            }
            Ok(Err(e)) => return Err(format!("TCP read error: {e}")),
            Err(_) => continue,
        }
    }

    let elapsed = start.elapsed().as_secs_f64().max(1e-6);
    println!("\n=== XREAL Port {} Probe Summary ({:.2}s) ===", opts.port, elapsed);
    if let Some(l) = link_opt {
        println!("Link: {} ({}) {} -> {}", l.interface, l.driver, l.local_ip, l.peer_ip);
    }
    println!(
        "Parsed reports: {} ({:.1} Hz) | IMU={} ({:.1} Hz) | Mag={} | UnknownType={} | DroppedBytes={}",
        parser.stats.parsed_reports,
        parser.stats.parsed_reports as f64 / elapsed,
        parser.stats.imu_reports,
        parser.stats.imu_reports as f64 / elapsed,
        parser.stats.mag_reports,
        parser.stats.unknown_report_types,
        parser.stats.dropped_bytes,
    );
    println!(
        "Magics observed: {:?}",
        magics
            .iter()
            .map(|(k, v)| (format!("0x{:02x}{:02x}", k[0], k[1]), *v))
            .collect::<Vec<_>>()
    );
    println!(
        "Report types observed: {:?}",
        report_types
            .iter()
            .map(|(k, v)| (format!("0x{k:08x}"), *v))
            .collect::<Vec<_>>()
    );
    if let Some(id) = device_id {
        println!("device_id: 0x{id:016x} ({id})");
    }
    if let (Some(t0), Some(t1)) = (first_ts_ns, last_ts_ns) {
        let dt_dev = (t1.saturating_sub(t0)) as f64 * 1e-9;
        println!(
            "hmd_time_nanos: start={t0} ({:.3}s) end={t1} (delta={dt_dev:.3}s vs wall={elapsed:.3}s)",
            t0 as f64 * 1e-9
        );
    }
    if let Some(r10) = first_reserved_10 {
        println!("body[0x10..0x18] (reserved_10): first=0x{r10:016x} changed={reserved_10_changed}");
    }

    if gyro_stats.count > 0 {
        let gm = gyro_stats.mean();
        let gs = gyro_stats.std();
        let am = accel_stats.mean();
        let a_s = accel_stats.std();
        let a_norm = (am[0] * am[0] + am[1] * am[1] + am[2] * am[2]).sqrt();
        let gyro_rms_3d = (gs[0] * gs[0] + gs[1] * gs[1] + gs[2] * gs[2]).sqrt();
        let accel_std_3d = (a_s[0] * a_s[0] + a_s[1] * a_s[1] + a_s[2] * a_s[2]).sqrt();
        println!(
            "Gyro  (rad/s): mean=[{:+.5}, {:+.5}, {:+.5}] std=[{:.5}, {:.5}, {:.5}] 3d_std={:.5}",
            gm[0], gm[1], gm[2], gs[0], gs[1], gs[2], gyro_rms_3d
        );
        println!(
            "Gyro  min..max: x=[{:+.4}..{:+.4}] y=[{:+.4}..{:+.4}] z=[{:+.4}..{:+.4}]",
            gyro_stats.min[0],
            gyro_stats.max[0],
            gyro_stats.min[1],
            gyro_stats.max[1],
            gyro_stats.min[2],
            gyro_stats.max[2],
        );
        println!(
            "Accel (m/s^2): mean=[{:+.4}, {:+.4}, {:+.4}] |a|={:.4} std=[{:.4}, {:.4}, {:.4}] 3d_std={:.4}",
            am[0], am[1], am[2], a_norm, a_s[0], a_s[1], a_s[2], accel_std_3d
        );
        if temp_count > 0 {
            println!("Temperature  : {:.2} °C", temp_sum / temp_count as f64);
        }
    }
    if mag_stats.count > 0 {
        let mm = mag_stats.mean();
        let ms = mag_stats.std();
        println!(
            "Mag          : mean=[{:+.4}, {:+.4}, {:+.4}] std=[{:.4}, {:.4}, {:.4}]",
            mm[0], mm[1], mm[2], ms[0], ms[1], ms[2]
        );
    }

    // Report which tail byte offsets (body[0x48..0x80]) mutated during capture
    let mut changed_offsets = Vec::new();
    for (i, &mask) in tail_changed_mask.iter().enumerate() {
        if mask != 0 {
            changed_offsets.push(format!("0x{:02x}(mask=0x{mask:02x})", 0x48 + i));
        }
    }
    if changed_offsets.is_empty() {
        println!("Tail body[0x48..0x80]: completely static across all packets");
    } else {
        println!(
            "Tail body[0x48..0x80] changed offsets: {}",
            changed_offsets.join(", ")
        );
    }
    if let Some(tail) = first_tail {
        let hex: Vec<String> = tail.iter().map(|b| format!("{b:02x}")).collect();
        println!("First tail [0x48..0x80]: {}", hex.join(" "));
    }
    if let Some(hex) = first_raw_hex {
        println!("First raw bytes (<=134B): {hex}");
    }

    if let Some(handle) = control_handle {
        match handle.await {
            Ok(Ok(frames)) => {
                println!(
                    "\n=== Passive Read-Only Port {} Control Sniff ===",
                    DEFAULT_CONTROL_PORT
                );
                if frames.is_empty() {
                    println!("No unsolicited control frames observed.");
                } else {
                    for (magic, count, sample_hex) in frames {
                        println!("  magic=0x{magic:04x} count={count} sample={sample_hex}");
                    }
                }
            }
            Ok(Err(e)) => println!("\nPassive port {DEFAULT_CONTROL_PORT} sniff note: {e}"),
            Err(e) => println!("\nPassive port {DEFAULT_CONTROL_PORT} task error: {e}"),
        }
    }

    Ok(())
}

async fn connect_readonly(
    local_ip: Option<Ipv4Addr>,
    peer_ip: Ipv4Addr,
    port: u16,
) -> Result<tokio::net::TcpStream, std::io::Error> {
    let sock = TcpSocket::new_v4()?;
    if let Some(lip) = local_ip {
        sock.bind(SocketAddr::V4(SocketAddrV4::new(lip, 0)))?;
    }
    let remote = SocketAddr::V4(SocketAddrV4::new(peer_ip, port));
    timeout(Duration::from_secs(2), sock.connect(remote))
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "connect timeout"))?
}

/// Strictly passive read-only listener on port 52999 (never writes a single byte).
async fn sniff_control_readonly(
    local_ip: Option<Ipv4Addr>,
    peer_ip: Ipv4Addr,
    port: u16,
    duration: Duration,
) -> Result<Vec<(u16, u64, String)>, String> {
    let mut stream = connect_readonly(local_ip, peer_ip, port)
        .await
        .map_err(|e| format!("connect {peer_ip}:{port} failed: {e}"))?;
    let mut parser = ControlStreamParser::new();
    let mut seen: BTreeMap<u16, (u64, String)> = BTreeMap::new();
    let deadline = Instant::now() + duration;
    let mut buf = [0u8; 2048];

    while Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(Instant::now());
        match timeout(rem.min(Duration::from_millis(250)), stream.read(&mut buf)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                parser.push(&buf[..n]);
                while let Some(frame) = parser.next_frame() {
                    let preview: Vec<String> = frame
                        .body
                        .iter()
                        .take(32)
                        .map(|b| format!("{b:02x}"))
                        .collect();
                    let entry = seen
                        .entry(frame.magic)
                        .or_insert_with(|| (0, preview.join(" ")));
                    entry.0 += 1;
                }
            }
            Ok(Err(e)) => return Err(format!("read error: {e}")),
            Err(_) => continue,
        }
    }

    Ok(seen
        .into_iter()
        .map(|(m, (c, hex))| (m, c, hex))
        .collect())
}

pub fn default_probe_port() -> u16 {
    DEFAULT_IMU_PORT
}
