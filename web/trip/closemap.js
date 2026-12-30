// The close-up map: flat, north up, you in the middle, with distance rings, your recent way and the
// spots around you. For the last kilometres, where the globe hardly moves. Same data as the globe:
// only positions the player took, no terrain. In space it is seen from above and moves on between
// fixes by itself (sky.js), with your line ahead and the times along it.
import { latLon, fromLatLon, groundM, bearingDeg, markSvg, rimSvg, placeLabels } from "./globe.js";
import { makeFog } from "./fog.js";
import { span } from "../when.js";

const S = 360, C = S / 2, R = 148;
const STEPS = [50, 100, 200, 500, 1e3, 2e3, 5e3, 1e4, 2e4, 5e4, 1e5, 2e5, 5e5, 1e6];
const FAR = [...STEPS, ...[1e6, 1e7, 1e8, 1e9, 1e10, 1e11].flatMap((m) => [2 * m, 5 * m, 10 * m])]; // in space
const TIMES = [5, 10, 30, 60, 120, 300, 600, 1800, 3600, 7200, 21600, 86400, 604800, 2592000, 31536000]; // seconds
const rad = (d) => (d * Math.PI) / 180;
const label = (m) => (m < 1000 ? `${Math.round(m)} m` : m < 1e6 ? `${+(m / 1000).toFixed(1)} km` : m < 1e9 ? `${Math.round(m / 1000).toLocaleString()} km` : `${+(m / 1e9).toFixed(1)} Gm`);

/** Your line ahead with the times along it, and the circle you're in once that's no longer sure. `k`: map units per
 *  metre; `far`: how far to draw it. */
export function courseSvg(sky, me, k, far, from = 0) {
  const circle = sky.radius * k > 6 ? `<circle cx="${me.x.toFixed(1)}" cy="${me.y.toFixed(1)}" r="${Math.min(sky.radius * k, 5e4).toFixed(1)}" class="cm-maybe"><title>You're somewhere in here</title></circle>` : "";
  if (!sky.way) return circle;
  const x = sky.way.x, y = -sky.way.y, flat = Math.hypot(x, y);
  if (flat < 0.02) return circle; // straight up or down
  const X = x / flat, Y = y / flat, at = (d) => `${(me.x + X * d).toFixed(1)} ${(me.y + Y * d).toFixed(1)}`;
  const pps = sky.speed * flat * k, step = TIMES.find((s) => s * pps >= 42);
  let ticks = "";
  if (sky.speed > 5 && step) for (let i = 1; i <= 12 && i * step * pps < far; i++) {
    const d = i * step * pps;
    if (d < from) continue;
    const tx = me.x + X * d, ty = me.y + Y * d;
    ticks += `<path d="M${(tx - Y * 5).toFixed(1)} ${(ty + X * 5).toFixed(1)}L${(tx + Y * 5).toFixed(1)} ${(ty - X * 5).toFixed(1)}" class="cm-tick"/><text class="cm-when" x="${(tx + Math.abs(Y) * 9).toFixed(1)}" y="${(ty + (Math.abs(Y) > 0.5 ? 3.5 : -9)).toFixed(1)}" text-anchor="${Math.abs(Y) > 0.5 ? "start" : "middle"}">${span(i * step)}</text>`;
  }
  return `${circle}<path d="M${at(0)}L${at(far)}" class="cm-course${sky.rough ? " rough" : ""}"><title>Where you're heading (estimate)</title></path>${ticks}`;
}

export function makeClose(el, { onPick } = {}) {
  let view = null, range = null, picked = null, nose = null, active = true, centre = null, cam = null, raf = 0, fog = null;

  /** Metres right and up of the map's middle; `turn` puts a bearing in the game's own numbers. */
  function flat(p, from = centre) {
    // In space: from above, the star system's own axes; `z` is how much higher.
    if (view.space) { const x = p.x - from.x, y = p.y - from.y; return { x, y, d: Math.hypot(x, y), z: p.z - from.z }; }
    const d = groundM(from, p, true), b = rad((view.turn ?? ((x) => x))(bearingDeg(latLon(from), latLon(p))));
    return { x: d * Math.sin(b), y: d * Math.cos(b), d };
  }
  const px = (q) => ({ x: C + (q.x * R) / range, y: C - (q.y * R) / range, d: q.d });

  function fitRange(v, near) {
    if (picked) return picked;
    const need = Math.max(40, near * 1.2);
    // Keeps the scale while it still fits, so it doesn't flip back and forth.
    if (range && need <= range && need > range * 0.28) return range;
    const steps = v.space ? FAR : STEPS;
    return steps.find((s) => s >= need) ?? steps.at(-1);
  }

  function draw(v = view) {
    if (v?.space !== view?.space) range = picked = cam = null;
    view = v;
    if (!v || !active) return;
    const points = v.goal ? [...v.points, v.goal] : v.points, tgt = points.find((p) => p.id === v.target);
    const sky = v.fit?.length ? null : v.sky?.() ?? null;
    centre = cam ? { ...cam, z: v.you?.z ?? cam.z } : v.fit?.length ? middle(v.fit, v.space) : v.you ?? tgt?.pos ?? v.points.at(-1)?.pos ?? null;
    if (!centre) { el.innerHTML = `<p class="mp-none">${v.space ? "No position in space yet." : "No position on this planet yet."} Type /showlocation in the game.</p>`; return; }
    const all = points.map((p) => ({ p, q: flat(p.pos) }));
    const others = all.map((m) => m.q.d).filter((d) => d > 1 && (v.space || d < 20000)).sort((a, b) => a - b);
    const near = v.fit?.length ? Math.max(...v.fit.map((p) => flat(p).d))
      : tgt && v.you ? all.find((m) => m.p === tgt).q.d
      : sky ? Math.max(5000, sky.speed * 120) : others[2] ?? others.at(-1) ?? 1500;
    range = fitRange(v, near);
    const ring = FAR.find((s) => s >= range / 5 - 1e-6) ?? range / 5, rings = Math.floor(range / ring + 1e-6);
    let grid = "", dists = "", net = "";
    // Moved by hand, everything has to move together: the rings stay around you (or the
    // waypoint) and a square net lies fixed in space, so it's clear the view moves and no marker does.
    const around = !cam ? centre : ringsAt(v, tgt, all), hub = cam ? px(flat(around)) : { x: C, y: C };
    const off = Math.hypot(hub.x - C, hub.y - C), gap = (R * ring) / range, last = Math.floor((off + R) / gap + 1e-6);
    for (let i = Math.max(1, Math.ceil((off - R) / gap)); i <= last && off < 40 * R; i++) {
      const r = gap * i, x = hub.x + r * 0.707, y = hub.y + r * 0.707, inside = Math.hypot(x - C, y - C) < R;
      grid += `<circle cx="${hub.x.toFixed(1)}" cy="${hub.y.toFixed(1)}" r="${r.toFixed(1)}" class="cm-ring${!cam && r > R - 1 ? " out" : ""}"/>`;
      if (cam ? inside && (last < 5 || i % 2 === 0) : i === rings || rings - i === 2 || (rings === 4 && i === 1)) dists += `<text class="cm-dist" x="${(x - 3).toFixed(1)}" y="${(y + 4).toFixed(1)}" text-anchor="end">${label(ring * i)}</text>`;
    }
    if (cam) net = squares(ring);
    // Higher or lower than the middle, when that matters at this scale.
    const height = (q) => (v.space && Math.abs(q.z) > range / 50 ? ` ${q.z > 0 ? "▲" : "▼"}${label(Math.abs(q.z))}` : "");
    if (v.space) for (const m of all) { const h = height(m.q); if (h) m.p = { ...m.p, label: m.p.label + h, labelLen: m.p.labelLen + h.length, title: m.p.title + h }; }
    const line = (ps) => ps.map((p, i) => { const s = px(flat(p)); return `${i ? "L" : "M"}${s.x.toFixed(1)} ${s.y.toFixed(1)}`; }).join("");
    const marks = all.map(({ p, q }) => ({ p, s: { ...px(q), z: -q.d } })).filter((m) => m.s.d <= range * 1.02);
    placeLabels(marks, v.target, S);
    const outside = all.filter((m) => m.q.d > range * 1.02).sort((a, b) => (b.p.id === v.target) - (a.p.id === v.target) || a.q.d - b.q.d).slice(0, 8);
    const rim = outside.map(({ p, q }) => rimSvg(p, C + (q.x / q.d) * R, C - (q.y / q.d) * R, label(q.d) + height(q), p.id === v.target)).join("");
    const path = v.path ?? [];
    const bodies = (v.bodies ?? []).map((b) => ({ ...px(flat(b.pos)), r: Math.max(6, ((b.r || 0) * R) / range), name: esc(b.name), spots: b.spots ?? 0 })).filter((b) => b.d - b.r * (range / R) < range)
      .map((b) => `<g class="cm-planet" data-body="${b.name}"><title>${b.name}: ${b.spots} spot${b.spots === 1 ? "" : "s"}. Click to open it</title><circle cx="${b.x.toFixed(1)}" cy="${b.y.toFixed(1)}" r="${Math.max(16, Math.min(b.r, 1e5)).toFixed(1)}" class="gl-hit"/><circle cx="${b.x.toFixed(1)}" cy="${b.y.toFixed(1)}" r="${Math.min(b.r, 1e5).toFixed(1)}" class="cm-body"/><text class="gl-label" x="${b.x.toFixed(1)}" y="${(b.y + (b.r < 60 ? b.r + 13 : 4)).toFixed(1)}" text-anchor="middle">${b.name}${b.spots ? ` · ${b.spots}` : ""}</text></g>`).join("");
    const me = v.you && !v.fit ? px(flat(v.you)) : null;
    el.innerHTML = `<svg viewBox="0 0 ${S} ${S}" class="gl-svg cm-svg" role="img" aria-label="${v.space ? "Map of space from above" : "Close-up map, north up"}, ${label(range)} around ${v.you && !v.fit ? "you" : "the spots"}">
      <defs><clipPath id="${id}"><circle cx="${C}" cy="${C}" r="${R}"/></clipPath></defs>
      <circle cx="${C}" cy="${C}" r="${R}" class="cm-back${v.lit ? " gl-dark" : ""}"/>
      ${cam ? "" : `<path d="M${C} ${C - R}V${C + R}M${C - R} ${C}H${C + R}" class="cm-cross"/>`}
      <g clip-path="url(#${id})">${net ? `<g class="cm-world"><path d="${net}" class="cm-net"/></g>` : ""}${grid}</g>${dists}
      ${v.space ? "" : [["N", 0, -1], ["E", 1, 0], ["S", 0, 1], ["W", -1, 0]].map(([t, x, y]) => `<text class="cm-side${t === "N" ? " n" : ""}" x="${C + x * (R + 13)}" y="${C + y * (R + 13) + 4}" text-anchor="middle">${t}</text>`).join("")}
      <g clip-path="url(#${id})"><g class="cm-world">
        ${bodies}
        ${v.legs?.length > 1 ? `<path d="${line(v.legs)}" class="mp-leg"/>` : ""}
        ${path.length > 1 ? `<path d="${line(path)}" class="mp-path"/>` : ""}
        ${path.map((p) => { const s = px(flat(p)); return `<circle cx="${s.x.toFixed(1)}" cy="${s.y.toFixed(1)}" r="2.6" class="mp-dot"/>`; }).join("")}
        ${v.crumbs?.length ? `<path d="${line(v.you ? [...v.crumbs, v.you] : v.crumbs)}" class="mp-guess"/>` : ""}
        ${tgt && v.you ? `<path d="${line([v.you, tgt.pos])}" class="gl-way"/>` : ""}
      </g>${me && sky ? `<g class="cm-me">${courseSvg(sky, me, R / range, 3 * R)}</g>` : ""}</g>
      <g class="cm-world">${marks.sort((a, b) => a.s.z - b.s.z).map((m) => markSvg(m, v.target)).join("")}</g>
      ${rim}
      ${me && Math.hypot(me.x - C, me.y - C) <= R ? `<g class="cm-me"><g class="gl-you" transform="translate(${me.x.toFixed(1)} ${me.y.toFixed(1)})"><title>You</title><circle r="${face(sky) == null ? 9 : 13}" class="gl-pulse"/>${face(sky) == null ? '<circle r="4.5" class="gl-dot"/>' : `<path class="gl-nose" d="M0 -12 L8.5 9 L0 4.5 L-8.5 9 Z" transform="rotate(${face(sky).toFixed(1)})"/>`}</g></g>` : ""}
    </svg>`;
    if (v.lit) (fog ??= makeFog(el, S)).paint(ground(v.lit), R);
    if (sky?.speed > 0 && !raf) raf = requestAnimationFrame(go);
  }

  /** The uncovered ground around the middle of a planet's map. */
  function ground(lit) {
    const r = Math.hypot(centre.x, centre.y, centre.z), k = R / range;
    return lit.map(([lat, lon, size]) => { const q = flat(fromLatLon({ lat, lon, r })), s = px(q), w = size * r * k; return { x: s.x, y: s.y, rx: w, ry: w }; });
  }
  /** What the rings go round once the map was moved: you, else the waypoint, else the spot nearest the middle. */
  function ringsAt(v, tgt, all) {
    const inside = (p) => p && flat(p).d < range;
    return inside(v.you) ? v.you : inside(tgt?.pos) ? tgt.pos : [...all].sort((a, b) => a.q.d - b.q.d)[0]?.p.pos ?? v.you ?? centre;
  }

  /** A net of squares `side` metres wide that lies still in space. */
  function squares(side) {
    const w = (side * R) / range, x0 = C - ((((centre.x % side) + side) % side) * R) / range, y0 = C + ((((centre.y % side) + side) % side) * R) / range, n = Math.ceil(R / w) + 1;
    let d = "";
    for (let i = -n; i <= n; i++) d += `M${(x0 + i * w).toFixed(1)} ${C - 2 * R}V${C + 2 * R}M${C - 2 * R} ${(y0 + i * w).toFixed(1)}H${C + 2 * R}`;
    return d;
  }

  /** Which way you point on the map: in space the way you fly. */
  const face = (sky) => (view.space ? (sky?.way ? (Math.atan2(sky.way.x, sky.way.y) * 180) / Math.PI : null) : nose);

  /** You move on every screen refresh; the rest is drawn anew a few times a second. */
  let shown = null;
  function go() {
    raf = 0;
    const sky = active && view?.sky && !view.fit && el.isConnected ? view.sky() : null;
    if (!sky) return;
    if (!shown || Math.hypot(sky.pos.x - shown.x, sky.pos.y - shown.y) * (R / range) > 0.2 || el.firstChild !== shown.svg) {
      api.moveYou(sky.pos);
      shown = { ...sky.pos, svg: el.firstChild };
    }
    if (sky.speed > 0) raf = requestAnimationFrame(go);
  }

  const id = `cm${Math.random().toString(36).slice(2, 8)}`;
  const api = {
    draw,
    setActive(on) { if (on !== active) { active = on; if (on) draw(); } },
    /** The ship's heading in the game's own numbers (null: a plain dot). */
    setNose(h) {
      const had = nose != null;
      nose = h;
      if (had !== (h != null)) return draw();
      if (h != null) el.querySelector(".gl-nose")?.setAttribute("transform", `rotate(${h.toFixed(1)})`);
    },
    /** Between two draws only the world slides under you. */
    moveYou(p) {
      if (!active || !centre || !range || view?.fit) return;
      const k = R / range, s = cam ? flat(p, view.you) : flat(p);
      if (cam) { el.querySelectorAll(".cm-me").forEach((g) => g.setAttribute("transform", `translate(${(s.x * k).toFixed(2)} ${(-s.y * k).toFixed(2)})`)); return; }
      if (view.lit) fog?.shift(-s.x * k, s.y * k);
      el.querySelectorAll(".cm-world").forEach((g) => g.setAttribute("transform", `translate(${(-s.x * k).toFixed(2)} ${(s.y * k).toFixed(2)})`));
    },
    /** Closer (1), further (-1) or fitting by itself again (0). */
    zoom(by) {
      if (!by) picked = cam = null;
      else {
        const steps = view?.space ? FAR : STEPS, i = steps.findIndex((s) => s >= (range ?? 2000));
        picked = steps[Math.max(0, Math.min(steps.length - 1, i - by))];
      }
      draw();
    },
    /** The mouse wheel: `times` as far out; `at`: the pointer, that place stays where it is. */
    zoomTo(times, at) {
      if (!range || !centre) return;
      const to = Math.max(50, Math.min(view.space ? 1e12 : 1e6, range * times)), p = cam && at && spot(at);
      if (p) cam = { ...centre, x: p.x + ((centre.x - p.x) * to) / range, y: p.y + ((centre.y - p.y) * to) / range };
      picked = to;
      draw();
    },
    /** Drags the map of space by so many screen pixels; it follows you again after follow() or zoom(0). */
    pan(dx, dy) {
      if (!view?.space || !centre || !range) return false;
      const m = (range / R) * scale();
      cam = { ...centre, x: centre.x - dx * m, y: centre.y + dy * m };
      draw();
      return true;
    },
    /** The planet that fills much of the map around this place, or "". */
    planetAt(e) {
      if (!view?.space || !range || !centre) return "";
      const p = e ? spot(e) : centre;
      return (view.bodies ?? []).find((b) => { const r = b.r || 3e5; return r > range * 0.3 && Math.hypot(b.pos.x - p.x, b.pos.y - p.y) < r * 1.5; })?.name ?? "";
    },
    range: () => range,
    follow() { if (cam) { cam = null; draw(); } },
    pxPerRad: () => (centre && range ? (R / range) * Math.hypot(centre.x, centre.y, centre.z) : R),
  };
  /** Map units per screen pixel, and the place in space under a pointer { clientX, clientY }. */
  const box = () => el.firstElementChild.getBoundingClientRect(), scale = () => S / (Math.min(box().width, box().height) || S);
  function spot(e) {
    const b = box(), k = (range / R) * scale();
    return { x: centre.x + (e.clientX - b.left - b.width / 2) * k, y: centre.y - (e.clientY - b.top - b.height / 2) * k };
  }
  return api;
}

const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

function middle(ps, space) {
  const s = ps.reduce((a, p) => ({ x: a.x + p.x, y: a.y + p.y, z: a.z + p.z }), { x: 0, y: 0, z: 0 });
  if (space) return { x: s.x / ps.length, y: s.y / ps.length, z: s.z / ps.length };
  const r = Math.hypot(ps[0].x, ps[0].y, ps[0].z), l = Math.hypot(s.x, s.y, s.z) || 1;
  return { x: (s.x / l) * r, y: (s.y / l) * r, z: (s.z / l) * r };
}
