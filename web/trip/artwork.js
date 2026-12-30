// Our own small drawings for the map of a star system: planets as little globes, stations and
// asteroid areas. Far out they are an icon or an outline; the closer you zoom, the more they show.
// They stand for what is there, they don't copy how it looks in the game.

/** Always the same picture for the same thing: numbers from 0 to 1 out of its name. */
export function dice(text) {
  let h = 2166136261;
  for (const c of String(text)) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  return () => { h = Math.imul(h ^ (h >>> 15), 2246822519); h = Math.imul(h ^ (h >>> 13), 3266489917); return ((h ^= h >>> 16) >>> 0) / 4294967296; };
}
const n1 = (v) => v.toFixed(1);

const COLOURS = ["#5cc8ff", "#e0a35c", "#7fd6a4", "#b79bff", "#e2795f", "#d8d2c0", "#6fe0d6", "#e6c868"];
const LOOKS = { Hurston: "#c99a5b", Crusader: "#f0b48c", ArcCorp: "#d9694a", microTech: "#a8dcf5", Daymar: "#d8b27a", Cellin: "#a9b0b8", Yela: "#bfe3ee", Aberdeen: "#d6c15a", Arial: "#d88a5a", Magda: "#a08f7a", Ita: "#b7a48c", Lyria: "#a7c9dc", Wala: "#8ea39a", Calliope: "#c8dbe4", Clio: "#9fc4d6", Euterpe: "#dbe8ee" };
export const planetColour = (name) => LOOKS[name] ?? COLOURS[Math.floor(dice(name)() * COLOURS.length)];

const MOONS = ["Arial", "Aberdeen", "Magda", "Ita", "Cellin", "Daymar", "Yela", "Lyria", "Wala", "Calliope", "Clio", "Euterpe", "Ignis", "Vatra", "Adir", "Fairo", "Fuego", "Vuur"];
export const isMoon = (name) => MOONS.includes(name);

/** A globe of radius `r` around 0,0; `sun`: the direction the light comes from, in radians. */
export function globeArt(name, r, sun, id) {
  const col = planetColour(name), rnd = dice(name), key = `${id}-${name.replace(/\W/g, "")}`;
  const lx = Math.cos(sun), ly = Math.sin(sun), tilt = -12 - rnd() * 14;
  const lines = [-0.5, 0, 0.5].map((k) => { const y = k * r, w = Math.sqrt(1 - k * k) * r; return `M${n1(-w)} ${n1(y)}A${n1(w)} ${n1(w * 0.28)} 0 0 0 ${n1(w)} ${n1(y)}`; }).join("")
    + (r < 9 ? "" : [0.35, 0.8].map((k) => `M0 ${n1(-r)}A${n1(r * k)} ${n1(r)} 0 0 0 0 ${n1(r)}M0 ${n1(-r)}A${n1(r * k)} ${n1(r)} 0 0 1 0 ${n1(r)}`).join(""));
  // Closer up: bands and patches of a made-up surface.
  const land = r < 15 ? "" : Array.from({ length: 9 }, () => {
    const a = rnd() * 6.28, d = Math.sqrt(rnd()) * r * 0.85, w = r * (0.12 + rnd() * 0.28);
    return `<ellipse cx="${n1(Math.cos(a) * d)}" cy="${n1(Math.sin(a) * d)}" rx="${n1(w)}" ry="${n1(w * (0.25 + rnd() * 0.3))}" fill="${rnd() > 0.5 ? "#fff" : "#04101c"}" opacity="${(0.08 + rnd() * 0.12).toFixed(2)}"/>`;
  }).join("");
  return `<defs><radialGradient id="${key}" cx="${n1(50 + lx * 28)}%" cy="${n1(50 + ly * 28)}%" r="78%"><stop offset="0" stop-color="#fff" stop-opacity=".95"/><stop offset=".22" stop-color="${col}"/><stop offset=".62" stop-color="${col}" stop-opacity=".55"/><stop offset="1" stop-color="#04101c"/></radialGradient><clipPath id="${key}c"><circle r="${n1(r)}"/></clipPath></defs>
    <circle r="${n1(r * 1.28)}" fill="${col}" opacity=".13"/><circle r="${n1(r)}" fill="#04101c"/><circle r="${n1(r)}" fill="url(#${key})"/>
    <g clip-path="url(#${key}c)" transform="rotate(${n1(tilt)})">${land}<path d="${lines}" fill="none" stroke="#04101c" stroke-opacity=".45" stroke-width="${r < 9 ? 0.5 : 0.9}"/></g>
    <circle r="${n1(r)}" fill="none" stroke="${col}" stroke-width="${r < 9 ? 0.6 : 1}" class="cm-body-edge"/>`;
}

/** A station built into an asteroid: a rock with a dock and a tower. */
export function rockStationArt(r, col) {
  const thin = (w) => n1((w * 12) / r);
  return `<g transform="scale(${(r / 12).toFixed(3)})" fill="#12283a" stroke="${col}" stroke-width="${thin(r < 7 ? 0.9 : 1.3)}" stroke-linejoin="round"><path d="M-2.400 -5V-9H2.400V-5M0 -9V-12" fill="#07121d"/><path d="M-10.500 1L-8 -4.500L-2 -6L4.500 -5.500L10 -1.500L10.500 4L6 9.500L-2 10.500L-8.500 7.500Z"/>${r < 7 ? "" : `<path d="M-3.500 0.500h7.500v4.500h-7.500z" fill="${col}" stroke="none"/>`}</g>`;
}

/** A station about `r` across from its middle; under 11 only its outline. */
export function stationArt(name, r, col) {
  const rnd = dice(name), k = r / 40, arms = 4 + 2 * Math.floor(rnd() * 2);
  const turn = (i, n, inner) => `<g transform="rotate(${n1((360 / n) * i)})">${inner}</g>`;
  if (r < 11) {
    return `<g fill="#07121d" stroke="${col}" stroke-width="${r < 7 ? 0.9 : 1.3}" stroke-linejoin="round"><circle r="${n1(r * 0.72)}"/>${[0, 1, 2, 3].map((i) => turn(i, 4, `<path d="M0 ${n1(-r * 0.3)}V${n1(-r)}"/>`)).join("")}<circle r="${n1(r * 0.3)}" fill="${col}"/></g>`;
  }
  const full = r >= 20;
  const pads = [0, 1, 2, 3].map((i) => turn(i + 0.5, 4, `<path d="M-1.6 -27V-34M1.6 -27V-34" /><path d="M-5.5 -40h11l1.6 3v3.6h-14.2v-3.6z" fill="#12283a"/>${full ? `<path d="M-3 -37.6h6M-3 -35.6h6" stroke-width=".6"/><circle cx="0" cy="-41.6" r=".9" fill="#5ff0a0" stroke="none"/>` : ""}`)).join("");
  const modules = Array.from({ length: arms }, (_, i) => turn(i, arms, `<path d="M-2.2 -10V-22h4.4V-10z" fill="#12283a"/><path d="M-6 -29h12l1.4 4.5L6 -20h-12l-1.4 -4.5z" fill="${i % 2 ? "#173247" : "#1d3f57"}"/>${full ? `<path d="M-4.4 -26.4h1.6M-1 -26.4h1.6M2.4 -26.4h1.6M-3.2 -23h1.6M1 -23h1.6" stroke="#ffe2a0" stroke-width="1"/><path d="M-6 -24.5h12" stroke-width=".4" opacity=".7"/>` : ""}`)).join("");
  return `<g transform="scale(${k.toFixed(3)}) rotate(${n1(rnd() * 30)})" stroke="${col}" stroke-width="${full ? 0.9 : 1.6}" fill="none" stroke-linejoin="round">
    <circle r="24.5" stroke-width="${full ? 5 : 4}" stroke="#173247"/><circle r="27.2"/><circle r="21.8"/>
    ${full ? `<circle r="24.5" stroke="#ffe2a0" stroke-width=".8" stroke-dasharray="1.4 3.2" opacity=".85"/>` : ""}
    ${pads}${modules}<circle r="10" fill="#1d3f57"/><circle r="6.4" fill="#0b1b29"/>${full ? `<path d="M-4.5 0h9M0 -4.5v9" stroke-width=".7"/><circle r="8.2" stroke-width=".5" stroke-dasharray="2 1.4"/>` : ""}<circle r="2.4" fill="${col}" stroke="none"/></g>`;
}

/** Two colours for a nebula, from those of its star system (systems.js). */
export const nebulaColours = (name, sets) => sets[Math.floor(dice(name)() * sets.length)];
const ROCKS = ["#8d7a66", "#a08a70", "#75675a", "#b39a7c"];

/** A nebula reaching `r` around a spot: clouds in two colours; closer up more of them, with young stars.
 *  `sets`: the colours of its star system, `cam`: how you look at it (camera.js). */
export function nebulaArt(name, r, id, sets, cam) {
  const rnd = dice(name), key = `${id}-n${name.replace(/\W/g, "")}`, [a, b] = nebulaColours(name, sets), full = r >= 40;
  const cloud = (i) => {
    const w = rnd() * 6.283, d = r * (i ? 0.2 + rnd() * 0.4 : 0), s = r * (i ? 0.35 + rnd() * 0.3 : 0.75);
    const q = cam.to(Math.cos(w) * d, -Math.sin(w) * d, Math.sin(i * 2.4 + 1) * d);
    return `<ellipse cx="${n1(q.x)}" cy="${n1(-q.y)}" rx="${n1(s)}" ry="${n1(s * (0.5 + rnd() * 0.35))}" transform="rotate(${n1(rnd() * 180)})" fill="url(#${key}${i % 2 ? "b" : "a"})"/>`;
  };
  const star = () => { const w = rnd() * 6.283, d = Math.sqrt(rnd()) * r * 0.75; const q = cam.to(Math.cos(w) * d, -Math.sin(w) * d, Math.sin(w * 7) * r * 0.4); return `<circle cx="${n1(q.x)}" cy="${n1(-q.y)}" r="${(0.6 + rnd() * 1.3).toFixed(2)}"/>`; };
  const colour = (k, c) => `<radialGradient id="${key}${k}"><stop offset="0" stop-color="#fff" stop-opacity=".5"/><stop offset=".25" stop-color="${c}" stop-opacity=".5"/><stop offset="1" stop-color="${c}" stop-opacity="0"/></radialGradient>`;
  return `<defs>${colour("a", a)}${colour("b", b)}</defs>${Array.from({ length: full ? 9 : 4 }, (_, i) => cloud(i)).join("")}${full ? `<g fill="#fff">${Array.from({ length: 16 }, star).join("")}</g>` : ""}`;
}

/** An asteroid area reaching `r` around a spot, from afar: its outline with a few rocks. Closer up: solids.js. */
export function asteroidArt(name, r) {
  const rnd = dice(name), rocks = Array.from({ length: 6 }, () => {
    const a = rnd() * 6.283, d = r * (0.55 + rnd() * 0.35), size = r * (0.08 + rnd() * 0.08) + 0.4;
    const shape = Array.from({ length: 6 }, (_, j) => { const w = (j / 6) * 6.283, q = size * (0.72 + rnd() * 0.42); return `${j ? "L" : "M"}${n1(Math.cos(w) * q)} ${n1(Math.sin(w) * q * 0.86)}`; }).join("") + "Z";
    return `<path d="${shape}" transform="translate(${n1(Math.cos(a) * d)} ${n1(Math.sin(a) * d)})" fill="${ROCKS[Math.floor(rnd() * 4)]}" stroke="#e2cfae" stroke-width=".5" stroke-opacity=".75" stroke-linejoin="round"/>`;
  }).join("");
  return `<circle r="${n1(r)}" fill="#c9a27a" fill-opacity=".1" stroke="#c9a27a" stroke-width="1" stroke-opacity=".7" stroke-dasharray="2 2.5"/>${rocks}`;
}
