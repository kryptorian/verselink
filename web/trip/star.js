// The star in the middle of the space map: a point of light from afar, and close up a sun with a boiling surface,
// spots, a darker rim and rays around it. Drawn here from noise in the colours of its system (systems.js).
import { dice } from "./artwork.js";
import { starColours } from "./systems.js";

/** The star's radius in metres. The game doesn't tell it; small, so it leaves room in a small star system too. */
export const STAR_R = 1.5e8;
const S = 560; // pixels across the surface
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const made = new Map();

function noise(seed) {
  const rnd = dice(seed), t = Float32Array.from({ length: 4096 }, rnd), at = (x, y, z) => t[((x * 73) ^ (y * 179) ^ (z * 283)) & 4095], s = (f) => f * f * (3 - 2 * f);
  return (x, y, z) => {
    const i = Math.floor(x), j = Math.floor(y), k = Math.floor(z), u = s(x - i), v = s(y - j), w = s(z - k), l = (a, b, f) => a + (b - a) * f;
    return l(l(l(at(i, j, k), at(i + 1, j, k), u), l(at(i, j + 1, k), at(i + 1, j + 1, k), u), v), l(l(at(i, j, k + 1), at(i + 1, j, k + 1), u), l(at(i, j + 1, k + 1), at(i + 1, j + 1, k + 1), u), v), w);
  };
}
/** The surface, and the rays around it. */
function pictures(system) {
  if (made.has(system)) return made.get(system);
  const [canvas, rays] = [S, 512].map((n) => Object.assign(document.createElement("canvas"), { width: n, height: n })), c = canvas.getContext("2d"), img = c.createImageData(S, S), n = noise(system), ramp = starColours(system).map(rgb);
  for (let y = 0; y < S; y++) for (let x = 0; x < S; x++) {
    const u = ((x + 0.5) / S) * 2 - 1, v = ((y + 0.5) / S) * 2 - 1, q = u * u + v * v;
    if (q > 1) continue;
    const m = Math.sqrt(1 - q), p = [u + 9, v + 9, m + 9];
    const big = n(p[0] * 3, p[1] * 3, p[2] * 3), bend = (big - 0.5) * 1.2, at = (f) => n(p[0] * f + bend, p[1] * f - bend, p[2] * f);
    const cells = 1 - Math.abs(at(30) * 2 - 1), fine = at(62), threads = 1 - Math.abs(at(9) * 2 - 1);
    let h = 0.34 + 0.3 * cells + 0.16 * fine + 0.34 * (threads ** 3) + 0.25 * (big - 0.5);
    const spot = n(p[0] * 5 + 40, p[1] * 7, p[2] * 5); // a few dark spots near its middle
    if (spot > 0.8 && Math.abs(v) < 0.6) h -= (spot - 0.8) * 5;
    h = Math.max(0, Math.min(1, h * (0.42 + 0.72 * m ** 0.55))) * (ramp.length - 1);
    const i = Math.min(ramp.length - 2, Math.floor(h)), f = h - i, o = (y * S + x) * 4;
    for (let k = 0; k < 3; k++) img.data[o + k] = ramp[i][k] + (ramp[i + 1][k] - ramp[i][k]) * f;
    img.data[o + 3] = 255 * Math.min(1, ((1 - Math.sqrt(q)) * S) / 3);
  }
  c.putImageData(img, 0, 0);
  const r = rays.getContext("2d"), rnd = dice(`${system} rays`);
  r.translate(256, 256);
  for (let i = 0; i < 260; i++) {
    const a = rnd() * 6.283, long = 135 + 118 * rnd() ** 2.2, wide = 0.012 + rnd() * 0.05, g = r.createRadialGradient(0, 0, 110, 0, 0, long);
    g.addColorStop(0, `rgba(${ramp.at(-2)}, .13)`); g.addColorStop(1, `rgba(${ramp.at(-2)}, 0)`);
    r.fillStyle = g; r.beginPath(); r.moveTo(Math.cos(a - wide) * 110, Math.sin(a - wide) * 110); r.lineTo(Math.cos(a) * long, Math.sin(a) * long); r.lineTo(Math.cos(a + wide) * 110, Math.sin(a + wide) * 110); r.fill();
  }
  made.set(system, { canvas, rays });
  return made.get(system);
}

/** Paints it at x, y with the radius r, all in pixels. */
export function paintStar(c, { x, y, r, system }) {
  const [, deep, mid, hi] = starColours(system), round = Math.max(19, r * (r < 30 ? 3.6 : 2.3)), close = Math.max(0, Math.min(1, (r - 9) / 14)), g = c.createRadialGradient(x, y, Math.max(0, r * 0.7), x, y, round);
  g.addColorStop(0, `rgba(${rgb(mid)}, .85)`); g.addColorStop(0.22, `rgba(${rgb(deep)}, .34)`); g.addColorStop(0.55, `rgba(${rgb(deep)}, .1)`); g.addColorStop(1, `rgba(${rgb(deep)}, 0)`);
  c.globalAlpha = 1; c.fillStyle = g; c.fillRect(x - round, y - round, round * 2, round * 2);
  if (close < 1) { const d = c.createRadialGradient(x, y, 0, x, y, r); d.addColorStop(0, "#fff"); d.addColorStop(0.5, hi); d.addColorStop(0.85, mid); d.addColorStop(1, `rgba(${rgb(mid)}, 0)`); c.fillStyle = d; c.beginPath(); c.arc(x, y, r, 0, 7); c.fill(); }
  if (!close) return;
  const p = pictures(system), k = (r * 256) / 128;
  c.globalAlpha = close; c.drawImage(p.rays, x - k, y - k, k * 2, k * 2); c.drawImage(p.canvas, x - r, y - r, r * 2, r * 2); c.globalAlpha = 1;
}
