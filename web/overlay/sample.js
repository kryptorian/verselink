// Made-up flights in space for the previews on the Overlays page, so the space views can be seen without the game.
import { seenFrom } from "../shipdisc.js";

const D = Math.PI / 180, SPACE = "Space (Nyx)", ME = { x: 6.4e9, y: -3.8e9, z: 0 };
// Degrees round and up as seen from the first ship, and how far: metres.
const at = (round, up, d) => ({ x: ME.x + d * Math.cos(up * D) * Math.cos(round * D), y: ME.y - d * Math.cos(up * D) * Math.sin(round * D), z: ME.z + d * Math.sin(up * D) });
const PLACES = [["My wreck", "wreck", 55, 28, 6.3e7], ["Levski", "rockstation", -20, -14, 9e6], ["Station Delta", "station", 165, 16, 3e7], ["Ice field", "asteroids", -100, -20, 3e8], ["Pyro Gateway", "gate", 110, 8, 9e9]];
// Where the nose points in turn: the waypoint to the side and above, behind and below, straight ahead.
const NOSES = [[0, 0], [195, 48], [55, 28]];

/** The app's location state for look `n` (0 to 2, and 3: still finding your direction), as /api/nav gives it. */
export function sampleSpace(n) {
  const learn = n % 4 === 3, [round, tip] = NOSES[(n % 4) % NOSES.length], less = (p) => ({ x: p.x - ME.x, y: p.y - ME.y, z: p.z - ME.z });
  const nose = less(at(round, tip, 1)), up = less(at(round, tip + 90, 1)), me = { pos: ME, local: ME, body: SPACE, body_key: SPACE, frame: SPACE, path: ["Nyx"], at_ms: Date.now() };
  const spots = PLACES.map(([name, kind, r, u, d], i) => { const pos = at(r, u, d); return { id: i + 1, name, kind, pos, local: pos, body: SPACE, body_key: SPACE, frame: SPACE, path: ["Nyx"] }; });
  const gap = less(spots[0].pos), v = seenFrom(nose, up, gap), d = PLACES[0][4];
  const planet = (r, m) => { const p = at(r, 0, m); return { cx: p.x, cy: p.y, r_m: 1e6 }; };
  return {
    target: 1, fix: me, prev: null, bookmarks: [...spots, ...["Nyx I", "Nyx II"].map((name, i) => { const pos = at([-60, 80][i], 0, [2e8, 2e9][i]); return { id: 20 + i, name: `Camp ${i + 1}`, kind: "base", pos, local: null, body: name, body_key: name, frame: name, path: ["Nyx"] }; })],
    guidance: { distance_m: d }, spins: {}, spin_detail: { "Nyx I": planet(-60, 2e8), "Nyx II": planet(80, 2e9) }, been: [], kinds: { "Nyx I": "planet", "Nyx II": "planet" },
    aim: learn ? { step: 1, missed: false, off: null, right: null, up: null, way: null, up_way: null, to: { x: gap.x / d, y: gap.y / d, z: gap.z / d }, from_m: 9e7, at_ms: me.at_ms } : { step: 0, off: Math.acos(Math.max(-1, Math.min(1, v.ahead))) / D, right: Math.atan2(v.x, v.ahead) / D, up: Math.asin(v.y) / D, way: nose, up_way: up, to: { x: gap.x / d, y: gap.y / d, z: gap.z / d }, from_m: 9e7, at_ms: me.at_ms },
    sky: { space: SPACE, pos: ME, way: learn ? null : nose, m: 0, speed: 180, side_m: 0, after_m: 0, bent: null, rough: false, g: 1, path: [less({ x: 2 * ME.x - nose.x * 4e6, y: 2 * ME.y - nose.y * 4e6, z: -nose.z * 4e6 })] },
  };
}
export const SAMPLE_FRAME = { vehicle: { state: { flight: { instruments: { speed: 180 } } } }, actor: { state: { location: { hierarchy: [{ id: "Nyx", display_name: "Nyx" }] } } } };
