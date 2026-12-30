// Flat top-down engineering schematic (SVG, no rotation). The ship outlines are our own generic
// shapes: the SDK licence covers no game artwork, so real ship models can't be used.
import { weaponGlyph } from "../weapons.js";

const NS = "http://www.w3.org/2000/svg";
const CX = 400, CY = 300;

export function severity(state) {
  const v = String(state ?? "");
  if (v.includes("MAJOR")) return "major";
  if (v.includes("MINOR")) return "minor";
  if (v.endsWith("NOMINAL")) return "ok";
  if (v.endsWith("OFF")) return "off";
  return "unknown";
}

// Generic outlines, nose up, centred on (400, 300).
const SHAPES = {
  spaceship: {
    // Generic sci-fi gunship: one blended hull that sweeps back into two engine pods.
    hull: "M400,88 L420,118 L432,170 L438,232 L452,258 L488,282 L508,300 L516,324 L518,440 L510,472 L482,472 L474,452 L446,452 L440,472 L360,472 L354,452 L326,452 L318,472 L290,472 L282,440 L284,324 L292,300 L312,282 L348,258 L362,232 L368,170 L380,118 Z",
    details: [
      "M388,140 L412,140 L418,190 L382,190 Z", // canopy
      "M366,240 L434,240", "M362,330 L438,330", "M364,410 L436,410", "M400,200 L400,232",
      "M446,268 L446,446", "M354,268 L354,446", // hull-to-pod seams
      "M496,318 L496,444", "M304,318 L304,444", // pod spines
      "M470,296 L508,316", "M330,296 L292,316", // intakes
      "M508,300 L508,266", "M292,300 L292,266", // pod cannons
    ],
    engines: [[384, 462], [416, 462], [496, 462], [304, 462]],
    lights: [[400, 92], [518, 340], [282, 340]],
    gear: [[400, 210], [372, 392], [428, 392]],
    ramp: "M382,420 L418,420 L422,446 L378,446 Z",
    nodes: { radr: [400, 116], pwr: [400, 290], cool: [376, 362], shld: [424, 362], qdrv: [400, 400], thr: [416, 466], wpn: [508, 276] },
  },
  ground: {
    hull: "M346,150 Q346,120 376,120 L424,120 Q454,120 454,150 L458,440 Q458,474 424,474 L376,474 Q342,474 342,440 Z",
    details: ["M362,170 L438,170 L432,230 L368,230 Z", "M352,300 L448,300", "M356,400 L444,400"],
    wheels: [[330, 190], [470, 190], [330, 410], [470, 410]],
    engines: [[400, 476]],
    lights: [[370, 122], [430, 122]],
    gear: [],
    ramp: "M370,440 L430,440 L430,472 L370,472 Z",
    nodes: { radr: [400, 140], pwr: [400, 300], cool: [370, 350], shld: [430, 350], qdrv: [400, 420], thr: [400, 466], wpn: [400, 200] },
  },
  gravlev: {
    hull: "M400,110 C420,130 430,180 432,240 L436,380 C436,430 420,470 400,486 C380,470 364,430 364,380 L368,240 C370,180 380,130 400,110 Z",
    details: ["M388,170 C392,150 408,150 412,170 L410,220 L390,220 Z", "M400,240 L400,460", "M368,320 L432,320"],
    engines: [[400, 488]],
    lights: [[400, 114]],
    gear: [],
    ramp: null,
    nodes: { radr: [400, 140], pwr: [400, 300], cool: [384, 360], shld: [416, 360], qdrv: [400, 410], thr: [400, 472], wpn: [400, 200] },
  },
};

// Where weapon mounts go. The game doesn't say where each weapon sits, so guns go on these
// hardpoints in order, right side listed and mirrored on the left (an odd one goes under the
// nose). Each spot puts the gun right against the hull edge, so it sits on the ship.
const MOUNTS = {
  spaceship: {
    nose: { at: [400, 134] },
    guns: [
      { at: [500, 266] }, // on the front of the engine pods
      { at: [462, 244] }, // shoulders
      { at: [531, 358] }, // pod sides
      { at: [446, 172] }, // nose cheeks
      { at: [531, 428] }, // pod sides, rear
    ],
    ordnance: [{ at: [474, 362] }, { at: [474, 412] }, { at: [426, 372] }],
    turrets: [[400, 300], [400, 394], [400, 214], [470, 380]],
  },
  ground: {
    nose: { at: [400, 140] },
    guns: [{ at: [471, 180] }, { at: [471, 260] }, { at: [471, 340] }, { at: [471, 420] }],
    ordnance: [{ at: [428, 330] }, { at: [428, 390] }],
    turrets: [[400, 300], [400, 390], [400, 210]],
  },
  gravlev: {
    nose: { at: [400, 138] },
    guns: [{ at: [447, 250] }, { at: [449, 330] }, { at: [447, 410] }],
    ordnance: [{ at: [418, 330] }, { at: [418, 390] }],
    turrets: [[400, 300], [400, 400]],
  },
};

// Callout labels sit in fixed columns so they never overlap.
const CALLOUTS = [
  { key: "radr", label: "RADAR", side: -1, y: 110 },
  { key: "pwr", label: "POWER", side: -1, y: 220 },
  { key: "cool", label: "COOLING", side: -1, y: 380 },
  { key: "thr", label: "THRUSTERS", side: -1, y: 470 },
  { key: "shld", label: "SHIELDS", side: 1, y: 250 },
  { key: "wpn", label: "WEAPONS", side: 1, y: 140 },
  { key: "qdrv", label: "QUANTUM", side: 1, y: 470 },
];
const FACE_NAMES = { 1: ["BUBBLE"], 2: ["FRONT", "BACK"], 4: ["FRONT", "BACK", "LEFT", "RIGHT"] };
// Arc spans in degrees (0 = up/nose, clockwise) per face layout.
const FACE_ARCS = { 1: [[0, 360]], 2: [[-88, 88], [92, 268]], 4: [[-43, 43], [137, 223], [227, 313], [47, 133]] };
const RX = 250, RY = 236;

function el(name, attrs = {}, parent) {
  const e = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  parent?.appendChild(e);
  return e;
}

function arcPath(a0, a1) {
  const pts = [];
  for (let a = a0; a <= a1 + 0.01; a += 3) {
    const r = (a * Math.PI) / 180;
    pts.push(`${(CX + RX * Math.sin(r)).toFixed(1)},${(CY - RY * Math.cos(r)).toFixed(1)}`);
  }
  return `M${pts.join(" L")}`;
}

const level = (h) => (h > 0.6 ? "ok" : h > 0.3 ? "minor" : h > 0.01 ? "major" : "off");

export class Schematic {
  /** compact: just the ship and its shield ring, cropped close (the Dashboard's Ship panel;
   *  system states have their own panel there), so the ship is drawn as big as possible. */
  constructor(container, { compact = false } = {}) {
    this.svg = el("svg", { viewBox: compact ? "132 46 536 516" : "0 0 800 600", class: compact ? "schem compact" : "schem", role: "img", "aria-label": "Ship schematic", preserveAspectRatio: "xMidYMid meet" });
    container.appendChild(this.svg);
    // Hover a hardpoint: details from the telemetry in a small card.
    container.classList.add("schem-host");
    this.tip = document.createElement("div");
    this.tip.className = "hp-tip";
    this.tip.hidden = true;
    container.appendChild(this.tip);
    this.svg.addEventListener("pointermove", (e) => this.hover(e));
    this.svg.addEventListener("pointerleave", () => { this.tip.hidden = true; });
    this.shape = null;
    this.faces = null;
  }

  build(kind, faceCount) {
    this.shape = kind;
    this.faces = faceCount;
    const s = SHAPES[kind] ?? SHAPES.spaceship;
    const svg = this.svg;
    svg.replaceChildren();
    const defs = el("defs", {}, svg);
    const grid = el("pattern", { id: "schem-grid", width: 24, height: 24, patternUnits: "userSpaceOnUse" }, defs);
    el("path", { d: "M24,0 L0,0 0,24", class: "grid-line" }, grid);
    const glow = el("filter", { id: "schem-glow", x: "-20%", y: "-20%", width: "140%", height: "140%" }, defs);
    el("feGaussianBlur", { stdDeviation: 3, result: "b" }, glow);
    const merge = el("feMerge", {}, glow);
    el("feMergeNode", { in: "b" }, merge);
    el("feMergeNode", { in: "SourceGraphic" }, merge);
    const hullFill = el("linearGradient", { id: "schem-hull", x1: 0, y1: 0, x2: 0, y2: 1 }, defs);
    el("stop", { offset: 0, "stop-color": "currentColor", "stop-opacity": 0.22 }, hullFill);
    el("stop", { offset: 1, "stop-color": "currentColor", "stop-opacity": 0.06 }, hullFill);

    const scanGrad = el("linearGradient", { id: "schem-scan", x1: 0, y1: 0, x2: 0, y2: 1 }, defs);
    el("stop", { offset: 0, style: "stop-color:rgb(var(--k3fe0ff, 63, 224, 255))", "stop-opacity": 0 }, scanGrad);
    el("stop", { offset: 0.85, style: "stop-color:rgb(var(--k3fe0ff, 63, 224, 255))", "stop-opacity": 0.1 }, scanGrad);
    el("stop", { offset: 1, style: "stop-color:rgb(var(--k9ff2ff, 159, 242, 255))", "stop-opacity": 0.55 }, scanGrad);

    el("rect", { x: 0, y: 0, width: 800, height: 600, fill: "url(#schem-grid)" }, svg);
    el("ellipse", { cx: CX, cy: CY, rx: RX + 14, ry: RY + 14, class: "range" }, svg);
    el("line", { x1: CX, y1: 30, x2: CX, y2: 570, class: "axis" }, svg);
    el("line", { x1: 130, y1: CY, x2: 670, y2: CY, class: "axis" }, svg);
    el("text", { x: CX, y: 24, class: "axis-label", "text-anchor": "middle" }, svg).textContent = "FWD";

    // Shield faces
    this.shieldBase = el("ellipse", { cx: CX, cy: CY, rx: RX, ry: RY, class: "shield-base" }, svg);
    this.faceEls = [];
    if (faceCount) {
      (FACE_ARCS[faceCount] ?? FACE_ARCS[1]).forEach(([a0, a1], i) => {
        const path = el("path", { d: arcPath(a0, a1), class: "shield-arc", filter: "url(#schem-glow)" }, svg);
        // Energy running along the face; it speeds up and fades as the face weakens.
        const flow = el("path", { d: arcPath(a0, a1), class: "shield-flow" }, svg);
        const mid = ((a0 + a1) / 2) * (Math.PI / 180);
        const lx = CX + (RX + 26) * Math.sin(mid), ly = CY - (RY + 22) * Math.cos(mid);
        const label = el("text", { x: lx.toFixed(0), y: (ly + 4).toFixed(0), class: "shield-label", "text-anchor": Math.abs(Math.sin(mid)) < 0.3 ? "middle" : Math.sin(mid) > 0 ? "start" : "end" }, svg);
        this.faceEls.push({ path, flow, label, name: (FACE_NAMES[faceCount] ?? FACE_NAMES[1])[i] ?? "", last: null });
      });
    }

    // Hull
    this.hullG = el("g", { class: "hull" }, svg);
    for (const w of s.wheels ?? []) el("rect", { x: w[0] - 14, y: w[1] - 30, width: 28, height: 60, rx: 8, class: "wheel" }, this.hullG);
    el("path", { d: s.hull, class: "hull-shape", fill: "url(#schem-hull)", filter: "url(#schem-glow)" }, this.hullG);
    for (const d of s.details) el("path", { d, class: "hull-detail" }, this.hullG);
    this.engines = s.engines.map(([x, y], i) => {
      const g = el("g", { class: "engine", style: `--d:${(i * 0.13).toFixed(2)}s` }, svg);
      const top = y + 8; // just behind the hull's rear edge
      el("path", { class: "flame-outer", d: `M${x - 10},${top} Q${x - 11},${top + 18} ${x},${top + 44} Q${x + 11},${top + 18} ${x + 10},${top} Z`, style: `transform-origin:${x}px ${top}px` }, g);
      el("path", { class: "flame-core", d: `M${x - 5},${top} Q${x - 6},${top + 10} ${x},${top + 24} Q${x + 6},${top + 10} ${x + 5},${top} Z`, style: `transform-origin:${x}px ${top}px` }, g);
      el("rect", { class: "nozzle", x: x - 11, y: top - 6, width: 22, height: 7, rx: 2 }, g);
      return g;
    });
    this.ramp = s.ramp ? el("path", { d: s.ramp, class: "ramp" }, svg) : null;
    this.gear = s.gear.map(([x, y]) => el("circle", { cx: x, cy: y, r: 6, class: "gear" }, svg));
    this.lights = s.lights.map(([x, y]) => el("circle", { cx: x, cy: y, r: 5, class: "navlight" }, svg));
    this.mountG = el("g", { class: "mounts" }, svg);
    this.mountKey = null;

    // Subsystem nodes and callouts
    this.callouts = CALLOUTS.map((c) => {
      const [nx, ny] = s.nodes[c.key];
      const lx = c.side < 0 ? 40 : 760;
      const ex = c.side < 0 ? 150 : 650;
      const g = el("g", { class: "callout" }, svg);
      el("polyline", { points: `${nx},${ny} ${ex},${c.y} ${c.side < 0 ? lx + 92 : lx - 92},${c.y}`, class: "leader" }, g);
      el("circle", { cx: nx, cy: ny, r: 7, class: "node" }, g);
      const t = el("text", { x: c.side < 0 ? lx : lx, y: c.y - 8, class: "c-label", "text-anchor": c.side < 0 ? "start" : "end" }, g);
      t.textContent = c.label;
      const st = el("text", { x: lx, y: c.y + 14, class: "c-state", "text-anchor": c.side < 0 ? "start" : "end" }, g);
      return { ...c, g, st };
    });

    // Scanning sweep: a band that runs down over the ship (decoration only).
    el("rect", { x: 140, y: -60, width: 520, height: 60, class: "scan" }, svg);

    this.noShip = el("text", { x: CX, y: 560, class: "no-ship", "text-anchor": "middle" }, svg);
    this.alert = el("text", { x: CX, y: 590, class: "alert-text", "text-anchor": "middle" }, svg);
  }

  /** One mount per weapon the game reports, joined to the hull, coloured by its type.
   *  turretSeat: the player sits in a turret, so the weapons reported are that turret's guns. */
  drawMounts(weapons, turretSeat = false) {
    const key = JSON.stringify([this.shape, turretSeat, weapons.map((w) => w.name)]);
    if (key !== this.mountKey) {
      this.mountKey = key;
      this.mountG.replaceChildren();
      this.mountEls = [];
      const slots = MOUNTS[this.shape] ?? MOUNTS.spaceship;
      const items = weapons.map((w, idx) => ({ w, idx, g: weaponGlyph(w.name) }));
      const isTurret = (x) => x.g.kind === "turret" || (turretSeat && x.g.family !== "ordnance");
      const turrets = items.filter(isTurret);
      const guns = items.filter((x) => !isTurret(x) && x.g.family !== "ordnance");
      const ord = items.filter((x) => !isTurret(x) && x.g.family === "ordnance");
      const mirror = (sl, lap, side) => {
        // Past the last hardpoint, further guns sit just outside the first ones.
        const dx = sl.at[0] - 400 + lap * 28, y = sl.at[1];
        return { at: [400 + side * dx, y] };
      };
      const place = (list, spots, nose) => {
        const out = [];
        let i = 0;
        if (list.length % 2 === 1 && nose) out.push([list[i++], nose]);
        for (let k = 0; i < list.length; k++) {
          // Past the last hardpoint, further mounts go a little further out.
          const sl = spots[k % spots.length], lap = Math.floor(k / spots.length);
          out.push([list[i++], mirror(sl, lap, 1)]);
          if (i < list.length) out.push([list[i++], mirror(sl, lap, -1)]);
        }
        return out;
      };
      const drawGun = (it, spot, sc) => {
        const [x, y] = spot.at;
        // Glyphs point right; turn them to point forward (up) and centre them on the spot.
        const g = el("g", { class: `mount ${it.g.cls}`, transform: `translate(${x} ${y}) rotate(-90) scale(${sc}) translate(-30 -12)` }, this.mountG);
        // A dark outline underneath keeps the mount readable on top of the hull.
        g.innerHTML = `<g class="under">${it.g.markup}</g>${it.g.markup}`;
        g.dataset.idx = String(it.idx);
        this.mountEls[it.idx] = g;
      };
      for (const [it, spot] of place(guns, slots.guns, slots.nose)) drawGun(it, spot, 1.1);
      for (const [it, spot] of place(ord, slots.ordnance, null)) drawGun(it, spot, 0.95);
      // Turrets: a dome seen from above with one barrel per gun (up to 4 drawn).
      const domes = [];
      if (turretSeat) { if (turrets.length) domes.push(turrets); }
      else {
        const byName = new Map();
        for (const t of turrets) { if (!byName.has(t.w.name)) byName.set(t.w.name, []); byName.get(t.w.name).push(t); }
        domes.push(...byName.values());
      }
      domes.forEach((list, n) => {
        const [x, y] = slots.turrets[n % slots.turrets.length];
        const tx = n >= slots.turrets.length ? 800 - x : x;
        const g = el("g", { class: `mount turret ${list[0].g.cls}`, transform: `translate(${tx} ${y})` }, this.mountG);
        const nb = Math.min(4, list.length), gap = 10;
        for (let b = 0; b < nb; b++) {
          const bx = (b - (nb - 1) / 2) * gap;
          el("rect", { x: bx - 3, y: -50, width: 6, height: 38, rx: 1, class: "b barrel" }, g);
        }
        el("circle", { r: 23, class: "ring" }, g);
        el("circle", { r: 18, class: "b" }, g);
        el("circle", { r: 6, class: "d" }, g);
        if (list.length > 4) el("text", { x: 22, y: 5, class: "turret-n" }, g).textContent = `×${list.length}`;
        g.dataset.idx = list.map((t) => t.idx).join(",");
        g.dataset.turret = turretSeat ? "seat" : "named";
        for (const t of list) this.mountEls[t.idx] = g;
      });
    }
    weapons.forEach((w, i) => {
      const g = this.mountEls[i];
      if (!g) return;
      g.dataset.state = !w.is_powered ? "off" : w.ready_to_fire ? "ready" : "notready";
      g.classList.toggle("out", w.contained_in_preset === false);
    });
  }

  /** Shows what the telemetry says about the hardpoint under the pointer. */
  hover(e) {
    const g = e.target.closest?.(".mount");
    if (!g || !this.weaponsNow) { this.tip.hidden = true; return; }
    const ws = this.weaponsNow;
    const idx = g.dataset.idx.split(",").map(Number).filter((i) => ws[i]);
    if (!idx.length) { this.tip.hidden = true; return; }
    const set = this.weaponSet ?? {};
    const yes = (b) => (b ? "Yes" : "No");
    const rows = [];
    const first = ws[idx[0]];
    const c = weaponGlyph(first.name);
    const KIND = { turret: "Turret", cannon: "Cannon", repeater: "Repeater", gatling: "Gatling", scattergun: "Scattergun", massdriver: "Mass driver", missile: "Missiles", torpedo: "Torpedo", tool: "Tool", gun: "Gun" };
    const title = g.dataset.turret === "seat" ? "Your turret" : first.name;
    rows.push(["Type", `${KIND[c.kind] ?? "Gun"}${c.damage ? ` · ${c.damage[0].toUpperCase()}${c.damage.slice(1)}` : ""} (guessed)`]);
    if (idx.length > 1) {
      for (const i of idx) rows.push([ws[i].name, !ws[i].is_powered ? "Off" : ws[i].ready_to_fire ? "Ready" : "Not ready"]);
    } else {
      rows.push(["Power", first.is_powered ? "On" : "Off"]);
      rows.push(["Ready to fire", yes(first.ready_to_fire)]);
    }
    rows.push([`In active group${set.preset_name ? ` (${set.preset_name})` : ""}`, yes(idx.some((i) => ws[i].contained_in_preset !== false))]);
    const same = ws.filter((w) => w.name === first.name);
    if (same.length > 1 && idx.length === 1) rows.push(["Same weapon on the ship", `${same.length} (${same.filter((w) => w.is_powered && w.ready_to_fire).length} ready)`]);
    if (this.weaponsPower != null) rows.push(["Ship weapons power", this.weaponsPower ? "On" : "Off"]);
    if (this.wpnState) rows.push(["Weapons system", this.wpnState]);
    const st = set.settings;
    if (st) {
      rows.push(["Gimbals", st.gimbals_locked ? "Locked forward" : "Free"]);
      rows.push(["Staggered fire", st.staggered_fire ? "On" : "Off"]);
    }
    this.tip.replaceChildren();
    const h = document.createElement("b");
    h.textContent = title;
    this.tip.appendChild(h);
    const dl = document.createElement("dl");
    for (const [k, v] of rows) {
      const dt = document.createElement("dt"); dt.textContent = k;
      const dd = document.createElement("dd"); dd.textContent = v;
      dl.append(dt, dd);
    }
    this.tip.appendChild(dl);
    this.tip.hidden = false;
    const host = this.tip.parentElement.getBoundingClientRect();
    let x = e.clientX - host.left + 16, y = e.clientY - host.top + 16;
    const tw = this.tip.offsetWidth, th = this.tip.offsetHeight;
    if (x + tw > host.width) x = e.clientX - host.left - tw - 16;
    if (y + th > host.height) y = Math.max(0, e.clientY - host.top - th - 16);
    this.tip.style.left = `${Math.max(0, x)}px`;
    this.tip.style.top = `${y}px`;
  }

  /** Restarts a one-off CSS animation (a hit flash) on an element. */
  flash(node, cls) {
    node.classList.remove(cls);
    void node.getBoundingClientRect();
    node.classList.add(cls);
    clearTimeout(node._flashT);
    node._flashT = setTimeout(() => node.classList.remove(cls), 700);
  }

  update(s) {
    const kind = s.type === "VEHICLE_TYPE_GROUND" ? "ground" : s.type === "VEHICLE_TYPE_GRAVLEV" ? "gravlev" : "spaceship";
    const faceCount = s.shields ? Math.max(1, s.shields.faces?.length || 1) : 0;
    if (kind !== this.shape || faceCount !== this.faces) this.build(kind, faceCount);
    this.svg.classList.toggle("empty", !s.hasShip);
    this.noShip.textContent = s.hasShip ? "" : "NO SHIP · SIT IN A PILOT SEAT";

    const hull = s.hull ?? 1;
    this.hullG.dataset.level = !s.hasShip ? "off" : hull > 0.75 ? "ok" : hull > 0.4 ? "minor" : "major";
    // Hull colour follows its health: cyan when whole, through amber, to red. (The telemetry has
    // one hull value for the whole ship, not per section.)
    if (s.hasShip) {
      const hue = hull >= 0.75 ? 190 : hull >= 0.4 ? 40 + ((hull - 0.4) / 0.35) * 150 : Math.max(0, hull / 0.4) * 40;
      this.hullG.style.color = hull >= 0.75 ? "var(--hull-ok, hsl(190 95% 62%))" : `hsl(${hue.toFixed(0)} 95% 62%)`; // whole = the theme's colour
      if (this.lastHull != null && hull < this.lastHull - 0.005) this.flash(this.hullG, "hit");
    } else {
      this.hullG.style.color = "";
    }
    this.lastHull = s.hasShip ? hull : null;

    const faces = s.shields?.faces?.length ? s.shields.faces : s.shields ? [s.shields.level ?? 0] : [];
    this.faceEls.forEach((f, i) => {
      const h = Math.max(0, Math.min(1, faces[i] ?? 0));
      f.path.dataset.level = level(h);
      f.path.style.strokeOpacity = (0.25 + 0.75 * h).toFixed(2);
      f.label.dataset.level = level(h);
      f.label.textContent = `${f.name} ${Math.round(h * 100)}%`;
      f.flow.dataset.level = level(h);
      f.flow.style.opacity = (0.2 + 0.8 * h).toFixed(2);
      f.flow.style.animationDuration = `${(1.2 + 2.8 * h).toFixed(1)}s`;
      if (f.last != null && h < f.last - 0.01) this.flash(f.path, "hit");
      f.last = h;
    });

    const thr = severity(s.annun?.thr);
    for (const e of this.engines) e.dataset.level = s.hasShip ? thr : "off";
    if (this.ramp) this.ramp.classList.toggle("open", !!s.doorsOpen);
    for (const g of this.gear) g.classList.toggle("down", !!s.gearDown);
    for (const l of this.lights) l.classList.toggle("on", !!s.lights);
    this.weaponsNow = s.hasShip ? s.weapons ?? [] : [];
    this.weaponSet = s.weaponSet ?? null;
    this.weaponsPower = s.weaponsPower ?? null;
    this.wpnState = s.hasShip && s.annun?.wpn ? { ok: "Nominal", minor: "Minor fault", major: "Major fault", off: "Off", unknown: null }[severity(s.annun.wpn)] : null;
    this.drawMounts(this.weaponsNow, !!s.turretSeat);

    for (const c of this.callouts) {
      const state = s.annun?.[c.key];
      const sev = s.hasShip ? severity(state) : "unknown";
      c.g.dataset.level = sev;
      c.g.classList.toggle("flash", String(state ?? "").endsWith("FLASHING"));
      c.st.textContent = { ok: "NOMINAL", minor: "MINOR FAULT", major: "MAJOR FAULT", off: "OFF", unknown: "—" }[sev];
    }

    const alerts = ["hit", "misl", "prox"].filter((k) => ["minor", "major"].includes(severity(s.annun?.[k])));
    this.alert.textContent = alerts.map((k) => ({ hit: "TAKING HITS", misl: "MISSILE INBOUND", prox: "PROXIMITY" })[k]).join("  ·  ");
  }
}
