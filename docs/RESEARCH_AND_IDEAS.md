# XREAL 1S + `xreal-sense` — Research, Architecture Plan & Idea Exploration

> **Status:** Planning & exploration document.
> Sections 1–4 document verified hardware/protocol research and the core `xreal-sense` architecture.
> Section 5 is an open menu of **suggestions only** (nothing there is scheduled or implemented unless explicitly chosen).

---

## 1. Hardware & Protocol Research

### 1.1 XREAL 1S Hardware Overview (X1 Spatial Chip Generation)
Unlike the older XREAL Air / Air 2 series (which streamed IMU data over custom USB HID endpoints), the **XREAL One / One Pro / 1S** family runs an on-glasses **X1 spatial chip** that handles 3DoF Anchor, Smooth Follow, Side View, and 21:9 / 32:9 Ultrawide modes directly on the glasses (~3 ms motion-to-photon latency).

| Spec | XREAL 1S |
| --- | --- |
| USB ID | `3318:043e` ("XREAL 1S") |
| Panels | Sony Micro-OLED, binocular `1920×1200` (up to 120 Hz in 16:10; 90 Hz in 21:9 `2560×1080`) |
| FOV / Peak Brightness | `52°` FOV / `700 nits` |
| Electrochromic Dimming | 3 electronic tint levels (`Lightest`, `Middle`, `Dimmest`) |
| Audio | Open-ear "Sound by Bose" USB speakers + built-in USB mic |
| Wear / Proximity Sensor | Capacitive touch/wear sensor embedded in the **right temple** (replaces Air's IR forehead sensor) |
| Physical Buttons | 4 inputs: Top single, Bottom single ("X" / Mode), Front rocker (`+`), Back rocker (`-`) |
| Optional Expansion | Snap-on XREAL Eye grayscale SLAM camera (adds 6DoF / video feed on port `52997`) |

### 1.2 USB & Network Topology (Verified on This Machine)
When plugged into the MacBook Pro M1 (Asahi Linux, `aarch64`), the glasses expose:
- **HID interfaces:** `1-1:1.0` (`/dev/hidraw3`, root-only) and `1-1:1.8` (`/dev/hidraw4`, root-only)
- **USB Audio:** speaker + mic (`1-1`)
- **Two USB Ethernet links** via NetworkManager (interface names vary per plug/port; discover dynamically via `/sys/class/net/*/device` ancestor `idVendor == 3318`):
  - `cdc_ncm` (`1-1:1.1`, e.g. `enu1i1`): host `169.254.2.10` ↔ glasses `169.254.2.1` *(preferred)*
  - `cdc_ether` (`1-1:1.3`, e.g. `enu1i3`): host `169.254.1.10` ↔ glasses `169.254.1.1` *(fallback)*
- **Note on Apple Silicon Asahi USB sysfs:** `xhci-hcd` creates `usb1`/`usb2` dynamically only while a device is attached, so `/sys/bus/usb/devices/` is completely empty when nothing is plugged in.

### 1.3 Open TCP Services on the Glasses (`169.254.2.1` / `169.254.1.1`)
From open-source prior art (`0xcaff/xr-tools`, `Skarian/one-xr`, `SamiMitwalli/One-Pro-IMU-Retriever-Demo`, `darrylhuffman/xreal-parallax`, `f1nal-b0ss/vr2xr-pc`):

| Port | Purpose | Access Mode | Notes |
| --- | --- | --- | --- |
| `52996` | Metadata / timing records | Read-only | ~38-byte sync records (documented in community scans; not yet probed on 1S) |
| `52997` | Camera feed | Read-only | Grayscale SLAM stream for optional XREAL Eye accessory |
| `52998` | **IMU & Magnetometer telemetry** | **Read-only (no handshake, no root)** | Immediate ~1000–1400 Hz stream of fixed 134-byte framed packets |
| `52999` | **Control & unsolicited events** | Read-only passive listen *or* opt-in RPC | Emits unsolicited button/state frames; accepts protobuf property read/write RPCs |

### 1.4 Decoded Port `52998` Packet Format
Cross-checking `0xcaff/xr-tools` (`packages/xreal_one_driver/src/proto/net/reports.rs`) and `Skarian/one-xr` (`OneXrReportMessageParser.kt`) against the real prefix captured from this XREAL 1S:

```text
Sample captured on 169.254.2.1:52998:
28 36 00 00 00 80  f8 49 fe 00 00 00 00 00  36 1a b4 4e ca 00 00 00  da 2b ...
^^^^^ ^^^^^^^^^^^  ^^^^^^^^^^^^^^^^^^^^^^^  ^^^^^^^^^^^^^^^^^^^^^^^  ^^^^^
magic len = 128 B  device_id = 0x00fe49f8   ts_ns = 868.903721526 s  reserved_10
```

#### Outer Frame Header (6 bytes)
| Frame Offset | Size | Encoding | Field |
| --- | --- | --- | --- |
| `0..2` | 2 B | Raw | Magic `[0x28, 0x36]` (alt older firmware: `[0x27, 0x36]`) |
| `2..6` | 4 B | `u32` BE | Body length = `0x00000080` (`128` bytes → `134` bytes total) |

#### 128-Byte Report Body (offsets relative to byte 6 of the frame)
| Body Offset | Frame Offset | Size | Type (LE) | Field | Notes |
| --- | --- | --- | --- | --- | --- |
| `0x00..0x08` | `6..14` | 8 B | `u64` | `device_id` | Static session/device identifier (`0x00fe49f8` in sample) |
| `0x08..0x10` | `14..22` | 8 B | `u64` | `hmd_time_nanos_device` | Monotonic glasses clock in nanoseconds (exact `dt` for fusion) |
| `0x10..0x18` | `22..30` | 8 B | `u64` | `reserved_10` | Unknown — verify live whether static or dynamic |
| `0x18..0x1c` | `30..34` | 4 B | `u32` | `report_type` | `0x0000000B` = IMU (gyro+accel), `0x00000004` = Magnetometer |
| `0x1c..0x28` | `34..46` | 12 B | `3 × f32` | `gx, gy, gz` | Angular velocity (`rad/s`), valid when `report_type == 0x0B` |
| `0x28..0x34` | `46..58` | 12 B | `3 × f32` | `ax, ay, az` | Linear acceleration (`m/s²`), valid when `report_type == 0x0B` |
| `0x34..0x40` | `58..70` | 12 B | `3 × f32` | `mx, my, mz` | Magnetic field, valid when `report_type == 0x04` |
| `0x40..0x44` | `70..74` | 4 B | `f32` | `temperature_c` | IMU die temperature (`°C`) |
| `0x44` | `74` | 1 B | `u8` | `imu_id` | Sensor index |
| `0x45..0x48` | `75..78` | 3 B | `[u8; 3]` | `frame_id` | Incrementing 24-bit frame counter |
| `0x48..0x80` | `78..134` | 56 B | Raw | `tail` | Sensor marker (`00 40 1f 00 00 40`), metadata, footer; diff live for status/wear bits |

> **Axis & mounting caveat to verify live:** `0xcaff/xr-tools` documents the sensor frame as `+X = Left, +Y = Up, +Z = Back` with `"accel_q_gyro": [0, 0, 0, 1]` (accel and gyro share the same die axes) and a ~36° pitch rotation between the IMU PCB and the optics (`target_q_right_display`). Meanwhile, `One-Pro-IMU-Retriever-Demo` / `one-xr` swap `ax`/`az` in their 2D complementary filter. A 10-second live still-vs-rotate capture on your XREAL 1S will nail down the exact axes, signs, and PCB tilt.

### 1.5 Port `52999` Capabilities (Reference Only — Never Send Commands Without Opt-In)
Same 6-byte framing (`magic: u16 BE`, `len: u32 BE`, body):

- **Unsolicited inbound frames (strictly read-only passive listen):**
  - `0x272e` — `KeyStateChangeMessage` (64 B): `key_type` (`1` = Bottom single, `2` = Front rocker, `3` = Back rocker, `4` = Top single), `key_state` (`1` = Down, `2` = Up), `hmd_time_nanos`.
  - `0x278a`, `0x2766` — observed unsolicited in `one-xr` (`UNRESOLVED.md`); meaning unknown (worth passively logging while putting on/taking off the glasses to see if one carries capacitive temple proximity!).
- **Read-only RPC queries (requires sending a request packet, does not mutate state):**
  - `0x271f` — `GetConfig` (returns JSON with factory `gyro_bias_temp_data`, `accel_bias`, `target_q_right_display`, optics distortion/intrinsics)
  - `0x271d` / `0x272d` / `0x2729` — SW version, DSP version, device ID
  - `0x2718` — `ProximityIsEnable` (whether auto-sleep proximity is enabled, not necessarily live near/far state)
  - `0x28a6` — `SpaceScreenGetEisEnable`
- **State-changing control commands (opt-in only):**
  - `0x271c` — Display brightness (`0..9`)
  - `0x2727` — Electrochromic lens dimming (`0` = Lightest, `1` = Middle, `2` = Dimmest)
  - `0x2822` — Display input mode (`0` = 2D Regular, `1` = 3D Side-by-Side)
  - `0x2829` — Scene mode (`0` = ButtonsEnabled, `1` = ButtonsDisabled / host-intercepted)
  - `0x2719` / `0x28a7` — Toggle proximity auto-sleep / EIS

### 1.6 Proximity / Wear Sensor Reality
- The XREAL One / 1S detects wearing via a **capacitive sensor in the right temple**, not an IR forehead sensor.
- No open-source repo currently documents a live "worn/unworn" bit in port `52998`.
- **Verification order:**
  1. Check port `52998` unknown/trailing bytes (`0x10..0x18`, `0x48..0x80`) while touching/releasing the right temple.
  2. Passively read port `52999` (0 bytes written) for unsolicited frames (`0x278a`, etc.) while putting on/taking off.
  3. Optionally inspect `/dev/hidraw3` and `/dev/hidraw4` read-only using a udev rule (requires `sudo` from you):
     ```udev
     KERNEL=="hidraw*", ATTRS{idVendor}=="3318", ATTRS{idProduct}=="043e", MODE="0440", GROUP="plugdev", TAG+="uaccess"
     ```
  4. Use **motion-based worn detection with asymmetric hysteresis** as the default reliable fallback (or primary detector), keeping a clean hook to switch `source` to `"proximity"` if a hardware signal is confirmed.

---

## 2. Local Machine & Ecosystem Inventory (Verified on This MacBook Pro M1)

This machine has an unusually rich set of local sensors and desktop hooks that pair well with the XREAL 1S:

### 2.1 Apple Silicon Asahi IIO Sensors (`/sys/bus/iio/devices/`)
| Sysfs Device | Sensor | Exposed Attributes | Potential Synergy |
| --- | --- | --- | --- |
| `iio:device0` (`aop-sensors-als`) | Ambient Light + **True Tone** | `in_illuminance_input`, **`in_colortemp_input`** | Room lux → XREAL brightness/dimmer; color temp → `hyprsunset` white-point matching |
| `iio:device1` (`aop-sensors-devmotion6`) | Laptop 6-DOF orientation | `in_rot_quaternion_raw` | Relative head-to-laptop alignment |
| `iio:device2` (`aop-sensors-las`) | **Lid Angle Sensor** | `in_angl_raw`, `in_angl_scale` | Smart clamshell mode + lid-inhibit integration |
| `iio:device3` (`aop-sensors-als-temp`) | ALS temperature | `in_temp_input` | Ambient thermal telemetry |
| `iio:device4` & `5` (`accel`, `gyro`) | **Laptop 6-DOF IMU** | `in_accel_*`, `in_anglvel_*` | Differential IMU (`glasses - laptop`) for travel-proof worn detection on trains/planes |

### 2.2 Desktop, Window Manager & Media Stack
- **Compositor:** Hyprland `0.57.2` (`dwindle` layout active; native `scrolling` layout, `cursor:zoom_factor`, `decoration:screen_shader`, `hyprctl clients/monitors/dispatch`, and `socket2` event stream available).
- **Color temperature:** `/usr/bin/hyprsunset` installed.
- **Audio:** PipeWire with `libpipewire-module-filter-chain.so` installed (`wpctl`, `pw-cli`, `omarchy audio output/input/source` helpers).
- **Media control:** `playerctl` is **not** installed, but `busctl --user` sees active MPRIS2 players (`org.mpris.MediaPlayer2.*`, e.g., Vivaldi), so MPRIS pause works out of the box with zero extra packages (and automatically uses `playerctl` if installed later).
- **Dictation:** `omarchy dictation superwhisper <start|stop|toggle>` (and `hex` / `voxtype`) + `wtype` + `wl-copy` installed.
- **System / Power:** `omarchy system lock`, `omarchy system wake`, `omarchy system lid inhibit`, `omarchy notification send/dismiss`, `omarchy-appearance-auto.service`.
- **Existing XREAL pieces:**
  - `~/.local/bin/xreal` (display status JSON, `connected`/`disconnected`, `laptop`, `mirror`, `scale`, `rate`, `auto`; state in `~/.local/state/xreal/`).
  - `~/.config/omarchy/plugins/ruttydm.xreal/` (Quickshell bar widget calling `xreal`; previewable with `omarchy agent look plugin`, reloaded via `omarchy restart shell`).
  - `~/.config/hypr/monitors.lua` (`desc:Nreal XREAL 1S`, `highrr`, `auto-right`, saved scale `1.25`).
  - `systemctl --user` environment already exports `PATH`, `WAYLAND_DISPLAY`, `HYPRLAND_INSTANCE_SIGNATURE`, `DBUS_SESSION_BUS_ADDRESS`, `XDG_RUNTIME_DIR`.

---

## 3. Core `xreal-sense` Architecture Plan

Design principle: keep `xreal-sense` as a **tiny, low-latency core sensor hub** (~3 MB RSS, 0% idle CPU) with a clean versioned Unix socket API so every future feature can live either as an opt-in module or an independent lightweight consumer.

### 3.1 Core Components
1. **Event-driven discovery (`NETLINK_ROUTE` + sysfs):**
   - Parks in `epoll` on `RTMGRP_LINK | RTMGRP_IPV4_IFADDR` (no root) with **0% CPU** when unplugged.
   - On plug-in, matches `/sys/class/net/*/device` ancestor `idVendor == 3318`, prefers `cdc_ncm` over `cdc_ether`, binds local IPv4 (`169.254.2.10:0`) so routing stays deterministic without `CAP_NET_RAW`, connects to `peer:52998`, and auto-reconnects on transient stalls or replugs.
2. **Protocol parser & sensor fusion:**
   - Resynchronizing framer for `0x2836`/`0x2736` + 4-byte BE length `0x00000080` + 128-byte body.
   - 6-DOF Madgwick AHRS driven by exact `hmd_time_nanos` deltas, gravity-snapped on first sample, with online stationary gyro-bias tracking (ZUPT) and recentering. (Extensible to 9-DOF with magnetometer or temperature-compensated bias curve.)
3. **Worn detector (with hysteresis):**
   - 1-second sliding window (20 × 50 ms buckets) tracking 3D gyro RMS, accel std-dev, and **net integrated angular excursion** (filters out high-frequency desk typing vibrations because alternating impulses integrate to ~0°).
   - Asymmetric hysteresis: fast put-on (~0.6 s sustained motion), deliberate take-off (~5 s continuous dead-stillness; faster if upside down).
   - Plugging in while sitting on a desk settles `unknown → not_worn` **without** firing take-off lock; unplugging resets state **without** firing take-off lock (`xreal disconnected` handles unplug).
4. **Desktop actions (configurable in `~/.config/xreal-sense/config.toml`):**
   - On take-off: pause media (`playerctl` → `busctl` MPRIS2 fallback) → `xreal laptop on` → `omarchy system lock`.
   - On put-on: `xreal laptop off` if `~/.local/state/xreal/auto == on` and `internal-monitor-mirror` is off.
5. **NDJSON Unix Socket (`$XDG_RUNTIME_DIR/xreal-sense.sock`, `v: 1`):**
   - Instant `state` snapshot on connect; throttled state stream (default 30 Hz, skipped when 0 listeners) + immediate `event` lines (`connected`, `disconnected`, `worn_changed`, `recentered`, `actions_executed`, and future `button`, `gesture`).
   - Bidirectional commands: `status`, `subscribe { rate_hz, events_only }`, `recenter`, `recalibrate` (and future opt-in `control` commands).
6. **CLI & Systemd User Service:**
   - `xreal-sense daemon | status | watch | recenter | recalibrate | config | probe`
   - `xreal-sense.service` (`PartOf=graphical-session.target`, `MemoryMax=32M`).
7. **Bar Widget Integration:**
   - `xreal status` gains `worn` and `wornSource` (existing fields unchanged, graceful `"offline"` fallback).
   - `ruttydm.xreal` displays worn badge in popup header + worn state in tooltip, subscribing to `xreal-sense watch --events-only` while connected.

---

## 4. Live Verification Results (XREAL 1S `3318:043e`, fw `1.9.1.20260914175625`)

Verified directly on hardware via `xreal-sense probe --sniff-control` and targeted live captures:
1. **Port `52998` stream:** `1,399.3 Hz` total with **0 dropped bytes** (`999.7 Hz` `0x0B` IMU + `399.8 Hz` `0x04` Magnetometer + `36–42 °C` die temp). `tail[0x48..0x80]` carries no wear/proximity bit.
2. **Coordinate frame (RDF):** upright armchair `accel = [-0.105, -9.495, -2.100] m/s²`; reclined back `accel = [-0.236, -9.356, +2.702] m/s²`. Matches right-handed RDF (`+X = Right`, `+Y = Down`, `+Z = Forward`); transformed by `SO(3)` `[x, -y, -z]` into `+Y = Up` head frame.
3. **Built-in proximity query (`0x273c` / `NRProximityGetWearingState`):** accepted by firmware `1.9.1.20260914175625` (whereas `GetValue`/`GetThreshold` returned error `5004`), but stayed latched at `1` both while resting on an armchair and after putting the glasses back on. Passive `52999` only emitted `0x278a` temperature notifications (~10 s / 20 s).
4. **Motion-based worn separation (~34×):**
   - **Armchair rest (54 s):** 50 ms-averaged gyro RMS = `0.00035–0.00085 rad/s` (raw 1 kHz = `0.0022–0.0029`), `accel_std = 0.030–0.032 m/s²`.
   - **Calmly worn in reclined chair:** 50 ms-averaged gyro RMS = `~0.007–0.017 rad/s` (quietest 50 ms bucket `0.00240`), `accel_std = 0.048–0.084 m/s²`.
   - Default thresholds set cleanly in the gap (`still_gyro_rms = 0.0022`, `still_accel_std = 0.045`, `still_angle_excursion_deg = 0.18`).

### 4.1 Verified Port `52999` Capabilities & Implemented Controls (fw `1.9.1.20260914175625`)
Probing 32 read-only `Get*` RPCs returned `OK` on 31/32 (only `NRLedGetEnable` `10058` returned `ERR(1)`):
- **Identity & Thermal (read-only):** Product `XREAL 1S`, HW `GF_6`, System `15.1.03.603_20260914`, SW `1.9.1.20260914175625`, DSP `15.A.01.097_20250430`, X1 chip temp `~56–60 °C`, Audio Protocol `UAC` (`10091`) & Amp Volume `100%` (`10218` — intentionally kept read-only so Linux USB audio cannot be broken).
- **Allowlisted Safe Controls (`[glasses_control] enabled = true`, `src/control.rs`):**
  - **Brightness** (`10011` / `10012`): `0..9` (10 steps), verified live write roundtrip (`9 → 8 → 9`).
  - **Electrochromic Dimming** (`10022` / `10023`, raw `10119`): official XREAL OSD levels `Clear` (`0`), `Shade` (`1`), `Theater` (`2`, raw `253/255`).
  - **Color Temperature** (`10271` / `10272`): `0..8` (`Warmer ← 4 Standard → Cooler`).
  - **Screen Size** (`0x289d` / `0x289e`, range `0x289c`) and **Screen Distance** (`0x28a0` / `0x28a1`, range `0x289f`): implemented, **not yet tested on the 1S**. See "Screen size and distance" below.
  - **UltraWide Mode** (`10277` / `10278`): `Off` (`16:9`) / `On` (`21:9` virtual monitor, brief ~2 s DP reconnect).
  - **Stabilizer / EIS** (`0x28a6` / `0x28a7`): `On` / `Off`.
  - **3D Input Mode** (`10273` / `10274`): `2D` (`0`) / `3D SBS` (`1`). *(Future check: probe whether fw `1.9.1` exposes additional enum values on `10274` for Half-SBS or on-chip `Real 3D`.)*
  - **Auto Shutdown** (`10246` / `10247`, secs `10005`): `30s` (`0`), `5m` (`1`), `10m` (`2`), `20m` (`3`), `1h` (`4`), `Never` (`5`).
  - **Proximity Auto-Sleep** (`10008` / `10009`): `On` / `Off`.
  - **Recenter** (`10279`): one-shot X1 spatial recenter, paired with daemon relative-pose recenter.
- **Screen size and distance (researched 2026-12-23; no write or read tried on a 1S yet):**
  - **IDs:** named in XREAL's own `libnr_driver.so` (firmware pilot `2.1.0`): `0x289c` size range, `0x289d`/`0x289e` get/set `DiagonalFovFactor` (`1.0` = 100 %), `0x289f` distance range, `0x28a0`/`0x28a1` get/set `Depth` (metres), `0x28b8`/`0x28b9` diagonal range/current (inches). Values are `f32` (`1a 05 0d <f32 LE>` to set).
  - **Seen working elsewhere:** `GarfDev/xreal-one-control-panel` reads both and has sliders for both on an XREAL One (fw `1.9.0`). No report of a 1S test was found.
  - **Limits in the `2.1.0` firmware config** (used only when the range query gives no usable reply; the layout of that reply is inferred):

    | Mode | Size (default) | Distance | Distance change keeps apparent size |
    | --- | --- | --- | --- |
    | 2D | `0.8–1.3` (`1.0`) | `1–10 m` (`4`) | no |
    | 3D | `0.8–1.3` (`0.95`) | `1–10 m` | yes |
    | UltraWide | `0.85–1.2` (`0.96`) | `1–10 m` | yes |

  - Each mode keeps its own values, and changes animate for 500 ms. Status `5001` means busy, for about 3–5 s after a mode switch; writes are retried for up to 12 s.
  - Never probe unknown IDs: `0x2711` hangs the control service until replug, and a getter body sent to a setter ID writes `0`.
  - Holofacts read the size after switching to 3D and use it for the disparity angle the audit reports. The pass/fail limits stay in pixels.
- **Permanently excluded:** firmware flash, reboot (`10034`), shutdown (`10035`), storage wipe (`10234`/`10235`), and audio protocol switching (`10092`).
- **Implemented UI & Desktop Integration:**
  - **Named Profiles** (`~/.config/xreal-sense/profiles.toml`, `xreal-sense profile list|save|apply|delete`): snapshots hardware + `xreal` display + `xreal-sense` automation settings and diffs before writing so unchanged `ultrawide`/`mode_3d` flags never trigger unnecessary DisplayPort reconnects.
  - **Live Config Hot-Reload** (`xreal-sense config get|set`, `reload_config` Unix IPC): atomically saves `config.toml` and reloads the running daemon whether glasses are connected or unplugged.
  - **Two-Tier Omarchy UI:** upgraded `~/.config/omarchy/plugins/ruttydm.xreal/BarWidget.qml` to native Omarchy `Panel` + `KeyboardPanel` (profile pills, brightness slider, dimming `Clear/Shade/Theater`, UltraWide/Stabilizer/Recenter + existing display controls) and built the standalone **`xreal-panel`** Control Panel (`panel/` → `~/.local/bin/xreal-panel`, live-themed via `omarchy theme color --all`, Unix socket telemetry). First in C++/Qt6 Quick, since 2026-12-23 in Rust on [Rune](https://github.com/anomalyco/rune).
  - **Laptop Keyboard Brightness Keys:** added `xreal-sense glasses step brightness|dimmer up|down|min|max --osd` (with `flock` serialization and native `omarchy osd -i brightness -p <pct>`) and routed `XF86MonBrightnessUp/Down` (`F1/F2`, `Shift+F1/F2`, `Alt+F1/F2`) in `~/.config/hypr/bindings.lua` via `hl.get_active_monitor()` so brightness keys control the glasses when focused and fall back to `omarchy brightness display` on the laptop/external monitor.

### 4.2 Asahi Linux (`apple-dcp`) Lock-Screen & DPMS Hotplug Lessons
Verified from `journalctl` and kernel `apple-dcp` logs on MacBook Pro M1:
1. **DPMS sleep drops DisplayPort HPD while USB stays attached:** when Omarchy's lock screen enters DPMS-off (~7 s after locking), `apple-dcp` (`289c00000.dcp`) emits `dcp_hotplug() connected:0` on the glasses' DP output even though USB `3318:043e` remains plugged in. If `eDP-1` is off, Hyprland briefly hits 0 outputs (`FALLBACK`). If the bar widget treats that DPMS drop as a physical unplug/replug, it triggers an infinite ~8 s `disconnected` (wake `eDP-1` + DP) → `connected` (kill `eDP-1`) → DPMS-off loop.
2. **3-layer defense implemented:**
   - `xreal-sense` (`src/actions.rs`, `src/worn.rs`): 2.5 s post-take-off settling cooldown against bumps; 400 ms settle delay between `xreal laptop on` and `omarchy system lock`; skips re-locking if already locked; `put_on` never turns off `eDP-1` or acquires Stay Awake while `omarchy-hyprland-session-locked` is active.
   - `~/.local/bin/xreal`: exposes `locked` and `usb` (`3318`) in `xreal status`; `xreal connected` exits while locked (and skips disabling laptop screen when `worn == not_worn`); `xreal disconnected` ignores DPMS drops while locked if USB `3318` is still attached.
   - `ruttydm.xreal/BarWidget.qml`: guards `connected`/`disconnected`/`reapply` using `locked` and `usb`.
3. **Rare `apple-dcp` handshake glitch (`failed to parse modes`):** if a hasty replug leaves `DP-1` at `0×0` with 0 modes (`apple-dcp: failed to parse modes`), unplugging for ~3 s and replugging cleanly resets Type-C DP alt-mode EDID negotiation.

### Notable Community References
- [`kevindurb/xreal-linux`](https://github.com/kevindurb/xreal-linux) — XREAL 1S (`3318:043e`, `bcdDevice 4.09`) SteamVR driver, axis map, and full decoded XREAL message-ID catalog.
- [`0xcaff/xr-tools`](https://github.com/0xcaff/xr-tools) — Rust `xreal_one_driver` + `xreal_one_ctl` (`52998`/`52999` + Eye camera).
- [`GarfDev/xreal-one-control-panel`](https://github.com/GarfDev/xreal-one-control-panel) — XREAL One control panel with screen size and distance sliders over `52999`.
- [`Skarian/one-xr`](https://github.com/Skarian/one-xr) — Android Kotlin reference parser and control protocol tests.
- [`wheaney/XRLinuxDriver`](https://github.com/wheaney/XRLinuxDriver) + [`wheaney/breezy-desktop`](https://github.com/wheaney/breezy-desktop) — Linux XR driver & virtual multi-monitor workspace (GNOME/KDE/SteamOS).
- [`pocket-xr/pocket-xr`](https://github.com/pocket-xr/pocket-xr) — Open-source spatial desktop (Android/Windows/Steam Deck, community-tested on XREAL 1S).

---

## 5. Idea Exploration — What Else Is Possible (Suggestions Only)

Everything below is strictly a **menu of ideas** grounded in the real sensors and APIs verified above. Each notes whether it stays **read-only** or requires **opt-in `52999` writes**.

### 5.1 Presence, Power & Hardware Ergonomics

#### 1. Smart Idle Inhibit While Worn *(Read-only)*
- **Idea:** Hold a Wayland/systemd idle inhibitor (`systemd-inhibit` or Hyprland idle hook) while `worn == true`, even when you're reading a long doc or watching a talk for 20 minutes without touching keyboard or mouse. Release it immediately on take-off (or lock right away).
- **Why it's great:** Eliminates the annoyance of screen lock firing mid-read while still locking the moment you take the glasses off.

#### 2. Audio "Follow-Me" Routing *(Read-only)*
- **Idea:** On `put_on`, switch default PipeWire sink (and optionally mic) to the glasses' Bose speakers (`omarchy audio output set default`); on `take_off`, switch back to laptop speakers — while respecting Bluetooth headphones if connected.
- **Caveat:** Easy to make conditional ("only switch if current sink is laptop speakers or XREAL, never override headphones").

#### 3. Lid-Angle Clamshell Mode *(Read-only)*
- **Idea:** Pair `worn` state with the MacBook's `aop-sensors-las` lid-angle sensor and `omarchy system lid inhibit`:
  - Closing the lid while `worn == true` keeps the machine awake in true glasses-only clamshell mode.
  - Taking the glasses off while the lid is closed immediately releases the inhibit, locks, and allows suspend.

#### 4. Travel-Proof Differential-IMU Worn Detection *(Read-only)*
- **Idea:** On a train, plane, or bus, vehicle vibration defeats single-IMU stillness detection. Sample the MacBook's own `aop-sensors-gyro` / `aop-sensors-accel` at ~20–50 Hz and compare against the glasses' IMU:
  - Glasses resting on the tray table share the laptop's vibration/acceleration profile (`|glasses - laptop| ≈ 0`).
  - Glasses on your head move independently of the laptop chassis.

#### 5. Optical 20-20-20 Eye-Break Coach *(Read-only, enhanced with opt-in `52999` dimmer)*
- **Idea:** Track continuous worn time and die temperature (`temperature_c`). Every 20 minutes, send a subtle `omarchy notification send` ("20-20-20 break: look into the distance for 20s").
- **With opt-in `52999`:** automatically drop electrochromic tint to `Lightest` for 20 seconds (or fade screen opacity slightly) so you can literally see straight through the lenses across the room, then restore tint!

#### 6. Neck-Posture & "Tunnel Vision" Ergonomics Coach *(Read-only)*
- **Idea:** Gravity gives continuous absolute pitch and roll. If you crane your neck downward (`pitch < -20°`) or keep your neck twisted to one side of a 21:9 workspace for >15 minutes straight, surface a gentle reminder and optional daily posture/wear-time stats in the bar popup.

---

### 5.2 Spatial Hyprland & Window Management

Because the X1 chip already handles 3 ms 3DoF Anchor/Follow natively, the biggest win on Linux is coupling **head pose** with **Hyprland's scriptable tiling WM**.

#### 7. Self-Calibrating Look-to-Focus (21:9 / 32:9 Anchor Mode) *(Read-only)*
- **Idea:** Map relative head yaw across the tiled windows on the XREAL monitor (`hyprctl clients -j`) to focus the window you're looking at.
- **Solving the yaw-drift problem cleanly:**
  1. Watch passive `52999` (`0x272e`) for X-button long-presses so `xreal-sense` auto-recenters whenever you recenter the glasses' Anchor display.
  2. Optionally fuse the magnetometer (`0x04`) and/or a learned temperature-bias table.
  3. **Self-calibration from Hyprland `socket2`:** every time you click or type in a window centered at screen coordinate `X`, use `(current_yaw ↔ X)` as a gentle online observation to cancel yaw drift *and* automatically learn the virtual screen's exact angular span!
- **Two interaction styles:**
  - *Dwell-to-focus:* focus follows gaze after ~250 ms dwell (with hysteresis near window borders).
  - *Gaze-on-demand (recommended):* hold/tap a hotkey (or start typing after a clear head turn) to jump focus to the looked-at column — zero accidental focus steals when glancing at a log or chat!

#### 8. "MAGIC" Gaze-Warp Cursor *(Read-only)*
- **Idea:** Classic HCI technique that avoids the fatigue of pure head-mouse control: when you turn your head to another column on a 2560+ px desktop and touch the trackpad (or tap a hotkey), warp the cursor (`hyprctl dispatch movecursor`) to the center of the looked-at window, then let the trackpad do pixel-accurate pointing.

#### 9. Head-Nudged Hyprland Scrolling Tape at 120 Hz *(Read-only)*
- **Idea:** Instead of running 21:9 at 90 Hz (where edge columns sit near the blurrier edge of the 52° FOV), run crisp native **`1920×1200 @ 120 Hz`** with **Hyprland's native `scrolling` layout** (infinite horizontal ribbon of windows, active column centered in the optical sweet spot).
- **Spatial trigger:** Hold a modifier key (or glance sharply past ±25° and return) to glide the ribbon left/right so the next column slides cleanly into dead-center view — infinite virtual monitors with zero neck strain and maximum sharpness.

#### 10. Foveated Focus Spotlight *(Read-only)*
- **Idea:** Pair look-to-focus with Hyprland's `dim_inactive` / `inactive_opacity` (or a custom `decoration:screen_shader` spotlight driven by head yaw) so whichever column you're currently facing stays crisp at 100% brightness while peripheral columns subtly soften — great for reducing Micro-OLED glare in 21:9.

#### 11. Glance-Up AR HUD & Glance-Down Scratchpad *(Read-only)*
- **Idea:** Build a tiny Quickshell layer-shell overlay triggered by head pitch (with dwell + hysteresis so normal head motion doesn't misfire):
  - **Auto-hide top bar** while coding to reclaim precious vertical pixels on 1080p/1200p; **glance sharply up** (`pitch > +18°` for 250 ms) → HUD drops in showing clock, battery, Wi-Fi, active coding agents, and unread notifications.
  - **Glance sharply down** (`pitch < -24°` + optional modifier) → summon a Hyprland `special:scratchpad` (notes, terminal, T3 Code / agent queue), auto-dismissing when you look back up.

#### 12. "Lean-In" Quick Zoom *(Read-only)*
- **Idea:** Trigger `hyprctl keyword cursor:zoom_factor 1.6` centered on the looked-at region (via hotkey, temple button, or subtle forward-nod gesture) to inspect dense code diffs, tiny UI details, or diagrams without changing display scale, then snap back to `1.0`.

---

### 5.3 Agentic & Hands-Free Developer Workflows

Tailored directly to your Omarchy + Superwhisper + multi-agent terminal setup:

#### 13. Spatial Multi-Agent Cockpit *(Read-only, optional spatial audio)*
- **Idea:** Pin coding agents across your 21:9 Anchor workspace (e.g., Left = Agent A, Center = Editor, Right = Agent B).
  - When an agent finishes or blocks on approval, flash a subtle accent border or directional cue on its column.
  - Look at that column + tap a key/button → focus jumps there, and hold the temple button to speak your next instruction via `omarchy dictation superwhisper` without touching the keyboard.

#### 14. Temple-Button Push-to-Talk & Quick Actions *(Passive `52999` if emitted, else opt-in `0x2829`)*
- **Idea:** Map the 4 hardware button events (`0x272e` Down/Up):
  - **Hold:** Push-to-talk dictation (`omarchy dictation superwhisper start` on `Down`, `stop` on `Up`).
  - **Tap:** Toggle mic mute (`omarchy audio input mute`), recenter look-to-focus, or cycle workspaces.
  - **Long-press:** Recenter Anchor sync or trigger quick screenshot/capture.

#### 15. Reclined / Couch PR & Doc Review Mode *(Read-only)*
- **Idea:** Lean back away from the laptop completely:
  - Subtle pitch-tilt (armed by a button or toggle) smoothly scrolls pages/diffs (`wtype` or virtual scroll) at speed proportional to tilt angle.
  - Deliberate quick head-shake dismisses a notification (`omarchy notification dismiss`); nod confirms/advances.
  - Temple button + Superwhisper dictates review comments.

#### 16. Instant Privacy Blackout / Blur on Glance-Away *(Read-only)*
- **Idea:** Useful in cafés, planes, or offices: if someone walks up and you turn your head >50° away (or lift the glasses slightly before the 5 s take-off lock fires), immediately hide sensitive windows or apply a privacy blur shader on the laptop display (if on) / pause screen sharing.

---

### 5.4 Optics, Environment & Color Science

#### 17. True Tone White-Point Sync for AR Micro-OLEDs *(Read-only!)*
- **Idea:** Your MacBook M1's `aop-sensors-als` exposes live ambient **`in_colortemp_input` (Kelvin)**, and `hyprsunset` is already installed. Smoothly steer the XREAL display's color temperature to track room lighting (warm café vs cool daylight) so the floating virtual screen blends naturally over the translucent lenses with less eye fatigue.

#### 18. MacBook ALS → Auto-Brightness & Auto-Electrochromic Dimming *(Opt-in `52999` writes)*
- **Idea:** Read `aop-sensors-als` (`in_illuminance_input`, lux) to drive XREAL brightness (`0x271c`, `0..9`) and 3-step lens tint (`0x2727`):
  - Bright window / outdoor shade → bump OLED brightness + switch tint to `Dimmest`.
  - Dim room at night → drop brightness + `Lightest` or `Middle` tint.
  - Also expose manual brightness slider + 3-way tint picker directly in the `ruttydm.xreal` bar popup and wire Hyprland brightness keys when the glasses are focused.

#### 19. "Reality Peek" Auto-Transparency *(Built-in for Anchor mode; host extension only needed for Follow mode)*
- **Hardware note:** The XREAL 1S already has built-in **Auto Transparency** (`OSD → Spatial Screen → Auto Transparency`, enabled by default), which automatically clears the electrochromic lenses when you look away from the screen in **Anchor (3DoF)** mode.
- **Host-side gap it could still fill:** Built-in Auto Transparency only works in Anchor mode (not Follow mode). If you use **Follow mode**, `xreal-sense` could optionally watch absolute gravity pitch (`pitch < -30°` when glancing down at your keyboard/desk) to temporarily drop dimming to `Clear` and restore `Theater` when you look back up — or expose a hotkey/quick-peek toggle.

#### 20. Deep Focus Mode Tied to Lens Tint *(Opt-in `52999` or bar toggle)*
- **Idea:** One toggle in the bar widget (or switching tint to `Dimmest`): darkens the electrochromic lenses, enables Do-Not-Disturb notifications, dims/disables the laptop screen, and optionally starts focus audio — physical sensory isolation in one click.

#### 21. Custom Micro-OLED Anti-Halation Shader *(Read-only)*
- **Idea:** Birdbath optics can show faint haloing around pure `#FFFFFF` UI chrome or bright screen edges. Apply a lightweight Hyprland `decoration:screen_shader` only when the XREAL monitor is active (subtle edge soft-vignette, gentle peak-white rolloff, or monochrome/amber late-night reading filter).

---

### 5.5 Spatial Audio, Media & Ecosystem Bridges

#### 22. Head-Tracked Spatial Audio via PipeWire HRTF *(Read-only)*
- **Idea:** PipeWire's `libpipewire-module-filter-chain.so` supports SOFA/HRIR binaural spatialization (`libmysofa`). Feeding live `xreal-sense` yaw/pitch into the filter chain lets you:
  - **Anchor app audio to its Hyprland window position:** a video/meeting/music player tiled on the left column of your 21:9 Anchor screen stays audibly fixed on your left as you turn your head!
  - **Directional notifications & agent chimes:** a subtle sound cue comes from the left/right depending on which column/workspace an agent or chat notification fired in.
- **Caveat:** Requires `libmysofa` + a SOFA HRIR file and a tiny PipeWire parameter-update bridge (higher effort, very high "wow" factor).

#### 23. OpenTrack UDP Bridge (`127.0.0.1:4242`) + 3D Cinema Mode *(Read-only; SBS toggle opt-in `52999`)*
- **Idea:** A ~50-line sidecar subscribing to `xreal-sense.sock` at 120 Hz and emitting standard 6-double OpenTrack UDP packets. Instantly unlocks:
  - 3DoF head tracking in Linux flight/space/driving sims (native or Proton TrackIR games).
  - **`xrdome`** stereoscopic VR180 / 3D movie playback, paired with a one-click 2D↔3D Side-by-Side (`0x2822`) toggle in the bar widget.

#### 24. On-Host Temperature-Compensated Drift Calibration *(Read-only)*
- **Idea:** XREAL's factory config uses a gyro-bias-vs-temperature lookup table. Even without querying `0x271f`, `xreal-sense` can silently record stationary ZUPT bias samples tagged with `temperature_c` into `~/.local/state/xreal-sense/bias_curve.json`. Over a few sessions, the daemon builds a personal thermal bias curve for your exact headset, cutting cold-start yaw drift sharply.

#### 25. Presentation Teleprompter / Laser Pointer *(Read-only)*
- **Idea:** While screen-sharing or presenting: pin a small transparent Quickshell teleprompter/speaker-notes overlay in Follow mode (always softly visible in your upper view while only your slides go to the audience), or map head pitch/yaw to a smooth on-screen laser pointer when holding a hotkey.

#### 26. Future Hardware Hook: XREAL Eye Camera *(If You Ever Add It)*
- **Idea:** `0xcaff/xr-tools` exposes port `52997` / UVC activation for the snap-on grayscale camera, which would open up true 6DoF lean-in zoom, "someone approached my desk" presence alerts in `Dimmest` mode, and quick QR/document capture.

---

### 5.6 Netrunner / Cyberdeck Concepts *(Suggestions Only)*

Cyberpunk / Kiroshi-optics-style workflows built strictly on real hardware and software already present on this machine (Micro-OLED birdbath optics, 1000 Hz IMU, Quickshell, Hyprland shaders/zoom, PipeWire HRTF, Tailscale, Superwhisper, and Asahi M1 sensors):

#### 27. True Floating Hologram Mode ("Zero-Rectangle AR") *(Read-only; pairs with opt-in `Lightest` tint)*
- **Idea:** On Sony Micro-OLED birdbath optics, pure `#000000` pixels emit **zero light** and are optically transparent.
- Pair a dedicated **"Holo" Omarchy theme** (`#000000` wallpaper, `#000000` terminal & Quickshell backgrounds, crisp phosphor cyan/amber/red text, razor-thin glowing window borders) with electrochromic tint set to `Lightest`.
- The monitor rectangle disappears completely — terminals, agent streams, and HUD widgets float as translucent glowing holograms suspended in the physical room. Flip tint to `Dimmest` for instant blackout monitor mode.

#### 28. Quickhack Radial Wheel (Zero-Drift Gaze Flick) *(Read-only)*
- **Idea:** Hold a single modifier key (or temple button) → a Quickshell radial command wheel appears centered in your vision with context-aware slices depending on the focused app (terminal, editor, browser, or coding agent):
  - Flick your head ~8° toward a slice (*Up = Dictate / Prompt*, *Right = Send to Agent*, *Down = Kill / Dismiss*, *Left = Peek / Switch Workspace*) and release.
- **Why it's reliable:** Because it uses **relative angular flick** (`Δyaw, Δpitch`) from trigger-press, it suffers **zero yaw drift** and works identically in both Anchor and Follow mode.

#### 29. Kiroshi Scanner (Optic Zoom + Tactical Telemetry HUD) *(Read-only)*
- **Glance-Up Tactical HUD:** Hide the bar completely during normal work; glance sharply up (`pitch > +18°`) → a translucent Quickshell telemetry strip drops into view showing live Tailscale mesh peers & latencies, active coding agents & quota (`omarchy agent usage`), CPU/thermals, glasses die temperature, and unread `ntfy` pushes.
- **Optic Zoom:** Hold a trigger/temple button → animated Hyprland `cursor:zoom_factor` zoom + subtle scanline/vignette `decoration:screen_shader` + center reticle for inspecting dense logs, hex dumps, or diffs.

#### 30. Spatial Agent Swarm Deck ("Look + Speak Neural Link") *(Read-only + optional PipeWire HRTF / temple PTT)*
- **Idea:** Use a 21:9 (or 32:9) Anchor screen as a multi-agent command ring with running agents and remote hosts (T3 Code, Claude/Codex, remote SSH boxes, homelab nodes) tiled across spatial sectors.
  - When an agent finishes or hits a permission prompt, PipeWire HRTF plays a subtle directional chime from that sector's exact physical angle in your Bose open-ear speakers.
  - Turn your head to that column (Look-to-Focus highlights its border), hold a temple button → dictate your next instruction via `omarchy dictation superwhisper`, release → sent, completely hands-free.

#### 31. "Jack Out" Dead-Man's Switch & Black-ICE Privacy *(Read-only; Reality Peek uses opt-in `52999` dimmer)*
- **Physical Jack-Out:** Taking the glasses off *or* yanking the USB-C cable triggers a configurable security teardown: drop SSH keys (`ssh-add -D`), clear the Wayland clipboard (`wl-copy --clear`), mute the mic (`omarchy audio input mute`), and lock (`omarchy system lock`).
- **Invisible Public Screen + Reality Peek:** With `xreal laptop off`, nobody nearby can see a single pixel. Turning >45° toward someone walking up immediately snaps electrochromic tint to `Lightest` for natural eye contact while your workspace remains invisible to them.

#### 32. Headless Backpack Cyberdeck (Closed-Lid Run) *(Read-only)*
- **Idea:** Combine `worn == true` with `aop-sensors-las` (MacBook lid angle) + `omarchy system lid inhibit`: shut the laptop lid, leave it closed on a table or tucked in a bag, and drive a floating 171" 21:9 Hyprland desktop using a compact Bluetooth keyboard (or pure voice + temple buttons), with differential-IMU worn detection (`XREAL IMU − MacBook IMU`) for trains/flights.

#### 33. Live Peripheral Data Stream ("The Matrix Ticker") *(Read-only)*
- **Idea:** Pin a 1-line `#000000`-background Quickshell strip along the very top or bottom edge of vision streaming live `journalctl` errors, Tailscale peers, CI/git state, or `ntfy` alerts — virtually invisible until you glance at it; quick head-shake dismisses the current alert (`omarchy notification dismiss`).

#### 34. Kiroshi Glance-to-OCR & Peripheral Presence *(Future, requires snap-on XREAL Eye camera on port `52997`)*
- **Glance-to-OCR:** Look at a physical IP address, serial number, QR code, or server rack label → tap hotkey → local M1 OCR copies it straight to `wl-copy` (or opens SSH).
- **Peripheral Presence Alert:** While working in `Dimmest` blackout tint, lightweight local motion detection flashes a subtle corner HUD cue if someone approaches your desk.

---

### 5.7 Stereoscopic 3D, Real 3D, WebGL Holograms & Spatial Media *(Suggestions Only)*

The XREAL 1S has **1920×1200 per-eye Sony Micro-OLED panels** (`3840×1200` binocular) and two complementary 3D paths that run natively on Apple Silicon Linux without needing x86 SteamVR:

#### 35. On-Glasses "Real 3D" (Live 2D → 3D on the X1 Chip) *(Zero Host CPU/GPU)*
- **Capability:** The XREAL 1S X1 chip converts any regular 2D video, stream, photo, or game into real-time stereoscopic 3D locally (`OSD → Spatial Screen → 3D Mode → Real 3D` with adjustable depth strengths).
- **Future `xreal-sense` enhancement:** Probe whether `NRGlassesSetInputMode` (`10274`) or a companion RPC exposes `Half SBS` / `Real 3D` / depth strength directly over port `52999` so it can be toggled from `xreal-panel` and saved into profiles.

#### 36. `xreal-cinema` Auto-3D & Head-Tracked VR180 / 360° Player (`mpv`) *(Opt-in `52999` 3D SBS)*
- **Native 3D Cinema:** Full-SBS (`3840×1080`, zero horizontal compression) and Half-SBS (`1920×1080`) route each half cleanly to one eye with zero crosstalk. `mpv` natively handles SBS, Over-Under (`--vf=stereo3d`), and converted iPhone/Vision Pro spatial videos.
- **Auto-switching wrapper (`xreal-cinema <file>`):** Detect 3D layout from filename/metadata, save current profile, switch glasses to `3D SBS` + `Theater` dimming, fullscreen `mpv` on the glasses output, and cleanly restore `2D` + previous profile on exit.
- **Head-tracked VR180 3D / 360°:** Drive `mpv`'s `v360` video filter live from `$XDG_RUNTIME_DIR/xreal-sense.sock` via `mpv`'s JSON IPC socket (`yaw/pitch/roll` at 60–120 Hz) for smooth native aarch64 VR180/360° playback.

#### 37. True Binocular 3D WebGL / Holograms / Gaussian Splats (`xreal-sense` WebSocket Bridge)
- **Idea:** Add a lightweight local WebSocket bridge (`ws://127.0.0.1:...`) streaming `xreal-sense` orientation at 60–120 Hz to fullscreen Chromium / Qt Quick 3D apps rendering `StereoCamera` side-by-side in 3D SBS mode.
- **Why it's uniquely powerful on M1 Linux:** Zero Monado/OpenXR/x86 overhead, full native Apple M1 GPU performance, and because `#000000` is optically transparent on birdbath Micro-OLEDs (with `Clear` lens tint):
  - **True 3D Floating Holograms:** real Z-depth UIs, 3D Tailscale/agent fleet graphs, or audio visualizers floating directly in your physical room.
  - **3D Gaussian Splats & Models:** inspect `.splat` / `.ply` / `.glb` scenes in true binocular depth with 3DoF head tracking.

#### 38. Native Stereoscopic 3D Gaming & Emulators on Apple M1
- Several Linux aarch64 emulators support **Side-by-Side 3D output** out of the box:
  - **Azahar / Citra (Nintendo 3DS):** native stereo 3DS games on giant crisp OLED panels.
  - **Dolphin (GameCube / Wii)** and **PPSSPP:** built-in SBS 3D rendering modes.
- Pair with the **OpenTrack UDP (`127.0.0.1:4242`)** bridge for head-tracked cockpit/camera views in supported Linux sims.
- *OpenXR / Monado caveat:* Monado runs basic OpenXR demos on Linux aarch64, whereas mainstream PCVR titles remain x86_64/SteamVR-bound — making **SBS + `xreal-sense` IMU** the cleanest high-FPS 3D path on Asahi Linux.

#### 39. Hyprland 3D Tiled Desktop — Three Tiers Evaluated
Explored on Hyprland `0.57.2` (`/usr/include/hyprland/src` + `LayerShellQt 6.8.3` verified installed):
- **Option 1 (Chosen First — Daily Driver): Head-Tracked 3D Parallax Desktop (`xreal-parallax`):**
  - Native 2D display (`1920×1080 @ 120 Hz` or `21:9 @ 90 Hz`) → **zero text degradation**, 100% crash-safe, survives Hyprland upgrades.
  - Dedicated lightweight Qt6 + `LayerShellQt` (`LayerBottom`, XREAL monitor only, empty input mask so zero click/focus interference) connected directly to `$XDG_RUNTIME_DIR/xreal-sense.sock` at 60–120 Hz via `QLocalSocket` (0% GPU/CPU when disabled, unplugged, or `not_worn`).
  - **Visual Modes:**
    1. **Omarchy Wallpaper Parallax:** live-watches `~/.local/state/omarchy/current/background` (1.12× overscan) + optional subtle foreground ambient depth plane (perspective micro-grid / floating dust at 1.8× parallax) so static wallpapers gain true multi-plane depth.
    2. **2.5D Depth-Map Displacement Shader (optional):** GLSL fragment shader warps the current wallpaper per-pixel using a cached depth map (foreground elements shift more than sky/distant hills).
    3. **Spatial Void / Cyber Horizon:** pure `#000000` (transparent on birdbath OLED) or theme-dark 3-layer 3D starfield / perspective grid.
  - **Floating-Tile Cast Shadows (GPU, Zero Compositor Overhead):** subscribes to Hyprland `socket2` window geometry events (zero polling) and renders soft blurred drop shadows *behind* each tiled/floating window directly onto the moving parallax background — shifting opposite the wallpaper (`+0.35×`), with the active/floating window casting a deeper/wider shadow so tiles physically appear suspended above the background.
  - **Tracking Math:** default **Spring (Drift-Free)** leaky high-pass filter (`dx += k * gyro * dt`, gentle spring return `τ ≈ 4–6 s` + gravity pitch/roll) so it never drifts or pins against an edge in either Anchor or Follow mode; optional **Anchor-Locked** mode (`rel_yaw`, `rel_pitch`).
  - **Optional "Floating Glass" Boost:** opt-in subtle gaps / rounding / inactive translucency boost while parallax is active, cleanly restored on toggle-off.
  - **Full `xreal-sense` Integration:** `[parallax]` section in `config.toml` (hot-reloadable), configurable in **`xreal-panel`** (Mode, Depth Strength, Tracking Mode, Tile Cast Shadows, Floating Glass Boost), and savable per **Profile**.
- **Option 2 (Future Experiment): Binocular Stereoscopic Hyprland C++ Plugin (`Full-SBS 3840×1080`):**
  - Hook `CHyprOpenGLImpl` to render Left/Right halves with per-layer horizontal disparity (`wallpaper = 0 px`, `unfocused tiles = +6 px`, `active/floating = +14 px`, `bar/popups = +18 px`).
  - Requires testing whether `apple-dcp` negotiates `3840×1080` Full-SBS cleanly, matching pointer coordinate transform, and rebuilding across Hyprland ABI updates.
- **Option 3 (Tested / Not Ideal for Coding): Built-In XREAL 1S `Real 3D`:**
  - Zero-code on-chip 2D→3D conversion (`OSD → Spatial Screen → 3D Mode → Real 3D`). Fun for media/dashboards, but AI depth estimation introduces slight shimmer on small code text.

---

### 5.8 Advanced Sensor, Full-SBS & Programmable-Lens Concepts *(Suggestions Only)*

#### 40. Holofacts — Dual-Mode Stereoscopic 3D & 2.5D HTML Artifacts *(See `docs/HOLOFACTS.md`)*
- Single-file, agent-authored HTML visualizations that render as interactive **Mono 3D** inline inside T3 Code (`html_render`) and pop out into **true Full-SBS `3840×1080` floating holograms** (`#000000` transparent OLED) via `holofact-view`, with zero DP flicker when `hypr-xreal-sbs.so` is already active (plus optional tiled `xreal-sbs-tile` panes).
- Two formats optimized for AI agents: **Type A** (Three.js volumetric 3D + `holofact-stereo.js` off-axis frustums + `Holofact.card()` typography) and **Type B** (2.5D `data-depth` HTML/SVG layered holograms for crisp text/architecture).

#### 41. Binocular "Stereo Diff" Comparator (UI & Visual Regression QA) *(Opt-in `52999` 3D SBS)*
- Display a **Before** screenshot in the Left eye and an **After** screenshot in the Right eye in Full-SBS (`3840×1080`).
- Identical regions fuse completely flat while *any* 1 px layout shift, kerning change, or color delta immediately shimmers or pops in depth via binocular rivalry/stereopsis — spotting UI regressions in <1 second without flipping tabs.

#### 42. Live 3D T3 Agent Constellation & 3D Async Flamegraphs *(Full-SBS + local IPC)*
- **Multi-Agent Swarm Map:** live 3D graph of active T3 sessions/subagents as floating orbs wired to the files they are editing, pulsing on tool calls and shifting amber when blocked or waiting for input.
- **3D Async Flamegraphs / Traces:** map **X** = time, **Y** = stack depth, **Z** = thread / async task / service so cross-thread causality and lock waits become immediately visible in depth.

#### 43. 2D → Live 3D "Looking-Glass" Portal (Depth Anything V2 on Apple M1) *(Full-SBS)*
- Run a lightweight depth-estimation model locally on the M1 GPU against any photo, street view, Figma mockup, or live webcam feed, warping it into real-time stereoscopic Left/Right views with head-tracked parallax.

#### 44. Holographic `.splat` / `.glb` / CAD Inspection Bench *(Full-SBS)*
- Drop iPhone 3D Gaussian Splat scans (`.splat`/`.ply` via WebGL2) or 3D-printing/CAD meshes (`.stl`/`.glb`) into a `#000000` Full-SBS viewer to inspect objects floating at physical scale in your room while leaning around them.

#### 45. Temple "Double-Tap" Impulse Gesture Detector *(100% Passive, Port `52998`)*
- Exploits the **1000 Hz IMU** (1 ms resolution) rigidly mounted inside the frame: a light fingertip double-tap on the temple arm produces a distinct 5–15 ms high-frequency accelerometer impulse with near-zero net angular rotation — completely separable from head turns or walking.
- Bindable to **Superwhisper** push-to-talk, `Clear ↔ Theater` lens tint toggle, 3DoF recenter, or notification dismissal without hunting for physical temple buttons.

#### 46. "Look + Speak" Spatial Agent Commander (XREAL + Superwhisper + T3 Code) *(Read-only)*
- Arrange 2–3 T3 sessions / terminals across Ultrawide (or scrolling Hyprland workspaces). Look at a session + double-tap the temple (or PTT key) → Hyprland focuses the gazed window and **Superwhisper** transcribes directly into that agent's input box while reclined.

#### 47. Armed Head-Nod / Head-Shake Triage *(Read-only)*
- Opens a short 3-second armed gesture window when a yes/no confirmation or permission prompt pops up while hands-off: **double-nod** approves/continues, **head-shake** rejects/dismisses (zero accidental triggers outside the armed window).

#### 48. Compass-Anchored Invisible Room Zones (400 Hz Magnetometer) *(Read-only + optional `52999` dimmer)*
- Fuse the existing **400 Hz 3-axis magnetometer** stream on port `52998` with the gyro to eliminate room-relative yaw drift and define physical room triggers:
  - Look down toward physical MacBook keyboard / coffee → auto-fade to pure `#000000` + `Clear` tint.
  - Turn 45° left toward a wall → reveal a persistent ambient HUD (calendar, active T3 threads, system telemetry) that vanishes when you look back to center.

#### 49. Stillness Breathing & Micro-Pulse AR Pacer (1000 Hz Ballistocardiography) *(Read-only + optional dimmer)*
- While resting still in a reclined chair, a 1000 Hz head-mounted IMU detects slow respiratory oscillation (~0.2–0.35 Hz). Pair with a pure-black `#000000` luminous AR breathing ring (and optional gentle lens dimming cadence) for a 2-minute focus reset without removing the glasses.

#### 50. Context-Aware Smart Lens Dimming & PipeWire Audio 3D Visualizer *(Opt-in `52999` dimmer)*
- **Smart Lenses (`Clear / Shade / Theater`):** Hyprland + PipeWire rules auto-snap to **`Theater`** on fullscreen video (`mpv`/browser), **`Shade`** (or **`Clear`** in `xreal-holo`) while coding, instant **`Clear`** + window dim on an "eye contact" shortcut when someone talks to you, and **`Theater → Clear`** as a physical Pomodoro break cue.
- **PipeWire FFT → Full-SBS 3D Visualizer:** Tap the XREAL sink monitor for real-time audio FFT bands driving a 60 fps `#000000` WebGL2 volumetric visualizer floating in your room while listening on the Bose speakers.

---

### 5.9 Status & Quick Comparison Matrix

| Feature / Idea | Status | Needs `52999` Writes? | Effort | Daily Utility |
| --- | --- | --- | --- | --- |
| Worn detection + lock/pause/laptop *(core deliverable)* | **✅ Implemented** | No | Low | Very High |
| Smart idle inhibit while worn | **✅ Implemented** | No | Very Low | Very High |
| Audio follow-me (Bose ↔ laptop, protects BT/AirPlay/headphones) | **✅ Implemented** | No | Low | High |
| Safe port `52999` controls + named profiles + live hot-reload | **✅ Implemented** | Yes (allowlisted) | Medium | Very High |
| Bar `KeyboardPanel` + standalone `xreal-panel` Control Panel (Rune) | **✅ Implemented** | Yes (allowlisted) | Medium | Very High |
| Laptop keyboard brightness keys (`F1/F2`) → XREAL + Omarchy OSD | **✅ Implemented** | Yes (allowlisted) | Low | Very High |
| True Tone white-point sync (`in_colortemp_input` + `hyprsunset`) | *Skipped (using Omarchy Nightlight)* | No | Low | — |
| Hyprland 3D Parallax Desktop (`xreal-parallax` + Animations + Floating Tile Shadows) | **✅ Implemented** | No | Medium | Very High / Cool |
| True Floating Hologram Mode (`xreal-holo` `#000000` Omarchy theme + `Holo` profile) | **✅ Implemented** | Optional (Clear tint) | Low | High / Cool |
| Holofacts — Dual-mode 3D & 2.5D Stereoscopic HTML Artifacts (`docs/HOLOFACTS.md`) | **In Planning** | Optional (SBS) | Medium | Very High / Wow |
| Binocular Stereoscopic Hyprland C++ Plugin (`Full-SBS 3840×1080`) | **Gate 1–2 Verified / Gate 3 Designed** | Yes (3D SBS) | High | Experimental / Wow |
| Temple double-tap gesture detector (1000 Hz IMU → Superwhisper / dimmer / recenter) | Suggestion | No | Low | Very High |
| App- & Pomodoro-aware smart electrochromic dimming (`Clear / Shade / Theater`) | Suggestion | Yes (allowlisted) | Low | High |
| Binocular "Stereo Diff" visual regression comparator (Left=Before / Right=After) | Suggestion | Yes (SBS) | Very Low | High (UI QA) |
| "Look + Speak" spatial agent commander (gaze focus + Superwhisper + T3 Code) | Suggestion | No | Medium | Very High |
| Live 3D T3 Agent Constellation & 3D Async Flamegraphs | Suggestion | Optional (SBS) | Medium | High / Wow |
| Armed head-nod / head-shake quick prompt triage | Suggestion | No | Low | Medium–High |
| Compass-anchored invisible room HUD zones (400 Hz magnetometer) | Suggestion | Optional (dimmer) | Medium | High / Cool |
| 2D → Live 3D Depth Anything V2 portal & `.splat`/CAD holographic bench | Suggestion | Yes (SBS) | Medium | High / Fun |
| 1000 Hz stillness breathing pacer & PipeWire FFT Full-SBS 3D music visualizer | Suggestion | Optional (dimmer/SBS) | Low–Med | Fun / Wellness |
| Reality Peek in Follow mode *(Anchor mode already has built-in Auto Transparency)* | Suggestion | Yes (allowlisted) | Low | Medium |
| Self-calibrating Look-to-Focus + MAGIC gaze-warp (21:9 Anchor) | Suggestion | No | Medium | Very High |
| Quickhack radial wheel (zero-drift gaze flick in Quickshell) | Suggestion | No | Medium | High / Cool |
| `xreal-cinema` 3D SBS / VR180 `mpv` + WebSocket 3D WebGL holograms | Suggestion | Optional (SBS) | Low–Med | High / Fun |
| Stereoscopic 3D emulators (Azahar 3DS, Dolphin, PPSSPP) + OpenTrack | Suggestion | Optional (SBS) | Low | Niche / Fun |
| Lid-angle clamshell / headless cyberdeck (`aop-sensors-las`) | Suggestion | No | Low | High |
| "Jack Out" dead-man's switch (`ssh-add -D`, clipboard clear, lock) | Suggestion | No | Very Low | High |
| Kiroshi scanner (optic zoom + glance-up tactical telemetry HUD) | Suggestion | No | Medium | High |
| Head-nudged Hyprland scrolling tape (120 Hz 16:10) | Suggestion | No | Medium | High |
| Live peripheral data ticker (`#000000` Quickshell strip) | Suggestion | No | Low | Medium |
| Spatial multi-agent cockpit + Superwhisper temple PTT | Suggestion | Passive / opt-in | Medium | Very High |
| Travel-proof differential IMU (`glasses - laptop`) | Suggestion | No | Medium | Medium (High if traveling) |
| MacBook ALS auto-brightness & auto-dimming | Suggestion | Yes (allowlisted) | Low | High |
| 20-20-20 eye break (with auto-clear lenses) & posture coach | Suggestion | Optional | Low | Medium |
| On-host thermal gyro-bias learning | Suggestion | No | Low | High (improves focus) |
| PipeWire HRTF head-tracked spatial audio | Suggestion | No | High | Experimental / Awesome |
| XREAL Eye glance-to-OCR & peripheral presence alert | Future | Camera (`52997`) | High | Future (needs Eye hardware) |
