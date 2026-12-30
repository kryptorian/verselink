// Where you went: past sessions with their places, quantum jumps and the positions you took. All of
// it from files on this PC (recaps and track.json).
import { esc, dist } from "../navview.js";
import { fmtLatLon } from "./globe.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);
const clock = (ms) => new Date(ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
const day = (ms) => new Date(ms).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", year: "numeric" });
const dur = (ms) => { const m = Math.round(ms / 60000); return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`; };

const load = () => fetch("/api/nav/history").then((r) => (r.ok ? r.json() : null)).catch(() => null);
/** One session's way on one map: what the Exploration page shows for #past=<start>,<map>. */
export async function sessionOnMap(hash) {
  const [, t, frame] = /^#past=(\d+),(.+)$/.exec(hash) ?? [];
  if (!t) return null;
  const f = decodeURIComponent(frame), s = (await load())?.sessions.find((x) => x.started_ms === +t), points = s?.points.filter((p) => p.local && p.frame === f) ?? [];
  return points.length ? { t: +t, frame: f, body: points[0].body_key, title: `${day(+t)}, ${clock(+t)}`, path: points.map((p) => p.local) } : null;
}

export function initHistory({ post }) {
  let data = null, more = 8;
  const open = new Set();
  const reload = () => load().then((v) => { if (v) { data = v; render(); } });
  function line(s) {
    const jumps = s.jumps.map((j) => ({ t: j.atMs, html: `Quantum to <b>${esc(j.to)}</b>${j.from ? ` from ${esc(j.from)}` : ""}${j.distanceKm ? ` · ${dist(j.distanceKm * 1000)}` : ""}` }));
    const pts = s.points.map((p) => ({ t: p.at_ms, html: `Position at <b>${esc(p.near || p.place || p.body_key || "unknown place")}</b>${p.body_key && p.body_key !== p.place ? ` · ${esc(p.body_key)}` : ""}${p.local ? ` · ${fmtLatLon(p.local)}` : ""}` }));
    return [...jumps, ...pts].sort((a, b) => a.t - b.t);
  }
  function render() {
    const l = data?.sessions ?? [];
    $("th-count").textContent = l.length ? `${l.length} session${l.length > 1 ? "s" : ""}` : "";
    $("th-forget").hidden = !data?.positions;
    $("th-more").hidden = l.length <= more;
    $("th-list").innerHTML = !l.length ? `<li class="sub">Nothing yet. Sessions with places, quantum jumps or positions show up here.</li>` : l.slice(0, more).map((s) => {
      const placed = [...new Set(s.points.filter((p) => p.local && p.frame).map((p) => p.frame))];
      const facts = [dur(s.ended_ms - s.started_ms), s.jumps.length && `${s.jumps.length} jump${s.jumps.length > 1 ? "s" : ""}`, s.points.length && `${s.points.length} position${s.points.length > 1 ? "s" : ""}`, s.quantum_km > 1 && `${dist(s.quantum_km * 1000)} in quantum`].filter(Boolean).join(" · ");
      return `<li data-t="${s.started_ms}"><details${open.has(s.started_ms) ? " open" : ""}><summary><b>${day(s.started_ms)}, ${clock(s.started_ms)}</b> <span class="sub">${facts}</span>${s.places.length ? `<span class="th-places">${s.places.slice(0, 12).map(esc).join(" › ")}${s.places.length > 12 ? " …" : ""}</span>` : ""}</summary>
        <ol class="th-line">${line(s).map((x) => `<li><time>${clock(x.t)}</time><span>${x.html}</span></li>`).join("") || `<li class="sub">No jumps or positions in this session.</li>`}</ol>
        <div class="th-act">${placed.map((f) => `<a class="btn small" href="/explore/#past=${s.started_ms},${encodeURIComponent(f)}">Show on the map: ${esc(f.replace(/^game:/, ""))}</a>`).join("")}${s.points.length ? `<button class="btn small ghost" type="button" data-forget="1">Forget these positions</button>` : ""}</div></details></li>`;
    }).join("");
  }
  $("th-list").addEventListener("toggle", (e) => { const t = Number(e.target.closest("li[data-t]")?.dataset.t); if (e.target.open) open.add(t); else open.delete(t); }, true);
  $("th-list").addEventListener("click", async (e) => {
    const b = e.target.closest("button"), s = b && data.sessions.find((x) => x.started_ms === Number(b.closest("li[data-t]").dataset.t));
    if (!s) return;
    if (b.dataset.forget) {
      if (!(await ask("Forget the positions of this session, and cover the ground they uncovered? Your saved spots stay.", { ok: "Forget", danger: true }))) return;
      await post("forget_track", { from_ms: s.points[0].at_ms, to_ms: s.points.at(-1).at_ms });
      reload();
    }
  });
  $("th-more").addEventListener("click", () => { more += 20; render(); });
  $("th-forget").addEventListener("click", async () => { if (await ask(`Forget all ${data.positions} positions? The ground they uncovered is covered again. Your saved spots, and the places and jumps in your recaps, stay.`, { ok: "Forget all", danger: true })) { await post("forget_track", { all: true }); reload(); } });
  reload();
  return { load: reload };
}
