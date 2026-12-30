// A quantum jump on the map of the star system. The game gives the destination's name and how far is
// left; where that is comes from the player's own spots and planets, so your place on the line is
// that far from it, on the straight way from where the app last knew you to be.
import { bodiesIn, bodyOf, isSpace, spaceOf } from "../navview.js";

const same = (a, b) => !!a && !!b && a.trim().toLowerCase() === b.trim().toLowerCase();
const known = (p) => !!p && Math.hypot(p.x, p.y, p.z) > 2e7; // a star-system position, not a planet's own numbers

let left = null; // where this jump began: { pos }
let at = null; // where the last jump ended, until the next /showlocation: { pos (null: not known), fix }
let last = null;

/** Where the last jump took you and its direction, until the next /showlocation: { pos, way } or null. */
export const landed = (state, space) => (at?.pos && at.space === space && at.fix === state.fix?.at_ms ? { pos: at.pos, way: at.way } : null);

/** { name, left, eta, space, from, to, pos, way } while in quantum, else null. Without from or to it can't be drawn. */
export function quantumNow(state, frame, been = []) {
  const qt = frame?.vehicle?.state?.quantum_travel;
  if (qt?.state !== "QUANTUM_TRAVEL_STATE_TRAVELING") {
    if (last && frame) {
      // Stopped on the way or arrived: the place counts for a jump on from here.
      at = { pos: last.pos, fix: state.fix?.at_ms, way: last.way, space: last.space };
      last = left = null;
    }
    return null;
  }
  const f = state.fix, sys = (frame.actor?.state?.location?.hierarchy?.[0]?.display_name ?? "").split(" ")[0];
  const home = f ? spaceOf(state, bodyOf(f), been) : "", space = sys ? `Space (${sys})` : last?.space || home;
  if (at && at.fix !== f?.at_ms) at = null;
  left ??= at ? { ...at } : { pos: known(f?.pos) && same(home, space) ? f.pos : null };
  const name = qt.destination?.display_name || last?.name || "", id = qt.destination?.id;
  const spot = state.bookmarks.find((b) => known(b.pos) && same(spaceOf(state, bodyOf(b), been), space) && [name, id].some((n) => same(n, b.found) || same(n, b.name) || (b.jump && same(n, b.place) && !same(n, bodyOf(b)))));
  const to = spot?.pos ?? bodiesIn(state, space, been).find((b) => same(b.name, name))?.pos ?? null;
  const m = typeof qt.remaining_distance_m === "number" ? qt.remaining_distance_m : null, from = left.pos;
  const v = { name, left: m, eta: qt.eta_seconds ?? null, space, from, to, pos: null, way: null };
  if (from && to) {
    const d = { x: to.x - from.x, y: to.y - from.y, z: to.z - from.z }, all = Math.hypot(d.x, d.y, d.z);
    if (all > 1) {
      const p = m == null ? 0 : Math.max(0, Math.min(1, 1 - m / all));
      v.way = { x: d.x / all, y: d.y / all, z: d.z / all };
      v.pos = { x: from.x + d.x * p, y: from.y + d.y * p, z: from.z + d.z * p };
    }
  }
  return (last = v);
}
