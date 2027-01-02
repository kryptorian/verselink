// Exploration: the map of the star systems and planets you've been to, with everything you put on it:
// spots saved from the game's /showlocation, pictures of places, marked water, heights and caves, and the maps friends
// share. All of it is kept on this PC. Waypoint and trips are on the Trip page (trip/locations.js).
import { connectTelemetry } from "../common.js";
import { smoothHeading } from "../smooth.js";
import { besidesBodies, spaceGoal, compassData, liveBody, routeNow, ourHeading, gameNumber, whereNow, mapExtras, mapSpot, isSpace, spaceFix, spaceMap, spaceOf, bodiesIn, radiusOf, aheadIn, noteNav, moveOn, SYSTEMS, GONE_MS } from "../navview.js";
import { mountMarks } from "../marks.js";
import { initSide, showTab } from "./side.js";
import { openMenu } from "./menu.js";
import { initSpots } from "../trip/spots.js";
import { sessionOnMap } from "../trip/history.js";
import { initSharing, ownName } from "../trip/sharing.js";
import { ICONS, icon as picIcon, iconsOf, pressed, pins, describe, openCut, openPost, shotUrl } from "../trip/pictures.js";
import { colourOf, setColour, makers, called } from "../trip/people.js";
import { quantumNow, landed } from "../trip/quantum.js";
import { jumpNow } from "../trip/jumpheight.js";
import { span } from "../when.js";
import { noteSky, skyNow, skySpace, skyText } from "../sky.js";
import { uiIcon, fillIcons } from "../icons.js";
fillIcons();
let liveFrame = null, liveAt = 0;
import { KIND_LABEL, fromLatLon, latLon } from "../trip/globe.js";
import { makeMap } from "../trip/map.js";
import { standing, EDGE, GATE } from "../trip/galaxy.js";
import { isMoon, planetColour } from "../trip/artwork.js";
import { WORLDS, worldOf } from "../trip/ground.js";
import { hasGuess, guessFor, setGuess } from "../trip/guess.js";
import { fieldAt } from "../trip/field.js";
import { metres as heightText } from "../trip/heights.js";
import { kindIcon } from "../placekinds.js";
import { ask, askText } from "/dialog.js";
import { initArea } from "./area.js";
import { openLayout } from "./layout.js";
import { openClear } from "./clear.js";
import { initMapper } from "./mapper.js";
import { initSurvey } from "./survey.js";

const $ = (id) => document.getElementById(id);
let state = { bookmarks: [], target: null, fix: null, guidance: null };
const NOTHING = { ground: [], bodies: [], legs: [] };
let explored = NOTHING, asked = ""; // what you uncovered of the map shown (/api/nav/explored)
let body = null, globe = null, faced = null;
let inGalaxy = false; // all star systems on the map, instead of `body`
let spots = null, past = null, shipNose = null; // past: a session from the history on the map
const icon = (k) => kindIcon(k);
let whose = null; // whose map: null: everyone's together, "": yours, or a friend's name
/** Spots on the map of the person picked. */
const theirs = (b) => whose == null || makers(b).includes(whose);
/** A spot for the map; with friends on it, everyone who marked it. */
function spotFor(b) {
  const p = mapSpot(b, state);
  if (!state.people?.length) return p;
  const who = makers(b);
  return { ...p, who, title: `${p.title}, marked by ${who.map((n) => esc(called(n))).join(", ")}`, deeds: [["Marked by", who.map((n) => `<i class="who-dot" style="background:${colourOf(n)}"></i>${esc(called(n))}`).join(", ")], ...p.deeds] };
}
/** The row to pick whose map you see, once a friend's is on yours. */
function renderWhose() {
  const el = $("gl-whose"), all = state.people ?? [];
  if (whose && !all.includes(whose)) { whose = null; asked = ""; }
  if (!all.length) whose = null;
  el.hidden = !all.length || galaxyShown();
  if (el.hidden) return;
  const pick = (v, label, dot) => `<button type="button" data-whose="${v}" aria-pressed="${v === (whose == null ? "all" : `by:${esc(whose)}`)}">${dot}${label}</button>`, dot = (n) => `<i class="who-dot" style="background:${colourOf(n)}"></i>`;
  const html = `<span class="sub">Whose spots</span>${pick("all", "Everyone", "")}${["", ...all].map((n) => pick(`by:${esc(n)}`, n ? esc(n) : "Me", dot(n))).join("")}${whose == null ? "" : `<label class="field-inline">Colour <input type="color" id="who-colour" value="${colourOf(whose)}"></label>`}${whose ? '<button type="button" data-forget>Remove these spots</button>' : ""}`;
  if (el.dataset.key !== html && document.activeElement?.id !== "who-colour") { el.dataset.key = html; el.innerHTML = html; }
}
async function pickWhose(who) {
  whose = who;
  await loadExplored(); render();
}
// Ore names for the mining-spot field: the Mining page's signal table if you edited it, else a few common ones.
function ores() {
  const t = localStorage.getItem("scdash.rsTable");
  const names = t ? t.split("\n").map((l) => l.split(",")[0].trim()).filter(Boolean) : ["Quantainium", "Bexalite", "Taranite", "Laranite", "Agricium", "Hephaestanite", "Titanium", "Gold", "Copper", "Iron", "Hadanite", "Aphorite", "Dolivine"];
  $("nv-ores").innerHTML = names.map((n) => `<option value="${esc(n)}">`).join("");
}

const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const dist = (m) => (m == null ? "—" : m < 1000 ? `${Math.round(m)} m` : m < 1e6 ? `${(m / 1000).toFixed(1)} km` : m < 1e9 ? `${Math.round(m / 1000).toLocaleString()} km` : `${(m / 1e9).toFixed(2)} Gm`);
const ago = (ms) => { const s = Math.round(ms / 1000); return s < 60 ? `${s} s ago` : s < 3600 ? `${Math.round(s / 60)} min ago` : `${Math.round(s / 3600)} h ago`; };
const time = span;

async function post(action, body = {}) {
  const r = await fetch(`/api/nav/${action}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  const v = await r.json().catch(() => ({ ok: false, message: "No answer from the app." }));
  if (v.bookmarks) { state = v; noteNav(v); render(); }
  if (v.message) say(v.message, v.ok);
  return v;
}

const area = initArea({ state: () => state, post, say: (t, ok) => say(t, ok), draw: () => drawMap(), reload: () => loadExplored() });

let saying = 0;
/** A line at the bottom of the window: the map and the buttons are far apart on this page. */
function say(text, ok = true) {
  const m = $("nv-msg");
  m.textContent = text;
  m.className = `nv-msg ex-say ${ok ? "ok" : "bad"} on`;
  clearTimeout(saying);
  saying = setTimeout(() => m.classList.remove("on"), Math.max(6000, text.length * 90));
}

function render() {
  const { fix } = state;
  $("nv-auto").checked = !!state.auto;
  $("nv-path").textContent = fix?.path?.length ? fix.path.join(" › ") : "—";
  $("fix-age").textContent = fix ? `Fix ${ago(Date.now() - fix.at_ms)}${fix.place ? ` · ${fix.place}` : ""}` : "No fix yet";
  renderWhose();
  renderGlobe();
  spots?.render();
}

// The planet view: one globe per planet or moon you have saved spots on (or are at now).
// Which planet or moon a spot belongs to. Spots saved before 0.4.55 may have no body name: then
// the place name instead.
const bodyOf = (b) => (!b ? "" : b.body_key ?? b.body ?? "");

// The map alone: also between fixes, while the estimate moves you on.
function drawMap() {
  if (globe && galaxyShown()) { drawGalaxy(); return; }
  if (!globe || !body) return;
  const { target, fix } = state, bookmarks = state.bookmarks.filter((b) => theirs(b) || b.id === target);
  const placed = besidesBodies(bookmarks.filter((b) => b.local && bodyOf(b) === body), state, body);
  const now = fix && bodyOf(fix) === body && fix.local ? whereNow(state) : null;
  const after = isSpace(body) ? landed(state, body) : null; // no /showlocation since the last jump
  const you = isSpace(body) ? spaceFix(state, body) ?? after?.pos ?? null : now?.pos ?? null, frame = isSpace(body) ? body : now?.frame ?? placed.at(-1)?.frame ?? "";
  const show = past?.body === body ? past : null;
  $("gl-past").hidden = !show;
  if (show) $("gl-past-name").textContent = show.title;
  const to = placed.find((b) => b.id === target);
  const seen = `${body}|${show?.t ?? ""}|${you && to ? to.id : ""}|${!you && !placed.length && !!firstSeen()}`;
  if (faced !== seen) {
    faced = seen;
    if (show) globe.face(show.path[Math.floor(show.path.length / 2)]);
    else if (you && to) globe.faceWay(you, to.local);
    else globe.face(you || placed.at(-1)?.local || firstSeen());
  }
  // Stations around a planet and asteroid areas belong on the map of its star system too.
  if (isSpace(body)) placed.push(...bookmarks.filter((b) => ["station", "rockstation", "asteroids", "nebula", "gate", "planet", "moon"].includes(b.kind) && !isSpace(bodyOf(b)) && Math.hypot(b.pos.x, b.pos.y) > 2e7 && spaceOf(state, bodyOf(b)) === body).map((b) => ({ ...b, local: b.pos })));
  const space = isSpace(body), extras = mapExtras(state, frame, explored.body === body ? explored : NOTHING), h = space ? null : shipNose?.get();
  $("gl-cave").hidden = !state.cave_ask;
  if (state.cave_ask) $("gl-cave").firstElementChild.textContent = `One of your positions on ${state.cave_ask.body} is well below the ground around it. Is it a cave?`;
  askField(); askShore();
  globe.setNose(h == null ? null : ourHeading(h, state), h ?? null);
  const qt = space && !show && jump?.space === body && jump.pos ? { ...jump, when: jump.eta == null ? "" : time(jump.eta) } : null;
  globe.draw({
    ...extras, ...(space ? { paint: explored.body === body ? explored.paint : null } : planetView()), space, name: body, headed: after?.way, ...(qt ? { qt, sky: null, crumbs: [] } : {}), ...(show ? { path: show.path, crumbs: [], legs: [], fit: show.path } : {}),
    alt: liveFrame?.vehicle?.state?.flight?.instruments?.altitude, points: placed.map((b) => (b.kind === "gate" ? { ...spotFor(b), leads: leadOf(b) } : spotFor(b))).concat(space && !show ? unseenGates(systemOf(body)) : []), jumps: space ? neighbours(systemOf(body)) : [],
    jumpable: space || show ? null : jumpNow(state, liveFrame, body),
    beach: !space && !!fix && bodyOf(fix) === body && Date.now() - fix.at_ms < 600000, you: qt ? qt.pos : you, find, looking, placing, moving: !!moving && !space, target, via: you && to ? routeNow(state, liveFrame)?.via?.id : null,
  });
  const say = jump ? jumpText(jump) : space && !show ? after ? "This is about where your quantum jump ended. Fly straight and type /showlocation twice, about 10 seconds apart, and the map shows where you're heading." : skyText(you && liveFrame ? skyNow(body) : null, aheadIn(state, body), dist) : "";
  if ($("gl-ahead").textContent !== say) $("gl-ahead").textContent = say;
  $("gl-ahead").hidden = !say;
}

// ---- the star systems and the jump routes between them (trip/galaxy.js, crates/core/src/nav/galaxy.rs)
const systemOf = (b) => spaceOf(state, b, explored.bodies).match(/\((.+)\)/)?.[1] ?? "";
const notes = () => ({ routes: [], stars: [], lines: [], jumps: {}, leads: {}, ...state.galaxy });
/** Nothing of your own on the map yet: it begins with the galaxy. */
const galaxyShown = () => inGalaxy || (!body && !state.bookmarks.length && !state.fix && !explored.bodies.length && !!state.galaxy);
/** Every star system on the galaxy map. */
function starSystems() {
  const g = notes(), pairs = Object.keys(g.jumps).map((k) => k.split("|"));
  return [...new Set([...[...g.routes, ...g.lines, ...pairs].flat(), ...g.stars, ...Object.values(g.leads), g.here, ...[...state.bookmarks.map(bodyOf), bodyOf(state.fix), ...explored.bodies.map((b) => b.name)].filter(Boolean).map(systemOf), ...state.bookmarks.filter((b) => b.kind === "gate").map(leadOf)].filter(Boolean))];
}
/** The star system a jump point leads to: what you said, else the one in its name; "": not known. */
function leadOf(b) {
  const g = notes(), own = systemOf(bodyOf(b)), names = [...new Set([...SYSTEMS, ...g.stars, ...g.routes.flat()])];
  return g.leads[b.id] ?? names.find((n) => n !== own && ` ${b.name.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ")} `.includes(` ${n.toLowerCase()} `)) ?? "";
}
/** The lines: open routes, then those you added, then those from jump points on your map; your own jumps count on each. */
function links() {
  const g = notes(), all = new Map(), put = (a, b, how) => { const [x, y] = [a, b].sort(), k = `${x}|${y}`; if (a && b && a !== b && !all.has(k)) all.set(k, { a: x, b: y, how, jumps: g.jumps[k] ?? 0 }); };
  for (const [a, b] of g.routes) put(a, b, "route");
  for (const [a, b] of g.lines) put(a, b, "own");
  for (const k of Object.keys(g.jumps)) put(...k.split("|"), "route");
  for (const b of state.bookmarks) if (b.kind === "gate") put(systemOf(bodyOf(b)), leadOf(b), "spot");
  return [...all.values()];
}
const neighbours = (s) => links().filter((l) => l.a === s || l.b === s).map((l) => (l.a === s ? l.b : l.a)).sort();
/** How far a star system reaches as far as you know it, in metres: its planets and jump points. */
function edgeOf(name) {
  const space = `Space (${name})`, away = (p) => Math.hypot(p.x, p.y);
  return Math.max(1e10, ...bodiesIn(state, space, explored.bodies).map((b) => away(b.pos)), ...gatesOf(name).map((b) => away(b.pos) * (EDGE / GATE)));
}
const gatesOf = (name) => state.bookmarks.filter((b) => b.kind === "gate" && b.pos && systemOf(bodyOf(b)) === name);
const stand = () => standing(starSystems().sort().map((name) => ({ name })), links());
/** Routes whose jump point you haven't found yet: they stand at the edge, towards that system on the galaxy map, and say so. */
function unseenGates(name) {
  const known = gatesOf(name).map(leadOf), at = stand(), own = at.get(name);
  if (!own) return [];
  return neighbours(name).filter((n) => !known.includes(n) && at.has(n)).map((n, i) => {
    const p = at.get(n), a = Math.atan2(p[1] - own[1], p[0] - own[0]), r = (edgeOf(name) * GATE) / EDGE;
    return { id: -10 - i, name: `To ${n}`, kind: "gate", shot: "", note: "", deeds: [], guess: true, near: true, leads: n, area: 0, num: 0, pos: { x: Math.cos(a) * r, y: Math.sin(a) * r, z: 0 }, label: `To ${esc(n)} ?`, full: `Jump point to ${esc(n)}`, labelLen: n.length + 5, title: `Jump point to ${esc(n)}, its place is not known yet` };
  });
}
function drawGalaxy() {
  const g = notes(), here = g.here || systemOf(whereMe());
  const systems = starSystems().sort().map((name) => {
    const space = `Space (${name})`, planets = bodiesIn(state, space, explored.bodies).filter((b) => !(state.kinds?.[b.name] ? state.kinds[b.name] === "moon" : isMoon(b.name))), away = (b) => Math.hypot(b.pos.x, b.pos.y), k = EDGE / edgeOf(name);
    return { name, gates: Object.fromEntries(gatesOf(name).filter(leadOf).map((b) => [leadOf(b), [+(b.pos.x * k).toFixed(3), +(b.pos.y * k).toFixed(3)]])), here: name === here, added: g.stars.includes(name), places: state.bookmarks.filter((b) => systemOf(bodyOf(b)) === name).length, planets: planets.map((b) => ({ r: +(away(b) * k).toFixed(3), a: +Math.atan2(b.pos.y, b.pos.x).toFixed(3), colour: planetColour(b.name) })) };
  });
  $("gl-ahead").hidden = $("gl-past").hidden = true;
  globe.draw({ points: [], you: null, target: null, explore: true, name: "", galaxyOn: true, galaxy: { systems, links: links() } });
}
/** Another star system's map, all of it. */
function toStar(name, how) {
  globe.into(how, edgeOf(name), () => { past = null; inGalaxy = false; body = `Space (${name})`; render(); });
}
/** Out of a star system to all of them. */
function toGalaxy() {
  const from = body ? systemOf(body) : "";
  globe.outOf(isSpace(body) ? from : "", from ? edgeOf(from) : 0, () => { past = null; inGalaxy = true; homing = false; render(); });
}
/** Through a jump point (a spot's id) or just along the route to the star system `to`. */
async function throughJump(id, to = "") {
  const b = state.bookmarks.find((x) => x.id === id), from = systemOf(body), known = neighbours(from);
  to ||= (b && leadOf(b)) || (known.length === 1 ? known[0] : "");
  if (!to) {
    const said = (await askText("Which star system does this jump point lead to?", "", { ok: "Fly through" }))?.trim();
    if (!said || !(await post("galaxy", { do: "lead", id, a: said })).ok) return;
    to = notes().leads[id];
  }
  if (to === from) { say(`You are in ${to} already: this jump point must lead somewhere else.`, false); return; }
  homing = false;
  globe.through(from, to, () => { past = null; inGalaxy = false; body = `Space (${to})`; render(); });
}

/** What the wide map of a planet shows beside the spots. */
function planetView() {
  const seen = explored.body === body ? explored : null, s = spaceOf(state, body, explored.bodies), at = s && bodiesIn(state, s, explored.bodies).find((b) => b.name === body)?.pos;
  const air = liveFrame && !liveFrame.vehicle?.state ? liveFrame.actor?.environment ?? liveFrame.actor?.state?.environment : null;
  return {
    system: s, r: radiusOf(state, body), moon: (state.kinds?.[body] ?? (isMoon(body) ? "moon" : "")) === "moon", seen: seen?.ground.length ? part(seen.share) : "", paused: !!seen?.paused,
    // Light from the star, as on the space map.
    sun: at ? Math.atan2(at.y, -at.x) : -2.2,
    air: typeof air?.external_temperature === "number" ? `${Math.round(air.external_temperature)} °C, ${air.breathable_atmosphere ? "air you can breathe" : "no air to breathe"}` : "",
    heights: seen?.heights, spin: state.spin_detail?.[body],
    ...(area.on(body) ? { corners: area.corners() } : {}),
  };
}
// ---- land and seas as they may be, where nobody has been yet (trip/guess.js)
function renderGuess(space = isSpace(body)) {
  const box = $("gs");
  box.hidden = space || !hasGuess(body);
  if (box.hidden) return;
  const spots = state.bookmarks.filter((b) => b.local && bodyOf(b) === body).map((b) => ({ full: b.name, pos: b.local })), turn = gameNumber(state);
  const g = guessFor(body, spots, [Math.sin((turn(90) * Math.PI) / 180) < 0 ? -1 : 1, Math.cos((turn(0) * Math.PI) / 180) < 0 ? -1 : 1], state.spin_detail?.[body]), deg = Math.round((g.turn * 180) / Math.PI);
  $("gs-on").checked = g.on; $("gs-more").hidden = !g.on;
  if (document.activeElement !== $("gs-turn")) $("gs-turn").value = deg;
  $("gs-deg").textContent = `${deg}°`; $("gs-auto").hidden = g.by !== "hand";
  $("gs-how").textContent = g.by === "hand" ? "Turned by you." : g.by ? `Lined up with ${g.places.join(", ")}.` : "Not lined up with your map yet. Save an outpost that the game's star map names, such as Dohm's Complex or Nam's Hub, and it lines up by itself, or turn it here until it fits.";
}
// ---- pictures of places (trip/pictures.js)
let looking = null; // the picture the AI looks at: { id, text }
let find = ""; // places with this icon stand out
let moving = null; // a spot waiting for its new place: { id, name }
let placing = null; // a screenshot waiting for a click on the map: "shots/…"
/** What the map, its panel and the list do with a spot's picture. */
async function picture(what, id, k) {
  const b = state.bookmarks.find((x) => x.id === id);
  if (!b) return;
  const save = async (v) => { const r = await pins("look", { id, ...v }); if (r.error) say(r.error, false); };
  if (what === "icon") save(pressed(b, k));
  if (what === "describe") describe([id], say);
  if (what === "cut") openCut(b, say);
  if (what === "layout") openLayout(b, { save: (blocks) => post("blocks", { id, blocks }), say });
  if (what === "discord") openPost(b, say, { own: ownName(b), bodies: b.space ? "sh-systems" : "sh-bodies" });
  if (what === "rename") { const n = await askText("New name", b.name, { ok: "Rename" }); if (n != null) post("rename", { id, name: n }); }
  if (what === "about") { const t = await askText("What can you see there?", b.look?.about ?? "", { ok: "Save" }); if (t != null) save({ about: t }); }
}
function onLooking(v) {
  looking = v.id && !v.error && !v.done ? { id: v.id, text: `Gemma 4 is looking: ${v.step ? `${v.step} of ${v.of}` : "starting"}${v.left ? `, ${v.left} more waiting` : ""}` } : null;
  if (v.error) say(v.error, false);
  if (v.done) say("Gemma 4 has looked at it. Dashed icons: it isn't sure, press the ones that are right.");
  drawMap(); spots?.render();
}
/** Icons to search by: those of the places on this map. */
function renderFind(placed) {
  const have = Object.keys(ICONS).filter((k) => placed.some((b) => iconsOf(b).includes(k))), el = $("px-find");
  if (find && !have.includes(find)) find = "";
  const html = `<span class="sub">Show places with</span>${have.map((k) => `<button type="button" data-find="${k}" aria-pressed="${k === find}">${picIcon(k)}${ICONS[k][0]}</button>`).join("")}`;
  el.hidden = !have.length;
  if (el.dataset.key !== html) { el.dataset.key = html; el.innerHTML = html; }
}
/** Puts a screenshot on the map at its /showlocation, or where you clicked, and flies there. */
async function putPicture(shot, at = {}) {
  const v = await pins("put", { shot, ...at });
  if (v.error) { say(v.error, false); return null; }
  placing = null; toast();
  state = await fetch("/api/nav").then((r) => r.json());
  const b = state.bookmarks.find((x) => x.id === v.id);
  if (b && bodyOf(b)) { past = null; inGalaxy = false; body = bodyOf(b); }
  render();
  if (b?.local) globe.open(b.id); else say(`Saved ${b?.name}. It goes on the map once ${bodyOf(b) || "its planet"} is calibrated.`);
  return b;
}
const DONE = "scdash.pins.seen"; // the last screenshot you answered for
let offer = null;
/** The box for a new screenshot, or for the picture whose place you pick. */
function toast() {
  const el = $("px-toast"), shot = placing ?? offer?.shot;
  el.classList.toggle("moving", !!moving);
  if (moving) {
    el.hidden = false; el.classList.add("placing"); el.dataset.key = "";
    el.innerHTML = `<div><b>Where is ${esc(moving.name)}?</b><span class="sub">Click its place on the map. You can turn the planet and zoom in first. Esc leaves it where it is.</span></div><div class="row"><button class="btn small" type="button" data-px="stay">Cancel</button></div>`;
    return;
  }
  el.hidden = !shot;
  el.classList.toggle("placing", !!placing);
  if (!shot) { el.dataset.key = ""; return; }
  const f = offer?.fix, ready = !placing && f;
  const html = `<img src="${esc(shotUrl("thumb", shot))}" alt=""><div><b>${placing ? "Where was this?" : "New screenshot"}</b><span class="sub">${placing ? "Click its place on a planet, then press Put the picture here. In space, only a /showlocation around that time tells it." : f ? `/showlocation ${span(Math.max(1, Math.round(Math.abs(offer.at_ms - f.at_ms) / 1000)))} ${f.at_ms > offer.at_ms ? "after" : "before"} it${f.body ? `, ${esc(f.body)}` : ""}` : "No /showlocation around that time. Type it now if you're still there."}</span></div>
    <div class="row">${placing ? '<button class="btn small" type="button" data-px="cancel">Cancel</button>' : `${ready ? '<button class="btn small primary" type="button" data-px="put">Put it on the map</button><button class="btn small" type="button" data-px="post">Map and Discord</button>' : '<button class="btn small" type="button" data-px="pick">Pick its place</button>'}<button class="btn small ghost" type="button" data-px="no">Not this one</button>`}</div>`;
  if (el.dataset.key !== html) { el.dataset.key = html; el.innerHTML = html; }
}
async function lookForNew() {
  if (document.hidden) return;
  const v = await pins("");
  if (v.error) return;
  offer = v.new && !v.new.spot && localStorage.getItem(DONE) !== v.new.shot ? v.new : null;
  toast();
}
function initPictures(es) {
  $("px-find").addEventListener("click", (e) => { const k = e.target.closest("[data-find]")?.dataset.find; if (k) { find = find === k ? "" : k; renderGlobe(); } });
  $("px-toast").addEventListener("click", async (e) => {
    const what = e.target.closest("[data-px]")?.dataset.px, shot = offer?.shot;
    if (!what) return;
    if (what === "stay") { stopMoving(); return; }
    if (what === "cancel") { placing = null; toast(); drawMap(); return; }
    if (what === "pick") { placing = shot; toast(); drawMap(); return; }
    e.target.closest("button").disabled = true;
    const b = what === "no" ? null : await putPicture(shot);
    if (what === "no" || b) { localStorage.setItem(DONE, shot); offer = null; toast(); } else $("px-toast").dataset.key = "";
    if (what === "post" && b) picture("discord", b.id);
  });
  es?.addEventListener("pins", (e) => onLooking(JSON.parse(e.data)));
  // Not on a tablet: it never gets the screenshots.
  if (["127.0.0.1", "localhost", "[::1]", "tauri.localhost"].includes(location.hostname)) { lookForNew(); setInterval(lookForNew, 5000); }
}
/** From the Gallery: #show=<spot>, #put=<picture> at its /showlocation, #pick=<picture> with a click. */
function fromGallery() {
  const [, what, arg] = location.hash.match(/^#(show|put|pick)=(.+)$/) ?? [];
  if (!what) return;
  history.replaceState(null, "", location.pathname);
  const x = decodeURIComponent(arg);
  if (what === "put") putPicture(x);
  if (what === "pick") { placing = x; toast(); drawMap(); say("Pick the planet above the map, then click where you took it."); }
  if (what === "show") showSpot(+x);
}
/** Flies to a spot, on the map it belongs to. */
function showSpot(id) {
  const b = state.bookmarks.find((x) => x.id === id);
  if (!b) return;
  past = null; inGalaxy = false; homing = false; body = bodyOf(b) || body;
  render();
  if (b.local) globe.open(id); else say(`${b.name} isn't on a map yet: ${bodyOf(b) ? `calibrate ${bodyOf(b)} first.` : "the game named no planet where you saved it."}`, false);
}
/** From the star system in to this planet. */
const toPlanetBy = (name) => { if (!globe.enter(name)) toPlanet(name); };
/** Keeps a place on the ground as a spot; `aim`: it becomes the waypoint too. */
/** The next click on the planet is this spot's new place. */
function startMoving(b) {
  placing = null; moving = { id: b.id, name: b.name };
  if (bodyOf(b) !== body) { past = null; inGalaxy = false; body = bodyOf(b); render(); }
  toast(); drawMap();
  setTimeout(() => globe?.look(latLon(b.local), 6000), 80); // once the map is there
}
function stopMoving() { moving = null; toast(); drawMap(); }
async function moveTo({ lat, lon }) {
  const m = moving;
  if (!m) return;
  moving = null; toast();
  await post("move_to", { id: m.id, lat, lon });
  drawMap();
}
addEventListener("keydown", (e) => { if (e.key === "Escape" && moving) stopMoving(); });
async function dropAt({ lat, lon }, aim) {
  const was = state.target, name = aim ? null : await askText("What is it called?", "", { ok: "Save" });
  if (name === null && !aim) return;
  const v = await post("pin", { body, lat, lon }), id = v.ok ? v.target : null;
  if (id == null) return;
  if (!aim) { if (name.trim()) await post("rename", { id, name }); await post("target", { id: was ?? null }); say(`${name.trim() || "The spot"} is saved.`); }
  globe.open(id);
}
/** At a new position in space: is a field still around you? The answer paints it there, in its real shape bit by bit. */
let lastField = null; // your last yes: { space, x, y, r, kind }
function askField() {
  const f = state.fix, el = $("gl-field"), on = f && isSpace(body) && bodyOf(f) === body && localStorage.getItem("scdash.field.answered") !== String(f.at_ms);
  el.hidden = !on;
  if (!on) return;
  const kind = fieldHere(f.pos), text = kind ? `Your last position: are you still in the ${kind === "nebula" ? "nebula" : "asteroid field"}?` : "Your last position: is an asteroid field or a nebula around you?";
  if (el.dataset.kind === kind && el.dataset.on) return;
  Object.assign(el.dataset, { kind, on: "1" });
  el.firstElementChild.textContent = text;
  const show = { asteroids: kind !== "nebula", nebula: kind !== "asteroids" };
  for (const b of el.querySelectorAll("[data-field]")) { const k = b.dataset.field; b.hidden = k ? !show[k] : false; b.textContent = !k ? (kind ? "No, it ended here" : "No") : kind ? "Yes, still in it" : k === "nebula" ? "Nebula" : "Asteroids"; }
}
/** A position just taken at sea level: solid ground, a beach or water? The height is the same for all three. */
const SHORE_KEY = "scdash.shore.answered";
function askShore() {
  const a = state.shore_ask, el = $("gl-shore"), on = !!a && !past && !inGalaxy && a.body === body && localStorage.getItem(SHORE_KEY) !== String(a.t);
  if (on && el.dataset.t !== String(a.t)) { el.dataset.t = a.t; $("gl-shore-why").textContent = a.landed ? "Your ship stands here, so the map takes it for land. By the water? Then pick Beach." : "You're about at sea level. The game doesn't say whether that is land or water."; }
  el.hidden = !on;
}
async function answerShore(what) {
  const a = state.shore_ask;
  if (!a) return;
  localStorage.setItem(SHORE_KEY, String(a.t)); $("gl-shore").hidden = true;
  if (what === "beach") $("gl-beach").click();
  else if (what) { await post(what, { body: a.body, t: a.t }); loadExplored(); }
}
/** The kind of field you are in or just came from, as far as the map knows. */
function fieldHere(p) {
  const l = lastField?.space === body ? lastField : null, dabs = explored.body === body ? explored.paint?.dabs ?? [] : [], inside = fieldAt(dabs, p);
  if (inside) return inside;
  if (l && Math.hypot(p.x - l.x, p.y - l.y) < l.r * 40) return l.kind;
  const by = dabs.find((d) => d[3] && Math.hypot(p.x - d[0], p.y - d[1]) < d[2] * 3);
  return by?.[3] ?? state.bookmarks.find((b) => (b.kind === "asteroids" || b.kind === "nebula") && isSpace(bodyOf(b)) && bodyOf(b) === body && Math.hypot(p.x - b.pos.x, p.y - b.pos.y) < (b.area || (b.kind === "nebula" ? 1e7 : 1e6)) * 1.5)?.kind ?? "";
}
async function answerField(kind) {
  const f = state.fix, p = f?.pos, was = fieldHere(p), r = +$("gl-field-r").value, l = lastField?.space === body ? lastField : null, way = l ? Math.hypot(p.x - l.x, p.y - l.y) : Infinity;
  localStorage.setItem("scdash.field.answered", String(f.at_ms));
  $("gl-field").hidden = true;
  if (!kind) {
    lastField = null;
    // The field ends here: not what you said is in it.
    if (was) await paint([[p.x, p.y, Math.min(r, way / 2), ""]]);
    return;
  }
  // From your last yes to here you flew through it.
  const n = l?.kind === kind && way < r * 40 ? Math.ceil(way / (r * 0.4)) : 0;
  lastField = { space: body, x: p.x, y: p.y, r, kind };
  await paint([...Array.from({ length: Math.max(0, n - 1) }, (_, i) => { const t = (i + 1) / n; return [l.x + (p.x - l.x) * t, l.y + (p.y - l.y) * t, r, kind]; }), [p.x, p.y, r, kind]]);
  globe.follow();
}

/** Paints on the planet or the map of space shown ([dabs], "undo", "clear" or { world }), and takes over the map that comes back. */
async function paint(what) {
  const b = body, how = Array.isArray(what) ? { dabs: what.map(([a, o, r, k]) => [+a.toFixed(9), +o.toFixed(9), +r.toFixed(9), k]) } : typeof what === "string" ? { [what]: true } : what;
  const v = await fetch("/api/nav/paint", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ body: b, ...how }) }).then((r) => r.json()).catch(() => ({ error: "No answer from the app." }));
  if (v.error) { say(v.error, false); return; }
  if (b !== body) return;
  // On a friend's map your paint wouldn't show.
  if (whose) { pickWhose(null); say("Painted on your own map: now showing everyone's."); return; }
  if (whose === "") { loadExplored(); return; }
  explored = v.explored; renderGlobe();
}

let jump = null; // the quantum jump under way (quantum.js)
function jumpText(j) {
  const rest = j.left == null ? "" : `${dist(j.left)} left${j.eta != null ? `, about ${time(j.eta)}` : ""}. `;
  return `Quantum to ${j.name || "your destination"}: ${rest}${j.pos ? "You're about here on the line." : !j.to ? "It isn't on your map yet, so only the distance shows." : "The app doesn't know where you started, so only the distance shows."}`;
}
/** A jump begins: the map of the star system opens on it. */
function followJump() {
  const was = jump;
  jump = quantumNow(state, liveFrame, explored.bodies);
  if (!jump?.pos || was?.pos || past) return;
  inGalaxy = false; body = jump.space;
  renderGlobe();
  globe.show([jump.from, jump.to]);
}

/** Ground you uncovered on the planet shown, to turn it to when there's nothing else on it. */
function firstSeen() {
  const g = explored.body === body && explored.ground.at(-1);
  return g ? fromLatLon({ lat: g[0], lon: g[1], r: 1e6 }) : null;
}
/** What you uncovered of the map shown: again at every new position and as you fly. */
async function loadExplored() {
  const b = asked = body, who = whose;
  if (!b) return;
  const v = await fetch(`/api/nav/explored?body=${encodeURIComponent(b)}${who == null ? "" : `&who=${who ? encodeURIComponent(`by:${who}`) : "me"}`}`).then((r) => (r.ok ? r.json() : null)).catch(() => null);
  if (v && b === body && who === whose) { explored = v; renderGlobe(); }
}

/** Zoomed out of the planet: the map of its star system. */
function toSystem(how) {
  const s = spaceOf(state, body, explored.bodies);
  if (!s) { say(`The app doesn't know which star system ${body} is in: save a spot there or type /showlocation once.`, false); return; }
  past = null; inGalaxy = false; body = s;
  render();
  if (how) globe.leave(how, homing ? toMe : null); else globe.whole();
}
/** Another type for a spot on the space map; a place that is a planet after all gets its globe. */
async function setKind(id, kind) {
  if (id == null) { mapKind(kind); return; }
  const b = state.bookmarks.find((x) => x.id === id);
  if (!b) return;
  // A place the game named would get a map of its own and leave this one: a slip there is hard to undo by eye.
  if (b.found && (kind === "planet" || kind === "moon") && !await ask(`Is ${b.name} really a ${kind}? It gets a globe of its own instead of a spot. You can change it back there under "This is a".`, { ok: `Yes, a ${kind}` })) { globe?.open(id); return; }
  const v = await post("kind", { id, kind, ore: kind === "mining" ? (await askText("Ore (optional)", b.ore || "")) ?? "" : "" });
  // Show the globe it has now, where it can be changed back.
  if (v?.ok && b.found && (kind === "planet" || kind === "moon")) { body = b.found; await loadExplored(); render(); return; }
  if (!state.bookmarks.some((x) => x.id === id)) loadExplored();
}
/** What the planet of the map is, by the player: a planet, a moon, or a place in space after all. */
async function mapKind(kind) {
  const name = body, round = kind === "planet" || kind === "moon";
  if (!round && !await ask(`${name} is a ${KIND_LABEL[kind].toLowerCase()}, not a planet? It moves to the map of its star system, with your spots there. You can change it back.`, { ok: "Yes, move it" })) { renderGlobe(); return; }
  const s = spaceOf(state, name, explored.bodies), v = await post("mark", { name, kind });
  if (!v.ok || round) return;
  body = s || body; await loadExplored(); render();
  globe?.open(state.bookmarks.find((b) => b.found === name)?.id);
}
/** The map you are on: a planet once it can place you there, else the space you fly in. */
function whereMe() {
  const f = state.fix, on = bodyOf(f), sky = spaceMap(state, liveFrame);
  if (!f) return "";
  return !isSpace(on) && f.local && (!sky || state.bookmarks.some((b) => b.id === state.target && bodyOf(b) === on)) ? on : sky || on;
}
let homing = false; // on the way to you, over the map of space
/** Flies in to where you are, from wherever the map is: out of another planet, over the star system, and in. */
function toMe() {
  const b = whereMe(), system = (n) => (isSpace(n) ? n : spaceOf(state, n, explored.bodies));
  homing = false;
  if (!b || !globe) return false;
  past = null;
  if (!inGalaxy && body && b !== body && system(b) && system(b) === system(body)) {
    homing = true;
    if (!isSpace(body)) { globe.out(); return true; }
    if (globe.enter(b)) return true;
    homing = false;
  }
  inGalaxy = false; body = b;
  render();
  return globe.follow();
}
function toPlanet(name, how) {
  past = null; inGalaxy = false; body = name;
  if (how) globe.arrive({ ...how, me: homing });
  homing = false;
  render();
  if (!how) globe.fit();
}

const GALAXY = "*"; // its entry in the list of maps
function renderGlobe() {
  const { bookmarks, target, fix } = state;
  const bodies = [...new Set([bodyOf(fix), ...bookmarks.map(bodyOf), ...explored.bodies.map((b) => b.name), skySpace()].filter(Boolean))];
  const sel = $("gl-body");
  const info = $("gl-info");
  renderFound();
  if (!globe) globe = makeMap($("gl"), { controls: true, key: "trip", onOut: toSystem, onBody: toPlanet, onPaint: paint, onSystem: toStar, onGalaxy: toGalaxy, onJump: throughJump, onLine: async (a, b) => (await post("galaxy", { a, b })).ok, onRemove: (a, b) => post("galaxy", { do: "remove", a, b }), onSay: (t) => say(t, false), onKind: setKind,
    onPicture: picture, onBeach: async (lat, lon) => { const v = await post("beach", { lat, lon }); loadExplored(); return v.ok; },
    onPin: async (lat, lon) => { if (placing) return (await putPicture(placing, { body, lat, lon }))?.id ?? null; const v = await post("pin", { body, lat, lon }); return v.ok ? v.target : null; }, onCorner: (c) => area.corner(c), onMove: moveTo, onSize: async (id, m) => { await post("area", { id, m }); globe.open(id); }, onPick: (id) => post("target", { id: id === state.target ? null : id }) });
  // Each planet's star system has its map too.
  for (const b of [...bodies]) { const s = spaceOf(state, b, explored.bodies); if (s && !bodies.includes(s)) bodies.push(s); }
  const none = !bodies.length;
  if (state.galaxy) for (const s of starSystems()) if (!bodies.includes(`Space (${s})`)) bodies.push(`Space (${s})`);
  if (body && isSpace(body) && !bodies.includes(body)) bodies.push(body);
  const list = () => { sel.hidden = false; sel.innerHTML = `${state.galaxy ? `<option value="${GALAXY}"${galaxyShown() ? " selected" : ""}>✦ Galaxy</option>` : ""}${bodies.map((n) => `<option${!galaxyShown() && n === body ? " selected" : ""}>${esc(n)}</option>`).join("")}`; };
  if (galaxyShown()) {
    for (const i of ["gl-aim", "gl-cal", "gl-forget", "gl-kind-row", "gl-cal-how", "gl-high", "gl-world-row", "gl-share", "gl-fill", "gl-area", "gl-areas", "gl-cover", "gl-field", "gl-shore", "gl-cave", "px-find"]) $(i).hidden = true;
    $("gl-me").hidden = !whereMe();
    $("gl-legend").innerHTML = "";
    list(); drawGalaxy();
    info.textContent = `${none ? "Save a spot on a planet or moon and it shows up on its map. " : ""}The star systems and the jump routes between them. Click a system to fly in, drag to turn, the wheel zooms. The three open routes (Stanton, Pyro, Nyx) are drawn from the start; your own jumps shine brighter. With “Add a line” you put in a star system or a route before you have been there. How the systems stand to each other is our own drawing, not the real distance.`;
    return;
  }
  if (!bodies.length) {
    sel.hidden = true; $("gl-me").hidden = true; $("gl-cal").hidden = true; $("gl-forget").hidden = true; $("gl-kind-row").hidden = true; $("gl-cal-how").hidden = true; for (const i of ["gl-aim", "gl-high", "gl-world-row", "gl-share", "gl-fill", "gl-area", "gl-areas"]) $(i).hidden = true;
    faced = null;
    globe.draw({ points: [], you: null, target, explore: true, name: "" });
    $("gl-legend").innerHTML = "";
    info.textContent = bookmarks.length
      ? "None of your saved spots has a planet or moon name: the game named no planet or moon when they were saved (in space, or at a station). They're in the list under My spots."
      : "Save a spot on a planet or moon and it shows up here.";
    return;
  }
  if (past && !bodies.includes(past.body)) bodies.push(past.body);
  if (!bodies.includes(body)) body = spaceMap(state, liveFrame) || bodyOf(fix) && bodies.includes(bodyOf(fix)) ? bodyOf(fix) : bodies[0];
  list();
  const mine = bookmarks.filter((b) => bodyOf(b) === body && theirs(b));
  const placed = mine.filter((b) => b.local);
  const fixHere = fix && bodyOf(fix) === body;
  const after = isSpace(body) ? landed(state, body) : null; // no /showlocation since the last jump
  const you = isSpace(body) ? spaceFix(state, body) ?? after?.pos ?? null : fixHere && fix.local ? fix.local : null;
  if (asked !== body) loadExplored();
  renderFind(placed);
  drawMap();
  $("gl-me").hidden = !whereMe();
  const to = placed.find((b) => b.id === target), space = isSpace(body), route = you && to && !space ? routeNow(state, liveFrame) : null;
  const counts = Object.keys(KIND_LABEL).map((k) => [k, placed.filter((b) => (b.kind || "place") === k).length]).filter(([, n]) => n);
  $("gl-legend").innerHTML = counts.map(([k, n]) => `<div>${icon(k)} ${KIND_LABEL[k]} <b>${n}</b></div>`).join("") + (you ? `<div><i class="gl-you-dot"></i> You${(space ? skyNow(body)?.m > 0 : whereNow(state)?.guess) ? " (estimated since your last fix)" : " (last fix)"}</div>` : "") + (target != null && !space && placed.some((b) => b.id === target) ? `${route?.via ? `<div><i class="gl-way-dash jump"></i> Quantum to ${esc(route.via.name)}</div>` : ""}${route?.via?.itself ? "" : `<div><i class="gl-way-dash climb"></i> Climb</div><div><i class="gl-way-dash"></i> Cruise</div><div><i class="gl-way-dash down"></i> Come down</div>`}` : "");
  if (you && to && !space) $("gl-legend").insertAdjacentHTML("beforeend", `<div class="sub">The height of the path is drawn bigger than real.</div>`);
  const off = mine.filter((b) => !b.local);
  const rs = [...placed.map((b) => b.local), ...(you ? [you] : [])].map((p) => Math.hypot(p.x, p.y, p.z));
  const lines = [];
  if (space) lines.push("Click a planet to open it (the number is how many spots you saved there), or any other place to fly in to it and say what it is. The arrow at your place shows where you're heading: green towards your waypoint, orange or red off it, grey when it's only your last known direction. Only what you've been to is on this map: planets, places and the journeys between them appear as you travel. The drawings are ours, not how it looks in the game.", "Seen from above; the numbers are X / Y / Z, counted from the star as /showlocation does. Between two /showlocation the app moves you on along your line at your ship's speed.");
  else if (rs.length) lines.push(`About ${dist(Math.max(...rs))} from the centre at your highest fix.`);
  const spin = state.spins?.[body], seen = explored.body === body ? explored : null;
  if (!space && spin && seen) lines.push(whose ? `The spots ${whose} shared with you.` : seen.ground.length ? `You uncovered ${part(seen.share)} of ${body}.` : `${body} is still covered: type /showlocation there and fly on, and the map clears along your way.`);
  else if (!space && seen?.waiting) lines.push(`You've been at ${seen.waiting} place${seen.waiting === 1 ? "" : "s"} here: calibrate ${body} once and that ground clears on the map.`);
  const hs = !space && spin ? seen?.heights : null, ups = hs?.ground.map((g) => g[2]) ?? [];
  $("gl-hole").textContent = state.in_cave ? "I'm out of the cave" : "I'm at a cave entrance"; $("gl-hole").classList.toggle("primary", !!state.in_cave);
  $("gl-high").hidden = !hs; $("gl-low").hidden = !ups.length;
  if (hs) $("gl-high").firstElementChild.textContent = ups.length ? `Heights: ${ups.length} place${ups.length === 1 ? "" : "s"}, ${heightText(Math.min(...ups))} to ${heightText(Math.max(...ups))} ${hs.sea ? (hs.zero ? "above the water you marked" : "above the game's sea level; stand at the water and press “I'm at the sea” to count from there") : "above your lowest one"}.` : "No heights here yet: type /showlocation on the ground.";
  if (!space && seen?.paint?.waiting) lines.push(`Marked water of ${body} is waiting: calibrate ${body} once and it shows.`);
  $("gl-share").hidden = !!whose || !mine.length;
  area.render(body, !space && !!spin && !whose, hs?.areas ?? []);
  $("gl-world-row").hidden = space; renderGuess(space);
  const look = $("gl-world"), ty = worldOf(body, state.worlds?.[body]);
  if (document.activeElement !== look) look.innerHTML = `${ty ? "" : '<option value="" selected>Not set</option>'}${Object.entries(WORLDS).map(([k, w]) => `<option value="${k}"${k === ty ? " selected" : ""}>${w.label}</option>`).join("")}`;
  $("gl-cover").hidden = space || !seen?.ground.length; $("gl-cover").dataset.body = body;
  const cal = state.calibrating;
  if (spin) lines.push(`${body} calibrated: one turn every ${spin.period_h.toFixed(1)} h. Spots there don't drift.`);
  const tgt = bookmarks.find((b) => b.id === target);
  if (tgt && !tgt.local && !(space && spaceGoal(state, body))) lines.push(`Your waypoint "${tgt.name}" isn't on the globe: ${!bodyOf(tgt) ? "it was saved where the game named no planet or moon." : bodyOf(tgt) !== body ? `it's on ${bodyOf(tgt)} (pick it above).` : `calibrate ${body} first.`}`);
  if (off.length || (fixHere && !you)) {
    lines.push(`Not on the globe yet: ${[...off.map((b) => b.name), ...(fixHere && !you ? ["your last fix"] : [])].join(", ")}. The game gives star-system positions, and ${body} turns, so the app needs to learn how fast: calibrate ${body} once.`);
  }
  $("gl-forget").hidden = !spin; $("gl-forget").dataset.body = body;
  const cb = $("gl-cal");
  cb.hidden = space;
  const go = $("gl-aim"), aimed = tgt && isSpace(bodyOf(tgt)) && tgt.name === body;
  go.hidden = space || !spaceOf(state, body, explored.bodies); go.disabled = !!aimed;
  go.textContent = aimed ? `${body} is your waypoint` : `Set ${body} as waypoint`;
  $("gl-kind-row").hidden = space;
  const what = $("gl-kind"), is = state.kinds?.[body] ?? (isMoon(body) ? "moon" : "planet");
  if (document.activeElement !== what) what.innerHTML = Object.entries(KIND_LABEL).map(([k, l]) => `<option value="${k}"${k === is ? " selected" : ""}>${l}</option>`).join("");
  cb.textContent = cal ? `Stop calibrating (${cal.count} of 3)` : spin ? `Calibrate ${body} again` : `Calibrate ${body}`;
  cb.dataset.body = body;
  $("gl-cal-how").hidden = space || !(cal || (!spin && (off.length || (fixHere && !you))));
  $("gl-cal-how").innerHTML = cal
    ? `<b>Calibrating ${esc(cal.body)}: ${cal.count} of 3.</b> Stay where you are (landed, or standing still) and type <code>/showlocation</code> again, about a minute after the last one.`
    : `<b>Calibrate once per planet or moon:</b> land or stand still on it, press <b>Calibrate</b> (or say "calibrate planet"), then type <code>/showlocation</code> three times, about a minute apart. The app works out how the planet turns from your own positions, and all your spots there go on the globe.`;
  info.textContent = lines.join(" ");
}

/** A share as the player reads it: "12 %", "0.4 %", "a first bit". */
const part = (x) => (x >= 0.995 ? "all" : x >= 0.095 ? `${Math.round(x * 100)} %` : x >= 0.0005 ? `${(x * 100).toFixed(1)} %` : "a first bit");

/** Places the game named on a quantum course that aren't on the map yet. */
function renderFound() {
  const f = state.found ?? { on: true, hidden: 0, heard: [] }, html = f.heard.map((h) => `<li>${esc(h.name)}${h.body ? ` <span class="sub">${esc(h.body)}</span>` : ""}</li>`).join("");
  $("fd-on").checked = f.on;
  $("fd-heard").hidden = !f.heard.length;
  $("fd-count").textContent = f.heard.length;
  if ($("fd-list").innerHTML !== html) $("fd-list").innerHTML = html;
  $("fd-unhide").hidden = !f.hidden;
  $("fd-unhide").textContent = `Allow ${f.hidden === 1 ? "the place" : `the ${f.hidden} places`} you deleted again`;
}

// Everything needed to see why spots don't go on the globe (positions are the player's own).
function diagnostics() {
  const s = state;
  const P = (p) => (p ? `${p.x.toFixed(3)}, ${p.y.toFixed(3)}, ${p.z.toFixed(3)}` : "none");
  const f0 = liveFrame;
  const lines = [`VerseLink ${document.querySelector(".brand .ver")?.textContent ?? ""} locations diagnostics`, `Time now: ${Date.now()}`];
  lines.push(`Calibrated bodies: ${Object.keys(s.spins || {}).join(", ") || "none"}`);
  for (const [b, sp] of Object.entries(s.spin_detail || {})) lines.push(`  ${b}: centre ${sp.cx.toFixed(1)}, ${sp.cy.toFixed(1)} omega ${sp.omega.toExponential(4)} rad/s (${(Math.PI * 2 / Math.abs(sp.omega) / 3600).toFixed(2)} h) ref ${sp.t_ref_ms}`);
  lines.push(`Calibrating now: ${s.calibrating ? `${s.calibrating.body} ${s.calibrating.count}/3` : "no"}`);
  for (const l of s.calib_log || []) lines.push(`Calibration: ${l}`);
  const f = s.fix;
  lines.push(`Last fix: ${f ? `${P(f.pos)} at ${f.at_ms}; body "${f.body}" place "${f.place}"; game names: ${(f.path || []).join(" > ") || "-"}; on globe: ${f.local ? "yes" : "no"}` : "none"}`);
  if (s.prev) lines.push(`Fix before: ${P(s.prev.pos)} at ${s.prev.at_ms}`);
  lines.push(`Ship heading at those fixes: before ${s.prev?.heading ?? "none"}, last ${f?.heading ?? "none"}`);
  if (s.aim) lines.push(`Aim in space: ${JSON.stringify(s.aim)}`);
  if (s.space_compass?.length) lines.push(`Heading in space (flown, shown): ${s.space_compass.map(([a, h]) => `${a.toFixed(0)}/${h.toFixed(0)}`).join(" ")}`);
  if (s.sky) lines.push(`Map of space: ${JSON.stringify({ ...skyNow(s.sky.space), path: undefined })}; g-meter ${f0?.vehicle?.state?.flight?.instruments?.g_meter?.current ?? "none"}`);
  lines.push(`Waypoint: ${s.bookmarks.find((b) => b.id === s.target)?.name ?? "none"}`);
  for (const b of s.bookmarks) {
    if (b.frame) { lines.push(`Spot "${b.name}" frame "${b.frame}"`); }
    const why = b.local ? "on globe" : !bodyOf(b) ? "not placed: no planet name" : s.spins?.[bodyOf(b)] ? "not placed: ?" : `not placed: ${bodyOf(b)} not calibrated`;
    lines.push(`Spot "${b.name}" (${b.kind}): ${P(b.pos)} at ${b.saved_ms}; body "${b.body}" place "${b.place}"; names: ${(b.path || []).join(" > ") || "-"}; ${why}`);
  }
  const hts = explored.heights?.ground.map((g) => g[2]) ?? [];
  if (hts.length) { const by = [...hts].sort((a, b) => a - b); lines.push(`Heights of ${body}: ${hts.length}, lowest ${by[0]}, middle ${by[by.length >> 1]}, highest ${by.at(-1)}; the last ones ${hts.slice(-12).join(", ")}; 0 lies at ${explored.heights.zero ?? 0} m of the game; sea level ${explored.heights.sea ? "known" : "unknown"}, water ${explored.heights.water ? "yes" : "no"}`); }
  lines.push(`Uncovered of ${body}: ${explored.ground.length} pieces, ${explored.waiting ?? 0} waiting; places by themselves ${s.found?.on ? "on" : "off"}, heard of ${s.found?.heard.length ?? 0}`);
  const ins = f0?.vehicle?.state?.flight?.instruments;
  lines.push(`Live: ${f0 ? `in a vehicle: ${f0.vehicle?.state ? `yes (${f0.vehicle.state.name ?? "?"})` : "no"}; heading ${ins?.heading ?? "none"}; speed ${ins?.speed ?? "none"}; altitude ${ins?.altitude ?? "none"}; over the ground ${ins?.radar_altitude ?? "none"}; planet from telemetry "${liveBody(f0)}"; location: ${(f0.actor?.state?.location?.hierarchy ?? []).map((l) => `${l.display_name} [${l.id}]`).join(" > ") || "-"}` : "no telemetry frame yet"}`);
  const c = compassData(s, f0);
  lines.push(`Compass numbers: mirrored ${s.compass_mirror ?? "unknown"}, turned ${!!s.compass_turn}; helmet checks (app, helmet): ${(s.compass_samples || []).map(([r, h]) => `${r.toFixed(0)}/${h.toFixed(0)}`).join(" ") || "-"}`);
  for (const t of s.trail || []) lines.push(`  Fix ${t.at_ms}: to waypoint ${t.dist_m == null ? "-" : t.dist_m.toFixed(0) + " m"}; moved ${t.moved_m == null ? "-" : t.moved_m.toFixed(0) + " m"}; way ${t.travel_raw == null ? "-" : t.travel_raw.toFixed(0)} (shown ${t.travel == null ? "-" : t.travel.toFixed(0)})`);
  lines.push(`Compass: mode ${c.mode}; needle ${c.needle == null ? "none" : c.needle.toFixed(1)}; reason "${c.reason ?? ""}"; waypoint frame "${s.bookmarks.find((b) => b.id === s.target)?.frame ?? ""}"; fix frame "${s.fix?.frame ?? ""}"`);
  return lines.join("\n");
}

function start(es) {
  $("gl-diag").addEventListener("click", async () => {
    const text = diagnostics();
    try { await navigator.clipboard.writeText(text); }
    catch { const t = document.createElement("textarea"); t.value = text; document.body.append(t); t.select(); document.execCommand("copy"); t.remove(); }
    say("Diagnostics copied. Paste them into the chat with the developer.");
  });
  ores();
  $("nv-auto").addEventListener("change", (e) => post("auto", { on: e.target.checked }));
  const kindRow = () => { $("nv-ore-row").hidden = $("nv-kind").value !== "mining"; };
  $("nv-kind").addEventListener("change", kindRow);
  const extra = () => ({ name: $("nv-name").value, kind: $("nv-kind").value, ore: $("nv-kind").value === "mining" ? $("nv-ore").value : "", ...($("nv-jump").checked ? { jump: true } : {}), ...($("nv-space").checked ? { space: true } : {}) });
  $("nv-save").addEventListener("click", async () => { const v = await post("save", extra()); if (v.ok) { $("nv-name").value = ""; $("nv-jump").checked = $("nv-space").checked = false; } });
  $("gl-body").addEventListener("change", (e) => { homing = false; if (e.target.value === GALAXY) { toGalaxy(); return; } if (isSpace(e.target.value) && globe.go(systemOf(e.target.value))) return; inGalaxy = false; body = e.target.value; render(); if (isSpace(body)) globe.whole(); });
  $("gl-me").addEventListener("click", () => { if (!toMe()) say(isSpace(body) ? "The app doesn't know where you are now: type /showlocation." : `The app can't place you on ${body} yet: calibrate ${body} once.`, false); });
  // Your own hand on the map ends the flight.
  for (const k of ["pointerdown", "wheel"]) $("gl").addEventListener(k, () => { homing = false; }, { capture: true, passive: true });
  $("gl-past").addEventListener("click", () => { past = null; drawMap(); });
  $("gl-forget").addEventListener("click", async (e) => { const b = e.target.dataset.body; if (await ask(`Forget the calibration of ${b}?`, { ok: "Forget", danger: true })) post("forget_spin", { body: b }); });
  $("gl-kind").addEventListener("change", (e) => { e.target.blur(); mapKind(e.target.value); });
  $("gs-on").addEventListener("change", (e) => { setGuess(body, { off: !e.target.checked }); renderGuess(); drawMap(); });
  $("gs-turn").addEventListener("input", (e) => { const s = state.spin_detail?.[body]; setGuess(body, { turn: (e.target.value * Math.PI) / 180, spin: s ? { t: s.t_ref_ms } : null }); renderGuess(); drawMap(); });
  $("gs-auto").addEventListener("click", () => { setGuess(body, { turn: null }); renderGuess(); drawMap(); });
  $("gl-world").addEventListener("change", (e) => { e.target.blur(); paint({ world: e.target.value }); });
  $("gl-shore").addEventListener("click", (e) => { const b = e.target.closest("[data-shore]"); if (b) answerShore(b.dataset.shore); });
  $("gl-field").addEventListener("click", (e) => { const k = e.target.dataset.field; if (k != null) answerField(k); });
  $("gl-cave").addEventListener("click", async (e) => { const y = e.target.dataset.cave, a = state.cave_ask; if (y && a) { await post("cave", { ...a, yes: y === "1" }); loadExplored(); } });
  $("gl-hole").addEventListener("click", async () => { await post("cave_walk", { on: !state.in_cave }); loadExplored(); });
  $("gl-water").addEventListener("click", async () => { await post("water"); loadExplored(); });
  $("gl-dry").addEventListener("click", async () => { await post("land"); loadExplored(); });
  $("gl-beach").addEventListener("click", async () => {
    const h = liveFrame?.vehicle?.state ? shipNose?.get() ?? liveFrame.vehicle.state.flight?.instruments?.heading : null;
    // On foot the game doesn't say which way you look.
    if (typeof h !== "number") { say("Which side is the water? Click it on the map, then press “I'm on the beach, water is here”.", true); return; }
    await post("beach", { bearing: ourHeading(h, state) }); loadExplored();
  });
  $("gl-sea").addEventListener("click", async () => { await post("sea"); loadExplored(); });
  $("gl-low").addEventListener("click", async () => { await post("drop_height", { body }); loadExplored(); });
  $("gl-cal").addEventListener("click", (e) => post(state.calibrating ? "calibrate_cancel" : "calibrate", { body: e.target.dataset.body }));
  $("fd-on").addEventListener("change", (e) => post("found", { on: e.target.checked }));
  $("fd-unhide").addEventListener("click", () => post("found_unhide"));
  $("gl-aim").addEventListener("click", () => post("target_body", { body, space: spaceOf(state, body, explored.bodies), kind: state.kinds?.[body] ?? (isMoon(body) ? "moon" : "planet") }));
  $("gl-cover").addEventListener("click", async (e) => { const b = e.target.dataset.body; if (await ask(`Cover the map of ${b} again? Your spots stay.`, { ok: "Cover it", danger: true })) { await post("cover", { body: b }); loadExplored(); } });
  $("nv-fix").addEventListener("click", () => post("fix"));
  $("nv-paste-form").addEventListener("submit", (e) => { e.preventDefault(); post("fix", { text: $("nv-paste").value }); });
  $("nv-paste-save").addEventListener("click", () => post("save", { ...extra(), text: $("nv-paste").value }));
  const ctx = { state: () => state, theirs, post, picture, looking: () => looking };
  const sharing = initSharing({ ...ctx, say, shown: () => spots.listed() });
  $("gl-whose").addEventListener("click", async (e) => {
    const b = e.target.closest("button");
    if (b?.dataset.whose) pickWhose(b.dataset.whose === "all" ? null : b.dataset.whose.slice(3));
    else if (b && whose && await ask(`Take everything ${whose} mapped off your map? Your own spots and places you both marked stay. You can import the map again.`, { ok: "Remove it", danger: true })) { const v = await post("forget_person", { name: whose }); if (v.ok) pickWhose(null); }
  });
  $("gl-whose").addEventListener("input", (e) => { setColour(whose, e.target.value); drawMap(); });
  $("gl-whose").addEventListener("change", () => { document.activeElement.blur(); render(); });
  $("gl-share").addEventListener("click", () => sharing.list(state.bookmarks.filter((b) => bodyOf(b) === body)));
  // The right button on the map or on a spot of the list: everything you can do with it.
  const menu = (e, what) => openMenu(e, what, { ...ctx, say, body: () => body, target: () => state.target, share: sharing.open, pickShot: (b) => spots.pickShot(b), edit: (id) => { showTab("spots"); spots.edit(id); }, show: showSpot, open: (id) => globe.open(id), openBody: toPlanetBy, pin: dropAt, move: startMoving, survey: (at) => { survey.from(body, at); showTab("survey"); },
    aim: (name) => post("target_body", { body: name, space: spaceOf(state, name, explored.bodies) || body, kind: state.kinds?.[name] ?? (isMoon(name) ? "moon" : "planet") }) });
  $("gl").addEventListener("mapmenu", (e) => { homing = false; menu(e.detail, e.detail); });
  $("nv-list").addEventListener("contextmenu", (e) => { const li = e.target.closest("li[data-id]"); if (!li || e.target.closest("textarea, input")) return; e.preventDefault(); menu({ x: e.clientX, y: e.clientY }, { id: +li.dataset.id }); });
  spots = initSpots({ ...ctx, show: showSpot, share: sharing.open, onList: () => { $("tp-add-shown").hidden = !spots?.listed().some((b) => !state.trip?.stops.includes(b.id)); } });
  $("sp-clear").addEventListener("click", () => openClear({ bookmarks: state.bookmarks.filter(theirs), body, post }));
  $("tp-add-shown").addEventListener("click", () => post("trip_add", { ids: spots.listed().map((b) => b.id) }));
  let lastFix = null;
  // A new position: the map flies in to you, also when you open the page just after it.
  const take = (v) => {
    const fresh = v.fix && (lastFix === null ? Date.now() - v.fix.at_ms < 120000 && location.hash.length < 2 : v.fix.at_ms !== lastFix);
    state = v; lastFix = v.fix?.at_ms ?? 0; noteNav(v);
    render();
    if (fresh) { toMe(); loadExplored(); }
  };
  fetch("/api/nav").then((r) => r.json()).then(take).then(() => sessionOnMap(location.hash)).then((p) => { survey.load(); if (p) { past = p; inGalaxy = false; body = p.body; render(); } fromGallery(); });
  initPictures(es);
  initMapper(es);
  const marks = mountMarks($("ex-marks"), { es, nav: { get: () => state, load: loadExplored } });
  initSide();
  const survey = initSurvey({ state: () => state, body: () => body, post, say, radius: (b) => radiusOf(state, b), toMap: (b, at) => {
    showTab("ground"); past = null; inGalaxy = false; body = b; render(); loadExplored();
    setTimeout(() => globe?.look(at, at.size), 80); // once the map is there again
  } });
  es?.addEventListener("explored", survey.load);
  addEventListener("hashchange", fromGallery);
  es?.addEventListener("nav", (e) => { take(JSON.parse(e.data)); survey.load(); });
  es?.addEventListener("sky", (e) => noteSky(JSON.parse(e.data)));
  es?.addEventListener("explored", loadExplored);
  setInterval(render, 15000); // keep "x min ago" fresh
  // The planets here come from your saved spots, so they show with the game closed too: say so.
  setInterval(() => {
    if (liveFrame && Date.now() - liveAt > GONE_MS) { liveFrame = null; globe?.setNose(null); renderGlobe(); }
    $("gl-off").hidden = !!liveFrame;
  }, 1000);
  let checked = 0;
  const nose = shipNose = smoothHeading((h) => !isSpace(body) && globe?.setNose(h == null ? null : ourHeading(h, state), h));
  return (f) => {
    if (!liveFrame) $("gl-off").hidden = true;
    liveFrame = f; liveAt = Date.now();
    marks.frame(f);
    nose.set(f?.vehicle?.state?.flight?.instruments?.heading);
    // You move on between fixes (an estimate), and the path follows the advice.
    const n = Date.now();
    if (n - checked < 500) return;
    checked = n;
    moveOn(state, f);
    followJump();
    drawMap();
    survey.step();
  };
}

let frame = null;
const es = connectTelemetry({ onFrame: (f) => frame?.(f) });
frame = start(es);
