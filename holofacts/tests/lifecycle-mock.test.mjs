import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  DisplayLifecycle,
  HOLOFACT_HOLD_OUTPUT,
  buildBrowserArgs,
  detectGate3Active,
  discoverBrowser,
  matchesHolofactClient,
  prepareBrowserProfileDir,
} from "../lib/lifecycle.mjs";
import { packHolofactHtml } from "../lib/packer.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_HOLO = path.resolve(__dirname, "..");

test("discoverBrowser prefers chromium and falls back to direct chrome ELF; matchesHolofactClient & dark flags work", () => {
  const withChromium = discoverBrowser(null, (p) => p === "/usr/bin/chromium" || p === "/opt/google/chrome/chrome");
  assert.equal(withChromium.path, "/usr/bin/chromium");
  assert.equal(withChromium.kind, "chromium");

  const chromeOnly = discoverBrowser(null, (p) => p === "/opt/google/chrome/chrome");
  assert.equal(chromeOnly.path, "/opt/google/chrome/chrome");
  assert.equal(chromeOnly.kind, "chrome");

  assert.equal(matchesHolofactClient({ class: "chrome-127.0.0.1__holofact-view-Default", mapped: true }), true);
  assert.equal(matchesHolofactClient({ class: "vivaldi-stable", mapped: true, pid: 123 }, 999), false);
  assert.equal(matchesHolofactClient({ class: "other", mapped: true, pid: 999 }, 999), true);

  const args = buildBrowserArgs({ url: "http://127.0.0.1:9999/holofact-view", profileDir: "/tmp/p", fullscreen: true });
  assert.ok(args.includes("--force-dark-mode"));
  assert.ok(args.includes("--blink-settings=preferredColorScheme=0"));
  assert.ok(args.includes("--disable-session-crashed-bubble"));

  const tmpCache = fs.mkdtempSync(path.join(os.tmpdir(), "holofact-prof-"));
  try {
    const prof = prepareBrowserProfileDir({ persistent: true, baseDir: tmpCache });
    assert.equal(prof.cleanup, false);
    const prefs = JSON.parse(fs.readFileSync(path.join(prof.profileDir, "Default", "Preferences"), "utf8"));
    assert.equal(prefs.browser.theme.color_scheme2, 2);
    assert.equal(prefs.profile.exited_cleanly, true);
  } finally {
    fs.rmSync(tmpCache, { recursive: true, force: true });
  }
});

test("2D desktop zero-flash lifecycle pre-warms on HOLOFACT-HOLD, never wakes MBP, and restores black-veiled", async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "holofact-lc-2d-"));
  const stateFile = path.join(tmpDir, "state.json");
  const lockFile = path.join(tmpDir, "lock");

  let mode3d = false;
  let dpScale = 1.25;
  let laptopOn = false;
  let holdPresent = false;
  let browserKilledOrder = null;
  const calls = [];
  const signals = [];

  const mockRun = async (cmd, args) => {
    calls.push([cmd, ...args]);
    if (cmd === "xreal" && args[0] === "laptop") {
      laptopOn = args[1] === "on";
      return { ok: true, code: 0, stdout: "", stderr: "" };
    }
    if (cmd === "hyprctl" && args[0] === "output") {
      if (args[1] === "create" && args[3] === HOLOFACT_HOLD_OUTPUT) holdPresent = true;
      if (args[1] === "remove" && args[2] === HOLOFACT_HOLD_OUTPUT) holdPresent = false;
      return { ok: true, code: 0, stdout: "ok", stderr: "" };
    }
    if (cmd === "hyprctl" && args[0] === "monitors") {
      const mons = [
        {
          name: "DP-1",
          description: "Nreal XREAL 1S",
          width: mode3d ? 3840 : 1920,
          height: mode3d ? 1080 : 1200,
          scale: dpScale,
          activeWorkspace: { id: 12 },
        },
      ];
      if (holdPresent) {
        mons.push({
          name: HOLOFACT_HOLD_OUTPUT,
          description: "",
          width: 3840,
          height: 1080,
          scale: 1,
          activeWorkspace: { id: 41 },
        });
      }
      if (laptopOn) {
        mons.unshift({ name: "eDP-1", description: "Apple Panel", width: 3456, height: 2234, scale: 2 });
      }
      return { ok: true, code: 0, stdout: JSON.stringify(mons), stderr: "" };
    }
    if (cmd === "hyprctl" && args[0] === "clients") {
      return {
        ok: true,
        code: 0,
        stdout: JSON.stringify([
          {
            address: "0xbeef",
            class: "chrome-127.0.0.1__holofact-view-Default",
            mapped: true,
            pid: 4242,
            fullscreen: 2,
            workspace: { id: 41 },
          },
        ]),
        stderr: "",
      };
    }
    if (cmd === "hyprctl" && args[0] === "eval") {
      if (args[1].includes('output = "DP-1"') && args[1].includes("scale = 1")) dpScale = 1;
      if (args[1].includes('output = "DP-1"') && args[1].includes("scale = 1.25")) dpScale = 1.25;
      return { ok: true, code: 0, stdout: "ok", stderr: "" };
    }
    if (cmd === "xreal-sense" && args[0] === "glasses" && args[1] === "status") {
      return {
        ok: true,
        code: 0,
        stdout: JSON.stringify({ connected: true, mode_3d: mode3d, dimmer: "shade" }),
        stderr: "",
      };
    }
    if (cmd === "xreal-sense" && args[0] === "glasses" && args[1] === "set" && args[2] === "mode-3d") {
      mode3d = args[3] === "on";
      if (mode3d) dpScale = 1.25; // Simulates monitors.lua restoring 1.25 on DP reconnect
      return { ok: true, code: 0, stdout: "{}", stderr: "" };
    }
    if (cmd === "pgrep") {
      return { ok: true, code: 0, stdout: `${process.pid}\n`, stderr: "" };
    }
    return { ok: true, code: 0, stdout: "", stderr: "" };
  };

  try {
    const lc = new DisplayLifecycle({
      runCmd: mockRun,
      sleep: async () => {},
      stateFile,
      lockFile,
      log: () => {},
      signalPid: (pid, sig) => signals.push([pid, sig]),
    });

    // Stage 1: prepare creates invisible HOLOFACT-HOLD, does NOT touch mode-3d or MBP yet!
    const plan = await lc.prepare({ mode: "auto", dimmer: "clear" });
    assert.equal(plan.launchMode, "sbs");
    assert.equal(plan.targetMonitor, "DP-1");
    assert.equal(plan.holdMonitor, HOLOFACT_HOLD_OUTPUT);
    assert.equal(plan.prewarm, true);
    assert.equal(plan.needsMode3d, true);
    assert.equal(holdPresent, true);
    assert.equal(mode3d, false);
    assert.equal(laptopOn, false);
    assert.ok(fs.existsSync(stateFile));

    // Stage 2: activate installs 0ms monitor.added snap hook, enables mode-3d, snaps Chrome, removes HOLOFACT-HOLD!
    const addr = await lc.activate({ childPid: 4242, plan });
    assert.equal(addr, "0xbeef");
    assert.equal(mode3d, true);
    assert.equal(dpScale, 1);
    assert.equal(holdPresent, false, "HOLOFACT-HOLD must be removed during active viewing");
    assert.equal(laptopOn, false);

    // Must NEVER wake MacBook Pro screen, NEVER write persistent scale file, NEVER use legacy hyprctl dispatch
    assert.ok(!calls.some((c) => c[0] === "xreal" && c[1] === "laptop"), "MBP display must NEVER be toggled");
    assert.ok(!calls.some((c) => c[0] === "xreal" && c[1] === "scale"));
    assert.ok(!calls.some((c) => c[0] === "hyprctl" && c[1] === "dispatch"));
    assert.ok(calls.some((c) => c[0] === "hyprctl" && c[1] === "eval" && c[2].includes("monitor.added")));
    assert.ok(calls.some((c) => c[0] === "hyprctl" && c[1] === "eval" && c[2].includes("no_anim = true")));
    assert.equal(signals.length, 0);

    // Exit: restore runs mode-3d off BEFORE killing browser (black-veiled exit!) and NEVER wakes MBP
    const modeOffCountBefore = calls.length;
    await lc.restore({
      killBrowser: async () => {
        browserKilledOrder = calls.length;
      },
    });
    const modeOffIdx = calls.findIndex(
      (c, idx) => idx >= modeOffCountBefore && c[0] === "xreal-sense" && c[3] === "mode-3d" && c[4] === "off"
    );
    assert.ok(modeOffIdx >= 0);
    assert.ok(browserKilledOrder > modeOffIdx, "Chrome veil must stay alive until after mode-3d off starts");
    assert.equal(mode3d, false);
    assert.equal(dpScale, 1.25);
    assert.equal(holdPresent, false);
    assert.equal(laptopOn, false);
    assert.ok(!calls.some((c) => c[0] === "xreal" && c[1] === "laptop"), "MBP display must stay off on exit too");
    assert.ok(calls.some((c) => c[0] === "hyprctl" && c[1] === "eval" && c[2].includes("enabled = false")));
    assert.ok(calls.some((c) => c[0] === "xreal-sense" && c[3] === "dimmer" && c[4] === "shade"));
    assert.ok(calls.some((c) => c[0] === "xreal" && c[1] === "reapply" && c[2] === "--force"));
    assert.equal(fs.existsSync(stateFile), false);
    assert.equal(fs.existsSync(lockFile), false);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("Gate 3 hypr-xreal-sbs active skips mode-3d completely and un-mirrors/re-mirrors DP-1", async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "holofact-lc-g3-"));
  const stateFile = path.join(tmpDir, "state.json");
  const lockFile = path.join(tmpDir, "lock");
  const calls = [];
  let holdPresent = false;

  const baseMonitors = [
    { name: "eDP-1", description: "Apple Panel", width: 3456, height: 2234, scale: 2 },
    { name: "XREAL-EYE", description: "Headless", width: 1920, height: 1080, scale: 1.25 },
    { name: "DP-1", description: "Nreal XREAL 1S", width: 3840, height: 1080, scale: 1, mirrorOf: "XREAL-EYE", activeWorkspace: { id: 21 } },
  ];
  assert.equal(detectGate3Active(baseMonitors, { mode_3d: true }), true);

  const mockRun = async (cmd, args) => {
    calls.push([cmd, ...args]);
    if (cmd === "hyprctl" && args[0] === "output") {
      if (args[1] === "create") holdPresent = true;
      if (args[1] === "remove") holdPresent = false;
      return { ok: true, code: 0, stdout: "ok", stderr: "" };
    }
    if (cmd === "hyprctl" && args[0] === "monitors") {
      const mons = [...baseMonitors];
      if (holdPresent) {
        mons.push({ name: HOLOFACT_HOLD_OUTPUT, width: 3840, height: 1080, scale: 1, activeWorkspace: { id: 41 } });
      }
      return { ok: true, code: 0, stdout: JSON.stringify(mons), stderr: "" };
    }
    if (cmd === "hyprctl" && args[0] === "clients") {
      return {
        ok: true,
        code: 0,
        stdout: JSON.stringify([
          { address: "0x1234", class: "chrome-127.0.0.1__holofact-view-Default", mapped: true, fullscreen: 2, workspace: { id: 41 } },
        ]),
        stderr: "",
      };
    }
    if (cmd === "xreal-sense" && args[0] === "glasses" && args[1] === "status") {
      return { ok: true, code: 0, stdout: JSON.stringify({ connected: true, mode_3d: true, dimmer: "shade" }), stderr: "" };
    }
    return { ok: true, code: 0, stdout: "ok", stderr: "" };
  };

  try {
    const lc = new DisplayLifecycle({
      runCmd: mockRun,
      sleep: async () => {},
      stateFile,
      lockFile,
      log: () => {},
    });

    const plan = await lc.prepare({ mode: "auto", dimmer: "keep" });
    assert.equal(plan.hyprSbsActive, true);
    assert.equal(plan.launchMode, "sbs");
    assert.equal(plan.windowTag, "xreal-raw-sbs");
    assert.equal(plan.needsMode3d, false);
    await lc.activate({ childPid: 111, plan });
    // ZERO mode-3d RPC calls!
    assert.ok(!calls.some((c) => c[0] === "xreal-sense" && c.includes("mode-3d")));
    assert.equal(holdPresent, false);

    await lc.restore();
    // Re-attached mirror to XREAL-EYE, still zero mode-3d calls!
    assert.ok(!calls.some((c) => c[0] === "xreal-sense" && c.includes("mode-3d")));
    assert.ok(
      calls.some((c) => c[0] === "hyprctl" && c[1] === "eval" && c[2].includes('mirror = "XREAL-EYE"'))
    );

    // Also test --tile on Gate 3
    const lcTile = new DisplayLifecycle({
      runCmd: mockRun,
      sleep: async () => {},
      stateFile,
      lockFile,
      log: () => {},
    });
    const tilePlan = await lcTile.prepare({ tile: true, tileLayout: "tb" });
    assert.equal(tilePlan.launchMode, "tb");
    assert.equal(tilePlan.targetMonitor, "XREAL-EYE");
    assert.equal(tilePlan.windowTag, "xreal-sbs-tile-tb");
    assert.equal(tilePlan.fullscreen, false);
    assert.equal(tilePlan.prewarm, false);
    await lcTile.restore();
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("stale crash recovery restores 2D mode and removes leftover HOLOFACT-HOLD", async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "holofact-lc-rec-"));
  const stateFile = path.join(tmpDir, "state.json");
  const lockFile = path.join(tmpDir, "lock");
  const calls = [];
  let holdPresent = true;

  fs.writeFileSync(
    stateFile,
    JSON.stringify({
      pid: 99999999, // Dead PID
      dpName: "DP-1",
      holdOutput: HOLOFACT_HOLD_OUTPUT,
      hyprSbsActive: false,
      unmirroredDp: false,
      restore2d: true,
      mode3dSwitched: true,
      savedScale: 1.25,
      savedWorkspaceId: 12,
      savedDimmer: "shade",
      dimmerChanged: true,
      laptopWasOff: true,
      pausedParallaxPid: null,
    })
  );

  const mockRun = async (cmd, args) => {
    calls.push([cmd, ...args]);
    if (cmd === "hyprctl" && args[0] === "output") {
      if (args[1] === "create") holdPresent = true;
      if (args[1] === "remove") holdPresent = false;
      return { ok: true, code: 0, stdout: "ok", stderr: "" };
    }
    if (cmd === "hyprctl" && args[0] === "monitors") {
      const mons = [{ name: "DP-1", description: "Nreal XREAL 1S", width: 1920, height: 1200, scale: 1 }];
      if (holdPresent) mons.push({ name: HOLOFACT_HOLD_OUTPUT, width: 3840, height: 1080, scale: 1 });
      return { ok: true, code: 0, stdout: JSON.stringify(mons), stderr: "" };
    }
    return { ok: true, code: 0, stdout: "", stderr: "" };
  };

  try {
    const lc = new DisplayLifecycle({
      runCmd: mockRun,
      sleep: async () => {},
      stateFile,
      lockFile,
      log: () => {},
    });
    const recovered = await lc.recoverStaleIfNeeded();
    assert.equal(recovered, true);
    assert.ok(calls.some((c) => c[0] === "xreal-sense" && c[3] === "mode-3d" && c[4] === "off"));
    assert.ok(calls.some((c) => c[0] === "xreal-sense" && c[3] === "dimmer" && c[4] === "shade"));
    assert.equal(holdPresent, false);
    assert.equal(fs.existsSync(stateFile), false);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("packHolofactHtml produces compact self-contained HTML for Type A and Type B", () => {
  const runtimeDir = path.join(REPO_HOLO, "runtime");

  const packedA = packHolofactHtml(path.join(REPO_HOLO, "templates/volumetric-transformer.html"), {
    runtimeDir,
    inlineThree: false,
  });
  assert.ok(!packedA.includes('/runtime/holofact-stereo.js"'));
  assert.ok(packedA.includes("computeOffAxisFrustums"));
  assert.ok(Buffer.byteLength(packedA, "utf8") < 100_000, "Type A packed file must stay well under 512KB");

  const packedB = packHolofactHtml(path.join(REPO_HOLO, "templates/layers-architecture.html"), {
    runtimeDir,
  });
  assert.ok(!packedB.includes('/runtime/holofact-layers.js"'));
  assert.ok(packedB.includes("computeLayerShiftPx"));
  assert.ok(Buffer.byteLength(packedB, "utf8") < 90_000, "Type B packed file must stay compact & 100% offline");
});
