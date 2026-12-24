// Zero-dependency RFC 6455 WebSocket server + xreal-sense Unix socket bridge.
// Runs ONLY while `holofact-view` is active (zero idle overhead when closed).

import crypto from "node:crypto";
import net from "node:net";

const WS_MAGIC = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

export function encodeWsFrame(payload, opcode = 0x1) {
  const data = Buffer.isBuffer(payload) ? payload : Buffer.from(String(payload), "utf8");
  const len = data.length;
  let header;
  if (len < 126) {
    header = Buffer.allocUnsafe(2);
    header[0] = 0x80 | (opcode & 0x0f);
    header[1] = len;
  } else if (len < 65536) {
    header = Buffer.allocUnsafe(4);
    header[0] = 0x80 | (opcode & 0x0f);
    header[1] = 126;
    header.writeUInt16BE(len, 2);
  } else {
    header = Buffer.allocUnsafe(10);
    header[0] = 0x80 | (opcode & 0x0f);
    header[1] = 127;
    header.writeBigUInt64BE(BigInt(len), 2);
  }
  return Buffer.concat([header, data]);
}

export class WsFrameDecoder {
  constructor(onFrame) {
    this.onFrame = onFrame;
    this.buf = Buffer.alloc(0);
  }

  push(chunk) {
    this.buf = this.buf.length ? Buffer.concat([this.buf, chunk]) : chunk;
    while (this.buf.length >= 2) {
      const b0 = this.buf[0];
      const b1 = this.buf[1];
      const opcode = b0 & 0x0f;
      const masked = (b1 & 0x80) !== 0;
      let len = b1 & 0x7f;
      let offset = 2;

      if (len === 126) {
        if (this.buf.length < 4) return;
        len = this.buf.readUInt16BE(2);
        offset = 4;
      } else if (len === 127) {
        if (this.buf.length < 10) return;
        const big = this.buf.readBigUInt64BE(2);
        if (big > 1048576n) {
          this.buf = Buffer.alloc(0);
          return;
        }
        len = Number(big);
        offset = 10;
      }

      const maskLen = masked ? 4 : 0;
      if (this.buf.length < offset + maskLen + len) return;

      const payload = Buffer.allocUnsafe(len);
      if (masked) {
        const mask = this.buf.subarray(offset, offset + 4);
        const body = this.buf.subarray(offset + 4, offset + 4 + len);
        for (let i = 0; i < len; i++) {
          payload[i] = body[i] ^ mask[i & 3];
        }
      } else {
        this.buf.copy(payload, 0, offset, offset + len);
      }

      this.buf = this.buf.subarray(offset + maskLen + len);
      this.onFrame({ opcode, payload });
    }
  }
}

export function defaultSenseSocketPath() {
  const rt = process.env.XDG_RUNTIME_DIR;
  if (rt) return `${rt}/xreal-sense.sock`;
  const uid = typeof process.getuid === "function" ? process.getuid() : 1000;
  return `/run/user/${uid}/xreal-sense.sock`;
}

export function compactSenseMessage(rawObj) {
  if (!rawObj || typeof rawObj !== "object") return null;
  if (rawObj.type === "event") {
    return {
      type: "event",
      event: rawObj.event || "unknown",
      connected: !!rawObj.connected,
      worn: rawObj.worn ?? null,
      ts: rawObj.ts_ms || Date.now(),
    };
  }
  if (rawObj.type === "state") {
    const pose = rawObj.pose || null;
    const rel = pose?.relative_deg;
    return {
      type: "pose",
      connected: !!rawObj.connected,
      worn: !!(rawObj.worn && rawObj.worn.worn),
      quat: Array.isArray(pose?.quat) ? pose.quat : [1, 0, 0, 0],
      rel: rel ? [rel.yaw || 0, rel.pitch || 0, rel.roll || 0] : [0, 0, 0],
      gyro: Array.isArray(pose?.gyro_rad_s) ? pose.gyro_rad_s : [0, 0, 0],
      ts: rawObj.ts_ms || Date.now(),
    };
  }
  return null;
}

export class SenseWsBridge {
  constructor(options = {}) {
    this.sockPath = options.sockPath || defaultSenseSocketPath();
    this.token = options.token || "";
    this.rateHz = options.rateHz || 60;
    this.enabled = options.enabled !== false;
    this.onCloseCommand = options.onCloseCommand || null;

    this.clients = new Set();
    this.senseSock = null;
    this.senseBuf = "";
    this.reconnectTimer = null;
    this.stopped = false;
    this.lastPoseJson = null;
    this.screenJson = null;
  }

  /** Tell the page how large the glasses' spatial screen is (1 = 100 %), now and on reconnect. */
  setScreenScale(scale) {
    if (!Number.isFinite(scale) || scale <= 0) return;
    this.screenJson = JSON.stringify({ type: "screen", scale });
    this.broadcast(this.screenJson);
  }

  start() {
    if (!this.enabled || this.stopped) return;
    this._connectSense();
  }

  _connectSense() {
    if (this.stopped || !this.enabled || this.senseSock) return;
    const sock = net.createConnection(this.sockPath);
    this.senseSock = sock;
    this.senseBuf = "";

    sock.on("connect", () => {
      try {
        sock.write(
          JSON.stringify({ cmd: "subscribe", rate_hz: this.rateHz, events_only: false }) + "\n"
        );
      } catch {}
    });

    sock.on("data", (chunk) => {
      this.senseBuf += chunk.toString("utf8");
      let nl;
      while ((nl = this.senseBuf.indexOf("\n")) >= 0) {
        const line = this.senseBuf.slice(0, nl).trim();
        this.senseBuf = this.senseBuf.slice(nl + 1);
        if (!line) continue;
        try {
          const parsed = JSON.parse(line);
          const compact = compactSenseMessage(parsed);
          if (compact) {
            const json = JSON.stringify(compact);
            if (compact.type === "pose") this.lastPoseJson = json;
            this.broadcast(json);
          }
        } catch {
          // Ignore partial or malformed lines
        }
      }
    });

    const scheduleReconnect = () => {
      if (this.senseSock === sock) {
        this.senseSock = null;
      }
      if (!this.stopped && !this.reconnectTimer) {
        this.reconnectTimer = setTimeout(() => {
          this.reconnectTimer = null;
          this._connectSense();
        }, 1000);
      }
    };

    sock.on("error", scheduleReconnect);
    sock.on("close", scheduleReconnect);
  }

  sendSenseCommand(cmd) {
    if (this.senseSock && !this.senseSock.destroyed) {
      try {
        this.senseSock.write(JSON.stringify({ cmd }) + "\n");
        return true;
      } catch {
        return false;
      }
    }
    return false;
  }

  handleUpgrade(req, socket) {
    const host = String(req.headers.host || "");
    if (host && !/^(127\.0\.0\.1|localhost|\[::1\])(:\d+)?$/i.test(host)) {
      socket.write("HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n");
      socket.destroy();
      return;
    }
    const url = new URL(req.url || "/", "http://127.0.0.1");
    if (url.pathname !== "/ws/pose") {
      socket.write("HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n");
      socket.destroy();
      return;
    }
    if (this.token && url.searchParams.get("token") !== this.token) {
      socket.write("HTTP/1.1 401 Unauthorized\r\nConnection: close\r\n\r\n");
      socket.destroy();
      return;
    }

    const key = req.headers["sec-websocket-key"];
    if (!key) {
      socket.write("HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n");
      socket.destroy();
      return;
    }

    const accept = crypto
      .createHash("sha1")
      .update(String(key).trim() + WS_MAGIC)
      .digest("base64");

    socket.write(
      [
        "HTTP/1.1 101 Switching Protocols",
        "Upgrade: websocket",
        "Connection: Upgrade",
        `Sec-WebSocket-Accept: ${accept}`,
        "\r\n",
      ].join("\r\n")
    );
    socket.setNoDelay(true);
    this.clients.add(socket);

    for (const json of [this.screenJson, this.lastPoseJson]) {
      if (!json) continue;
      try {
        socket.write(encodeWsFrame(json));
      } catch {}
    }

    const decoder = new WsFrameDecoder(({ opcode, payload }) => {
      if (opcode === 0x8) {
        // Close frame
        try {
          socket.write(encodeWsFrame(Buffer.alloc(0), 0x8));
        } catch {}
        socket.end();
      } else if (opcode === 0x9) {
        // Ping -> Pong
        try {
          socket.write(encodeWsFrame(payload, 0xa));
        } catch {}
      } else if (opcode === 0x1) {
        try {
          const msg = JSON.parse(payload.toString("utf8"));
          if (msg.cmd === "recenter") {
            this.sendSenseCommand("recenter");
          } else if (msg.cmd === "recalibrate") {
            this.sendSenseCommand("recalibrate");
          } else if (msg.cmd === "close") {
            this.onCloseCommand?.();
          }
        } catch {
          // Ignore invalid client JSON
        }
      }
    });

    socket.on("data", (chunk) => decoder.push(chunk));
    const cleanup = () => this.clients.delete(socket);
    socket.on("close", cleanup);
    socket.on("error", cleanup);
  }

  broadcast(text) {
    if (this.clients.size === 0) return;
    const frame = encodeWsFrame(text, 0x1);
    for (const sock of this.clients) {
      if (sock.destroyed || !sock.writable) {
        this.clients.delete(sock);
        continue;
      }
      try {
        sock.write(frame);
      } catch {
        this.clients.delete(sock);
      }
    }
  }

  stop() {
    this.stopped = true;
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    if (this.senseSock) {
      try {
        this.senseSock.destroy();
      } catch {}
      this.senseSock = null;
    }
    for (const sock of this.clients) {
      try {
        sock.write(encodeWsFrame(Buffer.alloc(0), 0x8));
        sock.destroy();
      } catch {}
    }
    this.clients.clear();
  }
}
