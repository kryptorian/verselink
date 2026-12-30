// The VerseLink relay. A squad's host and members each connect outward to it, and it passes sealed
// messages between them. It can't read them: the keys are in the invite link and never reach it.
// Nothing is stored or logged. One Durable Object per squad.

const MEMBERS = 40;
const LARGEST = 66 * 1024;
/** Bytes a member may send: in a row, and per second after that. */
const BURST = 3 * 1024 * 1024;
const PER_SECOND = 128 * 1024;
/** Messages a member may send, the same way. */
const MSG_BURST = 300;
const MSG_PER_SECOND = 40;

// Host <-> relay: one byte for what it is, four for the member's number, then the sealed message.
const OPEN = 1;
const DATA = 2;
const CLOSE = 3;

const ROOM = /^[0-9a-f]{64}$/;
const KEY = /^[0-9a-f]{64}$/;

const hex = (b) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
const sha256 = async (s) => hex(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s)));

const PAGE = `<!doctype html><meta name="viewport" content="width=device-width"><title>VerseLink squad</title>
<body style="font:18px/1.5 system-ui;max-width:32em;margin:15vh auto;padding:0 1em;background:#071018;color:#d8e6f0">
<h1>VerseLink squad invite</h1><p>Copy the whole link from the address bar. In VerseLink, open the Squad page, paste it under
"Invite link or host address" and press Join.</p><p style="opacity:.7">VerseLink is an unofficial community tool, not endorsed by RSI or Cloud Imperium Games.</p>`;

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    if (url.pathname === "/") {
      // Somebody opened an invite link in a browser. What comes after its # never gets here.
      if (req.headers.get("Accept")?.includes("text/html")) return new Response(PAGE, { headers: { "Content-Type": "text/html; charset=utf-8" } });
      return Response.json({ relay: "verselink", version: 1, key: !!env.HOST_KEY });
    }
    const m = url.pathname.match(/^\/v1\/(host|join)\/([^/]+)$/);
    if (!m || !ROOM.test(m[2])) return new Response("Not found", { status: 404 });
    if (req.headers.get("Upgrade")?.toLowerCase() !== "websocket") return new Response("Not a page", { status: 426 });
    // Apps only: a web page can't use somebody's browser to connect here.
    if (req.headers.has("Origin")) return new Response("Forbidden", { status: 403 });
    if (m[1] === "host") {
      // The room's name is the fingerprint of the host's key, so nobody else can take the room.
      const key = (req.headers.get("Authorization") ?? "").replace(/^Bearer /, "");
      if (!KEY.test(key) || (await sha256(key)) !== m[2]) return new Response("Forbidden", { status: 403 });
      // If the relay's owner set a key, only people who know it can host here.
      if (env.HOST_KEY && (await sha256(req.headers.get("X-Relay-Key") ?? "")) !== (await sha256(env.HOST_KEY))) {
        return new Response("This relay needs its key", { status: 401 });
      }
    }
    return env.ROOMS.get(env.ROOMS.idFromName(m[2])).fetch(req);
  },
};

export class Room {
  constructor(ctx) {
    this.ctx = ctx;
    this.pace = new Map();
    // Keeps idle connections open without waking the room.
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
  }

  host() {
    return this.ctx.getWebSockets("host").find((w) => w.readyState === WebSocket.OPEN);
  }

  members() {
    return this.ctx.getWebSockets("member").filter((w) => w.readyState === WebSocket.OPEN);
  }

  toHost(what, n, body = new Uint8Array()) {
    const out = new Uint8Array(5 + body.byteLength);
    out[0] = what;
    new DataView(out.buffer).setUint32(1, n);
    out.set(new Uint8Array(body), 5);
    try {
      this.host()?.send(out);
    } catch {
      /* it has just gone */
    }
  }

  async fetch(req) {
    const isHost = new URL(req.url).pathname.startsWith("/v1/host/");
    const { 0: theirs, 1: ours } = new WebSocketPair();
    if (isHost) {
      // The host came back: its old line and the members' old keys are of no use now.
      for (const w of this.ctx.getWebSockets()) w.close(4001, "The host connected again");
      this.pace.clear();
      this.ctx.acceptWebSocket(ours, ["host"]);
    } else {
      if (!this.host()) return new Response("The host isn't here", { status: 404 });
      const here = this.members();
      if (here.length >= MEMBERS) return new Response("Full", { status: 503 });
      const used = new Set(here.map((w) => w.deserializeAttachment()));
      let n;
      do n = crypto.getRandomValues(new Uint32Array(1))[0];
      while (used.has(n));
      this.ctx.acceptWebSocket(ours, ["member"]);
      ours.serializeAttachment(n);
      this.toHost(OPEN, n);
    }
    return new Response(null, { status: 101, webSocket: theirs });
  }

  /** Whether this member stays within what one may send. */
  fair(n, size) {
    const now = Date.now();
    const p = this.pace.get(n) ?? { bytes: BURST, msgs: MSG_BURST, at: now };
    const s = (now - p.at) / 1000;
    p.bytes = Math.min(BURST, p.bytes + s * PER_SECOND) - size;
    p.msgs = Math.min(MSG_BURST, p.msgs + s * MSG_PER_SECOND) - 1;
    p.at = now;
    this.pace.set(n, p);
    return p.bytes >= 0 && p.msgs >= 0;
  }

  webSocketMessage(ws, msg) {
    if (typeof msg === "string" || msg.byteLength > LARGEST) return ws.close(1009, "Not accepted");
    const n = ws.deserializeAttachment();
    if (n !== null && n !== undefined) {
      if (!this.fair(n, msg.byteLength)) {
        ws.close(4029, "Too much");
        return this.gone(n);
      }
      return this.toHost(DATA, n, msg);
    }
    if (msg.byteLength < 5) return;
    const what = new Uint8Array(msg)[0];
    const to = new DataView(msg).getUint32(1);
    const member = this.members().find((w) => w.deserializeAttachment() === to);
    if (!member) return;
    if (what === DATA) member.send(msg.slice(5));
    else if (what === CLOSE) {
      this.pace.delete(to);
      member.close(4003, "Closed by the host");
    }
  }

  gone(n) {
    if (this.pace.delete(n) || this.host()) this.toHost(CLOSE, n);
  }

  webSocketClose(ws) {
    try {
      ws.close();
    } catch {
      /* already closed */
    }
    const n = ws.deserializeAttachment();
    if (n !== null && n !== undefined) this.gone(n);
    else if (!this.host()) for (const w of this.members()) w.close(4004, "The host has gone");
  }

  webSocketError(ws) {
    this.webSocketClose(ws);
  }
}
