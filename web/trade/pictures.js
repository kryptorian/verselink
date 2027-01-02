// The pictures of the Trade page: every commodity has its own, planets and moons theirs, and a place at a jump
// point shows the jump hole as the Exploration map draws it. All our own.
import { gateArt } from "../trip/solids.js";
import { coloursOf } from "../trip/systems.js";
import { TINTS } from "./tints.js";

const slug = (name) => name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const ALIAS = { "fresh-food": "food", "medical-supplies": "medical", "carbon-silk": "carbonsilk", "construction-materials": "construction" };
const WORLDS = ["hurston", "microtech", "arccorp", "crusader", "pyro-i", "monox", "bloom", "pyro-iv", "pyro-v", "terminus", "daymar", "yela", "cellin", "wala", "lyria", "euterpe", "calliope", "clio", "aberdeen", "arial", "ita", "magda", "ignis", "vatra", "fairo", "delamar"];

const of = (name) => { const s = slug(name); return TINTS[ALIAS[s] ?? s] ? ALIAS[s] ?? s : "crate"; };
/** The picture of a commodity; one that is newer than this app gets a plain container. */
export const goodArt = (name) => `art/${of(name)}.webp`;
/** Its colour, for the containers in the hold. */
export const tint = (name) => TINTS[of(name)] ?? TINTS.crate;

const flat = { to: (x, y, z) => ({ x: x * 0.86 + y * 0.5, y: z * 0.8 + (y * 0.86 - x * 0.5) * 0.6, d: 0 }) };
let gates = 0;
function gate(place, cls) {
  const svg = gateArt(`${place.name} ${place.system}`, 78, flat, coloursOf(place.system).gate, `jh${gates++}`, 0.06);
  return `<svg class="td-gate ${cls}" viewBox="-100 -100 200 200" aria-hidden="true">${svg}</svg>`;
}
/** Where a place is: its moon, its planet, its jump hole, or a station by itself. */
export function worldArt(place, cls = "") {
  if (place.gate) return gate(place, `gate ${cls}`);
  const w = [place.moon, place.planet].filter(Boolean).map(slug).find((s) => WORLDS.includes(s));
  return `<img class="${cls}" src="art/${w ?? (place.planet || place.moon ? "moon" : "station")}.webp" alt="" loading="lazy">`;
}
