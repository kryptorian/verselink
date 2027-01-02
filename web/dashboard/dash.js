// Dashboard: the important things from every page on one screen. Panels collapse, move, hide and
// widen; the layout is saved as named profiles in the app's settings (this PC only).
import { inWords, onPick, openMoves } from "/command/moves.js";
import { span } from "../when.js";
import { connectTelemetry } from "../common.js";
import { SQUAD_BODY, mountSquad } from "./squad.js";
import { setIconText, fillIcons } from "../icons.js";
import { isDead, mountEcg } from "../ecgtrace.js";
import { MiniBeat } from "../minibeat.js";
import { VitalGauges, STYLES as VITAL_STYLES, isCards } from "../vitalgauges.js";
import { severity } from "../engineering/schematic.js";
import { ShipView, turretText } from "../ships/view.js";
import { shipToDraw, shipPicker } from "../turret.js";
import { TrendEstimator } from "../vitals/trend.js";
import { BodyCards, DESIGNS } from "../bodycards.js";
import { BodyModel, KEYS as CARDS, MAIN as MAIN_CARDS, NAMES as CARD_NAMES, cardsOff, setCardOff } from "../bodymodel.js";
import { ControlBoard } from "../controls.js";
import { renderWeapons, inTurretSeat, seatText, weaponsDiag } from "../weapons.js";
import { mountVoiceBar } from "../voicebar.js";
import { mountAiMeter } from "../aimeter.js";
import { updateQtPopup, qtPopupStyle, setQtPopup, qtSeeThrough, setQtSeeThrough } from "../qtpopup.js";
import { seeFuel, fuelText, fuelLow } from "../qtfuel.js";
import { mountMarks } from "../marks.js";
import { fitNav } from "./navfit.js";
import { inShip, onPlanet, onJump, spaceWay, justPinged, jumpBody, mountNav, GONE_MS } from "../navview.js";
import { smoothHeading } from "../smooth.js";
import { measure, backgroundLook } from "../bgdim.js";
import { ask, askText } from "/dialog.js";
fillIcons();

const $ = (id) => document.getElementById(id);
const pct = (v) => (v == null ? "—" : `${Math.round(v * 100)}%`);
const nameOf = (l) => l?.display_name || l?.id || "";
const QT = "QUANTUM_TRAVEL_STATE_";
const fmtDist = (m) => (m == null ? "—" : m >= 1e9 ? `${(m / 1e9).toFixed(2)} Gm` : m >= 1e6 ? `${(m / 1e6).toFixed(1)} Mm` : m >= 1e3 ? `${(m / 1e3).toFixed(1)} km` : `${Math.round(m)} m`);
const fmtEta = (s) => (s == null ? "—" : s >= 86400 ? span(s) : s >= 3600 ? `${Math.floor(s / 3600)}:${String(Math.floor((s % 3600) / 60)).padStart(2, "0")}:${String(Math.floor(s % 60)).padStart(2, "0")}` : `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`);
const fmtMin = (s) => (s >= 86400 ? span(s) : s >= 3600 ? `${Math.floor(s / 3600)}h ${Math.round((s % 3600) / 60)}m` : `${Math.max(1, Math.round(s / 60))} min`);
const km = (k) => (k >= 1e6 ? `${(k / 1e6).toFixed(1)}M km` : k >= 1e4 ? `${Math.round(k / 1e3)}k km` : `${Math.round(k).toLocaleString()} km`);

// ------------------------------------------------------------------ panels

const PANELS = [
  { id: "trip", title: "Quantum trip", href: "/trip/", body: `
      <div class="d-row"><b class="d-big" id="d-trip-state">Idle</b><span class="sub" id="d-trip-dest"></span></div>
      <div class="d-bar"><i id="d-trip-bar"></i></div>
      <dl class="d-kv"><dt>ETA</dt><dd id="d-trip-eta">—</dd><dt>Remaining</dt><dd id="d-trip-rem">—</dd><dt>Speed</dt><dd id="d-speed">—</dd><dt>QT fuel</dt><dd id="d-qfuel">—</dd></dl>` },
  { id: "ship", title: "Ship", href: "/engineering/", body: `
      <div class="pfd">
        <div class="pfd-top"><b class="d-big" id="d-ship-name">No ship</b><span class="sub" id="d-ship-mode"></span><span class="pfd-chips" id="d-chips"></span></div>
        <div class="pfd-mid">
          <div class="tape l"><span class="tape-lab">Speed m/s</span><div class="tape-box" id="d-tape-spd"><div class="tape-marks"></div><b class="tape-ptr">—</b></div><span class="tape-sub" id="d-boost"></span></div>
          <div class="d-schem" id="d-schem"></div>
          <div class="tape r"><span class="tape-lab">Alt m</span><div class="tape-box" id="d-tape-alt"><div class="tape-marks"></div><b class="tape-ptr">—</b></div><span class="tape-sub" id="d-vs"></span></div>
        </div>
        <div class="pfd-hdg"><span class="tape-lab">HDG</span><div class="hdg-tape" id="d-hdg-tape"></div><b id="d-hdg">—</b><b class="pfd-g" id="d-g" title="G-force"></b></div>
        <p class="pfd-turret" id="d-turret" hidden><span></span></p><p class="pfd-pre" id="d-pre" hidden></p>
        <div class="pfd-bars">
          <div class="pb"><span>Hull</span><b id="d-hull">—</b><i id="d-hull-bar"></i></div>
          <div class="pb"><span>Shields</span><b id="d-shield">—</b><i id="d-shield-bar"></i></div>
          <div class="pb"><span>Hydrogen</span><b id="d-h2">—</b><i id="d-h2-bar"></i></div>
          <div class="pb"><span>QT fuel</span><b id="d-qtf">—</b><i id="d-qtf-bar"></i></div>
        </div>
        <div class="pfd-faces"><span class="sub" id="d-fuel"></span><div class="d-faces" id="d-faces"></div></div>
      </div>` },
  { id: "systems", title: "Systems", href: "/engineering/", body: `<div class="d-sys" id="d-sys"></div><p class="sub" id="d-attn"></p>` },
  { id: "vitals", title: "Vitals", href: "/vitals/", body: `
      <div class="d-heart"><span class="heart"><svg viewBox="-4 -4 32 30" aria-hidden="true"><defs><filter id="heart-glow" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="2.2" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs><path filter="url(#heart-glow)" d="M12 21s-8-5.2-10.4-10C-.3 6.9 2.4 2 6.6 2c2.3 0 4 1.3 5.4 3.2C13.4 3.3 15.1 2 17.4 2c4.2 0 6.9 4.9 5 9-2.4 4.8-10.4 10-10.4 10z"/></svg></span><canvas id="d-ecg" height="70"></canvas><b id="d-bpm">—</b></div>
      <div class="d-vitals d-tanks" id="d-vitals"></div><dl class="d-kv"><dt>Body temp</dt><dd id="d-temp">—</dd></dl><p class="bm-alert" id="d-v-alert" hidden></p><div class="d-scan" id="d-scan"></div>` },
  { id: "biomon", title: "Pilot vitals", href: "/vitals/", body: `
      <div class="bm-row"><canvas class="bm-ecg" id="d-bm-ecg"></canvas>
      <span class="bm-heart"><svg viewBox="0 0 20 18" aria-hidden="true"><path d="M10 17L2 9A4.6 4.6 0 0 1 10 3A4.6 4.6 0 0 1 18 9Z"/></svg><b id="d-bm-bpm">—</b></span></div>
      <div class="bm-tanks" id="d-bm-tanks"></div>
      <p class="bm-alert" id="d-bm-alert" hidden></p>` },
  { id: "location", title: "Location", href: "/trip/", body: `<b class="d-big" id="d-here">Unknown</b><div class="sub" id="d-here-path"></div><div class="chips" id="d-here-chips"></div>` },
  { id: "contract", title: "Contract", href: "/trip/", body: `<b id="d-contract">No tracked contract</b><div class="sub" id="d-con-meta"></div><p class="sub" id="d-objective"></p><div class="d-kills" id="d-kills"></div><div class="d-called" id="d-called" hidden><i></i><span></span><button type="button" class="btn small ghost" data-do="undo" title="The last one wasn't a kill" aria-label="One kill less">−</button><button type="button" class="btn small ghost" data-do="add" aria-label="One kill more">+</button></div><div class="d-bar"><i id="d-obj-bar"></i></div><span class="sub" id="d-obj-count"></span>` },
  { id: "session", title: "Session", href: "/recap/", body: `<dl class="d-kv d-kv2" id="d-session"><dt>Played</dt><dd>—</dd></dl>` },
  { id: "perf", title: "Performance", href: "/overlay/", body: `<dl class="d-kv d-kv2"><dt>FPS</dt><dd id="d-fps">—</dd><dt>Server FPS</dt><dd id="d-sfps">—</dd><dt>Ping</dt><dd id="d-ping">—</dd><dt>Packet loss</dt><dd id="d-loss">—</dd></dl><p class="sub" id="d-perf-hint"></p>` },
  { id: "copilot", title: "Copilot", href: "/copilot/", body: `<div id="d-vbar"></div><div id="d-ai" hidden></div><ul class="d-log" id="d-log"></ul><form id="d-cmd-form" class="inline-form"><label>Type a command or question<input id="d-cmd" maxlength="120" placeholder="shields status" autocomplete="off"></label><button class="btn" type="submit">Send</button></form>` },
  { id: "squad", title: "Squad", href: "/org/", body: SQUAD_BODY },
  { id: "weapons", title: "Weapons", href: "/engineering/", body: `<div class="wpn-head"><span class="chip" id="d-wpn-group"></span><span class="sub" id="d-wpn-sum"></span></div><ul class="weapons wpn-list" id="d-weapons"></ul><div class="cms" id="d-cms"></div><p class="sub wpn-diag" id="d-wpn-diag"></p>` },
  { id: "planet", title: "Planet & waypoint", href: "/explore/", body: `<div id="d-nav" class="d-nav"></div><label class="d-nav-when"><input type="checkbox" id="d-nav-when"> Globe only while flying to a waypoint</label>` },
  { id: "waypoint", title: "Waypoint", href: "/trip/#locations", body: `<div id="d-way" class="d-way"></div><div class="d-way-foot"><p class="sub" id="d-way-note"></p><div class="d-way-btns"><button class="btn small" type="button" id="d-way-fix">⟳ Update position</button><button class="btn small" type="button" id="d-way-clear" hidden>Clear waypoint</button><a class="btn small" href="/explore/#spots">Pick a place</a></div></div>` },
  { id: "marks", title: "Quick marks", href: "/explore/", body: `<div id="d-marks" class="qm"></div>` },
  { id: "controls", title: "Ship controls", href: "/engineering/", body: `<div class="controls" id="d-controls"></div><p class="sub" id="d-ctl-note"></p>` },
  { id: "preflight", title: "Pre-flight check", href: "/copilot/", body: `<b class="d-big" id="d-pf-state">—</b><ul class="pf-list" id="d-pf"></ul>` },
  { id: "gforce", title: "G-force", href: "/copilot/", body: `<div class="gf"><svg viewBox="0 0 200 116" aria-hidden="true"><path class="gf-t" id="d-gf-t"/><path class="gf-w" id="d-gf-w"/><path class="gf-v" id="d-gf-v"/></svg><div class="gf-n"><b id="d-gf">—</b><span>G</span></div></div><p class="sub gf-s" id="d-gf-s"></p>` },
  { id: "earnings", title: "Earnings", href: "/stats/#earnings", body: `<div class="d-row"><b class="d-big" id="d-earn-rate">—</b><span class="sub">aUEC per hour</span></div><dl class="d-kv d-kv2" id="d-earn"></dl><p class="sub" id="d-earn-last"></p>` },
  { id: "more", title: "More", href: "/dashboard/", body: `<p class="sub more-hint">Opens over the view. ⇲ on any panel puts it here.</p><div class="more-list" id="d-more"></div>` },
];
// Designed starting layout (x and w in 24ths of the width, y and h in 10 px rows): the console
// layout of 0.4.72. Flight and On foot each have their own (when separate layouts are on).
// Panels in `docked` sit in the More panel and open over the view.
const FLY_POS = {
  ship: { x: 0, y: 0, w: 10, h: 52 }, trip: { x: 0, y: 52, w: 10, h: 22 }, planet: { x: 0, y: 74, w: 10, h: 22 },
  controls: { x: 10, y: 0, w: 8, h: 52 }, copilot: { x: 10, y: 52, w: 8, h: 22 },
  location: { x: 18, y: 0, w: 6, h: 15 }, biomon: { x: 18, y: 15, w: 6, h: 20 }, squad: { x: 18, y: 35, w: 6, h: 12 }, more: { x: 18, y: 47, w: 6, h: 27 },
};
const WALK_POS = {
  planet: { x: 0, y: 0, w: 10, h: 40 }, vitals: { x: 0, y: 40, w: 10, h: 34 },
  location: { x: 10, y: 0, w: 8, h: 16 }, contract: { x: 10, y: 16, w: 8, h: 19 }, squad: { x: 10, y: 35, w: 8, h: 11 }, copilot: { x: 10, y: 46, w: 8, h: 28 },
  session: { x: 18, y: 0, w: 6, h: 18 }, more: { x: 18, y: 18, w: 6, h: 33 },
};
// Portrait screens (taller than wide) get their own Flight and On foot layouts, saved apart.
const FLY_TALL_POS = {
  ship: { x: 0, y: 0, w: 14, h: 58 }, controls: { x: 0, y: 58, w: 14, h: 62 },
  location: { x: 14, y: 0, w: 10, h: 12 }, biomon: { x: 14, y: 12, w: 10, h: 18 }, trip: { x: 14, y: 30, w: 10, h: 14 }, squad: { x: 14, y: 44, w: 10, h: 14 },
  planet: { x: 14, y: 58, w: 10, h: 24 }, copilot: { x: 14, y: 82, w: 10, h: 38 }, more: { x: 0, y: 120, w: 24, h: 12 },
};
const WALK_TALL_POS = {
  planet: { x: 0, y: 0, w: 14, h: 52 }, vitals: { x: 0, y: 52, w: 14, h: 44 },
  location: { x: 14, y: 0, w: 10, h: 14 }, session: { x: 14, y: 14, w: 10, h: 18 }, squad: { x: 14, y: 32, w: 10, h: 14 },
  contract: { x: 14, y: 46, w: 10, h: 22 }, copilot: { x: 14, y: 68, w: 10, h: 28 }, more: { x: 0, y: 96, w: 24, h: 12 },
};
// Size each panel starts at when it comes out of More or is added (and the reference for text size).
const REF_POS = {
  systems: { x: 0, y: 0, w: 6, h: 21 }, vitals: { x: 0, y: 0, w: 8, h: 30 }, contract: { x: 0, y: 0, w: 8, h: 16 }, session: { x: 0, y: 0, w: 8, h: 16 },
  perf: { x: 0, y: 0, w: 6, h: 14 }, weapons: { x: 0, y: 0, w: 12, h: 30 }, biomon: { x: 0, y: 0, w: 6, h: 17 },
  preflight: { x: 0, y: 0, w: 6, h: 26 }, gforce: { x: 0, y: 0, w: 6, h: 20 }, earnings: { x: 0, y: 0, w: 6, h: 17 }, waypoint: { x: 0, y: 0, w: 8, h: 38 }, marks: { x: 0, y: 0, w: 8, h: 34 },
};
const DEFAULT_POS = { ...REF_POS, ...WALK_POS, ...FLY_POS };
const DEFAULT_H = Object.fromEntries(Object.entries(DEFAULT_POS).map(([id, p]) => [id, p.h]));
const FLY_SET = { pos: structuredClone(FLY_POS), hidden: [], collapsed: [], docked: ["marks", "waypoint", "preflight", "gforce", "systems", "vitals", "contract", "earnings", "session", "perf", "weapons"] };
const WALK_SET = { pos: structuredClone(WALK_POS), hidden: ["biomon"], collapsed: [], docked: ["marks", "waypoint", "earnings", "ship", "controls", "systems", "trip", "weapons", "perf", "preflight", "gforce"] };
const SET_DEFAULTS = {
  fly: FLY_SET, walk: WALK_SET,
  "fly-tall": { ...FLY_SET, pos: FLY_TALL_POS }, "walk-tall": { ...WALK_SET, pos: WALK_TALL_POS },
};
const SET_KEYS = Object.keys(SET_DEFAULTS);
const DEFAULT = { v: 3, cur: "fly", grid: 0, order: PANELS.map((p) => p.id), wide: [], sizes: {}, full: {}, beforeFull: {}, ...structuredClone(FLY_SET), sets: { walk: structuredClone(WALK_SET) } };
// Free placement grid: 24 columns across the width, rows of 10 px.
const COLS = 24, ROW = 10, GAP = 12, MIN_W = 3, MIN_H = 4;
// Pixels per layout row right now: ROW normally; in "Fit to window" mode stretched or squeezed
// so the whole Dashboard fills the window height without scrolling.
let rowPx = ROW;
let fitScale = 1;
// Widths the ◂ ▸ buttons step through (in 24ths); dragging the corner can pick any width.
const WIDTHS = [3, 4, 6, 8, 10, 12, 16, 20, 24];
// The page each panel can show in full, inside the panel.
const FULL = { biomon: "/vitals/", planet: "/explore/", trip: "/trip/", ship: "/engineering/", systems: "/engineering/", vitals: "/vitals/", location: "/trip/", contract: "/trip/", session: "/recap/", copilot: "/copilot/", squad: "/org/", controls: "/engineering/", weapons: "/engineering/" };
const panelEls = {};

function buildPanels() {
  for (const p of PANELS) {
    const el = document.createElement("section");
    el.className = "card panel";
    el.dataset.id = p.id;
    el.innerHTML = `
      <div class="panel-head">
        <span class="grip" title="Drag to move" aria-hidden="true">⠿</span>
        <span class="eyebrow"></span>
        <span class="panel-tools">
          <a class="details" href="${p.href}">Details ›</a>
          ${p.id === "controls" ? `<button class="ptool" type="button" data-do="customise" title="Customise: move buttons, make groups, add actions">✎</button>` : ""}
          ${FULL[p.id] ? `<button class="ptool" type="button" data-do="full" title="Show all details here / compact">⛶</button>` : ""}
          <button class="ptool" type="button" data-do="narrow" title="Narrower (or drag the corner)">◂</button>
          <button class="ptool" type="button" data-do="wide" title="Wider (or drag the corner)">▸</button>
          <button class="ptool" type="button" data-do="collapse" title="Collapse / expand">▾</button>
          ${p.id === "more" ? "" : `<button class="ptool dock-btn" type="button" data-do="dock" title="Put in More (opens over the view when you need it)">⇲</button>`}
          <button class="ptool" type="button" data-do="hide" title="Hide panel">✕</button>
        </span>
      </div>
      <div class="panel-body">${p.body}</div>
      ${FULL[p.id] ? `<iframe class="panel-frame" title="${p.title} details"></iframe>` : ""}
      <span class="resize" title="Drag to resize · double-click for automatic height"></span>
      ${["n", "e", "s", "w"].map((k) => `<span class="edge" data-edge="${k}" aria-hidden="true"></span>`).join("")}`;
    el.querySelector(".eyebrow").textContent = p.title;
    el.querySelector(".panel-tools").addEventListener("click", (e) => {
      const b = e.target.closest("button");
      if (!b) return;
      if (b.dataset.do === "customise") {
        board.setEditing(!board.editing);
        b.classList.toggle("on", board.editing);
        b.textContent = board.editing ? "✓" : "✎";
        b.title = board.editing ? "Done customising" : "Customise: move buttons, make groups, add actions";
        return;
      }
      if (b.dataset.do === "dock") {
        const back = layout.docked.includes(p.id);
        closeFly();
        toggle(layout.docked, p.id);
        if (back) { layout.hidden = layout.hidden.filter((h) => h !== p.id); delete layout.pos[p.id]; }
      } else if (b.dataset.do === "full") {
        setFull(p.id, !layout.full[p.id]);
      } else if (b.dataset.do === "wide" || b.dataset.do === "narrow") {
        const now = shown(p.id)?.w;
        if (now) {
          const next = b.dataset.do === "wide" ? WIDTHS.find((w) => w > now) ?? COLS : [...WIDTHS].reverse().find((w) => w < now) ?? MIN_W;
          if (next !== now) resizeStep(p.id, next - now, 0);
        }
        return;
      } else if (b.dataset.do === "collapse" && modeCollapsed(p.id)) {
        // Minimised by flight / on-foot mode: open it for now (until the mode changes).
        modeOpened.add(p.id);
        apply();
        return;
      } else {
        toggle({ collapse: layout.collapsed, hide: layout.hidden }[b.dataset.do], p.id);
      }
      apply();
      changed();
    });
    el.querySelector(".panel-head").addEventListener("dblclick", (e) => {
      if (e.target.closest(".panel-tools")) return;
      if (modeCollapsed(p.id)) { modeOpened.add(p.id); apply(); return; }
      toggle(layout.collapsed, p.id);
      apply();
      changed();
    });
    panelEls[p.id] = el;
  }
  // No vitals yet: the heart trace and tanks stay still until the game sends them.
  panelEls.biomon.classList.add("vitals-idle");
  panelEls.vitals.classList.add("vitals-idle");
}

const toggle = (list, id) => { const i = list.indexOf(id); i >= 0 ? list.splice(i, 1) : list.push(id); };

// ------------------------------------------------------------------ flight / on-foot mode

// Display only: telemetry decides which panels are minimised, never anything in the game.
const MODE_DEFAULT = { walk: ["ship", "controls", "systems", "trip", "weapons"], fly: ["location", "contract", "session", "perf", "squad", "copilot"] };
let playerMode = "fly"; // what the telemetry says now (after it has settled)
let modeSeen = { mode: null, since: 0 };
let modePicked = null; // Flight or On foot pressed while Auto is on: shown until the game changes mode
// Up to 0.4.89 pressing Flight or On foot turned Auto off for good, which looked like broken
// detection. The buttons and "Always…" were saved the same way, so Auto comes back on once.
if (!localStorage.getItem("scdash.modeAutoBack")) {
  if (["fly", "walk"].includes(localStorage.getItem("scdash.mode"))) localStorage.removeItem("scdash.mode");
  localStorage.setItem("scdash.modeAutoBack", "1");
}
const modeOpened = new Set(); // panels the player opened by hand in this mode
function modeSetting() { return localStorage.getItem("scdash.mode") || "auto"; }
function modePanels() {
  try { return { ...MODE_DEFAULT, ...JSON.parse(localStorage.getItem("scdash.modePanels") || "{}") }; } catch { return MODE_DEFAULT; }
}
function activeMode() {
  const m = modeSetting();
  return m === "auto" ? modePicked ?? playerMode : m === "off" ? null : m;
}
// The Planet panel opens by itself on or near a planet or moon, and minimises elsewhere.
let nearPlanet = false;
// Away from a planet the Planet panel is hidden altogether (no chip), as the player asked.
const offPlanet = (id) => (id === "planet" && modeSetting() !== "off" && !nearPlanet && !modeOpened.has(id) && !stacked) || tripGivesWay(id);
// Near a planet (and not in quantum), the Planet panel takes the Quantum trip panel's place when
// one sits right under the other; the trip comes back for the next jump.
let qtBusy = false;
function tripGivesWay(id) {
  if (id !== "trip" || stacked || !nearPlanet || qtBusy || modeSetting() === "off" || modeOpened.has("trip")) return false;
  if (isOff("planet") || isOff("trip")) return false;
  const a = layout.pos.trip, b = layout.pos.planet;
  // Same columns, and touching (one right under the other) or overlapping.
  return !!(a && b && a.x < b.x + b.w && b.x < a.x + a.w && a.y <= b.y + b.h + 2 && b.y <= a.y + a.h + 2);
}
function modeCollapsed(id) {
  if (id === "planet" && modeSetting() !== "off") return !nearPlanet && !modeOpened.has(id);
  if (sepLayouts()) return false; // each mode has its own layout instead
  const m = activeMode();
  return !!m && (modePanels()[m] ?? []).includes(id) && !modeOpened.has(id);
}
function renderModeChip() {
  const m = activeMode();
  for (const b of document.querySelectorAll("#mode-seg [data-m]")) b.classList.toggle("on", (m ?? "fly") === b.dataset.m);
  if ($("mode-auto")) $("mode-auto").checked = modeSetting() === "auto";
  document.querySelector(".mode-details")?.toggleAttribute("hidden", sepLayouts());
  const chip = $("mode-chip");
  setIconText(chip, m === "walk" ? "walk" : m === "fly" ? "ship" : null, m === "walk" ? "On foot" : m === "fly" ? "In a ship" : "Mode off");
  chip.dataset.mode = m ?? "off";
  chip.title = modeSetting() !== "auto" ? "Set by hand" : modePicked ? "Picked by hand until you sit in or leave a seat" : "Follows the game: in a ship or on foot";
}
/** Called with every telemetry frame: controlling a vehicle = flight mode, walking or EVA = on foot. */
function seeMode(f) {
  const now = Date.now();
  const inGame = f.game?.state === "GAME_STATE_IN_GAME" || !!f.actor;
  const walking = ["ACTOR_LOCOMOTION_STATE_ON_FOOT", "ACTOR_LOCOMOTION_STATE_EVA"].includes(f.actor?.state?.locomotion);
  const m = (f.vehicle?.state || inTurretSeat(f)) && !walking ? "fly" : inGame ? "walk" : playerMode;
  if (m !== modeSeen.mode) { modeSeen = { mode: m, since: now }; return; }
  // Settled for 2 seconds: getting in or out of a seat doesn't make panels flicker.
  if (m !== playerMode && now - modeSeen.since >= 2000) {
    playerMode = m;
    modePicked = null;
    modeOpened.clear();
    renderModeChip();
    if (modeSetting() === "auto") { syncSet(); apply(); }
  }
}
function setupModes() {
  $("mode").value = modeSetting();
  $("mode").addEventListener("change", () => { modePicked = null; saveLook("/api/foot-look", { foot: { walk: true, fly: false }[$("mode").value] ?? null }); localStorage.setItem("scdash.mode", $("mode").value); modeOpened.clear(); renderModeChip(); syncSet(); apply(); });
  $("mode-sep").checked = localStorage.getItem("scdash.modeLayouts") !== "off";
  $("mode-sep").addEventListener("change", (e) => { localStorage.setItem("scdash.modeLayouts", e.target.checked ? "on" : "off"); renderModeChip(); syncSet(); apply(); });
  // Quick switch in the bar: with Auto on, Flight / On foot show that layout until you next sit in or
  // leave a seat. With Auto off, the pressed one stays.
  for (const b of document.querySelectorAll("#mode-seg [data-m]")) b.addEventListener("click", () => {
    if (modeSetting() !== "auto") { $("mode").value = b.dataset.m; $("mode").dispatchEvent(new Event("change")); return; }
    modePicked = b.dataset.m === playerMode ? null : b.dataset.m;
    saveLook("/api/foot-look", { foot: modePicked && modePicked === "walk" });
    modeOpened.clear(); renderModeChip(); syncSet(); apply();
  });
  $("mode-auto").addEventListener("change", (e) => { $("mode").value = e.target.checked ? "auto" : (activeMode() ?? "fly"); $("mode").dispatchEvent(new Event("change")); });
  const box = $("mode-panels");
  const mp = modePanels();
  for (const which of ["walk", "fly"]) {
    const row = document.createElement("div");
    row.className = "mode-row";
    const lab = document.createElement("b");
    lab.textContent = which === "walk" ? "On foot, minimise:" : "In a ship, minimise:";
    row.appendChild(lab);
    for (const p of PANELS) {
      const l = document.createElement("label");
      l.className = "check small-check";
      const c = document.createElement("input");
      c.type = "checkbox";
      c.checked = (mp[which] ?? []).includes(p.id);
      c.addEventListener("change", () => {
        const cur = modePanels();
        const set = new Set(cur[which]);
        c.checked ? set.add(p.id) : set.delete(p.id);
        cur[which] = [...set];
        localStorage.setItem("scdash.modePanels", JSON.stringify(cur));
        apply();
      });
      l.append(c, document.createTextNode(` ${p.title}`));
      row.appendChild(l);
    }
    box.appendChild(row);
  }
  renderModeChip();
}

// ------------------------------------------------------------------ separate Flight / On foot layouts

// Each mode keeps its own panel places, hidden and More panels. The active one is the top level of
// `layout` (layout.cur says which); the other waits in layout.sets. Display only, never the game.
function sepLayouts() { return localStorage.getItem("scdash.modeLayouts") !== "off" && modeSetting() !== "off"; }
/** Portrait or square (9:16, 1:1): the two-column tall layout fits better than three columns. */
function portrait() { return innerHeight >= innerWidth * 0.85 && innerWidth >= 700; }
function layoutMode() {
  const base = sepLayouts() ? (activeMode() ?? "fly") : layout.cur.replace("-tall", "");
  return portrait() ? `${base}-tall` : base;
}
const pickSet = (l) => ({ pos: structuredClone(l.pos), hidden: [...l.hidden], collapsed: [...l.collapsed], docked: [...l.docked], autoSwap: l.autoSwap ?? null, grid: l.grid ?? 0 });
function syncSet() {
  const next = layoutMode();
  if (next === layout.cur) return;
  closeFly();
  layout.sets[layout.cur] = pickSet(layout);
  const n = layout.sets[next] ?? structuredClone(SET_DEFAULTS[next]);
  delete layout.sets[next];
  Object.assign(layout, structuredClone(n));
  layout.full = {};
  layout.beforeFull = {};
  layout.cur = next;
  layout.autoSwap = n.autoSwap ?? null;
  layout.grid = n.grid ?? 0;
  resetHistory();
  scheduleSave();
  $("saved-note").textContent = `${next.startsWith("walk") ? "On foot" : "Flight"} layout${next.endsWith("-tall") ? " (tall screen)" : ""}`;
}

// ------------------------------------------------------------------ More: panels that open over the view

let flyId = null;
const SUMMARY = {
  ship: () => [$("d-ship-name").textContent, $("d-hull").textContent !== "—" ? `hull ${$("d-hull").textContent}` : ""],
  trip: () => [$("d-trip-state").textContent, $("d-trip-eta").textContent !== "—" ? $("d-trip-eta").textContent : ""],
  systems: () => [$("d-attn").textContent],
  vitals: () => [$("d-bpm").textContent !== "—" ? `♥ ${$("d-bpm").textContent}` : "", ...[...$("d-vitals").querySelectorAll(".d-vital")].slice(0, 2).map((r) => `${r.querySelector(".n").textContent} ${r.querySelector("b").textContent}`)],
  biomon: () => [$("d-bm-bpm").textContent !== "—" ? `♥ ${$("d-bm-bpm").textContent}` : "", $("d-bm-alert").hidden ? "OK" : "alert"],
  location: () => [$("d-here").textContent],
  contract: () => [$("d-contract").textContent, $("d-obj-count").textContent.replace(" objectives done", "")],
  session: () => [...$("d-session").querySelectorAll("dd")].slice(0, 2).map((d, i) => (i ? `${d.textContent} deaths` : d.textContent)),
  perf: () => [$("d-fps").textContent !== "—" ? `${$("d-fps").textContent} fps` : "no debug info", $("d-ping").textContent !== "—" ? $("d-ping").textContent : ""],
  copilot: () => [$("d-log").firstElementChild?.textContent?.trim() ?? "Quiet"],
  squad: () => squadPanel?.summary() ?? [],
  weapons: () => [$("d-wpn-sum").textContent || $("d-wpn-group").textContent],
  preflight: () => [$("d-pf-state").textContent],
  gforce: () => [$("d-gf").textContent !== "—" ? `${$("d-gf").textContent} G` : "No ship"],
  earnings: () => [$("d-earn-rate").textContent !== "—" ? `${$("d-earn-rate").textContent} aUEC/h` : ""],
  planet: () => [nearPlanet ? "Near a planet or a space marker" : "Away from planets"],
  marks: () => [marksPanel?.summary() ?? ""],
  waypoint: () => { const s = wayPanel?.state.get(), t = s?.bookmarks?.find((b) => b.id === s.target); return t ? [t.name, s.guidance && !s.guidance.frames_differ ? fmtDist(s.guidance.distance_m) : ""] : ["No waypoint"]; },
  controls: () => [`${$("d-controls").querySelectorAll("button.ctl, .ctl button, button").length} buttons`],
};
function summaryOf(id) {
  try { return (SUMMARY[id]?.() ?? []).filter(Boolean).join(" · ").slice(0, 60); } catch { return ""; }
}
function renderMore() {
  const box = $("d-more");
  if (!box) return;
  const ids = layout.docked.filter((id) => !layout.hidden.includes(id) && PANELS.some((p) => p.id === id));
  const key = ids.join(",") + "|" + flyId;
  if (box.dataset.key !== key) {
    box.dataset.key = key;
    box.replaceChildren();
    for (const id of ids) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `more-btn${flyId === id ? " on" : ""}`;
      b.dataset.id = id;
      b.innerHTML = "<b></b><small></small>";
      b.querySelector("b").textContent = PANELS.find((p) => p.id === id).title;
      b.setAttribute("aria-expanded", String(flyId === id));
      b.addEventListener("click", () => (flyId === id ? closeFly() : openFly(id)));
      box.appendChild(b);
    }
    if (!ids.length) box.innerHTML = '<p class="sub">Nothing here yet.</p>';
  }
  for (const b of box.querySelectorAll(".more-btn")) b.querySelector("small").textContent = summaryOf(b.dataset.id);
}
function openFly(id) {
  setSettingsOpen(false);
  closeFly(false);
  flyId = id;
  const fly = $("fly");
  const el = panelEls[id];
  fly.querySelector(".fly-body").appendChild(el);
  el.classList.remove("collapsed");
  el.hidden = false;
  Object.assign(el.style, { left: "", top: "", width: "", height: "" });
  el.querySelector(".panel-body").style.zoom = "";
  $("fly-title").textContent = PANELS.find((p) => p.id === id).title;
  fly.hidden = false;
  renderMore();
}
function closeFly(re = true) {
  if (!flyId) return;
  const el = panelEls[flyId];
  flyId = null;
  $("fly").hidden = true;
  $("grid").appendChild(el);
  if (re) apply();
}
$("fly-close").addEventListener("click", () => closeFly());
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && flyId) closeFly(); });
document.addEventListener("pointerdown", (e) => { if (flyId && !e.target.closest("#fly, .more-btn")) closeFly(); });
setInterval(() => { if (!document.hidden) renderMore(); }, 1000);

// ------------------------------------------------------------------ arrange by priority

// Sizes in 24ths of the width; heights grow or shrink from each panel's designed height.
const SIZES = { large: { w: 12, hf: 1.1, label: "Large" }, medium: { w: 8, hf: 1, label: "Medium" }, small: { w: 6, hf: 0.7, label: "Small" }, hidden: { label: "Hidden" } };
const PRESETS = {
  everything: { label: "Everything", items: [["trip", "medium"], ["ship", "medium"], ["systems", "medium"], ["vitals", "medium"], ["location", "medium"], ["controls", "medium"], ["contract", "medium"], ["copilot", "medium"], ["perf", "medium"], ["session", "medium"], ["squad", "medium"], ["weapons", "medium"]] },
  combat: { label: "Combat", items: [["ship", "large"], ["systems", "medium"], ["vitals", "medium"], ["controls", "medium"], ["weapons", "medium"], ["perf", "small"], ["copilot", "small"], ["location", "small"], ["trip", "small"], ["contract", "small"], ["squad", "small"], ["session", "hidden"]] },
  hauling: { label: "Hauling and trading", items: [["trip", "large"], ["contract", "medium"], ["location", "medium"], ["ship", "medium"], ["systems", "small"], ["vitals", "small"], ["controls", "small"], ["copilot", "small"], ["session", "small"], ["squad", "small"], ["weapons", "small"], ["perf", "hidden"]] },
  exploration: { label: "Exploration", items: [["trip", "large"], ["location", "medium"], ["vitals", "medium"], ["ship", "medium"], ["systems", "small"], ["contract", "small"], ["copilot", "small"], ["session", "small"], ["controls", "small"], ["weapons", "hidden"], ["perf", "hidden"], ["squad", "hidden"]] },
  mining: { label: "Mining and salvage", items: [["ship", "large"], ["systems", "medium"], ["controls", "medium"], ["vitals", "medium"], ["location", "small"], ["trip", "small"], ["contract", "small"], ["copilot", "small"], ["perf", "small"], ["weapons", "small"], ["session", "hidden"], ["squad", "hidden"]] },
  squad: { label: "Squad play", items: [["squad", "large"], ["ship", "medium"], ["location", "medium"], ["vitals", "medium"], ["trip", "small"], ["systems", "small"], ["copilot", "small"], ["controls", "small"], ["contract", "small"], ["weapons", "small"], ["perf", "hidden"], ["session", "hidden"]] },
  streaming: { label: "Streaming and performance", items: [["perf", "large"], ["ship", "medium"], ["trip", "medium"], ["vitals", "medium"], ["location", "small"], ["systems", "small"], ["session", "small"], ["copilot", "small"], ["weapons", "hidden"], ["contract", "hidden"], ["squad", "hidden"], ["controls", "hidden"]] },
};
const presetItems = (k) => PRESETS[k].items.map(([id, size]) => ({ id, size }));

/** Lays panels out in priority order: each goes where its top is highest, leftmost on ties. */
function arrangeLayout(items) {
  const sky = new Array(COLS).fill(0);
  const pos = {};
  const hidden = [];
  for (const { id, size } of items) {
    if (size === "hidden") { hidden.push(id); continue; }
    const sz = SIZES[size];
    const w = Math.min(COLS, sz.w);
    const h = Math.max(MIN_H + 6, Math.round((DEFAULT_H[id] ?? 20) * sz.hf));
    let best = null;
    for (let x = 0; x + w <= COLS; x++) {
      const y = Math.max(...sky.slice(x, x + w));
      if (!best || y < best.y) best = { x, y };
    }
    pos[id] = { x: best.x, y: best.y, w, h };
    for (let i = best.x; i < best.x + w; i++) sky[i] = best.y + h;
  }
  // Close the gaps: widen a panel into empty columns on its right, and lengthen it down to the
  // panel below when the gap is small.
  const list = Object.values(pos);
  const free = (me, x, y, w, h) => list.every((q) => q === me || q.x >= x + w || q.x + q.w <= x || q.y >= y + h || q.y + q.h <= y);
  for (const p of [...list].sort((a, b) => b.x - a.x)) while (p.x + p.w < COLS && free(p, p.x + p.w, p.y, 1, p.h)) p.w++;
  const bottom = Math.max(0, ...list.map((q) => q.y + q.h));
  for (const p of list) {
    const below = list.filter((q) => q !== p && q.y >= p.y + p.h && q.x < p.x + p.w && q.x + q.w > p.x).map((q) => q.y);
    const to = below.length ? Math.min(...below) : bottom;
    if (to - (p.y + p.h) <= 15) p.h = to - p.y;
  }
  return { pos, hidden };
}

let arrangeItems = [];
function renderArrange() {
  const ol = $("arrange-list");
  ol.replaceChildren();
  arrangeItems.forEach((it, i) => {
    const li = document.createElement("li");
    li.className = `arr-${it.size}`;
    li.innerHTML = `<span class="arr-rank"></span><span class="arr-name"></span><select aria-label="Size"></select><button type="button" class="ptool" data-mv="-1" title="More important">▲</button><button type="button" class="ptool" data-mv="1" title="Less important">▼</button>`;
    li.querySelector(".arr-rank").textContent = it.size === "hidden" ? "–" : String(arrangeItems.slice(0, i + 1).filter((x) => x.size !== "hidden").length);
    li.querySelector(".arr-name").textContent = PANELS.find((p) => p.id === it.id).title;
    const sel = li.querySelector("select");
    for (const [k, v] of Object.entries(SIZES)) sel.appendChild(new Option(v.label, k));
    sel.value = it.size;
    sel.addEventListener("change", () => { it.size = sel.value; $("arrange-preset").value = "custom"; renderArrange(); });
    li.querySelectorAll("[data-mv]").forEach((b) => {
      b.disabled = (b.dataset.mv === "-1" && i === 0) || (b.dataset.mv === "1" && i === arrangeItems.length - 1);
      b.addEventListener("click", () => {
        const j = i + Number(b.dataset.mv);
        [arrangeItems[i], arrangeItems[j]] = [arrangeItems[j], arrangeItems[i]];
        $("arrange-preset").value = "custom";
        renderArrange();
      });
    });
    ol.appendChild(li);
  });
}
function openArrange() {
  const sel = $("arrange-preset");
  if (!sel.options.length) {
    sel.appendChild(new Option("Your own (this profile)", "custom"));
    for (const [k, v] of Object.entries(PRESETS)) sel.appendChild(new Option(v.label, k));
    sel.addEventListener("change", () => { if (sel.value !== "custom") { arrangeItems = presetItems(sel.value); renderArrange(); } });
  }
  // Start from this profile's own priorities, or from how the panels sit now.
  if (layout.arrange?.length) {
    arrangeItems = layout.arrange.map((a) => ({ ...a }));
  } else {
    const byPlace = PANELS.map((p) => p.id).sort((a, b) => (layout.pos[a]?.y ?? 0) - (layout.pos[b]?.y ?? 0) || (layout.pos[a]?.x ?? 0) - (layout.pos[b]?.x ?? 0));
    arrangeItems = byPlace.map((id) => ({ id, size: layout.hidden.includes(id) ? "hidden" : (layout.pos[id]?.w ?? 8) >= 12 ? "large" : (layout.pos[id]?.w ?? 8) <= 6 ? "small" : "medium" }));
  }
  for (const p of PANELS) if (!arrangeItems.some((a) => a.id === p.id)) arrangeItems.push({ id: p.id, size: "medium" }); // panels added in new versions
  sel.value = "custom";
  renderArrange();
  $("arrange").showModal();
}
$("arrange-open").addEventListener("click", openArrange);
$("arrange").addEventListener("close", () => {
  if ($("arrange").returnValue !== "go") return;
  const { pos, hidden } = arrangeLayout(arrangeItems);
  layout.arrange = arrangeItems.map((a) => ({ ...a }));
  layout.pos = pos;
  layout.grid = 0;
  layout.hidden = hidden;
  layout.collapsed = [];
  layout.full = {};
  layout.beforeFull = {};
  layout.order = arrangeItems.map((a) => a.id);
  apply();
  changed();
  $("saved-note").textContent = "Arranged (Ctrl+Z to undo)";
});

// ------------------------------------------------------------------ layout and profiles

let layout = structuredClone(DEFAULT);
let profiles = { active: "", profiles: {} };

function normalise(l) {
  const known = PANELS.map((p) => p.id);
  const keep = (a) => (Array.isArray(a) ? a.filter((id) => known.includes(id)) : []);
  const order = keep(l?.order);
  // Panels added in new versions wait in More, so nobody's layout changes by itself.
  const added = order.length ? known.filter((id) => !order.includes(id)) : [];
  order.push(...known.filter((id) => !order.includes(id)));
  const docks = (a, hidden) => [...keep(a), ...added.filter((id) => !keep(a).includes(id) && !keep(hidden).includes(id))];
  const sizes = {};
  for (const [id, sz] of Object.entries(l?.sizes ?? {})) if (known.includes(id)) sizes[id] = { cols: Math.min(6, Math.max(1, sz.cols | 0 || 1)), h: Math.max(0, sz.h | 0) };
  for (const id of keep(l?.wide)) sizes[id] ??= { cols: 2, h: 0 }; // older layouts
  const pos = {};
  for (const [id, q] of Object.entries(l?.pos ?? {})) {
    if (!known.includes(id)) continue;
    const w = Math.min(COLS, Math.max(1, q.w | 0));
    pos[id] = { x: Math.min(COLS - w, Math.max(0, q.x | 0)), y: Math.max(0, q.y | 0), w, h: Math.max(1, q.h | 0) };
  }
  const full = {};
  for (const [id, q] of Object.entries(l?.full ?? {})) if (FULL[id]) full[id] = { x: q.x | 0, y: q.y | 0, w: Math.min(COLS, Math.max(1, q.w | 0)), h: Math.max(1, q.h | 0) };
  // Layouts from before free placement start from the designed layout.
  if (!Object.keys(pos).length) Object.assign(pos, structuredClone(FLY_POS));
  const beforeFull = {};
  for (const [id, q] of Object.entries(l?.beforeFull ?? {})) if (known.includes(id)) beforeFull[id] = { x: q.x | 0, y: q.y | 0, w: Math.min(COLS, Math.max(1, q.w | 0)), h: Math.max(1, q.h | 0) };
  const controls = Array.isArray(l?.controls) ? l.controls : [];
  const arrange = (Array.isArray(l?.arrange) ? l.arrange : []).filter((a) => known.includes(a?.id) && SIZES[a.size]).map((a) => ({ id: a.id, size: a.size }));
  const posOf = (src) => {
    const o = {};
    for (const [id, q] of Object.entries(src ?? {})) {
      if (!known.includes(id) || !q) continue;
      const w = Math.min(COLS, Math.max(1, q.w | 0));
      o[id] = { x: Math.min(COLS - w, Math.max(0, q.x | 0)), y: Math.max(0, q.y | 0), w, h: Math.max(1, q.h | 0) };
    }
    return o;
  };
  const swapOf = (a) => (a && known.includes(a.victim) && a.pos ? { victim: a.victim, pos: posOf({ [a.victim]: a.pos })[a.victim] ?? null } : null);
  const gridOf = (g) => (GRID_CHOICES.includes(g) ? g : 0);
  const sets = {};
  for (const [k, v] of Object.entries(l?.sets ?? {})) if (SET_KEYS.includes(k) && v) sets[k] = { pos: posOf(v.pos), hidden: keep(v.hidden), collapsed: keep(v.collapsed), docked: docks(v.docked, v.hidden), autoSwap: swapOf(v.autoSwap), grid: gridOf(v.grid) };
  return { v: l?.v ?? 1, cur: SET_KEYS.includes(l?.cur) ? l.cur : "fly", order, collapsed: keep(l?.collapsed), hidden: keep(l?.hidden), docked: docks(l?.docked, l?.hidden), autoSwap: swapOf(l?.autoSwap), grid: gridOf(l?.grid), sets, wide: [], sizes, pos, full, beforeFull, controls, arrange };
}

function apply() {
  const grid = $("grid");
  for (const id of layout.order) {
    const el = panelEls[id];
    el.hidden = layout.hidden.includes(id) || (layout.docked.includes(id) && flyId !== id);
    el.classList.toggle("is-docked", layout.docked.includes(id));
    const db = el.querySelector(".dock-btn");
    if (db) { const d = layout.docked.includes(id); db.textContent = d ? "⇱" : "⇲"; db.title = d ? "Put back on the dashboard" : "Put in More (opens over the view when you need it)"; }
    el.classList.toggle("collapsed", layout.collapsed.includes(id) || modeCollapsed(id));
    el.classList.toggle("mode-min", modeCollapsed(id));
    // Full view: the detail page inside the panel. Its frame only loads while shown.
    const full = !!layout.full[id] && !el.hidden && !el.classList.contains("collapsed");
    el.classList.toggle("full", full);
    const frame = el.querySelector(".panel-frame");
    if (frame) {
      const want = full ? `${FULL[id]}?embed=1` : "about:blank";
      if (frame.getAttribute("src") !== want && !(want === "about:blank" && !frame.getAttribute("src"))) frame.setAttribute("src", want);
    }
    if (el.parentNode !== grid && flyId !== id) grid.appendChild(el);
  }
  placeMissing();
  renderMore();
  settle(null);
  place();
  const hl = $("hidden-list");
  hl.replaceChildren();
  for (const id of layout.hidden) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "chip info";
    b.textContent = `+ ${PANELS.find((p) => p.id === id).title}`;
    b.title = "Show this panel again";
    b.addEventListener("click", () => { toggle(layout.hidden, id); apply(); changed(); });
    hl.appendChild(b);
  }
}

async function api(path, body) {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `Error ${r.status}`);
  return v;
}

function renderProfiles() {
  const sel = $("profile");
  sel.replaceChildren();
  const names = Object.keys(profiles.profiles);
  if (!names.length) names.push("Default");
  for (const n of names) {
    const o = document.createElement("option");
    o.value = o.textContent = n;
    sel.appendChild(o);
  }
  sel.value = profiles.active && names.includes(profiles.active) ? profiles.active : names[0];
  $("delete-profile").disabled = !profiles.profiles[sel.value];
}

// Undo / redo (Ctrl+Z, Ctrl+Y): every change keeps the arrangement it replaced, up to 50 steps.
// Switching profile starts a fresh history.
let committed = null;
let undoStack = [], redoStack = [];
function resetHistory() {
  committed = JSON.stringify(layout);
  undoStack = [];
  redoStack = [];
  historyButtons();
}
function historyButtons() {
  $("undo").disabled = !undoStack.length;
  $("redo").disabled = !redoStack.length;
}
function record() {
  const now = JSON.stringify(layout);
  if (committed !== null && now !== committed) {
    undoStack.push(committed);
    if (undoStack.length > 50) undoStack.shift();
    redoStack = [];
  }
  committed = now;
  historyButtons();
}
function step(from, to, word) {
  if (!from.length) return;
  to.push(committed);
  committed = from.pop();
  const before = JSON.stringify(layout.controls ?? []);
  layout = normalise(JSON.parse(committed));
  if (JSON.stringify(layout.controls ?? []) !== before) board.setLayout(layout.controls);
  apply();
  historyButtons();
  scheduleSave();
  $("saved-note").textContent = word;
}
const undo = () => step(undoStack, redoStack, "Undone");
const redo = () => step(redoStack, undoStack, "Redone");
$("undo").addEventListener("click", undo);
$("redo").addEventListener("click", redo);
document.addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
  if (e.target.closest?.("input, textarea, select, [contenteditable]")) return; // their own undo
  const k = e.key.toLowerCase();
  if (k === "z" && !e.shiftKey) { e.preventDefault(); undo(); }
  else if (k === "y" || (k === "z" && e.shiftKey)) { e.preventDefault(); redo(); }
});

let saveTimer = null;
function changed() {
  record();
  scheduleSave();
}
function scheduleSave() {
  clearTimeout(saveTimer);
  $("saved-note").textContent = "Saving…";
  saveTimer = setTimeout(() => { saveTimer = null; save($("profile").value); }, 600);
}

async function save(name) {
  try {
    profiles = await api("/api/layouts/save", { name, layout });
    renderProfiles();
    $("saved-note").textContent = `Saved to “${name}”`;
  } catch (err) {
    $("saved-note").textContent = err.message;
  }
}

$("profile").addEventListener("change", async () => {
  const name = $("profile").value;
  try {
    // A change still waiting to be saved belongs to the profile being left: save it there first,
    // so it can't land in the newly picked one.
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
      if (profiles.active && profiles.active !== name) await api("/api/layouts/save", { name: profiles.active, layout });
    }
    profiles = await api("/api/layouts/use", { name });
    layout = normalise(profiles.profiles[name]);
    closeFly(false);
    resetHistory();
    const moved = migrateLayout();
    syncSet();
    board.setLayout(layout.controls);
    apply();
    if (moved) { committed = moved; record(); scheduleSave(); }
    renderProfiles();
    $("saved-note").textContent = moved ? `Using “${name}”: switched to the console layout (Ctrl+Z goes back)` : `Using “${name}”`;
  } catch (err) {
    $("saved-note").textContent = err.message;
  }
});
$("save-as").addEventListener("click", async () => {
  const name = await askText("Name for the new profile (for example Combat, Hauling, Mining)", "", { ok: "Save profile" });
  if (!name?.trim()) return;
  await save(name.trim());
});
$("delete-profile").addEventListener("click", async () => {
  const name = $("profile").value;
  if (!profiles.profiles[name] || !(await ask(`Delete the profile “${name}”?`, { ok: "Delete", danger: true }))) return;
  try {
    profiles = await api("/api/layouts/delete", { name });
    layout = normalise(profiles.profiles[profiles.active] ?? DEFAULT);
    closeFly(false);
    syncSet();
    board.setLayout(layout.controls);
    apply();
    resetHistory();
    renderProfiles();
    $("saved-note").textContent = `Deleted “${name}”`;
  } catch (err) {
    $("saved-note").textContent = err.message;
  }
});
// Performance Mode (theme.js) chooses these itself; your own choices come back when it's off.
const perfOn = document.documentElement.classList.contains("perf");
$("perf-mode").checked = perfOn;
$("perf-mode").addEventListener("change", async (e) => {
  try { history.replaceState(null, "", "#settings"); await window.scdashSetPerf(e.target.checked); }
  catch (err) { e.target.checked = perfOn; $("perf-note").textContent = err.message; }
});
{
  const say = () => { $("table-moves-now").textContent = inWords(); };
  $("table-moves").onclick = openMoves;
  onPick(say);
  say();
}
if (perfOn) for (const id of ["motion", "vital-style", "vital-motion", "qt-popup"]) { $(id).disabled = true; $(id).title = "Set by Performance Mode"; }
$("motion").value = perfOn ? "off" : localStorage.getItem("scdash.motion") || "auto";
$("motion").addEventListener("change", () => {
  localStorage.setItem("scdash.motion", $("motion").value);
  location.reload();
});
// Reset puts the panels back; the player's control buttons stay (the Controls panel has its own reset).
$("reset").addEventListener("click", () => {
  closeFly();
  const cur = layout.cur;
  layout = { ...structuredClone(DEFAULT), controls: layout.controls };
  if (cur !== "fly") { layout.sets = { fly: structuredClone(FLY_SET) }; Object.assign(layout, structuredClone(SET_DEFAULTS[cur])); layout.cur = cur; }
  apply();
  changed();
});
function allDetailsLabel() {
  const ids = visibleIds().filter((id) => FULL[id]);
  const allFull = ids.length && ids.every((id) => layout.full[id]);
  $("all-details").textContent = allFull ? "Compact all" : "Show all details";
  return allFull;
}
$("all-details").addEventListener("click", () => {
  const allFull = allDetailsLabel();
  const ids = visibleIds().filter((id) => FULL[id]).sort((a, b) => layout.pos[a].y - layout.pos[b].y || layout.pos[a].x - layout.pos[b].x);
  for (const id of ids) if (!!layout.full[id] === allFull) setFull(id, !allFull);
  apply();
  changed();
});
$("page-width").value = localStorage.getItem("scdash.pageWidth") || "auto";
$("page-width").addEventListener("change", () => {
  localStorage.setItem("scdash.pageWidth", $("page-width").value);
  window.scdashApplyTextSize?.();
  place();
});
// Settings: their own section at the side, sorted into groups. The Dashboard stays in view next to
// it, so every change shows at once. Opened by the button in the bar, or the Settings tab on any page.
function setSettingsOpen(open) {
  if (open) closeFly();
  $("settings").hidden = !open;
  $("settings-toggle").setAttribute("aria-expanded", String(open));
  $("settings-toggle").classList.toggle("on", open);
  for (const a of document.querySelectorAll('a[href="/dashboard/#settings"]')) a.classList.toggle("on", open);
  if (!open && location.hash === "#settings") history.replaceState(null, "", location.pathname + location.search);
}
$("settings-toggle").addEventListener("click", () => setSettingsOpen($("settings").hidden));
$("settings-close").addEventListener("click", () => { setSettingsOpen(false); $("settings-toggle").focus(); });
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !$("settings").hidden) setSettingsOpen(false); });
addEventListener("hashchange", () => { if (location.hash === "#settings") setSettingsOpen(true); });
// A second click on the tab closes it again.
document.addEventListener("click", (e) => { if (e.target.closest?.('a[href="/dashboard/#settings"]') && location.hash === "#settings") { e.preventDefault(); setSettingsOpen($("settings").hidden); } });
if (location.hash === "#settings") addEventListener("load", () => setSettingsOpen(true));
// The whole toolbar (profiles, Arrange, undo, settings, minimised panels) folds into one Menu
// button, closed by default, so the panels get the room.
function setMenuOpen(open, relayout = true) {
  document.querySelector("main.dash").classList.toggle("menu-open", open);
  $("menu-toggle").setAttribute("aria-expanded", String(open));
  $("menu-toggle").classList.toggle("on", open);
  $("menu-toggle").textContent = open ? "✕ Close menu" : "☰ Menu";
  localStorage.setItem("scdash.menuOpen", open ? "1" : "0");
  if (relayout) place();
}
$("menu-toggle").addEventListener("click", () => setMenuOpen(!document.querySelector("main.dash").classList.contains("menu-open")));
$("min-count").addEventListener("click", () => setMenuOpen(true));
setMenuOpen(localStorage.getItem("scdash.menuOpen") === "1", false);
$("fit").value = fitOn() ? "fit" : "scroll";
$("fit").addEventListener("change", () => { localStorage.setItem("scdash.fit", $("fit").value); place(); });
$("fit-arrange").addEventListener("click", () => $("arrange-open").click());
$("fit-scroll").addEventListener("click", () => { $("fit").value = "scroll"; localStorage.setItem("scdash.fit", "scroll"); place(); });
$("qt-popup").value = qtPopupStyle();
$("qt-popup").addEventListener("change", (e) => setQtPopup(e.target.value));
$("qt-see").value = String(Math.round(qtSeeThrough() * 100));
$("qt-see").addEventListener("input", (e) => setQtSeeThrough(+e.target.value / 100));
$("panel-scale").checked = localStorage.getItem("scdash.panelScale") !== "off";
$("panel-scale").addEventListener("change", (e) => { localStorage.setItem("scdash.panelScale", e.target.checked ? "on" : "off"); place(); });
$("arrange-mode").value = snapOn() ? "snap" : "free";
$("arrange-mode").addEventListener("change", (e) => { localStorage.setItem("scdash.arrangeMode", e.target.value); place(); });
$("theme").value = localStorage.getItem("scdash.theme") ?? "";
if ($("theme").selectedIndex < 0) $("theme").value = "";
$("theme").addEventListener("change", () => {
  if ($("theme").value) localStorage.setItem("scdash.theme", $("theme").value);
  else localStorage.removeItem("scdash.theme");
  window.scdashApplyTheme();
});
// The theme on foot, or no change. Saved by the app, because the overlays follow it too.
const saveLook = (url, body) => fetch(url, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).then((r) => (r.ok ? r.json() : null)).catch(() => null);
const showFootLook = (v) => { if (v) $("foot-look").value = v.foot; };
const loadFootLook = () => fetch("/api/ship-looks").then((r) => (r.ok ? r.json() : null)).then(showFootLook).catch(() => {});
loadFootLook();
// The page starts by following the game again, so a mode pressed earlier no longer holds the look.
if (modeSetting() === "auto") saveLook("/api/foot-look", { foot: null });
if (!["127.0.0.1", "localhost"].includes(location.hostname)) { $("foot-look").disabled = true; $("foot-look").title = "Change this on your PC"; }
$("foot-look").addEventListener("change", async () => {
  const v = await saveLook("/api/ship-looks", { foot: $("foot-look").value });
  if (v) showFootLook(v); else loadFootLook();
});
// Says why the picked theme isn't the one you see.
const themeNow = (v) => {
  $("theme-now").hidden = !v?.theme;
  $("theme-now").textContent = !v?.theme ? "" : v.foot ? "You're on foot now, so you see the theme picked under On foot." : `You're in ${v.ship} now, which has its own look.`;
};
window.addEventListener("scdash-shiplook", (e) => themeNow(e.detail));
for (const [label, cards] of [["Cards: body and air around you", true], ["Moving gauges: HP, oxygen, food, water", false]]) {
  const g = document.createElement("optgroup");
  g.label = label;
  for (const [v, name] of VITAL_STYLES) if (isCards(v) === cards) g.append(new Option(name, v));
  $("vital-style").append(g);
}
$("body-page").append(...DESIGNS.map(([v, name]) => new Option(name, v)), new Option("Rings and lists (as before)", "classic"));
$("body-page").value = localStorage.getItem("scdash.bodyPage") || "first";
$("body-page").addEventListener("change", (e) => localStorage.setItem("scdash.bodyPage", e.target.value));
$("body-main").value = allCards() ? "all" : "";
$("body-main").addEventListener("change", (e) => { localStorage.setItem("scdash.bodyMain", e.target.value); showScan(); });
for (const k of CARDS) {
  const l = document.createElement("label"), c = document.createElement("input");
  c.type = "checkbox"; c.checked = !cardsOff().includes(k);
  c.addEventListener("change", () => { setCardOff(k, !c.checked); scan?.again(); });
  l.append(c, ` ${CARD_NAMES[k]}`);
  $("body-cards").append(l);
}
$("text-size").value = localStorage.getItem("scdash.textSize") || "auto";
$("text-size").addEventListener("change", () => {
  localStorage.setItem("scdash.textSize", $("text-size").value);
  window.scdashApplyTextSize?.();
  place();
});

// Free placement: every panel has a spot on a 24-column grid with 10 px rows. Panels can go
// anywhere; a panel dropped onto others pushes them down. Narrow windows stack the panels.
let stacked = false;
const colW = () => $("grid").clientWidth / COLS;
const overlaps = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
const isOff = (id) => layout.hidden.includes(id) || layout.docked.includes(id);
const visibleIds = () => layout.order.filter((id) => !isOff(id));

/** Height in rows that fits the panel's content. */
function naturalRows(id) {
  const el = panelEls[id];
  const keep = el.style.height;
  el.style.height = "auto";
  el.classList.add("measuring");
  const h = el.offsetHeight;
  el.classList.remove("measuring");
  el.style.height = keep;
  return Math.max(MIN_H, Math.ceil((h + GAP) / rowPx));
}

/** Full view on or off: the panel grows to show the whole page, and goes back to its old size. */
function setFull(id, on) {
  const p = layout.pos[id];
  if (!p || !FULL[id]) return;
  if (on) {
    // Remember the whole arrangement once, so compacting puts every panel back.
    if (!Object.keys(layout.full).length) layout.beforeFull = structuredClone(layout.pos);
    layout.full[id] = { ...p };
    p.w = Math.max(p.w, 12);
    p.x = Math.min(p.x, COLS - p.w);
    p.h = Math.max(p.h, 70);
    layout.collapsed = layout.collapsed.filter((c) => c !== id);
    settle(id);
  } else {
    const was = layout.full[id];
    delete layout.full[id];
    if (!Object.keys(layout.full).length && Object.keys(layout.beforeFull ?? {}).length) {
      // Last one compacted and nothing was moved by hand meanwhile: everything goes back.
      for (const [k, q] of Object.entries(layout.beforeFull)) layout.pos[k] = { ...q };
      layout.beforeFull = {};
      settle(null);
    } else if (was) {
      p.w = was.w; p.h = was.h; p.x = Math.min(p.x, COLS - p.w);
      settle(id);
    }
  }
}

/** Gives panels without a spot one: the first free place, top-left first (old layouts keep their order and widths). */
function placeMissing() {
  const placed = visibleIds().filter((id) => layout.pos[id]).map((id) => layout.pos[id]);
  for (const id of visibleIds()) {
    if (layout.pos[id]) continue;
    const cols = layout.sizes[id]?.cols ?? 1;
    const w = DEFAULT_POS[id]?.w ?? Math.min(COLS, cols * 8);
    const h = DEFAULT_H[id] ?? 16;
    let spot = null;
    for (let y = 0; !spot && y < 5000; y++) {
      for (let x = 0; x + w <= COLS; x++) {
        const r = { x, y, w, h };
        if (!placed.some((p) => overlaps(p, r))) { spot = r; break; }
      }
    }
    layout.pos[id] = spot;
    placed.push(spot);
  }
}

/** Moves panels that overlap `id` (and then each other) down, below it. */
function settle(id) {
  const fixed = layout.pos[id];
  const done = fixed ? [fixed] : [];
  const others = visibleIds().filter((o) => o !== id && layout.pos[o]).sort((a, b) => layout.pos[a].y - layout.pos[b].y || layout.pos[a].x - layout.pos[b].x);
  for (const o of others) {
    const p = layout.pos[o];
    let hit;
    while ((hit = done.find((d) => overlaps(d, p)))) p.y = hit.y + hit.h;
    done.push(p);
  }
}

// Minimised panels leave the grid for a compact strip above it, and the open panels reflow
// into the freed space. Display only: the saved layout (layout.pos) is never changed here.
let disp = {}; // id -> display position {x,y,w,h} for open panels
const isMin = (id) => layout.collapsed.includes(id) || modeCollapsed(id) || tripGivesWay(id);
const shown = (id) => disp[id] ?? layout.pos[id];

/** Moves open panels up into gaps, widens them into empty columns and lengthens them down. */
function reflow(ids) {
  const out = {};
  for (const id of ids) out[id] = { ...layout.pos[id] };
  const anyMin = visibleIds().some((id) => layout.pos[id] && isMin(id));
  // Snap: panels always close up so the layout stays aligned with no holes.
  if (!anyMin && !snapOn()) return out;
  const sorted = [...ids].sort((a, b) => out[a].y - out[b].y || out[a].x - out[b].x);
  const colOverlap = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w;
  // 1. Gravity: each panel moves up to just below the panels above it in its columns.
  const done = [];
  for (const id of sorted) {
    const p = out[id];
    p.y = done.reduce((y, q) => (colOverlap(q, p) ? Math.max(y, q.y + q.h) : y), 0);
    done.push(p);
  }
  // 2. Widen into columns that nothing uses over the panel's height (right first, then left).
  const free = (id, x) => x >= 0 && x < COLS && !sorted.some((o) => o !== id && out[o].x <= x && x < out[o].x + out[o].w && out[o].y < out[id].y + out[id].h && out[id].y < out[o].y + out[o].h);
  for (const id of sorted) {
    const p = out[id];
    while (free(id, p.x + p.w)) p.w++;
    while (free(id, p.x - 1)) { p.x--; p.w++; }
  }
  // Gravity again: widening can open room above.
  sorted.sort((a, b) => out[a].y - out[b].y || out[a].x - out[b].x);
  done.length = 0;
  for (const id of sorted) {
    const p = out[id];
    p.y = done.reduce((y, q) => (colOverlap(q, p) ? Math.max(y, q.y + q.h) : y), 0);
    done.push(p);
  }
  // 3. Lengthen each panel down to the next panel below it, or to the bottom of the layout.
  const bottom = Math.max(0, ...sorted.map((id) => out[id].y + out[id].h));
  for (const id of sorted) {
    const p = out[id];
    const below = sorted.filter((o) => o !== id && colOverlap(out[o], p) && out[o].y >= p.y + p.h).map((o) => out[o].y);
    p.h = Math.max(p.h, (below.length ? Math.min(...below) : bottom) - p.y);
  }
  return out;
}

// Grid layout: the open panels in even rows, worked out from however many there are right now, so a
// panel that opens, closes or goes to More never leaves one stretched over the whole width. The
// player's own places (layout.pos) are kept and give the order. Resizing a panel, or dropping one
// beside another, makes the grid as it stands the player's own layout.
const GRID_AUTO = 9;
const GRID_CHOICES = [0, GRID_AUTO, 2, 3, 4];
let gridMin = {}; // id -> smallest readable height (px) of its whole row, so a row stays level

function gridRects(ids) {
  const out = {};
  gridMin = {};
  const sorted = [...ids].sort((a, b) => layout.pos[a].y - layout.pos[b].y || layout.pos[a].x - layout.pos[b].x);
  const full = sorted.filter((id) => layout.full[id]), rest = sorted.filter((id) => !layout.full[id]);
  const n = rest.length;
  const cols = layout.grid !== GRID_AUTO ? layout.grid : portrait() || n <= 4 ? 2 : n <= 9 ? 3 : 4;
  // Panels showing all their details get a row each; the others are spread evenly over the rows.
  const rows = full.map((id) => [id]);
  const count = Math.ceil(n / cols);
  for (let i = 0, at = 0; i < count; i++) {
    const k = Math.floor(n / count) + (i < n % count ? 1 : 0);
    rows.push(rest.slice(at, at + k));
    at += k;
  }
  let y = 0;
  for (const row of rows) {
    const h = Math.max(...row.map((id) => (layout.full[id] ? 70 : DEFAULT_H[id] ?? 16)));
    const least = Math.max(...row.map((id) => MIN_PX[id] ?? 100));
    row.forEach((id, i) => {
      out[id] = { x: (i * COLS) / row.length, y, w: COLS / row.length, h };
      gridMin[id] = least;
    });
    y += h;
  }
  return out;
}

/** Makes the grid as it stands the player's own layout, so single panels can be changed. */
function leaveGrid() {
  if (!layout.grid) return;
  const pos = structuredClone(layout.pos);
  for (const [id, q] of Object.entries(disp)) pos[id] = { ...q };
  // Panels that are away for now (minimised, or the globe far from a planet) come back below.
  let bottom = Math.max(0, ...Object.values(disp).map((q) => q.y + q.h));
  for (const id of visibleIds()) {
    if (!pos[id] || disp[id]) continue;
    pos[id] = { ...pos[id], y: bottom };
    bottom += pos[id].h;
  }
  layout.pos = pos;
  layout.grid = 0;
}

function showGridChoice() {
  $("grid-cols").value = String(layout.grid);
  $("grid-pick").hidden = stacked; // phones show one column
}
$("grid-cols").addEventListener("change", (e) => {
  layout.grid = Number(e.target.value);
  apply();
  changed();
});

/** The strip of minimised panels: one chip each, click to open. */
function renderStrip() {
  const strip = $("min-strip");
  if (!strip) return [];
  const mins = stacked ? [] : visibleIds().filter((id) => layout.pos[id] && isMin(id) && !offPlanet(id));
  strip.hidden = !mins.length;
  const mc = $("min-count");
  if (mc) { mc.hidden = !mins.length; mc.textContent = `▸ ${mins.length} minimised`; }
  const key = mins.join(",");
  if (strip.dataset.key !== key) {
    strip.dataset.key = key;
    strip.replaceChildren();
    if (mins.length) {
      const lbl = document.createElement("span");
      lbl.className = "min-strip-label";
      lbl.textContent = "Minimised";
      strip.appendChild(lbl);
    }
    for (const id of mins) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "min-chip";
      b.dataset.id = id;
      b.textContent = `▸ ${PANELS.find((p) => p.id === id).title}`;
      b.title = modeCollapsed(id) ? "Minimised by flight / on-foot mode. Click to open it until the mode changes." : "Click to open this panel again";
      b.addEventListener("click", () => {
        if (modeCollapsed(id)) { modeOpened.add(id); apply(); return; }
        layout.collapsed = layout.collapsed.filter((c) => c !== id);
        apply();
        changed();
      });
      strip.appendChild(b);
    }
  }
  return mins;
}

function fitOn() { return (localStorage.getItem("scdash.fit") ?? "fit") === "fit"; }

// Smallest height (px) at which each panel still shows its key values.
const MIN_PX = { biomon: 212, planet: 200, trip: 150, ship: 260, systems: 120, vitals: 170, location: 90, contract: 110, session: 100, perf: 90, copilot: 140, squad: 180, controls: 170, weapons: 150, preflight: 150, gforce: 150, earnings: 140, waypoint: 200, marks: 200 };
// Without the player's own Arrange order, panels are tucked away in this order when space runs out.
const TUCK_ORDER = ["planet", "waypoint", "marks", "squad", "earnings", "session", "gforce", "preflight", "contract", "perf", "location", "copilot", "weapons", "controls", "systems", "trip", "vitals", "ship"];
let fitPlan = null; // { boxes: {id: {top, height}}, tucked: [ids] } while fitting

/**
 * Fit to window: panels keep their columns and order from top to bottom; heights are scaled
 * to fill the window but never below each panel's readable minimum. If even minimum heights
 * don't fit, the least important panels are tucked away (not hidden in the profile) and named.
 */
function computeFit() {
  const grid = $("grid");
  const on = fitOn() && !stacked;
  document.documentElement.classList.toggle("dash-fit", on);
  fitPlan = null;
  if (!on) { rowPx = ROW; fitScale = 1; showFitWarning([]); return; }
  const r = grid.getBoundingClientRect();
  const z = r.width / grid.offsetWidth || 1;
  const avail = Math.max(240, (innerHeight - r.top - 14) / z);
  const visible = layout.order.filter((id) => layout.pos[id] && !isOff(id) && !isMin(id));
  const ranked = (layout.arrange ?? []).map((a) => a.id).filter((id) => visible.includes(id));
  const tuckList = [...[...ranked].reverse(), ...TUCK_ORDER.filter((id) => visible.includes(id) && !ranked.includes(id))];
  // The panel somebody asked for with "Show on the Dashboard" goes last.
  const asked = tuckList.indexOf(localStorage.getItem("scdash.askedPanel"));
  if (asked >= 0) tuckList.push(...tuckList.splice(asked, 1));
  const pack = (ids, s) => {
    const sorted = [...ids].sort((a, b) => shown(a).y - shown(b).y || shown(a).x - shown(b).x);
    const boxes = {};
    let bottom = 0;
    for (const id of sorted) {
      const p = shown(id);
      const height = Math.max(Math.min((layout.grid && gridMin[id]) || (MIN_PX[id] ?? 100), p.h * ROW), p.h * ROW * s);
      let top = 0;
      for (const q of sorted) {
        if (q === id) break;
        const b = boxes[q], qp = shown(q);
        if (b && qp.x < p.x + p.w && p.x < qp.x + qp.w) top = Math.max(top, b.top + b.height);
      }
      boxes[id] = { top, height };
      bottom = Math.max(bottom, top + height);
    }
    return { boxes, bottom };
  };
  let ids = [...visible];
  const tucked = [];
  for (;;) {
    // Largest scale that fits (binary search), between squeezed and stretched.
    let lo = 0.2, hi = 3, best = null;
    if (pack(ids, lo).bottom <= avail) {
      for (let i = 0; i < 20; i++) {
        const mid = (lo + hi) / 2;
        if (pack(ids, mid).bottom <= avail) { lo = mid; } else { hi = mid; }
      }
      best = lo;
    }
    if (best !== null || ids.length <= 1) {
      fitScale = best ?? 0.2;
      rowPx = ROW * fitScale;
      fitPlan = { ...pack(ids, fitScale), tucked };
      break;
    }
    const drop = tuckList.find((id) => ids.includes(id) && !tucked.includes(id));
    if (!drop) { fitScale = 0.2; rowPx = ROW * fitScale; fitPlan = { ...pack(ids, fitScale), tucked }; break; }
    tucked.push(drop);
    ids = ids.filter((x) => x !== drop);
  }
  showFitWarning(tucked);
}

function showFitWarning(tucked) {
  const w = $("fit-warn");
  if (!w) return;
  w.hidden = !tucked.length;
  if (tucked.length) {
    const names = tucked.map((id) => PANELS.find((p) => p.id === id).title);
    $("fit-warn-text").textContent = `Window too small for everything: put away ${names.join(", ")} so the rest stays readable. Make the window bigger, choose sizes with Arrange…, or let the page scroll to see all.`;
  }
}

function place() {
  const grid = $("grid");
  // One column on narrow screens and on phones turned sideways (too short to fit panels side by side).
  stacked = grid.clientWidth < 700 || innerHeight < 520;
  grid.classList.toggle("stacked", stacked);
  const mins = renderStrip();
  showGridChoice();
  disp = stacked ? {} : (layout.grid ? gridRects : reflow)(layout.order.filter((id) => layout.pos[id] && !isOff(id) && !mins.includes(id) && !offPlanet(id)));
  computeFit();
  let bottom = 0;
  for (const id of layout.order) {
    const el = panelEls[id];
    const p = shown(id);
    el.classList.toggle("in-strip", !stacked && (mins.includes(id) || offPlanet(id)));
    if (stacked || !p) {
      Object.assign(el.style, { left: "", top: "", width: "", height: "" });
      el.querySelector(".panel-body").style.zoom = "";
      continue;
    }
    if (el.hidden || mins.includes(id)) continue;
    const box = fitPlan?.boxes[id];
    el.classList.toggle("fit-tucked", !!fitPlan && !box);
    if (fitPlan && !box) continue;
    const cw = colW();
    el.style.left = `${p.x * cw}px`;
    el.style.top = box ? `${box.top}px` : `${p.y * rowPx}px`;
    el.style.width = `${p.w * cw - GAP}px`;
    el.style.height = el.classList.contains("collapsed") ? "" : box ? `${box.height - GAP}px` : `${p.h * rowPx - GAP}px`;
    el.classList.toggle("wide", p.w >= 12);
    // Text follows the panel: bigger panel, bigger text (compared with its starting size).
    const d = DEFAULT_POS[id];
    const scaleOn = $("panel-scale")?.checked && d && !layout.full[id];
    // Never below 85%, so text stays readable however small the panel gets.
    const hRows = box ? box.height / ROW : p.h;
    const k = scaleOn ? Math.min(2.2, Math.max(0.85, Math.min(p.w / d.w, hRows / d.h))) : 1;
    el.querySelector(".panel-body").style.zoom = k === 1 ? "" : String(Math.round(k * 100) / 100);
    bottom = box ? Math.max(bottom, box.top + box.height) : Math.max(bottom, (p.y + (el.classList.contains("collapsed") ? Math.ceil((el.offsetHeight + GAP) / rowPx) : p.h)) * rowPx);
  }
  grid.style.height = stacked ? "" : fitOn() ? `${bottom}px` : `${bottom + 40}px`;
  if (!grid.classList.contains("sizing")) markEdges();
  if ($("all-details")) allDetailsLabel();
}

function watchGrid() {
  let hgt = innerHeight;
  addEventListener("resize", () => {
    if (layoutMode() !== layout.cur) { syncSet(); apply(); return; }
    if (innerHeight !== hgt) { hgt = innerHeight; place(); }
  });
  let w = 0;
  new ResizeObserver(() => {
    const now = $("grid").clientWidth;
    if (now === w) return;
    w = now;
    place();
  }).observe($("grid"));
}

// Move a panel by dragging its title bar, resize by dragging its corner. Pointer events (not
// HTML drag and drop) so it works the same in the desktop app and in a browser.
function setupDrag() {
  $("grid").addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || stacked) return;
    const panel = e.target.closest(".panel");
    if (!panel) return;
    if (e.target.closest(".resize, .edge")) return startResize(e, panel);
    const head = e.target.closest(".panel-head");
    if (!head || e.target.closest(".panel-tools")) return;
    startMove(e, panel);
  });
}

function track(move, done) {
  const up = () => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", up);
    removeEventListener("pointercancel", up);
    done();
  };
  addEventListener("pointermove", move);
  addEventListener("pointerup", up);
  addEventListener("pointercancel", up);
}

/** Pointer position in grid pixels (works with the text-size zoom too). */
function gridPoint(ev) {
  const g = $("grid");
  const r = g.getBoundingClientRect();
  const z = r.width / g.offsetWidth || 1;
  return { x: (ev.clientX - r.left) / z, y: (ev.clientY - r.top) / z };
}

function ghost(p) {
  let ph = $("grid").querySelector(".panel-ph");
  if (!ph) {
    ph = document.createElement("div");
    ph.className = "panel-ph";
    $("grid").appendChild(ph);
  }
  const cw = colW();
  Object.assign(ph.style, { left: `${p.x * cw}px`, top: `${p.y * rowPx}px`, width: `${p.w * cw - GAP}px`, height: `${p.h * rowPx - GAP}px` });
  return ph;
}

// Snap (default): drop a panel on the middle of another and the two swap places; drop it on a side,
// the top or the bottom and the two share that place. Everything stays aligned and gaps are filled. Freeform: drop it anywhere; panels underneath move down.
function snapOn() { return (localStorage.getItem("scdash.arrangeMode") || "snap") === "snap"; }
function panelAt(g, except) {
  const cw = colW();
  return visibleIds().find((o) => {
    if (o === except || !layout.pos[o] || isMin(o) || offPlanet(o)) return false;
    const el = panelEls[o];
    if (el.hidden) return false;
    const l = el.offsetLeft, t = el.offsetTop;
    return g.x >= l && g.x <= l + el.offsetWidth && g.y >= t && g.y <= t + el.offsetHeight && cw > 0;
  });
}

/** What dropping at `g` on panel `o` does: "swap", or share its place: "left", "right", "top" or "bottom". */
function dropSide(g, o) {
  const el = panelEls[o], r = shown(o);
  const fx = (g.x - el.offsetLeft) / el.offsetWidth, fy = (g.y - el.offsetTop) / el.offsetHeight;
  if (r.w >= 2 * MIN_W) {
    const band = r.w >= 16 ? 0.4 : 0.3; // wide panels: easier to put something beside them
    if (fx < band) return "left";
    if (fx > 1 - band) return "right";
  }
  if (r.h >= 2 * MIN_H) {
    if (fy < 0.25) return "top";
    if (fy > 0.75) return "bottom";
  }
  return "swap";
}
const DROP_TEXT = { swap: "Swap places", left: "Side by side", right: "Side by side", top: "Put above", bottom: "Put below" };

/** Splits the place of panel `o` between it and `id`. False if a panel would no longer fit. */
function shareSpot(id, o, side) {
  const had = fitPlan?.tucked.length ?? 0, keep = { pos: layout.pos, grid: layout.grid };
  leaveGrid();
  const pos = structuredClone(layout.pos);
  const r = { ...shown(o) }, a = { ...r }, b = { ...r }; // a: left or top, b: right or bottom
  if (side === "left" || side === "right") {
    a.w = Math.ceil(r.w / 2);
    b.x = r.x + a.w; b.w = r.w - a.w;
  } else {
    a.h = Math.ceil(r.h / 2);
    b.y = r.y + a.h; b.h = r.h - a.h;
  }
  // The other panels as they show now, so nothing jumps back to an older place.
  for (const [k, q] of Object.entries(disp)) pos[k] = { ...q };
  const first = side === "left" || side === "top";
  pos[id] = first ? a : b;
  pos[o] = first ? b : a;
  layout.pos = pos;
  settle(null);
  place();
  if ((fitPlan?.tucked.length ?? 0) <= had) return true;
  Object.assign(layout, keep);
  place();
  return false;
}

function startMove(e, panel) {
  const id = panel.dataset.id;
  const p = { ...shown(id) };
  const start = gridPoint(e);
  const off = { x: start.x - p.x * colW(), y: start.y - p.y * rowPx };
  let moving = false, target = { ...p }, swapWith = null, side = "swap";
  track((ev) => {
    const g = gridPoint(ev);
    if (!moving) {
      if (Math.hypot(g.x - start.x, g.y - start.y) < 6) return;
      moving = true;
      panel.classList.add("dragging");
      $("grid").classList.add("editing");
    }
    const left = g.x - off.x, top = Math.max(0, g.y - off.y);
    panel.style.left = `${left}px`;
    panel.style.top = `${top}px`;
    target = { ...p, x: Math.min(COLS - p.w, Math.max(0, Math.round(left / colW()))), y: Math.round(top / rowPx) };
    if (snapOn() || layout.grid) {
      swapWith = panelAt(g, id);
      if (swapWith) {
        const o = panelEls[swapWith];
        side = snapOn() ? dropSide(g, swapWith) : "swap";
        const wide = side === "left" || side === "right", tall = side === "top" || side === "bottom";
        const w = o.offsetWidth / (wide ? 2 : 1), h = o.offsetHeight / (tall ? 2 : 1);
        const ph = ghost(target);
        ph.textContent = DROP_TEXT[side];
        Object.assign(ph.style, { left: `${o.offsetLeft + (side === "right" ? w : 0)}px`, top: `${o.offsetTop + (side === "bottom" ? h : 0)}px`, width: `${w}px`, height: `${h}px` });
        return;
      }
    }
    ghost(target).textContent = "";
    if (ev.clientY < 60) window.scrollBy(0, -12);
    else if (ev.clientY > innerHeight - 60) window.scrollBy(0, 12);
  }, () => {
    if (!moving) return;
    $("grid").querySelector(".panel-ph")?.remove();
    $("grid").classList.remove("editing");
    panel.classList.remove("dragging");
    layout.beforeFull = {}; // moved by hand: keep the player's arrangement
    if (swapWith && layout.pos[swapWith] && side !== "swap") {
      if (!shareSpot(id, swapWith, side)) { $("saved-note").textContent = "No room there: both panels would get too small to read"; return; }
    } else if (swapWith && layout.pos[swapWith]) {
      const mine = { ...layout.pos[id] };
      layout.pos[id] = { ...layout.pos[swapWith] };
      layout.pos[swapWith] = mine;
      settle(null);
    } else if (layout.grid) {
      place(); // dropped outside every panel: back into the grid
      return;
    } else {
      layout.pos[id] = target;
      settle(id);
    }
    place();
    changed();
  });
  e.preventDefault();
}

// Resizing. Panels that touch share a border: moving it gives one side exactly what the other side
// loses, so the rest of the board stays where it is. Drag any edge, or the corner. A panel at the
// right or bottom of the board has nothing beyond it, so there the corner moves its other border.
const AXIS = { x: { at: "x", len: "w", side: "y", span: "h" }, y: { at: "y", len: "h", side: "x", span: "w" } };
const touchSide = (a, b, A) => a[A.side] < b[A.side] + b[A.span] && b[A.side] < a[A.side] + a[A.span];

/** The board as it is on screen: { rects, min(id, axis), absorbed } in columns and rows. */
function boardNow() {
  const rects = {}, tall = {}, absorbed = new Set();
  const on = Object.keys(disp).filter((id) => !panelEls[id].hidden && (!fitPlan || fitPlan.boxes[id]));
  const away = visibleIds().filter((id) => layout.pos[id] && !on.includes(id));
  for (const id of on) {
    rects[id] = { ...disp[id] };
    // "Fit to window" keeps small panels readable: then they are taller than their rows say.
    tall[id] = fitPlan ? Math.round(fitPlan.boxes[id].height / rowPx) - disp[id].h : 0;
    // It also covers the place of a panel that is away for now: leave room for it to come back.
    if (away.some((o) => overlaps(layout.pos[o], disp[id]))) absorbed.add(id);
  }
  const size = (id, r, len) => (absorbed.has(id) ? Math.min(r[len], layout.pos[id][len] + r[len] - disp[id][len]) : r[len] + (len === "h" ? tall[id] : 0));
  const least = (id, len) => (len === "w" ? MIN_W : Math.max(MIN_H, Math.ceil(Math.min(MIN_PX[id] ?? 100, (rects[id].h + tall[id]) * rowPx) / rowPx)));
  const mins = Object.fromEntries(on.map((id) => [id, { w: Math.min(MIN_W, rects[id].w), h: least(id, "h") }]));
  return { rects, tall, absorbed, size, mins, pos: structuredClone(layout.pos) };
}

/** The panels on both sides of one border of `id`: every panel that has to move with it. */
function borderOf(rects, id, axis, end) {
  const A = AXIS[axis], line = rects[id][A.at] + (end ? rects[id][A.len] : 0);
  const before = new Set(end ? [id] : []), after = new Set(end ? [] : [id]);
  for (let grew = true; grew;) {
    grew = false;
    for (const [o, r] of Object.entries(rects)) {
      if (!after.has(o) && r[A.at] === line && [...before].some((b) => touchSide(rects[b], r, A))) { after.add(o); grew = true; }
      if (!before.has(o) && r[A.at] + r[A.len] === line && [...after].some((b) => touchSide(rects[b], r, A))) { before.add(o); grew = true; }
    }
  }
  return { before: [...before], after: [...after] };
}

/** Whether that border of `id` can be moved. */
function canMove(rects, id, axis, end) {
  const { before, after } = borderOf(rects, id, axis, end);
  if (before.length && after.length) return true;
  if (!snapOn()) return true;
  return axis === "y" && end && !fitOn(); // the page can get longer
}

/** Moves one border of `id` by `d` columns or rows (as far as the panels there allow). Changes `rects`. */
function moveBorder(b, rects, id, axis, end, d) {
  const A = AXIS[axis], room = (o) => b.size(o, rects[o], A.len) - b.mins[o][A.len];
  const start = (o, n) => { rects[o][A.at] += n; rects[o][A.len] -= n; }, stop = (o, n) => { rects[o][A.len] += n; };
  if (snapOn()) {
    const { before, after } = borderOf(rects, id, axis, end);
    for (const o of d > 0 ? after : before) d = Math.sign(d) * Math.min(Math.abs(d), Math.max(0, room(o)));
    for (const o of before) stop(o, d);
    for (const o of after) start(o, d);
    return d;
  }
  // Freeform: growing takes from the panels in the way, shrinking leaves the space empty.
  const me = rects[id], out = end ? d > 0 : d < 0;
  if (!out) {
    d = Math.sign(d) * Math.min(Math.abs(d), Math.max(0, room(id)));
  } else {
    const line = me[A.at] + (end ? me[A.len] : 0);
    const inWay = Object.keys(rects).filter((o) => o !== id && touchSide(rects[o], me, A) && (end ? rects[o][A.at] >= line : rects[o][A.at] + rects[o][A.len] <= line));
    const gap = (o) => (end ? rects[o][A.at] - line : line - rects[o][A.at] - rects[o][A.len]);
    let far = Math.abs(d);
    for (const o of inWay) far = Math.min(far, gap(o) + Math.max(0, room(o)));
    far = Math.min(far, end ? (axis === "x" ? COLS - line : Infinity) : line);
    for (const o of inWay) { const t = far - gap(o); if (t > 0) { if (end) start(o, t); else stop(o, -t); } }
    d = end ? far : -far;
  }
  if (end) stop(id, d); else start(id, d);
  return d;
}

/** Puts a changed board into the layout and draws it. False if a panel would no longer fit. */
function useBoard(b, rects) {
  const had = fitPlan?.tucked.length ?? 0, keep = layout.pos;
  const next = structuredClone(b.pos);
  for (const [id, r] of Object.entries(rects)) {
    const o = b.rects[id], q = next[id];
    if (r.x === o.x && r.y === o.y && r.w === o.w && r.h === o.h) continue;
    if (b.absorbed.has(id)) for (const k of ["x", "y", "w", "h"]) q[k] = Math.max(k === "w" || k === "h" ? 1 : 0, q[k] + r[k] - o[k]);
    else next[id] = { ...r, h: r.h + (r.h !== o.h ? b.tall[id] : 0) };
  }
  // Near a planet the trip panel waits behind the Planet panel: it keeps the same place.
  const t = next.trip, pl = next.planet;
  if (tripGivesWay("trip") && JSON.stringify(pl) !== JSON.stringify(b.pos.planet)) {
    const above = t.y <= pl.y;
    Object.assign(t, { x: pl.x, w: pl.w, y: above ? Math.max(0, pl.y - t.h) : pl.y + pl.h });
  }
  layout.pos = next;
  place();
  if ((fitPlan?.tucked.length ?? 0) <= had) return true;
  layout.pos = keep;
  place();
  return false;
}

/** The border the corner (and the ◂ ▸ buttons) should move: the far one, or the near one at the edge of the board. */
const cornerEnd = (rects, id, axis) => (canMove(rects, id, axis, true) ? true : canMove(rects, id, axis, false) ? false : null);

/** Makes a panel `dw` columns wider and `dh` rows taller (or less), at its neighbours' cost. */
function growPanel(b, id, dw, dh) {
  const rects = structuredClone(b.rects);
  for (const [axis, d] of [["x", dw], ["y", dh]]) {
    const end = d ? cornerEnd(rects, id, axis) : null;
    if (end != null) moveBorder(b, rects, id, axis, end, end ? d : -d);
  }
  return rects;
}

function startResize(e, panel) {
  const id = panel.dataset.id, edge = e.target.closest(".edge")?.dataset.edge;
  if (!disp[id]) return;
  const before = { pos: layout.pos, grid: layout.grid };
  if (layout.grid) { leaveGrid(); place(); }
  const b = boardNow();
  const undoLeave = () => { if (before.grid && !layout.grid) { Object.assign(layout, before); place(); } };
  if (!b.rects[id]) { undoLeave(); return; }
  const from = gridPoint(e), row = rowPx, col = colW();
  const grid = $("grid");
  panel.classList.add("resizing");
  grid.classList.add("editing", "sizing");
  let last = "0,0", mine = layout.pos, moved = false;
  track((ev) => {
    if (layout.pos !== mine) return; // Flight / On foot switched meanwhile
    const g = gridPoint(ev), dx = Math.round((g.x - from.x) / col), dy = Math.round((g.y - from.y) / row);
    const key = `${dx},${dy}`;
    if (key === last) return;
    last = key;
    let rects;
    if (edge) {
      rects = structuredClone(b.rects);
      const axis = edge === "e" || edge === "w" ? "x" : "y", end = edge === "e" || edge === "s", d = axis === "x" ? dx : dy;
      if (d && canMove(rects, id, axis, end)) moveBorder(b, rects, id, axis, end, d);
    } else rects = growPanel(b, id, dx, dy);
    if (useBoard(b, rects)) moved = true;
    mine = layout.pos;
  }, () => {
    grid.classList.remove("editing", "sizing");
    panel.classList.remove("resizing");
    if (layout.pos !== mine) return;
    if (!moved) { undoLeave(); return; }
    layout.beforeFull = {};
    changed();
  });
  e.preventDefault();
}

/** The panel to put beside one that fills the row: another full-width one if there is, nearest first, below before above. */
function rowMate(rects, id) {
  const y = rects[id].y;
  const far = (o) => (rects[o].y > y ? rects[o].y - y : 10000 + y - rects[o].y);
  return Object.keys(rects).filter((o) => o !== id).sort((a, b) => (rects[b].w === COLS) - (rects[a].w === COLS) || far(a) - far(b) || rects[a].x - rects[b].x)[0] ?? null;
}

/** The ◂ ▸ buttons and double-click: one step, saved at once. */
function resizeStep(id, dw, dh) {
  if (!disp[id]) return;
  const before = { pos: layout.pos, grid: layout.grid };
  if (layout.grid) { leaveGrid(); place(); }
  const b = boardNow();
  let ok = false;
  if (b.rects[id] && dw && cornerEnd(b.rects, id, "x") == null) {
    // It fills the row. Narrower: the panel below (or above) comes up beside it.
    const next = dw < 0 ? rowMate(b.rects, id) : null;
    ok = !!next && shareSpot(next, id, "right");
    if (!ok) $("saved-note").textContent = dw < 0 ? "No other panel fits beside this one" : "This panel already fills the row";
  } else if (b.rects[id]) ok = useBoard(b, growPanel(b, id, dw, dh));
  if (ok) { layout.beforeFull = {}; changed(); } else if (before.grid) { Object.assign(layout, before); place(); }
}

/** Shows a resize cursor only on the borders that can move. */
function markEdges() {
  if (stacked) return;
  const { rects } = boardNow();
  for (const id of Object.keys(rects)) {
    const can = [["n", "y", false], ["e", "x", true], ["s", "y", true], ["w", "x", false]].filter(([, a, end]) => canMove(rects, id, a, end)).map(([k]) => k).join("");
    if (panelEls[id].dataset.edges !== can) panelEls[id].dataset.edges = can;
  }
}

// Double-click the corner to fit the height to the content.
document.addEventListener("dblclick", (e) => {
  const handle = e.target.closest(".panel .resize");
  if (!handle) return;
  const id = handle.closest(".panel").dataset.id;
  if (!layout.pos[id]) return;
  const now = boardNow();
  if (now.rects[id]) resizeStep(id, 0, naturalRows(id) - now.rects[id].h - now.tall[id]);
});

// ------------------------------------------------------------------ live data

let holo = null;
let board = null; // the Controls panel's buttons
let maxRem = 0;
let lastDest = "";
let contract = null;
/** Kills the player called out (Squad page, Kills): only while that is on, or something was counted. */
function showCalled(v) {
  const el = $("d-called");
  if (!el) return;
  el.hidden = v.mic !== "on" && !v.here;
  el.dataset.mic = v.mic;
  el.title = v.mic === "on" ? "Listening for your kill words" : "";
  el.querySelector("span").textContent = `${v.here} ${v.here === 1 ? "kill" : "kills"} called${v.row > 1 ? `, ${v.row} in a row` : ""}`;
}
addEventListener("scdash-kills", (e) => showCalled(e.detail));
fetch("/api/kills").then((r) => (r.ok ? r.json() : null)).then((v) => v && showCalled(v)).catch(() => {});
document.addEventListener("click", (e) => { const b = e.target.closest?.("#d-called button"); if (b) fetch(`/api/kills/${b.dataset.do}`, { method: "POST", headers: { "content-type": "application/json" }, body: "{}" }).catch(() => {}); });
const trends = {};
const VITALS = [["health", "Health"], ["oxygen", "Oxygen"], ["hunger", "Food"], ["thirst", "Water"]];
const SYSTEM_NAMES = { pwr: "Power", thr: "Thrusters", shld: "Shields", cool: "Cooling", qdrv: "Quantum", wpn: "Weapons", radr: "Radar", prox: "Proximity", hit: "Hits", misl: "Missiles" };
const FACE_NAMES = { 1: ["Bubble"], 2: ["Front", "Back"], 4: ["Front", "Back", "Left", "Right"] };

// Vitals as moving gauges (vitalgauges.js); the Pilot vitals panel has a small set of the same.
let gauges = null;
// Or cards about your body and the air around you, in one of seven designs (bodycards.js). Here only the most
// important ones and what needs you, unless "All cards" is picked; the Vitals page has them all.
const body = new BodyModel({ keep: true });
let scan = null;
function allCards() { return localStorage.getItem("scdash.bodyMain") === "all"; }
function showScan() {
  const on = isCards(gauges.style), design = gauges.style === "scanlive" ? "scan" : gauges.style;
  panelEls.vitals.classList.toggle("scan", on);
  // The one dot on the heart line moves whatever Movement says (that is for the gauges), as in Performance Mode:
  // only the "always still" cards and Animations Off stop it.
  const live = on && (document.documentElement.classList.contains("perf") || (gauges.style !== "scan" && localStorage.getItem("scdash.motion") !== "off"));
  if (on && !scan) scan = new BodyCards($("d-scan"), { design, live, main: !allCards(), model: body });
  else scan?.set({ design: on ? design : scan.design, live, main: !allCards() });
}
function buildVitals() {
  gauges = new VitalGauges(() => ({ bpm: ecg.bpm, live: !panelEls.vitals.classList.contains("vitals-idle") }));
  for (const [key, name] of VITALS) {
    trends[key] = new TrendEstimator();
    for (const [box, mini] of [[$("d-vitals"), false], [$("d-bm-tanks"), true]]) {
      const row = document.createElement("div");
      row.className = "d-vital";
      row.dataset.key = key;
      row.innerHTML = `<canvas class="vg" aria-hidden="true"></canvas><span class="n"></span>${mini ? "<b>—</b>" : "<b>—</b><small></small>"}`;
      row.querySelector(".n").textContent = mini ? name.replace("Health", "HP").replace("Oxygen", "O₂") : name;
      box.appendChild(row);
      row.gauge = gauges.add(row.querySelector("canvas"), key);
    }
  }
}

const bar = (id, v) => { $(id).style.width = v == null ? "0" : `${Math.max(0, Math.min(1, v)) * 100}%`; };
/** 1234 -> "1,234", 25300 -> "25.3k", 2400000 -> "2.4M" (fits a narrow tape). */
const shortNum = (v) => {
  const a = Math.abs(v);
  if (a < 10000) return Math.round(v).toLocaleString();
  if (a < 1e6) return `${+(v / 1e3).toFixed(a < 1e5 ? 1 : 0)}k`;
  return `${+(v / 1e6).toFixed(a < 1e7 ? 2 : 1)}M`;
};
/** A moving scale with the value in a pointer box (speed and altitude). */
function tape(id, val) {
  const box = $(id);
  const ptr = box.querySelector(".tape-ptr");
  const marks = box.querySelector(".tape-marks");
  if (val == null || !isFinite(val)) { ptr.textContent = "—"; if (marks.dataset.key) { marks.dataset.key = ""; marks.replaceChildren(); } return; }
  const a = Math.abs(val);
  const step = a < 100 ? 10 : a < 500 ? 50 : a < 2000 ? 100 : a < 10000 ? 500 : a < 50000 ? 5000 : 50000;
  ptr.textContent = shortNum(val);
  const base = Math.round(val / step) * step;
  const key = `${base}|${step}|${Math.round((val - base) / step * 20)}`;
  if (marks.dataset.key === key) return;
  marks.dataset.key = key;
  marks.replaceChildren();
  for (let k = -3; k <= 3; k++) {
    const v = base + k * step;
    const y = 50 - ((v - val) / step) * 15;
    if (y < 4 || y > 96) continue;
    const m = document.createElement("span");
    m.style.top = `${y}%`;
    m.textContent = shortNum(v);
    marks.appendChild(m);
  }
}
/** Heading strip: ±45° around the nose, a label every 15°. Built once; turning slides it. */
const hdgTurn = smoothHeading(headingTape);
function headingTape(h) {
  const el = $("d-hdg-tape");
  $("d-hdg").textContent = h == null || !isFinite(h) ? "—" : `${Math.round(((h % 360) + 360) % 360)}°`;
  if (!el.firstChild) {
    const names = { 0: "N", 90: "E", 180: "S", 270: "W" };
    const strip = document.createElement("i");
    for (let d = -60; d <= 420; d += 15) {
      const deg = ((d % 360) + 360) % 360;
      const m = document.createElement("span");
      m.style.left = `${50 + (d / 90) * 100}%`;
      m.textContent = names[deg] ?? String(deg);
      strip.appendChild(m);
    }
    el.appendChild(strip);
  }
  el.firstChild.hidden = h == null;
  if (h != null) el.firstChild.style.transform = `translateX(${(-(h / 90) * 100).toFixed(3)}%)`;
}

let marksPanel = null; // quick marks
let squadPanel = null; // who is in the squad, calls for support and quick calls
let wayPanel = null; // the Trip page's waypoint guide
let navPanel = null, nearSeen = { v: false, since: 0 }, planetFrameAt = 0;
// The game closed: you're not near a planet any more, so the planet panel goes away.
setInterval(() => {
  if (!nearPlanet || Date.now() - planetFrameAt < GONE_MS) return;
  nearPlanet = false; nearSeen = { v: false, since: 0 }; modeOpened.delete("planet"); apply();
}, 1000);
function seePlanet(f) {
  planetFrameAt = Date.now();
  const jumping = onJump(navPanel?.state.get(), f); // to a place on a planet or moon: the globe stays
  // Away from planets only while your waypoint is a marker in space.
  const v = onPlanet(f) || jumping || (inShip(f) && spaceWay(navPanel?.state.get(), f)) || justPinged(navPanel?.state.get(), f);
  const now = Date.now();
  if (v !== nearSeen.v) { nearSeen = { v, since: now }; return; }
  if (v !== nearPlanet && now - nearSeen.since >= 2000) { nearPlanet = v; modeOpened.delete("planet"); apply(); }
}
// Taking a contract brings the Contract panel onto the Dashboard: it takes the place of the least
// important panel there, which goes into More. When the contract ends they swap back.
// Option (localStorage scdash.contractAuto, on by default).
const VICTIMS = { fly: ["squad", "location", "copilot"], walk: ["session", "squad", "copilot"] };
let contractSeen = { v: false, since: 0 };
function autoContract(has) {
  const now = Date.now();
  if (has !== contractSeen.v) { contractSeen = { v: has, since: now }; return; }
  if (now - contractSeen.since < (has ? 1500 : 4000)) return;
  if (localStorage.getItem("scdash.contractAuto") === "off" && !layout.autoSwap) return;
  if (has && !layout.autoSwap && localStorage.getItem("scdash.contractAuto") !== "off" && isOff("contract") && !layout.hidden.includes("contract")) {
    const base = layout.cur.startsWith("walk") ? "walk" : "fly";
    // The Squad panel stays while there is a squad, or when the player asked for it.
    const squad = squadPanel?.busy() || localStorage.getItem("scdash.askedPanel") === "squad";
    const victim = VICTIMS[base].filter((id) => id !== "squad" || !squad).find((id) => !isOff(id) && layout.pos[id] && !panelEls[id].hidden);
    if (!victim) return;
    if (flyId === "contract") closeFly(false);
    const vp = layout.pos[victim];
    layout.autoSwap = { victim, pos: { ...vp } };
    layout.pos.contract = { x: vp.x, y: vp.y, w: vp.w, h: Math.max(vp.h, 20) };
    layout.docked = layout.docked.filter((x) => x !== "contract");
    layout.docked.push(victim);
    apply();
    if (committed !== null) committed = JSON.stringify(layout); // not a step of the player's to undo
    scheduleSave();
    $("saved-note").textContent = `Contract taken: ${PANELS.find((p) => p.id === victim).title} moved to More`;
  } else if (!has && layout.autoSwap) {
    const { victim, pos } = layout.autoSwap;
    layout.autoSwap = null;
    if (flyId) closeFly(false);
    if (!layout.docked.includes("contract")) layout.docked.push("contract");
    layout.docked = layout.docked.filter((x) => x !== victim);
    layout.hidden = layout.hidden.filter((x) => x !== victim);
    // Resized meanwhile: the panel that comes back takes the place as it is now.
    const c = layout.pos.contract;
    const same = pos && c && c.x === pos.x && c.y === pos.y && c.w === pos.w && c.h === Math.max(pos.h, 20);
    if (pos) layout.pos[victim] = same || !c ? pos : { ...c };
    apply();
    if (committed !== null) committed = JSON.stringify(layout); // not a step of the player's to undo
    scheduleSave();
    $("saved-note").textContent = "Contract ended: panels swapped back";
  }
}
let lastVitalsAt = 0;
function setVitalsIdle(idle) {
  if (idle === panelEls.biomon.classList.contains("vitals-idle")) return;
  for (const id of ["biomon", "vitals"]) panelEls[id].classList.toggle("vitals-idle", idle);
  if (idle) {
    body.read(null);
    if (isCards(gauges.style)) scan?.paint();
    ecg.bpm = 0; ecg.dead = false;
    mini?.set(0);
    $("d-bpm").textContent = $("d-bm-bpm").textContent = "—";
    for (const r of document.querySelectorAll("#d-vitals .d-vital, #d-bm-tanks .d-vital")) {
      r.gauge.p = null;
      r.classList.remove("ok", "warn", "bad");
      r.querySelector("b").textContent = "—";
    }
    for (const id of ["d-bm-alert", "d-v-alert"]) $(id).hidden = true;
    panelEls.biomon.classList.remove("alerting");
  }
}
// The game closed or the connection dropped: no frames, so go still.
setInterval(() => { if (Date.now() - lastVitalsAt > 3000) setVitalsIdle(true); }, 1000);
let inTurret = null;
/** The Flight button says Turret while you sit in one. */
function seeTurret(on) {
  if (on === inTurret) return;
  inTurret = on;
  const b = document.querySelector('#mode-seg [data-m="fly"]');
  if (b) b.lastChild.textContent = on ? "Turret" : "Flight";
  panelEls.ship.classList.toggle("in-turret", on);
}
function onFrame(f) {
  seeMode(f);
  const gunner = inTurretSeat(f) && playerMode === "fly", drawn = shipToDraw(f);
  seeTurret(gunner);
  seePlanet(f);
  if (navPanel && !panelEls.planet.classList.contains("collapsed")) navPanel.update(f);
  marksPanel?.frame(f);
  if (wayPanel && !panelEls.waypoint.hidden && !panelEls.waypoint.classList.contains("collapsed")) wayPanel.update(f);
  const veh = f.vehicle?.state;
  board.setState(veh ?? null, f);
  const st = f.actor?.state;
  const hierarchy = st?.location?.hierarchy ?? [];

  // Trip
  const qt = veh?.quantum_travel;
  // ETA and distance are only set while travelling, so they also mean "in quantum".
  const state = qt?.eta_seconds != null || qt?.remaining_distance_m != null ? QT + "TRAVELING" : qt?.state ?? "";
  const words = { TRAVELING: "In quantum", ALIGNING: "Aligning", SPOOLING: "Spooling", COOLDOWN: "Cooling down", IDLE: "Idle", OFF: "Drive off" };
  $("d-trip-state").textContent = veh ? words[state.replace(QT, "")] ?? "Idle" : "On foot";
  panelEls.trip.dataset.qt = state.replace(QT, "").toLowerCase();
  // A jump to a place on a planet or moon shows on the globe, so the board stays as it is.
  const busy = /TRAVELING|ALIGNING|SPOOLING/.test(state) && !jumpBody(navPanel?.state.get(), f);
  if (busy !== qtBusy) { qtBusy = busy; if (nearPlanet) apply(); }
  const dest = nameOf(qt?.destination);
  if (dest !== lastDest) { maxRem = 0; lastDest = dest; }
  $("d-trip-dest").textContent = dest ? `to ${dest}` : "";
  const rem = qt?.remaining_distance_m;
  if (state === QT + "TRAVELING" && rem != null) maxRem = Math.max(maxRem, rem);
  $("d-trip-bar").style.width = state === QT + "TRAVELING" && maxRem ? `${(1 - rem / maxRem) * 100}%` : "0";
  $("d-trip-eta").textContent = state === QT + "TRAVELING" ? (qt?.eta_seconds != null ? fmtEta(qt.eta_seconds) : "In jump") : "—";
  $("d-trip-rem").textContent = state === QT + "TRAVELING" ? fmtDist(rem) : "—";
  const qf = veh?.flight?.instruments?.quantum_fuel;
  const shipName = veh?.name || "Ship";
  seeFuel({ ship: shipName, traveling: state === QT + "TRAVELING", fuel: qf, dist: maxRem });
  $("d-qfuel").textContent = veh ? fuelText(shipName, qf) : "—";
  $("d-qfuel").classList.toggle("low", !!veh && fuelLow(shipName, qf));
  updateQtPopup({ traveling: state === QT + "TRAVELING", dest, eta: qt?.eta_seconds != null ? fmtEta(qt.eta_seconds) : "In jump", rem: fmtDist(rem), progress: maxRem && rem != null ? 1 - rem / maxRem : null, fuel: veh ? fuelText(shipName, qf) : null, fuelLow: veh && fuelLow(shipName, qf) });
  const ins = veh?.flight?.instruments;
  const spd = ins?.speed;
  $("d-speed").textContent = spd == null ? "—" : spd >= 1e6 ? `${Math.round(spd / 1000).toLocaleString()} km/s` : spd >= 1000 ? `${(spd / 1000).toFixed(1)} km/s` : `${Math.round(spd)} m/s`;

  // Weapons (type pictures are guessed from the names)
  const wf = f.weapons;
  if (!panelEls.weapons.classList.contains("collapsed") && !panelEls.weapons.hidden) {
    renderWeapons($("d-weapons"), $("d-cms"), wf, veh ? { turretSeat: inTurretSeat(f) } : { emptyText: "Not in a ship" });
  }
  const wl = wf?.weapons ?? [];
  const seat = seatText(f);
  $("d-wpn-diag").textContent = weaponsDiag(f);
  $("d-wpn-group").textContent = wf?.preset_name ? `Group: ${wf.preset_name}` : seat ? `Seat: ${seat}` : "No seat";
  $("d-wpn-sum").textContent = wl.length ? `${wl.filter((x) => x.is_powered && x.ready_to_fire).length} of ${wl.length} ready${seat && wf?.preset_name ? ` · ${seat}` : ""}` : veh ? "No guns in this seat" : "";

  // Ship
  $("d-ship-name").textContent = drawn?.name || (drawn ? "Ship not reported" : "No ship");
  $("d-ship-mode").textContent = veh?.master_mode?.mode ? veh.master_mode.mode.replace("VEHICLE_MASTER_MODE_", "").replace("NAVIGATION", "NAV") : "";
  if (gunner) $("d-ship-mode").textContent = `${f.actor?.state?.seat_name || "Turret"}${drawn?.standIn && drawn.name && !drawn.picked ? " · last ship you were in" : ""}`;
  $("d-hull").textContent = pct(veh?.health);
  bar("d-hull-bar", veh?.health);
  bar("d-shield-bar", veh?.shields?.level);
  bar("d-h2-bar", ins?.hydrogen_fuel);
  bar("d-qtf-bar", ins?.quantum_fuel);
  $("d-h2").textContent = pct(ins?.hydrogen_fuel);
  $("d-qtf").textContent = pct(ins?.quantum_fuel);
  tape("d-tape-spd", veh ? spd : null);
  tape("d-tape-alt", veh ? ins?.radar_altitude : null);
  const vs = ins?.vertical_speed_indicator;
  $("d-vs").innerHTML = vs == null || !veh ? "" : `V/S <b class="${vs >= 0 ? "up" : "down"}">${vs >= 0 ? "+" : ""}${Math.abs(vs) >= 100 ? Math.round(vs) : vs.toFixed(1)}</b>`;
  const bo = ins?.boost;
  $("d-boost").innerHTML = bo?.reserves == null || !veh ? "" : `Boost <b class="${bo.critical ? "down" : ""}">${pct(bo.reserves)}</b>`;
  hdgTurn.set(veh ? ins?.heading : null);
  $("d-fuel").textContent = ins ? [ins.hydrogen_fuel != null && `H₂ ${pct(ins.hydrogen_fuel)}`, ins.quantum_fuel != null && `QT ${pct(ins.quantum_fuel)}`].filter(Boolean).join(" · ") || "—" : "—";
  $("d-shield").textContent = veh?.shields ? pct(veh.shields.level) : "—";
  const faces = veh?.shields?.faces ?? [];
  const fn = FACE_NAMES[faces.length] ?? [];
  renderFaces(faces, fn);
  if (holo) {
    holo.update({ vehicle: drawn, weapons: f.weapons?.weapons, turretSeat: inTurretSeat(f), seatName: f.actor?.state?.seat_name, manned: f.actor?.state?.crew_role !== "ACTOR_CREW_ROLE_CREW" });
    const line = $("d-turret");
    line.hidden = !gunner || !holo.turret;
    if (!line.hidden) {
      line.firstChild.textContent = turretText(holo.turret, f.weapons?.weapons);
      // The game doesn't always say which ship the turret is on.
      const sel = line.querySelector("select");
      if (drawn.standIn && !sel) line.append(shipPicker()); else if (!drawn.standIn) sel?.remove();
    }
  }

  // Systems
  const a = veh?.annunciators;
  const sys = $("d-sys");
  sys.replaceChildren();
  const attn = [];
  for (const [key, name] of Object.entries(SYSTEM_NAMES)) {
    const sev = a ? severity(a[key]) : "unknown";
    const d = document.createElement("span");
    d.className = `d-light ${sev}`;
    d.textContent = name;
    sys.appendChild(d);
    if (sev === "minor" || sev === "major") attn.push(name);
  }
  const chipsBox = $("d-chips");
  const ck = a ? Object.keys(SYSTEM_NAMES).map((k) => severity(a[k])).join() : "";
  if (chipsBox.dataset.key !== ck) {
    chipsBox.dataset.key = ck;
    chipsBox.replaceChildren();
    if (a) for (const k of Object.keys(SYSTEM_NAMES)) {
      const sev = severity(a[k]);
      const c = document.createElement("span");
      c.className = `pchip ${sev}`;
      c.textContent = k.toUpperCase() + (sev === "minor" || sev === "major" ? " ▲" : "");
      c.title = `${SYSTEM_NAMES[k]}: ${sev}`;
      chipsBox.appendChild(c);
    }
  }
  $("d-attn").textContent = !veh ? "Sit in a seat to see the ship's systems." : attn.length ? `Needs attention: ${attn.join(", ")}` : "All systems nominal";

  // Vitals
  body.read(f);
  if (isCards(gauges.style)) scan.paint();
  const v = f.actor?.vitals;
  const now = performance.now() / 1000;
  let worst = null;
  for (const [key, label] of VITALS) {
    const row = $("d-vitals").querySelector(`[data-key="${key}"]`);
    const mini = $("d-bm-tanks").querySelector(`[data-key="${key}"]`);
    const g = v?.[key];
    const p = g && g.max > 0 ? Math.max(0, Math.min(1, g.current / g.max)) : null;
    const cls = `d-vital ${p == null ? "" : p < 0.25 ? "bad" : p < 0.5 ? "warn" : "ok"}`;
    row.className = cls;
    mini.className = `${cls} mini`;
    for (const r of [row, mini]) {
      r.querySelector("b").textContent = p == null ? "—" : `${Math.round(p * 100)}`;
      r.gauge.p = p;
    }
    const est = p == null ? null : trends[key].add(p, now);
    row.querySelector("small").textContent = est?.state === "falling" ? `~${fmtMin(est.secondsToEmpty)} left` : est?.state === "rising" ? "recovering" : "";
    // The alert: the lowest vital under 35 %, or one that runs out within 30 minutes.
    if (p != null && (p < 0.35 || (est?.state === "falling" && est.secondsToEmpty < 1800))) {
      const score = Math.min(p, est?.state === "falling" ? est.secondsToEmpty / 5000 : 1);
      if (!worst || score < worst.score) worst = { score, text: `${label} low: ${Math.round(p * 100)}%${est?.state === "falling" ? `, about ${fmtMin(est.secondsToEmpty)} left` : ""}` };
    }
  }
  if ((v?.heart_rate ?? 0) > 150 && !worst) worst = { text: `Heart rate high: ${Math.round(v.heart_rate)} bpm` };
  for (const id of ["d-bm-alert", "d-v-alert"]) {
    $(id).hidden = !worst;
    $(id).textContent = worst ? `▲ ${worst.text}` : "";
  }
  // The gauges don't show the air around you, so what needs you there is said below them.
  const around = CARDS.filter((k) => body.cards[k].needs && !MAIN_CARDS.includes(k)).map((k) => body.cards[k].act);
  if (around.length) { $("d-v-alert").hidden = false; $("d-v-alert").textContent = `▲ ${[worst?.text, ...around].filter(Boolean).join(" · ")}`; }
  panelEls.biomon.classList.toggle("alerting", !!worst);
  // Animate only with real vitals from the game (heart rate or any gauge).
  const live = !!(v && (v.heart_rate || VITALS.some(([k]) => v[k]?.max > 0)));
  if (live) lastVitalsAt = Date.now();
  setVitalsIdle(!live);
  ecg.dead = isDead(v);
  ecg.bpm = ecg.dead ? 0 : v?.heart_rate ?? 0;
  mini?.set(ecg.bpm, ecg.dead);
  $("d-bm-bpm").textContent = ecg.dead ? "0" : ecg.bpm ? `${Math.round(ecg.bpm)}` : "—";
  document.documentElement.style.setProperty("--beat", v?.heart_rate ? `${(60 / Math.max(30, v.heart_rate)).toFixed(2)}s` : "1s");
  $("d-bpm").textContent = ecg.dead ? "0 bpm" : ecg.bpm ? `${Math.round(ecg.bpm)} bpm` : "—";
  $("d-bpm").className = ecg.dead || ecg.bpm > 140 ? "bad" : ecg.bpm > 110 ? "warn" : "";
  const t = v?.body_temperature?.current;
  $("d-temp").textContent = t != null ? `${t.toFixed(1)} °C` : "—";

  // Location
  $("d-here").textContent = hierarchy.length ? nameOf(hierarchy[hierarchy.length - 1]) : "Unknown";
  $("d-here-path").textContent = hierarchy.slice(0, -1).map(nameOf).join(" › ");
  const chips = $("d-here-chips");
  chips.replaceChildren();
  const chip = (text, cls = "") => { const c = document.createElement("span"); c.className = `chip ${cls}`; c.textContent = text; chips.appendChild(c); };
  if (st?.location?.armistice_zone) chip("Armistice zone", "safe");
  if (st?.location?.jurisdiction) chip(nameOf(st.location.jurisdiction));
  if (AIR[flight?.air?.split("-")[0]]) {
    const [cls, words] = AIR[flight.air.split("-")[0]], careful = flight.air.includes("-");
    chip([words, flight.temp != null && `${flight.temp}°C`, flight.air.includes("-rad") && "radiation"].filter(Boolean).join(" · "), cls === "bad" || careful ? "warn" : "safe");
  }
  if (st?.crime_stat) chip(`CrimeStat ${st.crime_stat}`, "warn");

  // Contract (details arrive once per revision; keep the last)
  const c = st?.tracked_contract;
  if (c?.details) contract = c.details;
  if (!c) contract = null;
  $("d-contract").textContent = contract?.title || "No tracked contract";
  autoContract(!!contract?.title);
  const cb = $("contract-btn");
  if (cb) {
    setIconText(cb, "contract", (contract?.title || "Contract").trim());
    cb.classList.toggle("has", !!contract?.title);
  }
  $("d-objective").textContent = contract?.current_objective?.text ?? "";
  const total = contract?.objectives_total ?? 0;
  $("d-obj-bar").style.width = total ? `${((contract.objectives_completed ?? 0) / total) * 100}%` : "0";
  $("d-obj-count").textContent = total ? `${contract.objectives_completed}/${total} objectives done` : "";
  const left = contract?.ends_at_unix_ms ? contract.ends_at_unix_ms - Date.now() : null;
  $("d-con-meta").textContent = [contract?.giver_name, left != null ? (left > 0 ? `${fmtEta(left / 1000)} left` : "time is up") : ""].filter(Boolean).join(" · ");
  // Kill objectives ("Eliminate 3/5 hostiles"): one target mark per enemy, crossed out when down.
  const km = /(kill|eliminat|defeat|destroy|neutrali[sz]|take down|hostile|enem|target|pirate|outlaw|bounty)/i.test(contract?.current_objective?.text ?? "") && (contract.current_objective.text.match(/(\d+)\s*\/\s*(\d+)/) ?? null);
  const kills = $("d-kills");
  const kkey = km ? `${km[1]}/${km[2]}` : "";
  if (kills.dataset.key !== kkey) {
    kills.dataset.key = kkey;
    kills.replaceChildren();
    if (km && +km[2] <= 40) {
      for (let i = 0; i < +km[2]; i++) {
        const k = document.createElement("i");
        k.className = i < +km[1] ? "down" : "";
        k.title = i < +km[1] ? "Down" : "Remaining";
        kills.appendChild(k);
      }
      const t = document.createElement("span");
      t.className = "sub";
      t.textContent = `${km[1]} of ${km[2]} down`;
      kills.appendChild(t);
    }
  }

  // Performance (needs the game's debug info)
  const dbg = f.game?.debug;
  const val = (id, text, cls = "") => { $(id).textContent = text; $(id).className = cls; };
  val("d-fps", dbg ? Math.round(dbg.fps) : "—", dbg?.fps < 30 ? "bad" : dbg?.fps < 50 ? "warn" : "");
  val("d-sfps", dbg?.server ? Math.round(dbg.server.fps) : "—", dbg?.server?.fps < 10 ? "bad" : dbg?.server?.fps < 20 ? "warn" : "");
  val("d-ping", dbg?.network ? `${Math.round(dbg.network.ping_ms)} ms` : "—", dbg?.network?.ping_ms > 150 ? "warn" : "");
  val("d-loss", dbg?.network ? `${(dbg.network.packet_loss_percent ?? 0).toFixed(1)}%` : "—", dbg?.network?.packet_loss_percent > 2 ? "warn" : "");
  $("d-perf-hint").textContent = dbg ? [flight?.lagText, dbg.shard_name && `Shard ${dbg.shard_name}`].filter(Boolean).join(" · ") : "Turn on debug info in the game console: server.game.telemetry.debug.displayinfo 1";
}

function onSay(m) {
  const li = document.createElement("li");
  const time = document.createElement("time");
  time.textContent = new Date(m.at ?? Date.now()).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  li.append(time, document.createTextNode(` ${m.text}`));
  li.className = m.kind ?? "";
  const log = $("d-log");
  log.prepend(li);
  while (log.children.length > 6) log.lastChild.remove();
}

const setupCommand = () => $("d-cmd-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const text = $("d-cmd").value.trim();
  if (!text) return;
  $("d-cmd").value = "";
  try {
    await api("/api/copilot/voice", { text }); // one typed phrase = at most one action (same as voice)
  } catch (err) {
    onSay({ text: err.message, kind: "alert" });
  }
});

async function pollSession() {
  try {
    const s = await api("/api/session");
    const box = $("d-session");
    box.replaceChildren();
    const add = (k, v) => { const dt = document.createElement("dt"); dt.textContent = k; const dd = document.createElement("dd"); dd.textContent = v; box.append(dt, dd); };
    if (!s) return add("Played", "—");
    const mins = Math.round((s.endedMs - s.startedMs) / 60000);
    add("Played", `${Math.floor(mins / 60)}h ${String(mins % 60).padStart(2, "0")}m`);
    add("Deaths", s.deaths ?? 0);
    add("Jumps", s.jumps?.length ?? 0);
    add("Quantum", km(s.quantumKm ?? 0));
    add("Flown", km(s.flightKm ?? 0));
    if (s.uecStart != null && s.uecEnd != null) add("aUEC", `${s.uecEnd - s.uecStart >= 0 ? "+" : ""}${(s.uecEnd - s.uecStart).toLocaleString()}`);
  } catch { /* offline */ }
}

// ------------------------------------------------------------------ pre-flight, G-force, air, lag

const AIR = { air: ["ok", "Air is breathable"], noair: ["bad", "No breathable air"] };
let flight = null;
/** An arc of the G gauge, from 0 to `to` (0-1) of the half circle. */
const arc = (from, to) => {
  const p = (x) => { const a = Math.PI * (1 - Math.min(1, Math.max(0, x))); return `${(100 + 84 * Math.cos(a)).toFixed(1)} ${(104 - 84 * Math.sin(a)).toFixed(1)}`; };
  return `M${p(from)}A84 84 0 0 1 ${p(to)}`;
};
function onFlight(v) {
  flight = v;
  const checks = v.checks ?? [], bad = checks.filter((c) => !c.ok);
  const state = !checks.length ? "Not in a ship" : bad.length ? `${bad.length} thing${bad.length === 1 ? "" : "s"} to check` : v.landed ? "Ready for takeoff" : "All good";
  $("d-pf-state").textContent = state;
  $("d-pf-state").className = `d-big ${bad.length ? "warn" : checks.length ? "ok" : ""}`;
  $("d-pf").replaceChildren(...[...bad, ...checks.filter((c) => c.ok)].map((c) => {
    const li = document.createElement("li");
    li.className = c.ok ? "ok" : "bad";
    li.innerHTML = "<i></i><span></span><b></b>";
    li.children[0].textContent = c.ok ? "✓" : "!";
    li.children[1].textContent = c.label;
    li.children[2].textContent = c.text;
    return li;
  }));
  // On the ship panel only while it can still be fixed on the ground.
  $("d-pre").hidden = !(v.landed && bad.length);
  $("d-pre").textContent = `Before takeoff: ${bad.map((c) => `${c.label.toLowerCase()} ${c.text.toLowerCase()}`).join(" · ")}`;
  const g = v.g == null ? null : Math.abs(v.g), top = Math.max(10, v.gWarn * 1.5), cls = ["", "warn", "bad"][v.gLevel ?? 0];
  $("d-g").textContent = g == null ? "" : `${v.g.toFixed(1)} G`;
  $("d-g").className = `pfd-g ${cls}`;
  $("d-gf").textContent = g == null ? "—" : v.g.toFixed(1);
  $("d-gf").className = cls;
  $("d-gf-t").setAttribute("d", arc(0, 1));
  $("d-gf-w").setAttribute("d", arc(v.gWarn / top, 1));
  $("d-gf-v").setAttribute("d", g ? arc(0, g / top) : "");
  $("d-gf-v").setAttribute("class", `gf-v ${cls}`);
  $("d-gf-s").textContent = g == null ? "No ship" : `${v.gLevel === 2 ? "You may black out, ease off" : v.gLevel ? "High" : "Fine"} · warns at ${v.gWarn} G held ${v.gHold} s${v.gMax ? ` · peak ${v.gMax.toFixed(1)}` : ""}`;
}

async function pollEarnings() {
  try {
    const v = await api("/api/shiplog/now"), b = v.blocks?.[0], dl = $("d-earn");
    const n = (x) => Math.round(x).toLocaleString();
    $("d-earn-rate").textContent = b && b.seconds >= 60 ? n((b.earned * 3600) / b.seconds) : "—";
    dl.replaceChildren();
    const add = (k, x) => { const dt = document.createElement("dt"), dd = document.createElement("dd"); dt.textContent = k; dd.textContent = x; dl.append(dt, dd); };
    add("Earned", b ? n(b.earned) : "—");
    add("Spent", b ? n(b.spent) : "—");
    const last = v.recent?.[0];
    $("d-earn-last").textContent = last ? `Last: ${last.amount > 0 ? "+" : "−"}${n(Math.abs(last.amount))}${last.contract ? ` · ${last.contract}` : ""} · ${new Date(last.atMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}` : "Nothing earned yet.";
  } catch { /* offline */ }
}

// Shield faces as small bars that empty and change colour.
function renderFaces(faces, names) {
  const box = $("d-faces");
  if (box.children.length !== faces.length) {
    box.replaceChildren();
    for (let i = 0; i < faces.length; i++) {
      const d = document.createElement("span");
      d.className = "d-face";
      d.innerHTML = "<em></em><i></i>";
      box.appendChild(d);
    }
  }
  faces.forEach((x, i) => {
    const d = box.children[i];
    const h = Math.max(0, Math.min(1, x));
    d.className = `d-face ${h > 0.6 ? "ok" : h > 0.3 ? "minor" : h > 0.01 ? "major" : "off"}`;
    d.querySelector("em").textContent = `${(names[i] ?? "")[0] ?? ""} ${Math.round(h * 100)}`;
    d.querySelector("i").style.width = `${h * 100}%`;
    if (d._last != null && h < d._last - 0.01) { d.classList.remove("hit"); void d.offsetWidth; d.classList.add("hit"); }
    d._last = h;
  });
}

// Heartbeat traces (Vitals and Pilot vitals): red, beating at the game's heart rate.
const ecg = { bpm: 0, dead: false };
let mini = null; // Performance Mode: a small line with one moving dot instead (Vitals has it in its cards)
let lastBeat = 0;
function beat() {
  const now = performance.now();
  if (now - lastBeat < 200) return; // both traces report the same beat
  lastBeat = now;
  for (const h of document.querySelectorAll(".d-heart .heart, .bm-heart")) {
    h.classList.remove("beat");
    void h.getBoundingClientRect();
    h.classList.add("beat");
  }
}

// ------------------------------------------------------------------ start

buildPanels();
$("grid").append(...Object.values(panelEls)); // in the page before anything looks them up
buildVitals();
$("vital-style").value = gauges.style;
$("vital-style").addEventListener("change", (e) => { gauges.setStyle(e.target.value); showScan(); });
showScan();
$("vital-motion").value = gauges.motion;
$("vital-motion").addEventListener("change", (e) => { gauges.setMotion(e.target.value); showScan(); });
// What the picked style costs right now, while the menu is open.
setInterval(() => {
  const el = $("vital-cost");
  if (!el.offsetParent) return;
  const { fps, ms } = gauges.cost;
  gauges.trim();
  el.textContent = isCards(gauges.style) && scan?.live ? "Very little: one small dot moves" : gauges.failed ? "3D isn't available on this PC, so Neon rings show" : fps < 2 ? "Drawn only when a value changes" : `${fps} pictures a second${ms == null ? "" : `, ${ms.toFixed(2)} ms of graphics-card time each`}`;
}, 1000);
setupCommand();
mountVoiceBar($("d-vbar"), { input: $("d-cmd") });
const aiMeter = mountAiMeter($("d-ai"), { compact: true });
fetch("/api/ai").then((r) => r.ok && r.json()).then((s) => s && aiMeter.set(s)).catch(() => {});
holo = new ShipView($("d-schem"), { compact: true });
setupModes();
board = new ControlBoard($("d-controls"), { onChange: (c) => { layout.controls = c; changed(); } });
setupDrag();
watchGrid();
try {
  profiles = await api("/api/layouts");
  if (profiles.active && profiles.profiles[profiles.active]) layout = normalise(profiles.profiles[profiles.active]);
} catch { /* defaults */ }
board.setLayout(layout.controls);
// 0.4.72: the console layout becomes the default. Older layouts switch to it once; Ctrl+Z goes back.
// 0.4.73: the 0.4.72 starting places changed a little (planet shares the trip's spot, taller
// location, taller portrait On foot). Sets still exactly at the 0.4.72 places move to the new ones.
const OLD_72 = {
  fly: { ship: [0, 0, 10, 52], trip: [0, 52, 10, 14], planet: [0, 66, 10, 22], controls: [10, 0, 8, 52], copilot: [10, 52, 8, 22], location: [18, 0, 6, 12], biomon: [18, 12, 6, 17], squad: [18, 29, 6, 12], more: [18, 41, 6, 33] },
  walk: { planet: [0, 0, 10, 40], vitals: [0, 40, 10, 34], location: [10, 0, 8, 12], contract: [10, 12, 8, 18], squad: [10, 30, 8, 14], copilot: [10, 44, 8, 30], session: [18, 0, 6, 18], more: [18, 18, 6, 33] },
  "walk-tall": { planet: [0, 0, 14, 40], vitals: [0, 40, 14, 34], location: [14, 0, 10, 12], session: [14, 12, 10, 16], squad: [14, 28, 10, 12], contract: [14, 40, 10, 16], copilot: [14, 56, 10, 18], more: [0, 74, 24, 24] },
};
/** Brings a loaded profile up to date. True when an old (before 0.4.72) layout switched to the
 *  console look; `committed` then holds the old one so Ctrl+Z goes back to it. */
function migrateLayout() {
  if (layout.v === 2) {
  const fix = (key, set) => {
    const old = OLD_72[key];
    if (!old || !set?.pos) return;
    const same = Object.entries(set.pos).every(([id, q]) => !old[id] || (q.x === old[id][0] && q.y === old[id][1] && q.w === old[id][2] && q.h === old[id][3]));
    if (same) for (const id of Object.keys(old)) if (set.pos[id]) set.pos[id] = { ...SET_DEFAULTS[key].pos[id] };
  };
  fix(layout.cur, layout);
  for (const [k, v] of Object.entries(layout.sets)) fix(k, v);
  layout.v = 3;
    scheduleSave();
  }
  if (!(layout.v >= 2)) {
    const old = JSON.stringify({ ...layout, v: 3 }); // undo keeps the old look without switching again
    layout = { ...structuredClone(DEFAULT), controls: layout.controls };
    return old;
  }
  return null;
}
const migrated = migrateLayout();
syncSet();
apply();
if (migrated) { committed = migrated; record(); scheduleSave(); $("saved-note").textContent = "New console layout (Ctrl+Z to go back to your old one)"; } else resetHistory();
renderProfiles();
const dashEs = connectTelemetry({ onFrame, onSay, onFlight, calm: true });
navPanel = mountNav($("d-nav"), { es: dashEs, globeWhen: localStorage.getItem("scdash.globeWhen") || "planet", controls: true, mapKey: "dash", onPick: (id) => fetch("/api/nav/target", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ id }) }) });
fitNav($("d-nav"));
squadPanel = mountSquad(dashEs);
// The waypoint guide of the Trip page, as a panel of its own (in More until you put it out).
wayPanel = mountNav($("d-way"), { es: dashEs, globe: false });
marksPanel = mountMarks($("d-marks"), { es: dashEs, nav: wayPanel.state });
const wayPost = async (action, body = {}) => {
  const v = await fetch(`/api/nav/${action}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).then((x) => x.json()).catch(() => ({ ok: false, message: "No answer from the app." }));
  await wayPanel.state.load();
  wayNote(v.ok === false ? v.message : "");
};
function wayNote(problem = "") {
  const s = wayPanel.state.get();
  if (!s) return;
  const has = s.bookmarks.some((b) => b.id === s.target);
  $("d-way-clear").hidden = !has;
  if (problem) { $("d-way-note").textContent = problem; wayNote.until = Date.now() + 8000; return; }
  if (Date.now() < (wayNote.until ?? 0)) return;
  const age = s.fix ? Math.max(0, Math.round((Date.now() - s.fix.at_ms) / 1000)) : null;
  const text = !has ? "No waypoint set. Pick a place in Exploration." : age == null ? "Type /showlocation in the game to start."
    : s.guidance?.frames_differ ? "Can't tell how far: you and the waypoint are not in the same place (planet, moon or space)."
      : `From your fix ${age < 60 ? `${age} s` : fmtMin(age)} ago.${s.aim ? " After every turn: fly straight for ten seconds, then /showlocation." : ""}`;
  if ($("d-way-note").textContent !== text) $("d-way-note").textContent = text;
}
$("d-way-fix").addEventListener("click", () => wayPost("fix"));
$("d-way-clear").addEventListener("click", () => wayPost("target", { id: null }));
setInterval(() => { if (!document.hidden) wayNote(); }, 1000);
// "Show on the Dashboard" on the Trip and Squad pages.
const wanted = { "#waypoint": "waypoint", "#squad": "squad" }[location.hash];
if (wanted) {
  history.replaceState(null, "", location.pathname + location.search);
  if (isOff(wanted) || layout.hidden.includes(wanted)) {
    layout.docked = layout.docked.filter((x) => x !== wanted);
    layout.hidden = layout.hidden.filter((x) => x !== wanted);
    delete layout.pos[wanted];
  }
  layout.collapsed = layout.collapsed.filter((x) => x !== wanted);
  localStorage.setItem("scdash.askedPanel", wanted);
  if (layout.autoSwap?.victim === wanted) layout.autoSwap = null;
  apply();
  // Tall enough for a call for support and the quick calls.
  if (wanted === "squad" && layout.pos.squad?.h < 30) { layout.pos.squad.h = 30; apply(); }
  record();
  scheduleSave();
  requestAnimationFrame(() => panelEls[wanted].scrollIntoView({ block: "center" }));
}
refreshActions();
setInterval(refreshActions, 10000);
pollSession();
if (perfOn) {
  const el = document.createElement("span");
  el.className = "bm-mini";
  $("d-bm-ecg").replaceWith(el);
  $("d-ecg").remove();
  mini = new MiniBeat(el, { framed: true });
} else {
  mountEcg($("d-ecg"), () => ecg.bpm, { onBeat: beat, dead: () => ecg.dead });
  mountEcg($("d-bm-ecg"), () => ecg.bpm, { speed: 40, grid: 12, onBeat: beat, dead: () => ecg.dead });
}
setInterval(pollSession, 10000);
pollEarnings();
setInterval(pollEarnings, 15000);
setInterval(() => { if (!document.hidden) squadPanel.load(); }, 10000);

// Game actions the Controls panel can press (each press sends one action; nothing is automatic).
async function refreshActions() {
  let note;
  try {
    const r = await api("/api/actions");
    board.setActions(r.actions ?? []);
    note = r.error ? "Connect to the game to use controls." : !(r.actions ?? []).length ? "Turn on Game Telemetry Actions in the game's options to use these buttons." : "Each press sends one action. ✎ to customise.";
  } catch {
    board.setActions([]);
    note = "Server not reachable.";
  }
  $("d-ctl-note").textContent = note;
}

// Background picked in the Gallery (dimmed and blurred so the panels stay readable).
let background = null; // {dim, autoDim, blur, name, peak}
async function applyBackground() {
  try {
    const bg = await api("/api/background/info");
    if (!bg?.name) return;
    const url = `/api/background?t=${Date.now()}`;
    background = { ...bg, peak: await measure(url).catch(() => 1) };
    document.body.style.setProperty("--bg-img", `url("${url}")`);
    document.body.style.setProperty("--bg-blur", `${bg.blur}px`);
    showBackgroundDim();
    document.body.classList.add("has-bg");
    // Changing it is for this PC: a tablet may only look.
    const c = await api("/api/client").catch(() => null);
    $("bg-dim-row").hidden = !!c?.tablet;
  } catch { /* none */ }
}
function showBackgroundDim() {
  const { bright, veil } = backgroundLook(background, background.peak);
  document.body.style.setProperty("--bg-bright", bright.toFixed(3));
  document.body.style.setProperty("--bg-veil", veil.toFixed(3));
  $("bg-dim").value = Math.round((1 - bright) * 100);
  $("bg-dim-auto").checked = background.autoDim;
}
let bgDimTimer = null;
function saveBackgroundDim(change) {
  Object.assign(background, change);
  showBackgroundDim();
  clearTimeout(bgDimTimer);
  bgDimTimer = setTimeout(() => {
    const { dim, autoDim } = background;
    fetch("/api/gallery/background", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ dim, autoDim }) }).catch(() => {});
  }, 250);
}
$("bg-dim").addEventListener("input", (e) => saveBackgroundDim({ dim: +e.target.value / 100, autoDim: false }));
$("bg-dim-auto").addEventListener("change", (e) => saveBackgroundDim({ autoDim: e.target.checked }));
applyBackground();

// Globe only while flying a ship to a waypoint (the player's choice, this PC only).
$("d-nav-when").checked = localStorage.getItem("scdash.globeWhen") === "waypoint";
$("d-nav-when").addEventListener("change", (e) => {
  const w = e.target.checked ? "waypoint" : "planet";
  localStorage.setItem("scdash.globeWhen", w);
  navPanel.setGlobeWhen(w);
});

// Buttons in the bar, always visible: each opens its panel over the view, or shows it where it sits on the Dashboard.
for (const id of ["contract", "marks"]) $(`${id}-btn`).addEventListener("click", (e) => {
  e.stopPropagation();
  if (flyId === id) { closeFly(); return; }
  if (isOff(id) || panelEls[id].hidden) { openFly(id); return; }
  const el = panelEls[id];
  el.classList.remove("collapsed");
  el.scrollIntoView({ block: "nearest", behavior: "smooth" });
  el.classList.add("pulse-find");
  setTimeout(() => el.classList.remove("pulse-find"), 1600);
});

// The one switch for positions. A tablet doesn't get it: it belongs to the PC that sends them.
const sp = $("share-positions");
const positions = async (share) => {
  const r = await fetch("/api/positions", share == null ? {} : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ share }) });
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error ?? "That didn't work.");
  return v;
};
const shareNote = (t) => { $("share-note").textContent = t ?? ""; $("share-note").hidden = !t; };
positions().then((v) => { sp.checked = v.share; $("set-privacy").hidden = false; }).catch(() => {});
sp.addEventListener("change", async () => {
  sp.disabled = true;
  try { const v = await positions(sp.checked); sp.checked = v.share; shareNote(v.note); } catch (e) { shareNote(e.message); await positions().then((v) => { sp.checked = v.share; }).catch(() => {}); }
  sp.disabled = false;
});

const ca = $("contract-auto");
ca.checked = localStorage.getItem("scdash.contractAuto") !== "off";
ca.addEventListener("change", () => { localStorage.setItem("scdash.contractAuto", ca.checked ? "on" : "off"); contractSeen.since = 0; });
