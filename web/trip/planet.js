// The planet map of the Exploration page: the planet stands in front of the same stars as on the space map
// (chart.js). Drag turns it, the wheel goes down to the ground or back out to the star system. The
// surface is our own drawing (sphere.js): dark with a net where you haven't been, coloured by the heights
// you measured, with the water you marked (ground.js) and pins with your pictures of a place (pins.js).
import { latLon, fromLatLon, groundM, apart, between, markSvg, rimSvg, fmtLatLon } from "./globe.js";
import { globeArt, stationArt, rockStationArt } from "./artwork.js";
import { makeFog, makeNews } from "./fog.js";
import { paintSphere, canPaint, sideOf, keepSide } from "./sphere.js";
import { layoutSvg, spanOf } from "./blocks.js";
import { ringSvg } from "./people.js";
import { guessAt, guessFor, rightedPicture } from "./guess.js";
import { makeJumpPanel, m as heightWords, least as leastWords } from "./jumpheight.js";
import { step as goOn, WORLDS, worldOf, drawGround, groundAt, isWater, isLand, withDry } from "./ground.js";
import { makeHeights, namedHills, roundHeights, heatRange, heightGrid, drawnGrid, paintHeat, heatRamp, scaleOf, soilOf, heatBar, heightLines, caveDabs, metres as height } from "./heights.js";
import { makePainter } from "./painter.js";
import { makeRelief } from "./relief.js";
import { makePins } from "./pins.js";
import { makeCavern } from "./cavern.js";
import { overFlight, esc, n1, far, ease, ramp, ENTER, LEAVE, paintStars, linePath, namer, makePanel, WHEEL, makeWheel } from "./chartkit.js";
import { KIND_COLOR, KIND_LABEL } from "../placekinds.js";

const WHOLE = 0.42; // the planet's radius over the map's shorter side, all of it in view
const NEAREST = 200; // metres, half the map's height at the closest; more where the heights lie far apart
const LOOKS = ["soil", "heat", "lines", "simple"]; // painter.js names them
const SOME = 3e5; // a planet's radius until the app knows it
const TOP = 1.5; // never quite over a pole
const STEPS = [30, 15, 10, 5, 2, 1, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005, 0.002, 0.001];
const rad = (d) => (d * Math.PI) / 180, deg = (r) => (r * 180) / Math.PI;
const wrap = (a) => a - 2 * Math.PI * Math.round(a / (2 * Math.PI));
const STEEP = 1.02, FLAT = 0, SIDE = 1.25; // how far the ground leans back: at first, at least, at most
const upright = (a) => Math.max(-TOP, Math.min(TOP, a));

/** `onLeave({ name, R })`: zoomed out of the planet; `onPaint(dabs | "undo" | "clear")`. */
export function makePlanet(el, { onPick, onKind, onLeave, onPaint, onSay, onPin, onCorner, onMove, onBeach, onPicture } = {}) {
  el.innerHTML = `<canvas class="ch-stars"></canvas><canvas class="ch-field"></canvas><div class="ch-map"></div><div class="pp"></div><div class="pt"></div><aside class="ch-info" hidden></aside><div class="jh" hidden></div>${WHEEL}<footer class="ch-bar"><span>Pointer <b data-at="pointer">–</b></span><span>You <b data-at="you">–</b></span><span>One square <b data-at="square">–</b></span><span class="ch-heat" hidden><span data-at="over">Height</span> <b data-at="low"></b><i></i><b data-at="high"></b></span><span hidden>Mountains drawn <b data-at="tall"></b> higher</span></footer>`;
  const map = el.querySelector(".ch-map"), stars = el.querySelector(".ch-stars"), field = el.querySelector(".ch-field"), id = `pl${Math.random().toString(36).slice(2, 8)}`;
  const pictures = makePins(el.querySelector(".pp")), jumpPanel = makeJumpPanel(el.querySelector(".jh"));
  const put = (k, t) => { const b = el.querySelector(`[data-at="${k}"]`); if (b.textContent !== t) b.textContent = t; };
  /** Canvas pixels per map pixel for what is only soft or lies under the paint. */
  const soft = () => Math.min(1, 900 / W);
  /** How far down the map the paint reaches: a mountain can stand up from below its edge. */
  const below = () => Math.round(H * 1.5);
  let above = 0; // and how far over its top: behind a mountain the ground lies lower, so you see further
  const D = () => Math.min(1.5, devicePixelRatio || 1);
  const shade = document.createElement("div"), ground = document.createElement("canvas"), dark = document.createElement("canvas"), warm = document.createElement("canvas"); // what's uncovered and what's painted, as the planet lies now
  const panes = makePanel(el.querySelector(".ch-info"), { onPick, onKind, onPicture, onSolid: (i) => hole(i), onClose: () => { pin = drop = null; draw(); }, onHere: keepDrop, onWater: async () => { const at = drop; if (at && await onBeach?.(at.lat, at.lon) && drop === at) { drop = null; draw(); } } });
  let W = 0, H = 0, active = false, view = null, name = null, metres = SOME;
  // Where you look: the place in the middle, the radius in pixels, how far the planet is off the middle.
  let lat = 0.35, lon = 0, R = 0, off = { x: 0, y: 0 }, sx = 1, sy = 1;
  let hand = false, home = null, how = null, flight = 0, going = 0; // hand: you chose the view; how: arriving from the space map
  let range = null; // the heights the colours go over: { low, high }
  let tail = false; // the map stays on you as you move, until you look around
  let stand1 = null, drop = null; // a place on the ground you clicked: { lat, lon }
  let pin = null, over = null, seen = [], rims = [], nose = null, fog = null, painted = { dabs: [] };
  let known = null, hills = null, caves = [], relief = localStorage.getItem("scdash.map.view"); // the ground's heights and the caves
  // Each cave with the name of the spot there, the nearest to the middle of the map first.
  const holes = () => (known?.caves ?? []).filter((c) => c.ways.some((w) => w.length > 1)).map((c, i) => {
    const [a, o] = c.ways[0][0], at = { lat: a, lon: o }, spot = view.points.filter((p) => p.kind === "cave").map((p) => ({ p, d: apart(latLon(p.pos), at) * metres })).sort((x, y) => x.d - y.d)[0];
    return { ...c, at, label: spot?.d < 1000 ? spot.p.full : `Cave ${i + 1}`, id: spot?.d < 1000 ? spot.p.id : null };
  });
  if (!LOOKS.includes(relief)) relief = LOOKS[0];
  // The drawing of the ball that stands on the map, and what it was made for. While the view moves it is drawn
  // with fewer points if the graphics card can't keep up (`fine`), and sharp again once it rests.
  const kept = { now: "", view: "", at: 0, peaks: [], steps: [] }, news = makeNews(), numbers = new WeakMap();
  let count = 0, fine = 1, resting = 0, clearing = 0;
  const numberOf = (o) => (o ? numbers.get(o) ?? (numbers.set(o, ++count), count) : 0);
  const cavern = makeCavern(el, { onClose: () => draw(), state: () => ({ name, radius: metres, caves: holes() }) });
  /** The cave of a spot, or the one nearest to the middle of the map. */
  function hole(id) {
    const all = holes(), d = (c) => (id != null ? c.id !== id : apart(c.at, { lat, lon })), i = all.indexOf([...all].sort((a, b) => d(a) - d(b))[0]);
    if (i >= 0 && !cavern.open(i)) onSay?.("Your graphics card can't show the 3D view.");
  }
  // Mountains that stand up. Up close you look at them from the side: the ball's middle lies below the
  // map, so the ground in the middle of the map leans back. `lean`: how far that has come, 0 to 1.
  const relief3 = makeRelief(() => draw());
  let solid = localStorage.getItem("scdash.map.solid") !== "0", lean = 0, leaning = 0;
  const upright3 = () => solid && relief !== "simple" && !!hills && !painter.on();
  const tilt = (R1 = R) => steep * lean * ramp(0.7, 3, R1 / least());
  // Which way you look: `bear` is the direction up on the map, clockwise from the usual one, at the place
  // in the middle; `roll` the same as the ball lies now. From far off, on the way out to space, it goes back.
  let bear = 0, roll = 0, steep = STEEP;
  const turned = () => bear * ramp(LEAVE, LEAVE * 1.15, R / least());
  /** The direction on the ground for one on the map (clockwise from up), and back. */
  const compass = (b) => Math.atan2(sx * Math.sin(b), sy * Math.cos(b));
  const heading = (p, q) => Math.atan2(Math.sin(q.lon - p.lon) * Math.cos(q.lat), Math.cos(p.lat) * Math.sin(q.lat) - Math.sin(p.lat) * Math.cos(q.lat) * Math.cos(q.lon - p.lon));
  const backBy = (p) => (bear ? tilt() : Math.max(0, Math.min(tilt(), TOP + sy * p.lat)));
  const middle = () => unproject({ x: W / 2, y: H / 2 }) ?? { lat, lon };
  /** Turns the ball and moves it so that this place is in the middle of the map, `drift` off it. */
  function lookAt(p, drift = { x: 0, y: 0 }) {
    // Not past the pole: there it leans less.
    const t = backBy(p), b = turned();
    if (!b) { lat = upright(p.lat - sy * t); lon = p.lon; roll = 0; }
    else if (t < 1e-4) { ({ lat, lon } = p); roll = b; }
    else {
      const f = goOn(p, compass(b) + Math.PI, t);
      lat = f.lat; lon = wrap(f.lon); roll = compass(heading(f, p));
    }
    off = { x: drift.x, y: R * Math.sin(t) + drift.y };
  }
  function leanTo(to) {
    const from = lean, t0 = performance.now(), p = middle();
    cancelAnimationFrame(leaning);
    const go = (t) => { const e = Math.max(0, Math.min(1, (t - t0) / 450)); lean = from + (to - from) * ease(e); if (!flight) lookAt(p); leaning = e < 1 ? requestAnimationFrame(go) : 0; draw(); };
    leaning = requestAnimationFrame(go);
  }
  const painter = makePainter(el.querySelector(".pt"), { onPaint, at: (e) => unproject(on(e)), pxPerRad: () => R, you: () => (view?.you ? latLon(view.you) : null), redraw: () => draw(), on3d: () => { solid = !solid; localStorage.setItem("scdash.map.solid", solid ? "1" : "0"); draw(); }, onCave: () => hole(), onLook: (l) => { relief = l; localStorage.setItem("scdash.map.view", l); draw(); } });

  const least = () => Math.min(W, H), closest = () => (metres * H) / 2 / (hills ? Math.max(NEAREST, Math.min(1500, relief3.apart * 0.9)) : NEAREST);
  const mid = () => ({ x: W / 2 + off.x, y: H / 2 + off.y });
  const on = (e) => { const b = map.getBoundingClientRect(); return { x: e.clientX - b.left, y: e.clientY - b.top }; };

  // Orthographic; `h`: the distance from the planet's middle (1: the ground).
  function proj(p, h = 1) {
    const l = p.lon - lon, x = Math.cos(p.lat) * Math.sin(l), m = mid();
    const y = Math.cos(lat) * Math.sin(p.lat) - Math.sin(lat) * Math.cos(p.lat) * Math.cos(l), z = Math.sin(lat) * Math.sin(p.lat) + Math.cos(lat) * Math.cos(p.lat) * Math.cos(l);
    const X = sx * x, Y = sy * y, c = Math.cos(roll), s = Math.sin(roll);
    return { x: m.x + R * h * (X * c - Y * s), y: m.y - R * h * (X * s + Y * c), z, front: z >= 0 || h * Math.hypot(x, y) > 1 };
  }
  /** The place on the planet at a point of the map, or null beside it. */
  function unproject(q) {
    const m = mid(), a = (q.x - m.x) / R, b = -(q.y - m.y) / R, c = Math.cos(roll), s = Math.sin(roll), x = (a * c + b * s) * sx, y = (b * c - a * s) * sy, r = x * x + y * y;
    if (r >= 1) return null;
    const z = Math.sqrt(1 - r);
    return { lat: Math.asin(Math.max(-1, Math.min(1, y * Math.cos(lat) + z * Math.sin(lat)))), lon: lon + Math.atan2(x, z * Math.cos(lat) - y * Math.sin(lat)) };
  }
  /** Turns the planet until this place is at that point of the map. */
  function hold(p, q) {
    for (let i = 0; i < 6; i++) {
      const at = unproject(q);
      if (!at) return;
      lat = upright(lat + p.lat - at.lat); lon = wrap(lon + wrap(p.lon - at.lon));
    }
    if (bear) { const c = middle(), f = { lat, lon }; bear = apart(c, f) > 0.01 ? compass(heading(c, f) + Math.PI) : roll; }
  }

  function size() {
    const b = map.getBoundingClientRect();
    if (!b.width || !b.height || (Math.abs(b.width - W) < 1 && Math.abs(b.height - H) < 1)) return;
    const was = least();
    [W, H] = [b.width, b.height];
    if (was) R *= least() / was;
    [field.width, field.height] = [W, H].map((v) => Math.round(v * D()));
    field.style.height = `${map.offsetHeight}px`; // not H: the page may be scaled
    ground.high = 0;
    paintStars(el, stars, view?.system);
  }

  /** The view that fits by itself: a past way, you and your waypoint, or the whole planet. */
  function fitting(v) {
    const span = (list, c) => Math.max(...list.map((p) => apart(p, c)));
    const around = (list) => {
      const m = list.map((p) => fromLatLon({ ...p, r: 1 })).reduce((a, p) => ({ x: a.x + p.x, y: a.y + p.y, z: a.z + p.z })), c = Math.hypot(m.x, m.y, m.z) > 1e-6 ? latLon(m) : list[0], w = span(list, c);
      return { lat: c.lat, lon: c.lon, R: w > 1.2 ? WHOLE * least() : Math.min(closest() / 2, Math.max(WHOLE * least(), (0.36 * least()) / Math.max(1e-9, Math.sin(w)))) };
    };
    const tgt = v.points.find((p) => p.id === v.target);
    const to = v.fit?.length ? around(v.fit.map(latLon)) : v.you && tgt ? around([latLon(v.you), latLon(tgt.pos)]) : { ...(v.you ? latLon(v.you) : home ? latLon(home) : v.points.length ? latLon(v.points.at(-1).pos) : sideOf(name)), R: WHOLE * least() };
    return { ...to, lat: upright(to.lat) };
  }

  function look(v) {
    if (v.name !== name) {
      stop(); painter.stop(); cavern.close(); lean = 0;
      [name, pin, drop, over, hand, tail, R, bear, roll, steep] = [v.name, null, null, null, false, false, 0, 0, 0, STEEP]; news.start(); kept.view = "";
      off = { x: 0, y: 0 };
    }
    metres = v.r || SOME;
    // Turned the way the game's compass counts, so its east is on the right.
    const t = v.turn ?? ((x) => x);
    sx = Math.sin(rad(t(90))) < 0 ? -1 : 1; sy = Math.cos(rad(t(0))) < 0 ? -1 : 1;
    if (how) {
      // From the space map: as big and in the same place as it was there, then on to the middle.
      const h = how, side = sideOf(name), to = fitting({ ...v, fit: null, target: null });
      how = null; hand = true;
      ({ lat, lon } = side); R = h.R; off = { x: h.x - W / 2, y: h.y - H / 2 };
      if (h.me && v.you) { toYou(); return; }
      travel(h.known ? { lat, lon, R: Math.max(R, WHOLE * least()) } : { lat: to.lat, lon: to.lon, R: Math.max(R, WHOLE * least()) }, null, 900);
      return;
    }
    if (tail && v.you && !flight) { const l = latLon(v.you); lookAt({ lat: upright(l.lat), lon: l.lon }); }
    if (hand || flight) return;
    const to = fitting(v);
    if (!R) { R = to.R; lookAt(to); return; }
    if (apart(to, middle()) * R > 30 || Math.abs(Math.log(to.R / R)) > 0.15) travel(to, null, 900); else { R = to.R; lookAt(to); }
  }

  /** The step between longitudes that goes with one between latitudes. */
  const wider = (s) => [...STEPS].reverse().find((x) => x >= s && x * Math.cos(lat) >= s * 0.8) ?? 30;

  /** Lines at round latitudes and longitudes, with their numbers along the edges close up. */
  function net(step) {
    const a = Math.asin(Math.min(1, Math.hypot(W, H) / 2 / R)) * 1.02, la0 = deg(lat), lo0 = deg(lon), s = STEPS[step], digits = Math.max(0, -Math.floor(Math.log10(s) + 1e-9));
    const top = Math.min(90, la0 + deg(a)), low = Math.max(-90, la0 - deg(a)), worst = Math.max(Math.abs(top), Math.abs(low));
    const wide = worst > 86 ? 180 : Math.min(180, deg(a) / Math.cos(rad(worst)));
    // Near the poles longitudes come closer: fewer of them.
    const s2 = wider(s);
    let d = "", mainline = "", ticks = "";
    const n = R < least() ? 48 : 20, line = (at) => Array.from({ length: n + 1 }, (_, i) => proj(at(i / n)));
    const cross = (ps, axis, v) => { for (let i = 1; i < ps.length; i++) { const p = ps[i - 1], q = ps[i]; if (p.z > 0 && q.z > 0 && (p[axis] - v) * (q[axis] - v) <= 0 && p[axis] !== q[axis]) { const k = (v - p[axis]) / (q[axis] - p[axis]); return axis === "x" ? p.y + (q.y - p.y) * k : p.x + (q.x - p.x) * k; } } return null; };
    const near = R > least() * 0.75;
    for (let i = Math.ceil(low / s - 1e-9); i * s <= top; i++) {
      if (Math.abs(i * s) >= 90) continue;
      const ps = line((t) => ({ lat: rad(i * s), lon: rad(lo0 - wide + 2 * wide * t) })), path = linePath(ps, W, H);
      if (i) d += path; else mainline = path;
      const y = near ? cross(ps, "x", 40) : null;
      if (y > 60 && y < H - 30) ticks += `<text x="8" y="${n1(y - 4)}">${Math.abs(i * s).toFixed(digits)}°${i > 0 ? "N" : i < 0 ? "S" : ""}</text>`;
    }
    const d2 = Math.max(0, -Math.floor(Math.log10(s2) + 1e-9));
    for (let i = Math.ceil((lo0 - wide) / s2); i * s2 < lo0 + wide - 1e-9; i++) {
      const ps = line((t) => ({ lat: rad(low + (top - low) * t), lon: rad(i * s2) }));
      d += linePath(ps, W, H);
      const x = near ? cross(ps, "y", H - 14) : null, L = deg(wrap(rad(i * s2)));
      if (x > 90 && x < W - 40) ticks += `<text x="${n1(x)}" y="${H - 8}" text-anchor="middle">${Math.abs(L).toFixed(d2)}°${Math.abs(L) < 1e-9 ? "" : L > 0 ? "E" : "W"}</text>`;
    }
    return { d, mainline, ticks };
  }

  /** The way from a to b along the ground, lifted in the middle: climb, cruise, come down. */
  function arc(a, b, from = null) {
    const w = apart(a, b), lift = Math.min(0.17, 0.35 * w);
    if (w < 1e-7) return null;
    const flat = [], up = [];
    for (let i = 0; i <= 48; i++) {
      const t = i / 48, q = between(a, b, t), e = Math.min(1, Math.min(t, 1 - t) / 0.3);
      const s = e * e * (3 - 2 * e), u = proj(q, 1 + lift * s);
      flat.push(proj(q));
      // In the air already: it starts at your height, not on the ground.
      up.push(from && t < 0.5 ? { ...u, x: u.x + from.x * (1 - s), y: u.y + from.y * (1 - s) } : u);
    }
    const path = (ps) => linePath(ps, W, H);
    return { ground: path(flat), climb: path(up.slice(0, 16)), cruise: path(up.slice(15, 34)), descend: path(up.slice(33)), all: path(up) };
  }
  /** You in the air, where the map shows the ground from the side: how far your arrow and the jump height stand above
   *  `at`, your place on the ground. As exaggerated as the way's arc from far off, and never out of the map. */
  function aloft(j, p, at) {
    if (!j || j.landed) return null;
    const a = proj(p), b = proj(p, 1.01), side = Math.hypot(b.x - a.x, b.y - a.y) / (R * 0.01), low = j.ground != null ? j.alt - j.ground : 0, known = j.drive && j.need > low + 100, full = known ? j.need - low : 10000, up = Math.max(0, j.alt - low);
    if (side < 0.15 || up < 20) return null;
    const ux = (b.x - a.x) / (R * 0.01) / side, uy = (b.y - a.y) / (R * 0.01) / side;
    const room = Math.max(40, Math.min(uy < -0.05 ? (at.y - 30) / -uy : uy > 0.05 ? (H - 30 - at.y) / uy : 1e9, Math.abs(ux) > 0.05 ? (ux > 0 ? W - 40 - at.x : at.x - 40) / Math.abs(ux) : 1e9));
    const top = ramp(0.15, 0.35, side) * Math.min(room / 1.5, H * 0.3, Math.max(50, 0.1 * R * side < 120 ? 0.1 * R * side : 120, (R * side * full) / metres)), part = up <= full ? up / full : 1 + 0.5 * (1 - full / up);
    return { x: ux * top * part, y: uy * top * part, mark: known && top > 45 ? { x: ux * top, y: uy * top, nx: -uy, ny: ux, words: leastWords(j.need) } : null, part };
  }
  /** The line from the ground up to you, with the jump height on it. */
  function stalk(h, g, ready) {
    if (!h) return "";
    const k = h.mark, end = k && h.part < 1 ? k : null, l = k && { x: g.x + k.x, y: g.y + k.y };
    return `<g class="al${ready ? " ready" : ""}">${end ? `<path d="M${n1(g.x + h.x)} ${n1(g.y + h.y)}L${n1(l.x)} ${n1(l.y)}" class="al-rest"/>` : ""}<path d="M${n1(g.x)} ${n1(g.y)}L${n1(g.x + h.x)} ${n1(g.y + h.y)}" class="al-line"/><circle cx="${n1(g.x)}" cy="${n1(g.y)}" r="3.5" class="al-foot"/>${k ? `<path d="M${n1(l.x - 15 * k.nx)} ${n1(l.y - 15 * k.ny)}L${n1(l.x + 15 * k.nx)} ${n1(l.y + 15 * k.ny)}" class="al-need"/><text x="${n1(l.x - 20)}" y="${n1(l.y + 4)}" text-anchor="end">Jump from ${k.words}</text>` : ""}</g>`;
  }
  const track = (ps) => linePath((ps ?? []).map(latLon).flatMap((p, i, l) => {
    if (!i) return [proj(p)];
    const n = Math.max(1, Math.min(24, Math.ceil(apart(l[i - 1], p) / 0.05)));
    return Array.from({ length: n }, (_, k) => proj(between(l[i - 1], p, (k + 1) / n)));
  }), W, H);
  /** A round piece of ground [lat, lon, radius] as it lies on the map: flatter towards the edge. */
  function piece([a, o, s]) {
    const p = { lat: a, lon: o }, q = proj(p, Math.cos(s)), r = R * Math.sin(Math.min(1.57, s)), m = mid();
    return q.z > 0.02 ? { x: q.x, y: q.y, rx: Math.max(r * q.z, r * 0.05), ry: r, turn: Math.atan2(q.y - m.y, q.x - m.x) } : null;
  }
  /** Where a dab lies on the map, with its ways east and north to its rim. */
  function axes([a, o, s]) {
    const h = Math.cos(s), q = proj({ lat: a, lon: o }, h), to = (lat1, lon1) => { const p = proj({ lat: lat1, lon: lon1 }, h); return { x: p.x - q.x, y: p.y - q.y }; };
    return q.z > 0.02 ? { x: q.x, y: q.y + above, east: to(a, o + s / Math.max(0.05, Math.cos(a))), north: to(a + s, o) } : null;
  }
  /** Which way the ship points on the map for a heading there (degrees, 0 = up). */
  function noseAngle(p, h) {
    const d = 20 / R, a = rad(h), s = proj(p), e = proj({ lat: p.lat + d * Math.cos(a), lon: p.lon + (d * Math.sin(a)) / Math.max(0.05, Math.cos(p.lat)) });
    return deg(Math.atan2(e.x - s.x, s.y - e.y));
  }

  function draw(v = view) {
    view = v;
    if (!v || !active) return;
    size();
    if (!W) return;
    look(v);
    painted = v.paint ?? { dabs: [] };
    if (known !== v.heights) {
      known = v.heights; hills = known?.ground.length || known?.guess?.length ? makeHeights([...known.ground, ...(known.guess ?? [])], metres) : null; hills?.points.forEach((p, i) => { p.guess = i >= known.ground.length; }); caves = caveDabs(known?.caves ?? [], metres);
      relief3.set(hills, metres, !!hills && known.sea && (known.water || !!WORLDS[worldOf(name, painted.world)]?.sea));
    }
    if (!leaning && lean !== +upright3()) { if (flight || !R) lean = +upright3(); else leanTo(+upright3()); }
    if (cavern.isOpen()) { if (holes().length) { cavern.update(); return; } cavern.close(); }
    const inside = (s, by = 0) => s.x > -by && s.y > -by && s.x < W + by && s.y < H + by;
    const three = lean > 0 && hills ? { look: middle(), half: Math.min(1.5, (Math.hypot(W, H) / 2 / R) / Math.max(0.35, Math.cos(tilt()))) } : null, times = three ? 1 + (relief3.times((2 * Math.min(W, H) * metres) / R) - 1) * lean : 1;
    // From a mountain top you see further.
    if (three && R > least()) three.half = Math.min(1.5, three.half + (Math.max(0, relief3.at(three.look)) * times * Math.tan(Math.min(1.2, tilt()))) / metres);
    const m = mid(), low = least(), k = R / metres, close = ramp(Math.log10(low), Math.log10(low) + 2, Math.log10(R));
    const step = Math.max(0, STEPS.findLastIndex((s) => rad(s) * R >= 80)), square = rad(STEPS[step]) * metres;

    above = three ? Math.round(H) : 0;
    const deep = above + below(), lower = (p) => { const q = piece(p); if (q) q.y += above; return q; };
    if (ground.high !== deep) { kept.now = ""; ground.high = deep; [ground.width, ground.height] = [W, deep].map((x) => Math.ceil(x * soft())); fog = null; shade.innerHTML = ""; }
    // ---- the ball: its surface, what you uncovered, what you painted
    const clear = news.at(v.lit), scale = relief === "soil" ? soilOf(worldOf(name, painted.world)) : scaleOf(relief === "lines" ? "lines" : worldOf(name, painted.world));
    const parts = three ? relief3.pieces(three.look, three.half) : hills && canPaint() ? relief3.pieces(middle(), Math.min(1.5, Math.hypot(W, H) / 2 / R)) : [], around1 = three?.half ?? Math.min(1.5, Math.hypot(W, H) / 2 / R);
    // The colours fit the ground in view. The Ground look keeps the planet's, so its rocks stay the same.
    if (hills && !(range && (held || around || flight || leaning))) range = heatRange(hills, middle(), relief === "soil" ? Math.PI : around1, range);
    const span = hills ? range.high - range.low : 0, gap = [5, 10, 20, 50, 100, 200, 500].find((s) => hills && span / s <= 24) ?? 1000;
    // The ground in the middle of the map lies on the ball once you're close, or a mountain there would
    // grow out of the picture.
    const foot = three && parts.length ? relief3.at(three.look) * ramp(0.8, 3, R / low) : 0;
    /** Where a place on the ground is on the map, on its mountain if it stands on one. */
    const stand = (l) => proj(l, three && parts.length ? 1 + ((relief3.at(l) - foot) * times) / metres : 1);
    stand1 = stand;
    const stroke = painter.dabs();
    // Land and seas as they may be, where you haven't been: rough, so close to the ground they fade away.
    const g1 = v.explore ? guessFor(name, v.points, [sx, sy], v.spin) : null, much = g1?.on ? 1 - ramp(12, 60, R / low) : 0, guess = much > 0.01 ? { picture: righted(g1), turn: g1.turn, much } : null;
    // All this stays as it is until something in it changes: the page draws the map again at every telemetry
    // message, and this is the expensive part.
    const sight = [W, H, R, lat, lon, off.x, off.y, roll, lean, steep].join("|"), t0 = performance.now(), moving = !!kept.view && sight !== kept.view && (t0 - kept.at < 250 || !!(held || around || flight || leaning));
    const now = [sight, D(), deep, sx, sy, v.sun, name, painted.world, relief, times, foot, clear, step, guess?.turn, guess?.much, numberOf(guess?.picture), range?.low, range?.high, stroke.length, stroke.at(-1)?.join(), ...[v.lit?.length ? v.lit : null, v.areas?.length ? v.areas : null, painted.dabs, hills, caves, ...parts].map(numberOf)].join("|");
    if (now !== kept.now) {
      /** Not behind a mountain. */
      const open = (l, s) => { const u = three && R > low ? under(s) : null; return !u || apart(u, l) * R < 40; };
      if (moving && kept.moved) { const took = t0 - kept.at; if (took > 26) fine = Math.max(0.35, fine * 0.85); else if (took < 19) fine = Math.min(1, fine * 1.03); }
      if (sight !== kept.view) kept.at = t0;
      [kept.now, kept.view, kept.moved] = [now, sight, moving];
      clearTimeout(resting);
      if (moving) resting = setTimeout(() => { kept.now = ""; draw(); }, 180);
      const c = field.getContext("2d"), d = D(), g = ground.getContext("2d"), dabs = [...withDry(painted.dabs, known, metres), ...stroke];
      // Thin mist stays over ground that is only estimated.
      const thin = hills && known.guess?.length ? hills.points.filter((p) => p.guess).map((p) => { const q = lower([p.lat, p.lon, p.reach]); return q && Object.assign(q, { a: 0.3 }); }).filter(Boolean) : [];
      (fog ??= makeFog(shade, W, deep, soft())).paint([...thin, ...(clear ? v.lit.map((l, i) => { const q = lower(l); return q && Object.assign(q, { a: news.of(i) }); }).filter(Boolean) : [])], null, 1);
      g.setTransform(soft(), 0, 0, soft(), 0, 0);
      const mask = shade.querySelector("canvas"), some = dabs.length > 0 && drawGround(g, W, deep, dabs, lower, canPaint() && { axes, high: hills && known.sea ? (a, o) => hills.at({ lat: a, lon: o }) > 8 : null, key: numberOf(hills) }), card = canPaint();
      const onBall = (x, y) => { const p = unproject({ x, y: y - above }); return p && fromLatLon({ ...p, r: 1 }); };
      const rough = hills && !card && heightGrid(hills, { W, H: three ? deep : H, ball: onBall, pxPerRad: R, middle: fromLatLon({ ...middle(), r: 1 }) }, three ? 2.4 : 1);
      // Under the paint: how high the ground is, in the colours of this kind of world.
      const heat = rough ? warm : null, ramp = card && parts.length ? { ramp: heatRamp(scale), low: range.low - relief3.base, span, plain: relief === "soil", sea: known.sea ? -relief3.base : undefined } : null;
      if (heat) [warm.width, warm.height] = [Math.round(W), deep];
      if (heat) paintHeat(warm.getContext("2d"), rough, range.low, range.high, scale, !!three);
      c.setTransform(d, 0, 0, d, 0, 0); c.clearRect(0, 0, W, H);
      let ball = "", slopes = "";
      if (!paintSphere(c, { fine: moving ? fine : 1, W, H, above, below: below(), d, x: m.x, y: m.y, r: R, name, face: { lat, lon }, roll, sx, sy, sun: v.sun, mask, ground: some ? ground : null, heat: ramp, relief: parts.length ? { pieces: parts, lift: three ? times / metres : 0, slope: times / metres, gap, base: relief3.base, foot } : null, heights: relief !== "simple", weather: relief !== "simple", guess, lines: relief === "lines" ? 2.4 : 1, world: painted.world, net: [rad(STEPS[step]) / 5, rad(wider(STEPS[step])) / 5] })) {
        // No graphics card for it: plain, with the paint and the light on top.
        ball = R < 3000 ? `<g transform="translate(${n1(m.x)} ${n1(m.y)})" opacity=".6">${globeArt(name || "?", R, v.sun, id)}</g>` : `<rect width="${W}" height="${H}" fill="#16222e"/>`;
        if (heat) { c.globalAlpha = 0.85; c.drawImage(warm, 0, -above, W, deep); }
        c.globalAlpha = 0.6; c.drawImage(ground, 0, -above, W, deep); c.globalAlpha = 0.25; c.drawImage(mask, 0, -above, W, deep); c.globalAlpha = 1;
      }
      if (rough && !three) slopes = `<g class="ht-lines ${relief}">${heightLines(rough)}</g>`;
      // Which heights get a number is worked out when the view rests; until then the numbers move along with the ground.
      if (hills && !moving) {
        const place = (o) => { const s = stand(o); return s.front && inside(s) && open(o, s) ? s : null; };
        kept.peaks = R > least() ? namedHills(hills.points.filter((o) => !o.guess).map((o) => ({ o, h: o.h, ...stand(o) })).filter((s) => s.front && inside(s)), span).filter((s) => open(s.o, s)) : [];
        const grid = rough || (parts.length ? drawnGrid(relief3, { W, H, ball: (x, y) => onBall(x, y + above) }) : null);
        kept.steps = grid ? roundHeights(grid, (b) => { const s = place(latLon(b)); return s && !kept.peaks.some((o) => Math.abs(o.x - s.x) < 80 && Math.abs(o.y - s.y) < 22) ? s : null; }, gap) : [];
      }
      if (hills) {
        const text = (l, h, mark) => { const s = stand(l); return s.front && inside(s) ? `<text x="${n1(s.x)}" y="${n1(s.y + 4)}" text-anchor="middle">${mark}${height(h)}</text>` : ""; };
        slopes += `<g class="ht-name">${kept.peaks.map((s) => text(s.o, s.h, '<tspan class="peak">▲</tspan> ')).join("")}</g><g class="ht-name step">${kept.steps.map((s) => text(latLon(s.b), s.h, "")).join("")}</g>`;
      }
      // Estimated ground: a dashed line around it, and a dot at each height that is only worked out.
      if (known?.guess?.length || known?.areas?.length) {
        const lay = ([a, o, h]) => { const s = proj({ lat: a, lon: o }, three && h != null ? 1 + ((h - foot) * times) / metres : 1); return s.front && inside(s, 200) ? s : null; };
        const dots = known.guess.map(lay).filter(Boolean).map((s) => `M${n1(s.x)} ${n1(s.y)}h.01`).join("");
        const sides = known.areas.map((r) => linePath(r.corners.concat([r.corners[0]]).flatMap((q, i, l) => i ? Array.from({ length: 12 }, (_, k) => { const t = (k + 1) / 12, b = between({ lat: l[i - 1][0], lon: l[i - 1][1] }, { lat: q[0], lon: q[1] }, t); return stand(b); }) : [stand({ lat: q[0], lon: q[1] })]), W, H)).join("");
        slopes += `<path d="${dots}" class="es-dot"/><path d="${sides}" class="es-side"/>`;
      }
      if (caves.length && caves[0][2] * R > 1.5) [dark.width, dark.height] = [Math.round(W), deep];
      if (caves.length && caves[0][2] * R > 1.5 && drawGround(dark.getContext("2d"), W, deep, caves, lower)) { c.drawImage(dark, 0, -above, W, deep); }
      Object.assign(kept, { ball, slopes, heat: !!(heat || ramp) });
    }
    const { ball, slopes, heat } = kept;

    // ---- spots, and those out of sight at the edge
    const lines = three ? null : net(step), tgt = v.points.find((p) => p.id === v.target), taken = [];
    const you = v.you ? latLon(v.you) : null, under1 = you && !v.fit ? stand(you) : null, shown = under1 && under1.front && inside(under1, 20), air = shown ? aloft(v.jumpable, you, under1) : null, me = air ? { ...under1, x: under1.x + air.x, y: under1.y + air.y } : under1;
    if (shown) taken.push([me.x - 11, me.y - 11, me.x + 11, me.y + 11]);
    if (el.querySelector(".pt.on")) taken.push([0, 0, 190, H]);
    // A spot with a layout: the grey blocks stand at the place as big as they are, and its sign above them.
    let builds = "";
    const all = v.points.map((p) => {
      const l = latLon(p.pos), s = stand(l), span = p.blocks?.length && s.front && inside(s, 400) ? spanOf(p.blocks) : 0, grow = ramp(Math.log10(low * 8), Math.log10(low * 60), Math.log10(R)), scale = Math.max(k, (64 * grow) / (span || 1));
      if (!span || grow < 0.15) return { p, s };
      const up = stand({ lat: l.lat + 50 / metres, lon: l.lon }), lean1 = three ? Math.cos(tilt()) : 1, d = layoutSvg(p.blocks, { k: scale, turn: Math.atan2(up.x - s.x, s.y - up.y), lean: Math.max(0.5, lean1), rise: Math.max(0.55, Math.sqrt(1 - lean1 * lean1)) });
      const top = Math.min(-30, d.top - 24);
      builds += `<g class="bl" data-id="${p.id}" transform="translate(${n1(s.x)} ${n1(s.y)})">${d.svg}<path d="M0 0V${n1(top)}" class="bl-pole"/></g>`;
      return { p, s: { ...s, y: s.y + top } };
    });
    const spots = all.filter((o) => o.s.front && inside(o.s)).sort((a, b) => (b.p.id === v.target) - (a.p.id === v.target) || (b.p.id === pin?.id) - (a.p.id === pin?.id) || b.s.z - a.s.z).map(({ p, s }) => {
      const a = pin?.id === p.id ? pin.a : 0, pic = pictures.has(p), r = pic ? 13 + 12 * close + 5 * a : 7.5 + 5 * close + 7 * a;
      taken.push([s.x - r, s.y - r, s.x + r, s.y + r]);
      if (pic && pictures.icons(p, r)) taken.push([s.x - 30, s.y + r, s.x + 30, s.y + r + 20]);
      return { p, s, r, a, on: p.id === v.target };
    });
    const name1 = namer(taken, W, H);
    const myName = shown ? name1(me.x, me.y, air && v.jumpable.drive ? 18 : 11, air ? `You, ${heightWords(v.jumpable.alt)}` : "You", "", "you") : "";
    let marks = "", rim = "";
    for (const { p, s, r, a, on } of spots) {
      const big = on || p.near ? r + 5 : r, label = name1(s.x, s.y, big, `${on ? "◎ " : ""}${pin?.id === p.id ? p.full : p.label}`, "", on ? "on" : "");
      const art = p.kind === "station" ? stationArt(p.name, r, KIND_COLOR.station) : p.kind === "rockstation" ? rockStationArt(r, KIND_COLOR.station) : `<g transform="scale(${(r / 12.5).toFixed(2)})">${markSvg({ p: { ...p, num: 0 }, s: { x: 0, y: 0 } }, null)}</g>`;
      marks += `<g class="gl-mark art${on ? " on" : ""}${v.find && !p.look?.icons?.includes(v.find) ? " off" : ""}" data-id="${p.id}"><title>${p.title}</title><g transform="translate(${n1(s.x)} ${n1(s.y)})">${a ? `<circle r="${n1(r + 16 * a)}" class="pl-halo" opacity="${a.toFixed(2)}"/>` : ""}<circle r="${n1(Math.max(12, big))}" class="gl-hit"/>${on ? `<circle r="${n1(big)}" class="gl-ring"/>` : p.near ? `<circle r="${n1(big)}" class="cm-about"/>` : ""}${art}${ringSvg(p.who, on || p.near ? big : r)}${p.num ? `<g class="mp-num${p.done ? " done" : ""}" transform="translate(${n1(-r)} ${n1(-r)})"><circle r="7.5"/><text y="3.6" text-anchor="middle">${p.num}</text></g>` : ""}</g>${label}</g>`;
    }
    pictures.draw(spots, { W, H, target: v.target, find: v.find });
    seen = spots.map((o) => ({ x: o.s.x, y: o.s.y, r: o.r, p: o.p }));
    rims = [];
    const here1 = unproject({ x: W / 2, y: H / 2 }), near1 = !!here1 && R > Math.hypot(W, H) / 2;
    const box = map.getBoundingClientRect(), info = el.querySelector(".ch-info"), card = info.hidden ? null : info.getBoundingClientRect();
    const edges = { top: 58, side: card ? box.right - card.left + 14 : 0, panel: card ? card.bottom - box.top + 16 : 0 };
    const wayTo = (l) => { const q = proj(between({ ...here1, r: 1 }, { ...l, r: 1 }, Math.min(1, 40 / R / (apart(here1, l) || 1)))); return q; };
    for (const { p, s } of all.filter((o) => !o.s.front || !inside(o.s)).sort((a, b) => (b.p.id === v.target) - (a.p.id === v.target) || b.s.z - a.s.z).slice(0, 10)) {
      // Close in, the planet's own middle can be far off the map: then from the middle of the view, the way over the ground.
      const c = near1 ? { x: W / 2, y: H / 2 } : m, to = near1 ? wayTo(latLon(p.pos)) : s, dx = to.x - c.x, dy = to.y - c.y, l = Math.hypot(dx, dy) || 1, edge = Math.min((W / 2 - 18) / Math.abs(dx / l), (H / 2 - 18) / Math.abs(dy / l)), at = near1 ? edge : Math.min(R + 13, edge);
      let x = c.x + (dx / l) * at, y = c.y + (dy / l) * at;
      // Clear of the buttons at the top, the turning wheel and the panel of a place.
      if (near1) { y = Math.max(edges.top, Math.min(H - 24, y)); if (x > W - edges.side && y < edges.panel) { if (dy < 0 && Math.abs(dy) > Math.abs(dx)) x = W - edges.side; else y = Math.min(edges.panel, H - 130); } if (x > W - 135 && y > H - 95) y = H - 95; }
      if (rims.some((o) => Math.hypot(o.x - x, o.y - y) < 12)) continue;
      rims.push({ x, y, r: 9, p });
      const gone = near1 ? far(apart(here1, latLon(p.pos)) * metres) : "";
      rim += rimSvg(p, x, y, near1 ? `${gone} away` : s.front ? "further off" : "other side", p.id === v.target);
      if (near1) rim += name1(x, y, 11, p.label, gone, "rim");
    }

    // ---- the height at the waypoint, the spot you opened and the pin, in a small box over it
    let pops = "";
    const pop = (s, l, r) => {
      const h = hills?.at(l), [a, b] = h == null ? ["Height unknown", "fly low over it"] : guessed(l) ? [`≈ ${height(h)}`, "estimated"] : [height(h), known.sea ? "above sea level" : "above your lowest"], w = Math.max(a.length * 8.6, b.length * 6) + 18, y = s.y - r - 12, x = Math.max(w / 2 + 4, Math.min(W - w / 2 - 4, s.x)), up = y > 44 ? 1 : -1, y1 = up > 0 ? y - 36 : s.y + r + 12;
      pops += `<g class="pl-pop"><path d="M${n1(s.x)} ${n1(s.y - up * (r + 3))}L${n1(s.x - 6)} ${n1(up > 0 ? y1 + 35 : y1 + 1)}H${n1(s.x + 6)}Z"/><rect x="${n1(x - w / 2)}" y="${n1(y1)}" width="${n1(w)}" height="36" rx="3"/><text x="${n1(x)}" y="${n1(y1 + 16)}" text-anchor="middle">${a}</text><text x="${n1(x)}" y="${n1(y1 + 29)}" text-anchor="middle" class="sub">${b}</text></g>`;
    };
    for (const { p, s, r, on } of spots) if ((on || pin?.id === p.id && pin.a) && !drop && (hills || pin?.id === p.id)) pop(s, latLon(p.pos), on || p.near ? r + 5 : r);
    if (drop) {
      const s = stand(drop);
      if (s.front && inside(s)) { pops += `<g class="pl-drop" transform="translate(${n1(s.x)} ${n1(s.y)})"><circle r="9"/><path d="M-14 0H-5M5 0H14M0 -14V-5M0 5V14"/><circle r="2.2" class="in"/></g>`; pop(s, drop, 14); }
    }

    // ---- your ways, and you
    const via = v.via != null && v.via !== v.target ? v.points.find((p) => p.id === v.via) : null, to = tgt && latLon(tgt.pos);
    const g0 = air && proj(you), from = air ? { x: me.x - g0.x, y: me.y - g0.y } : null;
    const jump = you && tgt && v.via != null ? arc(you, via ? latLon(via.pos) : to, from) : null, way = you && tgt && !(jump && !via) ? arc(via ? latLon(via.pos) : you, to, jump ? null : from) : null;
    const aim = shown && nose != null ? noseAngle(you, nose) : null;
    map.innerHTML = `<svg viewBox="0 0 ${W} ${H}" class="ch-svg" role="img" aria-label="Map of ${esc(name)}, one square is ${far(square)}">
      ${ball}${slopes}${three ? "" : `<path d="${lines.d}" class="ch-net pl-net${R > least() ? " near" : ""}"/><path d="${lines.mainline}" class="pl-equator"/>`}
      ${v.legs?.length > 1 ? `<path d="${track(v.legs)}" class="mp-leg"/>` : ""}${v.path?.length > 1 ? `<path d="${track(v.path)}" class="mp-path"/>` : ""}
      ${v.crumbs?.length ? `<path d="${track(v.you ? [...v.crumbs, v.you] : v.crumbs)}" class="mp-guess"/>` : ""}
      ${[jump, way].filter(Boolean).map((a) => `<path d="${a.ground}" class="gl-track"/>`).join("")}${jump ? `<path d="${jump.all}" class="gl-way gl-jump"/>` : ""}
      ${way ? `<path d="${way.climb}" class="gl-way gl-climb"/><path d="${way.cruise}" class="gl-way"/><path d="${way.descend}" class="gl-way gl-down"/>` : ""}
      <g class="ch-tick">${three ? "" : lines.ticks}</g>${rim}${builds}${marks}
      ${air ? stalk(air, under1, v.jumpable.ready) : ""}
      ${shown ? `<g class="gl-you" transform="translate(${n1(me.x)} ${n1(me.y)})"><title>You</title><circle r="11" class="gl-pulse"/>${jumpRing(v.jumpable)}${aim == null ? '<circle r="4" class="gl-dot"/>' : `<path class="gl-nose" d="M0 -9.5 L6.5 7 L0 3.5 L-6.5 7 Z" transform="rotate(${n1(aim)})"/>`}</g>${myName}` : ""}
      ${v.corners ? corners(v.corners, stand) : ""}${pops}<circle class="pt-brush" r="0"/></svg>`;
    jumpPanel.update(v.jumpable ?? null);
    painter.ring(map.querySelector(".pt-brush"));
    painter.state({ name, undo: painted.undo, any: painted.dabs.some((d) => isWater(d) || isLand(d)), air: v.air, look: relief, heights: !!hills, solid, caves: holes().length });
    put("you", you ? fmtLatLon(v.you) : "not known here");
    put("square", far(square)); if (heat) { put("low", height(range.low)); put("high", height(range.high)); }
    const bar = el.querySelector(".ch-heat"); bar.hidden = !heat; put("over", `${known?.sea ? "Above sea level" : "Above your lowest"}${hills && (range.low > hills.low || range.high < hills.high) ? ", colours for this view" : ""}`); bar.querySelector("i").style.background = heatBar(scale);
    put("tall", `${times.toFixed(times < 10 ? 1 : 0)}×`);
    for (const [at, on] of [["square", !three], ["tall", times > 1.05]]) el.querySelector(`[data-at="${at}"]`).parentElement.hidden = !on;
    panel();
    if (name) keepSide(name, { lat, lon });
    wheel.show(!!hills || !!bear || R >= least(), -turned());
    if (clear && clear < 1 && !clearing) clearing = requestAnimationFrame(() => { clearing = 0; draw(); });
  }

  /** Around you: how much of the way up to the jump height you have; whole and green once you're there. */
  function jumpRing(j) {
    if (!j?.drive || j.need == null) return "";
    const a = 2 * Math.PI * Math.min(0.9999, j.part), r = 17;
    return `<g class="jh-ring${j.ready ? " ready" : ""}"><circle r="${r}"/>${j.ready ? `<circle r="${r}" class="on"/>` : a > 0.02 ? `<path d="M0 ${-r}A${r} ${r} 0 ${a > Math.PI ? 1 : 0} 1 ${n1(r * Math.sin(a))} ${n1(-r * Math.cos(a))}"/>` : ""}</g>`;
  }
  /** Whether the height there is only estimated: the nearest point nobody measured. */
  function guessed(l) {
    if (!known?.guess?.length) return false;
    const q = fromLatLon({ ...l, r: 1 });
    let near = Infinity, is = false;
    for (const p of hills.points) { const d = (p.x - q.x) ** 2 + (p.y - q.y) ** 2 + (p.z - q.z) ** 2; if (d < near) { near = d; is = p.guess; } }
    return is;
  }
  /** The corners being marked: numbered as clicked, joined in the order they lie around. */
  function corners(list, stand) {
    const at = list.map((c, i) => ({ n: i + 1, s: stand(c) })).filter((c) => c.s.front);
    if (!at.length) return "";
    const mx = at.reduce((a, c) => a + c.s.x, 0) / at.length, my = at.reduce((a, c) => a + c.s.y, 0) / at.length, round = [...at].sort((a, b) => Math.atan2(a.s.y - my, a.s.x - mx) - Math.atan2(b.s.y - my, b.s.x - mx));
    return `<g class="es-pick">${at.length > 1 ? `<path d="M${round.map((c) => `${n1(c.s.x)} ${n1(c.s.y)}`).join("L")}Z"/>` : ""}${at.map((c) => `<g transform="translate(${n1(c.s.x)} ${n1(c.s.y)})"><circle r="10"/><text y="4" text-anchor="middle">${c.n}</text></g>`).join("")}</g>`;
  }

  const guessOn = () => { const g = view.explore ? guessFor(name, view.points, [sx, sy], view.spin) : null; return g?.on ? g : null; };
  /** The estimate as your own map puts it right: land and water you painted, heights you measured, spots that stand on the
   *  ground. Worked out again only when one of these or the way it lies changes. */
  const DRY = ["base", "camp", "city", "cave", "mining"], GROUND = ["sand", "rock", "grass", "leafy", "pines", "palms", "snow", "cave"];
  const isDry = (p) => { const l = p.look?.icons ?? []; return DRY.includes(p.kind) || (p.kind === "mission" && !l.includes("water") && l.some((k) => GROUND.includes(k))); };
  let right1 = { key: "" };
  function righted(g) {
    const spots = view.points.filter(isDry), key = [name, sx, sy, g.turn, numberOf(known), numberOf(painted.dabs), painted.dabs.length, spots.map((p) => p.id + p.kind + Math.round(p.pos.x)).join()].join("|");
    if (right1.key === key) return right1.picture;
    const dabs = withDry(painted.dabs, known, metres), facts = [], add = ([a, o], other) => { const k = groundAt(dabs, { lat: a, lon: o }), w = k ? (k === "edge" ? null : k === "water") : other; if (w != null) facts.push([a, o, w]); };
    for (const d of dabs) if (d[3] === "water" || d[3] === "land") add(d, null);
    // A height at sea level is water only where you said that there is some; well above it, it's land.
    if (known?.sea) for (const [a, o, h] of known.ground) add([a, o], h > 15 ? false : known.water && Math.abs(h) <= 2 ? true : null);
    for (const p of spots) { const l = latLon(p.pos); add([l.lat, l.lon], false); }
    right1 = { key, picture: rightedPicture(name, facts, [sx, sy], g.turn) };
    return right1.picture;
  }
  /** What a place you haven't uncovered may be, by the estimate (guess.js). */
  function maybe(l) {
    if (hills?.at(l) != null || view.lit?.some(([a, o, r]) => apart(l, { lat: a, lon: o }) <= r)) return "";
    const g = guessOn(), kind = g && guessAt(righted(g), l, [sx, sy], g.turn);
    return kind ? `Uncharted, maybe ${kind}` : g ? "Uncharted" : "";
  }
  function panel() {
    const v = view, mine = pin && v.points.find((p) => p.id === pin.id), dabs = withDry(painted.dabs, known, metres);
    const rows = (p) => { const l = latLon(p.pos); return [["Place", fmtLatLon(p.pos)], ["Height", hills?.at(l) == null ? "" : `${guessed(l) ? "≈ " : ""}${height(hills.at(l))}${guessed(l) ? ", estimated" : known.sea ? "" : " over your lowest"}`], ["Ground", { water: "Water", land: "Land", edge: "The water's edge" }[groundAt(dabs, l)] ?? (known?.sea && Math.abs(hills?.at(l) ?? 99) <= 4 ? "Water, at sea level" : p.id === -1 ? maybe(l) : "")], ["From you", v.you ? far(groundM(v.you, p.pos)) : ""], ...(p.deeds ?? [])]; };
    if (drop) { panes.pin("This place", rows({ id: -1, pos: fromLatLon({ ...drop, r: metres }) }), v.placing ? "Put the picture here" : "◎ Set waypoint here", v.beach && !v.placing ? "I'm on the beach, water is here" : ""); pictures.card(null); return; }
    if (mine) { pictures.peek(over?.id === mine.id ? mine : null); if (pin.a) panes.place(mine, v.target, rows(mine), null, holes().some((c) => c.id === mine.id) ? "◗ In 3D" : "", v.looking?.id === mine.id ? v.looking.text : ""); else panes.hide(); return; }
    const p = over && v.points.find((x) => x.id === over.id);
    pictures.card(p && pictures.has(p) ? p : null, p && rows(p), v.looking?.id === p?.id ? v.looking?.text : "");
    if (p && pictures.has(p)) { panes.hide(); return; }
    if (p) { panes.note(p.full, `${KIND_LABEL[p.kind] ?? KIND_LABEL.other}${p.near ? ", about here" : ""}`, rows(p), "Click to fly in"); return; }
    if (!name) { panes.hide(); return; }
    const w = WORLDS[worldOf(name, painted.world)]?.label;
    panes.note(esc(name), `${v.moon ? "Moon" : "Planet"}${w ? `, ${w.toLowerCase()}` : ""}`, [["Spots", v.points.length], ["Explored", v.seen || "nothing yet"], ["Mapping", v.paused ? "paused: type /showlocation" : ""], ["Uncharted", guessOn() ? "estimated look" : ""], ["Radius", v.r ? far(v.r) : ""]], "", onKind ? (v.moon ? "moon" : "planet") : "");
  }

  /** Keeps the pin as a spot of yours and makes it the waypoint. */
  async function keepDrop() {
    const at = drop, id = at && await onPin?.(at.lat, at.lon);
    if (id == null || drop !== at) return;
    drop = null; pin = { id, a: 1 }; draw();
  }

  function stop() { cancelAnimationFrame(flight); flight = going = 0; if (pin) pin.a = 1; }
  /** Flies in to where you are, far off by way of a view from higher up, and stays with you. */
  function toYou() {
    const l = latLon(view.you);
    hand = tail = true;
    travel({ lat: upright(l.lat), lon: l.lon, R: Math.max(R, Math.min(closest(), (metres * 0.45 * least()) / 8000)) }, null, 1700, true);
  }
  /** Flies until this place is in the middle at that size, then calls `then`; `arch`: goes up on a long way. */
  function travel(to, then, took = 1300, arch = false) {
    const here = middle(), from = { ...here, r: 1 }, R0 = R, t0 = backBy(here), o = { x: unproject({ x: W / 2, y: H / 2 }) ? 0 : off.x, y: unproject({ x: W / 2, y: H / 2 }) ? 0 : off.y - R * Math.sin(t0) }, w = apart(from, to), began = performance.now(), end = { ...to, r: 1 };
    cancelAnimationFrame(flight);
    going = to.R > R0 * 1.001 ? -1 : to.R < R0 * 0.999 ? 1 : 0;
    const over1 = arch ? overFlight(1 / R0, 1 / to.R, w, least(), 1 / (WHOLE * least())) : null, time = took + 500 * Math.min(1, w) + 250 * Math.min(4, over1?.up ?? 0);
    const go = (t) => {
      const x = Math.max(0, Math.min(1, (t - began) / time)), e = ease(x);
      const o1 = over1?.at(e);
      R = o1 ? 1 / o1.s : R0 * (to.R / R0) ** e;
      // The closer view leads the way: on the map the ground passes by at an even pace.
      const left = o1 ? o1.left : to.R >= R0 ? (R0 / R) * (1 - e) : 1 - (to.R / R) * e, q = between(from, end, 1 - left);
      lookAt({ lat: upright(q.lat), lon: q.lon }, { x: o.x * (1 - e), y: o.y * (1 - e) });
      flight = 1;
      if (x >= 1) { flight = going = 0; }
      draw();
      if (x < 1) flight = requestAnimationFrame(go); else then?.();
    };
    flight = requestAnimationFrame(go);
  }

  /** `times` as far out; `q`: the point that stays where it is. */
  function zoomTo(times, e) {
    if (cavern.isOpen()) { cavern.zoom(times); return; }
    if (!R || (flight && going && Math.sign(times - 1) === going)) return;
    stop();
    // Zooming out keeps you in the middle while the map stays on you.
    if (e && times < 1) tail = false;
    const q = e && !tail ? on(e) : { x: W / 2, y: H / 2 };
    const p = unproject(q), spot = times < 1 && near(seen, q, 14), centre = middle();
    hand = true;
    R = Math.min(closest(), R / times);
    if (R < LEAVE * least()) {
      R = LEAVE * least(); off = { x: 0, y: 0 }; bear = roll = 0;
      draw();
      onLeave?.({ name, R });
      return;
    }
    // A spot under the pointer stays there to the last metre, and comes to the middle bit by bit.
    if (lean || bear) lookAt(centre);
    if (spot) hold(latLon(spot.p.pos), { x: W / 2 + (spot.x - W / 2) * 0.92, y: H / 2 + (spot.y - H / 2) * 0.92 });
    else if (p && R > WHOLE * least()) hold(p, q);
    draw();
  }

  const near = (list, q, by) => { const d = (m) => Math.hypot(m.x - q.x, m.y - q.y), m = [...list].sort((a, b) => d(a) - d(b))[0]; return m && d(m) < Math.max(by, (m.r ?? 0) + 2) ? m : null; };

  // ---- the pointer: a press that moves turns the planet (or paints), one that doesn't picks what's under it
  let held = null, bare = null;
  let around = null;
  /** Walks around the place in the middle by `by` radians, and leans the ground back by `more`. */
  function walkAround(by, more = 0, c = middle()) {
    tail = false; bear = wrap(bear + by) || 1e-9; steep = Math.max(FLAT, Math.min(SIDE, steep + more)); hand = true;
    lookAt(c);
    if (!bare) bare = requestAnimationFrame(() => { bare = null; draw(); });
  }
  const wheel = makeWheel(el.querySelector(".pl-wheel"), {
    begin: () => { stop(); const c = middle(); return (by, more) => walkAround(by, more, c); },
    can: () => active && !cavern.isOpen(),
    home: () => { stop(); const c = middle(); bear = 0; steep = STEEP; lookAt(c); draw(); },
  });
  /** The place on the ground under a point of the map, on its mountain if it shows one there. */
  function under(q) {
    let a = q, p = unproject(q);
    if (!lean || !hills || !stand1) return p;
    // Down the map from there: the ground that far in front may stand up to this point.
    const c = mid(), l = Math.hypot(q.x - c.x, q.y - c.y) || 1, to = { x: (c.x - q.x) / l, y: (c.y - q.y) / l }, off1 = (d) => { a = { x: q.x + to.x * d, y: q.y + to.y * d }; p = unproject(a); const s = p && stand1(p); return s ? (s.x - q.x) * to.x + (s.y - q.y) * to.y : null; };
    // The nearest ground on the line of sight: from the front, the first that reaches up to it.
    const most = Math.min(l, H * 0.6);
    let far1 = null, was = most;
    for (let d = most; d >= -H * 0.2; d -= 6) { const v = off1(d); if (v == null) break; if (v <= 0) { far1 = d; break; } was = d; }
    if (far1 == null) return unproject(q);
    let near1 = was;
    for (let i = 0; i < 9; i++) { const d = (far1 + near1) / 2, v = off1(d); if (v == null || v <= 0) far1 = d; else near1 = d; }
    off1((far1 + near1) / 2);
    return p ?? unproject(q);
  }
  // On a touch screen a long press is the right button.
  el.addEventListener("contextmenu", (e) => { e.preventDefault(); if (e.pointerType === "touch" && map.contains(e.target) && !painter.on()) { held = around = null; menu(e, on(e)); } });
  map.addEventListener("pointerdown", (e) => {
    const round = !painter.on() && (e.button === 2 || e.shiftKey && !e.button);
    if (e.button && e.button !== 2) return;
    stop(); wheel.stop(); tail = false;
    const q = on(e);
    map.setPointerCapture(e.pointerId);
    if (round) { around = { last: q, c: middle(), q, moved: e.button !== 2 }; hand = true; el.classList.add("dragging"); return; }
    if (painter.on() && !e.button) { hand = true; painter.down(e); return; }
    held = { q, last: q, p: unproject(q), moved: false };
  });
  map.addEventListener("pointermove", (e) => {
    const q = on(e), p = unproject(q);
    const g = held || painter.on() ? p : under(q), h = g && hills?.at(g);
    put("pointer", g ? `${fmtLatLon(fromLatLon({ ...g, r: 1 }))}${h == null ? "" : `, ${guessed(g) ? "≈ " : ""}${height(h)}`}` : "–");
    if (around) { if (!around.moved && Math.hypot(q.x - around.q.x, q.y - around.q.y) < 5) return; around.moved = true; walkAround((q.x - around.last.x) * -0.007, (q.y - around.last.y) * -0.006, around.c); around.last = q; return; }
    painter.move(e);
    if (held) {
      if (!held.moved && Math.hypot(q.x - held.q.x, q.y - held.q.y) < 5) return;
      held.moved = hand = true;
      el.classList.add("dragging");
      if (held.p && p) hold(held.p, q);
      else { const dx = q.x - held.last.x, dy = q.y - held.last.y, c = Math.cos(roll), s = Math.sin(roll); lon = wrap(lon - (sx * (dx * c - dy * s)) / R); lat = upright(lat + (sy * (dy * c + dx * s)) / R); held.p = unproject(q); }
      held.last = q;
      if (!bare) bare = requestAnimationFrame(() => { bare = null; draw(); });
      return;
    }
    const was = over;
    over = painter.on() || view?.moving ? null : (near(seen, q, 12) ?? near(rims, q, 12))?.p ?? null;
    if (over?.id !== was?.id) { map.style.cursor = over ? "pointer" : view?.moving ? "crosshair" : ""; panel(); }
  });
  /** The building under the pointer: its spot and which one of it. */
  const built = (e) => { const b = document.elementsFromPoint(e.clientX, e.clientY).find((x) => map.contains(x) && x.closest(".bl"))?.closest("[data-b]"); return b ? { id: +b.closest(".bl").dataset.id, block: +b.dataset.b } : null; };
  /** Tells the page what the right button was pressed on (explore.js). */
  function menu(e, q) {
    const s = near(seen, q, 14) ?? near(rims, q, 14), b = !s && built(e), g = !s && !b && unproject(q) && under(q);
    if (s || b || g) el.dispatchEvent(new CustomEvent("mapmenu", { bubbles: true, detail: { x: e.clientX, y: e.clientY, ...(s ? { id: s.p.id } : b || { at: { lat: g.lat, lon: wrap(g.lon) } }) } }));
  }
  const up = (e) => {
    const h = held, still = around && !around.moved && e.type === "pointerup" ? around.q : null;
    held = around = null; el.classList.remove("dragging");
    painter.up(e);
    if (still) { menu(e, still); return; }
    if (!h || h.moved || e.type !== "pointerup") return;
    // A spot being moved goes exactly there, also right beside another one.
    if (view?.moving) { const g = h.p && under(h.q); if (g) onMove({ lat: g.lat, lon: wrap(g.lon) }); return; }
    if (view?.corners) { const s = near(seen, h.q, 14), g = !s && h.p && under(h.q); if (s) onCorner({ id: s.p.id }); else if (g) onCorner({ lat: g.lat, lon: wrap(g.lon) }); return; }
    const at0 = near(seen, h.q, 14) ?? near(rims, h.q, 14), base = !at0 && built(e), hit = at0 ?? (base && { p: { id: base.id } }), at = !hit && onPin && h.p && under(h.q), old = at && drop && stand1?.(drop);
    // On the ground: a pin that tells its height; the same place again takes it away.
    if (at && !(old && Math.hypot(old.x - h.q.x, old.y - h.q.y) < 14)) { pin = null; drop = { lat: at.lat, lon: wrap(at.lon) }; hand = true; draw(); return; }
    api.open(hit?.p.id ?? null);
  };
  map.addEventListener("pointerup", up); map.addEventListener("pointercancel", up);
  map.addEventListener("pointerleave", () => { put("pointer", "–"); over = null; painter.leave(); if (view && active) panel(); });
  new ResizeObserver(() => { if (active && view) draw(); }).observe(map);

  const api = {
    draw,
    setActive(x) { if (x !== active) { active = x; if (!x) { stop(); painter.stop(); cavern.close(); clearTimeout(resting); kept.now = ""; held = over = pin = drop = null; } } },
    setNose(h) {
      const had = nose != null;
      nose = h;
      if (!active || !view?.you) return;
      const t = map.querySelector(".gl-nose");
      if (t && h != null) t.setAttribute("transform", `rotate(${n1(noseAngle(latLon(view.you), h))})`); else if (had !== (h != null)) draw();
    },
    /** Comes from the space map, where the planet had this radius and place on the map. */
    arrive(h) { how = h; pin = drop = null; },
    /** Zooms out until the map of space takes over. */
    out() { stop(); pin = drop = null; hand = true; tail = false; travel({ ...middle(), R: LEAVE * least() }, () => { bear = roll = 0; onLeave?.({ name, R }); }, 900); },
    /** Flies in to a spot, which then fades in; null: leaves the one shown. */
    open(i) {
      stop(); drop = null; tail = false;
      const p = view?.points.find((x) => x.id === i);
      pin = p ? { id: i, a: 0 } : null;
      if (!p) { draw(); return; }
      const mine = pin, l = latLon(p.pos);
      hand = true;
      travel({ lat: upright(l.lat), lon: l.lon, R: Math.max(R, Math.min(closest(), (metres * 0.45 * least()) / 8000)) }, () => {
        const t0 = performance.now(), more = (t) => { if (pin !== mine) return; mine.a = Math.max(0.01, Math.min(1, (t - t0) / 600)); flight = mine.a < 1 ? requestAnimationFrame(more) : 0; draw(); };
        flight = requestAnimationFrame(more);
      });
    },
    /** Flies in until an area `wide` metres across fills most of the map. */
    look({ lat, lon }, wide) { stop(); pin = drop = null; tail = false; hand = true; travel({ lat: upright(lat), lon, R: Math.min(closest(), (metres * 0.7 * Math.min(W, H)) / wide) }); },
    zoomTo,
    zoom(by) { if (cavern.isOpen()) { if (by) cavern.zoom(by > 0 ? 0.8 : 1.25); else cavern.home(); return; } if (by) { zoomTo(by > 0 ? 0.5 : 2); return; } stop(); pin = drop = null; hand = tail = false; draw(); },
    /** Turns this place to the front, unless you're looking around yourself. */
    face(pos) { if (pos) home = pos; if (!how && !pin && !drop) { hand = tail = false; if (active) draw(); } },
/** Flies in to you; false: the map doesn't know where you are. */
    follow() { stop(); wheel.stop(); pin = drop = null; if (!view?.you || !R) return false; toYou(); return true; },
  };
  return api;
}
