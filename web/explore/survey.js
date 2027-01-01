// The mapping mission on the Exploration page (nav/survey.rs): a square of ground with its own live preview in place of
// the planet map. Fly from waypoint to waypoint, click the water and it runs over the low ground, fly over the gaps,
// then put the result on the planet map. The drawing is our own.
import { bodyOf, isSpace, whereNow, dist, esc } from "../navview.js";
import { fromLatLon, latLon, fmtLatLon } from "../trip/globe.js";
import { heatColour, soilOf, metres } from "../trip/heights.js";
import { worldOf } from "../trip/ground.js";
import { ask } from "/dialog.js";

const PX = 420, FILL_MS = 3200, SIZES = [10, 20, 40, 80, 150], LINES = [[4, "Quick, 4 lines"], [6, "Normal, 6 lines"], [8, "Fine, 8 lines"], [12, "Very fine, 12 lines"]];
const km = (m) => `${m >= 1e4 ? Math.round(m / 1000) : (m / 1000).toFixed(1)} km`;
const coords = (p) => fmtLatLon(fromLatLon({ lat: p.lat, lon: p.lon, r: 1 }));
const noise = (x, y) => { const s = Math.sin(x * 127.1 + y * 311.7) * 43758.5453; return s - Math.floor(s); };
/** Soft random hills between 0 and 1, so that shores aren't made of squares. */
function soft(x, y) {
  const i = Math.floor(x), j = Math.floor(y), u = x - i, v = y - j, a = u * u * (3 - 2 * u), b = v * v * (3 - 2 * v);
  return (noise(i, j) * (1 - a) + noise(i + 1, j) * a) * (1 - b) + (noise(i, j + 1) * (1 - a) + noise(i + 1, j + 1) * a) * b;
}

/** `ctx`: { state(), body() on the map, post(action, body), say(text, ok), toMap(planet) }. */
export function initSurvey(ctx) {
  const $ = (id) => document.getElementById(id), pane = $("survey"), view = $("sv-view"), wrap = view.parentElement;
  const canvas = view.querySelector("canvas"), svg = view.querySelector("svg"), g = canvas.getContext("2d");
  canvas.width = canvas.height = PX;
  let v = null, drawn = "", around = null, asked = 0, raf = 0, base = null, had = null;
  const shown = () => !pane.hidden && !$("ex-side").hidden;

  async function load() {
    const n = ++asked, r = await fetch("/api/nav/survey_now").then((x) => (x.ok ? x.json() : null)).catch(() => null);
    if (r && n === asked) { v = r; show(); }
  }
  const act = async (what, more = {}) => { const r = await ctx.post("survey", { do: what, ...more }); await load(); return r.ok; };

  function show() {
    const on = shown() && !!v?.active && !v.lost;
    if (wrap.classList.contains("surveying") !== on) { wrap.classList.toggle("surveying", on); view.hidden = !on; dispatchEvent(new Event("resize")); }
    if (!shown() || !v) return;
    const html = !v.active ? start() : v.lost ? `<p>${esc(v.body)} has no calibration any more, so this mission can't go on.</p><button class="btn small" type="button" data-do="end">End the mission</button>` : mission();
    // Not under the player's hands.
    if (html !== drawn && !pane.contains(document.activeElement?.closest?.("select, input[type=range]"))) { const top = pane.scrollTop; const keep = [...pane.querySelectorAll("#sv-form select")].map((x) => [x.name, x.value]); drawn = html; pane.innerHTML = html; pane.scrollTop = top; for (const [n, x] of keep) { const el = pane.querySelector(`#sv-form [name="${n}"]`); if (el && n !== "at" && el.querySelector(`[value="${x}"]`)) el.value = x; } far(); }
    if (on) { picture(); marks(); }
  }

  // ---- beginning one
  const places = () => {
    const s = ctx.state(), b = around?.body ?? ctx.body(), now = whereNow(s), list = [];
    if (around) list.push(["map", "The place I picked on the map", b, around]);
    if (now && !isSpace(now.frame)) list.push(["me", "Where I am", now.frame, latLon(now.pos)]);
    for (const o of s.bookmarks.filter((x) => x.local && !isSpace(bodyOf(x)) && (x.id === s.target || bodyOf(x) === b))) list.push([`b${o.id}`, `${o.id === s.target ? "My waypoint: " : ""}${o.name}`, bodyOf(o), latLon(o.local)]);
    return list.filter((p) => s.spins?.[p[2]]);
  };
  function start() {
    const list = places();
    const how = `<ol class="sv-how"><li><b>Fly the waypoints.</b> The app leads you over the area in lines and measures the ground below you.</li><li><b>Mark the water.</b> One click, and it runs over all the low ground that hangs together.</li><li><b>Close the gaps.</b> Where two waters may meet, or nothing is known, you get another waypoint.</li><li><b>Put it on the planet map.</b></li></ol>`;
    if (!list.length) return `<b class="sv-h">Mapping mission</b>${how}<p class="sub">To begin, the app must know a place on a calibrated planet or moon: type <code>/showlocation</code> there, or open its map and click a place with the right mouse button.</p>`;
    return `<b class="sv-h">Mapping mission</b>${how}<form id="sv-form"><label>Around <select name="at">${list.map(([k, t, b]) => `<option value="${k}">${esc(t)} (${esc(b)})</option>`).join("")}</select></label>
      <label>Area <select name="size">${SIZES.map((s) => `<option value="${s}"${s === 20 ? " selected" : ""}>${s} × ${s} km</option>`).join("")}</select></label><label>Detail <select name="lines">${LINES.map(([n, t]) => `<option value="${n}"${n === 6 ? " selected" : ""}>${t}</option>`).join("")}</select></label>
      <button class="btn primary" type="submit">Start the mission</button></form><p class="sub" id="sv-far"></p>`;
  }

  // ---- under way
  /** Ground nobody knows is only worth asking about once the lines are flown. */
  const offers = () => { const flying = v.stops.some((s) => !s.done && !s.gap); return [...v.gaps.filter((x) => x.meet), ...v.gaps.filter((x) => !x.meet && !flying)]; };
  const aimed = (x) => v.stops.some((s) => !s.done && s.gap && Math.hypot(s.x - x.x, s.y - x.y) < (v.size / v.n) * 2);
  function mission() {
    const done = v.stops.filter((s) => s.done).length, i = v.stops.findIndex((s) => s.now), now = v.stops[i], dry = !v.water.length && !v.wet_share;
    const step = (n, title, state, body) => `<section class="sv-step ${state}"><h4><i>${state === "done" ? "✓" : n}</i>${title}</h4>${body}</section>`;
    const gaps = offers();
    const [lo, hi] = v.range ?? [0, 0], from = Math.floor(Math.min(lo, v.level, 0)), to = Math.ceil(Math.max(hi, v.level, from + 10));
    return `<div class="card-head"><b class="sv-h">${esc(v.body)}, ${km(v.size)} across</b><span class="chip">${v.points.toLocaleString("en-US")} points</span></div>
      ${step(1, `Fly the waypoints <span>${done} of ${v.stops.length}</span>`, now ? "now" : "done", `<div class="bar"><i style="width:${v.stops.length ? (done / v.stops.length) * 100 : 100}%"></i></div>
        ${now ? `<p class="sv-next"><b>${now.gap ? "The gap" : `Point ${i + 1}`}</b><code>${coords(now)}</code><span id="sv-to"></span></p><p class="sub">Fly there and on to the next one in a straight line, lower than 3 km over the ground.</p>
        <div class="sv-row">${v.lead ? "" : `<button class="btn small primary" type="button" data-do="lead">Lead me there</button>`}<button class="btn small" type="button" data-do="skip">Skip this one</button>${done ? `<button class="btn small" type="button" data-do="enough">That's enough, go on</button>` : ""}</div>` : ""}
        <details><summary>All coordinates</summary><ol class="sv-list">${v.stops.map((s) => `<li class="${s.done ? "done" : s.now ? "now" : ""}"><code>${coords(s)}</code>${s.gap ? " gap" : ""}</li>`).join("")}</ol></details>`)}
      ${step(2, `Mark the water`, dry ? (now ? "" : "now") : "done", `<p>${dry ? "Click the water on the preview. It runs over all the low ground that hangs together with it; higher ground stays land." : `Water covers ${Math.round(v.wet_share * 100)}% of the area, in ${v.waters === 1 ? "one piece" : `${v.waters} pieces`}. Click a drop to take it off.`}</p>
        ${v.low.map((l, k) => `<div class="sv-ask"><span>Low ground <b>${k + 1}</b>, about ${metres(l.h)}, ${km(l.wide)} wide. Water?</span><button class="btn small" type="button" data-do="water" data-x="${l.x}" data-y="${l.y}">Yes</button><button class="btn small ghost" type="button" data-do="dry" data-x="${l.x}" data-y="${l.y}">No</button></div>`).join("")}
        <label class="sv-level">Water level <input type="range" id="sv-level" min="${from}" max="${to}" step="1" value="${v.level}"><b>${metres(v.level)}</b></label>${v.own_level ? `<button class="btn small ghost" type="button" data-do="level">Back to ${metres(v.auto)}</button>` : ""}`)}
      ${step(3, "Close the gaps", now || dry ? "" : gaps.length ? "now" : "done", gaps.length ? `${gaps.map((x, k) => `<div class="sv-ask"><span><b>${"ABCD"[k]}</b> ${x.meet ? "Two waters may meet here." : "Nobody has been here."} <code>${coords(x)}</code></span>${aimed(x) ? "<b>On your list</b>" : `<button class="btn small" type="button" data-do="gap" data-x="${x.x}" data-y="${x.y}" data-meet="${x.meet}">Fly there</button>`}</div>`).join("")}` : `<p>${now && v.gaps.length ? "First the waypoints above; then the app shows what is still missing." : `No gaps. ${Math.round(v.share * 100)}% of the area is known.`}</p>`)}
      ${step(4, "Put it on the planet map", v.same ? "done" : dry ? "" : "now", `<p>${v.same ? "This is on your planet map now." : v.applied ? "The water changed since you put it there." : "The water here replaces the estimate. What you painted yourself stays."}</p><div class="sv-row"><button class="btn ${v.same ? "" : "primary"}" type="button" data-do="apply"${dry || v.same ? " disabled" : ""}>${v.applied && !v.same ? "Update the planet map" : "Put it on the planet map"}</button>${v.applied ? `<button class="btn" type="button" data-do="see" title="The planet map, close in on this area">Show the planet map</button>` : ""}</div>`)}
      <div class="sv-row sv-end"><label class="check"><input type="checkbox" id="sv-voice"${v.voice ? " checked" : ""}> <span>Say each point out loud</span></label><button class="btn small ghost" type="button" data-do="end">End the mission</button></div>
      <p class="note">The game gives heights only straight below your ship. Ground between your lines is worked out from them, so a narrow river or ridge in between can be missed.</p>`;
  }

  // ---- the preview
  /** Without the steps between squares. */
  function smooth(list, n) {
    for (let k = 0; k < 3; k++) list = list.map((h, q) => { if (h == null) return null; const x = q % n, y = (q / n) | 0; let s = 0, w = 0; for (let b = -1; b < 2; b++) for (let a = -1; a < 2; a++) { const o = x + a < 0 || x + a >= n ? null : list[(y + b) * n + x + a]; if (o != null) { const z = (2 - a * a) * (2 - b * b); s += z * o; w += z; } } return s / w; });
    return list;
  }
  const at = (p) => [((p.x / v.size + 0.5) * 1000), ((0.5 - p.y / v.size) * 1000)];
  const NOT = -9999;
  /** Colours of the ground and when the water reaches each dot; only when something changed. */
  function prepare() {
    const n = v.n, [lo, hi] = v.range ?? [0, 1], soil = soilOf(worldOf(v.body, ctx.state().worlds?.[v.body])), span = Math.max(40, hi - lo);
    const land = new Uint8ClampedArray(PX * PX * 3), wet = new Float32Array(PX * PX), when = new Float32Array(PX * PX), high = new Float32Array(PX * PX).fill(NOT), part = new Float32Array(PX * PX);
    const hill = smooth(v.h, n);
    let most = 1;
    for (let y = 0; y < PX; y++) for (let x = 0; x < PX; x++) {
      const o = y * PX + x, gx = ((x + 0.5) / PX) * n - 0.5, gy = (1 - (y + 0.5) / PX) * n - 0.5, i = Math.floor(gx), j = Math.floor(gy);
      let hs = 0, hw = 0, sure = 0, ww = 0, t = 0;
      for (let k = 0; k < 4; k++) {
        const a = i + (k & 1), b = j + (k >> 1), w = (k & 1 ? gx - i : 1 - gx + i) * (k >> 1 ? gy - j : 1 - gy + j), q = Math.min(n - 1, Math.max(0, b)) * n + Math.min(n - 1, Math.max(0, a));
        if (hill[q] != null) { hs += w * hill[q]; hw += w; }
        if (v.known[q] === "m" || v.known[q] === "w" || v.known[q] === "l") sure += w;
        if (v.wet[q] >= 0) { ww += w; t += w * v.wet[q]; }
      }
      wet[o] = ww + (soft(x / 7, y / 7) - 0.5) * 0.5 * (ww > 0.02 && ww < 0.98 ? 1 : 0); when[o] = ww ? t / ww + soft(x / 11, y / 11) * 3 : 0; part[o] = sure;
      if (wet[o] > 0.5) most = Math.max(most, when[o]);
      if (hw > 0.3) high[o] = hs / hw;
    }
    for (let y = 0; y < PX; y++) for (let x = 0; x < PX; x++) {
      const o = y * PX + x, h = high[o];
      let c = [7, 15, 26];
      if (h !== NOT) {
        const l = high[o - (x ? 1 : 0)], u = high[y ? o - PX : o], slope = ((h - (l === NOT ? h : l)) + (h - (u === NOT ? h : u))) * (60 / span), shade = Math.max(0.55, Math.min(1.45, 1 + slope));
        c = heatColour(0.15 + 0.8 * ((h - lo) / span), soil).map((q) => q * shade * (0.9 + 0.2 * soft(x / 4, y / 4)));
        // Worked out between the lines: paler, with a fine hatch.
        if (part[o] < 0.5) { const k = (x + y) % 9 < 1 ? 0.5 : 0.72; c = c.map((q, m) => q * k + [20, 34, 50][m] * (1 - k)); }
      } else if (x % 14 === 0 || y % 14 === 0) c = [15, 31, 47];
      land.set(c, o * 3);
    }
    base = { land, wet, when, high, most };
  }
  /** `t`: how far the water has come, 0 to 1; `old`: what was wet before stays. */
  function paint(t, old) {
    const img = g.createImageData(PX, PX), d = img.data, far = t * (base.most + 4);
    for (let o = 0; o < PX * PX; o++) {
      let [r, gr, b] = [base.land[o * 3], base.land[o * 3 + 1], base.land[o * 3 + 2]];
      const w = base.wet[o];
      if (w > 0.5 && (base.when[o] <= far || old?.[o] > 0.5)) {
        const deep = Math.min(1, (w - 0.5) * 2), x = o % PX, y = (o / PX) | 0, s = soft(x / 9, y / 4), q = old?.[o] > 0.5 ? 9 : far - base.when[o];
        r = 24 + 40 * (1 - deep) + 12 * s; gr = 92 + 62 * (1 - deep) + 18 * s; b = 158 + 30 * (1 - deep) + 20 * s;
        // Foam where the water arrives, and a light edge along the shore.
        const foam = t < 1 && q < 2.2 ? 1 - q / 2.2 : deep < 0.25 ? 0.35 : 0;
        r += (225 - r) * foam; gr += (246 - gr) * foam; b += (255 - b) * foam;
      }
      d[o * 4] = r; d[o * 4 + 1] = gr; d[o * 4 + 2] = b; d[o * 4 + 3] = 255;
    }
    g.putImageData(img, 0, 0);
  }
  let look = "";
  function picture() {
    const water = v.wet.map((w) => (w >= 0 ? 1 : 0)).join(""), next = `${v.body}|${v.lat}|${v.size}|${v.known}|${v.h.join()}|${water}`;
    if (next === look) return;
    const same = had?.key === `${v.body}|${v.lat}|${v.size}`, old = same ? base?.wet : null, more = !!same && v.wet.some((w, i) => w >= 0 && had.water[i] === "0");
    look = next; had = { key: `${v.body}|${v.lat}|${v.size}`, water };
    prepare(); cancelAnimationFrame(raf);
    view.dataset.filling = more ? "1" : "";
    if (!more) { paint(1); return; }
    // The water runs out from where it was marked; only then is this drawn again and again.
    const t0 = performance.now(), ms = Math.min(FILL_MS, 900 + base.most * 45);
    const tick = (now) => { const t = Math.min(1, (now - t0) / ms); paint(t < 1 ? 1 - (1 - t) ** 1.6 : 1, old); if (t < 1) raf = requestAnimationFrame(tick); else view.dataset.filling = ""; };
    raf = requestAnimationFrame(tick);
  }
  function marks() {
    let s = "", last = null;
    const label = (x, y, t, cls) => `<g class="${cls}" transform="translate(${x.toFixed(1)} ${y.toFixed(1)})"><circle r="17"/><text y="6.5">${t}</text></g>`;
    for (const p of v.stops) { const [x, y] = at(p); if (last && !p.gap) s += `<path class="sv-line${p.done ? " done" : ""}" d="M${last[0]} ${last[1]}L${x} ${y}"/>`; if (!p.gap) last = [x, y]; }
    for (const q of v.gaps) if (q.way.length) s += `<path class="sv-maybe" d="M${q.way.map(([x, y]) => at({ x, y }).map((m) => m.toFixed(1)).join(" ")).join("L")}"/>`;
    v.stops.forEach((p, i) => { const [x, y] = at(p); s += p.done ? `<circle class="sv-did" cx="${x}" cy="${y}" r="6"/>` : label(x, y, p.gap ? "?" : i + 1, `sv-stop${p.now ? " now" : ""}`); });
    v.low.forEach((p, i) => { const [x, y] = at(p); s += label(x, y, i + 1, "sv-low"); });
    offers().forEach((p, i) => { const [x, y] = at(p); s += label(x, p.meet ? Math.max(20, y - 36) : y, "ABCD"[i], "sv-gap"); });
    for (const p of v.water) { const [x, y] = at(p); s += `<path class="sv-drop" transform="translate(${x.toFixed(1)} ${y.toFixed(1)})" d="M0-17C8-6 12 0 12 6A12 12 0 0 1-12 6C-12 0-8-6 0-17Z"/>`; }
    const html = `${s}<g id="sv-you"></g>`;
    if (svg.dataset.had !== html) { svg.dataset.had = html; svg.innerHTML = html; }
    you();
  }
  /** The same as Plan::flat in areas.rs. */
  function flat({ lat, lon }) {
    const r = ctx.state().spins?.[v.body]?.r_m ?? ctx.radius(v.body), d = lon - v.lon, a0 = v.lat;
    const c = Math.acos(Math.max(-1, Math.min(1, Math.sin(a0) * Math.sin(lat) + Math.cos(a0) * Math.cos(lat) * Math.cos(d)))), k = c < 1e-9 ? r : (r * c) / Math.sin(c);
    return { x: k * Math.cos(lat) * Math.sin(d), y: k * (Math.cos(a0) * Math.sin(lat) - Math.sin(a0) * Math.cos(lat) * Math.cos(d)) };
  }
  function you() {
    if (!v?.active || v.lost || view.hidden) return;
    const now = whereNow(ctx.state()), p = now?.frame === v.body ? flat(latLon(now.pos)) : null, el = svg.querySelector("#sv-you"), stop = v.stops.find((s) => s.now), to = $("sv-to");
    if (to) to.textContent = p && stop ? `${dist(Math.hypot(p.x - stop.x, p.y - stop.y))} away` : "";
    if (!el) return;
    if (!p) { el.innerHTML = ""; return; }
    let [x, y] = at(p); const out = x < 0 || y < 0 || x > 1000 || y > 1000;
    x = Math.max(14, Math.min(986, x)); y = Math.max(14, Math.min(986, y));
    const way = p && stop ? at(stop) : null;
    el.innerHTML = `${way ? `<path class="sv-way" d="M${x} ${y}L${way[0]} ${way[1]}"/>` : ""}<circle class="sv-me${out ? " out" : ""}" cx="${x}" cy="${y}" r="10"/><text x="${x}" y="${y > 60 ? y - 18 : y + 34}">${out ? "You are out there" : "You"}</text>`;
  }
  const spot = (e) => { const r = svg.getBoundingClientRect(), k = Math.min(r.width, r.height), x = (e.clientX - r.left - (r.width - k) / 2) / k, y = (e.clientY - r.top - (r.height - k) / 2) / k; return x < 0 || y < 0 || x > 1 || y > 1 ? null : { x: (x - 0.5) * v.size, y: (0.5 - y) * v.size, o: Math.min(PX - 1, Math.floor(y * PX)) * PX + Math.min(PX - 1, Math.floor(x * PX)) }; };
  svg.addEventListener("click", (e) => { const p = spot(e); if (p) act("water", { x: p.x, y: p.y }); });
  const tip = view.querySelector(".sv-tip");
  svg.addEventListener("pointermove", (e) => {
    const p = v?.active && base ? spot(e) : null;
    tip.textContent = !p ? "" : base.high[p.o] === NOT ? (base.wet[p.o] > 0.5 ? "Water" : "Nobody has been here") : `${base.wet[p.o] > 0.5 ? "Water, ground at" : "Ground at"} ${metres(base.high[p.o])}`;
  });
  svg.addEventListener("pointerleave", () => { tip.textContent = ""; });

  pane.addEventListener("submit", async (e) => {
    e.preventDefault();
    const f = new FormData(e.target), p = places().find((x) => x[0] === f.get("at"));
    if (!p) return;
    const r = await ctx.post("survey_start", { body: p[2], lat: p[3].lat, lon: p[3].lon, size: f.get("size") * 1000, lines: +f.get("lines") });
    if (r.ok) { around = null; drawn = ""; document.activeElement?.blur(); await load(); }
  });
  const far = () => { const f = $("sv-form"), out = $("sv-far"); if (!f || !out) return; const s = +f.size.value, n = +f.lines.value, all = s * n * 0.9 + s; out.textContent = `About ${Math.round(all)} km of flying, ${Math.max(1, Math.round((all * 1000) / 250 / 60))} minutes at 250 m/s. Lines ${(s / n).toFixed(1)} km apart. Ground you measured already is left out.`; };
  pane.addEventListener("input", (e) => { if (e.target.id === "sv-level") e.target.nextElementSibling.textContent = metres(+e.target.value); else far(); });
  pane.addEventListener("change", (e) => {
    if (e.target.id === "sv-level") { e.target.blur(); act("level", { h: +e.target.value }); }
    if (e.target.id === "sv-voice") act("voice", { on: e.target.checked });
  });
  pane.addEventListener("click", async (e) => {
    const b = e.target.closest("button[data-do]"), what = b?.dataset.do;
    if (!b) return;
    b.blur();
    if (what === "see") { ctx.toMap(v.body, v); return; }
    if (what === "end") { if (v.lost || v.same || (!v.wet_share && !v.stops.some((s) => s.done)) || (await ask("End this mission? The heights you measured stay, but water that isn't on the planet map yet is lost.", { ok: "End it", danger: true }))) { await ctx.post("survey_end"); await load(); far(); } return; }
    const n = (k) => (b.dataset[k] == null ? undefined : +b.dataset[k]);
    await act(what, { x: n("x"), y: n("y"), ...(what === "gap" ? { meet: b.dataset.meet === "true" } : {}), ...(what === "level" ? { h: null } : {}) });
  });
  const turned = () => { if (shown()) { load().then(far); } else show(); };
  new MutationObserver(turned).observe(pane, { attributes: true, attributeFilter: ["hidden"] });
  new MutationObserver(turned).observe($("ex-side"), { attributes: true, attributeFilter: ["hidden"] });
  turned();
  return {
    load: () => { if (shown()) load(); },
    /** A place clicked on the planet map. */
    from(body, { lat, lon }) { around = { body, lat, lon }; drawn = ""; if (shown()) load().then(far); },
    step() { if (v && !v.active && shown()) show(); else you(); },
  };
}
