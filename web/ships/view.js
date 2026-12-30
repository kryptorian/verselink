// The ship view on the Engineering page: our own flat design for the ship's group, from above, the
// side and below, moving with the telemetry (gear, doors, landed, engines, shields, weapons, hull).
// The Dashboard's Ship panel uses it too ({ compact: true }): only the picture from above, with the
// side view under it while landed.
import { FLAT, PARTS } from "./flat.js";
import { drawShip } from "./render.js";
import { ships, findShip, fallbackGroup } from "./match.js";
import { FITS } from "./loadouts.js";
import { readFit, fitItems, liveItems, place, countText } from "./mounts.js";

const VIEWS = [["top", "Top"], ["side", "Side"], ["bottom", "Bottom"]];
const make = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
const still = () => document.documentElement.classList.contains("hud-off");
const bad = (s) => /MINOR|MAJOR/.test(String(s ?? ""));

const PLACE = { top: "top", bottom: "bottom", left: "left side", right: "right side", side: "side", tail: "rear", nose: "nose", chin: "under the nose" };
/** "Your turret: top, 4 guns, 3 ready." */
export function turretText(t, weapons = []) {
  const list = t.ref.map((i) => weapons[i]).filter(Boolean), n = `${t.n} gun${t.n === 1 ? "" : "s"}`;
  const ready = list.filter((w) => w.is_powered && w.ready_to_fire).length;
  const guns = t.counted === "game" ? `${n}, ${ready === t.n ? "all ready" : `${ready} ready`}` : t.counted === "fit" ? `${n} (standard fit)` : "the game doesn't list its guns";
  return `Your turret: ${t.counted === "" && !t.sure ? "" : `${PLACE[t.area] ?? t.area}${t.sure ? "" : " (a guess)"}, `}${guns}.`;
}

export class ShipView {
  constructor(box, { compact = false } = {}) {
    this.compact = compact;
    this.list = VIEWS.filter(([id]) => !compact || id !== "bottom");
    this.pick = ""; this.live = null; this.f = null; this.main = "top"; this.timers = [];
    this.demo = { landed: false, gear: false, doors: false };
    this.select = make("select", { className: "sv-pick", title: "Which ship to show" }, make("option", { value: "", textContent: "The ship I'm in" }));
    for (const [id, s] of Object.entries(FLAT)) {
      const list = ships.filter((x) => x.group === id);
      const g = make("optgroup", { label: s.n });
      g.append(...list.map((x) => make("option", { value: x.name, textContent: x.name + (x.concept ? " (not in game yet)" : "") })));
      if (list.length) this.select.append(g);
    }
    this.info = make("div", { className: "sv-info" });
    this.views = make("div", { className: "sv-row" }, ...this.list.map(([id, text]) => make("button", { type: "button", className: "btn small", textContent: text, onclick: () => this.turn(id) })));
    this.stage = make("div", { className: `sv-stage${compact ? " compact" : ""}` });
    this.empty = make("p", { className: "sv-empty", textContent: compact ? "You're not in a ship." : "You're not in a ship. Pick one from the list to look at it." });
    this.figs = Object.fromEntries(this.list.map(([id, text]) => {
      if (compact) return [id, make("div", { className: `sv-fig v-${id}` }, make("span", { className: "sv-art" }))];
      const b = make("button", { type: "button", className: `sv-fig v-${id}`, title: `${text} view` }, make("span", { className: "sv-art" }), make("small", { textContent: text }));
      b.onclick = () => this.turn(id);
      return [id, b];
    }));
    this.stage.append(...Object.values(this.figs));
    this.status = make("div", { className: "sv-status" });
    this.wpn = make("div", { className: "sv-wpn" });
    const btn = (text, fn) => make("button", { type: "button", className: "btn small", textContent: text, onclick: fn });
    this.bLand = btn("Land", () => this.land()); this.bGear = btn("Gear", () => { this.demo.gear = !this.demo.gear; this.paint(); }); this.bDoor = btn("Doors", () => { this.demo.doors = !this.demo.doors; this.paint(); });
    this.tryRow = make("div", { className: "sv-row sv-try" }, this.bLand, this.bGear, this.bDoor);
    this.note = make("p", { className: "note", textContent: "Our own design for this group of ships, not the real ship's shape. Weapons are placed on the same area as on the real ship. Hull colour shows overall hull health and the doors are one state for the whole ship: the game doesn't report damage per part or single doors." });
    if (compact) box.append(this.empty, this.stage);
    else box.append(make("div", { className: "sv-top" }, this.select, this.info), make("div", { className: "sv-ctl" }, this.views, this.status, this.tryRow), this.empty, this.stage, this.wpn, this.note);
    this.select.onchange = () => { this.pick = this.select.value; this.stop(); this.demo = { landed: false, gear: false, doors: false }; this.refresh(); };
    this.refresh();
  }

  stop() { this.timers.forEach(clearTimeout); this.timers = []; }

  // For ships picked from the list: gear first, then touch down; lift off, then gear up.
  land() {
    this.stop();
    const d = this.demo, later = (ms, fn) => this.timers.push(setTimeout(() => { fn(); this.paint(); }, still() ? 0 : ms)), legs = PARTS[this.group]?.g.length;
    if (d.landed) { d.landed = false; d.doors = false; later(2000, () => { d.gear = false; }); }
    else if (legs && !d.gear) { d.gear = true; later(2600, () => { d.landed = true; }); }
    else d.landed = true;
    this.paint();
  }

  turn(id) {
    if (id === this.main) return;
    const go = () => { this.main = id; this.arrange(); };
    if (still()) return go();
    this.stage.classList.add("turning");
    setTimeout(() => { go(); this.stage.classList.remove("turning"); }, 170);
  }

  arrange() {
    for (const [id, b] of Object.entries(this.figs)) b.classList.toggle("main", id === this.main);
    this.list.forEach(([id], i) => this.views.children[i].classList.toggle("on", id === this.main));
  }

  /** One telemetry frame: the vehicle's state, the weapons the seat controls, and the seat. */
  update({ vehicle, weapons, turretSeat, seatName, manned }) {
    this.f = vehicle ? { v: vehicle, weapons: weapons ?? [], turretSeat: !!turretSeat, seatName: seatName ?? "", manned: manned !== false } : null;
    const key = vehicle ? `${vehicle.name}|${vehicle.class_name}|${vehicle.type}` : "";
    if (key !== this.liveKey) { this.liveKey = key; this.live = key ? { name: vehicle.name || vehicle.class_name || "Unknown ship", ship: findShip(vehicle.name, vehicle.class_name), type: vehicle.type } : null; }
    if (!this.pick) this.refresh();
  }

  // Works out the ship and its weapons, and draws again only when one of them changed.
  refresh() {
    const ship = this.pick ? ships.find((s) => s.name === this.pick) : this.live?.ship;
    const group = ship?.group ?? (!this.pick && this.live ? fallbackGroup(this.live.type) : null);
    this.group = group;
    this.stage.hidden = this.views.hidden = this.status.hidden = this.wpn.hidden = !group;
    this.empty.hidden = !!group;
    if (!group) { this.key = ""; this.info.textContent = ""; this.tryRow.hidden = true; this.arrange(); return; }
    const text = ship ? FITS[ship.name] : undefined, f = this.pick ? null : this.f;
    const key = JSON.stringify([group, ship?.name, this.pick, this.live?.name, f && [f.turretSeat, f.seatName, f.manned, f.weapons.map((w) => w.name)]]);
    if (key !== this.key) {
      this.key = key;
      const name = this.pick || !this.live ? ship.name : this.live.name;
      this.info.replaceChildren(make("b", { textContent: FLAT[group].n }), ship ? `${name}: ${ship.size[0]} m long, ${ship.size[1]} m wide, ${ship.size[2]} m high` : `${name}: size not known yet`);
      const fit = readFit(text), items = f ? liveItems(f.weapons, fit, f) : fitItems(fit);
      this.marks = place(group, items);
      this.turret = items.find((i) => i.you) ?? null;
      this.wpn.textContent = this.weaponText(items, text, f);
      for (const [id, b] of Object.entries(this.figs)) b.firstChild.innerHTML = drawShip(group, id, { ring: id !== "side" && PARTS[group].g.length > 0, marks: this.marks, tight: this.compact });
      this.svgs = Object.values(this.figs).map((b) => b.querySelector("svg"));
      this.arrange();
      // The first look is the finished state; only later changes move.
      this.stage.classList.add("nomove"); this.paint(); void this.stage.offsetWidth; this.stage.classList.remove("nomove");
      return;
    }
    this.paint();
  }

  weaponText(items, text, f) {
    if (!f) return text === undefined ? "We don't know this ship's standard weapons yet, so none are drawn." : text === "" ? "Standard fit: no weapons." : `Standard fit: ${countText(items)}.`;
    const you = items.find((i) => i.you);
    if (you) return turretText(you, f.weapons) + (items.length > 1 ? ` Dimmed: ${countText(items.filter((i) => !i.you))} from the ship's standard fit.` : "");
    const mine = items.filter((i) => i.ref), other = items.filter((i) => !i.ref);
    return `${mine.length ? `Your seat controls ${countText(mine)}.` : "Your seat controls no weapons."}${other.length ? ` Dimmed: ${countText(other)} from the standard fit, which the game doesn't list for your seat.` : ""}`;
  }

  paint() {
    if (!this.group) return;
    const p = PARTS[this.group], v = this.pick ? null : this.f?.v, d = this.demo;
    const gearRaw = String(v?.flight?.state?.gear ?? "").replace("VEHICLE_COMPONENT_DEPLOYMENT_STATE_", "");
    // In a turret the game may not send the ship itself: only its name is known then.
    const s = v?.standIn ? { landed: false, gear: false, doors: false, engines: false, wpn: true, shld: false, thr: false, health: null, faces: null } : v ? {
      landed: !!v.flight?.state?.is_landed, gear: gearRaw === "DEPLOYED" || gearRaw === "DEPLOYING", doors: v.doors?.open_state === "DOOR_OPEN_STATE_OPENED",
      engines: v.power?.engines !== false && v.power?.powerplants !== false, wpn: v.power?.weapons !== false,
      shld: v.power?.shield_generators !== false && v.master_mode?.mode !== "VEHICLE_MASTER_MODE_NAVIGATION", thr: bad(v.annunciators?.thr), health: v.health, faces: v.shields?.faces,
    } : { ...d, engines: true, wpn: true, shld: true, thr: false, health: null, faces: null };
    const cls = ["shipd", s.gear && "gear", s.doors && "doors", s.landed && "landed", s.engines && !s.landed && "burn", p.crew && "pilot", !s.wpn && "wpn-off", !s.shld && "shld-off", s.thr && "thr-bad",
      s.health != null && s.health < 0.4 ? "hull-major" : s.health != null && s.health < 0.75 ? "hull-minor" : ""].filter(Boolean).join(" ");
    for (const svg of this.svgs) if (svg.getAttribute("class") !== cls) svg.setAttribute("class", cls);
    if (this.compact) this.stage.classList.toggle("landed", s.landed);
    this.faces(s.faces);
    const ws = this.pick ? null : this.f?.weapons;
    for (const m of this.marks) {
      const list = ws && m.ref ? m.ref.map((i) => ws[i]).filter(Boolean) : null;
      const st = !ws ? "std" : !list?.length ? "other" : list.every((w) => !w.is_powered) ? "off" : list.some((w) => w.is_powered && w.ready_to_fire) ? "ready" : "notready";
      const out = !!list?.length && list.every((w) => w.contained_in_preset === false);
      const tip = (m.you ? "Your turret: " : "") + (list?.length ? [...new Set(list.map((w) => w.name))].join(", ") + { off: ": off", ready: ": ready", notready: ": not ready" }[st] : { gun: "Gun", rack: "Missile rack", tool: "Tool", turret: `Turret, ${m.n} gun${m.n === 1 ? "" : "s"}` }[m.kind] + (st === "other" ? " (standard fit, not listed for your seat)" : " (standard fit)"));
      const sig = `${st}|${out}|${tip}`;
      if (m.sig === sig) continue;
      m.sig = sig;
      for (const svg of this.svgs) for (const g of svg.querySelectorAll(`[data-m="${m.id}"]`)) {
        g.dataset.state = st; g.classList.toggle("out", out);
        let t = g.querySelector("title");
        if (!t) { t = document.createElementNS("http://www.w3.org/2000/svg", "title"); g.append(t); }
        t.textContent = tip;
      }
    }
    const row = [];
    if (p.g.length) row.push([s.landed ? "good" : "", s.landed ? "Landed" : "In flight"], [s.gear ? "on" : "", gearRaw === "DEPLOYING" ? "Gear moving down" : gearRaw === "RETRACTING" ? "Gear moving up" : s.gear ? "Gear down" : "Gear up"]);
    else if (p.hover) row.push([s.landed ? "good" : "", s.landed ? "Parked" : "Hovering"]);
    if (p.door || p.ramp || p.tail) row.push([s.doors ? "on" : "", s.doors ? "Doors open" : "Doors closed"]);
    if (v?.standIn) row.splice(0, row.length, ["", "The game doesn't report the ship in this seat"]);
    else if (v && !s.wpn) row.push(["off", "Weapons off"]);
    if (v && !v.standIn && !s.shld) row.push(["off", "Shields off"]);
    if (v && !v.standIn && !s.engines) row.push(["off", "Engines off"]);
    if (s.thr) row.push(["bad", "Thruster fault"]);
    const sig = JSON.stringify(row);
    if (sig !== this.rowSig) { this.rowSig = sig; this.status.replaceChildren(...row.map(([c, t]) => make("span", { className: c }, make("i"), t))); }
    this.tryRow.hidden = !!v || !this.pick;
    this.bLand.hidden = !p.g.length && !p.hover; this.bLand.textContent = s.landed ? (p.hover ? "Hover" : "Take off") : p.hover ? "Park" : "Land";
    this.bGear.hidden = !p.g.length; this.bGear.disabled = s.landed; this.bGear.textContent = s.gear ? "Gear up" : "Gear down";
    this.bDoor.hidden = !(p.door || p.ramp || p.tail); this.bDoor.textContent = s.doors ? "Close doors" : "Open doors";
  }

  // The game sends one shield, front and back, or front, back, left and right.
  faces(list) {
    const n = list?.length ?? 0, sig = JSON.stringify(list ?? null) + this.key;
    if (sig === this.faceSig) return;
    this.faceSig = sig;
    // Arcs go front, right, back, left; from below, left and right change places.
    const val = !n ? [1, 1, 1, 1] : n >= 4 ? [list[0], list[3], list[1], list[2]] : n === 2 ? [list[0], null, list[1], null] : [list[0], list[0], list[0], list[0]];
    this.svgs.forEach((svg, vi) => svg.querySelectorAll(".face").forEach((g, i) => {
      const x = val[vi === 2 && i % 2 ? 4 - i : i];
      g.style.opacity = x == null ? 0 : 0.12 + 0.88 * Math.min(1, Math.max(0, x));
      g.classList.toggle("low", x != null && x < 0.5); g.classList.toggle("crit", x != null && x < 0.25);
    }));
  }
}
