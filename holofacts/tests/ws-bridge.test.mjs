import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import test from "node:test";

import { SenseWsBridge } from "../lib/ws-bridge.mjs";

test("SenseWsBridge relays 60 Hz pose frames, validates token, and forwards recenter/close", async () => {
  const sockPath = path.join(os.tmpdir(), `holofact-mock-sense-${process.pid}-${Date.now()}.sock`);
  try {
    fs.unlinkSync(sockPath);
  } catch {}

  const receivedCmds = [];
  let daemonClientSock = null;

  // 1. Mock xreal-sense Unix socket server
  const unixServer = net.createServer((sock) => {
    daemonClientSock = sock;
    let buf = "";
    sock.on("data", (chunk) => {
      buf += chunk.toString("utf8");
      let nl;
      while ((nl = buf.indexOf("\n")) >= 0) {
        const line = buf.slice(0, nl).trim();
        buf = buf.slice(nl + 1);
        if (!line) continue;
        const cmd = JSON.parse(line);
        receivedCmds.push(cmd);
        if (cmd.cmd === "subscribe") {
          sock.write(
            JSON.stringify({
              v: 1,
              type: "state",
              ts_ms: 123456,
              connected: true,
              worn: { state: "worn", worn: true },
              pose: {
                quat: [1, 0, 0, 0],
                relative_deg: { yaw: 12.5, pitch: -4.2, roll: 1.1 },
                gyro_rad_s: [0.01, -0.02, 0.0],
              },
            }) + "\n"
          );
        }
      }
    });
  });

  await new Promise((r) => unixServer.listen(sockPath, r));

  let closeTriggered = false;
  const token = "test-secret-token";
  const bridge = new SenseWsBridge({
    sockPath,
    token,
    rateHz: 60,
    onCloseCommand: () => {
      closeTriggered = true;
    },
  });
  bridge.start();

  const httpServer = http.createServer((_req, res) => {
    res.writeHead(200);
    res.end("ok");
  });
  httpServer.on("upgrade", (req, socket) => bridge.handleUpgrade(req, socket));
  await new Promise((r) => httpServer.listen(0, "127.0.0.1", r));
  const port = httpServer.address().port;

  try {
    // 2. Unauthorized WebSocket attempt must be rejected
    await assert.rejects(async () => {
      await new Promise((resolve, reject) => {
        const badWs = new WebSocket(`ws://127.0.0.1:${port}/ws/pose?token=wrong`);
        badWs.onopen = () => {
          badWs.close();
          resolve();
        };
        badWs.onerror = () => reject(new Error("rejected"));
      });
    });

    // 3. Authorized WebSocket client receives pose and relays recenter + close
    const ws = new WebSocket(`ws://127.0.0.1:${port}/ws/pose?token=${token}`);
    const firstMsg = await new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error("Timed out waiting for WS pose")), 3000);
      ws.onmessage = (ev) => {
        clearTimeout(t);
        resolve(JSON.parse(ev.data));
      };
      ws.onerror = (err) => {
        clearTimeout(t);
        reject(err);
      };
    });

    assert.equal(firstMsg.type, "pose");
    assert.equal(firstMsg.connected, true);
    assert.equal(firstMsg.worn, true);
    assert.deepEqual(firstMsg.rel, [12.5, -4.2, 1.1]);

    // Verify bridge subscribed at 60 Hz
    assert.ok(receivedCmds.some((c) => c.cmd === "subscribe" && c.rate_hz === 60));

    // Screen size reaches connected pages, and pages that connect later
    const nextScreen = (sock) =>
      new Promise((resolve, reject) => {
        const t = setTimeout(() => reject(new Error("Timed out waiting for screen size")), 3000);
        sock.addEventListener("message", (ev) => {
          const msg = JSON.parse(ev.data);
          if (msg.type !== "screen") return;
          clearTimeout(t);
          resolve(msg);
        });
      });
    const live = nextScreen(ws);
    bridge.setScreenScale(NaN); // ignored
    bridge.setScreenScale(1.3);
    assert.deepEqual(await live, { type: "screen", scale: 1.3 });
    const late = new WebSocket(`ws://127.0.0.1:${port}/ws/pose?token=${token}`);
    assert.deepEqual(await nextScreen(late), { type: "screen", scale: 1.3 });
    late.close();

    // Relay recenter & close commands
    ws.send(JSON.stringify({ cmd: "recenter" }));
    ws.send(JSON.stringify({ cmd: "close" }));

    for (let i = 0; i < 30; i++) {
      if (closeTriggered && receivedCmds.some((c) => c.cmd === "recenter")) break;
      await new Promise((r) => setTimeout(r, 25));
    }

    assert.ok(receivedCmds.some((c) => c.cmd === "recenter"), "recenter should reach xreal-sense.sock");
    assert.equal(closeTriggered, true, "close command should trigger shutdown callback");
    ws.close();
  } finally {
    bridge.stop();
    httpServer.close();
    if (daemonClientSock) daemonClientSock.destroy();
    unixServer.close();
    try {
      fs.unlinkSync(sockPath);
    } catch {}
  }
});
