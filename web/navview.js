// Planet view and waypoint compass, shared by the Trip page, the Dashboard's Planet panel and
// the in-game / OBS overlays. Display only: nothing here acts in the game.
//
// Where you are comes from your own /showlocation fixes (see crates/core/src/nav.rs); between
// fixes, in a ship, the app moves you on from the last fix using the ship's heading and speed
// from telemetry (an estimate that resets at every new fix). The compass needs the ship's
// heading, so it turns only in a ship, and only on a planet or moon the app can place spots on
// (calibrated, or the game gave planet-centred numbers).
import { bearingDeg, latLon, fromLatLon, between, viewOfWay, KIND_LABEL } from "./trip/globe.js";
import { makeMap } from "./trip/map.js";
import { routePlan, profileSvg } from "./route.js";
import { jumpNow as overPlanet, makeJumpLine } from "./trip/jumpheight.js";
import { mountLevel } from "./level.js";
import { smoothHeading, smoothPoint } from "./smooth.js";
import { span } from "./when.js";
import { isMoon } from "./trip/artwork.js";
import { noteSky, skyNow, skySpace, ahead, skyShort } from "./sky.js";
import { discSvg, seenFrom, RANGES, rangeText } from "./shipdisc.js";
import { aimSvg, wayBar, turnText, seeSpeed, maxSpeed, setMaxSpeed } from "./spaceaim.js";

export const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
export const dist = (m) => (m == null ? "—" : m < 1000 ? `${Math.round(m)} m` : m < 1e6 ? `${(m / 1000).toFixed(1)} km` : m < 1e9 ? `${Math.round(m / 1000).toLocaleString()} km` : `${(m / 1e9).toFixed(2)} Gm`);
export const time = span;
const rad = (d) => (d * Math.PI) / 180, deg = (r) => (r * 180) / Math.PI;

// Which planet or moon a spot or fix belongs to (spots from before 0.4.55: the place name).
export const bodyOf = (b) => (!b ? "" : b.body_key ?? b.body ?? "");

/** A point in space ("Space (Stanton)") instead of a planet or moon: star-system positions, nothing turns. */
export const isSpace = (body) => /^Space( \(|$)/.test(body || "");
/** Metres between two positions of the same frame, straight. */
export const straight = (a, b) => Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z);

const same = (x, y) => (x || "").trim().toLowerCase() === (y || "").trim().toLowerCase();

/** No telemetry for this long: the game is closed (or the connection dropped). */
export const GONE_MS = 5000;

// Landed, or docked and as good as still: the game can show a little speed then, which would creep you across the
// map (as in nav/still.rs).
const parked = (ship) => ship?.state?.is_landed === true || (ship?.instruments?.speed ?? 0) < 2;

/** For a page that keeps the location state itself: call `noteNav` with every new one and `moveOn` with the
 *  frames, else you stand still on its map between two /showlocation. */
export function noteNav(v) { noteSky(v.sky); dr.reset(v.fix); }
export function moveOn(state, frame) {
  jumpNow(state, frame);
  const ship = frame?.vehicle?.state?.flight;
  dr.step(parked(ship) ? null : ship.instruments, Date.now(), state);
}

/** Keeps the location state (bookmarks, last fix, waypoint) fresh. */
export function navState(onChange, es) {
  let state = null;
  if (es?.sample) return { get: () => { const v = es.sample(); if (v !== state) { state = v; noteNav(v); } return v; }, load() {} }; // a preview
  const set = (v) => { state = v; noteNav(v); onChange?.(state); };
  const load = () => fetch("/api/nav").then((r) => r.json()).then(set).catch(() => {});
  load();
  es?.addEventListener("nav", (e) => set(JSON.parse(e.data)));
  es?.addEventListener("open", load); // a position taken before the stream was up
  es?.addEventListener("sky", (e) => noteSky(JSON.parse(e.data)));
  if (!es || es.poll) setInterval(load, 4000); // overlays: other pages may pass nothing on
  return { get: () => state, load };
}

// ---- dead reckoning between fixes (in a ship, on a placed body)
const dr = {
  near: "", // came out of quantum near this spot: only roughly right until the next fix
  crumbs: [], // where the estimate went since the last fix ({x, y, z}), for the map
  fixAt: 0, lat: 0, lon: 0, r: 0, ok: false, lastT: 0,
  reset(fix) {
    if (fix && fix.at_ms !== this.fixAt) arrived = null;
    if (!fix?.local || fix.at_ms === this.fixAt) { if (!fix?.local) { this.ok = false; this.fixAt = fix?.at_ms ?? 0; } return; }
    const ll = latLon(fix.local);
    Object.assign(this, { fixAt: fix.at_ms, lat: ll.lat, lon: ll.lon, r: ll.r, ok: true, lastT: 0, near: "", crumbs: [fix.local] });
    jump = arrived = null;
  },
  step(ins, now, state) {
    // Only near the planet and at flight speeds (not in quantum travel): beyond that the
    // estimate would run off; the next /showlocation puts it right again.
    if (isSpace(state?.fix?.frame)) return; // sky.js does that
    if (jump || !this.ok || !ins || typeof ins.heading !== "number" || typeof ins.altitude !== "number" || !(ins.speed < 2500)) { this.lastT = now; return; }
    const dt = this.lastT ? Math.min(2, (now - this.lastT) / 1000) : 0;
    this.lastT = now;
    const v = Math.sqrt(Math.max(0, (ins.speed ?? 0) ** 2 - (ins.vertical_speed_indicator ?? 0) ** 2));
    const d = v * dt;
    if (!d) return;
    const h = rad(ourHeading(ins.heading, state));
    this.lat = Math.max(-1.55, Math.min(1.55, this.lat + (d * Math.cos(h)) / this.r));
    this.lon += (d * Math.sin(h)) / (this.r * Math.cos(this.lat));
    const p = fromLatLon(this), c = this.crumbs.at(-1);
    if (!c || Math.hypot(p.x - c.x, p.y - c.y, p.z - c.z) >= 25) this.crumbs.push(p);
    if (this.crumbs.length > 400) this.crumbs = this.crumbs.filter((_, i) => i % 2 === 0);
  },
};

/** Where you are in space: the last fix, moved on by your speed while you were flying at the waypoint
 *  (once you turn, the app can't know where to until the next /showlocation). */
const ALONG_DEG = 15;
export function spaceNow(state) {
  const f = state?.fix, a = state?.aim;
  if (!f) return null;
  const s = a?.way && a.off < ALONG_DEG ? skyNow(f.frame) : null;
  return s?.way && s.m > 0 ? { pos: s.pos, guess: true } : { pos: f.pos, guess: false };
}

/** Where you are on a planet or moon as far as the app knows: { frame, pos, guess } or null.
 *  `guess`: moved on from the last fix by heading and speed. */
export function whereNow(state) {
  const f = state?.fix;
  if (!f?.local) return null;
  // Newer than the last frame (or no frames at all): the position itself.
  if (f.at_ms !== dr.fixAt && !isSpace(f.frame)) return { frame: f.frame, pos: f.local, guess: false };
  if (!dr.ok || arrived?.lost) return null;
  if (isSpace(f.frame)) return { frame: f.frame, ...spaceNow(state) };
  return { frame: f.frame, pos: fromLatLon(dr), guess: dr.crumbs.length > 1 || !!dr.near };
}

/** What the map adds for the planet `frame`: your recent way and the trip's stops, in order.
 *  `explore`: the Exploration page, where you look around: the star and every planet you've been to, and only
 *  what you uncovered in the light (the answer of /api/nav/explored). */
/** The waypoint on the map of space `space` when it is a planet or moon there or a spot on one, as a place for the
 *  map: at the planet, with that one's name in `body`. null: it is a place in space itself, or somewhere else. */
export function spaceGoal(state, space) {
  const t = state.bookmarks.find((b) => b.id === state.target), on = t && bodyOf(t);
  if (!t || !on) return null;
  const name = isSpace(on) ? (on === space && isGlobe(t) ? t.name : "") : spaceOf(state, on, state.been) === space ? on : "";
  const b = name && bodiesIn(state, space, state.been).find((x) => x.name === name);
  const pos = b ? b.pos : name && !isSpace(on) && straight(t.pos, { x: 0, y: 0, z: 0 }) > 2e7 ? t.pos : null;
  if (!pos) return null;
  const label = name === t.name ? t.name : `${t.name} on ${name}`;
  return { ...mapSpot(t, state), pos, body: b ? name : "", label: esc(label), full: esc(label), labelLen: label.length, title: esc(label) };
}
const isGlobe = (b) => b.kind === "planet" || b.kind === "moon";
/** Spots without those that stand for a planet the map draws anyway. */
export const besidesBodies = (list, state, space) => { const names = isSpace(space) ? bodiesIn(state, space, state.been).map((b) => b.name) : []; return list.filter((b) => !(isGlobe(b) && names.includes(b.name))); };

export function mapExtras(state, frame, explore = null) {
  const t = state.trip, spots = (t?.stops ?? []).map((id) => state.bookmarks.find((b) => b.id === id));
  const here = spots.filter((b) => b?.local && b.frame === frame);
  return {
    path: (state.path ?? []).filter((p) => p.local && p.frame === frame).map((p) => p.local),
    crumbs: state.fix?.frame === frame && dr.ok && dr.crumbs.length > 1 ? dr.crumbs : [],
    legs: [...here, ...(t?.looping && here.length > 2 && here.length === spots.length ? [here[0]] : [])].map((b) => b.local),
    turn: gameNumber(state),
    ...(explore ? { explore: true, paint: explore.paint, lit: explore.ground ?? [], ways: explore.legs ?? [] } : {}),
    ...(isSpace(frame) ? skyExtras(state, frame, explore) : {}),
  };
}
/** The same for the map of space: you on the move, your line ahead, and the planets you calibrated. */
function skyExtras(state, space, explore) {
  const now = arrived?.lost ? null : skyNow(space);
  const a = state.aim;
  return { goal: spaceGoal(state, space), turn3: a?.step === 0 && a.up != null ? { up: a.up } : null, explore: !!explore, bodies: bodiesIn(state, space, explore?.bodies).filter((b) => explore || !b.rough).map((b) => ({ ...b, moon: state.kinds?.[b.name] ? state.kinds[b.name] === "moon" : isMoon(b.name), world: state.worlds?.[b.name] ?? "", spots: explore ? state.bookmarks.filter((x) => bodyOf(x) === b.name).length : 0 })), ...(now ? { sky: () => skyNow(space), path: now.path, crumbs: now.first ? [] : [now.fix] } : {}) };
}
export const SYSTEMS = ["Stanton", "Pyro", "Nyx", "Castra", "Terra", "Magnus", "Odin", "Oso"];
/** The map of space a planet or moon is on ("Space (Nyx)"), from the names saved with your spots there; "" = not known. */
export function spaceOf(state, body, been = []) {
  if (isSpace(body)) return body;
  const known = been.find((b) => b.name === body);
  if (known) return known.space;
  for (const b of [...state.bookmarks, state.fix]) {
    const word = b && bodyOf(b) === body ? (b.path?.[0] ?? "").trim().split(/\s/)[0].toLowerCase() : "";
    const s = word && SYSTEMS.find((n) => n.toLowerCase() === word);
    if (s) return `Space (${s})`;
  }
  return "";
}
/** A planet's radius in metres: from its calibration, else from your spots there; 0: not known. */
export function radiusOf(state, body) {
  const m = state.spin_detail?.[body]?.r_m;
  if (m) return m;
  const l = state.bookmarks.filter((b) => b.local && bodyOf(b) === body).map((b) => Math.hypot(b.local.x, b.local.y, b.local.z));
  return l.length ? l.reduce((a, r) => a + r, 0) / l.length : 0;
}
/** The planets and moons of one star system whose place the app knows from you: calibrated (exact),
 *  or only near a spot you saved there (`rough`: good enough to find it on the map of the system). */
export function bodiesIn(state, space, been = []) {
  const found = new Map();
  for (const b of [...state.bookmarks, state.fix]) {
    const n = bodyOf(b), s = n && state.spin_detail?.[n];
    if (!n || isSpace(n) || spaceOf(state, n) !== space) continue;
    if (s) found.set(n, { name: n, pos: { x: s.cx, y: s.cy, z: 0 }, r: radiusOf(state, n) });
    else if (!found.has(n) && straight(b.pos, { x: 0, y: 0, z: 0 }) > 2e7) found.set(n, { name: n, pos: b.pos, r: 0, rough: true });
  }
  for (const b of been) {
    const s = state.spin_detail?.[b.name];
    if (b.space === space && !found.has(b.name)) found.set(b.name, s ? { name: b.name, pos: { x: s.cx, y: s.cy, z: 0 }, r: radiusOf(state, b.name) } : { name: b.name, pos: b.pos, r: 0, rough: true });
  }
  return [...found.values()];
}
/** What your line in `space` leads to: your spots there and the planets. */
export function aheadIn(state, space) {
  return ahead(arrived?.lost ? null : skyNow(space), [...state.bookmarks.filter((b) => b.local && b.frame === space).map((b) => ({ name: b.name, pos: b.local })), ...bodiesIn(state, space).filter((b) => !b.rough)]);
}
/** Your waypoint on the game's own map, which shows only the game's places and never your spots: { own } when the
 *  waypoint is such a place, else the closest one you've been to: { name, what, system, d (metres), rough, on }
 *  (`on`: the planet or moon the waypoint is on). null without a waypoint. */
export function gamePlace(state) {
  const t = state?.bookmarks?.find((b) => b.id === state.target);
  if (!t) return null;
  const been = state.been ?? [], tb = bodyOf(t), space = isSpace(tb) ? tb : tb && spaceOf(state, tb, been), system = space ? space.slice(7, -1) : "";
  const inGame = (b) => b.found || (b.jump && b.place) || b.name, sort = (l) => l.sort((x, y) => x.d - y.d)[0];
  const stations = ["station", "rockstation", "gate"];
  if (t.found || t.jump || isGlobe(t) || stations.includes(t.kind)) return { own: inGame(t), system, on: isSpace(tb) ? "" : tb };
  if (!isSpace(tb)) {
    if (!tb) return null;
    const near = t.local && sort(state.bookmarks.filter((b) => b.id !== t.id && b.local && b.frame === t.frame && b.qt !== false && (b.jump || b.found)).map((b) => ({ name: inGame(b), what: "", system, d: straight(b.local, t.local), rough: !!b.near, on: tb })));
    return near || { name: tb, what: "", system, d: null, on: tb };
  }
  return sort([
    ...bodiesIn(state, space, been).map((b) => ({ name: b.name, what: (state.kinds?.[b.name] ? state.kinds[b.name] === "moon" : isMoon(b.name)) ? "moon" : "planet", system, d: Math.max(0, straight(b.pos, t.pos) - b.r), rough: !!b.rough, on: "" })),
    ...state.bookmarks.filter((b) => b.id !== t.id && b.qt !== false && straight(b.pos, { x: 0, y: 0, z: 0 }) > 2e7
      && (bodyOf(b) === space ? b.jump || b.found || stations.includes(b.kind) : stations.includes(b.kind) && spaceOf(state, bodyOf(b), been) === space))
      .map((b) => ({ name: inGame(b), what: b.kind === "gate" ? "jump point" : stations.includes(b.kind) ? "station" : "", system, d: straight(b.pos, t.pos), rough: !!b.near, on: "" })),
  ]) ?? { name: "", system, on: "" };
}
/** The same in words (html): [what to look for, more about it]. `left`: how far you are from the waypoint, if known. */
export function gamePlaceText(p, name, left = null) {
  const b = (x) => `<b>${esc(x)}</b>`, sys = p.system ? ` in ${esc(p.system)}` : "";
  if (p.own) return [`On the game's map: ${b(p.own)}${p.on ? ` on ${esc(p.on)}` : sys}`, ""];
  const mine = `“${esc(name)}” is your own name for it, so the game's map doesn't show it.`;
  if (!p.name) return ["No place from the game's map known near it yet", `${mine} The app learns planets and stations when you visit them.`];
  if (p.on) return p.d == null ? [`On the game's map: go to ${b(p.name)}${sys}`, `Your waypoint is on it. ${mine}`] : [`Quantum to ${b(p.name)} on ${esc(p.on)}`, `${p.rough ? "About " : ""}${dist(p.d)} from your waypoint, the closest you've been to. ${mine}`];
  const closer = left != null && left <= p.d;
  return [`${closer ? "Closest on the game's map:" : "Quantum to"} ${b(p.name)}${p.what ? ` (${p.what}${sys})` : sys}`, `${p.rough ? "About " : ""}${dist(p.d)} from your waypoint, ${closer ? "but you're already closer than that" : "the closest you've been to"}. ${mine}`];
}
/** What happened at a spot, as rows [what, text (html)] for the map: missions, attacks, deaths (deeds.rs). */
export function deedRows(d) {
  if (!d) return [];
  const times = (n) => (n === 1 ? "once" : n === 2 ? "twice" : `${n} times`), day = (t) => (t ? `, last ${new Date(t).toLocaleDateString(undefined, { day: "numeric", month: "short" })}` : "");
  const total = d.missions.reduce((a, m) => a + m[1], 0), more = d.missions.length - 3, names = d.missions.slice(0, 3).map(([m, n]) => esc(m) + (n > 1 ? ` ×${n}` : "")).join(", ");
  return [["Missions", total ? `${total} finished: ${names}${more > 0 ? ` and ${more} more` : ""}` : ""], ["Objectives", d.objectives ? `${d.objectives} done${d.last ? `, last: ${esc(d.last)}` : ""}` : ""],
    ["Mission kills", d.kills || ""], ["Attacked", d.attacks ? times(d.attacks) + day(d.attack_ms) : ""], ["Downed", d.downed ? times(d.downed) : ""], ["Died here", d.deaths ? times(d.deaths) + day(d.death_ms) : ""]].filter(([, t]) => t);
}
/** Fields of a saved spot for the map. */
export function mapSpot(b, state) {
  const i = state.trip?.stops?.indexOf(b.id) ?? -1, name = b.name.length > 16 ? `${b.name.slice(0, 15)}…` : b.name;
  return { id: b.id, name: b.name, kind: b.kind || "place", shot: b.shot || "", look: b.look, blocks: b.blocks, space: !!b.space, area: b.area || 0, note: esc(b.note), near: !!b.near, deeds: deedRows(b.deeds), pos: b.local, label: esc(name), full: esc(b.name), labelLen: name.length, title: esc(`${b.near ? "About here: " : ""}${b.name} (${KIND_LABEL[b.kind || "place"] ?? ""}${b.ore ? `: ${b.ore}` : ""})`), num: i >= 0 ? i + 1 : 0, done: i >= 0 && state.trip.started && i < state.trip.at };
}
/** Our bearing -> the number the game's compass shows for it. */
export const gameNumber = (state) => (x) => (((state?.compass_mirror ? 360 - x : x) + (state?.compass_turn ? 180 : 0)) % 360 + 360) % 360;

/** The game's compass may count differently from ours (see compassData): turns its number back. */
export function ourHeading(h, state) {
  if (typeof h !== "number") return null;
  const own = h - (state?.compass_turn ? 180 : 0);
  return state?.compass_mirror ? 360 - own : own;
}

// ---- a quantum jump to a saved spot on the planet you're at
// Telemetry gives the destination's name and how far is left, not where you are. So your place on
// the arc is an estimate: from where the app last had you to the saved spot, by the part covered.
let arrived = null; // { name, lost } since the last jump; a new fix clears it. lost = no idea where
let travelled = null; // { name } while in quantum
let jump = null; // { from, to, id, name, frame, max, p }
export function jumpNow(state, frame) {
  const qt = frame?.vehicle?.state?.quantum_travel;
  if (!inQuantum(frame)) {
    if (travelled && frame) {
      // Without an arc the last position is where you left from: don't show it as yours any more.
      arrived = { name: !jump || jump.p >= 0.9 ? travelled.name : "", lost: !jump };
      if (!jump) dr.ok = false;
    }
    travelled = null;
    if (jump && frame) {
      // Out again: at the spot, or part of the way if the jump was broken off.
      const at = jump.p >= 0.9 ? jump.to : between(jump.from, jump.to, jump.p);
      Object.assign(dr, { lat: at.lat, lon: at.lon, r: at.r, lastT: 0, near: jump.p >= 0.9 ? jump.name : "the way", crumbs: [] });
    }
    jump = null;
    return null;
  }
  travelled ??= { name: "" };
  travelled.name = qt.destination?.display_name || travelled.name;
  const left = qt.remaining_distance_m;
  if (!jump) {
    const to = jumpSpot(state, frame);
    if (!to || !dr.ok) return null;
    const from = { lat: dr.lat, lon: dr.lon, r: dr.r };
    // Opened in the middle of a jump: count from the whole way, not from what was left then.
    const l = latLon(to.local), a = fromLatLon(from), straight = Math.hypot(a.x - to.local.x, a.y - to.local.y, a.z - to.local.z);
    jump = { from, to: l, id: to.id, name: to.name, frame: to.frame, max: straight, p: 0 };
  }
  jump.left = typeof left === "number" ? left : null;
  if (jump.left != null) {
    jump.max = Math.max(jump.max, left);
    if (jump.max > 0) jump.p = Math.max(jump.p, Math.min(1, 1 - left / jump.max));
  }
  return jump;
}

/** The saved spot a quantum jump goes to, if it is on the planet of your last fix. */
export function jumpSpot(state, frame) {
  const d = frame?.vehicle?.state?.quantum_travel?.destination, f = state?.fix?.local && state.fix.frame;
  const same = (x, y) => !!x && !!y && x.trim().toLowerCase() === y.trim().toLowerCase();
  if (!d || !f || isSpace(f)) return null;
  const hits = state.bookmarks.filter((b) => b.local && b.frame === f && [d.display_name, d.id].some((n) => same(n, b.name) || (b.jump && same(n, b.place) && !same(n, bodyOf(b)))));
  return hits.find((b) => b.id === state.target) ?? hits.find((b) => b.jump) ?? hits[0] ?? null;
}

/**
 * The planet or moon a quantum jump goes to: { body, name, spot } or null (a station, deep space or
 * a place the app doesn't know yet). The game gives only the destination's name, so this goes by
 * your saved spots, the planets and moons themselves, and places where earlier jumps ended close
 * above a planet (qt_places, learned in crates/core/src/nav.rs).
 */
export function jumpBody(state, frame) {
  const d = frame?.vehicle?.state?.quantum_travel?.destination, name = d?.display_name || d?.id;
  if (!state || !name) return null;
  const same = (x) => !!x && x.trim().toLowerCase() === name.trim().toLowerCase();
  const near = jumpSpot(state, frame);
  const spot = near ?? state.bookmarks.find((b) => bodyOf(b) && (same(b.name) || (same(b.place) && !same(bodyOf(b))))) ?? null;
  if (spot && isSpace(bodyOf(spot))) return null;
  if (spot) return { body: bodyOf(spot), name, spot };
  const learned = Object.entries(state.qt_places ?? {}).find(([n]) => same(n))?.[1];
  if (learned) return { body: learned, name, spot: null };
  const known = [...Object.keys(state.heights ?? {}), ...Object.keys(state.spins ?? {})].find(same);
  if (known || isBodyId(d.id)) return { body: known ?? name, name, spot: null };
  return null;
}

/** On a quantum jump to a planet or moon: then the globe stays. */
export function onJump(state, frame) {
  const qt = frame?.vehicle?.state?.quantum_travel;
  jumpNow(state, frame); // sees every jump begin and end, also while nothing is shown
  return (inQuantum(frame) || qt?.eta_seconds != null || qt?.remaining_distance_m != null) && !!jumpBody(state, frame);
}

/** After a jump, until the next /showlocation: what to tell the player on a planet or moon. */
export function askLocation(frame, state) {
  if (!arrived || !(onPlanet(frame) || spaceWay(state, frame))) return "";
  return `${arrived.name ? `Arrived near ${arrived.name}` : "Out of quantum"}: type /showlocation to update the compass`;
}

const compassWord = (d) => ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][Math.round(((d % 360) + 360) % 360 / 45) % 8];

/** Your last fix on the map of space `frame`, also when it was taken at a planet of that star system. */
export function spaceFix(state, frame) {
  const f = state?.fix;
  if (!f || (arrived?.lost && f.at_ms === dr.fixAt)) return null;
  const now = skyNow(frame);
  if (now) return now.pos;
  if (f.frame === frame) return spaceNow(state).pos;
  const its = frame.slice(7, -1).toLowerCase(), planetOnly = straight(f.pos, { x: 0, y: 0, z: 0 }) < 2e7;
  return !planetOnly && !isSpace(bodyOf(f)) && its && (f.path?.[0] ?? "").toLowerCase().startsWith(its) ? f.pos : null;
}

/** You turned (or worse) since the last /showlocation, as far as the app noticed: the direction is out of date. */
export const turnedOff = (state) => !!skyNow(bodyOf(state.fix))?.why;
/** The map of space the waypoint `t` belongs to: also for a spot on a planet or moon; "" = not known. */
const targetSpace = (state, t) => { const b = bodyOf(t); return isSpace(b) ? b : b ? spaceOf(state, b, state.been) : ""; };
/** Out in space with a waypoint in the same star system, in space or on a planet: then the compass and map help there too. */
export function spaceWay(state, frame) {
  const t = state?.bookmarks?.find((b) => b.id === state.target), qt = frame?.vehicle?.state?.quantum_travel;
  const at = t && targetSpace(state, t);
  if (!at || !frame || onPlanet(frame) || inQuantum(frame) || qt?.eta_seconds != null || qt?.remaining_distance_m != null) return false;
  const sys = (frame.actor?.state?.location?.hierarchy?.[0]?.display_name ?? "").toLowerCase(), its = at.slice(7, -1).toLowerCase();
  return !sys || !its || sys.startsWith(its);
}

/** "◆ My wreck 63 km, you flew 24° off it · " for the small space map, or "". */
function spaceTarget(s) {
  const t = s.aim && s.guidance && s.bookmarks.find((b) => b.id === s.target);
  if (!t || arrived?.lost) return "";
  const here = spaceNow(s).pos, a = s.aim, d = s.guidance.distance_m, p = s.fix.pos;
  return `◆ ${t.name} ${dist(straight(here, { x: p.x + a.to.x * d, y: p.y + a.to.y * d, z: p.z + a.to.z * d }))}${a.off == null ? "" : a.off < 5 ? ", straight ahead" : `, you flew ${Math.round(a.off)}° off it`} · `;
}

/** A quantum jump since the last /showlocation: nobody knows where you are. */
export const isLost = () => !!arrived?.lost;

/** In a ship in space, for five minutes after a /showlocation: time to see on the map where you're heading. */
export const justPinged = (state, frame) => !!state?.fix && Date.now() - state.fix.at_ms < 300000 && !!frame?.vehicle && isSpace(bodyOf(state.fix)) && !!spaceMap(state, frame);

/** The map of space to show now ("" = none): the waypoint's, or where your last fix was taken. */
export function spaceMap(state, frame) {
  if (spaceWay(state, frame)) return targetSpace(state, state.bookmarks.find((b) => b.id === state.target));
  return frame?.vehicle && !onPlanet(frame) && !inQuantum(frame) ? skySpace() : "";
}

/** On a trip and, by the estimate, at the stop: the next /showlocation moves the waypoint on. */
export function atStop(state, frame) {
  if (!state?.trip?.on || !frame) return "";
  const c = compassData(state, frame);
  return c.distance != null && c.distance <= state.trip.arrive_m ? "You should be at this stop: type /showlocation to go on to the next" : "";
}

function arcLen(a, b, r) {
  const h = Math.sin((b.lat - a.lat) / 2) ** 2 + Math.cos(a.lat) * Math.cos(b.lat) * Math.sin((b.lon - a.lon) / 2) ** 2;
  return 2 * r * Math.asin(Math.min(1, Math.sqrt(h)));
}

/**
 * Everything the compass shows, from the location state and the newest telemetry frame.
 * { name, distance, speed, eta, needle (deg, 0 = straight ahead, + = to the right) | null,
 *   offDeg, note, mode: "compass" | "fixes" | "none" }
 */
export function compassData(state, frame, now = Date.now()) {
  const jumping = jumpNow(state, frame);
  const ins = frame?.vehicle?.state?.flight?.instruments ?? null;
  dr.step(parked(frame?.vehicle?.state?.flight) ? null : ins, now, state);
  const speed = ins?.speed ?? null;
  const alt = altInfo(ins);
  const t = state?.bookmarks?.find((b) => b.id === state.target);
  if (!t) return { mode: "none", speed, alt, note: "No waypoint: pick a saved spot with Set waypoint." };
  const trip = state.trip?.on ? state.trip : null;
  const out = { name: trip ? `Stop ${trip.at + 1}/${trip.stops.length} · ${t.name}` : t.name, kind: t.kind || "place", speed, alt, needle: null, offDeg: null, distance: null, eta: null, note: "" };
  const fix = state.fix;
  // The game's compass may count the other way round from ours: learned from ship fixes.
  const mb = gameNumber(state);
  if (t.local && fix?.local && t.frame && t.frame === fix.frame && dr.ok && !isSpace(t.frame)) {
    const here = jumping ? between(jumping.from, jumping.to, jumping.p) : { lat: dr.lat, lon: dr.lon }, there = latLon(t.local);
    const r = (dr.r + there.r) / 2;
    out.distance = Math.hypot(arcLen(here, there, r), there.r - dr.r);
    if (dr.near && !jumping && out.distance < 50000) {
      // A quantum jump ends somewhere around the spot: no made-up distance.
      Object.assign(out, { mode: "fixes", distance: null, reason: "You're near it", note: "You came out of quantum close by. /showlocation gives the exact distance and direction." });
      return out;
    }
    const brg = mb(bearingDeg(here, there));
    out.bearing = brg;
    if (!inQuantum(frame)) {
      const body = t.frame.replace(/^game:/, "");
      const jumps = state.bookmarks.filter((b) => b.jump && b.local && b.frame === t.frame)
        .map((b) => { const l = latLon(b.local); return { id: b.id, name: b.name, distance: Math.hypot(arcLen(l, there, r), there.r - l.r) }; });
      const flown = typeof ins?.altitude === "number" ? ins.altitude : null;
      out.route = routePlan({ distance: out.distance, alt: flown, heights: state.heights?.[bodyOf(t)] ?? state.heights?.[body], body: bodyOf(t) || body, target: t, jumps });
      out.routeAlt = flown;
    }
    if (typeof ins?.heading === "number") {
      out.mode = "compass";
      out.needle = ((brg - ins.heading + 540) % 360) - 180;
      const along = (speed ?? 0) * Math.cos(rad(out.needle));
      if (along > 1 && speed < 2500) out.eta = out.distance / along;
      out.note = dr.near ? "Rough: you came out of quantum since your last fix. Type /showlocation to put it right." : `Estimated from your fix ${Math.round((now - fix.at_ms) / 1000)} s ago and your ship's heading and speed.`;
    } else {
      // No heading (on foot): give the compass direction to head for (the helmet HUD has a
      // compass), and, from your last two fixes, which way to turn from the way you walked.
      out.mode = "bearing";
      out.bearing = brg;
      const prev = state.prev;
      if (prev?.local && prev.frame === fix.frame && fix.at_ms - prev.at_ms < 15 * 60000) {
        const a = latLon(prev.local), b = latLon(fix.local);
        if (arcLen(a, b, r) >= 5) {
          out.travel = mb(bearingDeg(a, b));
          out.needle = ((brg - out.travel + 540) % 360) - 180;
          out.fromTravel = true;
        }
      }
      out.eta = state.guidance?.eta_s ?? null;
      // Distance at your recent fixes, so you can see whether you're getting closer.
      const tr = (state.trail || []).filter((x) => x.dist_m != null).slice(-3);
      if (tr.length >= 2) {
        out.trail = tr.map((x) => dist(x.dist_m)).join(" → ");
        out.closer = tr.at(-1).dist_m < tr.at(-2).dist_m;
      }
      out.reason = `Head ${Math.round(brg)}° ${compassWord(brg)}`;
      const B = Math.round(brg);
      out.note = out.fromTravel
        ? `Orange = the number you walked toward (${Math.round(out.travel)}), green = where to go (${B}). Turn until ${B} is in the middle of your helmet compass, then walk.` + (Math.abs(out.needle) < 15 ? " You're already going the right way." : ` That's ${Math.round(Math.abs(out.needle))}° to your ${out.needle > 0 ? "right" : "left"}.`)
        : `Turn until ${B} is in the middle of your helmet compass, then walk. Type /showlocation again after 10+ metres to see the number you walked toward.`;
      return out;
    }
    return out;
  }
  const g = state.guidance;
  out.mode = "fixes";
  if (arrived?.lost) {
    // The distance from the last fix is from before the jump.
    Object.assign(out, { reason: "Position not known yet", note: "You made a quantum jump since your last /showlocation." });
    return out;
  }
  if (g && !g.frames_differ) {
    out.distance = g.distance_m;
    out.offDeg = g.off_deg ?? null;
    out.eta = g.eta_s ?? null;
  }
  const b = bodyOf(t);
  if (fix && isGlobe(t) && bodyOf(fix) === t.name) { Object.assign(out, { reason: "You're there", distance: null, offDeg: null, eta: null }); return out; }
  if (fix && g && !g.frames_differ && state.aim) {
    const a = state.aim, here = spaceNow(state), at = { x: fix.pos.x + a.to.x * g.distance_m, y: fix.pos.y + a.to.y * g.distance_m, z: fix.pos.z + a.to.z * g.distance_m };
    const left = straight(here.pos, at), max = maxSpeed(frame), secs = max.value ? left / max.value : null;
    const jumpTo = gamePlace(state);
    Object.assign(out, { mode: "space", aim: a, stale: turnedOff(state), distance: left, guess: here.guess, max, atMax: secs, way: { from: Math.max(a.from_m ?? 0, g.distance_m), left, off: a.off, max: max.value } });
    out.eta = a.off != null && a.off < ALONG_DEG && speed > 20 && speed < 2500 ? left / speed : null;
    if (a.step === 1) { out.reason = "Fly straight 10 s, then /showlocation"; out.note = "Finding your direction, step 1 of 2. The game doesn't tell the app which way you face in space, so it learns it from how you fly."; }
    else if (a.step === 2) { out.reason = "Nose up 45°, fly straight 10 s, /showlocation"; out.note = `${a.missed ? "That turn took you further off, so it learns again. " : ""}Finding your direction, step 2 of 2. Only pull up: no roll, no left or right.`; }
    else {
      out.turnText = a.off < 5 ? "Straight at it" : turnText(a);
      out.note = a.off < 5 ? "Keep going. /showlocation now and then keeps it exact." : `Seen from your nose at your last /showlocation (${Math.round((now - fix.at_ms) / 1000)} s ago). Turn like this without rolling, fly straight, then /showlocation.`;
    }
    if (jumpTo?.own && left > 100000) out.quick = ` Quicker: quantum to ${jumpTo.own}.`;
    else if (jumpTo?.name && jumpTo.d == null && left > 1e7) out.quick = ` Quicker: quantum to ${jumpTo.name}, it is there.`;
    else if (jumpTo?.name && jumpTo.d != null && left > 100000 && jumpTo.d < left / 2) out.quick = ` Quicker: quantum to ${jumpTo.name} first, ${dist(jumpTo.d)} from the marker.`;
    else if ((secs ?? out.eta ?? 0) > 3600) out.note += " It's far to fly: get closer with a quantum jump first.";
    return out;
  }
  if (fix && g && !g.frames_differ && isSpace(b)) {
    if (g.distance_m < 50) { out.offDeg = null; out.reason = "You're there"; return out; }
    const via = gamePlace(state);
    if (g.off_deg == null) out.reason = "Fly a little, then /showlocation again";
    out.note = via?.name && g.distance_m > 100000 && via.d < g.distance_m / 2 ? `Quantum to ${via.name} first: it's ${dist(via.d)} from the marker.`
      : "Degrees off compare your last two /showlocation. In space the game doesn't tell the app which way you face, so not left or right.";
    return out;
  }
  if (!fix) { out.reason = "Type /showlocation to start"; out.note = "The app knows where you are only from /showlocation."; }
  else if (g?.frames_differ) { out.reason = "Waypoint is elsewhere"; out.note = "The waypoint and your last fix are on different planets (or one is in space), or in different star systems."; }
  else if (!t.local) { out.reason = b ? `Calibrate ${b} first` : "Waypoint not on a planet"; out.note = b ? `The compass can point at it once ${b} is calibrated (Exploration page).` : "Distance from your last fix; type /showlocation again to update."; }
  else if (!fix.local) { out.reason = "Calibrate this planet first"; out.note = "Your last fix isn't on a calibrated planet or moon yet (Exploration page)."; }
  else if (t.frame !== fix.frame) { out.reason = "Waypoint is on another planet"; out.note = ""; }
  else { out.reason = "Type /showlocation again"; out.note = "Distance from your last fix; type /showlocation again to update."; }
  return out;
}

/** The way to the waypoint on its planet from the last fix (or where the app thinks you are now). */
export function routeNow(state, frame) { return compassData(state, frame).route ?? null; }

const inQuantum = (frame) => frame?.vehicle?.state?.quantum_travel?.state === "QUANTUM_TRAVEL_STATE_TRAVELING";

/** The compass: an arrow that points to the waypoint relative to your ship's nose. */
export function compassSvg(c, { size = 190 } = {}) {
  const C = 100, R = 84;
  const ticks = Array.from({ length: 36 }, (_, i) => {
    const a = rad(i * 10), r2 = i % 9 === 0 ? R - 12 : i % 3 === 0 ? R - 8 : R - 5;
    return `<line x1="${(C + R * Math.sin(a)).toFixed(1)}" y1="${(C - R * Math.cos(a)).toFixed(1)}" x2="${(C + r2 * Math.sin(a)).toFixed(1)}" y2="${(C - r2 * Math.cos(a)).toFixed(1)}"/>`;
  }).join("");
  const n = c.needle;
  const col = n == null ? "var(--muted, #7f93a8)" : Math.abs(n) < 10 ? "#5ff0a0" : Math.abs(n) < 45 ? "#ffc45a" : "#ff6b6b";
  const arrow = n == null
    ? (c.offDeg != null ? `<path d="M${C} ${C} L${(C + R * Math.sin(rad(c.offDeg))).toFixed(1)} ${(C - R * Math.cos(rad(c.offDeg))).toFixed(1)}" stroke="${col}" stroke-width="3" opacity=".7"/><path d="M${C} ${C} L${(C - R * Math.sin(rad(c.offDeg))).toFixed(1)} ${(C - R * Math.cos(rad(c.offDeg))).toFixed(1)}" stroke="${col}" stroke-width="3" opacity=".7"/>` : "")
    : `<g class="cmp-needle" transform="rotate(${n.toFixed(1)} ${C} ${C})"><path d="M${C} ${C - R + 14} l14 30 h-8 v${R - 40} h-12 v-${R - 40} h-8 z" fill="${col}" opacity=".95"/></g>`;
  return `<svg class="cmp-svg" viewBox="0 0 200 200" width="${size}" height="${size}" aria-hidden="true">
    <circle cx="${C}" cy="${C}" r="${R}" style="fill:rgba(var(--k040e18, 4, 14, 24), .55);stroke:rgba(var(--k3fe0ff, 63, 224, 255), .5)" stroke-width="1.5"/>
    <g style="stroke:rgba(var(--k3fe0ff, 63, 224, 255), .55)" stroke-width="1.2">${ticks}</g>
    <path d="M${C} ${C - R - 6} l7 -10 h-14 z" style="fill:rgb(var(--k3fe0ff, 63, 224, 255))"/>
    ${arrow}
    <circle cx="${C}" cy="${C}" r="5" style="fill:rgb(var(--ke6f6ff, 230, 246, 255))"/>
  </svg>`;
}

/** Heading tape: the strip of compass headings around your ship's nose, with the waypoint on it. */
export function tapeSvg(c, heading) {
  const W = 400, H = 64, C = W / 2, PX = 3, SPAN = 66; // 3 px per degree, ±66° shown
  const hdg = typeof heading === "number" ? heading : null;
  let ticks = "";
  if (hdg != null) {
    const start = Math.ceil((hdg - SPAN) / 5) * 5;
    for (let d = start; d <= hdg + SPAN; d += 5) {
      const x = C + (d - hdg) * PX, n = ((d % 360) + 360) % 360;
      const big = n % 30 === 0;
      ticks += `<line x1="${x.toFixed(1)}" y1="${big ? 22 : 27}" x2="${x.toFixed(1)}" y2="34"/>`;
      if (big && !(c.target && Math.abs(d - hdg) < 12) && !(c.travel != null && Math.abs(((c.travel - d + 540) % 360) - 180) < 10)) ticks += `<text x="${x.toFixed(1)}" y="17">${n}</text>`;
    }
  }
  let mark = "";
  if (c.target) {
    if (c.travel != null) {
      // Where your last steps went, on the same strip (orange), so the two can be compared.
      const off = ((c.travel - hdg + 540) % 360) - 180, cl = Math.max(-SPAN + 4, Math.min(SPAN - 4, off)), x = (C + cl * PX).toFixed(1);
      mark += Math.abs(off) > SPAN - 4
        ? `<path d="M${x} 30 l${off > 0 ? 10 : -10} -8 v16 z" fill="#ffc45a"/><text x="${off > 0 ? +x - 22 : +x + 22}" y="17" style="fill:#ffc45a">${Math.round(c.travel)}</text>`
        : `<path d="M${x} 38 l6 9 h-12 z" fill="#ffc45a"/><text x="${x}" y="17" style="fill:#ffc45a">${Math.round(c.travel)}</text>`;
    }
    mark += `<path d="M${C} 21 l8 9 -8 9 -8 -9 z" fill="#5ff0a0"/><rect x="${C - 22}" y="1" width="44" height="19" rx="3" fill="rgba(95,240,160,.15)" stroke="#5ff0a0" stroke-width="1.5"/><text x="${C}" y="16" style="fill:#5ff0a0;font-weight:700">${Math.round(hdg)}</text>`;
  } else if (c.needle != null) {
    const off = Math.max(-SPAN + 4, Math.min(SPAN - 4, c.needle));
    const x = C + off * PX;
    const out = Math.abs(c.needle) > SPAN - 4;
    const col = Math.abs(c.needle) < 10 ? "#5ff0a0" : Math.abs(c.needle) < 45 ? "#ffc45a" : "#ff6b6b";
    mark = out
      ? `<path d="M${x.toFixed(1)} 30 l${c.needle > 0 ? 10 : -10} -8 v16 z" fill="${col}"/>`
      : `<path d="M${x.toFixed(1)} 22 l7 8 -7 8 -7 -8 z" fill="${col}"/><line x1="${x.toFixed(1)}" y1="38" x2="${x.toFixed(1)}" y2="46" stroke="${col}" stroke-width="2"/>`;
  }
  return `<svg class="tape-svg" viewBox="0 0 ${W} ${H}" preserveAspectRatio="xMidYMid meet" aria-hidden="true">
    <defs><linearGradient id="tape-mask-g" x1="0" x2="1"><stop offset="0" stop-color="#fff" stop-opacity="0"/><stop offset=".2" stop-color="#fff"/><stop offset=".8" stop-color="#fff"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient><mask id="tape-mask"><rect width="${W}" height="${H}" fill="url(#tape-mask-g)"/></mask></defs>
    <line x1="10" y1="34" x2="${W - 10}" y2="34" style="stroke:rgba(var(--k3fe0ff, 63, 224, 255), .35)"/>
    <g class="tape-ticks" style="stroke:rgba(var(--ka0dcff, 160, 220, 255), .7)" stroke-width="1.2" mask="url(#tape-mask)">${ticks}</g>
    ${mark}
    <path d="M${C} 40 l-6 9 h12 z" style="fill:rgb(var(--ke6f6ff, 230, 246, 255))"/>
    <text class="tape-hdg" x="${C}" y="62">${hdg == null ? "no heading" : `${Math.round(hdg).toString().padStart(3, "0")}°`}</text>
  </svg>`;
}

/**
 * The heading tape of a turning ship. Built once; turning only slides the strip, so it can move on
 * every screen refresh.
 */
function liveTape(el) {
  const W = 400, C = W / 2, PX = 3, SPAN = 66;
  let ticks = "";
  for (let d = -70; d <= 430; d += 5) {
    const x = d * PX, big = d % 30 === 0;
    ticks += `<line x1="${x}" y1="${big ? 22 : 27}" x2="${x}" y2="34"/>` + (big ? `<text x="${x}" y="17">${((d % 360) + 360) % 360}</text>` : "");
  }
  const id = `tm${Math.random().toString(36).slice(2, 8)}`;
  el.innerHTML = `<svg class="tape-svg" viewBox="0 0 ${W} 64" preserveAspectRatio="xMidYMid meet" aria-hidden="true">
    <defs><linearGradient id="${id}g" x1="0" x2="1"><stop offset="0" stop-color="#fff" stop-opacity="0"/><stop offset=".2" stop-color="#fff"/><stop offset=".8" stop-color="#fff"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient><mask id="${id}" maskUnits="userSpaceOnUse" x="0" y="0" width="${W}" height="64"><rect width="${W}" height="64" fill="url(#${id}g)"/></mask></defs>
    <line x1="10" y1="34" x2="${W - 10}" y2="34" style="stroke:rgba(var(--k3fe0ff, 63, 224, 255), .35)"/>
    <g class="tape-ticks" style="stroke:rgba(var(--ka0dcff, 160, 220, 255), .7)" stroke-width="1.2" mask="url(#${id})"><g data-r="strip">${ticks}</g></g>
    <g data-r="mark"><path data-r="on" d="M0 22 l7 8 -7 8 -7 -8 z M-1 38 h2 v8 h-2 z"/><path data-r="off" d="M0 22 l10 8 -10 8 z"/></g>
    <path d="M${C} 40 l-6 9 h12 z" style="fill:rgb(var(--ke6f6ff, 230, 246, 255))"/>
    <text class="tape-hdg" data-r="num" x="${C}" y="62"></text>
  </svg>`;
  const q = (r) => el.querySelector(`[data-r="${r}"]`);
  const strip = q("strip"), mark = q("mark"), on = q("on"), off = q("off"), num = q("num");
  return (hdg, brg) => {
    strip.setAttribute("transform", `translate(${(C - hdg * PX).toFixed(2)} 0)`);
    num.textContent = `${(Math.round(hdg) % 360).toString().padStart(3, "0")}°`;
    const n = ((brg - hdg + 540) % 360) - 180, out = Math.abs(n) > SPAN - 4;
    mark.setAttribute("fill", Math.abs(n) < 10 ? "#5ff0a0" : Math.abs(n) < 45 ? "#ffc45a" : "#ff6b6b");
    mark.setAttribute("transform", `translate(${(C + Math.max(-SPAN + 4, Math.min(SPAN - 4, n)) * PX).toFixed(2)} 0)`);
    on.style.display = out ? "none" : "";
    off.style.display = out ? "" : "none";
    off.setAttribute("transform", n < 0 ? "scale(-1 1)" : "");
  };
}

/** Metres a second as km/h; in quantum in millions, or it wouldn't fit. */
const perHour = (ms) => { const v = ms * 3.6; return v < 1e6 ? `${Math.round(v).toLocaleString()} km/h` : `${(v / 1e6).toFixed(1)}M km/h`; };

/** Text lines under the compass. */
export function compassText(c) {
  const altRows = c.alt ? [["Altitude", c.alt.altText], ["Above ground", c.alt.groundText], ["Climb", c.alt.vsText]] : [];
  if (c.mode === "none") return { title: "No waypoint", big: "—", turn: "", rows: [["Speed", c.speed == null ? "—" : `${Math.round(c.speed)} m/s`], ...altRows], hint: c.note };
  const turn = c.turnText ? c.turnText : c.needle == null ? (c.offDeg == null ? "" : `${Math.round(c.offDeg)}° off course`) : Math.abs(c.needle) < 5 ? "Straight ahead" : `${Math.round(Math.abs(c.needle))}° ${c.needle > 0 ? "right" : "left"}`;
  if (c.mode === "space") return {
    title: c.name, big: dist(c.distance), turn: turn === "" ? c.reason : turn, hint: c.note,
    rows: [["Distance", `${c.guess ? "≈ " : ""}${dist(c.distance)}`], ["Speed", c.speed == null ? "—" : `${Math.round(c.speed).toLocaleString()} m/s`], ["Arrival", c.eta == null ? "—" : `≈ ${time(c.eta)}`], ["At max speed", c.atMax == null ? "—" : `≈ ${time(c.atMax)}`]],
  };
  return {
    title: c.name,
    big: dist(c.distance),
    turn,
    rows: [["Distance", dist(c.distance)], ...(c.trail ? [[c.closer ? "Getting closer" : "Getting farther", c.trail]] : [["Speed", c.speed == null ? "—" : `${Math.round(c.speed * 3.6)} km/h`]]), ["Arrival", c.eta == null ? "—" : `≈ ${time(c.eta)}`], ...altRows],
    hint: c.note,
  };
}

/** A compass + globe block (Dashboard panel, overlays). `follow` keeps you in the middle of the
 *  globe as you move. Returns { update(frame) }. */
export function mountNav(el, { es, globe = true, compass = true, onPick, look = "tape", ask = true, globeWhen = "planet", follow = false, view = "auto", zoom = null, controls = false, mapKey = "", chart = true, solid = true, disc = true, range = 0, wave = false, jumpLine = true, brief = false, kmh = false, level = false } = {}) {
  el.classList.add("navv", `navv-${look}`);
  el.classList.toggle("brief", brief); // over the game, nothing to read but figures: "figures" shows the flight's, "name" only how far it is
  el.innerHTML = `<div class="navv-cal" hidden></div>${compass ? `<div class="navv-cmp"><div class="navv-ask" role="status" hidden></div><div class="navv-name"></div><div class="navv-dial"></div>${level ? `<div class="navv-row"><div class="navv-level"></div><div class="navv-turn"></div></div>` : `<div class="navv-turn"></div>`}${ask ? `<div class="navv-find" hidden></div><div class="navv-trip" hidden><button type="button" data-a="stop_previous" title="Previous stop" aria-label="Previous stop">◂</button><span></span><button type="button" data-a="stop_next" title="Next stop">Next stop ▸</button></div>` : ""}<div class="navv-way" hidden></div><div class="navv-jump" hidden></div><div class="navv-route" hidden></div><div class="navv-read"><div class="navv-big"></div><dl class="navv-dl"></dl><p class="navv-hint"></p>${ask ? `<div class="navv-max" hidden><label>Max speed <input type="number" min="0" max="5000" step="10"> m/s</label> <button type="button" data-a="aim_reset" title="Rolled, or it points wrong? Learn your direction again">Find my direction again</button><small></small></div><details class="navv-chk" hidden><summary>Helmet showed another number?</summary><p>While you walked straight between your last two /showlocation, what number was in the middle of your helmet compass?</p><input type="number" min="0" max="359" step="1" placeholder="e.g. 120"> <button type="button" data-a="compass_check">Set</button> <button type="button" data-a="compass_reset">Reset</button><p class="navv-chk-msg"></p></details>` : ""}</div></div>` : ""}${globe ? `<div class="navv-globe">${compass ? "" : `<div class="navv-ask" role="status" hidden></div>`}${controls && disc ? `<div class="navv-dbar" hidden><span class="navv-rng"><button type="button" data-r="1" title="Zoom out: places farther away too" aria-label="Zoom out">−</button><b title="How far the disc reaches"></b><button type="button" data-r="-1" title="Zoom in: only places close to you" aria-label="Zoom in">+</button></span><button type="button" class="navv-swap"></button></div>` : ""}<div class="navv-gl"></div><div class="navv-disc" title="Closer to the middle is closer to you. Your waypoint is always at the edge." hidden></div><div class="navv-gcap"></div></div>` : ""}`;
  const high = compass && jumpLine ? makeJumpLine(el.querySelector(".navv-jump"), { choice: ask, redraw: () => draw() }) : null;
  const levelMark = compass && level ? mountLevel(el.querySelector(".navv-level")) : null;
  let lastFrame = null, g = null, faced = "", viewed = null, followed = null;
  const glide = smoothPoint((p) => g?.moveYou(p, fromLatLon(p)), () => g?.seen() ?? 0.0005); // you
  const cam = smoothPoint((p) => g?.turnTo(p), () => g?.seen() ?? 0.0005); // the globe turning
  const along = smoothPoint((p) => g?.moveJump(p.lat)); // the part of a quantum jump done (as `lat`)
  const nose = smoothHeading((h) => g?.setNose(h == null ? null : ourHeading(h, st.get()), h));
  const post = (a, body = {}) => fetch(`/api/nav/${a}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).then((x) => x.json()).catch(() => null);
  el.querySelector(".navv-trip")?.addEventListener("click", async (e) => { const a = e.target.closest("button")?.dataset.a; if (a) { await post(a); st.load(); } });
  const maxBox = el.querySelector(".navv-max");
  maxBox?.querySelector("button").addEventListener("click", async () => { await post("aim_reset"); st.load(); });
  maxBox?.querySelector("input").addEventListener("change", (e) => { setMaxSpeed(maxBox.dataset.ship ?? "", Number(e.target.value)); draw(); });
  let side = { key: "" };
  el.querySelector(".navv-chk")?.addEventListener("click", async (e) => {
    const a = e.target.closest("button")?.dataset.a;
    if (!a) return;
    const inp = el.querySelector(".navv-chk input"), msg = el.querySelector(".navv-chk-msg");
    if (a === "compass_check" && inp.value === "") { msg.textContent = "Type the number first."; return; }
    const r = await post(a, { helmet: Number(inp.value) });
    msg.textContent = r?.msg || r?.message || r?.error || (r ? "Done." : "Couldn't reach the app.");
  });
  // Turning is drawn on every screen refresh (smooth.js); the rest a few times a second.
  let tape = null, turnBrg = null, lastDraw = 0, frameAt = 0;
  const turn = smoothHeading((h) => {
    if (h == null || turnBrg == null) return;
    if (tape) { tape(h, turnBrg); return; }
    el.querySelector(".cmp-needle")?.setAttribute("transform", `rotate(${(((turnBrg - h + 540) % 360) - 180).toFixed(2)} 100 100)`);
  });
  const st = navState(() => draw(), es);
  // In space with a waypoint: your ship in the middle of a disc, or the star map (the button on the Dashboard's map).
  const DISC = "scdash.mapDisc", discOn = () => { try { return !controls || localStorage.getItem(DISC) !== "off"; } catch { return true; } };
  el.querySelector(".navv-swap")?.addEventListener("click", () => { localStorage.setItem(DISC, discOn() ? "off" : "on"); draw(); });
  // How far the disc reaches: the Dashboard's buttons or the mouse wheel on it; an overlay has its own setting.
  const RANGE = "scdash.discRange";
  const reach = () => { let r = range; if (controls) try { r = Number(localStorage.getItem(RANGE)) || 0; } catch { /* storage blocked */ } return RANGES.includes(r) ? r : 0; };
  const zoomDisc = (d) => { localStorage.setItem(RANGE, String(RANGES[Math.max(0, Math.min(RANGES.length - 1, RANGES.indexOf(reach()) + d))])); draw(); };
  el.querySelector(".navv-rng")?.addEventListener("click", (e) => { const d = Number(e.target.closest("button")?.dataset.r); if (d) zoomDisc(d); });
  if (controls) el.querySelector(".navv-disc")?.addEventListener("wheel", (e) => { if (el.querySelector(".navv-rng").hidden) return; e.preventDefault(); if (e.deltaY) zoomDisc(e.deltaY > 0 ? 1 : -1); }, { passive: false });
  /** Draws the disc and says whether it is shown. */
  function drawDisc(s, c, space, can) {
    const box = el.querySelector(".navv-disc"), swap = el.querySelector(".navv-swap"), yes = can && discOn();
    if (swap) { el.querySelector(".navv-dbar").hidden = !can; const t = yes ? "Star map" : "Your ship"; if (swap.textContent !== t) { swap.textContent = t; swap.title = yes ? "Show the star map instead" : "Show your ship in the middle and where to turn"; } }
    box.hidden = !yes;
    el.querySelector(".navv-gl").hidden = yes;
    el.classList.toggle("has-disc", yes);
    if (!yes) return false;
    const a = c.aim, r = reach(), rng = el.querySelector(".navv-rng");
    if (rng) {
      rng.hidden = !!a.step || a.right == null;
      rng.querySelector("b").textContent = rangeText(r);
      for (const b of rng.querySelectorAll("button")) b.disabled = RANGES[RANGES.indexOf(r) + Number(b.dataset.r)] == null;
    }
    const key = JSON.stringify([r, a.at_ms, a.step, a.off, a.right, a.up, c.stale, s.target, s.bookmarks.length, space]);
    if (box.dataset.key !== key) {
      box.dataset.key = key;
      const t = s.bookmarks.find((b) => b.id === s.target), goal = spaceGoal(s, space), on = goal?.body || (goal && isGlobe(t) ? t.name : ""), me = s.fix.pos;
      const kindOf = (n) => (s.kinds?.[n] ?? (isMoon(n) ? "moon" : "planet"));
      const from = (name, kind, pos) => ({ name, kind, m: straight(pos, me), v: seenFrom(a.way, a.up_way, { x: pos.x - me.x, y: pos.y - me.y, z: pos.z - me.z }) });
      const places = a.step ? [] : [...bodiesIn(s, space, s.been).filter((b) => b.name !== on).map((b) => from(b.name, kindOf(b.name), b.pos)),
        ...besidesBodies(s.bookmarks.filter((b) => b.local && b.frame === space && b.id !== s.target), s, space).map((b) => from(b.name, b.kind || "place", b.local))];
      box.innerHTML = `${discSvg({ aim: a, name: on || t.name, kind: on ? kindOf(on) : t.kind || "place", places, range: r, far: dist, stale: c.stale, wave })}${compass ? "" : `<b class="disc-turn"></b><small class="disc-far"></small>`}`;
    }
    const pane = controls && el.closest(".panel"), pic = box.querySelector("svg");
    if (pane) {
      // As big as the panel has room for.
      const r0 = pane.getBoundingClientRect(), scale = r0.width / (pane.offsetWidth || 1) || 1, room = Math.round((r0.bottom - box.getBoundingClientRect().top) / scale - 14), h = `${Math.max(170, room)}px`;
      if (pic.style.maxHeight !== h) pic.style.maxHeight = h;
    }
    if (!compass) {
      const [turn, far] = box.querySelectorAll(".disc-turn, .disc-far"), put = (e, t) => { if (e.textContent !== t) e.textContent = t; };
      put(turn, a.step ? c.reason : Math.abs(a.right ?? 0) > 90 ? `Behind you: ${c.turnText}` : a.off < 5 ? c.turnText : `Turn ${c.turnText}`);
      turn.dataset.ok = !a.step && a.off < 5 ? "1" : "0";
      put(far, `◆ ${c.name} · ${c.guess ? "≈ " : ""}${dist(c.distance)}`);
    }
    return true;
  }
  // What you uncovered of space, for its map: again after each /showlocation.
  let sky = { key: "", got: null };
  function uncovered(s, space) {
    const key = `${space}|${s.fix?.at_ms ?? 0}|${s.bookmarks.length}`;
    if (sky.key !== key) {
      sky = { key, got: sky.got?.body === space ? sky.got : null };
      fetch(`/api/nav/explored?body=${encodeURIComponent(space)}`).then((r) => (r.ok ? r.json() : null)).then((v) => { if (v && sky.key === key) { sky.got = v; draw(); } }).catch(() => {});
    }
    return { bodies: s.been ?? [], ground: [], legs: sky.got?.legs, paint: sky.got?.paint };
  }
  function draw() {
    const s = st.get();
    if (!s) return;
    const trip = jumpNow(s, lastFrame);
    // Moves you on from the last fix, waypoint or not.
    const ship = lastFrame?.vehicle?.state?.flight;
    dr.step(parked(ship) ? null : ship.instruments, Date.now(), s);
    if (compass) {
      const c = compassData(s, lastFrame);
      const t = compassText(c);
      if (kmh) t.rows = t.rows.map(([k, x]) => (k === "Speed" && c.speed != null ? [k, perHour(c.speed)] : k === "Climb" && c.alt && Math.abs(c.alt.vs) >= 0.5 ? [k, `${c.alt.vs > 0 ? "▲ +" : "▼ −"}${perHour(Math.abs(c.alt.vs))}`] : [k, x]));
      const hdg = lastFrame?.vehicle?.state?.flight?.instruments?.heading;
      const dial = el.querySelector(".navv-dial");
      turnBrg = c.mode === "compass" ? c.bearing : null;
      if (c.mode === "compass" && look === "tape") {
        tape ??= liveTape(dial);
        tape(turn.get() ?? hdg, turnBrg);
      } else {
        tape = null;
        const now = turn.get();
        dial.innerHTML = c.mode === "space" ? aimSvg(c.aim, ask ? 150 : 112, c.stale) : c.mode === "bearing"
          ? tapeSvg({ needle: 0, target: true, travel: c.travel }, c.bearing)
          : compassSvg(c.mode === "compass" && now != null ? { ...c, needle: ((turnBrg - now + 540) % 360) - 180 } : c, { size: look === "tape" ? 120 : 190 });
      }
      const tb = el.querySelector(".navv-trip");
      if (tb) {
        const tr = s.trip;
        tb.hidden = !tr?.on;
        if (tr?.on) tb.querySelector("span").textContent = `${tr.at + 1} of ${tr.stops.length}${tr.looping ? ` · round ${tr.laps + 1}` : ""}`;
      }
      // Which height to fly at, and whether to quantum part of the way.
      const rt = el.querySelector(".navv-route"), p = brief ? null : c.route;
      rt.hidden = !p;
      high?.update(lastFrame ? overPlanet(s, lastFrame, liveBody(lastFrame)) : null, c.route?.phase === "jump");
      if (p) {
        const key = `${p.text}|${p.why}|${Math.round((c.routeAlt ?? 0) / 100)}|${Math.round(c.distance / 500)}`;
        if (rt.dataset.key !== key) {
          rt.dataset.key = key;
          rt.dataset.phase = p.phase;
          rt.innerHTML = `<b>${esc(p.text)}</b>${ask ? profileSvg(p, { distance: c.distance, alt: c.routeAlt }) + (p.why ? `<small>${esc(p.why)}</small>` : "") : ""}`;
        }
      }
      // What to look for on the game's own map.
      const fd = el.querySelector(".navv-find"), gp = fd && gamePlace(s);
      if (fd) {
        fd.hidden = !gp;
        const [what, more] = gp ? gamePlaceText(gp, s.bookmarks.find((b) => b.id === s.target).name, c.mode === "space" ? c.distance : null) : ["", ""], html = `${what}${more ? `<small>${more}</small>` : ""}`;
        if (fd.dataset.key !== html) { fd.dataset.key = html; fd.innerHTML = html; fd.title = fd.querySelector("small")?.textContent ?? ""; }
      }
      const wb = el.querySelector(".navv-way");
      wb.hidden = !c.way || brief;
      if (!wb.hidden) wb.innerHTML = `${wayBar(c.way)}${ask ? `<small>Estimated flight path${c.max.value ? `, times at ${c.max.value.toLocaleString()} m/s` : ""}</small>` : ""}`;
      if (maxBox) {
        maxBox.hidden = !c.way;
        if (c.way) {
          const i = maxBox.querySelector("input");
          maxBox.dataset.ship = c.max.ship;
          if (document.activeElement !== i) i.value = c.max.set ?? "";
          i.placeholder = c.max.seen || "e.g. 1000";
          maxBox.querySelector("small").textContent = c.max.set ? "" : c.max.seen ? "Fastest seen in this ship; type its real max speed." : "The game doesn't tell it: type it here.";
        }
      }
      const tn = el.querySelector(".navv-turn");
      if (c.mode === "bearing") tn.innerHTML = `<span class="nv-was">You went <b>${c.travel != null ? Math.round(c.travel) : "?"}</b></span><span class="nv-face">Face <b>${Math.round(c.bearing)}</b></span>`;
      else tn.textContent = c.needle != null ? `${t.turn}${c.needle > 0 ? " ▸" : c.needle < 0 ? " ◂" : ""}` : c.reason || t.turn || "";
      tn.classList.toggle("why", c.needle == null && !!c.reason && c.mode !== "bearing");
      tn.dataset.ok = c.turnText ? (c.aim.off < 5 ? "1" : "0") : c.needle != null && Math.abs(c.needle) < (c.mode === "bearing" ? 15 : 10) ? "1" : "0";
      const chk = el.querySelector(".navv-chk");
      if (chk) chk.hidden = c.mode !== "bearing" || c.travel == null;
      el.querySelector(".navv-name").textContent = t.title;
      el.querySelector(".navv-big").textContent = !brief ? t.big : brief === "figures" && t.rows.length ? "" : c.distance != null ? `${c.guess ? "≈ " : ""}${dist(c.distance)}` : "";
      if (brief === "figures") {
        // Always the same places, so a glance finds them: speed in the ship's own unit, no sentences.
        const v = c.speed == null ? "—" : kmh ? perHour(c.speed) : lastFrame?.vehicle ? `${Math.round(c.speed).toLocaleString()} m/s` : `${Math.round(c.speed * 3.6)} km/h`, rows = t.rows.map(([k, x]) => (/^(Speed|Getting )/.test(k) ? ["Speed", v] : [k, x]));
        el.querySelector(".navv-dl").classList.toggle("four", rows.length === 4);
        el.querySelector(".navv-dl").innerHTML = rows.map(([k, x]) => `<dt>${k}</dt><dd>${esc(x)}</dd>`).join("");
      } else if (!brief) {
      el.querySelector(".navv-dl").innerHTML = t.rows.map(([k, v]) => `<dt>${k}</dt><dd>${esc(v)}</dd>`).join("");
      // Small overlays: the height advice takes the place of the note, so nothing gets cut off.
      el.querySelector(".navv-hint").textContent = p && !ask ? "" : `${t.hint || ""}${ask ? "" : c.quick ?? ""}`;
      }
    }
    // Calibrating: countdown to the next /showlocation.
    const cal = el.querySelector(".navv-cal");
    cal.hidden = !s.calibrating;
    if (s.calibrating) cal.textContent = calibText(s.calibrating);
    const say = s.calibrating ? "" : askLocation(lastFrame, s) || atStop(s, lastFrame), sayEl = el.querySelector(".navv-ask");
    if (sayEl.textContent !== say) sayEl.textContent = say;
    sayEl.hidden = !say;
    el.classList.toggle("asking", !!say && compassData(s, lastFrame).needle == null); // an empty dial makes room
    const gEl = el.querySelector(".navv-globe");
    const gShow = globe && (globeWhen !== "waypoint" || spaceWay(s, lastFrame) || flyingToWaypoint(s, lastFrame) || (s.target != null && onJump(s, lastFrame)));
    if (gEl) gEl.hidden = !gShow;
    if (gShow) {
      // Which planet: where telemetry says you are now, else your last fix, else the waypoint.
      // In quantum to a planet or moon: that one.
      const bound = onJump(s, lastFrame) ? jumpBody(s, lastFrame) : null;
      const space = bound ? "" : spaceMap(s, lastFrame);
      const live = space || bound?.body || placeBody(s, lastFrame);
      const tgt = s.bookmarks.find((b) => b.id === s.target);
      const frameOfName = (n) => (n && (s.fix?.body_key === n && s.fix.frame) || s.bookmarks.find((b) => b.body_key === n && b.frame)?.frame || (s.spins?.[n] ? n : "")) || "";
      const fr = trip?.frame || space || (live && frameOfName(live)) || (bound ? "" : s.fix?.frame || tgt?.frame || "");
      const body = live || (fr ? fr.replace(/^game:/, "") : "") || bodyOf(s.fix) || bodyOf(tgt);
      const cap = el.querySelector(".navv-gcap");
      g ??= makeMap(el.querySelector(".navv-gl"), { onPick, view, zoom, controls, key: mapKey });
      const nc = disc && chart && !trip && !bound && isSpace(fr) ? compassData(s, lastFrame) : null;
      if (drawDisc(s, nc, fr, nc?.mode === "space" && inShip(lastFrame))) {
        const text = nc.stale ? "You turned since: type /showlocation again" : `${reach() && !nc.aim.step ? `Places up to ${rangeText(reach())} away. ` : ""}From /showlocation ${time((Date.now() - s.fix.at_ms) / 1000)} ago.${nc.quick ?? ""}`;
        if (cap.textContent !== text) cap.textContent = text;
        faced = ""; glide.set(null); cam.set(null); nose.set(null); followed = null;
        return;
      }
      const pts = besidesBodies(s.bookmarks.filter((b) => b.local && fr && b.frame === fr), s, fr), mini = chart && isSpace(fr);
      const away = arrived?.lost || (inQuantum(lastFrame) && !trip); // you left the last known place
      const you = isSpace(fr) ? spaceFix(s, fr) : !away && s.fix?.local && fr && s.fix.frame === fr ? (dr.ok ? fromLatLon(dr) : s.fix.local) : null;
      const to = pts.find((b) => b.id === s.target);
      const spot = away && bound?.spot?.local && bound.spot.frame === fr ? bound.spot : null; // where the jump goes
      const keep = follow && !isSpace(fr) && (you || spot);
      const seen = `${body}|${you && to ? to.id : ""}|${trip ? trip.id : spot ? spot.id : ""}`;
      if (keep) faced = "";
      else if (faced !== seen) { faced = seen; if (trip) g.faceWay(fromLatLon(trip.from), fromLatLon(trip.to)); else if (you && to) g.faceWay(you, to.local); else if (you || spot || !away || viewed !== fr) g.face(you || spot?.local || pts.at(-1)?.local); }
      viewed = fr;
      // The middle of the way is in the centre, or (following you on foot) you are.
      const mid = !keep || !!lastFrame?.vehicle;
      const via = to && you ? routeNow(s, lastFrame)?.via?.id : null;
      // On the way somewhere on a planet: only you and where you go, nothing else. Without a waypoint your spots, to pick one.
      const stops = s.trip?.on ? (s.trip.looping ? s.trip.stops : s.trip.stops.slice(s.trip.at)) : [], going = [s.target, via, ...stops];
      const shown = isSpace(fr) || !to ? pts : pts.filter((b) => going.includes(b.id));
      g.draw({ ...mapExtras(s, fr, mini ? uncovered(s, fr) : null), ...(mini ? { explore: false, mini, solid, name: fr } : {}), space: isSpace(fr), follow, mid, alt: lastFrame?.vehicle?.state?.flight?.instruments?.altitude, points: shown.map((b) => mapSpot(b, s)), ...(isSpace(fr) ? {} : { path: [], crumbs: [], legs: [] }), you: !you ? null : (keep && followed === fr && glide.get() && fromLatLon(glide.get())) || you, jump: trip ? { from: trip.from, to: trip.to, p: along.get()?.lat ?? trip.p } : null, rim: follow, target: s.target, via });
      nose.set(trip || isSpace(fr) ? null : lastFrame?.vehicle?.state?.flight?.instruments?.heading);
      along.set(trip ? { lat: trip.p, lon: 0, r: 1 } : null);
      if (keep) {
        const now = latLon(you || spot.local), jumped = followed !== fr;
        // Flying somewhere: turned so the arc of the way shows from the side. Else you in the middle.
        const way = trip ? [trip.from, trip.to] : you && to && lastFrame?.vehicle ? [now, latLon(to.local)] : null;
        const key = trip ? `j${trip.id}` : way ? `w${to.id}` : "";
        if (side.key !== key) side = { key };
        const v = way && viewOfWay(...way, side.side);
        if (v) side.side = v.side;
        glide.set(you ? now : null, jumped);
        cam.set(v ?? now, jumped);
        followed = fr;
      } else { glide.set(null); cam.set(null); followed = null; }
      const off = s.bookmarks.filter((b) => !b.local && bodyOf(b) === body).length;
      const al = altInfo(lastFrame?.vehicle?.state?.flight?.instruments);
      if (trip) cap.textContent = `Quantum to ${trip.name}${trip.left != null ? ` · ${dist(trip.left)} left` : ""} · place on the arc is estimated`;
      else if (bound) {
        const q = lastFrame.vehicle.state.quantum_travel;
        cap.textContent = `Quantum to ${bound.name}${same(bound.name, body) ? "" : ` · ${body}`}${q.remaining_distance_m != null ? ` · ${dist(q.remaining_distance_m)} left` : ""}`;
      } else cap.textContent = (lastFrame ? "" : "Game not running: your saved spots · ") + (!body ? "Not at a planet or moon" : isSpace(body) ? `${spaceTarget(s)}${body} · ${skyShort(skyNow(body), aheadIn(s, body)) || "seen from above, ▲▼ = higher or lower"}` : !fr ? `${body} · not calibrated yet (Exploration page)` : `${body}${off ? ` · ${off} spot${off > 1 ? "s" : ""} not placed` : ""}`) + (al ? ` · alt ${al.text} · ${al.vsText}` : "");
    }
  }
  // Keep the calibration countdown ticking without telemetry too.
  setInterval(() => {
    if (lastFrame && Date.now() - frameAt > GONE_MS) { lastFrame = null; jump = null; turn.set(null); levelMark?.(null); draw(); }
    else if (st.get()?.calibrating) draw();
  }, 1000);
  return {
    /** Call with every telemetry frame. */
    update(frame) {
      lastFrame = frame;
      frameAt = Date.now();
      if (compass) turn.set(frame?.vehicle?.state?.flight?.instruments?.heading);
      levelMark?.(frame);
      const now = Date.now();
      if (!inQuantum(frame)) seeSpeed(frame);
      if (now - lastDraw > 180) { lastDraw = now; draw(); }
    },
    state: st,
    setGlobeWhen(w) { globeWhen = w; draw(); },
  };
}

// The planet or moon from live telemetry (never the star system); same rule as nav.rs body().
// Ids of planets and moons: "Nyx1", "Stanton2b" or the older "OOC_Stanton_2b_Daymar".
/** The planet or moon you're at, unless that name is a place of another type (a lone station). */
export function placeBody(state, frame) {
  const n = liveBody(frame), k = state?.kinds?.[n];
  return (k ? k === "planet" || k === "moon" : !state?.bookmarks?.some((b) => b.found === n && isSpace(bodyOf(b)))) ? n : "";
}
const isBodyId = (id) => /^[A-Za-z]+\d{1,2}[a-z]?$/.test(id || "") || /^OOC_[^_]+_[^_]+/.test(id || "");
export function liveBody(frame) {
  const h = frame?.actor?.state?.location?.hierarchy ?? [];
  const sys = h[0]?.display_name ?? "";
  const star = (l) => { const i = (l.id || "").toLowerCase(); return i.endsWith("star") || i.includes("solarsystem") || SYSTEMS.some((n) => n.toLowerCase() === (l.display_name || "").trim().toLowerCase()) || l.display_name === sys; };
  const rest = h.slice(1).filter((l) => !star(l));
  const isBody = (l) => isBodyId(l.id);
  const b = [...rest].reverse().find(isBody);
  return (b ?? rest[0])?.display_name ?? "";
}

/**
 * On (or just above) a planet or moon right now, from telemetry: not in quantum; in a ship the
 * game reports an altitude; on foot the location names a planet or moon.
 */
/**
 * In a ship near a planet (the game reports altitude only there): altitude above sea level,
 * height above the ground below, and climb/descent rate. Null otherwise.
 */
export function altInfo(ins) {
  if (typeof ins?.altitude !== "number") return null;
  const m = (v) => (Math.abs(v) < 10000 ? `${Math.round(v).toLocaleString()} m` : `${(v / 1000).toFixed(1)} km`);
  const vs = ins.vertical_speed_indicator ?? 0;
  const ground = typeof ins.radar_altitude === "number" && ins.radar_altitude > 0 ? ins.radar_altitude : null;
  return {
    altitude: ins.altitude, ground, vs,
    altText: m(ins.altitude), groundText: ground == null ? "—" : m(ground),
    text: ground != null && ground < ins.altitude - 1 ? `${m(ins.altitude)} · ${m(ground)} above ground` : m(ins.altitude),
    vsText: Math.abs(vs) < 0.5 ? "level" : `${vs > 0 ? "▲ +" : "▼ "}${Math.abs(vs) < 100 ? vs.toFixed(1) : Math.round(vs)} m/s`,
  };
}

/** A waypoint is set and you're in a ship on or near a planet or moon. */
export function flyingToWaypoint(state, frame) {
  return state?.target != null && !!frame?.vehicle && onPlanet(frame);
}

/** At the controls or in a seat of any vehicle, not walking about. */
export function aboard(frame) {
  return !!frame?.vehicle?.state && !/_(ON_FOOT|EVA)$/.test(frame.actor?.state?.locomotion ?? "");
}
/** The same in a ship, not in a ground vehicle or boat. */
export const inShip = (frame) => aboard(frame) && !/_(GROUND|BOAT)$/.test(frame.vehicle.state.type ?? "");

/** "Calibrating Nyx I · 1 of 3 · next /showlocation in 0:42" (or "now"). */
export function calibText(c, now = Date.now()) {
  if (!c.count) return `Calibrating ${c.body}: stand still and type /showlocation (point 1 of 3)`;
  const left = Math.ceil(((c.next_ms ?? 0) - now) / 1000);
  return left > 0
    ? `Calibrating ${c.body} · ${c.count} of 3 taken · next /showlocation in ${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`
    : `Calibrating ${c.body} · type /showlocation now (point ${c.count + 1} of 3)`;
}

export function onPlanet(frame) {
  const veh = frame?.vehicle?.state;
  const qt = veh?.quantum_travel;
  if (qt?.eta_seconds != null || qt?.remaining_distance_m != null) return false;
  const h = frame?.actor?.state?.location?.hierarchy ?? [];
  const body = h.slice(1).some((l) => isBodyId(l.id));
  // Ground vehicles and ships that are off have no instruments: then the names decide (as in nav.rs).
  if (veh?.flight?.instruments) return typeof veh.flight.instruments.altitude === "number";
  return body;
}
