// Crash-safe, zero-flash XREAL 1S + Hyprland display lifecycle state machine for `holofact-view`.
// Handles:
//   - Browser discovery (prefers `chromium`, falls back to direct `/opt/google/chrome/chrome`, `vivaldi-stable`)
//   - Persistent dark Chrome profile cache (fast warm startup + zero white first-paint)
//   - Invisible headless hold output (`HOLOFACT-HOLD` at 3840x1080@60, scale=1) so:
//       * Chrome pre-warms WebGL/DOM off-screen before `mode-3d on` (zero white flash, zero desktop split-eye flash!)
//       * The MacBook Pro display (`eDP-1`) NEVER turns on during launch or exit!
//       * One-shot Hyprland `monitor.added` Lua hook snaps the already-rendered fullscreen window onto `DP-1` in 0ms
//   - Black-veiled exit (`mode-3d off` while `#000000` fullscreen Chrome masks `DP-1`, killing Chrome while glasses are dark)
//   - Gate 3 (`hypr-xreal-sbs.so` with XREAL-EYE + mode_3d==true): skips DP switch completely
//   - Stale-crash state file recovery (`--recover`)

import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

export const HOLOFACT_HOLD_OUTPUT = "HOLOFACT-HOLD";

export function defaultRuntimeStateDir() {
  if (process.env.XDG_RUNTIME_DIR) return process.env.XDG_RUNTIME_DIR;
  const uid = typeof process.getuid === "function" ? process.getuid() : 1000;
  return `/run/user/${uid}`;
}

export function defaultStateFilePath() {
  return path.join(defaultRuntimeStateDir(), "holofact-view.state.json");
}

export function defaultLockFilePath() {
  return path.join(defaultRuntimeStateDir(), "holofact-view.lock");
}

export function isPidAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (err) {
    return err && err.code === "EPERM";
  }
}

export function findXrealMonitor(monitors) {
  if (!Array.isArray(monitors)) return null;
  return (
    monitors.find((m) => /xreal|nreal/i.test(`${m.description || ""} ${m.make || ""} ${m.model || ""}`)) ||
    null
  );
}

/**
 * Detect whether Gate 3 `hypr-xreal-sbs.so` 3D desktop mode is already active.
 * True iff virtual monitor `XREAL-EYE` exists, physical XREAL output is >=3840 wide,
 * and glasses report `mode_3d === true`.
 */
export function detectGate3Active(monitors, glassesStatus) {
  if (!Array.isArray(monitors)) return false;
  const hasEye = monitors.some((m) => m.name === "XREAL-EYE" && !m.disabled);
  const dp = findXrealMonitor(monitors);
  const dpSbs = !!(dp && Number(dp.width) >= 3840);
  const hw3d = !!(glassesStatus && glassesStatus.mode_3d === true);
  return hasEye && dpSbs && hw3d;
}

/**
 * Resolve browser executable: prefers `chromium` if installed, then direct `/opt/google/chrome/chrome`
 * (bypasses wrapper subshells & chrome-flags.conf extensions/keyring), then `google-chrome-stable`,
 * then `vivaldi-stable`.
 */
export function discoverBrowser(explicitPath = null, existsFn = fs.existsSync) {
  if (explicitPath) {
    return { path: explicitPath, kind: path.basename(explicitPath) };
  }
  const candidates = [
    { path: "/usr/lib/chromium/chromium", kind: "chromium" },
    { path: "/usr/bin/chromium", kind: "chromium" },
    { path: "/opt/google/chrome/chrome", kind: "chrome" },
    { path: "/opt/google/chrome/google-chrome", kind: "chrome" },
    { path: "/usr/bin/google-chrome-stable", kind: "chrome" },
    { path: "/opt/vivaldi/vivaldi", kind: "vivaldi" },
    { path: "/usr/bin/vivaldi-stable", kind: "vivaldi" },
  ];
  for (const c of candidates) {
    if (existsFn(c.path)) return c;
  }
  return null;
}

/**
 * Prepare a persistent (or temporary) dark-themed Chrome profile directory so
 * shaders stay warm across launches, dark browser chrome is pre-seeded, and no
 * crash-restore bubble ever appears.
 */
export function prepareBrowserProfileDir({ persistent = true, baseDir = null } = {}) {
  let profileDir;
  let cleanup = false;
  if (persistent) {
    const cacheHome = baseDir || process.env.XDG_CACHE_HOME || path.join(os.homedir(), ".cache");
    profileDir = path.join(cacheHome, "holofacts", "chrome-profile");
    fs.mkdirSync(path.join(profileDir, "Default"), { recursive: true });
    // Clear stale Chromium SingletonLock if its PID is no longer alive
    const lockLink = path.join(profileDir, "SingletonLock");
    try {
      const target = fs.readlinkSync(lockLink);
      const m = target.match(/-(\d+)$/);
      const lockPid = m ? Number(m[1]) : 0;
      if (!lockPid || !isPidAlive(lockPid)) {
        for (const f of ["SingletonLock", "SingletonSocket", "SingletonCookie"]) {
          try {
            fs.unlinkSync(path.join(profileDir, f));
          } catch {}
        }
      }
    } catch {
      // No SingletonLock present
    }
  } else {
    profileDir = fs.mkdtempSync(path.join(os.tmpdir(), "holofact-chrome-"));
    fs.mkdirSync(path.join(profileDir, "Default"), { recursive: true });
    cleanup = true;
  }

  const prefsPath = path.join(profileDir, "Default", "Preferences");
  let prefs = {};
  if (fs.existsSync(prefsPath)) {
    try {
      prefs = JSON.parse(fs.readFileSync(prefsPath, "utf8")) || {};
    } catch {
      prefs = {};
    }
  }
  prefs.browser = prefs.browser || {};
  prefs.browser.theme = { ...(prefs.browser.theme || {}), color_scheme2: 2 };
  prefs.webkit = prefs.webkit || {};
  prefs.webkit.webprefs = { ...(prefs.webkit.webprefs || {}), preferred_color_scheme: 0 };
  prefs.profile = {
    ...(prefs.profile || {}),
    exit_type: "Normal",
    exited_cleanly: true,
    default_content_setting_values: {
      ...(prefs.profile?.default_content_setting_values || {}),
      notifications: 2,
    },
  };
  try {
    fs.writeFileSync(prefsPath, JSON.stringify(prefs), "utf8");
  } catch {
    // Non-fatal
  }
  return { profileDir, cleanup };
}

export function buildBrowserArgs({
  url,
  profileDir,
  fullscreen = true,
  windowSize = null,
}) {
  const args = [
    "--ozone-platform=wayland",
    "--ozone-platform-hint=wayland",
    "--force-dark-mode",
    "--enable-features=WebUIDarkMode",
    "--blink-settings=preferredColorScheme=0",
    "--disable-extensions",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-sync",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-session-crashed-bubble",
    "--hide-crash-restore-bubble",
    "--disable-features=Translate,MediaRouter,OptimizationHints,LensOverlay",
    "--autoplay-policy=no-user-gesture-required",
    `--user-data-dir=${profileDir}`,
    `--app=${url}`,
  ];
  if (windowSize) {
    args.push(`--window-size=${windowSize}`);
  }
  if (fullscreen) {
    args.push("--start-fullscreen");
  }
  return args;
}

export const HOLOFACT_WINDOW_CLASS_RE =
  "^(chrome|chromium|vivaldi)-127\\.0\\.0\\.1__holofact-view.*$";

export function matchesHolofactClient(c, childPid = null) {
  if (!c || c.mapped === false) return false;
  const cls = String(c.class || "");
  const initCls = String(c.initialClass || "");
  if (
    /^(chrome|chromium|vivaldi)-127\.0\.0\.1__holofact-view/i.test(cls) ||
    /^(chrome|chromium|vivaldi)-127\.0\.0\.1__holofact-view/i.test(initCls)
  ) {
    return true;
  }
  if (childPid && Number(c.pid) === Number(childPid)) {
    return true;
  }
  return false;
}

export async function defaultRunCmd(cmd, args, timeoutMs = 8000) {
  try {
    const { stdout, stderr } = await execFileAsync(cmd, args, {
      timeout: timeoutMs,
      maxBuffer: 4 * 1024 * 1024,
    });
    return { ok: true, code: 0, stdout: String(stdout || ""), stderr: String(stderr || "") };
  } catch (err) {
    return {
      ok: false,
      code: typeof err.code === "number" ? err.code : 1,
      stdout: String(err.stdout || ""),
      stderr: String(err.stderr || err.message || ""),
    };
  }
}

export class DisplayLifecycle {
  constructor(options = {}) {
    this.runCmd = options.runCmd || defaultRunCmd;
    this.sleep = options.sleep || ((ms) => new Promise((r) => setTimeout(r, ms)));
    this.stateFile = options.stateFile || defaultStateFilePath();
    this.lockFile = options.lockFile || defaultLockFilePath();
    this.log = options.log || ((msg) => process.stderr.write(`[holofact-view] ${msg}\n`));
    // Never SIGSTOP live Wayland LayerShell clients (causes output-configure stalls during DP re-plug)
    this.pauseParallax = options.pauseParallax === true;
    this.signalPid = options.signalPid || ((pid, sig) => process.kill(pid, sig));

    this.state = null;
    this.restored = false;
    this.lockHeld = false;
    this._scaleGuardTimer = null;
  }

  async hyprEval(luaCode) {
    return this.runCmd("hyprctl", ["eval", luaCode], 4000);
  }

  async focusMonitor(monitorName) {
    return this.hyprEval(`hl.dispatch(hl.dsp.focus({ monitor = "${monitorName}" }))`);
  }

  _buildWindowRuleLua({ targetMonitor, fullscreen, windowTag, noInitialFocus = false }) {
    const props = [
      `monitor = "${targetMonitor}"`,
      "no_anim = true",
      "render_unfocused = true",
      "border_size = 0",
      "rounding = 0",
      "no_shadow = true",
      "no_blur = true",
      "opaque = true",
      'idle_inhibit = "fullscreen"',
    ];
    if (noInitialFocus) props.push("no_initial_focus = true");
    if (fullscreen) props.push('fullscreen_state = "2 2"');
    if (windowTag) props.push(`tag = "+${windowTag}"`);
    return `
hl.window_rule({
  name = "holofact-view-pin",
  enabled = true,
  match = { class = "${HOLOFACT_WINDOW_CLASS_RE.replace(/\\/g, "\\\\")}" },
  ${props.join(",\n  ")}
})`.trim();
  }

  async installWindowRule({ targetMonitor, fullscreen, windowTag, noInitialFocus = false }) {
    return this.hyprEval(
      this._buildWindowRuleLua({ targetMonitor, fullscreen, windowTag, noInitialFocus })
    );
  }

  async installWindowOpenFullscreenHook() {
    const lua = `
if _G.__holofact_open_sub then _G.__holofact_open_sub:remove(); _G.__holofact_open_sub = nil end
_G.__holofact_open_sub = hl.on("window.open", function(win)
  if win and win.class and win.class:match("127%.0%.0%.1__holofact%-view") then
    hl.dispatch(hl.dsp.window.fullscreen({ mode = "fullscreen", action = "set", window = win }))
  end
end)`.trim();
    return this.hyprEval(lua);
  }

  async installMonitorSnapHook({ dpName, windowTag }) {
    const ruleLua = this._buildWindowRuleLua({
      targetMonitor: dpName,
      fullscreen: true,
      windowTag,
      noInitialFocus: false,
    });
    const tagLine = windowTag
      ? `hl.dispatch(hl.dsp.window.tag({ tag = "+${windowTag}", window = addr }))`
      : "";
    const lua = `
if _G.__holofact_mon_sub then _G.__holofact_mon_sub:remove(); _G.__holofact_mon_sub = nil end
_G.__holofact_mon_sub = hl.on("monitor.added", function(mon)
  if not mon or mon.name ~= "${dpName}" then return end
  if (mon.width or 0) < 3840 then return end
  hl.monitor({ output = "${dpName}", mode = "3840x1080@60", position = "auto-right", scale = 1 })
  ${ruleLua}
  local target_ws = mon.active_workspace and mon.active_workspace.id
  for _, w in ipairs(hl.get_windows()) do
    if w and w.class and w.class:match("127%.0%.0%.1__holofact%-view") then
      local addr = "address:" .. w.address
      if target_ws then
        hl.dispatch(hl.dsp.window.move({ workspace = target_ws, follow = true, window = addr }))
      else
        hl.dispatch(hl.dsp.window.move({ monitor = "${dpName}", window = addr }))
      end
      ${tagLine}
      hl.dispatch(hl.dsp.window.fullscreen({ mode = "fullscreen", action = "set", window = addr }))
      hl.dispatch(hl.dsp.focus({ window = addr }))
      break
    end
  end
  if _G.__holofact_mon_sub then _G.__holofact_mon_sub:remove(); _G.__holofact_mon_sub = nil end
end)`.trim();
    return this.hyprEval(lua);
  }

  async clearLuaHooks({ keepWindowRule = false } = {}) {
    const ruleLine = keepWindowRule
      ? ""
      : 'hl.window_rule({ name = "holofact-view-pin", enabled = false })';
    const lua = `
if _G.__holofact_open_sub then _G.__holofact_open_sub:remove(); _G.__holofact_open_sub = nil end
if _G.__holofact_mon_sub then _G.__holofact_mon_sub:remove(); _G.__holofact_mon_sub = nil end
${ruleLine}`.trim();
    return this.hyprEval(lua);
  }

  async ensureHoldOutput() {
    const existing = await this.getMonitors();
    if (!existing.some((m) => m.name === HOLOFACT_HOLD_OUTPUT)) {
      const res = await this.runCmd("hyprctl", ["output", "create", "headless", HOLOFACT_HOLD_OUTPUT], 4000);
      if (!res.ok) return false;
    }
    await this.hyprEval(
      `hl.monitor({ output = "${HOLOFACT_HOLD_OUTPUT}", mode = "3840x1080@60", position = "-3840x0", scale = 1 })`
    );
    for (let i = 0; i < 20; i++) {
      const ms = await this.getMonitors();
      const hold = ms.find((m) => m.name === HOLOFACT_HOLD_OUTPUT);
      if (hold && Number(hold.width) >= 3840) return true;
      await this.sleep(25);
    }
    return true;
  }

  async removeHoldOutput() {
    const ms = await this.getMonitors();
    if (!ms.some((m) => m.name === HOLOFACT_HOLD_OUTPUT)) return;
    await this.runCmd("hyprctl", ["output", "remove", HOLOFACT_HOLD_OUTPUT], 4000);
  }

  async ensureLaptopSafetyOn() {
    await this.runCmd("xreal", ["laptop", "on"], 4000);
    for (let i = 0; i < 15; i++) {
      const ms = await this.getMonitors();
      if (ms.some((m) => m.name === "eDP-1" && !m.disabled && Number(m.width) > 0)) {
        return true;
      }
      await this.sleep(200);
    }
    return false;
  }

  async getMonitors() {
    const res = await this.runCmd("hyprctl", ["monitors", "-j"]);
    if (!res.ok) return [];
    try {
      return JSON.parse(res.stdout);
    } catch {
      return [];
    }
  }

  async getClients() {
    const res = await this.runCmd("hyprctl", ["clients", "-j"]);
    if (!res.ok) return [];
    try {
      return JSON.parse(res.stdout);
    } catch {
      return [];
    }
  }

  async getGlassesStatus() {
    const res = await this.runCmd("xreal-sense", ["glasses", "status"], 4000);
    if (!res.ok) return null;
    try {
      return JSON.parse(res.stdout);
    } catch {
      return null;
    }
  }

  async findParallaxPid() {
    if (!this.pauseParallax) return null;
    const res = await this.runCmd("pgrep", ["-x", "xreal-parallax"], 2000);
    if (!res.ok) return null;
    const first = Number(res.stdout.trim().split(/\s+/)[0]);
    return Number.isInteger(first) && first > 0 ? first : null;
  }

  acquireLock() {
    if (fs.existsSync(this.lockFile)) {
      try {
        const existing = Number(fs.readFileSync(this.lockFile, "utf8").trim());
        if (existing && existing !== process.pid && isPidAlive(existing)) {
          throw new Error(`Another holofact-view instance is already running (PID ${existing})`);
        }
      } catch (err) {
        if (err.message && err.message.includes("already running")) throw err;
      }
    }
    fs.writeFileSync(this.lockFile, `${process.pid}\n`, "utf8");
    this.lockHeld = true;
  }

  releaseLock() {
    if (!this.lockHeld) return;
    this.lockHeld = false;
    try {
      fs.unlinkSync(this.lockFile);
    } catch {}
  }

  writeState(state) {
    this.state = state;
    const tmp = `${this.stateFile}.tmp.${process.pid}`;
    fs.writeFileSync(tmp, JSON.stringify(state, null, 2) + "\n", "utf8");
    fs.renameSync(tmp, this.stateFile);
  }

  clearStateFile() {
    try {
      fs.unlinkSync(this.stateFile);
    } catch {}
  }

  async recoverStaleIfNeeded() {
    if (!fs.existsSync(this.stateFile)) return false;
    let saved;
    try {
      saved = JSON.parse(fs.readFileSync(this.stateFile, "utf8"));
    } catch {
      this.clearStateFile();
      return false;
    }
    if (saved && saved.pid && saved.pid !== process.pid && isPidAlive(saved.pid)) {
      throw new Error(`Active holofact-view session still running (PID ${saved.pid})`);
    }
    this.log("Found stale holofact-view state from interrupted session; recovering display...");
    this.state = saved;
    this.restored = false;
    await this.restore();
    return true;
  }

  /**
   * Stage 1 — Prepare off-screen pre-warm environment BEFORE touching the live glasses display.
   * Creates invisible `HOLOFACT-HOLD` (3840x1080@60, scale=1) so Chrome can boot, load Three.js,
   * and render its first pure-#000000 3D frames completely off-screen while the MacBook screen
   * stays untouched.
   */
  async prepare({ mode = "auto", dimmer = "keep", tile = false, tileLayout = "tb" } = {}) {
    if (mode === "mono" || mode === "anaglyph") {
      return {
        launchMode: mode,
        targetMonitor: null,
        holdMonitor: null,
        prewarm: false,
        needsMode3d: false,
        windowTag: null,
        hyprSbsActive: false,
        fullscreen: false,
        dimmer,
      };
    }

    this.acquireLock();
    await this.recoverStaleIfNeeded();

    const monitors = await this.getMonitors();
    const dp = findXrealMonitor(monitors);
    const glasses = await this.getGlassesStatus();

    if (!dp) {
      this.releaseLock();
      throw new Error(
        "XREAL 1S display not detected in `hyprctl monitors -j`. Plug in glasses or use `--mode mono`."
      );
    }

    const hyprSbsActive = detectGate3Active(monitors, glasses);
    const laptopWasOff = !monitors.some((m) => m.name === "eDP-1" && !m.disabled);
    const savedScale = Number(dp.scale) || 1.25;
    // Keep the user's arrangement (e.g. glasses stacked above the laptop) for the 2D restore.
    const savedPosition = Number.isFinite(Number(dp.x)) && Number.isFinite(Number(dp.y)) ? `${dp.x}x${dp.y}` : null;
    const savedWorkspaceId = Number(dp.activeWorkspace?.id) || null;
    const savedDimmer = glasses?.dimmer || null;
    const dpName = dp.name || "DP-1";

    // Gate 3 tiled portal mode: no mode-3d toggle, no DP-1 un-mirror, no hold output needed
    if (tile) {
      if (!hyprSbsActive) {
        this.releaseLock();
        throw new Error(
          "`--tile` requires Gate 3 `hypr-xreal-sbs.so` (XREAL-EYE + mode_3d active). Use normal fullscreen mode for 2D desktop."
        );
      }
      const layout = tileLayout === "sbs" ? "sbs" : "tb";
      const tag = layout === "sbs" ? "xreal-sbs-tile-sbs" : "xreal-sbs-tile-tb";
      this.writeState({
        pid: process.pid,
        dpName,
        holdOutput: null,
        hyprSbsActive: true,
        unmirroredDp: false,
        restore2d: false,
        mode3dSwitched: false,
        savedScale,
        savedPosition,
        savedWorkspaceId,
        savedDimmer,
        dimmerChanged: false,
        laptopWasOff,
        pausedParallaxPid: null,
        startedAt: Date.now(),
      });
      await this.installWindowRule({
        targetMonitor: "XREAL-EYE",
        fullscreen: false,
        windowTag: tag,
      });
      await this.focusMonitor("XREAL-EYE");
      return {
        launchMode: layout,
        targetMonitor: "XREAL-EYE",
        holdMonitor: null,
        prewarm: false,
        needsMode3d: false,
        windowTag: tag,
        hyprSbsActive: true,
        fullscreen: false,
        windowSize: null,
        dimmer,
      };
    }

    // Both Standard 2D->3D and Gate 3 Fullscreen use invisible HOLOFACT-HOLD pre-warm!
    this.writeState({
      pid: process.pid,
      dpName,
      holdOutput: HOLOFACT_HOLD_OUTPUT,
      hyprSbsActive,
      unmirroredDp: false,
      restore2d: false,
      mode3dSwitched: false,
      savedScale,
      savedPosition,
      savedWorkspaceId,
      savedDimmer,
      dimmerChanged: false,
      laptopWasOff,
      pausedParallaxPid: null,
      startedAt: Date.now(),
    });

    const holdOk = await this.ensureHoldOutput();
    if (!holdOk) {
      this.log("Warning: headless hold output unavailable; falling back to direct DP-1 launch.");
    }

    const prewarm = holdOk;
    await this.installWindowRule({
      targetMonitor: prewarm ? HOLOFACT_HOLD_OUTPUT : dpName,
      fullscreen: true,
      windowTag: "xreal-raw-sbs",
      noInitialFocus: prewarm,
    });
    await this.installWindowOpenFullscreenHook();

    return {
      launchMode: "sbs",
      targetMonitor: dpName,
      holdMonitor: prewarm ? HOLOFACT_HOLD_OUTPUT : null,
      prewarm,
      needsMode3d: !hyprSbsActive,
      windowTag: "xreal-raw-sbs",
      hyprSbsActive,
      fullscreen: true,
      windowSize: "3840,1080",
      dimmer,
    };
  }

  /**
   * Stage 2 — Reveal the already-rendered fullscreen Holofact on `DP-1`.
   * Called after Chrome has painted its first 3840x1080 frames on invisible `HOLOFACT-HOLD`.
   * Switches glasses to 3D (or un-mirrors Gate 3 DP-1) without ever waking `eDP-1`,
   * snaps the pre-warmed window onto `DP-1` in 0ms on `monitor.added`, and removes `HOLOFACT-HOLD`.
   */
  async activate({ childPid = null, plan } = {}) {
    if (!plan || !plan.targetMonitor) return null;
    if (!plan.prewarm && !plan.needsMode3d && !plan.hyprSbsActive) return null;

    const dpName = plan.targetMonitor;
    const st = this.state;
    const dimmer = plan.dimmer || "keep";
    const dimmerChanged = !!(st && dimmer !== "keep" && dimmer !== st.savedDimmer);

    // Gate 3 Fullscreen passthrough (instant software un-mirror, zero DP drop!)
    if (plan.hyprSbsActive && !plan.needsMode3d) {
      this.log("Gate 3 hypr-xreal-sbs active — snapping pre-warmed Full-SBS onto DP-1...");
      if (st) {
        st.unmirroredDp = true;
        st.dimmerChanged = dimmerChanged;
        this.writeState(st);
      }
      if (dimmerChanged) {
        await this.runCmd("xreal-sense", ["glasses", "set", "dimmer", dimmer]);
      }
      await this.hyprEval(
        `hl.monitor({ output = "${dpName}", mode = "3840x1080@60", position = "auto-right", scale = 1 })`
      );
      await this.sleep(50);
      await this.installWindowRule({
        targetMonitor: dpName,
        fullscreen: true,
        windowTag: plan.windowTag,
        noInitialFocus: false,
      });
      const addr = await this.pinWindow({
        childPid,
        targetMonitor: dpName,
        fullscreen: true,
        windowTag: plan.windowTag,
      });
      await this.clearLuaHooks({ keepWindowRule: true });
      if (plan.holdMonitor) {
        await this.removeHoldOutput();
        await this.sleep(60);
        if (addr) await this._refocusFullscreen(addr);
      }
      return addr;
    }

    // Standard 2D -> Full-SBS 3840x1080@60Hz transition (zero MBP wake, zero white/desktop flash!)
    if (plan.needsMode3d) {
      const parallaxPid = await this.findParallaxPid();

      // If headless hold output wasn't available, fall back to laptop safety display
      if (!plan.holdMonitor && st?.laptopWasOff) {
        this.log("Waking laptop screen briefly as safety display during 3D switch...");
        await this.ensureLaptopSafetyOn();
      }

      if (dimmerChanged) {
        await this.runCmd("xreal-sense", ["glasses", "set", "dimmer", dimmer]);
      }

      // Install 0ms monitor.added snap hook BEFORE mode-3d on so Hyprland moves the
      // already-rendered #000000 fullscreen window onto DP-1 on the exact reconnect tick!
      await this.installMonitorSnapHook({
        dpName,
        windowTag: plan.windowTag,
      });

      if (st) {
        st.restore2d = true;
        st.mode3dSwitched = true;
        st.dimmerChanged = dimmerChanged;
        this.writeState(st);
      }

      this.log("Switching XREAL 1S to Full-SBS 3D (3840x1080@60Hz)...");
      const m3d = await this.runCmd("xreal-sense", ["glasses", "set", "mode-3d", "on"], 6000);
      if (!m3d.ok) {
        await this.restore();
        throw new Error(`Failed to enable mode-3d: ${m3d.stderr.trim() || "unknown error"}`);
      }

      // Fast 60ms poll until DP-1 re-enumerates at 3840x1080
      let ready = false;
      for (let i = 0; i < 165; i++) {
        const ms = await this.getMonitors();
        const cur = findXrealMonitor(ms);
        if (cur && Number(cur.width) >= 3840) {
          ready = true;
          break;
        }
        await this.sleep(60);
      }

      if (!ready) {
        this.log("ERROR: DP-1 did not lock 3840x1080 within 10s; reverting to 2D.");
        await this.restore();
        throw new Error("DP-1 failed to negotiate 3840x1080@60Hz");
      }

      // Enforce scale = 1 immediately if not already set by our monitor.added hook
      const curMon = findXrealMonitor(await this.getMonitors());
      if (!curMon || Math.abs(Number(curMon.scale) - 1.0) > 0.01) {
        await this.hyprEval(
          `hl.monitor({ output = "${dpName}", mode = "3840x1080@60", position = "auto-right", scale = 1 })`
        );
      }

      // Update window rule to DP-1 and verify/snap fullscreen placement (defense-in-depth)
      await this.installWindowRule({
        targetMonitor: dpName,
        fullscreen: true,
        windowTag: plan.windowTag,
        noInitialFocus: false,
      });
      const addr = await this.pinWindow({
        childPid,
        targetMonitor: dpName,
        fullscreen: true,
        windowTag: plan.windowTag,
      });

      await this.clearLuaHooks({ keepWindowRule: true });

      // Remove temporary headless hold output now that DP-1 is locked & fullscreen Chrome is focused
      if (plan.holdMonitor) {
        await this.removeHoldOutput();
        await this.sleep(60);
        if (addr) await this._refocusFullscreen(addr);
      } else if (st?.laptopWasOff) {
        await this.runCmd("xreal", ["laptop", "off"], 4000);
      }

      if (parallaxPid && isPidAlive(parallaxPid)) {
        try {
          this.signalPid(parallaxPid, "SIGSTOP");
          if (this.state) {
            this.state.pausedParallaxPid = parallaxPid;
            this.writeState(this.state);
          }
        } catch {}
      }

      // Silent non-blocking scale guard after 750ms in case monitors.lua/external watcher raced scale
      this._scaleGuardTimer = setTimeout(async () => {
        if (this.restored) return;
        try {
          const check = findXrealMonitor(await this.getMonitors());
          if (check && Number(check.width) >= 3840 && Math.abs(Number(check.scale) - 1.0) > 0.01) {
            await this.hyprEval(
              `hl.monitor({ output = "${dpName}", mode = "3840x1080@60", position = "auto-right", scale = 1 })`
            );
          }
        } catch {}
      }, 750);
      if (typeof this._scaleGuardTimer.unref === "function") {
        this._scaleGuardTimer.unref();
      }

      return addr;
    }

    return null;
  }

  async _refocusFullscreen(addr) {
    const target = addr.startsWith("address:") ? addr : `address:${addr}`;
    await this.hyprEval(`
hl.dispatch(hl.dsp.window.fullscreen({ mode = "fullscreen", action = "set", window = "${target}" }))
hl.dispatch(hl.dsp.focus({ window = "${target}" }))`.trim());
  }

  /**
   * Defense-in-depth post-map verification using Hyprland 0.57.2 Lua `hl.dispatch(...)`:
   * confirms the viewer landed on targetMonitor, has its tag, and is true fullscreen (state 2).
   */
  async pinWindow({ childPid = null, targetMonitor, fullscreen, windowTag }) {
    if (!targetMonitor) return null;
    for (let i = 0; i < 40; i++) {
      const clients = await this.getClients();
      const match = clients.find((c) => matchesHolofactClient(c, childPid));
      if (match && match.address) {
        const monitors = await this.getMonitors();
        const mon = monitors.find((m) => m.name === targetMonitor);
        const targetWs = mon?.activeWorkspace?.id;
        const addr = `address:${match.address}`;

        if (targetWs && match.workspace?.id !== targetWs) {
          await this.hyprEval(
            `hl.dispatch(hl.dsp.window.move({ workspace = ${targetWs}, follow = true, window = "${addr}" }))`
          );
        }
        await this.hyprEval(`hl.dispatch(hl.dsp.focus({ window = "${addr}" }))`);
        if (windowTag) {
          await this.hyprEval(
            `hl.dispatch(hl.dsp.window.tag({ tag = "+${windowTag}", window = "${addr}" }))`
          );
        }
        if (fullscreen && match.fullscreen !== 2) {
          await this.hyprEval(
            `hl.dispatch(hl.dsp.window.fullscreen({ mode = "fullscreen", action = "set", window = "${addr}" }))`
          );
        }
        return match.address;
      }
      await this.sleep(80);
    }
    return null;
  }

  /**
   * Idempotent, zero-flash teardown guaranteed to restore 2D mode (or Gate 3 mirror),
   * original scale/dimmer, and clean up `HOLOFACT-HOLD` without ever waking the MacBook screen.
   * Accepts optional `{ killBrowser }` so Chrome remains as a pure-#000000 fullscreen veil
   * until `mode-3d off` drops the 3D DP link (zero split-eye desktop flash on exit!).
   */
  async restore({ killBrowser = null } = {}) {
    if (this.restored) return;
    this.restored = true;

    if (this._scaleGuardTimer) {
      clearTimeout(this._scaleGuardTimer);
      this._scaleGuardTimer = null;
    }

    await this.clearLuaHooks({ keepWindowRule: false });

    const st = this.state;
    if (!st) {
      if (killBrowser) await killBrowser();
      await this.removeHoldOutput();
      this.releaseLock();
      return;
    }

    // 1. Always resume xreal-parallax if we paused it
    if (st.pausedParallaxPid) {
      try {
        this.signalPid(st.pausedParallaxPid, "SIGCONT");
      } catch {}
    }

    // 2. Gate 3 software un-mirror restore (instant, zero DP drop!)
    if (st.hyprSbsActive && st.unmirroredDp) {
      if (st.dimmerChanged && st.savedDimmer) {
        await this.runCmd("xreal-sense", ["glasses", "set", "dimmer", st.savedDimmer], 4000);
      }
      this.log("Re-attaching DP-1 mirror to XREAL-EYE (instant Gate 3 restore)...");
      await this.hyprEval(
        `hl.monitor({ output = "${st.dpName}", mode = "3840x1080@60", mirror = "XREAL-EYE", scale = 1 })`
      );
      if (killBrowser) await killBrowser();
      await this.removeHoldOutput();
      this.clearStateFile();
      this.releaseLock();
      return;
    }

    // 3. Standard 2D mode restore (`mode-3d off` + scale + refresh + zero MBP wake)
    const shouldRestore2d = st.restore2d && st.mode3dSwitched !== false;
    if (shouldRestore2d) {
      // Keep an invisible headless output alive while DP-1 switches back to 2D so eDP-1 NEVER wakes!
      const holdOk = await this.ensureHoldOutput();
      if (!holdOk) {
        const preMons = await this.getMonitors();
        const laptopCurrentlyOff = !preMons.some((m) => m.name === "eDP-1" && !m.disabled);
        if (laptopCurrentlyOff) {
          await this.ensureLaptopSafetyOn();
        }
      }

      // Trigger mode-3d off WHILE the faded-to-black fullscreen Chrome window still masks DP-1!
      this.log("Restoring XREAL 1S to 2D (1920x1200@120Hz)...");
      // The CLI itself retries through the glasses' ~5 s "busy" window after a mode switch;
      // keep a few outer attempts for TCP hiccups while the USB network re-enumerates.
      let mode3dOff = false;
      for (let attempt = 1; attempt <= 4; attempt++) {
        const r = await this.runCmd("xreal-sense", ["glasses", "set", "mode-3d", "off"], 15000);
        if (r.ok) { mode3dOff = true; break; }
        this.log(`mode-3d off attempt ${attempt} failed: ${(r.stderr || "").trim().split("\n")[0]}`);
        await this.sleep(1000);
      }
      if (!mode3dOff) {
        this.log("ERROR: glasses did not accept mode-3d off; run `xreal-sense glasses set mode-3d off`.");
      }

      // Wait briefly for DP-1 to drop (or max 400ms), then kill Chrome while glasses are dark
      if (killBrowser) {
        for (let i = 0; i < 8; i++) {
          const ms = await this.getMonitors();
          const cur = findXrealMonitor(ms);
          if (!cur || Number(cur.width) < 3840) break;
          await this.sleep(50);
        }
        await killBrowser();
      }

      // Wait for DP-1 to return in 2D (<3840 width)
      let returned2d = false;
      for (let i = 0; i < 100; i++) {
        const ms = await this.getMonitors();
        const cur = findXrealMonitor(ms);
        if (cur && Number(cur.width) > 0 && Number(cur.width) < 3840) {
          returned2d = true;
          break;
        }
        await this.sleep(80);
      }

      if (st.dimmerChanged && st.savedDimmer) {
        await this.runCmd("xreal-sense", ["glasses", "set", "dimmer", st.savedDimmer], 4000);
      }

      // Some hosts (ThinkPad / Intel) keep the DP link up after `mode-3d off`, so Hyprland holds the
      // forced 3840x1080 mode and the output never re-appears below 3840 wide. If the glasses are still
      // there and report 2D, drop the forced SBS mode ourselves instead of treating it as an unplug.
      if (!returned2d) {
        const cur = findXrealMonitor(await this.getMonitors());
        const gs = await this.runCmd("xreal-sense", ["glasses", "status"], 4000);
        let hw2d = false;
        try { hw2d = gs.ok && JSON.parse(gs.stdout).mode_3d === false; } catch {}
        if (cur && Number(cur.width) > 0 && hw2d) {
          this.log("Glasses report 2D but the link kept 3840x1080; forcing the 2D mode.");
          returned2d = true;
        }
      }

      if (returned2d) {
        const scale = Number(st.savedScale) || 1.25;
        const position = st.savedPosition || "auto-right";
        await this.hyprEval(
          `hl.monitor({ output = "${st.dpName}", mode = "highres", position = "${position}", scale = ${scale} })`
        );
        await this.removeHoldOutput();
        await this.sleep(60);
        // Clear stateFile before `xreal reapply --force` so xreal sees session ended
        this.clearStateFile();
        await this.runCmd("xreal", ["reapply", "--force"], 4000);
        if (st.savedWorkspaceId) {
          await this.hyprEval(
            `hl.dispatch(hl.dsp.focus({ workspace = "${st.savedWorkspaceId}" }))`
          );
        }
        await this.focusMonitor(st.dpName);
        if (!holdOk && st.laptopWasOff) {
          const check = findXrealMonitor(await this.getMonitors());
          if (check && Number(check.width) > 0) {
            await this.runCmd("xreal", ["laptop", "off"], 4000);
          }
        }
      } else {
        // Glasses were physically unplugged mid-session: wake laptop before removing hold output
        // so the user is never left with zero physical screens.
        const postMons = await this.getMonitors();
        const hasPhysical = postMons.some(
          (m) => m.name !== HOLOFACT_HOLD_OUTPUT && m.name !== "FALLBACK" && !m.disabled && Number(m.width) > 0
        );
        if (!hasPhysical) {
          await this.ensureLaptopSafetyOn();
        }
        await this.removeHoldOutput();
      }
      this.log("2D desktop restored.");
    } else {
      if (killBrowser) await killBrowser();
      if (st.dimmerChanged && st.savedDimmer) {
        await this.runCmd("xreal-sense", ["glasses", "set", "dimmer", st.savedDimmer], 4000);
      }
      await this.removeHoldOutput();
    }

    this.clearStateFile();
    this.releaseLock();
  }
}
