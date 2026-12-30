// Engineering page: ship schematic, warning lights, weapons, your activity, and buttons that press game actions.
import { connectTelemetry } from "../common.js";
import { Schematic, severity } from "./schematic.js";
import { ControlBoard } from "../controls.js";
import { ShipLook } from "./shiplook.js";
import { ShipView } from "../ships/view.js";
import { renderWeapons, inTurretSeat, weaponsDiag } from "../weapons.js";
import { shipToDraw } from "../turret.js";

const $ = (id) => document.getElementById(id);
const holo = new Schematic($("holo"));
const shipLook = new ShipLook($("ship-look"));

// Two drawings of the ship: our design for its group from three sides, and the system schematic.
let shipView = null;
let turning = false;
function showTurning(on) {
  turning = on;
  $("ship-view").hidden = !on;
  $("holo").hidden = on;
  $("holo-foot").hidden = on;
  $("tab-turn").classList.toggle("on", on);
  $("tab-live").classList.toggle("on", !on);
  try { localStorage.setItem("scdash.shipTab", on ? "ship" : "systems"); } catch { /* not kept */ }
  if (on) shipView ??= new ShipView($("ship-view"));
}
$("tab-live").addEventListener("click", () => showTurning(false));
$("tab-turn").addEventListener("click", () => showTurning(true));
let tab = null;
try { tab = localStorage.getItem("scdash.shipTab"); } catch { /* the ship */ }
showTurning(tab !== "systems");

const pct = (v) => (v == null ? "—" : `${Math.round(v * 100)}%`);

const SYSTEM_NAMES = { pwr: "Power", thr: "Thrusters", shld: "Shields", cool: "Cooling", qdrv: "Quantum drive", wpn: "Weapons", radr: "Radar", prox: "Proximity", hit: "Incoming hits", misl: "Missile warning" };
const SEV_WORD = { ok: "OK", minor: "Minor", major: "Major", off: "Off", unknown: "—" };

// Buttons live in ../controls.js: each presses one documented game action and mirrors its state.
// One press sends one action. There are deliberately no multi-action presets (the licence bans macros).
// The player can rearrange them (Customise), saved in the active Dashboard profile as `controls`.
let actionsError = "";
let mode = "";
let lastContract = null; // details arrive once per contract revision
let layouts = null;

const board = new ControlBoard($("controls"), { onChange: saveControls });

async function loadControls() {
  try {
    layouts = await (await fetch("/api/layouts")).json();
    board.setLayout(layouts.profiles?.[layouts.active]?.controls);
  } catch {
    board.setLayout(null);
  }
}

async function saveControls(controls) {
  try {
    layouts = await (await fetch("/api/layouts")).json();
  } catch { /* keep the copy we have */ }
  const name = layouts?.active || Object.keys(layouts?.profiles ?? {})[0] || "Default";
  const profile = { ...(layouts?.profiles?.[name] ?? {}), controls };
  await fetch("/api/layouts/save", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ name, layout: profile }) }).catch(() => {});
}

$("customise").addEventListener("click", () => {
  board.setEditing(!board.editing);
  $("customise").textContent = board.editing ? "Done" : "Customise";
  $("customise").classList.toggle("on", board.editing);
});

function renderNote() {
  const n = board.available.size;
  const chip = $("actions-state");
  const note = $("actions-note");
  if (mode === "replay") { chip.textContent = "Replay"; note.textContent = "Replays can't press game actions."; }
  else if (actionsError) { chip.textContent = "Not connected"; note.textContent = "Connect to the game to use controls."; }
  else if (n === 0) { chip.textContent = "Off in game"; note.textContent = "Turn on Options › Comms, FOIP, VR & Head Tracking › Game Telemetry Actions to use these buttons. Each press sends one action; nothing is ever pressed automatically."; }
  else { chip.textContent = `${n} actions`; note.textContent = "Each press sends exactly one action to the game. Nothing is ever pressed automatically. Buttons only work while you're in a seat that has the control. Press Customise to move buttons, make your own groups or add any action the game offers."; }
}

async function refreshActions() {
  try {
    const r = await (await fetch("/api/actions")).json();
    board.setActions(r.actions ?? []);
    actionsError = r.error ?? "";
  } catch {
    board.setActions([]);
    actionsError = "offline";
  }
  renderNote();
}

function activityOf(f) {
  const st = f.actor?.state;
  if (!st) return { text: f.game?.state === "GAME_STATE_IN_GAME" ? "—" : "Not in game", sub: "" };
  const qt = f.vehicle?.state?.quantum_travel?.state ?? "";
  const ops = {
    ACTOR_OPERATOR_MODE_FLIGHT: "Flying", ACTOR_OPERATOR_MODE_COMBAT: "In combat mode", ACTOR_OPERATOR_MODE_TURRET: "On a turret",
    ACTOR_OPERATOR_MODE_MISSILE: "Missile operator", ACTOR_OPERATOR_MODE_SCANNING: "Scanning", ACTOR_OPERATOR_MODE_MINING: "Mining",
    ACTOR_OPERATOR_MODE_QUANTUM_NAVIGATION: "Quantum navigation", ACTOR_OPERATOR_MODE_REFUEL: "Refuelling", ACTOR_OPERATOR_MODE_SALVAGE: "Salvaging",
  };
  let text;
  if (qt.endsWith("TRAVELING")) text = "In quantum travel";
  else if (st.locomotion === "ACTOR_LOCOMOTION_STATE_SEATED") text = ops[st.operator_mode] ?? "Seated";
  else if (st.locomotion === "ACTOR_LOCOMOTION_STATE_EVA") text = "EVA";
  else text = "On foot";
  const contract = lastContract?.title;
  const where = (st.location?.hierarchy ?? []).map((l) => l.display_name || l.id).slice(-2).join(", ");
  const role = st.crew_role && !st.crew_role.endsWith("UNSPECIFIED") ? st.crew_role.replace("ACTOR_CREW_ROLE_", "").toLowerCase() : "";
  const sub = [where, role && `as ${role}${st.seat_name ? ` (${st.seat_name})` : ""}`, contract && `contract: ${contract}`].filter(Boolean).join(" · ");
  return { text, sub };
}

function onFrame(f) {
  const v = f.vehicle?.state;
  if (f.actor?.state?.tracked_contract?.details) lastContract = f.actor.state.tracked_contract.details;
  else if (!f.actor?.state?.tracked_contract) lastContract = null;

  holo.update({
    hasShip: !!v, type: v?.type, hull: v?.health, shields: v?.shields, annun: v?.annunciators,
    doorsOpen: v?.doors?.open_state === "DOOR_OPEN_STATE_OPENED",
    gearDown: v?.flight?.state?.gear === "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED",
    lights: !!v?.lights_enabled,
    weapons: f.weapons?.weapons ?? [], turretSeat: inTurretSeat(f), weaponSet: f.weapons ?? null, weaponsPower: v?.power?.weapons,
  });

  const drawn = shipToDraw(f);
  if (turning) shipView?.update({ vehicle: drawn, weapons: f.weapons?.weapons, turretSeat: inTurretSeat(f), seatName: f.actor?.state?.seat_name, manned: f.actor?.state?.crew_role !== "ACTOR_CREW_ROLE_CREW" });

  shipLook.setShip(v?.name, v?.class_name);
  $("ship-name").textContent = v?.name || drawn?.name || (drawn ? "Ship not reported" : "No ship");
  $("ship-maker").textContent = v?.manufacturer ?? "";
  $("hull").textContent = pct(v?.health);
  $("shield").textContent = v?.shields ? pct(v.shields.level) : "—";
  $("mode").textContent = v?.master_mode?.mode ? v.master_mode.mode.replace("VEHICLE_MASTER_MODE_", "").replace("NAVIGATION", "NAV") : "—";

  // Systems and what needs attention
  const a = v?.annunciators;
  const sys = $("systems");
  sys.replaceChildren();
  const attention = [];
  for (const key of Object.keys(SYSTEM_NAMES)) {
    const sev = severity(a?.[key]);
    const div = document.createElement("div");
    div.className = `sys ${sev}${String(a?.[key] ?? "").endsWith("FLASHING") ? " flash" : ""}`;
    div.innerHTML = "<span></span><span></span>";
    div.children[0].textContent = SYSTEM_NAMES[key];
    div.children[1].textContent = a ? SEV_WORD[sev] : "—";
    sys.appendChild(div);
    if (sev === "minor" || sev === "major") attention.push({ sev, text: `${SYSTEM_NAMES[key]} warning` });
  }
  if (v?.health != null && v.health < 0.9) attention.push({ sev: v.health < 0.5 ? "major" : "minor", text: `Hull at ${pct(v.health)}` });
  // Shields switched off on purpose (generators off or NAV mode) are listed once, not as four warnings.
  const shieldsOff = v?.power?.shield_generators === false || v?.master_mode?.mode === "VEHICLE_MASTER_MODE_NAVIGATION";
  if (v && shieldsOff && v.master_mode?.mode === "VEHICLE_MASTER_MODE_NAVIGATION") attention.push({ sev: "minor", text: "Shields off in NAV mode" });
  if (!shieldsOff) (v?.shields?.faces ?? []).forEach((h, i, arr) => {
    const names = arr.length === 4 ? ["Front", "Back", "Left", "Right"] : arr.length === 2 ? ["Front", "Back"] : ["Bubble"];
    if (h < 0.5) attention.push({ sev: h < 0.25 ? "major" : "minor", text: `${names[i]} shield at ${pct(h)}` });
  });
  if (v?.power) {
    const off = Object.entries(v.power).filter(([, on]) => !on).map(([k]) => k.replace(/_/g, " "));
    if (off.length) attention.push({ sev: "minor", text: `Powered off: ${off.join(", ")}` });
  }
  const ins = v?.flight?.instruments;
  if (ins?.quantum_fuel != null && ins.quantum_fuel < 0.25) attention.push({ sev: "minor", text: `Quantum fuel at ${pct(ins.quantum_fuel)}` });
  if (ins?.hydrogen_fuel != null && ins.hydrogen_fuel < 0.25) attention.push({ sev: "minor", text: `Hydrogen fuel at ${pct(ins.hydrogen_fuel)}` });
  attention.sort((x, y) => (x.sev === "major" ? -1 : 0) - (y.sev === "major" ? -1 : 0));
  const ul = $("attention");
  ul.replaceChildren();
  if (!v) { const li = document.createElement("li"); li.textContent = "No ship"; ul.appendChild(li); }
  else if (!attention.length) { const li = document.createElement("li"); li.className = "ok"; li.textContent = "All systems nominal"; ul.appendChild(li); }
  for (const it of attention) {
    const li = document.createElement("li");
    li.className = it.sev;
    li.innerHTML = "<b></b><span></span>";
    li.children[0].textContent = it.sev.toUpperCase();
    li.children[1].textContent = it.text;
    ul.appendChild(li);
  }
  $("attn-count").textContent = v ? `${attention.length} item${attention.length === 1 ? "" : "s"}` : "";

  // Weapons (type pictures are guessed from the names)
  const w = f.weapons;
  $("preset").textContent = w?.preset_name ? `Group: ${w.preset_name}` : "";
  renderWeapons($("weapons"), $("cms"), w, { turretSeat: inTurretSeat(f) });
  if ($("wpn-diag")) $("wpn-diag").textContent = weaponsDiag(f);

  const act = activityOf(f);
  $("activity").textContent = act.text;
  $("activity-sub").textContent = act.sub;
  board.setState(v ?? null, f);
}

loadControls();
connectTelemetry({ calm: true, onFrame, onStatus: (s) => { const was = mode; mode = s.mode ?? s.state; if (s.state === "live" || s.state === "mock" || was !== mode) refreshActions(); } });
refreshActions();
setInterval(refreshActions, 10000);
