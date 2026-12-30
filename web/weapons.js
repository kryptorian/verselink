// Weapons list with a small 2D picture for each weapon type. The game only reports each weapon's
// display name, power and ready state, so the type (cannon, repeater, ...) and the damage
// (laser, ballistic, ...) are a guess from the name. The pictures are our own simple drawings.

// Words in weapon names that say the damage type.
const DAMAGE_WORDS = [
  ["distortion", "distortion"], ["neutron", "neutron"], ["tachyon", "tachyon"], ["plasma", "plasma"], ["ion", "ion"],
  ["laser", "laser"], ["ballistic", "ballistic"], ["mass driver", "ballistic"], ["massdriver", "ballistic"], ["rail", "ballistic"], ["gatling", "ballistic"],
];
// Words that say what kind of weapon it is.
const KIND_WORDS = [
  ["turret", "turret"], ["torpedo", "torpedo"], ["missile", "missile"], ["rocket", "missile"], ["rack", "missile"], ["bomb", "missile"],
  ["mass driver", "massdriver"], ["massdriver", "massdriver"], ["railgun", "massdriver"], ["rail gun", "massdriver"],
  ["gatling", "gatling"], ["scattergun", "scattergun"], ["shotgun", "scattergun"], ["repeater", "repeater"], ["cannon", "cannon"],
  ["tractor", "tool"], ["mining", "tool"], ["salvage", "tool"], ["laser head", "tool"],
];
// Known weapon series when the name leaves something out: [word, kind, damage].
const SERIES = [
  ["cf-", "repeater", "laser"], ["panther", "repeater", "laser"], ["badger", "repeater", "laser"], ["bulldog", "repeater", "laser"], ["rhino", "repeater", "laser"],
  ["attrition", "repeater", "laser"], ["ndb-", "repeater", "neutron"], ["omnisky", "cannon", "laser"], ["lightstrike", "cannon", "laser"],
  ["m3a", "cannon", "laser"], ["m4a", "cannon", "laser"], ["m5a", "cannon", "laser"], ["m6a", "cannon", "laser"], ["m7a", "cannon", "laser"], ["m8a", "cannon", "laser"], ["m9a", "cannon", "laser"],
  ["salvation", "scattergun", "laser"], ["suckerpunch", "cannon", "distortion"], ["tarantula", "cannon", "ballistic"], ["deadbolt", "cannon", "ballistic"],
  ["sledge", "massdriver", "ballistic"], ["strife", "massdriver", "ballistic"], ["scorpion", "gatling", "ballistic"], ["yellowjacket", "gatling", "ballistic"],
  ["mantis", "gatling", "ballistic"], ["revenant", "gatling", "ballistic"], ["hellion", "scattergun", "ballistic"], ["msd-", "missile", null],
];
const ENERGY = new Set(["laser", "neutron", "distortion", "tachyon", "plasma", "ion"]);
const has = (n, w) => (w.length <= 3 ? new RegExp(`\\b${w}\\b`).test(n) : n.includes(w));

/** What the panels say when the seat has no weapons: the game only reports the guns the
 *  player's own seat controls, and nothing about turret health. */
export const NO_GUNS_TEXT = "This seat controls no guns. The game only reports the weapons your own seat controls (name, power, ready to fire). On ships whose guns are in turrets (like the Retaliator), sit in a turret seat to see them. Turret health is not reported; Hull % on the Ship panel is the whole ship.";

/** Short name of the seat the player is in, from the game's seat name and crew role. */
export function seatText(f) {
  const st = f?.actor?.state;
  if (st?.locomotion !== "ACTOR_LOCOMOTION_STATE_SEATED") return "";
  const role = { ACTOR_CREW_ROLE_PILOT: "Pilot", ACTOR_CREW_ROLE_GUNNER: "Gunner" }[st.crew_role] ?? (st.crew_role && !st.crew_role.endsWith("UNSPECIFIED") ? st.crew_role.replace("ACTOR_CREW_ROLE_", "").toLowerCase() : "");
  const seat = st.seat_name && st.seat_name.toLowerCase() !== role.toLowerCase() ? st.seat_name : "";
  return [role, seat].filter(Boolean).join(" · ") || "Seated";
}

/** One line saying exactly what the game sent about weapons and the seat (to tell a game limit
 *  from an app bug). */
export function weaponsDiag(f) {
  const w = f?.weapons;
  const st = f?.actor?.state ?? {};
  const short = (v, p) => (v && !String(v).endsWith("UNSPECIFIED") ? String(v).replace(p, "").toLowerCase() : "none");
  const n = w?.weapons?.length ?? 0;
  return [
    w ? `game sent ${n} weapon${n === 1 ? "" : "s"}${w.preset_name ? ` (group "${w.preset_name}")` : ""}` : "game sent no weapons data",
    `seat "${st.seat_name || "-"}"`,
    `role ${short(st.crew_role, "ACTOR_CREW_ROLE_")}`,
    `mode ${short(st.operator_mode, "ACTOR_OPERATOR_MODE_")}`,
    f?.turret ? "turret data on" : "",
  ].filter(Boolean).join(" · ");
}

/** True when the player sits in a turret (its guns are then the weapons the game reports). */
export function inTurretSeat(f) {
  const st = f?.actor?.state;
  return st?.crew_role === "ACTOR_CREW_ROLE_GUNNER" || st?.operator_mode === "ACTOR_OPERATOR_MODE_TURRET" || !!f?.turret;
}

/** Guess the kind and damage of a weapon from its display name. */
export function classify(name) {
  const n = ` ${String(name ?? "").toLowerCase()} `;
  let kind = KIND_WORDS.find(([w]) => has(n, w))?.[1] ?? null;
  let damage = DAMAGE_WORDS.find(([w]) => has(n, w))?.[1] ?? null;
  const s = SERIES.find(([w]) => n.includes(w));
  if (s) { kind ??= s[1]; damage ??= s[2]; }
  kind ??= "gun";
  const ordnance = kind === "missile" || kind === "torpedo";
  if (ordnance) damage = "ordnance";
  const family = ordnance ? "ordnance" : ENERGY.has(damage) ? "energy" : damage === "ballistic" ? "ballistic" : "unknown";
  return { kind, damage, family };
}

const KIND_LABEL = { turret: "Turret", cannon: "Cannon", repeater: "Repeater", gatling: "Gatling", scattergun: "Scattergun", massdriver: "Mass driver", missile: "Missiles", torpedo: "Torpedo", tool: "Tool", gun: "Gun" };
const DAMAGE_LABEL = { laser: "Laser", neutron: "Neutron", distortion: "Distortion", tachyon: "Tachyon", plasma: "Plasma", ion: "Ion", ballistic: "Ballistic", ordnance: "Ordnance" };

// Side views, muzzle to the right, in a 64 x 24 box. Body parts use class "b", details "d".
const SHAPES = {
  cannon: `<rect class="b" x="3" y="6.5" width="18" height="11" rx="2"/><rect class="b" x="21" y="9.5" width="31" height="5"/><rect class="b" x="51" y="7.5" width="8" height="9" rx="1"/><rect class="d" x="53" y="9.5" width="1.4" height="5"/><rect class="d" x="56" y="9.5" width="1.4" height="5"/><rect class="d" x="7" y="9" width="10" height="2"/>`,
  repeater: `<rect class="b" x="3" y="5.5" width="20" height="13" rx="2"/><rect class="b" x="23" y="7" width="25" height="3.6"/><rect class="b" x="23" y="13.4" width="25" height="3.6"/><rect class="b" x="46" y="5" width="9" height="14" rx="1.5"/><rect class="d" x="55" y="7.6" width="3" height="2.4"/><rect class="d" x="55" y="14" width="3" height="2.4"/>`,
  gatling: `<rect class="b" x="3" y="5" width="13" height="14" rx="3"/><rect class="b" x="16" y="6.5" width="40" height="2"/><rect class="b" x="16" y="10" width="40" height="2"/><rect class="b" x="16" y="13.5" width="40" height="2"/><rect class="b" x="27" y="4.5" width="3" height="13"/><rect class="b" x="47" y="4.5" width="3" height="13"/><circle class="d" cx="9.5" cy="12" r="3"/>`,
  scattergun: `<rect class="b" x="3" y="6.5" width="20" height="11" rx="2"/><rect class="b" x="23" y="9" width="15" height="6"/><polygon class="b" points="37,8.5 55,3.5 55,20.5 37,15.5"/><rect class="d" x="7" y="9" width="10" height="2"/>`,
  massdriver: `<rect class="b" x="3" y="5" width="14" height="14" rx="2"/><rect class="b" x="17" y="5.5" width="42" height="2.6"/><rect class="b" x="17" y="15.9" width="42" height="2.6"/><rect class="b" x="23" y="4" width="3" height="16"/><rect class="b" x="32" y="4" width="3" height="16"/><rect class="b" x="41" y="4" width="3" height="16"/><rect class="b" x="50" y="4" width="3" height="16"/><rect class="d" x="17" y="11" width="40" height="2"/>`,
  missile: `<path class="b" d="M8 9.5 H44 L56 12 L44 14.5 H8 Z"/><polygon class="b" points="8,9.5 3,4 13,9.5"/><polygon class="b" points="8,14.5 3,20 13,14.5"/><polygon class="b" points="30,9.5 26,6 34,9.5"/><polygon class="b" points="30,14.5 26,18 34,14.5"/><rect class="d" x="44" y="10.8" width="3" height="2.4"/>`,
  torpedo: `<path class="b" d="M7 7.5 H44 Q60 12 44 16.5 H7 Z"/><polygon class="b" points="7,7.5 2,3 12,7.5"/><polygon class="b" points="7,16.5 2,21 12,16.5"/><rect class="d" x="18" y="10.5" width="18" height="3"/>`,
  tool: `<rect class="b" x="3" y="6.5" width="20" height="11" rx="2"/><rect class="b" x="23" y="10" width="16" height="4"/><path class="b" d="M39 5 Q50 12 39 19 Z"/><circle class="d" cx="48" cy="12" r="2"/>`,
  turret: `<rect class="b" x="3" y="15" width="30" height="6" rx="1"/><path class="b" d="M7 15 Q8 5 20 5 Q30 5 31 15 Z"/><rect class="b" x="28" y="7" width="30" height="3"/><rect class="b" x="28" y="11" width="30" height="3"/><circle class="d" cx="18" cy="10.5" r="2"/>`,
  gun: `<rect class="b" x="3" y="6.5" width="20" height="11" rx="2"/><rect class="b" x="23" y="9.5" width="31" height="5"/><rect class="d" x="7" y="9" width="10" height="2"/>`,
};
// Extra marks: energy weapons glow at the muzzle and carry coils; ballistic ones show a round.
const ENERGY_MARK = `<circle class="glow" cx="60" cy="12" r="3.6"/><circle class="core" cx="60" cy="12" r="1.6"/>`;
const BALLISTIC_MARK = `<path class="round" d="M58 10.3 h2.6 q2.4 1.7 0 3.4 h-2.6 z"/>`;

/** Inner SVG markup and CSS classes for one weapon, in a 64 x 24 box, muzzle to the right. */
export function weaponGlyph(name) {
  const c = classify(name);
  const mark = c.family === "energy" && c.kind !== "tool" ? ENERGY_MARK : c.family === "ballistic" ? BALLISTIC_MARK : "";
  return { ...c, markup: (SHAPES[c.kind] ?? SHAPES.gun) + mark, cls: `wpn-ico wpn-${c.family} wpn-${c.damage ?? "unknown"}` };
}

/** SVG markup for one weapon (our own drawing, coloured by CSS class). */
export function weaponIcon(name) {
  const c = classify(name);
  const mark = c.family === "energy" && c.kind !== "tool" ? ENERGY_MARK : c.family === "ballistic" ? BALLISTIC_MARK : "";
  return `<svg class="wpn-ico wpn-${c.family} wpn-${c.damage ?? "unknown"}" viewBox="0 0 64 24" aria-hidden="true">${SHAPES[c.kind] ?? SHAPES.gun}${mark}</svg>`;
}

// Small top-down turret diagram: the dome with each gun on its arms, muzzles forward.
const TURRET_SPOTS = { 1: [[110, 44]], 2: [[62, 62], [158, 62]], 3: [[62, 62], [158, 62], [110, 40]], 4: [[38, 62], [80, 62], [140, 62], [182, 62]] };
function turretDiagram(guns) {
  const shown = guns.slice(0, 4);
  const spots = TURRET_SPOTS[shown.length] ?? TURRET_SPOTS[4];
  const fam = weaponGlyph(shown[0]?.name).cls;
  let svg = `<svg class="turret-mini" viewBox="0 -4 220 128" aria-hidden="true"><g class="${fam}"><rect class="arm" x="${spots[0][0] - 6}" y="78" width="${spots[spots.length - 1][0] - spots[0][0] + 12}" height="10" rx="3"/><circle class="ring" cx="110" cy="92" r="27"/><circle class="b" cx="110" cy="92" r="20"/><circle class="d" cx="110" cy="92" r="6"/></g>`;
  shown.forEach((g, i) => {
    const [x, y] = spots[i];
    const gl = weaponGlyph(g.name);
    const st = !g.is_powered ? "off" : g.ready_to_fire ? "ready" : "notready";
    svg += `<g class="tgun ${gl.cls}" data-state="${st}" transform="translate(${x} ${y}) rotate(-90) translate(-30 -12)"><g class="under">${gl.markup}</g>${gl.markup}</g>`;
  });
  return svg + "</svg>";
}

const CM_ICON = {
  decoy: `<svg class="cm-ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3 C15 8 17 10 17 14 A5 5 0 0 1 7 14 C7 11 9 10 10 7 C11 9 12 9 12 3 Z"/></svg>`,
  noise: `<svg class="cm-ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M3 12 h3 l2-6 l3 12 l3-9 l2 5 l1-2 h4" fill="none" stroke-width="2"/></svg>`,
};

/** Fills `list` with the ship's weapons (same weapons grouped) and `cms` with countermeasures. */
export function renderWeapons(list, cms, w, { emptyText = NO_GUNS_TEXT, turretSeat = false } = {}) {
  // Frames come 20 times a second: only redraw when something changed.
  const key = JSON.stringify([w?.weapons ?? [], w?.countermeasures ?? [], emptyText, turretSeat]);
  if (list.dataset.key === key) return;
  list.dataset.key = key;
  list.replaceChildren();
  const weapons = w?.weapons ?? [];
  if (!weapons.length) {
    const li = document.createElement("li");
    li.className = "empty";
    li.textContent = emptyText;
    list.appendChild(li);
  }
  // Turrets: the guns of the turret you sit in, or weapons the game names as turrets. Each gets
  // a small diagram with its guns drawn one by one (up to 4).
  const turretSets = new Map();
  for (const wp of weapons) {
    const c = classify(wp.name);
    if (c.family === "ordnance") continue;
    if (turretSeat) { if (!turretSets.has("seat")) turretSets.set("seat", []); turretSets.get("seat").push(wp); }
    else if (c.kind === "turret") { if (!turretSets.has(wp.name)) turretSets.set(wp.name, []); turretSets.get(wp.name).push(wp); }
  }
  const inTurret = new Set([...turretSets.values()].flat());
  for (const [name, guns] of turretSets) {
    const li = document.createElement("li");
    li.className = "turret-li";
    li.innerHTML = `${turretDiagram(guns)}<span class="wpn-text"><b></b><small></small></span>`;
    const ready = guns.filter((x) => x.is_powered && x.ready_to_fire).length;
    li.querySelector("b").textContent = name === "seat" ? "Your turret" : name;
    li.querySelector("small").textContent = `${guns.length} gun${guns.length === 1 ? "" : "s"} · ${ready} ready` + (guns.length > 4 ? " · first 4 drawn" : "") + (name === "seat" ? ` · ${[...new Set(guns.map((g) => g.name))].join(", ")}` : "");
    list.appendChild(li);
  }
  const groups = new Map();
  for (const wp of weapons) {
    if (inTurret.has(wp) && !turretSeat) continue;
    const key = wp.name || "Weapon";
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(wp);
  }
  for (const [name, all] of groups) {
    const c = classify(name);
    const ready = all.filter((x) => x.is_powered && x.ready_to_fire).length;
    const off = all.filter((x) => !x.is_powered).length;
    const inGroup = all.some((x) => x.contained_in_preset !== false);
    const li = document.createElement("li");
    li.className = `wpn ${inGroup ? "" : "out"}`.trim();
    li.innerHTML = `${weaponIcon(name)}<span class="wpn-text"><b></b><small></small></span><span class="wpn-n"></span><span class="wpn-st"></span>`;
    li.querySelector("b").textContent = name;
    li.querySelector("small").textContent = [KIND_LABEL[c.kind], DAMAGE_LABEL[c.damage]].filter(Boolean).join(" · ") + (inGroup ? "" : " · not in active group");
    li.querySelector(".wpn-n").textContent = all.length > 1 ? `×${all.length}` : "";
    const st = li.querySelector(".wpn-st");
    if (off === all.length) { st.textContent = "Off"; st.className = "wpn-st off"; }
    else if (ready === all.length) { st.textContent = "Ready"; st.className = "wpn-st rdy"; }
    else { st.textContent = all.length > 1 ? `${ready}/${all.length} ready` : "Not ready"; st.className = "wpn-st nrdy"; }
    li.title = `${name}\n${li.querySelector("small").textContent}\nType and damage are guessed from the weapon's name.`;
    list.appendChild(li);
  }
  if (!cms) return;
  cms.replaceChildren();
  // Missiles and torpedoes: how many the game lists (it reports each one it lists as a weapon,
  // with no separate "missiles left" number).
  for (const [kind, label] of [["missile", "Missiles"], ["torpedo", "Torpedoes"]]) {
    const list = weapons.filter((x) => classify(x.name).kind === kind);
    if (!list.length) continue;
    const ready = list.filter((x) => x.is_powered && x.ready_to_fire).length;
    const s = document.createElement("span");
    s.className = `cm cm-${kind}`;
    s.innerHTML = `<svg class="cm-ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2 L15 7 V17 L18 21 H6 L9 17 V7 Z"/></svg><span></span>`;
    s.lastChild.textContent = `${label} ${list.length}${ready < list.length ? ` (${ready} ready)` : ""}`;
    s.title = `${label} the game lists for this seat: ${list.length}, ready ${ready}. Counted from the weapons the game reports.`;
    cms.appendChild(s);
  }
  for (const c of w?.countermeasures ?? []) {
    const kind = c.type?.endsWith("DECOY") ? "decoy" : c.type?.endsWith("NOISE") ? "noise" : null;
    const s = document.createElement("span");
    s.className = `cm cm-${kind ?? "other"}${(c.amount ?? 0) === 0 ? " empty" : ""}`;
    s.innerHTML = `${CM_ICON[kind] ?? ""}<span></span>`;
    s.lastChild.textContent = `${kind === "decoy" ? "Decoys" : kind === "noise" ? "Noise" : "Countermeasures"} ${c.amount ?? 0}`;
    s.title = kind === "decoy" ? "Decoy flares: against heat-seeking missiles" : kind === "noise" ? "Noise (chaff): against radar-guided missiles" : "";
    cms.appendChild(s);
  }
}
