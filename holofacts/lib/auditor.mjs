// Headless GPU Chrome/Chromium CDP auditor (`holofact-view --audit`).
// Drives Chrome over `--remote-debugging-pipe` (fds 3 & 4, matching omarchy-agent-look-page)
// with `--use-angle=gl-egl` for real Apple M1 WebGL2 rendering, zero desktop windows.

import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { StringDecoder } from "node:string_decoder";
import { discoverBrowser } from "./lifecycle.mjs";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function connectCdpPipe(child) {
  const input = child.stdio[3];
  const output = child.stdio[4];
  const decoder = new StringDecoder("utf8");
  const pending = new Map();
  const listeners = new Map();
  let nextId = 0;
  let buffer = "";
  let closedErr = null;

  const failAll = () => {
    closedErr ??= new Error("Headless browser CDP pipe closed");
    for (const { reject } of pending.values()) reject(closedErr);
    pending.clear();
  };

  output.on("data", (chunk) => {
    buffer += decoder.write(chunk);
    let idx;
    while ((idx = buffer.indexOf("\0")) >= 0) {
      const raw = buffer.slice(0, idx);
      buffer = buffer.slice(idx + 1);
      if (!raw) continue;
      let msg;
      try {
        msg = JSON.parse(raw);
      } catch {
        continue;
      }
      if (msg.id && pending.has(msg.id)) {
        const { resolve, reject } = pending.get(msg.id);
        pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message || JSON.stringify(msg.error)));
        else resolve(msg.result);
      } else if (msg.method) {
        const list = listeners.get(msg.method) || [];
        for (const fn of list) fn(msg.params, msg.sessionId);
      }
    }
  });

  output.on("close", failAll);
  input.on("error", failAll);
  child.once("exit", failAll);

  return {
    send(method, params = {}, sessionId = undefined) {
      if (closedErr) return Promise.reject(closedErr);
      return new Promise((resolve, reject) => {
        const id = ++nextId;
        pending.set(id, { resolve, reject });
        const frame = { id, method, params };
        if (sessionId) frame.sessionId = sessionId;
        input.write(JSON.stringify(frame) + "\0");
      });
    },
    on(method, fn) {
      const list = listeners.get(method) || [];
      list.push(fn);
      listeners.set(method, list);
    },
  };
}

async function launchHeadlessCdp(browserPath, width, height, profileDir) {
  for (const sandbox of [true, false]) {
    const args = [
      "--headless=new",
      "--remote-debugging-pipe",
      `--user-data-dir=${profileDir}`,
      "--use-angle=gl-egl",
      "--disable-extensions",
      "--no-first-run",
      "--no-default-browser-check",
      "--hide-scrollbars",
      "--mute-audio",
      `--window-size=${width},${height}`,
      ...(sandbox ? [] : ["--no-sandbox"]),
      "about:blank",
    ];
    const child = spawn(browserPath, args, {
      stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"],
    });
    const cdp = connectCdpPipe(child);
    try {
      await Promise.race([
        cdp.send("Browser.getVersion"),
        sleep(10000).then(() => {
          throw new Error("CDP startup timeout");
        }),
      ]);
      return { child, cdp };
    } catch {
      try {
        child.kill("SIGKILL");
      } catch {}
      await sleep(150);
    }
  }
  throw new Error(`Failed to start headless browser at ${browserPath}`);
}

export async function runHeadlessAudit({
  baseUrl,
  browserPath = null,
  allSteps = false,
  outSbs = null,
  outMono = null,
  settleMs = 700,
}) {
  const browser = discoverBrowser(browserPath);
  if (!browser) {
    throw new Error("No Chromium/Chrome browser found for headless --audit");
  }

  const profileDir = fs.mkdtempSync(path.join(os.tmpdir(), "holofact-audit-"));
  let child = null;

  try {
    const launched = await launchHeadlessCdp(browser.path, 3840, 1080, profileDir);
    child = launched.child;
    const cdp = launched.cdp;

    const consoleErrors = [];
    const pageErrors = [];
    const failedLoads = [];

    const { targetId } = await cdp.send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await cdp.send("Target.attachToTarget", { targetId, flatten: true });

    await cdp.send("Page.enable", {}, sessionId);
    await cdp.send("Runtime.enable", {}, sessionId);
    await cdp.send("Network.enable", {}, sessionId);

    cdp.on("Runtime.consoleAPICalled", (p) => {
      if (p.type === "error") {
        const text = (p.args || []).map((a) => a.value ?? a.description ?? "").join(" ");
        consoleErrors.push(text);
      }
    });
    cdp.on("Runtime.exceptionThrown", (p) => {
      const ex = p.exceptionDetails;
      pageErrors.push(ex?.exception?.description || ex?.text || "Uncaught exception");
    });
    cdp.on("Network.loadingFailed", (p) => {
      if (!p.canceled) {
        failedLoads.push(`${p.errorText || "load failed"} (${p.type || "resource"})`);
      }
    });

    // 1. Evaluate Full-SBS at exact 3840x1080 (scale=1)
    await cdp.send(
      "Emulation.setDeviceMetricsOverride",
      { width: 3840, height: 1080, deviceScaleFactor: 1, mobile: false },
      sessionId
    );
    await cdp.send("Page.navigate", { url: `${baseUrl}/?mode=sbs` }, sessionId);
    await sleep(settleMs);

    // Wait up to 4s for window.Holofact.audit to become ready
    let ready = false;
    for (let i = 0; i < 20; i++) {
      const check = await cdp.send(
        "Runtime.evaluate",
        {
          expression: `Boolean(window.Holofact && typeof window.Holofact.audit === "function" && window.__HOLOFACT_INSTANCE__)`,
          returnByValue: true,
        },
        sessionId
      );
      if (check?.result?.value === true) {
        ready = true;
        break;
      }
      await sleep(200);
    }

    if (!ready) {
      return {
        ok: false,
        browser: browser.path,
        errors: ["Timed out waiting for window.Holofact runtime to initialize"],
        consoleErrors,
        pageErrors,
        failedLoads,
        steps: [],
      };
    }

    const evalAudit = async (stepIdx = null) => {
      const expr =
        stepIdx === null
          ? `JSON.stringify(window.Holofact.audit())`
          : `JSON.stringify(window.Holofact.audit(${stepIdx}))`;
      const r = await cdp.send(
        "Runtime.evaluate",
        { expression: expr, returnByValue: true },
        sessionId
      );
      return JSON.parse(r.result.value);
    };

    const firstReport = await evalAudit(null);
    const stepReports = [firstReport];

    if (allSteps && firstReport.stepCount > 1) {
      for (let s = 1; s < firstReport.stepCount; s++) {
        stepReports.push(await evalAudit(s));
      }
    }

    if (outSbs) {
      const shot = await cdp.send(
        "Page.captureScreenshot",
        { format: "png", fromSurface: true },
        sessionId
      );
      fs.writeFileSync(outSbs, Buffer.from(shot.data, "base64"));
    }

    // 2. Also verify Mono inline mode at 728x460 (T3 Code html_render width)
    let monoCheck = null;
    await cdp.send(
      "Emulation.setDeviceMetricsOverride",
      { width: 728, height: 460, deviceScaleFactor: 2, mobile: false },
      sessionId
    );
    await cdp.send("Page.navigate", { url: `${baseUrl}/?mode=mono` }, sessionId);
    await sleep(Math.max(450, Math.round(settleMs * 0.7)));

    const monoEval = await cdp.send(
      "Runtime.evaluate",
      {
        expression: `JSON.stringify({
          scrollHeight: document.documentElement.scrollHeight,
          hasFullscreenClass: document.documentElement.classList.contains("holofact-fullscreen"),
          bodyBg: getComputedStyle(document.body).backgroundColor
        })`,
        returnByValue: true,
      },
      sessionId
    );
    try {
      monoCheck = JSON.parse(monoEval.result.value);
    } catch {}

    if (outMono) {
      const shot = await cdp.send(
        "Page.captureScreenshot",
        { format: "png", fromSurface: true },
        sessionId
      );
      fs.writeFileSync(outMono, Buffer.from(shot.data, "base64"));
    }

    const allErrors = [];
    const allWarnings = [];
    for (const sr of stepReports) {
      for (const e of sr.errors || []) allErrors.push(`step ${sr.stepIndex}: ${e}`);
      for (const w of sr.warnings || []) allWarnings.push(`step ${sr.stepIndex}: ${w}`);
    }
    if (monoCheck && monoCheck.hasFullscreenClass) {
      allErrors.push("Mono mode unexpectedly applied holofact-fullscreen class");
    }
    for (const e of consoleErrors) allErrors.push(`console.error: ${e}`);
    for (const e of pageErrors) allErrors.push(`uncaught: ${e}`);
    for (const e of failedLoads) allErrors.push(`network: ${e}`);

    return {
      ok: allErrors.length === 0,
      browser: browser.path,
      format: firstReport.format,
      stepCount: firstReport.stepCount,
      steps: stepReports,
      monoCheck,
      consoleErrors,
      pageErrors,
      failedLoads,
      warnings: allWarnings,
      errors: allErrors,
    };
  } finally {
    if (child && child.exitCode === null && child.signalCode === null) {
      try {
        child.kill("SIGKILL");
      } catch {}
    }
    await sleep(100);
    fs.rmSync(profileDir, { recursive: true, force: true });
  }
}
