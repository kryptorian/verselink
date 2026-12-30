// The space map of the Exploration page: a chart of a star system seen from above, or turned and leaned back (camera.js), with stars behind it,
// a net of coordinates and X / Y / Z under everything, counted from the star as /showlocation does.
// It shows only what the player has been to. Planets are little globes, stations and asteroid areas
// drawings that show more the closer you are (artwork.js). The view moves, nothing on it does.
import { markSvg } from "./globe.js";
import { courseSvg } from "./closemap.js";
import { makeDust } from "./dust.js";
import { paintFields, paintDabs, fieldAt, spread } from "./field.js";
import { makePainter, FIELDS } from "./painter.js";
import { globeArt, stationArt, rockStationArt, asteroidArt, nebulaArt } from "./artwork.js";
import { paintSphere, sideOf } from "./sphere.js";
import { makePins } from "./pins.js";
import { solidArt, rocksArt, gateArt } from "./solids.js";
import { camera, SIDE } from "./camera.js";
import { coloursOf } from "./systems.js";
import { paintStar, STAR_R } from "./star.js";
import { hasModel, paintModel } from "./models.js";
import { LAP } from "./hologram.js";
import { headingOf, headingWords, headingArrow, REACH as REACH_PX } from "./heading.js";
import { overFlight, esc, n1, far, ease, ramp, ENTER, paintStars, linePath, namer, makePanel, WHEEL, makeWheel } from "./chartkit.js";
import { ringSvg } from "./people.js";
import { KIND_COLOR, KIND_LABEL, isStation } from "../placekinds.js";

const WIDE = 2e8; // half the map's height from here on out: a star system, not a neighbourhood
const NEAREST = 50, FURTHEST = 1e12; // metres, half the map's height
/** About how far a place reaches, in metres. Everything is drawn in its true size to the rest of the map; what would
 *  be too small to see has a small sign. */
const REACH = { station: 2e3, rockstation: 2e3, gate: 2e4, city: 1e4, planet: 3e5, moon: 2e5, wreck: 150 };
/** How much of the map they fill at most; the models show more the closer you are. */
const most = (kind) => (isStation(kind) || kind === "wreck" ? 1.3 : 0.36);
/** Asteroid areas and nebulas are huge: how far they reach until the player says otherwise. */
const AREA = { asteroids: 1e6, nebula: 1e7 }, SIZES = [1e5, 5e5, 1e6, 5e6, 1e7, 5e7, 1e8, 1e9];
const reach = (p) => (AREA[p.kind] ? p.area || AREA[p.kind] : REACH[p.kind] ?? 5e3);
const holds = (a, p) => Math.hypot(a.pos.x - p.pos.x, a.pos.y - p.pos.y, a.pos.z - p.pos.z) < reach(a);
const STAR = -1; // its number among the places on the map
const SIGHT = 2e5; // metres around a place you have been to that are no longer uncharted
const LEG_M = 5e7; // a longer step of your way was a quantum trip: `ways` has those

/** Coordinates as fine as the net needs them: Gm from afar, km close up. */
function writer(step) {
  const gm = step >= 1e7, digits = gm ? Math.max(2, Math.ceil(9 - Math.log10(step)) + 1) : step >= 1e4 ? 0 : step >= 1e3 ? 1 : 3;
  const one = (v) => { const x = gm ? v / 1e9 : v / 1e3, t = Math.abs(x).toLocaleString("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits }); return `${x < 0 && /[1-9]/.test(t) ? "−" : "+"}${t}`; };
  return { unit: gm ? "Gm" : "km", one, all: (p) => `${one(p.x)} / ${one(p.y)} / ${one(p.z)}` };
}

export function makeChart(el, { onPick, onKind, onSize, onEnter, onPaint, onPicture, onJump, onGalaxy } = {}) {
  el.innerHTML = `<canvas class="ch-stars"></canvas><canvas class="ch-field"></canvas><canvas class="ch-dust"></canvas><div class="ch-map"></div><div class="pp"></div><div class="pt"></div><aside class="ch-info" hidden></aside>${WHEEL}<footer class="ch-bar"><span>Pointer <b data-at="pointer">–</b></span><span>You <b data-at="you">–</b></span><span>One square <b data-at="square">–</b></span></footer>`;
  const map = el.querySelector(".ch-map"), stars = el.querySelector(".ch-stars"), field = el.querySelector(".ch-field"), dusty = el.querySelector(".ch-dust");
  const id = `ch${Math.random().toString(36).slice(2, 8)}`, put = (k, t) => { const b = el.querySelector(`[data-at="${k}"]`); if (b.textContent !== t) b.textContent = t; };
  const panes = makePanel(el.querySelector(".ch-info"), { onPick, onKind, onSize, onPicture, onSolid: (id) => jump(id), onHere: () => jump(pin?.id), onClose: () => { pin = null; draw(); } });
  /** Through a jump point of the map; one whose place isn't known stands only for its route. */
  const jump = (id) => { const p = view?.points.find((x) => x.id === id); if (p) onJump?.(p.guess ? null : id, p.guess ? p.leads : ""); };
  const pictures = makePins(el.querySelector(".pp"));
  const D = () => Math.min(2, devicePixelRatio || 1); // canvas pixels per map pixel
  let W = 900, H = 520, active = false, view = null, cam = null, range = null, picked = null, centre = null, raf = 0, words = writer(1e9);
  let pin = null, flight = 0, going = 0, pull = { at: "", n: 0 }, grip = null; // going: -1 flying in, 1 out; pull: wheel steps on one planet; pin: the place flown to { id, a }, a: how far it has faded in (0 to 1)
  let seen = [], globes = [], over = null, drawn = null; // seen, globes: { x, y, pos, … } as drawn

  let painted = [], cam3 = camera(), leaning = 0, bare = 0, starry = null, colours = coloursOf("");
  let turned = false; // by hand: a small map no longer turns by itself
  /** A small map in 3D looks from the side, so that the way to the waypoint goes to the right and height shows as height. */
  function aside(v, tgt) {
    if (!v.solid) return camera();
    const s = v.sky?.(), w = tgt && v.you ? { x: tgt.pos.x - v.you.x, y: tgt.pos.y - v.you.y } : s?.way ?? s?.came;
    return camera(w && Math.hypot(w.x, w.y) > 1e-9 ? 0.35 - Math.atan2(w.y, w.x) : -0.4, 1.08);
  }
  /** Looks at it from another side. */
  function turn(bear, tip) {
    turned = true;
    cam3 = camera(bear, Math.max(0, Math.min(SIDE, tip)));
    bare ||= requestAnimationFrame(() => { bare = 0; if (active) draw(); });
  }
  /** The same bit by bit. */
  function turnTo(bear, tip) {
    cancelAnimationFrame(leaning);
    const full = Math.PI * 2, b0 = cam3.bear - Math.round((cam3.bear - bear) / full) * full, t0 = cam3.tip, at = performance.now();
    const step = (t) => { const x = Math.min(1, Math.max(0, (t - at) / 650)), e = ease(x); turn(b0 + (bear - b0) * e, t0 + (tip - t0) * e); leaning = x < 1 ? requestAnimationFrame(step) : 0; };
    leaning = requestAnimationFrame(step);
  }
  const wheel = makeWheel(el.querySelector(".pl-wheel"), { begin: () => { cancelAnimationFrame(leaning); return (by, more) => turn(cam3.bear + by, cam3.tip + more); }, can: () => active && !painter.on(), home: () => turnTo(0, 0) });
  const dust = makeDust(dusty, () => active && el.isConnected);
  const painter = makePainter(el.querySelector(".pt"), { what: FIELDS, onPaint, at: (e) => (centre ? spot(e) : null), pxPerRad: () => H / 2 / range, you: () => view?.you, redraw: () => draw(), on3d: () => { wheel.stop(); turnTo(...(cam3.flat ? [-0.4, 1] : [0, 0])); } });
  // Out to the other star systems: beside the paint tools, away while they are open.
  const ways = Object.assign(document.createElement("span"), { className: "ch-ways" });
  el.querySelector(".pt").append(ways);
  ways.addEventListener("click", (e) => { const b = e.target.closest("button"); if (!b) return; e.stopPropagation(); if (b.dataset.to) onJump?.(null, b.dataset.to); else onGalaxy?.(); });
  const px = (p) => { const k = H / 2 / range, q = cam3.to(p.x - centre.x, p.y - centre.y, (p.z ?? centre.z ?? 0) - (centre.z ?? 0)); return { x: W / 2 + q.x * k, y: H / 2 - q.y * k, d: q.d * k }; };
  /** The middle of the map that shows a place so many pixels right of and under it, `k` pixels per metre. */
  const placed = (pos, right, down, k, z = pos.z ?? 0) => { const p = cam3.plane(right / k, -down / k - ((pos.z ?? 0) - z) * Math.sin(cam3.tip)); return { x: pos.x - p.x, y: pos.y - p.y, z }; };
  /** The way to the star from a place, but always a bit from above, so everything has a light side. */
  const sunAt = (p) => { const l = Math.hypot(p.x, p.y); return l ? [(-p.x / l) * 0.78, (-p.y / l) * 0.78, 0.62] : [0.5, 0.6, 0.62]; };
  const spot = (e) => { const b = map.getBoundingClientRect(), k = (range * 2) / H, p = cam3.plane((e.clientX - b.left - W / 2) * k, -(e.clientY - b.top - H / 2) * k); return { x: centre.x + p.x, y: centre.y + p.y, z: centre.z ?? 0 }; };
  const on = (e) => { const b = map.getBoundingClientRect(); return { x: e.clientX - b.left, y: e.clientY - b.top }; };
  const near = (list, e, by) => { const q = on(e), d = (m) => Math.hypot(m.x - q.x, m.y - q.y); const m = [...list].sort((a, b) => d(a) - d(b))[0]; return m && d(m) < Math.max(by, (m.r ?? 0) + 2) ? m : null; };

  function size() {
    const b = map.getBoundingClientRect();
    if (!b.width || !b.height || (Math.abs(b.width - W) < 1 && Math.abs(b.height - H) < 1 && drawn)) return;
    [W, H] = [b.width, b.height];
    [field.width, field.height] = [W, H].map((v) => Math.round(v * D()));
    field.style.height = dusty.style.height = `${map.offsetHeight}px`; // not H: the page may be scaled
    map.innerHTML = "";
    starry = null;
  }
  /** Paints the models. The light that wanders over a hologram moves on without drawing the rest of the map again,
   *  also when Windows has animations off; only the app's own Animations setting stops it. */
  const under = document.createElement("canvas"); let glowing = 0, round1 = 0;
  function glow(solids, cam, system) {
    clearTimeout(glowing); const mine = ++round1;
    if (!solids.length) return;
    const c = field.getContext("2d"), moving = solids.some((m) => isStation(m.kind)) && localStorage.getItem("scdash.motion") !== "off", paint = () => { const t = moving ? (performance.now() / 1000) % LAP : 0; for (const m of solids) paintModel(c, m, cam, m.sun, D(), system, colours.gate[1], t); };
    if (moving) {
      [under.width, under.height] = [field.width, field.height]; under.getContext("2d").drawImage(field, 0, 0);
      const on = () => { glowing = setTimeout(() => requestAnimationFrame(() => {
        if (mine !== round1 || !active || !el.isConnected || !el.offsetParent || under.width !== field.width) return;
        c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.clearRect(0, 0, field.width, field.height); c.drawImage(under, 0, 0); c.restore();
        paint(); on();
      }), 60); };
      on();
    }
    paint();
  }
  /** A comfortable range by itself: your way to the waypoint, else the next two minutes, else the spots around. */
  function fitting(v, tgt) {
    if (picked) return picked;
    const d = (p) => Math.hypot(p.x - centre.x, p.y - centre.y), others = v.points.map((p) => d(p.pos)).filter((m) => m > 1).sort((a, b) => a - b), s = v.sky?.();
    // A small map beside other things: you and the waypoint at its two ends, else the closest places around you.
    if (v.mini && !v.fit?.length && v.you) {
      const wide1 = (p) => { const q = cam3.to(p.x - centre.x, p.y - centre.y, (p.z ?? 0) - (centre.z ?? 0)); return Math.max(Math.abs(q.y), (Math.abs(q.x) * H) / W); }, all = [...(v.bodies ?? []), ...v.points].map((p) => wide1(p.pos)).filter((m) => m > 1e4).sort((a, b) => a - b);
      const m = tgt ? Math.max(wide1(tgt.pos) * 1.45, wide1({ ...tgt.pos, z: v.you.z }) * 1.2, wide1(v.you) * 1.45, 500) : (all[1] ?? all[0] ?? 1e6) * 1.35;
      return range && m <= range && m > range * 0.6 ? range : Math.max(NEAREST, m * 1.05);
    }
    const need = Math.max(NEAREST, 1.25 * (v.fit?.length ? Math.max(...v.fit.map(d)) : tgt && v.you ? d(tgt.pos) : s ? Math.max(5000, s.speed * 120) : others[2] ?? others.at(-1) ?? 1500));
    // Keeps the scale while it still fits, so it doesn't change all the time.
    return range && need <= range && need > range * 0.28 ? range : need * 1.3;
  }

  /** What shows half way between you and the waypoint, at your own height: there lies the net. */
  function between(you, to) {
    const m = mean([you, to]), z = you.z ?? 0, p = cam3.plane(0, (m.z - z) * Math.sin(cam3.tip));
    return { x: m.x + p.x, y: m.y + p.y, z };
  }

  function whole(v) {
    cam = { x: 0, y: 0, z: 0 };
    const all = [...(v.bodies ?? []), ...v.points, ...(v.you ? [{ pos: v.you }] : [])];
    // Names need room under the lowest and beside the outermost.
    picked = Math.max(all.length ? 1e9 : 2e10, ...all.map((b) => { const q = cam3.to(b.pos.x, b.pos.y, b.pos.z); return Math.max(Math.abs(q.y) * 1.14, (Math.abs(q.x) * 1.14 * H) / W); }));
  }

  function draw(v = view) {
    if (view && v !== view && v?.space && v.name !== view.name) { cam = picked = range = pin = null; stop(); painter.stop(); }
    view = v;
    if (!v || !active) return;
    size();
    if (painter.on() && !cam3.flat) { wheel.stop(); cancelAnimationFrame(leaning); cam3 = camera(); } // painting is from above
    if (starry !== v.name) { starry = v.name; colours = coloursOf(v.name); paintStars(el, stars, v.name); el.style.setProperty("--nebula", colours.tint); }
    wheel.show(!painter.on(), -cam3.bear);
    const tgt = v.points.find((p) => p.id === v.target) ?? v.goal;
    if (!cam && !v.fit?.length && !v.you && !tgt) whole(v);
    if (v.mini && !turned) cam3 = aside(v, tgt);
    centre = cam ?? (v.fit?.length ? mean(v.fit) : v.mini && v.you && tgt ? between(v.you, tgt.pos) : v.you ?? tgt.pos);
    range = fitting(v, tgt);
    const k = H / 2 / range, wide = range > WIDE, close = Math.max(0, Math.min(1, (Math.log10(5e10) - Math.log10(range)) / 6));
    const room = 80 / k / Math.sqrt(Math.cos(cam3.tip)), step = [1, 2, 5, 10].map((m) => m * 10 ** Math.floor(Math.log10(room))).find((m) => m >= room);
    words = writer(step);
    const line2 = (qs) => linePath(qs, W, H), line = (ps) => line2(ps.map(px));
    const inside = (s, by = 0) => s.x > -by && s.x < W + by && s.y > -by && s.y < H + by;

    // ---- the net: lines at round coordinates, the numbers along the edges
    let net = "", axes = "", ticks = "";
    const every = [1, 2, 5, 10].find((n) => n * step * k > Math.max(...[-1, 1].map((d) => words.one(centre.x + (d * W) / 2 / k).length)) * 7.4 + 14) ?? 10;
    const [dx, dy] = spread({ cam: cam3, W, H, k }), flat = cam3.flat;
    /** A line of the net, all across the map. */
    const across = (a, b) => (flat ? "" : line([a, b]));
    for (let i = Math.ceil((centre.x - dx) / step); i * step <= centre.x + dx; i++) {
      const x = n1(px({ x: i * step, y: 0 }).x), l = across({ x: i * step, y: centre.y - dy }, { x: i * step, y: centre.y + dy }) || `M${x} 0V${H}`;
      if (i) net += l; else axes += l;
      if (flat && x > 74 && x < W - 190 && i % every === 0) ticks += `<text x="${x}" y="${H - 8}" text-anchor="middle">${words.one(i * step)}</text>`;
    }
    for (let i = Math.ceil((centre.y - dy) / step); i * step <= centre.y + dy; i++) {
      const y = n1(px({ x: 0, y: i * step }).y), l = across({ x: centre.x - dx, y: i * step }, { x: centre.x + dx, y: i * step }) || `M0 ${y}H${W}`;
      if (i) net += l; else axes += l;
      if (flat && y > 36 && y < H - 24) ticks += `<text x="8" y="${+y - 4}">${words.one(i * step)}</text>`;
    }

    // ---- planets first, then what stands around them, then the names where there's room
    const sun = px({ x: 0, y: 0, z: 0 }), sunR = Math.max(5, STAR_R * k), sunSeen = inside(sun, Math.max(20, sunR * 2.3)), ring = new Map(), taken = [], bodies = [];
    /** Beside the planet it would hide behind, on the side where it really is, so zooming in doesn't move it
     *  around the planet: { x, y } there, else null. Several on one side spread out. */
    const beside = (s) => {
      const p = bodies.find((o) => !o.guest && o.r > (o.b.r || 3e5) * k * 1.3 && Math.hypot(o.x - s.x, o.y - s.y) < o.r + 10);
      if (!p) return null;
      const used = ring.get(p) ?? [], real = Math.hypot(s.x - p.x, s.y - p.y) > 1e-6 ? Math.atan2(s.y - p.y, s.x - p.x) : -0.6;
      const apart = (a, b) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b))), n = used.length, out = p.r + 10 + 9 * Math.floor(n / 6);
      // From its own side outwards: 0, +10°, -10°, +20° …
      let a = real;
      for (let i = 1; i < 36 && used.slice(6 * Math.floor(n / 6)).some((u) => apart(u, a) < 1.02); i++) a = real + (i % 2 ? 1 : -1) * Math.ceil(i / 2) * 0.175;
      ring.set(p, [...used, a]);
      return { x: p.x + Math.cos(a) * out, y: p.y + Math.sin(a) * out };
    };
    for (const { b, moon, s } of (v.bodies ?? []).map((b) => ({ b, moon: b.moon, s: px(b.pos) })).sort((x, y) => x.moon - y.moon)) {
      const at = beside(s), r = Math.min(1e5, Math.max((at ? 2.4 : moon ? 2.8 : 4.6) + (at ? 1.5 : 3) * close, (b.r || 3e5) * k));
      bodies.push({ ...(at ?? s), r, guest: !!at, moon, b, pos: b.pos });
    }
    const least = Math.min(W, H), paint1 = (kind) => (kind === "nebula" ? colours.mark : KIND_COLOR[kind]);
    // From afar an area stands for the places inside it; its name says how many.
    painted = [...(v.paint?.dabs ?? []), ...painter.dabs()];
    const small = v.points.filter((p) => AREA[p.kind] && reach(p) * k < 24), inner = new Map();
    for (const p of v.points) { const o = !AREA[p.kind] && p.id !== v.target && p.id !== pin?.id && small.find((a) => holds(a, p)); if (o) inner.set(p, o.id); }
    const spots = v.points.filter((p) => !inner.has(p)).map((p) => ({ p, s: px(p.pos) })).filter((m) => inside(m.s, AREA[m.p.kind] ? reach(m.p) * k : 0)).sort((a, b) => (b.p.id === v.target) - (a.p.id === v.target)).map(({ p, s: real }) => {
      const s = beside(real) ?? real, soft = !!AREA[p.kind], shaped = soft && fieldAt(painted, p.pos) === p.kind, all = reach(p) * k; // shaped: painted, so no round guess
      const small = (soft ? 7 : p.kind === "planet" ? 4.6 : p.kind === "moon" ? 2.6 : p.kind === "station" ? 3.4 : p.kind === "rockstation" ? 4 : p.kind === "gate" ? 5 : 5) + (isStation(p.kind) ? 1.6 : 3) * Math.min(1, 2 * close);
      const full = shaped ? small : soft ? Math.max(small, Math.min(all, least)) : Math.min(most(p.kind) * least, REACH[p.kind] ? Math.max(small, all) : small + 6 * close);
      // Big on the map, an area's drawing gives way to the rocks or clouds behind everything (field.js).
      const deep = soft && !shaped ? Math.max(0, Math.min(1, (all / least - 0.4) / 0.6)) : 0;
      // Flown to: small on the way, then it fades in.
      const a = pin?.id === p.id ? pin.a : 1, r = a < 0.5 ? small : full, drawn1 = soft ? (r < 30 ? r * 0.8 : 5) : r;
      // Its picture: over the usual sign, or beside a drawing that says more (a station, a planet).
      const pic = pictures.has(p) ? { r: 12 + 10 * Math.min(1, 2 * close) } : null, aside = pic && ["station", "rockstation", "planet", "moon", "gate", "wreck"].includes(p.kind) && drawn1 > 8 ? (drawn1 + pic.r + 3) * 0.72 : 0, mid = pic && !aside ? Math.max(drawn1, pic.r) : drawn1;
      if (pic) pic.s = { x: s.x + aside, y: s.y - aside };
      taken.push([s.x - mid, s.y - mid, s.x + mid, s.y + mid]);
      if (aside) taken.push([pic.s.x - pic.r, pic.s.y - pic.r, pic.s.x + pic.r, pic.s.y + pic.r]);
      if (pic && pictures.icons(p, pic.r)) taken.push([pic.s.x - 30, pic.s.y + pic.r, pic.s.x + 30, pic.s.y + pic.r + 20]);
      return { p, s, real, soft, all, deep, small, full, a, r, mid, pic, aside, on: p.id === v.target };
    });
    for (const o of bodies) taken.push([o.x - o.r, o.y - o.r, o.x + o.r, o.y + o.r]);
    if (sunSeen) { const r = Math.max(11, sunR); taken.push([sun.x - r, sun.y - r, sun.x + r, sun.y + r]); }
    const me = v.you && !v.fit ? px(v.you) : null;
    if (me && inside(me)) taken.push([me.x - 11, me.y - 11, me.x + 11, me.y + 11]);
    const sky0 = v.fit?.length ? null : v.sky?.() ?? null, head = me ? headingOf(v, sky0, tgt) : null;
    const arrow = headingArrow(head, me, (w) => cam3.to(w.x, w.y, w.z ?? 0), head?.pos ? px(head.pos) : null);
    if (me && inside(me)) taken.push(...arrow.boxes);
    const roomy = W > 560 && range < 6e9; // from afar the numbers on the net and the panel do
    const write = namer(taken, W, H, range > 6e9 ? 6.4 : 7.4), name = (x, y, r, text, pos, cls) => write(x, y, r, text, roomy && pos ? words.all(pos) : "", cls);
    const myName = me && inside(me) ? name(me.x, me.y, 11, `You${headingWords(head)}`, v.you, `you ${head?.state ?? ""}`) : "";
    // Close up a planet is the same ball as on its own map (planet.js), and the net makes room for it.
    const balls = []; let calm = 1 - ramp(0.15, ENTER, Math.max(0, ...bodies.filter((o) => inside(o, o.r)).map((o) => o.r / least)));
    // Leaned back: how far over or under the net a place is, as a thin line down to it.
    let stems = "";
    const stem = (pos, s) => { if (cam3.tip < 0.1) return; const f = px({ x: pos.x, y: pos.y, z: centre.z ?? 0 }); if (Math.abs(f.y - s.y) < 14 || Math.abs(f.y - s.y) > 3e4) return; stems += `<path d="${line2([s, f])}"/><circle cx="${n1(f.x)}" cy="${n1(f.y)}" r="2"/>`; };
    const solids = []; // models on the canvas (models.js)
    let goalRing = "", orbits = "", planets = "", areas = "", marks = "";
    for (const o of bodies) {
      const { b, x, y, r } = o, n = esc(b.name), count = b.spots ?? 0, orbit = Math.hypot(b.pos.x, b.pos.y) * k, hub = px({ x: 0, y: 0, z: b.pos.z });
      if (!o.guest && !o.moon && wide && orbit < 2e4) orbits += `<ellipse cx="${n1(hub.x)}" cy="${n1(hub.y)}" rx="${n1(orbit)}" ry="${n1(orbit * Math.cos(cam3.tip))}"/>`;
      if (!o.guest) stem(b.pos, o);
      if (!inside(o, r)) continue;
      const ball = ramp(14, 30, r), sun2 = Math.atan2(sun.y - y, sun.x - x);
      // Turned with the map, until it is about to have the map to itself (planet.js).
      const loose = flat ? 0 : 1 - ramp(0.1, 0.36, r / least), side = sideOf(b.name), away = (Math.hypot(b.pos.x, b.pos.y, b.pos.z ?? 0) * k) || 1;
      if (ball) balls.push({ x, y, r, name: b.name, face: { lat: side.lat - cam3.tip * 0.5 * loose, lon: side.lon - cam3.bear * loose }, sun: sun2, front: 0.72 + 0.8 * loose * ((sun.d - px(b.pos).d) / away), alpha: ball, open: 1 - ramp(0.1, 0.36, r / least), world: b.world });
      const aim = v.goal?.body === b.name, text = `${aim ? "◎ " : ""}${aim ? v.goal.label : n}${count && !aim ? ` · ${count}` : ""}`;
      if (aim) goalRing = `<circle cx="${n1(x)}" cy="${n1(y)}" r="${n1(r + 6)}" class="ch-aim"/>`;
      planets += `<g class="cm-planet globe" data-body="${n}"><title>${n}: ${count} spot${count === 1 ? "" : "s"}. Click to open it</title><g transform="translate(${n1(x)} ${n1(y)})"><circle r="${n1(Math.max(o.guest ? 7 : 12, r))}" class="gl-hit"/>${ball < 1 ? `<g opacity="${(1 - ball).toFixed(2)}">${globeArt(b.name, r, sun2, id)}</g>` : ""}</g>${name(x, y, r, text, b.pos)}</g>`;
    }
    for (const { p, s, real, soft, all, deep, small, full, a, r, mid, pic, aside, on } of spots) {
      const count = [...inner.values()].filter((i) => i === p.id).length;
      const at = `translate(${n1(s.x)} ${n1(s.y)})`, label = name(s.x, s.y, on || p.near ? mid + 5 : mid, `${on ? "◎ " : ""}${pin?.id === p.id ? p.full : p.label}${count ? ` · ${count}` : ""}`, p.guess ? null : p.pos, on ? "on" : "");
      const both = (f) => (a < 1 ? `<g opacity="${(1 - a).toFixed(2)}">${f(small)}</g>` : "") + (a > 0 ? `<g opacity="${a.toFixed(2)}">${f(full)}</g>` : "");
      const sun3 = sunAt(p.pos), sign = (q) => `<g transform="scale(${(q / 12.5).toFixed(2)})">${markSvg({ p: { ...p, num: 0 }, s: { x: 0, y: 0 } }, null)}</g>`;
      // From some size on it is a solid thing with sides.
      const built = full > 18 && a > 0 && hasModel(p.kind, `${p.id}${p.name}`, () => { if (active) draw(); });
      if (built && inside(s, full)) solids.push({ id: p.id, kind: p.kind, name: `${p.id}${p.name}`, x: s.x, y: s.y, r: full, alpha: a * ramp(18, 26, full), sun: sun3 });
      const solid = (f) => (q) => { const s = ramp(18, 26, q); if (built && q === full) return s < 1 ? `<g opacity="${(1 - s).toFixed(2)}">${f(q)}</g>` : ""; return `${s < 1 ? `<g opacity="${(1 - s).toFixed(2)}">${f(q)}</g>` : ""}${s ? `<g opacity="${s.toFixed(2)}">${solidArt(p.kind, `${p.id}${p.name}`, q, cam3, sun3)}</g>` : ""}`; };
      const art = { asteroids: (q) => (q < 30 ? asteroidArt : rocksArt)(`${p.id}${p.name}`, q, cam3, sun3), nebula: (q) => nebulaArt(`${p.id}${p.name}`, q, id, colours.nebula, cam3), station: solid((q) => stationArt(p.name, q, KIND_COLOR.station)), rockstation: solid((q) => rockStationArt(q, KIND_COLOR.station)), wreck: solid(sign), gate: (q) => gateArt(`${p.id}${p.name}`, q, cam3, colours.gate, `${id}g${p.id}${q > small ? "f" : ""}`), planet: (q) => globeArt(p.name, q, Math.atan2(sun.y - s.y, sun.x - s.x), `${id}p${p.id}${q > small ? "f" : ""}`) };
      if (soft) areas += `<g class="cm-area" transform="${at}">${deep < 1 ? `<g opacity="${(1 - deep).toFixed(2)}">${both(art[p.kind])}</g>` : ""}${deep && all < 2e4 ? `<circle r="${n1(all)}" class="ch-edge" stroke="${paint1(p.kind)}"/>` : ""}</g>`;
      if (!inside(s)) continue;
      if (s === real) stem(p.pos, s);
      const icon = soft ? `<circle r="2.2" fill="${paint1(p.kind)}"/>` : both(art[p.kind === "moon" ? "planet" : p.kind] ?? sign);
      marks += `<g class="gl-mark art${on ? " on" : ""}${v.find && !p.look?.icons?.includes(v.find) ? " off" : ""}" data-id="${p.id}"><title>${p.title}</title><g transform="${at}"><circle r="${n1(Math.max(11, mid))}" class="gl-hit"/>${on ? `<circle r="${n1(mid + 5)}" class="gl-ring"/>` : p.near ? `<circle r="${n1(r + 4)}" class="cm-about"/>` : ""}${icon}${soft ? "" : ringSvg(p.who, on ? mid + 5 : mid)}${aside ? `<circle cx="${n1(aside)}" cy="${n1(-aside)}" r="${n1(pic.r)}" class="gl-hit"/>` : ""}</g>${label}</g>`;
    }
    for (const m of solids) calm = Math.min(calm, 1 - 0.85 * ramp(0.3, 0.7, m.r / least)); // no lines across a big model
    // Last: the star is easy to tell without its name, which is its system's.
    const sunName = v.name.match(/\((.+)\)/)?.[1] ?? "Star", starName = sunSeen && inside(sun) ? name(sun.x, sun.y, Math.max(9, sunR), esc(sunName), { x: 0, y: 0, z: 0 }, "star") : "";
    const behind = spots.filter((m) => m.deep > 0).map((m) => ({ id: m.p.id, name: m.p.name, kind: m.p.kind, pos: m.p.pos, size: reach(m.p), alpha: m.deep * m.a }));
    if (sunSeen || solids.length || behind.length || balls.length || painted.length || field.dataset.on) {
      const c = field.getContext("2d"), d = D(), sight = { x: centre.x, y: centre.y, W, H, k, cam: cam3, sun: sunAt(centre), colours };
      c.setTransform(d, 0, 0, d, 0, 0);
      paintFields(c, sight, behind);
      paintDabs(c, sight, painted);
      if (sunSeen) paintStar(c, { ...sun, r: sunR, system: v.name });
      for (const b of balls) if (!paintSphere(c, { ...b, W, H, d })) planets = `<g transform="translate(${n1(b.x)} ${n1(b.y)})" opacity="${b.alpha.toFixed(2)}">${globeArt(b.name, b.r, b.sun, id)}</g>${planets}`;
    }
    glow(solids, cam3, v.name);
    field.dataset.on = sunSeen || solids.length || behind.length || balls.length || painted.length ? "1" : "";
    seen = spots.filter((m) => inside(m.s)).map((m) => ({ x: m.s.x, y: m.s.y, r: m.mid, pos: m.p.pos, p: m.p }));
    const shots = spots.filter((m) => m.pic && inside(m.s)).map((m) => ({ p: m.p, ...m.pic, aside: m.aside }));
    for (const m of shots) if (m.aside) seen.push({ ...m.s, r: m.r, pos: m.p.pos, p: m.p });
    pictures.draw(shots, { W, H, target: v.target, find: v.find });
    globes = bodies;

    // ---- your ways, and you
    const steps = [];
    for (const p of v.path ?? []) { if (steps.length && Math.hypot(p.x - steps.at(-1).at(-1).x, p.y - steps.at(-1).at(-1).y) < LEG_M) steps.at(-1).push(p); else steps.push([p]); }
    const seenWay = (w) => { if (!w) return w; const q = cam3.to(w.x, w.y, w.z ?? 0); return { ...w, x: q.x, y: q.y }; }, sky = sky0 && { ...sky0, way: seenWay(sky0.way) }, way = seenWay(head?.way), nose = way ? (Math.atan2(way.x, way.y) * 180) / Math.PI : null;
    const uncharted = haze(v, k, calm).filter(({ x, y }) => { const box = [x - 44, y - 12, x + 44, y + 4]; return box[0] > 2 && box[2] < W - 2 && box[1] > 26 && box[3] < H - 24 && !taken.some((t) => box[0] < t[2] && box[2] > t[0] && box[1] < t[3] && box[3] > t[1]); });
    /** Leaned back: the way to the waypoint over the net at your height, then up or down to it, and how steep that is. */
    const rise = () => {
      if (!tgt || !v.you || v.qt || v.fit?.length || cam3.tip < 0.1) return "";
      const d = ["x", "y", "z"].map((a) => (tgt.pos[a] ?? 0) - (v.you[a] ?? 0)), deg = (z, l) => (Math.atan2(z, l) * 180) / Math.PI, e = deg(d[2], Math.hypot(d[0], d[1]));
      const w = head?.sure && !head.quantum ? head.way : null, by = w && v.turn3 ? v.turn3.up : w ? e - deg(w.z ?? 0, Math.hypot(w.x, w.y)) : e, n = Math.round(Math.abs(by)), up = by > 0;
      const say = n < 3 ? (w ? "Height is right" : "Level with you") : w && v.turn3 ? `Look ${up ? "up" : "down"} ${n}°` : w ? `Aim ${n}° ${up ? "higher" : "lower"}` : `${n}° ${up ? "above" : "below"} you`;
      const foot = { x: tgt.pos.x, y: tgt.pos.y, z: v.you.z ?? 0 }, col = n < 3 ? "ok" : "off";
      return `<g class="ch-rise"><path d="${line([v.you, foot])}" class="floor"/><path d="${line([foot, tgt.pos])}" class="pole"/></g><text x="${v.mini ? 10 : n1(W / 2)}" y="${v.mini ? 22 : H - 34}" text-anchor="${v.mini ? "start" : "middle"}" class="ch-look ${col}">${n < 3 ? "✓" : up ? "▲" : "▼"} ${say}</text>`;
    };
    /** The waypoint beyond the edge of the map: where it is and how far. */
    const pointer = () => {
      const s = tgt && !v.fit?.length ? px(tgt.pos) : null;
      if (!s || inside(s)) return tgt && s && v.goal && !v.goal.body ? `<circle cx="${n1(s.x)}" cy="${n1(s.y)}" r="9" class="ch-aim"/><text x="${n1(s.x)}" y="${n1(s.y + 24)}" text-anchor="middle" class="ch-name on">◎ ${v.goal.label}</text>` : "";
      const dx = s.x - W / 2, dy = s.y - H / 2, f = Math.min((W / 2 - 16) / Math.max(1e-6, Math.abs(dx)), (H / 2 - 34) / Math.max(1e-6, Math.abs(dy))), x = W / 2 + dx * f, y = H / 2 + dy * f;
      const side = x < W * 0.3 ? "start" : x > W * 0.7 ? "end" : "middle";
      return `<g class="ch-goal"><path d="M0 -11L9 7L0 3L-9 7Z" transform="translate(${n1(x)} ${n1(y)}) rotate(${n1((Math.atan2(dx, -dy) * 180) / Math.PI)})"/><text x="${n1(x)}" y="${n1(y < H / 2 ? y + 26 : y - 18)}" text-anchor="${side}" class="ch-name on">◎ ${tgt.label}${v.you ? ` ${far(Math.hypot(...["x", "y", "z"].map((a) => (tgt.pos[a] ?? 0) - (v.you[a] ?? 0))))}` : ""}</text></g>`;
    };
    map.innerHTML = `<svg viewBox="0 0 ${W} ${H}" class="ch-svg${range > 6e9 ? " afar" : ""}" role="img" aria-label="Space map seen from ${flat ? "above" : "the side"}, one square is ${far(step)}">
      <g opacity="${calm.toFixed(2)}"><path d="${net}" class="ch-net"/><path d="${axes}" class="ch-axis"/><g class="ch-orbit">${orbits}</g></g><g class="ch-stem">${stems}</g>${uncharted.map((t) => `<text class="ch-dark" x="${n1(t.x)}" y="${n1(t.y)}" text-anchor="middle" opacity="${t.a.toFixed(2)}">Uncharted</text>`).join("")}
      ${sunSeen ? `<g class="gl-mark art" data-id="${STAR}"><title>${esc(sunName)}, the star. Click to fly in</title><circle cx="${n1(sun.x)}" cy="${n1(sun.y)}" r="${n1(Math.max(13, sunR))}" class="gl-hit"/>${starName}</g>` : ""}
      ${(v.ways ?? []).map((w) => `<path d="${line(w)}" class="cm-jump"/>`).join("")}${areas}
      ${v.legs?.length > 1 ? `<path d="${line(v.legs)}" class="mp-leg"/>` : ""}
      ${steps.map((s) => `<path d="${line(s)}" class="mp-path"/>${wide ? "" : s.map((p) => { const q = px(p); return `<circle cx="${n1(q.x)}" cy="${n1(q.y)}" r="2.6" class="mp-dot"/>`; }).join("")}`).join("")}
      ${v.crumbs?.length ? `<path d="${line(v.you ? [...v.crumbs, v.you] : v.crumbs)}" class="mp-guess"/>` : ""}
      ${tgt && v.you && !v.qt ? `<path d="${line([v.you, tgt.pos])}" class="gl-way"/>` : ""}
      ${v.qt?.pos ? `<path d="${line([v.qt.from, v.qt.to])}" class="cm-jump now"/><path d="${line([v.qt.from, v.qt.pos])}" class="cm-jump done"/>` : ""}
      ${planets}${me && sky ? courseSvg(sky, me, k, Math.max(W, H) * 1.5, REACH_PX) : ""}${marks}${goalRing}${rise()}${pointer()}
      <g class="ch-tick" opacity="${calm.toFixed(2)}">${ticks}${flat ? `<text x="${W - 128}" y="${H - 8}" text-anchor="end" class="u">X / Y, ${words.unit}</text>` : ""}</g>
      ${me && inside(me, 90) ? arrow.svg : ""}
      ${me && inside(me, 20) ? `<g class="gl-you" transform="translate(${n1(me.x)} ${n1(me.y)})"><title>You</title><circle r="11" class="gl-pulse"/>${nose == null ? '<circle r="4" class="gl-dot"/>' : `<path class="gl-nose" d="M0 -9.5 L6.5 7 L0 3.5 L-6.5 7 Z" transform="rotate(${n1(nose)})"/>`}</g>${myName}` : ""}
      <circle class="pt-brush" r="0"/></svg>`;
    const out = `<button type="button" class="btn small" title="Every star system you know, and the jump routes between them">✦ Galaxy</button>${(v.jumps ?? []).map((s) => `<button type="button" class="btn small" data-to="${esc(s)}" title="Fly through the jump point to ${esc(s)}">→ ${esc(s)}</button>`).join("")}`;
    if (ways.dataset.key !== out) { ways.dataset.key = out; ways.innerHTML = out; }
    painter.ring(map.querySelector(".pt-brush"));
    painter.state({ name: v.name, undo: v.paint?.undo, any: !!v.paint?.dabs.length, heights: true, solid: !flat });
    put("you", v.you ? `${words.all(v.you)} ${words.unit}` : "not known here");
    put("square", far(step));
    panel();
    drawn = { x: v.you?.x, y: v.you?.y };
    if (sky?.speed > 0 && !raf) raf = requestAnimationFrame(go);
  }

  /** Dust over all of space but where you've been and the ways between; gives where to write "Uncharted". */
  function haze(v, k, alpha) {
    const least = (60 + 24 * Math.min(1, Math.max(0, (10.7 - Math.log10(range)) / 3))) * Math.max(0.7, Math.min(1.1, Math.min(W, H) / 520)), at = (key, pos, m, more = 0) => ({ key, ...px(pos), r: Math.max(least, m * k + more) });
    const places = [at("star", { x: 0, y: 0, z: 0 }, STAR_R, least), ...(v.bodies ?? []).map((b) => at(b.name, b.pos, b.r || 3e5, least)), ...v.points.filter((p) => !p.guess).map((p) => at(p.id, p.pos, AREA[p.kind] ? reach(p) * 1.3 : SIGHT))];
    for (const o of globes) places.push({ key: o.b.name, x: o.x, y: o.y, r: o.r + least * 0.7 }); // some stand beside a planet
    for (const [i, p] of (v.path ?? []).entries()) places.push(at(`step ${i}`, p, SIGHT));
    if (v.you) places.push(at("you", v.you, SIGHT));
    for (const d of painted) if (d[3]) places.push({ key: `dab ${d[0]} ${d[1]}`, ...px({ x: d[0], y: d[1] }), r: Math.max(least * 0.5, d[2] * k * 1.3) });
    const ways = new Map(), keys = [], way = (a, b, key) => { keys.push(key); const q = [px(a), px(b)]; ways.set(q.map((s) => `${Math.round(s.x / 6)} ${Math.round(s.y / 6)}`).sort().join("|"), { key, a: q[0], b: q[1], r: Math.max(least * 0.5, SIGHT * k) }); };
    for (const [a, b] of v.ways ?? []) way(a, b, `${a.x} ${a.y} ${b.x} ${b.y}`);
    if (v.qt?.pos) way(v.qt.from, v.qt.pos, "trip");
    dust.paint({ system: v.name, x: centre.x, y: centre.y, W, H, k, alpha, cam: cam3, colours, places, ways: [...ways.values()], keys });
    return dust.labels();
  }

  /** What the pointer is on, else where the quantum trip or the waypoint is: its coordinates and how far. */
  function panel() {
    const v = view, qt = v.qt, tgt = v.points.find((p) => p.id === v.target) ?? v.goal, mine = pin && v.points.find((p) => p.id === pin.id);
    const xyz = (pos) => ["x", "y", "z"].map((a) => [a.toUpperCase(), `${words.one(pos[a])} ${words.unit}`]);
    const away = (pos) => ["From you", v.you ? far(Math.hypot(pos.x - v.you.x, pos.y - v.you.y, pos.z - v.you.z)) : ""];
    if (mine?.guess) {
      pictures.card(null);
      if (!pin.a) panes.hide(); else panes.pin(mine.full, [["Its place", "not known yet"], ["Leads to", esc(mine.leads)]], `Fly through to ${esc(mine.leads)}`);
      return;
    }
    if (mine) {
      pictures.peek(over?.p?.id === mine.id ? mine : null);
      if (!pin.a) { panes.hide(); return; }
      const within = v.points.filter((o) => o.id !== mine.id && AREA[o.kind] && holds(o, mine)).map((o) => o.full).join(", ");
      panes.place(mine, v.target, [...xyz(mine.pos), ["Inside", within], away(mine.pos), ...mine.deeds], AREA[mine.kind] ? [...new Set([...SIZES, reach(mine)])].sort((a, b) => a - b).map((m) => [m, m === reach(mine)]) : null, mine.kind === "gate" ? `Fly through${mine.leads ? ` to ${esc(mine.leads)}` : ""}` : "", v.looking?.id === mine.id ? v.looking.text : "");
      return;
    }
    const b = over?.b && (v.bodies ?? []).find((x) => x.name === over.b.name), p = over?.p && v.points.find((x) => x.id === over.p.id);
    const shot = !b && p && pictures.has(p), kind = p && `${KIND_LABEL[p.kind] ?? KIND_LABEL.other}${p.near ? ", about here" : ""}`;
    pictures.card(shot ? p : null, shot && [["Type", kind], ...p.deeds, ...xyz(p.pos), away(p.pos)], v.looking?.id === p?.id ? v.looking?.text : "");
    if (shot) { panes.hide(); return; }
    if (b) panes.note(esc(b.name), b.moon ? "Moon" : "Planet", [...xyz(b.pos), ["Spots", b.spots ?? 0], away(b.pos)], "Click to open it");
    else if (p?.guess) panes.note(p.full, "Jump point. Its place isn't known yet: type /showlocation there and save it as a jump point.", [["Leads to", esc(p.leads)]], "Click to fly in");
    else if (p) panes.note(p.full, kind, [...p.deeds, ...xyz(p.pos), away(p.pos)], "Click to fly in");
    else if (qt?.to) panes.note(esc(qt.name), "Quantum destination", [...xyz(qt.to), ["Distance left", qt.left == null ? "–" : far(qt.left)], ["Arrival", qt.when || "–"]]);
    else if (tgt) panes.note(tgt.full, "Waypoint", [...xyz(tgt.pos), away(tgt.pos)]);
    else panes.hide();
  }

  /** The closest you get to a solid thing under the pointer (or in the middle): it fills the map then, as big as it is. */
  function floor(q = { x: W / 2, y: H / 2 }) {
    const k = H / 2 / range, sun = px({ x: 0, y: 0, z: 0 }), all = (m, kind) => (m * H) / 2 / (most(kind) * Math.min(W, H));
    if (Math.hypot(sun.x - q.x, sun.y - q.y) < STAR_R * k) return all(STAR_R);
    const o = seen.find((o) => REACH[o.p.kind] && Math.hypot(o.x - q.x, o.y - q.y) < Math.max(12, reach(o.p) * k));
    return !o || seen.some((x) => x.p !== o.p && holds(o.p, x.p)) ? 0 : all(reach(o.p), o.p.kind);
  }
  /** Zoomed out well past the whole star system: the galaxy takes over. */
  function beyond() {
    if (!onGalaxy || !range) return false;
    const was = [cam, picked];
    whole(view);
    const all = picked;
    [cam, picked] = was;
    if (range < all * 1.8) return false;
    onGalaxy();
    return true;
  }
  function stop() { cancelAnimationFrame(flight); clearTimeout(flight); flight = going = 0; if (pin) pin.a = 1; }
  /** Flies until `to` (the middle) with `r1` metres around it fills the map, then calls `then`; `arch`: goes up on a long way. */
  function travel(to, r1, then, arch = false, slow = 1100) {
    const from = centre, r0 = range, over1 = arch ? overFlight(r0, r1, Math.hypot(to.x - from.x, to.y - from.y, (to.z ?? 0) - (from.z ?? 0)), 1.4, FURTHEST) : null, t0 = performance.now(), took = over1 ? 1700 + 250 * Math.min(4, over1.up) : slow;
    going = r1 < r0 ? -1 : 1;
    const step = (t) => {
      const x = Math.max(0, Math.min(1, (t - t0) / took)), e = ease(x);
      if (arch && view.you) to = view.you; // you move on
      const o1 = over1?.at(e);
      picked = o1 ? o1.s : r0 * (r1 / r0) ** e;
      // The smaller view leads the way: it moves over the bigger one as fast as that shrinks or grows.
      const k = o1 ? o1.left : going < 0 ? (picked / r0) * (1 - e) : 1 - (picked / r1) * e;
      cam = { x: to.x + (from.x - to.x) * k, y: to.y + (from.y - to.y) * k, z: (to.z ?? 0) + ((from.z ?? 0) - (to.z ?? 0)) * k };
      draw();
      flight = x < 1 ? requestAnimationFrame(step) : 0;
      if (x >= 1) { going = 0; then?.(); }
    };
    flight = requestAnimationFrame(step);
  }
  /** Flies there until `reach` metres fill much of the map. */
  const fly = (pos, reach, then) => travel(pos, fit((reach * H) / 2 / (0.32 * Math.min(W, H))), then);
  /** A planet that fills the map gets a map of its own. */
  function enter() {
    const least = Math.min(W, H), o = globes.find((o) => o.r >= ENTER * least && Math.hypot(o.x - W / 2, o.y - H / 2) < 0.75 * least);
    if (o) onEnter?.(o.b.name, { R: o.r, x: o.x, y: o.y });
  }

  /** Between two draws: anew once you moved enough to see it. */
  let last = 0;
  function go(t) {
    raf = 0;
    const s = active && el.isConnected && view?.sky && !view.fit ? view.sky() : null;
    if (!s) return;
    if (t - last > 66 && Math.hypot(s.pos.x - (drawn?.x ?? 0), s.pos.y - (drawn?.y ?? 0)) * (H / 2 / range) > 0.4) { last = t; draw({ ...view, you: s.pos }); }
    if (s.speed > 0 && !raf) raf = requestAnimationFrame(go);
  }

  // The right button (or Shift) turns the view; while painting, which takes the left one, it moves the map (map.js).
  let around = null;
  map.addEventListener("pointerdown", (e) => {
    wheel.stop();
    if (painter.on() || !(e.button === 2 || (e.shiftKey && !e.button))) return;
    e.stopPropagation(); map.setPointerCapture(e.pointerId); cancelAnimationFrame(leaning);
    around = { x: e.clientX, y: e.clientY, from: [e.clientX, e.clientY], moved: e.button !== 2 };
  });
  map.addEventListener("pointermove", (e) => { if (!around || (!around.moved && Math.hypot(e.clientX - around.from[0], e.clientY - around.from[1]) < 5)) return; turn(cam3.bear + (e.clientX - around.x) * 0.007, cam3.tip - (e.clientY - around.y) * 0.006); around = { x: e.clientX, y: e.clientY, moved: true }; });
  for (const k of ["pointerup", "pointercancel"]) map.addEventListener(k, (e) => { const still = around && !around.moved && k === "pointerup"; around = null; if (still) menu(e); });
  /** Tells the page what the right button was pressed on (explore.js). */
  function menu(e) {
    const s = near(seen, e, 14), b = !s && near(globes, e, 16)?.b.name;
    if ((s && s.p.id > 0) || b) el.dispatchEvent(new CustomEvent("mapmenu", { bubbles: true, detail: { x: e.clientX, y: e.clientY, ...(b ? { body: b } : { id: s.p.id }) } }));
  }
  map.addEventListener("pointerdown", (e) => { if (e.button || !painter.on()) return; e.stopPropagation(); map.setPointerCapture(e.pointerId); stop(); painter.down(e); });
  for (const k of ["pointerup", "pointercancel"]) map.addEventListener(k, (e) => painter.up(e));
  map.addEventListener("pointermove", (e) => painter.move(e));
  map.addEventListener("pointerleave", () => painter.leave());
  el.addEventListener("contextmenu", (e) => { e.preventDefault(); if (e.pointerType === "touch" && !painter.on()) menu(e); });
  el.addEventListener("pointermove", (e) => {
    if (!centre || !map.contains(e.target)) return;
    const p = spot(e);
    put("pointer", `${words.one(p.x)} / ${words.one(p.y)} ${words.unit}`);
    const was = over;
    over = painter.on() ? null : near(seen, e, 12) ?? near(globes, e, 14);
    if ((over?.p?.id ?? over?.b?.name) !== (was?.p?.id ?? was?.b?.name)) panel();
  });
  el.addEventListener("pointerleave", () => { put("pointer", "–"); over = null; if (view) panel(); });
  new ResizeObserver(() => { if (active && view) { const b = map.getBoundingClientRect(); if (Math.abs(b.width - W) >= 1 || Math.abs(b.height - H) >= 1) draw(); } }).observe(map);

  const mean = (ps) => ({ x: ps.reduce((a, p) => a + p.x, 0) / ps.length, y: ps.reduce((a, p) => a + p.y, 0) / ps.length, z: ps.reduce((a, p) => a + (p.z ?? 0), 0) / ps.length });
  const fit = (m) => Math.max(NEAREST, Math.min(FURTHEST, m));
  return {
    draw,
    setActive(x) { if (x !== active) { active = x; if (!x) { stop(); wheel.stop(); cancelAnimationFrame(leaning); leaning = 0; painter.stop(); dust.stop(); over = pin = null; } } },
    setNose() {}, moveYou() {},
    /** Flies in to a spot, which then fades in; null: leaves the one shown. */
    open(id) {
      stop();
      const p = view?.points.find((x) => x.id === id);
      pin = p ? { id, a: 0 } : null;
      if (!p || !centre) { draw(); return; }
      const me = pin;
      fly(p.pos, reach(p), () => {
        const t0 = performance.now(), more = (t) => { if (pin !== me) return; me.a = Math.max(0.01, Math.min(1, (t - t0) / 700)); draw(); flight = me.a < 1 ? requestAnimationFrame(more) : 0; };
        flight = requestAnimationFrame(more);
      });
    },
    /** Whether this planet is on the map. */
    hasBody: (name) => !!centre && !!view?.bodies?.some((b) => b.name === name),
    /** Flies in to a planet until it has the map to itself. */
    openBody(name) {
      const b = view?.bodies?.find((x) => x.name === name);
      stop(); pin = null;
      if (b && centre) fly(b.pos, ((b.r || 3e5) * 0.32) / (ENTER + 0.01), enter);
    },
    /** Out of a planet's map: on from there, where it is as big as it was (`R`), to the whole star system. */
    leave({ name, R }, then) {
      stop(); pin = null;
      const b = view?.bodies?.find((x) => x.name === name);
      whole(view);
      if (!b || !centre) { draw(); then?.(); return; }
      const to = cam, all = picked;
      cam = { ...b.pos }; picked = ((b.r || 3e5) * H) / 2 / R;
      draw();
      travel(to, all, then);
    },
    /** Turned and leaned back this far. */
    facing: () => [cam3.bear, cam3.tip],
    /** How it is looked at, for the galaxy to go on from: { bear, tip, one }, `one`: pixels from the star to `most` metres. */
    standing: (most) => (range ? { bear: cam3.bear, tip: cam3.tip, one: (most * H) / 2 / range } : null),
    /** On from the galaxy, as big and turned as the system stood there, to the usual view of all of it. */
    from({ bear, tip, one }, most) {
      stop(); pin = null;
      if (!view) return;
      const [b1, t1] = [cam3.bear, cam3.tip];
      whole(view);
      const to = cam, all = picked;
      cam3 = camera(bear, Math.min(SIDE, tip)); cam = { ...to }; picked = (most * H) / 2 / one;
      draw();
      flight = setTimeout(() => { turnTo(b1, t1); travel(to, all); }, 460);
    },
    /** Out of the jump point that leads back to the star system `from`, then on to all of this one. */
    come(from) {
      stop(); pin = null;
      if (!view) return;
      const gate = view.points.find((p) => p.kind === "gate" && p.leads === from);
      whole(view);
      const to = cam, all = picked;
      cam = { ...(gate?.pos ?? { x: 0, y: 0, z: 0 }) }; picked = gate ? reach(gate) * 1.6 : all * 0.02;
      draw();
      flight = setTimeout(() => travel(to, all, null, false, 2600), 700);
    },
    /** A click on a place: flies in; on a jump point you are at: through it. */
    press(id) { if (id === STAR) { stop(); pin = null; fly({ x: 0, y: 0, z: 0 }, STAR_R); return; } if (pin?.id === id && pin.a >= 1 && view.points.some((p) => p.id === id && p.kind === "gate")) jump(id); else this.open(id); },
    zoom(by) { if (by < 0 && beyond()) return; stop(); if (!by) { pin = null; if (view?.mini) turned = false; } if (!by) picked = cam = null; else picked = by > 0 ? Math.max(fit(range * 0.5), Math.min(range, floor())) : fit(range * 2); draw(); if (by > 0) enter(); },
    /** The mouse wheel: `times` as far out; `e`: the pointer, that place stays where it is. */
    zoomTo(times, e) {
      if (!range || !centre || (flight && Math.sign(times - 1) === going)) return;
      if (times > 1 && beyond()) return;
      stop();
      // Three steps on a planet of the star system: it's far, so fly the rest.
      const on1 = times < 1 && range > WIDE && !near(seen, e, 14) ? near(globes, e, 18)?.b.name ?? "" : "";
      pull = on1 && on1 === pull.at ? { at: on1, n: pull.n + 1 } : { at: on1, n: 1 };
      if (on1 && pull.n >= 3) { pull.n = 0; this.openBody(on1); return; }
      const q = e && on(e), to = Math.max(fit(range * times), Math.min(range, times < 1 ? floor(q) : 0)), k = H / 2 / to;
      // The spot you began to zoom in on, as long as the pointer rests; it may have moved on from under it.
      const held = grip && q && Math.hypot(q.x - grip.x, q.y - grip.y) < 4 ? seen.find((o) => o.p.id === grip.id) : null, m = e && times < 1 && (held ?? near(seen, e, 16));
      grip = m ? { id: m.p.id, x: q.x, y: q.y } : null;
      // On a spot: it stays under the pointer to the last metre, and comes to the middle bit by bit.
      if (m) cam = placed(m.pos, (m.x - W / 2) * 0.92, (m.y - H / 2) * 0.92, k);
      else if (q && (cam || !view.you)) { cam = placed(spot(e), q.x - W / 2, q.y - H / 2, k); }
      picked = to;
      draw();
      if (times < 1) enter();
    },
    pan(dx, dy) {
      if (!centre || !range) return false;
      stop();
      cam = placed({ x: centre.x, y: centre.y, z: centre.z ?? 0 }, dx, dy, H / 2 / range);
      picked ??= range;
      draw();
      return true;
    },
    /** Shows all of these places at once. */
    show(ps) {
      if (!ps.length) return;
      stop(); pin = null;
      cam = mean(ps);
      picked = Math.max(1000, ...ps.map((p) => Math.max(Math.abs(p.y - cam.y), (Math.abs(p.x - cam.x) * H) / W) * 1.4));
      draw();
    },
    whole() { stop(); pin = null; if (view) { whole(view); draw(); } },
    range: () => range,
    /** Flies in to you, until the nearest thing around fits, and stays with you; false: you're not on this map. */
    follow() {
      stop(); pin = null;
      if (!view?.you || !centre) return false;
      const you = view.you, d = (p) => Math.hypot(p.x - you.x, p.y - you.y), s = view.sky?.();
      const near1 = Math.min(...view.points.map((p) => d(p.pos)).filter((m) => m > 1), ...(view.bodies ?? []).map((b) => d(b.pos) - (b.r || 0)).filter((m) => m > 1));
      // In a painted field: as much as you said is around you.
      const field1 = fieldAt(painted, you) ? painted.findLast((o) => o[3] && d({ x: o[0], y: o[1] }) < o[2])[2] * 1.2 : 0;
      const to = fit((Math.max(5000, field1 || (near1 < 1e6 ? near1 * 1.2 : 5e4), (s?.speed ?? 0) * 60) * H) / 2 / (0.32 * Math.min(W, H)));
      travel(you, picked && !field1 ? Math.min(range, to) : to, () => { cam = null; draw(); }, true);
      return true;
    },
    pxPerRad: () => (centre && range ? (H / 2 / range) * Math.hypot(centre.x, centre.y) : H),
  };
}
