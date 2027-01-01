// The waypoint and the trip: a guide to a saved spot from your own /showlocation, the stops of a
// trip, and where you went. Spots are saved and shown on the Exploration page (explore/explore.js).
// Lives on the Trip page; trip.js calls initLocations(es) with its telemetry stream.
import { mountNav } from "../navview.js";
import { initPlanner } from "./planner.js";
import { initHistory } from "./history.js";
import { span as time } from "../when.js";
import { uiIcon, fillIcons } from "../icons.js";

fillIcons();
const $ = (id) => document.getElementById(id);
let state = { bookmarks: [], target: null, fix: null, guidance: null };
let planner = null, trips = null;
const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const dist = (m) => (m == null ? "—" : m < 1000 ? `${Math.round(m)} m` : m < 1e6 ? `${(m / 1000).toFixed(1)} km` : m < 1e9 ? `${Math.round(m / 1000).toLocaleString()} km` : `${(m / 1e9).toFixed(2)} Gm`);
const ago = (ms) => { const s = Math.round(ms / 1000); return s < 60 ? `${s} s ago` : s < 3600 ? `${Math.round(s / 60)} min ago` : `${Math.round(s / 3600)} h ago`; };

async function post(action, body = {}) {
  const r = await fetch(`/api/nav/${action}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  const v = await r.json().catch(() => ({ ok: false, message: "No answer from the app." }));
  if (v.bookmarks) { state = v; render(); }
  if (v.message) say(v.message, v.ok);
  return v;
}

function say(text, ok = true) {
  const m = $("nv-msg");
  m.textContent = text;
  m.className = `nv-msg ${ok ? "ok" : "bad"}`;
}

// The off-course dial: 0° at the top means flying straight at the waypoint; 180° is the wrong way.
// The game doesn't say which way you face, so only how far off is known, not left or right.
function dial(off) {
  const a = off == null ? null : Math.max(0, Math.min(180, off));
  const col = a == null ? "var(--muted)" : a < 15 ? "var(--green)" : a < 60 ? "var(--amber)" : "var(--red)";
  const arc = (deg) => { const r = (deg - 90) * Math.PI / 180; return [60 + 48 * Math.cos(r), 60 + 48 * Math.sin(r)]; };
  const cone = a == null ? "" : (() => { const [x1, y1] = arc(-a), [x2, y2] = arc(a); return `<path d="M60 60 L${x1.toFixed(1)} ${y1.toFixed(1)} A48 48 0 ${a > 90 ? 1 : 0} 1 ${x2.toFixed(1)} ${y2.toFixed(1)} Z" fill="${col}" opacity=".22"/>`; })();
  const needle = a == null ? "" : (() => { const [x, y] = arc(a); const [x2, y2] = arc(-a); return `<line x1="60" y1="60" x2="${x.toFixed(1)}" y2="${y.toFixed(1)}" stroke="${col}" stroke-width="3" stroke-linecap="round"/><line x1="60" y1="60" x2="${x2.toFixed(1)}" y2="${y2.toFixed(1)}" stroke="${col}" stroke-width="3" stroke-linecap="round" opacity=".45"/>`; })();
  return `<svg class="nv-dial" viewBox="0 0 120 120" aria-hidden="true">
    <circle cx="60" cy="60" r="48" fill="none" style="stroke:rgba(var(--k3fe0ff, 63, 224, 255), .25)" stroke-width="2"/>
    ${[0, 45, 90, 135, 180, 225, 270, 315].map((d) => { const [x, y] = arc(d), [x2, y2] = (() => { const r = (d - 90) * Math.PI / 180; return [60 + 42 * Math.cos(r), 60 + 42 * Math.sin(r)]; })(); return `<line x1="${x.toFixed(1)}" y1="${y.toFixed(1)}" x2="${x2.toFixed(1)}" y2="${y2.toFixed(1)}" style="stroke:rgba(var(--k3fe0ff, 63, 224, 255), .4)"/>`; }).join("")}
    ${cone}${needle}
    <path d="M60 6 l6 10 h-12 z" fill="var(--cyan)"/>
    <circle cx="60" cy="60" r="4" fill="var(--text)"/>
  </svg>`;
}

function render() {
  const { bookmarks, target, fix, guidance: g } = state;
  $("fix-age").textContent = fix ? `Fix ${ago(Date.now() - fix.at_ms)}${fix.place ? ` · ${fix.place}` : ""}` : "No fix yet";
  $("nv-clear").hidden = target == null;
  const t = bookmarks.find((b) => b.id === target);
  const body = $("nv-guide-body");
  if (!t) body.innerHTML = `<p class="sub">Pick a place in <a href="/explore/#spots">Exploration</a> and press <b>Set waypoint</b>.</p>`;
  else if (!g) body.innerHTML = `<div class="nv-tname">${esc(t.name)}</div><p class="sub">Type <code>/showlocation</code> in the game, then press <b>Update position</b> to see how far it is.</p>`;
  else if (g.frames_differ) body.innerHTML = `<div class="nv-tname">${esc(t.name)}</div><p class="nv-warn">Can't tell how far: one of the two positions was taken on a planet or moon and the other in space (or on another planet, or in another star system). Take a fix where the waypoint was saved.</p>`;
  else {
    const off = g.off_deg;
    const closing = g.closing_ms;
    const verdict = off == null ? "Move a little, then take another fix to get a direction."
      : closing > 0.5 ? (off < 10 ? "Straight at it. Keep going." : `Turn about ${Math.round(off)}° towards it.`) : "Moving away or sideways: turn around.";
    body.innerHTML = `<div class="nv-row">
      ${dial(off)}
      <div class="nv-read">
        <div class="nv-tname">${esc(t.name)}</div>
        <div class="nv-dist">${dist(g.distance_m)}</div>
        <dl class="nv-dl">
          <dt>Off course</dt><dd>${off == null ? "—" : `${Math.round(off)}°`}</dd>
          <dt>Closing</dt><dd>${closing == null ? "—" : `${closing >= 0 ? "" : "−"}${dist(Math.abs(closing))}/s`}</dd>
          <dt>Time to go</dt><dd>${g.eta_s == null ? "—" : `≈ ${time(g.eta_s)}`}</dd>
        </dl>
        ${state.aim ? "" : `<p class="nv-verdict">${verdict}</p>`}
        <p class="sub">From your fix ${ago(g.fix_age_ms)}. ${state.aim ? 'After every turn: fly straight for ten seconds, then <code>/showlocation</code>.' : "The direction compares your last two fixes, so update often while flying."}</p>
        ${g.surface ? `<p class="nv-warn">${uiIcon("warning")}On or near a planet or moon: they turn, so a spot saved on the surface moves away from its saved position over time. Use it soon after saving.</p>` : ""}
      </div>
    </div>`;
  }
  planner?.render();
}

export function initLocations(es) {
  const ctx = { state: () => state, post };
  planner = initPlanner(ctx);
  trips = initHistory({ post });
  $("nv-fix").addEventListener("click", () => post("fix"));
  $("nv-marker").addEventListener("click", () => post("marker"));
  $("nv-clear").addEventListener("click", () => post("target", { id: null }));
  let lastFix = null;
  const take = (v) => { state = v; render(); if (lastFix !== null && v.fix?.at_ms !== lastFix) trips.load(); lastFix = v.fix?.at_ms ?? 0; };
  fetch("/api/nav").then((r) => r.json()).then(take);
  es?.addEventListener("nav", (e) => take(JSON.parse(e.data)));
  setInterval(render, 15000); // keep "x min ago" fresh
  // Live compass under the waypoint (turns in a ship on a placed planet or moon).
  const cmp = mountNav($("nv-compass"), { es, globe: false });
  return { frame: (f) => cmp.update(f) };
}
