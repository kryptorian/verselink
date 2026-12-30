// Quantum fuel range: learned from your own jumps (fuel used per Gm, per ship), because the
// game reports only the fuel level, not the drive's consumption. Kept in this browser only.

const KEY = "scdash.qtRange";
const load = () => { try { return JSON.parse(localStorage.getItem(KEY) || "{}"); } catch { return {}; } };
let data = load();
let jump = null; // { ship, fuel0, fuelNow, dist }

/** Feed every frame: ship name, traveling?, quantum fuel 0..1, the jump's distance in m (largest remaining seen). */
export function seeFuel({ ship, traveling, fuel, dist }) {
  if (!ship || fuel == null) return;
  if (traveling) {
    if (!jump || jump.ship !== ship) jump = { ship, fuel0: fuel, fuelNow: fuel, dist: 0 };
    jump.fuelNow = fuel;
    jump.dist = Math.max(jump.dist, dist ?? 0);
    return;
  }
  if (jump) {
    const used = jump.fuel0 - Math.min(jump.fuelNow, fuel);
    const gm = jump.dist / 1e9;
    if (used > 0.001 && gm > 0.2) {
      const d = (data[ship] ??= { rates: [], jumps: [] });
      d.rates = [...d.rates, gm / used].slice(-6); // Gm per full tank
      d.jumps = [...d.jumps, gm].slice(-10);
      localStorage.setItem(KEY, JSON.stringify(data));
    }
    jump = null;
  }
}

const avg = (a) => a.reduce((x, y) => x + y, 0) / a.length;

/** Range left on this fuel, or null until a jump of this ship has been measured. */
export function fuelRange(ship, fuel) {
  const d = data[ship];
  if (!d?.rates?.length || fuel == null) return null;
  const gm = avg(d.rates) * fuel;
  const per = avg(d.jumps);
  return { gm, jumps: per > 0 ? Math.floor(gm / per) : null, perJump: per };
}

/** "72% · about 480 Gm · about 15 jumps like your last ones" */
export function fuelText(ship, fuel) {
  if (fuel == null) return "—";
  const r = fuelRange(ship, fuel);
  const pct = `${Math.round(fuel * 100)}%`;
  if (!r) return `${pct} · range shows after your first jump`;
  const gm = r.gm >= 100 ? Math.round(r.gm) : r.gm.toFixed(1);
  return `${pct} · ≈ ${gm} Gm${r.jumps != null ? ` · ≈ ${r.jumps} jump${r.jumps === 1 ? "" : "s"} (avg ${r.perJump.toFixed(1)} Gm)` : ""}`;
}
export const fuelLow = (ship, fuel) => { const r = fuelRange(ship, fuel); return r ? r.jumps != null && r.jumps < 1 : fuel != null && fuel < 0.1; };
