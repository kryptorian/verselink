// The buildings of a base as plain grey blocks: one building, a set of them, a large outpost. No models, only
// where they stand and how big they are. A block as the app keeps it (nav/blocks.rs): [kind, metres east, metres
// north, width, length, height, degrees turned].
const n1 = (v) => v.toFixed(1);

/** Name, usual width, length and height, and its parts: middle x and y, width, length, height, all of the whole. */
export const KINDS = {
  building: { name: "Building", size: [20, 14, 6], parts: [[0, 0, 1, 1, 1]] },
  group: { name: "Set of buildings", size: [70, 50, 8], parts: [[-0.33, 0.28, 0.32, 0.4, 1], [0.03, 0.32, 0.26, 0.32, 0.7], [0.36, 0.2, 0.26, 0.54, 0.85], [-0.3, -0.27, 0.38, 0.36, 0.6], [0.2, -0.3, 0.5, 0.3, 0.75]] },
  outpost: { name: "Large outpost", size: [180, 130, 16], parts: [[0.33, -0.24, 0.32, 0.46, 0.05], [-0.1, 0.05, 0.4, 0.34, 0.55], [0.18, 0.2, 0.09, 0.13, 1], [-0.41, 0.3, 0.17, 0.34, 0.35], [-0.41, -0.2, 0.17, 0.44, 0.42], [-0.1, -0.36, 0.34, 0.2, 0.3], [0.38, 0.3, 0.22, 0.24, 0.32]] },
};
export const fresh = (kind, x = 0, y = 0) => [kind, x, y, ...KINDS[kind].size, 0];

const spin = (x, y, a) => [x * Math.cos(a) + y * Math.sin(a), -x * Math.sin(a) + y * Math.cos(a)];
/** The corners of a box on the ground, clockwise from its north west, in metres east and north. */
const box = (cx, cy, w, d) => [[cx - w / 2, cy + d / 2], [cx + w / 2, cy + d / 2], [cx + w / 2, cy - d / 2], [cx - w / 2, cy - d / 2]];
/** Every part of a block: its corners and height in metres. */
export function partsOf([kind, x, y, w, d, h, turn]) {
  const a = (turn * Math.PI) / 180;
  return (KINDS[kind] ?? KINDS.building).parts.map(([px, py, pw, pd, ph]) => ({ at: box(px * w, py * d, pw * w, pd * d).map(([q, r]) => { const [e, n] = spin(q, r, a); return [x + e, y + n]; }), h: ph * h }));
}
/** The corners of the whole block. */
export const outline = ([, x, y, w, d, , turn]) => box(0, 0, w, d).map(([q, r]) => { const [e, n] = spin(q, r, (turn * Math.PI) / 180); return [x + e, y + n]; });
/** How many metres across the layout is. */
export function spanOf(blocks) {
  const all = blocks.flatMap(outline);
  return Math.max(10, ...[0, 1].map((i) => Math.max(...all.map((p) => p[i])) - Math.min(...all.map((p) => p[i]))));
}

/** The blocks seen from above and a little from the front, around 0,0. `k`: pixels a metre; `turn`: where north points, in radians
 *  clockwise from up; `lean`: how much of the ground's depth shows (1: all, from straight above); `rise`: how much of the heights. Gives { svg, top, bottom, left, right }. */
export function layoutSvg(blocks, { k, turn = 0, lean = 0.6, rise = 0.8 }) {
  const ends = { top: 0, bottom: 0, left: 0, right: 0 };
  const flat = ([e, n]) => { const [x, y] = spin(e, n, turn); return [x * k, -y * k]; };
  const solid = blocks.flatMap((b, i) => partsOf(b).map((o) => ({ ...o, i }))).map(({ at, h, i }) => { const g = at.map(flat); return { i, g, h: h * k * rise, near: g.reduce((s, p) => s + p[1], 0) }; }).sort((a, b) => a.near - b.near);
  const path = (list) => `M${list.map(([x, y]) => `${n1(x)} ${n1(y)}`).join("L")}Z`;
  const svg = solid.map(({ i: which, g, h }) => {
    const low = g.map(([x, y]) => [x, y * lean]), high = low.map(([x, y]) => [x, y - h]);
    for (const [x, y] of [...low, ...high]) { ends.top = Math.min(ends.top, y); ends.bottom = Math.max(ends.bottom, y); ends.left = Math.min(ends.left, x); ends.right = Math.max(ends.right, x); }
    const walls = g.map((a, i) => {
      const j = (i + 1) % 4, b = g[j], out = [b[1] - a[1], a[0] - b[0]], l = Math.hypot(...out) || 1; // clockwise on the screen: this points outwards
      if (out[1] / l < 0.01) return "";
      const light = Math.round(104 + 26 * (-out[0] / l));
      return `<path d="${path([low[i], low[j], high[j], high[i]])}" fill="rgb(${light - 6},${light},${light + 5})"/>`;
    }).join("");
    return `<g data-b="${which}">${walls}<path d="${path(high)}" class="bl-roof"/></g>`;
  }).join("");
  return { svg, ...ends };
}
