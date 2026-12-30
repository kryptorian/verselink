// The inside of an asteroid area or a nebula on the space map: they are huge, so once you're close to
// a place in one, its rocks or clouds fill the background. They lie still in space: as you fly or drag
// they pass by, and zooming in brings up ever smaller ones. Made up, only to show where you are.
import { nebulaColours } from "./artwork.js";
import { paintRock } from "./solids.js";

const smooth = (a, b, x) => { const t = Math.max(0, Math.min(1, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
/** The same numbers from 0 to 1 every time for one square of one area. */
function dice(...n) {
  let h = 2166136261;
  for (const x of n) h = Math.imul(h ^ (x | 0), 16777619) ^ (h >>> 13);
  return () => { h = Math.imul(h ^ (h >>> 15), 2246822519); h = Math.imul(h ^ (h >>> 13), 3266489917); return ((h ^= h >>> 16) >>> 0) / 4294967296; };
}

/** How far the view `v` reaches over the plane from its middle, in metres along x and y. */
export function spread(v) {
  const c = [v.cam.plane(v.W / 2, v.H / 2), v.cam.plane(v.W / 2, -v.H / 2)];
  return ["x", "y"].map((a) => Math.max(...c.map((p) => Math.abs(p[a]))) / v.k);
}
/** Calls `put(rnd, x, y, side, seen)` for every square around the view, in sizes from `least` to
 *  eight times that on screen, a bit over or under the plane; `seen` fades a size in and out while zooming. */
function squares(v, area, least, put) {
  const low = Math.ceil(Math.log2(least / v.k)), [ex, ey] = spread(v), mx = v.x - area.pos.x, my = v.y - area.pos.y;
  for (let n = low + 2; n >= low; n--) {
    const m = 2 ** n, side = m * v.k, seen = smooth(least, least * 1.8, side) * (1 - smooth(least * 4, least * 8, side));
    if (seen < 0.02) continue;
    for (let i = Math.floor((mx - ex) / m) - 1; (i - 1) * m < mx + ex; i++) {
      for (let j = Math.floor((my + ey) / m) + 1; (j + 2) * m > my - ey; j--) {
        const rnd = dice(area.id, n, i, j), x = (i + rnd()) * m, y = (j + rnd()) * m;
        const q = v.cam.to(x - mx, y - my, (rnd() - 0.5) * m), sx = v.W / 2 + q.x * v.k, sy = v.H / 2 - q.y * v.k;
        if (sx < -side || sy < -side || sx > v.W + side || sy > v.H + side) continue;
        // Thinner towards the edge, nothing outside.
        if (area.inside ? !area.inside(x, y) : rnd() < smooth(0.7, 1, Math.hypot(x, y) / area.size)) continue;
        put(rnd, sx, sy, side, seen);
      }
    }
  }
}

/** Paints these areas ({ id, name, kind, pos, size, alpha }) on the canvas `c`; `v`: the view: its middle
 *  x, y in metres, W and H in pixels, k pixels per metre, how it looks at it (`cam`, camera.js), the way to
 *  the star (`sun`) and the star system's colours (systems.js). */
export function paintFields(c, v, areas) {
  c.clearRect(0, 0, v.W, v.H);
  fill(c, v, areas);
}
function fill(c, v, areas) {
  for (const a of areas) {
    if (a.kind === "nebula") {
      const colours = nebulaColours(`${a.id}${a.name}`, v.colours.nebula);
      squares(v, a, 260, (rnd, x, y, side, seen) => {
        const r = side * (0.55 + rnd() * 0.45), g = c.createRadialGradient(x, y, 0, x, y, r), col = colours[rnd() > 0.5 ? 1 : 0];
        g.addColorStop(0, `${col}66`); g.addColorStop(0.45, `${col}2b`); g.addColorStop(1, `${col}00`);
        c.globalAlpha = a.alpha * seen * (0.5 + rnd() * 0.5);
        c.fillStyle = g;
        c.fillRect(x - r, y - r, 2 * r, 2 * r);
      });
      continue;
    }
    c.lineWidth = 0.5;
    squares(v, a, a.inside ? 30 : 52, (rnd, x, y, side, seen) => {
      const r = side * (0.025 + 0.11 * rnd() ** 3);
      if (r < (a.inside ? 0.5 : 0.7)) return;
      c.globalAlpha = a.alpha * seen * (r < 4 ? 0.62 : 0.8);
      if (r >= 2.5) { paintRock(c, Math.floor(rnd() * 32), x, y, r, v.cam, v.sun); return; }
      c.fillStyle = "#8d7a66"; c.beginPath(); c.arc(x, y, r, 0, 7); c.fill();
    });
  }
  c.globalAlpha = 1;
}

/** What the painted dabs [x, y, radius, kind] say is at a place: the one on top counts. */
export function fieldAt(dabs, p) {
  for (let i = dabs.length - 1; i >= 0; i--) { const d = dabs[i]; if ((p.x - d[0]) ** 2 + (p.y - d[1]) ** 2 < d[2] ** 2) return d[3]; }
  return "";
}

let layers = null;
/** Fields in the shape the player painted: tinted with an edge, full of clouds and rocks. */
export function paintDabs(c, v, dabs) {
  const at = (d) => { const q = v.cam.to(d[0] - v.x, d[1] - v.y); return [v.W / 2 + q.x * v.k, v.H / 2 - q.y * v.k]; };
  const near = dabs.filter((d) => { const r = d[2] * v.k + 40, [x, y] = at(d); return x > -r && y > -r && x < v.W + r && y < v.H + r; });
  if (!near.length) return;
  layers ??= [0, 1].map(() => document.createElement("canvas"));
  for (const [i, [kind, colour]] of [["nebula", v.colours.tint], ["asteroids", "#c9ab7c"]].entries()) {
    if (!near.some((d) => d[3] === kind)) continue;
    const [shape, edge] = layers.map((l) => { l.width = Math.round(v.W); l.height = Math.round(v.H); return l.getContext("2d"); });
    shape.fillStyle = colour;
    for (const d of near) {
      shape.globalCompositeOperation = d[3] === kind ? "source-over" : "destination-out";
      // From far off still a point to see.
      shape.setTransform(...v.cam.matrix, ...at(d));
      shape.beginPath(); shape.arc(0, 0, d[3] === kind ? Math.max(2.5, d[2] * v.k) : d[2] * v.k, 0, 7); shape.fill();
    }
    shape.setTransform(1, 0, 0, 1, 0, 0);
    for (let a = 0; a < 8; a++) edge.drawImage(layers[0], Math.cos((a * Math.PI) / 4) * 1.4, Math.sin((a * Math.PI) / 4) * 1.4);
    edge.globalCompositeOperation = "destination-out"; edge.drawImage(layers[0], 0, 0);
    c.globalAlpha = 0.13; c.drawImage(layers[0], 0, 0, v.W, v.H);
    c.globalAlpha = 0.6; c.drawImage(layers[1], 0, 0, v.W, v.H);
    fill(c, v, [{ id: 7 + i, name: kind, kind, pos: { x: 0, y: 0 }, alpha: 1, inside: (x, y) => fieldAt(near, { x, y }) === kind }]);
  }
}
