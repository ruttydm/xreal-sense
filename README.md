# xreal-sense

A lightweight, low-latency Rust background daemon and CLI for **XREAL 1S** (and XREAL One / One Pro) glasses on Linux.

Built and verified on a MacBook Pro M1 running Asahi Linux (`aarch64`) with **Omarchy / Hyprland**, `xreal-sense` works **alongside** the glasses' native X1-chip 3DoF Anchor / Follow / Ultrawide modes rather than replacing them:

- **Zero-root, zero-write IMU streaming:** dynamically discovers the glasses' USB Ethernet link by USB vendor `3318`, connects read-only to TCP port `52998`, and auto-reconnects across unplug/replug.
- **0% CPU when unplugged:** parks on Linux `NETLINK_ROUTE` (`RTMGRP_LINK | RTMGRP_IPV4_IFADDR`) with no polling loop (~2–4 MB RSS, ~2.7% CPU while actively fusing 1,000 Hz IMU + 400 Hz Mag).
- **6-DOF Madgwick orientation + online gyro bias tracking (ZUPT):** publishes quaternion (`[w, x, y, z]`), gravity-referenced `yaw / pitch / roll`, recenterable `relative_deg`, and raw gyro / accel / magnetometer / die temperature.
- **Motion-based worn detection with asymmetric hysteresis:** distinguishes sitting dead still on a desk/armchair from calmly wearing the glasses (even reclined) using 50 ms bucket-averaged angular velocity RMS + integrated angular excursion.
- **Configurable desktop actions:**
  - **Take-off:** pauses media (`playerctl`, falling back to MPRIS2 over `busctl --user`), routes audio back to laptop speakers (if still on XREAL), releases idle inhibit, turns the laptop display back on (`xreal laptop on`), and locks the session (`omarchy system lock`).
  - **Put-on / Worn:** acquires **Smart Idle Inhibit** (`omarchy toggle idle stay-awake`, respecting manual Stay Awake and crash-safe via `$XDG_RUNTIME_DIR/xreal-sense.idle-owned`), routes audio to the XREAL Bose speakers via PipeWire (**Audio Follow-Me**, never overriding Bluetooth, AirPlay, wired headphones, or other external USB DACs), and turns the laptop display back off when `xreal` auto mode is enabled (and not mirroring).
- **Safe port `52999` hardware controls & named profiles:** adjust Brightness (`0..9`), Electrochromic Dimming (`Clear` / `Shade` / `Theater`), Color Temperature (`0..8`), UltraWide Mode (`21:9`), Stabilizer, 3D Mode (`2D` / `3D SBS`), Auto Shutdown (`30s`..`Never`), Proximity Auto-Sleep, and X1 Recenter — plus save/apply named presets (`~/.config/xreal-sense/profiles.toml`) combining hardware, display, and automation settings.
- **Two-tier Omarchy UI:** fast bar `KeyboardPanel` dropdown for daily controls & 1-click profile switching + standalone **`xreal-panel`** Control Panel (`panel/`, built on [Rune](https://github.com/anomalyco/rune)) with live Omarchy theming and head tracking.
- **Head-tracked 3D Parallax Desktop (`xreal-parallax`):** optional GPU-rendered `LayerShellQt` background layer exclusively on the XREAL display (`wallpaper`, `wallpaper_grid`, `void_stars`, `cyber_grid`) with drift-free spring head tracking, live Hyprland floating-tile cast drop-shadows, and an opt-in Floating Glass boost — auto-stopped when unplugged for 0% idle overhead.
- **Future-ready NDJSON Unix socket (`$XDG_RUNTIME_DIR/xreal-sense.sock`):** versioned JSON-lines stream with per-client rate/topic subscriptions and `recenter` / `recalibrate` / `reload_config` commands — designed so look-to-focus, head gestures, OpenTrack bridges, and bar widgets drop right in.

---

## Decoded Port `52998` Packet Format

Unlike older XREAL Air models (which used custom USB HID reports), the X1-chip XREAL One / One Pro / 1S glasses expose two USB Ethernet links (`cdc_ncm` at `169.254.2.1` and `cdc_ether` at `169.254.1.1`) via NetworkManager DHCP. Connecting read-only to TCP port `52998` immediately streams fixed **134-byte** little-endian sensor records with no handshake and no root privileges.

### Prior Art
This parser builds on and cross-checks community reverse engineering from:
- [`0xcaff/xr-tools`](https://github.com/0xcaff/xr-tools) (`xreal_one_driver/src/proto/net/reports.rs`)
- [`Skarian/one-xr`](https://github.com/Skarian/one-xr) (`OneXrReportMessageParser.kt`)
- [`kevindurb/xreal-linux`](https://github.com/kevindurb/xreal-linux) (`docs/findings.md`, `docs/axis-map.json`, `docs/xreal-link-messages.md`)
- [`SamiMitwalli/One-Pro-IMU-Retriever-Demo`](https://github.com/SamiMitwalli/One-Pro-IMU-Retriever-Demo)

### Wire Layout (134 bytes total)

#### Outer Frame Header (6 bytes)
| Frame Offset | Size | Encoding | Field | Value |
| --- | --- | --- | --- | --- |
| `0..2` | 2 B | Raw | `magic` | `0x28 0x36` (alt older firmware: `0x27 0x36`) |
| `2..6` | 4 B | `u32` BE | `body_len` | `0x00000080` (`128` bytes) |

#### 128-Byte Report Body (offsets relative to byte `6` of the frame)
| Body Offset | Frame Offset | Size | Encoding | Field | Notes |
| --- | --- | --- | --- | --- | --- |
| `0x00..0x08` | `6..14` | 8 B | `u64` LE | `device_id` | Device/session header bytes (varies across sessions) |
| `0x08..0x10` | `14..22` | 8 B | `u64` LE | `hmd_time_nanos` | Monotonic hardware clock in nanoseconds (~1.000 ms steps) |
| `0x10..0x18` | `22..30` | 8 B | `u64` LE | `reserved_10` | Incrementing sequence/counter |
| `0x18..0x1c` | `30..34` | 4 B | `u32` LE | `report_type` | `0x0000000B` = IMU, `0x00000004` = Magnetometer |
| `0x1c..0x28` | `34..46` | 12 B | `3 × f32` LE | `gx, gy, gz` | Gyroscope (`rad/s`), valid on `0x0B` IMU reports |
| `0x28..0x34` | `46..58` | 12 B | `3 × f32` LE | `ax, ay, az` | Accelerometer (`m/s²`), valid on `0x0B` IMU reports |
| `0x34..0x40` | `58..70` | 12 B | `3 × f32` LE | `mx, my, mz` | Magnetometer (`µT`), valid on `0x04` Mag reports |
| `0x40..0x44` | `70..74` | 4 B | `f32` LE | `temperature_c` | IMU die temperature (`°C`) |
| `0x44` | `74` | 1 B | `u8` | `imu_id` | Sensor index |
| `0x45..0x48` | `75..78` | 3 B | `[u8; 3]` | `frame_id` | 24-bit incrementing frame counter |
| `0x48..0x80` | `78..134` | 56 B | Raw | `tail` | Sensor marker (`00 40 1f 00 00 40` on IMU) + static padding/pointers |

### How We Verified It on Hardware (XREAL 1S `3318:043e`, fw `1.9.1.20260914175625`)

All protocol checks were performed directly against a live XREAL 1S via `xreal-sense probe --sniff-control`:

1. **Framing & sample rates:**
   - Captured `5,599` frames in `4.00 s` (`1,399.3 Hz`) with **0 dropped bytes**: `4,000` IMU (`0x0B`, `999.7 Hz`) + `1,599` Magnetometer (`0x04`, `399.8 Hz`).
   - Hardware clock delta matched wall clock (`3.999 s` vs `4.001 s`); die temperature read `36.0–41.9 °C`; magnetometer read `[-0.22, +13.31, -27.26] µT`.
   - Trailing bytes `body[0x48..0x80]` only flipped on the IMU-vs-Mag marker bytes (and contained static userspace pointer residue), confirming no wear/proximity flag lives in port `52998`.
   - Passive read-only listening on port `52999` received periodic `0x278a` protobuf temperature notifications (~10 s / 20 s intervals, ~`42–53 °C`) and no unsolicited wear events.
2. **Coordinate frame & gravity sign (RDF → Head Frame):**
   - Upright on an armchair rest (tilted slightly forward ~12.5°): `accel = [-0.105, -9.495, -2.100] m/s²` (`|a| = 9.72`).
   - Worn in a reclined chair (tilted back ~16°): `accel = [-0.236, -9.356, +2.702] m/s²` (`|a| = 9.74`).
   - Together with `kevindurb/xreal-linux`'s measured XREAL 1S gyro signs (`pitch-up = +gx`, `yaw-right = +gy`, `roll-right = +gz`), this confirms the raw IMU uses a right-handed **RDF** frame (`+X = Right`, `+Y = Down`, `+Z = Forward`).
   - `xreal-sense` applies the proper `SO(3)` 180° rotation around `+X` (`[x, -y, -z]`) into a `+Y = Up` head frame (`+X = Right`, `+Y = Up`, `+Z = Back`), yielding intuitive gravity-aligned Euler angles (`+yaw = left`, `+pitch = up`, `-roll = tilt right ear down`, upright level = `0°` roll).
3. **Worn detection (proximity query vs live motion baseline):**
   - We tested the read-only `NRProximityGetWearingState` (`0x273c`) query on port `52999`: although accepted by the glasses (`1.9.1.20260914175625`), it stayed latched at `1` (`22 02 10 01`) both while resting on an armchair and after putting the glasses back on, making it unreliable on its own.
   - Comparing 54 seconds untouched on an armchair rest against calmly wearing the glasses in a reclined chair revealed a **~34× separation** once gyro samples are averaged into 50 ms buckets (filtering 1 kHz MEMS white noise while preserving 0.1–10 Hz human micro-motion):

| Measured State (XREAL 1S) | 50 ms-averaged gyro RMS (`lp50_rms`) | Raw 1 kHz gyro RMS | Accel 3D std-dev |
| --- | --- | --- | --- |
| **Untouched on armchair rest (54 s)** | **`0.00035 – 0.00085 rad/s`** (avg `0.00050`) | `0.0022 – 0.0029 rad/s` | `0.030 – 0.032 m/s²` |
| **Calmly worn in reclined chair** | **`~0.007 – 0.017 rad/s`** *(quietest 50 ms slice: `0.00240`)* | `0.0075 – 0.20 rad/s` | `0.048 – 0.084 m/s²` |

   - The default stillness cutoff (`still_gyro_rms = 0.0022 rad/s`, `still_accel_std = 0.045 m/s²`, `still_angle_excursion_deg = 0.18°/s`) sits cleanly in the middle of that gap with >2.5× margin on both sides, while requiring net angular displacement (`move_angle_excursion_deg = 1.2°/s`) for put-on so desk typing vibrations don't cause false wakeups.

---

## Install & Run

### Build and install systemd user service
```bash
./scripts/install.sh
```
This builds the stripped release binaries of the daemon and the **`xreal-panel`** Control Panel and (when `cmake` + Qt6 + `LayerShellQt` are installed) the **`xreal-parallax`** 3D depth layer. The panel's first build downloads the Rune UI framework and takes several minutes (`XREAL_PANEL_JOBS` sets its build jobs, 2 by default). It then installs:
- `~/.local/bin/xreal-sense`
- `~/.local/bin/xreal-panel` & `~/.local/share/applications/xreal-panel.desktop`
- `~/.local/bin/xreal-parallax`
- `~/.config/systemd/user/xreal-sense.service`
- `~/.config/xreal-sense/config.toml` (only if not already present)

and enables + starts `xreal-sense.service`.

### CLI Usage
```bash
# Sensor daemon status & streaming
xreal-sense status              # compact JSON snapshot (fast, ~2 ms)
xreal-sense status --human      # human-readable device, worn, motion & pose summary
xreal-sense status --pretty     # pretty-printed JSON

xreal-sense watch               # stream NDJSON state + events (default 30 Hz)
xreal-sense watch --rate 60     # stream at 60 Hz (for look-to-focus / gestures)
xreal-sense watch --events-only # emit only discrete events (connected/disconnected/worn_changed)
xreal-sense watch --human       # live single-line terminal dashboard

xreal-sense recenter            # zero relative yaw/pitch/roll reference on daemon
xreal-sense recalibrate         # restart online stationary gyro bias calibration

# Safe port 52999 glasses controls (gated behind [glasses_control] enabled = true)
xreal-sense glasses status --human
xreal-sense glasses set brightness 7             # 0..9
xreal-sense glasses step brightness up --osd     # up | down | min | max (with Omarchy OSD)
xreal-sense glasses step dimmer up --osd         # Clear <-> Shade <-> Theater (with OSD)
xreal-sense glasses set dimmer theater           # clear | shade | theater
xreal-sense glasses set color-temp 4             # 0..8 (0=Warmer, 4=Standard, 8=Cooler)
xreal-sense glasses set size 110                 # virtual screen size, 80..130 %
xreal-sense glasses set distance 3.5             # virtual screen distance, 1..10 m
xreal-sense glasses step size up --osd           # up | down (5 %) | min | max | -10
xreal-sense glasses step distance down --osd     # up | down (0.5 m) | min | max | +0.1
xreal-sense glasses set ultrawide on             # on | off (21:9 virtual monitor)
xreal-sense glasses set stabilizer on            # on | off
xreal-sense glasses set mode-3d off              # on | off (2D / 3D SBS)
xreal-sense glasses set auto-shutdown 10m        # 30s | 5m | 10m | 20m | 1h | never
xreal-sense glasses set proximity-sleep on       # on | off
xreal-sense glasses recenter                     # recenter X1 spatial view + host pose

# Named profiles (~/.config/xreal-sense/profiles.toml)
xreal-sense profile list
xreal-sense profile save "Current" --description "Default live XREAL 1S settings"
xreal-sense profile apply current
xreal-sense profile delete current

# Live configuration (atomically saves config.toml & hot-reloads the running daemon)
xreal-sense config get                           # print effective TOML
xreal-sense config get --json                    # print effective JSON
xreal-sense config set worn.preset reclined      # strict | normal | reclined
xreal-sense config set worn.off_delay_secs 8
xreal-sense config set audio.follow_me true
xreal-sense config set parallax.enabled true     # start 3D parallax layer on XREAL display
xreal-sense config set parallax.style cyber_grid # wallpaper | wallpaper_grid | void_stars | cyber_grid

# Launch the standalone Control Panel (also available in app launcher & bar widget)
xreal-panel                                      # opens the Glasses page
xreal-panel --tab profiles                       # glasses | desktop | profiles | automation | sensors

# Direct strictly read-only hardware probe (works even with daemon stopped)
xreal-sense probe --duration 5 --sniff-control
```

---

## Port `52999` Safe Hardware Control Allowlist

TCP port `52999` uses a length-prefixed protobuf RPC framing (`[u16 BE magic][u32 BE len][u32 BE tx_id | 0x80000000][protobuf]`). Verified on XREAL 1S firmware `1.9.1.20260914175625` (`HW GF_6`), `xreal-sense` strictly allowlists only safe display, optics, spatial, sleep, and recenter commands (gated behind `[glasses_control] enabled = true`):

| Setting | Read ID | Write ID | Allowed Values |
| --- | --- | --- | --- |
| Brightness | `10011` (count `10010`) | `10012` | `0..9` |
| Electrochromic Dimming | `10022` (raw `10119`) | `10023` | `0` (`clear`), `1` (`shade`), `2` (`theater`) |
| Color Temperature | `10271` (count `10270`) | `10272` | `0..8` (`4` = Standard) |
| Screen Size † | `0x289d` (range `0x289c`) | `0x289e` | `80..130 %` (narrower in UltraWide) |
| Screen Distance † | `0x28a0` (range `0x289f`) | `0x28a1` | `1.0..10.0 m` |
| Screen Diagonal † | `0x28b9` | — | inches, read-only |
| UltraWide Mode (21:9) | `10277` | `10278` | `0` (`off`), `1` (`on`) |
| Stabilizer (EIS) | `0x28a6` | `0x28a7` | `0` (`off`), `1` (`on`) |
| 3D Input Mode | `10273` | `10274` | `0` (`2D`), `1` (`3D SBS`) |
| Auto Shutdown | `10246` (secs `10005`) | `10247` | `0..5` (`30s`, `5m`, `10m`, `20m`, `1h`, `never`) |
| Proximity Auto-Sleep | `10008` | `10009` | `0` (`off`), `1` (`on`) |
| Recenter | — | `10279` | one-shot `{}` |

† Not yet tested on an XREAL 1S. The IDs come from XREAL's own firmware library, and another project uses size and distance on an XREAL One; see [`docs/RESEARCH_AND_IDEAS.md`](docs/RESEARCH_AND_IDEAS.md) §4.1. The controls stay hidden if the glasses don't answer.

**Size and distance.** The glasses keep separate values for 2D, 3D and UltraWide. In 2D, changing the distance also changes how large the screen looks; in 3D and UltraWide the apparent size stays the same. Profiles save both values. Right after a mode switch the glasses report "busy" for a few seconds, so `xreal-sense` retries for up to 12 s.

To use hotkeys, bind the `step` commands in `~/.config/hypr/bindings.lua`, for example `xreal-sense glasses step size up --osd`.

Device metadata, X1 chip temperature (`10121`), audio protocol (`10091`, `UAC`), and amp volume (`10218`) are **read-only**. Firmware flashing, reboot, shutdown, storage wipe, and audio protocol switching commands are permanently excluded from the codebase.

---

## Unix Socket API (`$XDG_RUNTIME_DIR/xreal-sense.sock`)

Newline-delimited JSON (`v: 1`), bidirectional:

- **On connect**, the daemon immediately writes one `"type": "state"` JSON line, then streams `"type": "state"` updates while connected plus immediate `"type": "event"` lines (`connected`, `disconnected`, `worn_changed`, `recentered`, `recalibrated`, `config_reloaded`, `actions_executed`).
- **Client commands** (optional JSON lines):
  - `{"cmd":"status"}` — request an immediate state snapshot
  - `{"cmd":"subscribe","rate_hz":60,"events_only":false}` — tune per-client stream rate (`0.2..120` Hz) or subscribe to discrete events only
  - `{"cmd":"recenter"}` / `{"cmd":"recalibrate"}` / `{"cmd":"reload_config"}` — control pose reference, ZUPT bias, or live config reload (returns `"type": "ack"`)

### Example `state` line
```json
{
  "v": 1,
  "type": "state",
  "ts_ms": 1797447225146,
  "connected": true,
  "device": {
    "vendor_id": "3318",
    "product_id": "043e",
    "product": "XREAL 1S",
    "interface": "enu1i1",
    "driver": "cdc_ncm",
    "peer": "169.254.2.1:52998",
    "device_id": 547218205152,
    "imu_hz": 1000.0
  },
  "worn": {
    "state": "worn",
    "worn": true,
    "confidence": 0.95,
    "source": "motion",
    "since_ms": 1797447189288,
    "motion": {
      "gyro_rms": 0.0132,
      "raw_gyro_rms": 0.0184,
      "accel_std": 0.0537,
      "angle_excursion_deg": 0.46,
      "still_secs": 0.0,
      "move_secs": 16.1,
      "upside_down": false
    }
  },
  "pose": {
    "device_time_ns": 20959402592,
    "quat": [0.988, 0.143, -0.041, -0.043],
    "euler_deg": { "yaw": -5.5, "pitch": 16.2, "roll": -5.7 },
    "relative_deg": { "yaw": -0.9, "pitch": -0.6, "roll": -1.0 },
    "gyro_rad_s": [0.005, 0.001, 0.0],
    "accel_m_s2": [-0.95, 9.33, -2.70],
    "mag": [-1.86, 16.99, -26.17],
    "temperature_c": 41.5,
    "calibrated": true
  }
}
```

### Designed for Future Consumers
- **Look-to-Focus (21:9 Anchor mode):** subscribe at `60 Hz`, map `pose.relative_deg.yaw` across `hyprctl clients -j` columns, call `{"cmd":"recenter"}` on hotkey.
- **Head Gestures (nod / shake):** subscribe at `60–120 Hz` on `pose.gyro_rad_s` + `pose.euler_deg` and dispatch Hyprland / Omarchy actions.
- **Bar Widget / Presence Consumers:** subscribe with `events_only: true` for instant `worn_changed` notifications at 0% idle overhead.

---

## Configuration

Edit `~/.config/xreal-sense/config.toml` (see [`config/example.toml`](config/example.toml) for all keys), or update keys live with `xreal-sense config set <key> <value>` (or from `xreal-panel`), which saves atomically and hot-reloads the running daemon without a restart.

Key options:
- `[worn]`: `enabled`, `off_delay_secs` (`5.0`), `upside_down_off_delay_secs` (`2.5`), `on_delay_secs` (`0.6`), `still_gyro_rms` (`0.0022`), `move_gyro_rms` (`0.030`).
- `[actions.on_take_off]`: `pause_media`, `laptop_screen_on`, `lock_screen`, plus custom `lock_command` / `laptop_on_command`.
- `[actions.on_put_on]`: `laptop_screen_off_if_auto` (respects `~/.local/state/xreal/auto` and mirror mode).
- `[idle]`: `inhibit_while_worn` (`true`) — toggles Omarchy Stay Awake while worn; always releases on take-off, unplug, or daemon exit.
- `[audio]`: `follow_me` (`true`), `switch_mic` (`false`), `xreal_sink_match` (`"XREAL"`), `laptop_sink` (`"audio_effect.j316-convolver"`).
- `[glasses_control]`: `enabled` (`true`) — allows safe, allowlisted port `52999` optics/spatial/power commands.

## Optional Read-Only HID Udev Rule

`xreal-sense` does **not** need root or udev rules (it reads TCP port `52998` directly). If you ever want unprivileged read-only inspection of `/dev/hidraw*` for the XREAL 1S, create `/etc/udev/rules.d/70-xreal-1s.rules`:

```udev
KERNEL=="hidraw*", ATTRS{idVendor}=="3318", ATTRS{idProduct}=="043e", MODE="0440", GROUP="plugdev", TAG+="uaccess"
```

and reload with `sudo udevadm control --reload-rules && sudo udevadm trigger`.

---

## Further Research & Ideas

See [`docs/RESEARCH_AND_IDEAS.md`](docs/RESEARCH_AND_IDEAS.md) for deeper protocol notes, Apple Silicon Asahi sensor synergies (ambient light, True Tone color temp, lid angle, differential IMU), and future spatial / Hyprland / cyberdeck ideas.
