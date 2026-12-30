// Quantum trip page: point A to point B with live progress and ETA, ship status, and the tracked contract.
import { span } from "../when.js";
import { connectTelemetry } from "../common.js";
import { initLocations } from "./locations.js";

// Links from friends lead here (older versions know no other page): spots are on the Exploration page.
const passOn = () => { if (location.hash.startsWith("#spot=")) location.replace(`/explore/${location.hash}`); };
addEventListener("hashchange", passOn);
passOn();

const $ = (id) => document.getElementById(id);
const JUMPS_KEY = "scdash.jumps.v1";
const QT = "QUANTUM_TRAVEL_STATE_";

let lastPlace = null; // { name, sub } of the last place below system level
let trip = null; // { from, to, maxRem, startedAt, phase, progress }
let jumps = loadJumps();

const fmtDist = (m) => (m == null ? "—" : m >= 1e9 ? `${(m / 1e9).toFixed(2)} Gm` : m >= 1e6 ? `${(m / 1e6).toFixed(1)} Mm` : m >= 1e3 ? `${(m / 1e3).toFixed(1)} km` : `${Math.round(m)} m`);
const fmtEta = (s) => (s == null ? "—" : s >= 86400 ? span(s) : s >= 3600 ? `${Math.floor(s / 3600)}:${String(Math.floor((s % 3600) / 60)).padStart(2, "0")}:${String(Math.floor(s % 60)).padStart(2, "0")}` : `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`);
const fmtClock = (ms) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
const fmtDur = (ms) => { const s = Math.round(ms / 1000); return s >= 60 ? `${Math.floor(s / 60)}m ${s % 60}s` : `${s}s`; };
const pct = (v) => (v == null ? "—" : `${Math.round(v * 100)}%`);
const nameOf = (l) => l?.display_name || l?.id || "";

function loadJumps() {
  try { return JSON.parse(localStorage.getItem(JUMPS_KEY) ?? "[]"); } catch { return []; }
}


let locView = null;
function onFrame(f) {
  locView?.frame(f);
  const hierarchy = f.actor?.state?.location?.hierarchy ?? [];
  const veh = f.vehicle?.state;
  const qt = veh?.quantum_travel;
  const state = qt?.state ?? "";

  // The game sets eta/remaining only while travelling, so they also count as "in quantum".
  const traveling = state === QT + "TRAVELING" || qt?.eta_seconds != null || qt?.remaining_distance_m != null;
  const aligning = !traveling && state === QT + "ALIGNING";
  if (hierarchy.length > 1 && !traveling) {
    lastPlace = { name: nameOf(hierarchy[hierarchy.length - 1]), sub: hierarchy.slice(0, -1).map(nameOf).join(" › ") };
  }

  // Trip state machine. The game names the destination only for visible named places, so a jump to
  // a marker or a point in space still makes a trip ("Quantum target"), and a page opened mid-jump
  // picks the trip up as it is.
  if (aligning || traveling) {
    const to = { name: qt.destination ? nameOf(qt.destination) : "Quantum target", sub: nameOf(hierarchy[0]) };
    if (trip && trip.phase !== "arrived" && trip.to.name === "Quantum target" && qt.destination) trip.to = to;
    if (!trip || trip.phase === "arrived" || (qt.destination && trip.to.name !== to.name)) {
      trip = { from: lastPlace ?? { name: "Open space", sub: hierarchy.map(nameOf).join(" › ") }, to, maxRem: 0, startedAt: null, phase: "aligning", progress: 0 };
    }
  }
  if (trip && traveling) {
    if (trip.phase !== "traveling") { trip.phase = "traveling"; trip.startedAt = Date.now(); }
    trip.maxRem = Math.max(trip.maxRem, qt.remaining_distance_m ?? 0);
    trip.progress = trip.maxRem > 0 && qt.remaining_distance_m != null ? 1 - qt.remaining_distance_m / trip.maxRem : 0;
  } else if (trip?.phase === "traveling") {
    trip.phase = "arrived";
    trip.progress = 1;
    trip.arrivedAt = Date.now();
    jumps.unshift({ from: trip.from.name, to: trip.to.name, dist: trip.maxRem, dur: trip.arrivedAt - trip.startedAt, at: trip.arrivedAt });
    jumps = jumps.slice(0, 30);
    localStorage.setItem(JUMPS_KEY, JSON.stringify(jumps));
    renderJumps();
  } else if (trip?.phase === "aligning" && !aligning) {
    trip = null; // alignment cancelled
  }

  renderHero(f, qt, veh, hierarchy);
  renderRaw(qt, veh);
  renderShip(veh);
  renderContract(f.actor?.state?.tracked_contract);
  renderLocation(f, hierarchy);
}

let contractDetails = null;

function renderHero(f, qt, veh, hierarchy) {
  const hero = $("hero");
  const phase = trip?.phase ?? "idle";
  hero.dataset.phase = phase;
  const inGame = f.game?.state === "GAME_STATE_IN_GAME";
  const words = { traveling: "In quantum", aligning: "Aligning", arrived: "Arrived" };
  let stateText = words[phase] ?? (qt ? (qt.state === QT + "COOLDOWN" ? "Drive cooling down" : qt.state === QT + "OFF" ? "Quantum drive off" : "Quantum drive ready") : inGame ? "No ship" : "Not in game");
  $("qt-state").textContent = stateText;
  $("qt-hint").textContent = phase === "idle" ? (qt ? "Set a destination on your quantum map to start a trip." : "Sit in a pilot seat to see quantum travel.") : phase === "arrived" ? `in ${fmtDur(trip.arrivedAt - trip.startedAt)}` : "";

  const from = trip?.from ?? lastPlace ?? (hierarchy.length ? { name: nameOf(hierarchy[hierarchy.length - 1]), sub: hierarchy.slice(0, -1).map(nameOf).join(" › ") } : null);
  $("from-name").textContent = from?.name ?? "—";
  $("from-sub").textContent = from?.sub ?? "";
  $("to-name").textContent = trip?.to.name ?? "—";
  $("to-sub").textContent = trip?.to.sub ?? "";

  const p = Math.max(0, Math.min(1, trip?.progress ?? 0));
  hero.classList.toggle("no-progress", phase === "traveling" && !trip?.maxRem);
  $("rail-fill").style.width = `${p * 100}%`;
  $("ship").style.left = `${p * 100}%`;
  $("pct").textContent = phase === "traveling" ? `${(p * 100).toFixed(1)}%` : "";

  const traveling = phase === "traveling";
  $("eta").textContent = traveling ? (qt?.eta_seconds != null ? fmtEta(qt.eta_seconds) : "In jump") : phase === "arrived" ? "0:00" : "—";
  $("arrive-at").textContent = traveling && qt?.eta_seconds != null ? `Arrives ${fmtClock(Date.now() + qt.eta_seconds * 1000)}` : "";
  $("remaining").textContent = traveling ? fmtDist(qt?.remaining_distance_m) : "—";
  $("total").textContent = trip?.maxRem ? fmtDist(trip.maxRem) : "—";
  const spd = veh?.flight?.instruments?.speed;
  $("speed").textContent = spd == null ? "—" : spd > 1e5 ? `${(spd / 299792458).toFixed(2)} c` : `${Math.round(spd)} m/s`;
  $("spool").style.width = `${(qt?.spool_ratio ?? 0) * 100}%`;
  $("calib").style.width = `${(qt?.calibration_ratio ?? 0) * 100}%`;
}

// What the game reports about the quantum drive, in plain words (helps when a jump isn't shown).
function renderRaw(qt, veh) {
  const el = $("qt-raw");
  if (!el) return;
  if (!veh) { el.textContent = "Game reports: no ship (you need to be in the pilot seat)"; return; }
  if (!qt) { el.textContent = "Game reports: this ship has no quantum drive data"; return; }
  const bits = [`drive ${String(qt.state ?? "unknown").replace(QT, "").toLowerCase()}`];
  if (qt.destination) bits.push(`to ${nameOf(qt.destination)}`);
  if (qt.spool_ratio) bits.push(`spool ${pct(qt.spool_ratio)}`);
  if (qt.calibration_ratio) bits.push(`calibration ${pct(qt.calibration_ratio)}`);
  if (qt.eta_seconds != null) bits.push(`ETA ${fmtEta(qt.eta_seconds)}`);
  if (qt.remaining_distance_m != null) bits.push(`${fmtDist(qt.remaining_distance_m)} left`);
  el.textContent = `Game reports: ${bits.join(" · ")}`;
}

function setMeter(k, v) {
  const m = document.querySelector(`.meter[data-k="${k}"]`);
  m.querySelector("i").style.width = `${(v ?? 0) * 100}%`;
  m.querySelector("b").textContent = pct(v);
  m.classList.toggle("warn", v != null && v < 0.5 && v >= 0.25);
  m.classList.toggle("bad", v != null && v < 0.25);
}

const ANNUN = [["pwr", "PWR"], ["thr", "THR"], ["shld", "SHLD"], ["cool", "COOL"], ["qdrv", "QDRV"], ["wpn", "WPN"], ["radr", "RADR"], ["prox", "PROX"], ["hit", "HIT"], ["misl", "MISL"]];

function renderShip(veh) {
  $("ship-name").textContent = veh?.name || "No ship";
  $("ship-maker").textContent = veh?.manufacturer ?? "";
  const ins = veh?.flight?.instruments;
  setMeter("hull", veh?.health);
  setMeter("shield", veh?.shields?.level);
  setMeter("h2", ins?.hydrogen_fuel);
  setMeter("qf", ins?.quantum_fuel);
  const mode = veh?.master_mode?.mode;
  $("ship-mode").textContent = mode ? mode.replace("VEHICLE_MASTER_MODE_", "").replace("NAVIGATION", "NAV") + (veh.master_mode.spooled ? "" : " (spooling)") : "";

  const box = $("annun");
  box.replaceChildren();
  const a = veh?.annunciators;
  for (const [k, label] of ANNUN) {
    const s = document.createElement("span");
    s.textContent = label;
    const v = a?.[k] ?? "";
    s.className = v.endsWith("NOMINAL") ? "ok" : v.includes("MINOR") ? "minor" : v.includes("MAJOR") ? "major" : "";
    if (v.endsWith("FLASHING")) s.classList.add("flash");
    s.title = v.replace("ANNUNCIATOR_STATE_", "").toLowerCase().replace(/_/g, " ") || "no data";
    box.appendChild(s);
  }

  const flags = $("ship-flags");
  flags.replaceChildren();
  const chip = (t, cls = "") => { const c = document.createElement("span"); c.className = `chip ${cls}`; c.textContent = t; flags.appendChild(c); };
  if (veh) {
    const st = veh.flight?.state;
    if (st?.is_landed) chip("Landed", "safe");
    if (st?.gear?.endsWith("DEPLOYED")) chip("Gear down");
    const pw = veh.power;
    if (pw) {
      const off = Object.entries(pw).filter(([, on]) => on === false).map(([k]) => k.replace(/_/g, " "));
      if (off.length) chip(`Off: ${off.join(", ")}`, "warn");
      else chip("All systems powered", "safe");
    }
  }
}

function renderContract(c) {
  if (c?.details) contractDetails = c.details; // details arrive once per revision; keep the last
  if (!c) contractDetails = null;
  const d = contractDetails;
  $("contract-title").textContent = d?.title || "No tracked contract";
  $("contract-giver").textContent = d?.giver_name ?? "";
  $("objective").textContent = d?.current_objective?.text ?? "";
  const total = d?.objectives_total ?? 0;
  $("obj-bar").style.width = total ? `${((d.objectives_completed ?? 0) / total) * 100}%` : "0";
  $("obj-count").textContent = total ? `${d.objectives_completed}/${total} objectives done` : "";
  const left = d?.ends_at_unix_ms ? d.ends_at_unix_ms - Date.now() : null;
  $("contract-time").textContent = left != null ? (left > 0 ? `${fmtEta(left / 1000)} left` : "Expired") : "";
}

function renderLocation(f, hierarchy) {
  const loc = f.actor?.state?.location;
  $("here").textContent = hierarchy.length ? nameOf(hierarchy[hierarchy.length - 1]) : "Unknown";
  $("here-path").textContent = hierarchy.slice(0, -1).map(nameOf).join(" › ");
  const chips = $("here-chips");
  chips.replaceChildren();
  const chip = (t, cls = "") => { const c = document.createElement("span"); c.className = `chip ${cls}`; c.textContent = t; chips.appendChild(c); };
  if (loc?.armistice_zone) chip("Armistice zone", "safe");
  if (loc?.jurisdiction) chip(nameOf(loc.jurisdiction));
  else if (hierarchy.length) chip("No jurisdiction", "warn");
  const cs = f.actor?.state?.crime_stat;
  if (cs) chip(`CrimeStat ${cs}`, "warn");
}

function renderJumps() {
  const ol = $("jumps");
  ol.replaceChildren();
  if (!jumps.length) { const li = document.createElement("li"); li.className = "empty"; li.textContent = "Finished quantum jumps appear here."; ol.appendChild(li); return; }
  for (const j of jumps.slice(0, 8)) {
    const li = document.createElement("li");
    const a = document.createElement("span");
    a.textContent = `${j.from} → ${j.to}`;
    const b = document.createElement("span");
    b.textContent = `${fmtDist(j.dist)} · ${fmtDur(j.dur)}`;
    li.append(a, b);
    ol.appendChild(li);
  }
}

async function main() {
  renderJumps();
  const es = connectTelemetry({ onFrame });
  locView = initLocations(es);
}
main();
