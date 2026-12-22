# XREAL 1S Stack Audit Findings

- **Date:** 2026-12-16
- **Scope:** `~/.local/bin/xreal`, `~/.config/omarchy/plugins/ruttydm.xreal/BarWidget.qml`, `~/.config/hypr/{monitors,bindings}.lua`, `xreal-sense` daemon/CLI, `xreal-panel`, and `xreal-parallax`.
- **Status:** Resolved 2026-12-22 (GIN-5635), except the `GDK_SCALE=2` note in 4.4, which only applies to the Asahi MacBook (the ThinkPad sets `GDK_SCALE=1`). Fixes: #1 `xreal connected` (earlier), #2 watcher restarts after 1.5 s, #3 parallax not running by default, #4 panel streams 15 Hz only on the Telemetry tab (idle ~1.4% CPU, was ~14%), #5 widget polls every 30 s closed / 3 s open, #6 profiles wait for the glasses' output to return and the widget and panel re-read after ~2.8 s, #7 key-repeat steps coalesce, OSD is detached, every port-52999 command takes the lock, #8 floating_glass snapshots and restores its 4 options via `hyprctl eval` (Lua Hyprland has no `keyword`), #9 lock guard, #10 mic guard, #11 16:10 labels, #12 profiles save the 3 missing settings and `config set` clears the active marker. Also: mode switches retry through the glasses' ~5 s "busy" (5001) window.

---

## Summary Table

| # | Severity | Area | Finding |
| --- | --- | --- | --- |
| 1 | **Broken** | `xreal` CLI | `xreal connected` crashes immediately (`local` outside a function with `set -euo pipefail`) |
| 2 | **Broken** | `BarWidget.qml` | `senseWatchProc` never restarts after `xreal-sense.service` restarts (confirmed dead live) |
| 3 | **High (Perf)** | `xreal-parallax` | ~45–55% CPU & 284–385 MB RAM from full-screen software `Canvas` repaints + Hyprland blur + 30 Hz daemon cap + wasted shadow/wallpaper work |
| 4 | **High (Perf)** | `xreal-panel` | ~10.6% CPU while idle on tabs 0–2 (`horizonCanvas` repaints at 15 Hz even when hidden) |
| 5 | **Medium (Perf)** | `BarWidget.qml` | ~10 process forks every 5 s (2.5 s while open) polling `xreal status` |
| 6 | **Medium (Race)** | `profiles.rs` / UI | Ultrawide & 3D toggles trigger ~2 s DP re-plug while `xreal scale`/`rate` and UI refreshes fire immediately |
| 7 | **Medium (UX)** | `bindings.lua` / `main.rs` | Holding brightness keys queues a slow backlog behind `flock` held across `omarchy osd`; missing lock on other RPCs & no fallback |
| 8 | **Medium (UX)** | `actions.rs` | Turning off `floating_glass` runs a full `hyprctl reload` instead of restoring the 4 modified keywords |
| 9 | **Low (Safety)** | `actions.rs` | `run_initial_worn_actions` skips `is_session_locked()` before calling `idle.acquire()` |
| 10 | **Low (Audio)** | `actions.rs` | `restore_source_to_laptop` omits `is_protected_external_source` check |
| 11 | **Low (UI)** | `Main.qml` / `backend.cpp` / `main.rs` | Hardcoded stale `16:9` / `1920×1080` strings for the `16:10` `1920×1200` XREAL 1S |
| 12 | **Low (Config)** | `profiles.rs` / Env | Profile snapshot omits 3 settings; global `GDK_SCALE=2` watch-out for XWayland/GTK2 apps |

---

## 1. Broken Right Now (Confirmed Live)

### 1.1 `xreal connected` crashes on every plug-in (`local` outside a function)
- **Location:** `/home/ruttydm/.local/bin/xreal` (lines 15, 104)
- **Details:** The script enables `set -euo pipefail` (line 15), and the `connected)` branch at top-level script scope runs `local s worn_now=""` (line 104). In Bash, `local` outside a function exits with code 1 (`bash: local: can only be used in a function`).
- **Impact:** Auto-disabling the laptop screen on plug-in, `xreal reapply`, monitor focus switching, and the `"XREAL connected"` notification never execute when the glasses are plugged in.
- **Suggested fix:** Remove `local` from line 104 (or extract the `connected)` body into a function).

### 1.2 Bar widget's live worn-state watcher dies permanently on daemon restart
- **Location:** `/home/ruttydm/.config/omarchy/plugins/ruttydm.xreal/BarWidget.qml` (lines 294–311)
- **Details:** `senseWatchProc` (`xreal-sense watch --events-only`) sets `running: root.connected` with no `onExited` reconnect timer.
- **Live evidence:** Confirmed via `pgrep -af "xreal-sense watch"` — no watcher was running after `xreal-sense.service` restarted at `21:53:15`.
- **Impact:** Real-time `worn_changed` push updates stop working until `root.connected` transitions `false → true` (physical unplug/replug).
- **Suggested fix:** Add a single-shot retry `Timer` (e.g. 1.5 s) triggered in `onExited` whenever `root.connected` is still `true`.

---

## 2. High CPU / Battery / Smoothness Quirks (Measured Live)

### 2.1 `xreal-parallax` burns ~45–55% CPU & 284–385 MB RAM
- **Locations:**
  - `/home/ruttydm/Work/xreal-sense/panel/parallax/ParallaxView.qml` (lines 28–50, 67–131, 142–195, 204–306, 314–350)
  - `/home/ruttydm/Work/xreal-sense/panel/parallax/parallax_backend.cpp` (lines 76, 114–122, 207–209, 283–289, 297–310)
  - `/home/ruttydm/Work/xreal-sense/src/daemon.rs` (line 315) + `/home/ruttydm/.config/xreal-sense/config.toml` (line 3)
- **Live evidence:**
  - `ps -L`: `35.5%` CPU on GUI thread + `9.1%` on `QSGRenderThread` (~45–55% total), `284 MB` RSS.
  - `journalctl`: `xreal-sense.service: Consumed 7min 7.962s CPU time over 18min 43.954s wall clock time, 384.9M memory peak, 104.2M memory swap peak.`
- **Root causes:**
  1. **Software QML `Canvas` at full monitor resolution:** `void_stars`, `cyber_grid`, and `wallpaper_grid` call `requestPaint()` on a `1920×1200` software-rasterized `Canvas` on every `dx`, `dy`, `roll`, and 33 ms `animPhase` update, performing hundreds of JS `Qt.rgba(...).toString()` allocations and full texture uploads per frame.
  2. **Continuous Hyprland blur recompositing:** With `decoration:blur:enabled = true` (`passes = 2`, `size = 4`), damaging the entire `LayerBottom` surface 30–60×/s forces Hyprland to re-blur the whole display behind translucent windows every frame.
  3. **Silent 30 Hz daemon broadcast cap:** `parallax_backend.cpp:76` subscribes with `rate_hz: 60`, but `daemon.rs:315` clamps broadcasts to `cfg.daemon.publish_hz` (`30.0` in `config.toml`), so parallax never actually receives 60 Hz pose updates.
  4. **Black drop shadows on `#000000` + `hyprctl` storms:** In `void_stars` and `cyber_grid` (pure black background), `tileShadows` still renders invisible `rgba(0,0,0,0.14–0.30)` rectangles and spawns two `hyprctl` subprocesses (`monitors -j` + `clients -j`) on every `activewindow`, `movewindow`, and `workspace` event.
  5. **Wallpaper stays decoded in RAM:** `wpImg` (lines 28–50) sits inside `Item { visible: win.isWallpaper }` instead of a `Loader`, keeping a decoded `1920×1200+` texture resident even in pure-black styles.
  6. **Missing Hyprland socket reconnect & blocking GUI calls:** `m_hyprSocket` has no reconnect timer on disconnect/error, and `loadThemeAndWallpaper()` blocks the GUI thread with synchronous `proc.waitForFinished(1000)`.
  7. **Placeholder screen & redundant background layer:** Logged `There are no outputs - creating placeholder screen` during DP drop/sleep (`21:48:57`), while `omarchy-background` continues running underneath on `Layer 0` of `DP-1`.
- **Suggested fix:** Move procedural styles (`void_stars`, `cyber_grid`, `wallpaper_grid`) to GPU scene-graph items or GLSL `ShaderEffect`, gate `wpImg` with a `Loader`, disable `tileShadows` + `hyprctl` window polling on `#000000` styles, raise daemon broadcast cadence when a 60 Hz subscriber is connected (or set `publish_hz = 60.0`), make theme color loading async, and add `m_hyprSocket` reconnect.

### 2.2 `xreal-panel` burns ~10.6% CPU while idle on non-telemetry tabs
- **Locations:**
  - `/home/ruttydm/Work/xreal-sense/panel/src/backend.cpp` (line 44)
  - `/home/ruttydm/Work/xreal-sense/panel/qml/Main.qml` (lines 276, 1140–1148)
- **Live evidence:** `ps -L` showed `9.7%` GUI thread + `0.9%` `QSGRenderThread` while `xreal-panel` sat open in the background.
- **Details:** `Backend` subscribes permanently at `15 Hz`, and `Main.qml` uses `StackLayout` (keeping all 4 tabs instantiated). `horizonCanvas` calls `requestPaint()` on every `relPitch`/`relRoll`/`relYaw` tick even when hidden on tabs 0–2 or when the window is unfocused/minimized.
- **Suggested fix:** Gate `horizonCanvas.requestPaint()` on `win.currentTab === 3 && win.active` (or load Tab 3 lazily), and drop the daemon subscription to `events_only: true` (or `1 Hz`) whenever Tab 3 isn't active. Also make `Backend::loadTheme()` async (line 158 currently blocks up to `1200 ms`).

### 2.3 Bar widget forks ~10 subprocesses every 5 seconds continuously
- **Location:** `/home/ruttydm/.config/omarchy/plugins/ruttydm.xreal/BarWidget.qml` (lines 211–216)
- **Details:** While connected, a repeating `Timer` runs `xreal status` every 5 s (2.5 s when open). Each invocation spawns `bash`, `hyprctl`, 3× `jq`, `xreal-sense status`, 3× `omarchy-hyprland-*`, `awk`, and `grep` (~120 process forks/minute).
- **Suggested fix:** Trigger refreshes from Hyprland monitor/mode events (or only poll rapidly while the popup is open, with a much slower fallback when closed).

---

## 3. Display, Profile & Hardware Control Races

### 3.1 Ultrawide / 3D mode switch races with `xreal` display commands & UI refresh
- **Locations:**
  - `/home/ruttydm/Work/xreal-sense/src/profiles.rs` (lines 246–274)
  - `/home/ruttydm/.config/omarchy/plugins/ruttydm.xreal/BarWidget.qml` (line 98)
  - `/home/ruttydm/Work/xreal-sense/panel/src/backend.cpp` (lines 544–553)
- **Details:** Toggling `ultrawide` or `mode_3d` causes the XREAL 1S to disconnect and re-enumerate DisplayPort for ~2 seconds.
  - `apply_profile` executes `GlassesCommand::UltraWide` / `Mode3d` and then *immediately* calls `xreal scale` and `xreal rate` while `DP-1` is gone, so those live Hyprland commands silently no-op (only writing state files).
  - `BarWidget.qml` and `xreal-panel` immediately refresh display status right after the TCP RPC returns — before DP comes back — showing stale aspect/resolution/rates until a later poll.
- **Suggested fix:** Wait for `DP-1` to reappear (or schedule a delayed follow-up `xreal reapply` / UI refresh ~2.5 s after an ultrawide/3D switch, or react to Hyprland `monitoradded`).

### 3.2 Brightness key hold queues a slow backlog behind `flock`
- **Locations:**
  - `/home/ruttydm/.config/hypr/bindings.lua` (lines 40–62)
  - `/home/ruttydm/Work/xreal-sense/src/main.rs` (lines 500–520, 639–667)
- **Details:**
  - Keybindings use `repeating = true`, spawning `xreal-sense glasses step brightness ... --osd` on every repeat tick.
  - `acquire_ctrl_lock()` holds `xreal-sense-ctrl.lock` across the entire synchronous `show_brightness_osd().await` subprocess (`omarchy osd`). Holding a key for 1 second queues 20+ processes that continue stepping after release.
  - `glasses status`, `glasses recenter`, and `profile apply` do not acquire `xreal-sense-ctrl.lock`, so port-52999 access is only partially serialized.
  - If `glasses_control.enabled = false` or the TCP port is unreachable while `DP-1` is focused, brightness keys fail silently instead of falling back.
- **Suggested fix:** Drop `_lock` *before* spawning `omarchy osd` (and spawn `omarchy osd` detached or coalesce rapid repeats), serialize all port-52999 callers consistently, and optionally emit a daemon event so `xreal-panel` updates its slider live.

### 3.3 Disabling `floating_glass` runs a full `hyprctl reload`
- **Location:** `/home/ruttydm/Work/xreal-sense/src/actions.rs` (lines 569–592)
- **Details:** `sync_floating_glass(false)` calls `hyprctl reload` to undo the 4 `keyword` overrides (`gaps_in`, `gaps_out`, `rounding`, `inactive_opacity`).
- **Impact:** Flashes the compositor and discards any transient runtime `hyprctl` state (e.g. non-persisted monitor/refresh overrides).
- **Suggested fix:** Snapshot the 4 original option values via `hyprctl getoption -j` before enabling `floating_glass`, and restore only those 4 keywords via `hyprctl --batch` when turning it off.

---

## 4. Automation, Lock-Safety & Minor Quirks

### 4.1 `run_initial_worn_actions` misses the session-lock guard
- **Location:** `/home/ruttydm/Work/xreal-sense/src/actions.rs` (lines 671–706)
- **Details:** `run_put_on_actions` checks `is_session_locked()` before calling `idle.acquire()`, but `run_initial_worn_actions` calls `idle.acquire()` unconditionally.
- **Impact:** A daemon restart or USB reconnect while the session is locked and the glasses are nudged can enable `stay-awake` while locked.
- **Suggested fix:** Check `is_session_locked().await` before `idle.acquire()` in `run_initial_worn_actions` too.

### 4.2 `restore_source_to_laptop` lacks the external-mic protection check
- **Location:** `/home/ruttydm/Work/xreal-sense/src/actions.rs` (lines 276–281 vs. 327–350)
- **Details:** `restore_sink_to_laptop` checks `is_protected_external_sink` so it never overrides Bluetooth/AirPlay/headphones switched mid-session, but `restore_source_to_laptop` omits `is_protected_external_source`.
- **Impact:** Currently dormant (`switch_mic = false`), but if enabled and you manually switch to a Bluetooth/USB headset mic while wearing the glasses, taking them off would hijack the mic back to `omarchy_asahi_mic`.
- **Suggested fix:** Mirror the `is_protected_external_source` guard from `restore_sink_to_laptop`.

### 4.3 Hardcoded stale `16:9` / `1920×1080` labels
- **Locations:**
  - `/home/ruttydm/Work/xreal-sense/panel/qml/Main.qml` (line 400: `"Switch between 16:9 (1920×1080@120) and 21:9 ultrawide (2560×1080@90)..."`)
  - `/home/ruttydm/Work/xreal-sense/panel/src/backend.cpp` (line 452: `"16:9"` chip)
  - `/home/ruttydm/Work/xreal-sense/src/main.rs` (line 767: `"16:9"` in `profile list`)
- **Suggested fix:** Update to `16:10 (1920×1200@120)` / `Standard` (or derive from live display status).

### 4.4 Profile capture gaps & global `GDK_SCALE=2` XWayland watch-out
- **Profile fields omitted:** `/home/ruttydm/Work/xreal-sense/src/profiles.rs` (lines 145–184) does not save/restore `parallax.invert`, `audio.switch_mic`, or `actions.on_put_on.laptop_screen_off_if_auto`. Also note that tweaking settings after applying a profile leaves `profiles.toml`'s `active` marker pointing at the old profile even after config diverges (e.g., `active = "holo"` with `cyber_grid` while `config.toml` has `style = "void_stars"`).
- **`GDK_SCALE=2` env var:** Inherited globally from the MacBook's `2×` Retina display (`eDP-1`) while `xwayland:force_zero_scaling = true`. All currently running apps (`vivaldi`, `ghostty`, `T3Code`, `xreal-panel`) are native Wayland and unaffected, but any XWayland/GTK2 app opened on the `1.25×` glasses display will render oversized at `2×`.
