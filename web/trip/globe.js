// Our own hologram globe for a planet or moon: a plain sphere with a latitude/longitude grid and the
// player's own bookmarks on it. No terrain, outposts or map data from anywhere: every marker is a
// position the player took with /showlocation. Drawn as SVG, drag to turn it.

import { KIND_LABEL, KIND_ICON, KIND_COLOR } from "../placekinds.js";
import { makeFog } from "./fog.js";
export { KIND_LABEL, KIND_ICON, KIND_COLOR };

// A /showlocation position this close to 0,0,0 is taken as measured from the centre of the
// planet or moon you're on (radius of the biggest bodies is under 1,000 km). Further out it is a
// star-system position, which can't be put on a turning globe without data we don't have.
const LOCAL_MAX = 2e7;

export function onGlobe(pos) {
  const r = Math.hypot(pos.x, pos.y, pos.z);
  return r > 1 && r < LOCAL_MAX;
}

export function latLon(pos) {
  const r = Math.hypot(pos.x, pos.y, pos.z);
  return { lat: Math.asin(pos.z / r), lon: Math.atan2(pos.y, pos.x), r };
}

export function fromLatLon({ lat, lon, r }) {
  return { x: r * Math.cos(lat) * Math.cos(lon), y: r * Math.cos(lat) * Math.sin(lon), z: r * Math.sin(lat) };
}

const deg = (a) => (a * 180) / Math.PI;
const rad = (a) => (a * Math.PI) / 180;

export function fmtLatLon(p) {
  const { lat, lon } = latLon(p);
  return `${Math.abs(deg(lat)).toFixed(2)}°${lat >= 0 ? "N" : "S"} ${Math.abs(deg(lon)).toFixed(2)}°${lon >= 0 ? "E" : "W"}`;
}

/** How far apart two places are, in radians. */
export const apart = (a, b) => angleBetween(unit(a), unit(b));
const unit = (p) => [Math.cos(p.lat) * Math.cos(p.lon), Math.cos(p.lat) * Math.sin(p.lon), Math.sin(p.lat)];
const angleBetween = (A, B) => Math.acos(Math.max(-1, Math.min(1, A[0] * B[0] + A[1] * B[1] + A[2] * B[2])));

/** Along the ground from a to b (positions fixed on the planet), with the difference in height
 *  unless `flat`. */
export function groundM(a, b, flat = false) {
  const ra = Math.hypot(a.x, a.y, a.z), rb = Math.hypot(b.x, b.y, b.z);
  const u = Math.hypot(a.x / ra - b.x / rb, a.y / ra - b.y / rb, a.z / ra - b.z / rb);
  const g = (2 * Math.asin(Math.min(1, u / 2)) * (ra + rb)) / 2;
  return flat ? g : Math.hypot(g, rb - ra);
}

/** Compass direction from a to b ({lat, lon}), 0 = the planet's north. */
export function bearingDeg(a, b) {
  const y = Math.sin(b.lon - a.lon) * Math.cos(b.lat);
  const x = Math.cos(a.lat) * Math.sin(b.lat) - Math.sin(a.lat) * Math.cos(b.lat) * Math.cos(b.lon - a.lon);
  return (deg(Math.atan2(y, x)) + 360) % 360;
}

const icon = (p, col, move) => `<g transform="${move}" fill="none" stroke="${col}" stroke-linecap="round" stroke-linejoin="round"`;
const colour = (p) => KIND_COLOR[p.kind] || KIND_COLOR.other;
const drawing = (p) => KIND_ICON[p.kind] || KIND_ICON.other;

/** Names only where they don't run into another name (the waypoint's first, then nearest). */
export function placeLabels(marks, target, size) {
  const boxes = [];
  for (const m of [...marks].sort((a, b) => (b.p.id === target) - (a.p.id === target) || b.s.z - a.s.z)) {
    const w = 13 + 6.2 * (m.p.labelLen || 0), left = m.s.x + w + 4 > size - 4; // no room on the right: the name goes on the left
    const box = m.p.id === target ? [m.s.x - Math.max(17, w / 2), m.s.y - 13, m.s.x + Math.max(17, w / 2), m.s.y + 38] : left ? [m.s.x - w - 4, m.s.y - 13, m.s.x + 13, m.s.y + 13] : [m.s.x - 13, m.s.y - 13, m.s.x + w + 4, m.s.y + 13];
    m.left = left;
    m.showLabel = m.p.label && !boxes.some((o) => box[0] < o[2] && box[2] > o[0] && box[1] < o[3] && box[3] > o[1]);
    boxes.push(m.showLabel ? box : [m.s.x - 13, m.s.y - 13, m.s.x + 13, m.s.y + 13]);
  }
}

/** A spot on the map; `p.num` is its place in the trip. */
export function markSvg({ p, s, showLabel, left }, target) {
  const on = p.id === target;
  return `<g class="gl-mark${on ? " on" : ""}${p.near ? " near" : ""}" data-id="${p.id}" transform="translate(${s.x.toFixed(2)} ${s.y.toFixed(2)})" style="--k:${colour(p)}">
    <title>${p.title}</title>
    <circle r="14" class="gl-hit"/>
    <circle r="12.5" class="gl-disc"/>
    ${on ? '<circle r="17" class="gl-ring"/><circle r="11" class="gl-ring2"/><path class="gl-flag" d="M0 -12 V-34 l14 5 -14 5"/>' : ""}
    ${on ? `<text class="gl-label gl-wp" x="0" y="33" text-anchor="middle">◎ ${p.label || "Waypoint"}</text>` : showLabel ? `<text class="gl-label" x="${left ? -17 : 17}" y="4"${left ? ' text-anchor="end"' : ""}>${p.label}</text>` : ""}
    ${icon(p, colour(p), "translate(-9 -9) scale(.75)")} stroke-width="2">${drawing(p)}</g>
    ${p.num ? `<g class="mp-num${p.done ? " done" : ""}" transform="translate(-11 -11)"><circle r="7.5"/><text y="3.6" text-anchor="middle">${p.num}</text></g>` : ""}
  </g>`;
}

/** A spot outside the picture: small at the edge, on the side you'd go to reach it. */
export function rimSvg(p, x, y, note, on = false) {
  return `<g class="gl-rim${on ? " on" : ""}" transform="translate(${x.toFixed(1)} ${y.toFixed(1)})"><title>${p.title}: ${note}</title><circle r="${on ? 11 : 8}" style="stroke:${colour(p)}"/>${icon(p, colour(p), "translate(-5.4 -5.4) scale(.45)")} stroke-width="2.6">${drawing(p)}</g></g>`;
}

/** The point a part `t` (0-1) of the short way round the globe from a to b. */
export function between(a, b, t) {
  const A = unit(a), B = unit(b), w = angleBetween(A, B);
  if (w < 1e-6) return { ...a };
  const s1 = Math.sin((1 - t) * w) / Math.sin(w), s2 = Math.sin(t * w) / Math.sin(w);
  const [x, y, z] = A.map((v, i) => s1 * v + s2 * B[i]);
  return { lat: Math.asin(Math.max(-1, Math.min(1, z))), lon: Math.atan2(y, x), r: a.r + (b.r - a.r) * t };
}

/**
 * Which way to turn the globe to see the way from a to b from the side, so its arc shows. `side`
 * (1 or -1) keeps the side picked before; left out, it is the one nearer the equator (north stays up).
 */
export function viewOfWay(a, b, side) {
  const A = unit(a), B = unit(b), w = angleBetween(A, B);
  const m = A.map((v, i) => v + B[i]), ml = Math.hypot(...m);
  const s = [A[1] * B[2] - A[2] * B[1], A[2] * B[0] - A[0] * B[2], A[0] * B[1] - A[1] * B[0]], sl = Math.hypot(...s);
  if (ml < 1e-6 || sl < 1e-9) return null;
  side ??= s[2] * m[2] > 0 ? -1 : 1;
  const tilt = rad(35) * Math.min(1, w / rad(12)); // a short hop has hardly any arc to see
  const f = m.map((x, i) => (x * Math.cos(tilt)) / ml + (s[i] * side * Math.sin(tilt)) / sl);
  return { lat: Math.max(-1.45, Math.min(1.45, Math.asin(Math.max(-1, Math.min(1, f[2]))))), lon: Math.atan2(f[1], f[0]), r: a.r, side };
}

/** Makes a globe in `el`, `zoom` times bigger than whole (null: what fits). Call .draw({ points, you, target, via }) with points [{id, name, kind, pos}];
 *  `via` = the id of a spot to quantum to on the way to the target; `rim` = also show the spots on
 *  the far side, small, at the edge in their direction; `jump` = { from, to, p } ({lat, lon, r}, p 0-1):
 *  a quantum jump, drawn whole, with you on it at p; `lit` = the uncovered ground [lat, lon, size in
 *  radians], the rest stays dark (left out: nothing is covered). */
export function makeGlobe(el, { onPick, zoom = null } = {}) {
  const S = 360, C = S / 2, WHOLE = 150, MAX = 60;
  // R: the planet's radius in the picture; V: how much of it shows (a round window when zoomed in).
  let R = WHOLE, V = WHOLE, active = true;
  // Zoomed in, a side view would push the way out of the window: the picture slides so its middle stays centred.
  let panX = 0, panY = 0, turned = false;
  const id = `gl${Math.random().toString(36).slice(2, 8)}`;
  let rotLon = 0, rotLat = rad(20), last = null, view = null, nose = null, waiting = false, fog = null;

  // Orthographic projection, with the view turned to (rotLon, rotLat).
  // `h` is the distance from the centre (1 = the ground); above the ground it stays in sight a
  // little past the edge.
  function proj(lat, lon, h = 1) {
    const l = lon - rotLon;
    const x = Math.cos(lat) * Math.sin(l);
    const y = Math.cos(rotLat) * Math.sin(lat) - Math.sin(rotLat) * Math.cos(lat) * Math.cos(l);
    const z = Math.sin(rotLat) * Math.sin(lat) + Math.cos(rotLat) * Math.cos(lat) * Math.cos(l);
    return { x: C + R * h * x - panX, y: C - R * h * y - panY, front: z >= 0 || h * Math.hypot(x, y) > 1, z };
  }

  function path(pts) {
    let d = "", pen = false;
    for (const p of pts) {
      if (!p.front) { pen = false; continue; }
      d += `${pen ? "L" : "M"}${p.x.toFixed(2)} ${p.y.toFixed(2)}`;
      pen = true;
    }
    return d;
  }

  // How big to draw the planet: you and your waypoint fill the picture; following you without a
  // waypoint shows a quarter of it, so the ground moves; else the whole planet.
  function fitZoom(v) {
    const span = (a, b, part) => Math.max(1, Math.min(MAX, (0.72 * 160) / (WHOLE * Math.max(1e-4, Math.sin(Math.min(Math.PI / 2, angleBetween(unit(a), unit(b)) * part))))));
    if (v.fit?.length) { const c = { lat: rotLat, lon: rotLon }; return Math.min(...v.fit.map((p) => span(c, latLon(p), 1))); }
    if (v.jump) return span(v.jump.from, v.jump.to, 0.5);
    const t = v.you && v.points.find((p) => p.id === v.target);
    if (t) return span(latLon(v.you), latLon(t.pos), v.mid === false ? 1 : 0.5);
    return v.you && v.follow ? 4 : 1;
  }

  // Lines only for the part in sight, closer together the closer you look.
  function closeGrid() {
    const z = R / WHOLE, step = z < 2 ? 15 : z < 5 ? 10 : z < 12 ? 5 : z < 30 ? 2 : 1;
    const a = deg(Math.asin(Math.min(1, V / R))), la0 = deg(rotLat), lo0 = deg(rotLon);
    const top = Math.min(90, la0 + a), bot = Math.max(-90, la0 - a);
    const wide = Math.max(top, -bot) > 85 ? 180 : Math.min(180, a / Math.cos(rad(Math.max(Math.abs(top), Math.abs(bot)))) * 1.1);
    let d = "";
    const line = (at) => { const pts = []; for (let i = 0; i <= 24; i++) pts.push(at(i / 24)); d += path(pts); };
    for (let la = Math.ceil(bot / step) * step; la <= top; la += step) line((t) => proj(rad(la), rad(lo0 - wide + 2 * wide * t)));
    const lstep = Math.max(1, Math.abs(la0) > 60 ? step * 2 : step);
    for (let lo = Math.ceil((lo0 - wide) / lstep) * lstep; lo < lo0 + wide; lo += lstep) line((t) => proj(rad(bot + (top - bot) * t), rad(lo)));
    return d;
  }

  function grid() {
    if (R > WHOLE * 1.3) return closeGrid();
    let d = "";
    for (let la = -60; la <= 60; la += 30) {
      const pts = [];
      for (let lo = -180; lo <= 180; lo += 5) pts.push(proj(rad(la), rad(lo)));
      d += path(pts);
    }
    for (let lo = -180; lo < 180; lo += 30) {
      const pts = [];
      for (let la = -90; la <= 90; la += 5) pts.push(proj(rad(la), rad(lo)));
      d += path(pts);
    }
    return d;
  }

  // The short way round the globe between two spots, lifted off the ground in the middle: climb,
  // cruise, come down. The height is drawn much bigger than real (10 km on a 1,000 km planet would
  // be a pixel). Returns the ground track and the lifted path cut into its three parts.
  function arc(a, b, high = 1) {
    const w = angleBetween(unit(a), unit(b));
    if (w < 1e-6) return null;
    const lift = high * Math.min(0.17, 0.35 * w);
    const at = (t) => {
      const q = between(a, b, t), e = Math.min(1, Math.min(t, 1 - t) / 0.3), rise = e * e * (3 - 2 * e);
      return proj(q.lat, q.lon, 1 + lift * rise);
    };
    const pts = [], up = [];
    for (let i = 0; i <= 48; i++) {
      const q = between(a, b, i / 48);
      pts.push(proj(q.lat, q.lon));
      up.push(at(i / 48));
    }
    return { ground: path(pts), climb: path(up.slice(0, 16)), cruise: path(up.slice(15, 34)), descend: path(up.slice(33)), all: path(up), at,
      done: (t) => path([...up.slice(0, Math.floor(t * 48) + 1), at(t)]) };
  }

  // Which way the ship's nose points on the picture (degrees, 0 = up), for a compass heading here.
  function noseAngle(p, h) {
    const d = 0.002, a = rad(h), s = proj(p.lat, p.lon);
    const e = proj(p.lat + d * Math.cos(a), p.lon + (d * Math.sin(a)) / Math.max(0.05, Math.cos(p.lat)));
    return deg(Math.atan2(e.x - s.x, s.y - e.y));
  }

  function draw(v = view) {
    view = v;
    if (!v || !active) return;
    R = WHOLE * (zoom ?? fitZoom(v));
    V = R > WHOLE * 1.05 ? 160 : R;
    const t0 = v.points.find((p) => p.id === v.target), ends = turned || v.fit?.length || v.mid === false ? null : v.jump ? [v.jump.from, v.jump.to] : v.you && t0 ? [latLon(v.you), latLon(t0.pos)] : null;
    panX = panY = 0;
    if (ends) {
      const m = between(...ends, 0.5), s = proj(m.lat, m.lon), k = Math.max(0, Math.min(1, (R / WHOLE - 1) / 1.5));
      panX = (s.x - C) * k; panY = (s.y - C) * k;
    }
    const inSight = (s) => s.front && Math.hypot(s.x - C, s.y - C) <= V + 1;
    const pts = v.points.map((p) => ({ ...p, ll: latLon(p.pos) }));
    const you = v.you ? latLon(v.you) : null;
    const tgt = pts.find((p) => p.id === v.target);
    const via = v.via != null && v.via !== v.target ? pts.find((p) => p.id === v.via) : null;
    const trip = v.jump ? arc(v.jump.from, v.jump.to, 1.2) : null;
    const marks = pts
      .map((p) => ({ p, s: proj(p.ll.lat, p.ll.lon) }))
      .filter((m) => inSight(m.s))
      .sort((a, b) => a.s.z - b.s.z);
    // Spots out of the picture, round the back or past the edge when zoomed in: nearest first.
    const rim = !v.rim && V === R ? "" : pts.map((p) => ({ p, s: proj(p.ll.lat, p.ll.lon) })).filter((m) => !inSight(m.s))
      .sort((a, b) => (b.p.id === v.target) - (a.p.id === v.target) || b.s.z - a.s.z).slice(0, 10).map(({ p, s }) => {
        const dx = s.x - C, dy = s.y - C, d = Math.hypot(dx, dy) || 1;
        return rimSvg(p, C + (dx / d) * (V + 1), C + (dy / d) * (V + 1), s.front ? "further off" : "other side", p.id === v.target);
      }).join("");
    placeLabels(marks, v.target, S);
    const marksSvg = marks.map((m) => markSvg(m, v.target)).join("");
    // One line on the ground, from you to the waypoint (over the spot to quantum to): short steps, so they bend with the planet.
    const ground = (ps) => path(ps.flatMap((p, i, l) => {
      if (!i) return [proj(p.lat, p.lon)];
      const n = Math.max(1, Math.min(24, Math.ceil(angleBetween(unit(l[i - 1]), unit(p)) / 0.05)));
      return Array.from({ length: n }, (_, k) => { const q = between(l[i - 1], p, (k + 1) / n); return proj(q.lat, q.lon); });
    }));
    const next = !trip && you && tgt ? ground([you, ...(via ? [via.ll] : []), tgt.ll]) : "";
    let ys = you ? proj(you.lat, you.lon) : null, aim = you && nose != null ? noseAngle(you, nose) : null;
    if (trip) {
      // On the arc, pointing along it.
      const t = Math.max(0, Math.min(1, v.jump.p)), a = trip.at(Math.max(0, Math.min(t, 0.99))), b = trip.at(Math.max(0.01, Math.min(1, t + 0.01)));
      ys = trip.at(t);
      aim = deg(Math.atan2(b.x - a.x, a.y - b.y));
    }
    el.innerHTML = `<svg viewBox="0 0 ${S} ${S}" class="gl-svg" role="img" aria-label="Globe with your saved spots">
      <defs>
        <radialGradient id="gl-fill" cx="42%" cy="38%" r="70%"><stop offset="0" style="stop-color:rgba(var(--k3fe0ff, 63, 224, 255), .22)"/><stop offset=".7" style="stop-color:rgba(var(--k14466e, 20, 70, 110), .18)"/><stop offset="1" style="stop-color:rgba(var(--k3fe0ff, 63, 224, 255), .32)"/></radialGradient>
      <clipPath id="${id}"><circle cx="${C}" cy="${C}" r="${V}"/></clipPath></defs>
      <circle cx="${C}" cy="${C}" r="${V + 10}" fill="none" style="stroke:rgba(var(--k3fe0ff, 63, 224, 255), .12)" stroke-dasharray="2 6"/>
      <circle cx="${C}" cy="${C}" r="${V}" ${v.lit ? 'class="gl-dark"' : 'fill="url(#gl-fill)"'} style="stroke:rgba(var(--k3fe0ff, 63, 224, 255), .65)" stroke-width="1.5"/>
      <g${V === R ? "" : ` clip-path="url(#${id})"`}>
      <path d="${grid()}" fill="none" style="stroke:rgba(var(--k3fe0ff, 63, 224, 255), .22)" stroke-width="1"/>
      <path d="${path(Array.from({ length: 73 }, (_, i) => V === R ? proj(0, rad(i * 5 - 180)) : proj(0, rotLon + rad(i * 2.5 - 90))))}" fill="none" style="stroke:rgba(var(--k3fe0ff, 63, 224, 255), .45)" stroke-width="1.2"/>
      ${trip ? `<path d="${trip.all}" class="gl-way gl-jump"/><path d="${trip.done(Math.max(0, Math.min(1, v.jump.p)))}" class="gl-way gl-jump gl-done"/>` : ""}
      ${next ? `<path d="${next}" class="gl-way gl-next"/>` : ""}
      </g>
      ${rim}
      ${marksSvg}
      ${ys && inSight(ys) ? `<g class="gl-you" transform="translate(${ys.x.toFixed(2)} ${ys.y.toFixed(2)})"><title>You</title><circle r="${aim == null ? 9 : 13}" class="gl-pulse"/>${aim == null ? '<circle r="4.5" class="gl-dot"/>' : `<path class="gl-nose" d="M0 -12 L8.5 9 L0 4.5 L-8.5 9 Z" transform="rotate(${aim.toFixed(1)})"/>`}</g>` : ""}
    </svg>`;
    if (v.lit) (fog ??= makeFog(el, S)).paint(v.lit.map(piece).filter(Boolean), V);
    el.querySelectorAll(".gl-mark").forEach((g) => g.addEventListener("click", () => onPick?.(Number(g.dataset.id))));
  }

  /** A round piece of ground as it lies on the globe: flatter towards the edge. */
  function piece([lat, lon, size]) {
    const s = proj(lat, lon, Math.cos(size)), r = Math.min(R, R * Math.sin(size)), z = proj(lat, lon).z;
    return z > 0.02 ? { x: s.x, y: s.y, rx: r * z, ry: r, turn: Math.atan2(s.y + panY - C, s.x + panX - C) } : null;
  }

  // Several things can move in the same moment: draw them once.
  function soon() {
    if (waiting) return;
    waiting = true;
    queueMicrotask(() => { waiting = false; draw(); });
  }

  // The slide becomes part of the turn when you take over by hand.
  function takeOver() {
    if (turned) return;
    const x = panX / R, y = -panY / R, z = Math.sqrt(Math.max(0, 1 - x * x - y * y));
    const lat = Math.asin(Math.max(-1, Math.min(1, y * Math.cos(rotLat) + z * Math.sin(rotLat))));
    rotLon += Math.atan2(x, z * Math.cos(rotLat) - y * Math.sin(rotLat));
    rotLat = Math.max(-1.45, Math.min(1.45, lat));
    turned = true;
  }

  // Drag to turn (pointer events: HTML5 drag doesn't work in WebView2).
  el.addEventListener("pointerdown", (e) => { if (e.target.closest(".gl-mark")) return; last = [e.clientX, e.clientY]; el.setPointerCapture(e.pointerId); el.classList.add("dragging"); });
  el.addEventListener("pointermove", (e) => {
    if (!last) return;
    takeOver();
    const k = 0.006 * (WHOLE / R) * (S / (el.clientWidth || S));
    rotLon -= (e.clientX - last[0]) * k;
    rotLat = Math.max(-1.45, Math.min(1.45, rotLat + (e.clientY - last[1]) * k));
    last = [e.clientX, e.clientY];
    draw();
  });
  const stop = () => { last = null; el.classList.remove("dragging"); };
  el.addEventListener("pointerup", stop);
  el.addEventListener("pointercancel", stop);

  return {
    draw,
    setActive(on) { active = on; },
    /** Bigger (1), smaller (-1) or what fits (0). False: it was as small or big as it gets already. */
    zoom(by) {
      if ((by < 0 && R <= WHOLE * 1.001) || (by > 0 && R >= WHOLE * MAX * 0.999)) return false;
      zoom = by ? Math.max(1, Math.min(MAX, (R / WHOLE) * (by > 0 ? 1.6 : 1 / 1.6))) : null;
      draw();
      return true;
    },
    pxPerRad: () => R,
    /** The ship's heading in degrees (null: unknown, a plain dot). Only turns the triangle, so it can
     *  be called on every screen refresh. */
    setNose(h) {
      const had = nose != null;
      nose = h;
      if (had !== (h != null)) { soon(); return; }
      const t = el.querySelector(".gl-nose");
      if (t && h != null && view?.you && !view.jump) t.setAttribute("transform", `rotate(${noseAngle(latLon(view.you), h).toFixed(1)})`);
    },
    /** Turns the globe to see the way from a to b from the side, so the climb shows. */
    faceWay(a, b) {
      if (!a || !b) return this.face(a || b);
      turned = false;
      const f = viewOfWay(latLon(a), latLon(b));
      if (!f) return this.face(a);
      rotLat = f.lat; rotLon = f.lon;
      draw();
    },
    /** Turns the globe to `p` ({lat, lon}), unless it is being turned by hand. */
    turnTo(p) {
      if (last) return;
      turned = false;
      rotLat = Math.max(-1.45, Math.min(1.45, p.lat)); rotLon = p.lon;
      soon();
    },
    /** Moves you to `p` ({lat, lon, r}). */
    moveYou(p) { if (view) { view = { ...view, you: fromLatLon(p) }; soon(); } },
    /** How far along the quantum jump you are (0-1). */
    moveJump(p) { if (view?.jump) { view = { ...view, jump: { ...view.jump, p } }; soon(); } },
    /** Turns the globe so this spot faces you. */
    face(pos) { if (!pos) return; turned = true; const { lat, lon } = latLon(pos); rotLon = lon; rotLat = lat; draw(); },
  };
}
