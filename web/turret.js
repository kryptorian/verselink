// Sitting in a turret: which ship to draw. The game may leave the ship out for a gunner ("present
// when controlling a vehicle"), so the last ship it named is used, or the one the player picks.
import { ships } from "./ships/match.js";
import { inTurretSeat } from "./weapons.js";

const LAST = "scdash.lastShip", PICK = "scdash.turretShip", KEEP_MS = 12 * 3600e3;
const read = (k) => { try { const x = JSON.parse(localStorage.getItem(k) || "null"); return x && Date.now() - x.at < KEEP_MS ? x : null; } catch { return null; } };
let seen = null, savedAt = 0;

/** The vehicle to draw: the game's own, or in a turret seat without one a stand-in with only a
 *  name ({ standIn: true }). Null when there's nothing to draw. Call it with every frame. */
export function shipToDraw(f) {
  const v = f?.vehicle?.state;
  if (v) {
    const now = Date.now();
    if (v.name && (v.name !== seen || now - savedAt > 60e3)) {
      seen = v.name; savedAt = now;
      try { localStorage.setItem(LAST, JSON.stringify({ name: v.name, class_name: v.class_name, type: v.type, at: now })); } catch { /* storage off */ }
    }
    return v;
  }
  if (!inTurretSeat(f)) return null;
  const last = read(LAST), pick = read(PICK), s = pick && (!last || pick.at > last.at) ? pick : last;
  return { name: s?.name ?? "", class_name: s?.class_name ?? "", type: s?.type ?? "VEHICLE_TYPE_SPACESHIP", standIn: true, picked: s === pick && !!s };
}

/** A list to say which ship the turret is on, for when the game doesn't. */
export function shipPicker() {
  const sel = document.createElement("select");
  sel.className = "turret-ship";
  sel.setAttribute("aria-label", "Which ship is this turret on?");
  sel.append(new Option("Wrong ship? Pick it here", ""), ...ships.filter((s) => !s.concept).map((s) => new Option(s.name, s.name)));
  sel.onchange = () => { if (sel.value) localStorage.setItem(PICK, JSON.stringify({ name: sel.value, at: Date.now() })); };
  return sel;
}
