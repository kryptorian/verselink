// A cave in 3D: every /showlocation inside is a place on the way, as deep below the entrance as it
// is, and the places are joined by tunnels. How wide the tunnels are and what the rock looks like is
// made up; where they go and how deep is what the player's positions gave. Our own drawing.
import { makeScene } from "./scene.js";
import { noise } from "./relief.js";
import { far, n1 } from "./chartkit.js";

const VERT = `in vec3 at; in vec3 up; in vec4 col; uniform mat4 view; out vec3 p, n; out vec4 c;
void main() { p = at; n = up; c = col; gl_Position = view * vec4(at, 1.); }`;
// col: the rock's colour and how the light falls off; kind 0: rock, 1: the path, 2: the ground above.
const FRAG = `in vec3 p, n; in vec4 c; uniform vec3 eye; uniform float kind, gap; out vec4 o;
void main() {
  if (kind > 1.5) { vec2 g = abs(fract(p.xz / gap + .5) - .5) / fwidth(p.xz / gap); float l = 1. - smoothstep(0., 1.2, min(g.x, g.y)), f = 1. - smoothstep(.5, 1.35, length(p.xz)); float a = (l * .4 + .05) * f * c.a; o = vec4(vec3(.25, .8, .9) * a, a); return; }
  if (kind > .5) { o = vec4(c.rgb, 1.); return; }
  vec3 N = normalize(n), S = normalize(vec3(-.4, .8, .35)), E = normalize(eye - p);
  float light = .24 + .7 * abs(dot(N, S)) + .3 * pow(1. - abs(dot(N, E)), 2.);
  float l = p.y / c.a, band = 1. - .3 * (1. - smoothstep(0., 1.2, abs(fract(l + .5) - .5) / fwidth(l)));
  o = vec4(c.rgb * light * band, 1.);
}`;
const AROUND = 30; // points around a tunnel
const DEPTH = [[0, 176, 146, 104], [0.35, 150, 106, 84], [0.7, 104, 82, 112], [1, 62, 78, 138]];
function rock(t) { const i = Math.max(1, DEPTH.findIndex((r) => r[0] >= t)), a = DEPTH[i - 1], b = DEPTH[i], k = (t - a[0]) / (b[0] - a[0]); return [1, 2, 3].map((n) => (a[n] + (b[n] - a[n]) * k) / 255); }
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], add = (a, b, k = 1) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], len = (a) => Math.hypot(...a), unit = (a) => { const l = len(a) || 1; return a.map((v) => v / l); };
const SNAP = 8; // metres: back at a place you were at already

/** Cuts a way where it leads back to a place along passages that are there already, so walking back
 *  makes no second tunnel; a real way round, much shorter than those, stays. */
function back() {
  const links = new Map(), link = (a, b, d) => { for (const [x, y] of [[a, b], [b, a]]) links.set(x, [...(links.get(x) ?? []), [y, d]]); };
  const between = (a, b) => {
    const best = new Map([[a, 0]]), todo = [a];
    while (todo.length) { const x = todo.shift(); for (const [y, d] of links.get(x) ?? []) { const t = best.get(x) + d; if (t < (best.get(y) ?? Infinity)) { best.set(y, t); todo.push(y); } } }
    return best.get(b) ?? Infinity;
  };
  return (line) => {
    const out = [[line[0]]];
    for (let i = 1; i < line.length; i++) {
      const a = line[i - 1], b = line[i], d = len(sub(a.at, b.at));
      if (between(a, b) * 0.4 < d) { out.push([b]); continue; }
      link(a, b, d); out.at(-1).push(b);
    }
    return out.filter((l, i) => l.length > 1 || !i);
  };
}

/** A cave's ways as metres east, up and south of its middle; places next to each other become one. */
function plan({ ways, mouths }, radius) {
  const [la, lo] = ways[0][0], all = [];
  const lines = ways.map((w, n) => w.map(([lat, lon, deep], i) => {
    const p = [(lon - lo) * Math.cos(la) * radius, -deep, -(lat - la) * radius];
    const same = all.find((q) => len(sub(q.at, p)) < SNAP);
    if (same) return same;
    const q = { at: p, deep, mouth: !i && mouths[n], near: 1e9 };
    all.push(q);
    return q;
  }).filter((q, i, l) => q !== l[i - 1])).flatMap(back());
  for (const q of all) q.near = Math.min(...all.filter((o) => o !== q).map((o) => len(sub(o.at, q.at))));
  return { all, lines };
}

/** A curve through the places, with bends a passage might have. */
function along(line, seed) {
  if (line.length < 2) return [];
  const out = [], at = (i) => line[Math.max(0, Math.min(line.length - 1, i))].at;
  for (let i = 0; i < line.length - 1; i++) {
    const a = at(i - 1), b = at(i), c = at(i + 1), d = at(i + 2), l = len(sub(c, b)), n = Math.max(6, Math.min(120, Math.ceil(l / 1.8)));
    for (let k = i ? 1 : 0; k <= n; k++) {
      const t = k / n, p = [0, 1, 2].map((x) => b[x] + 0.25 * t * (c[x] - a[x] + t * (2 * a[x] - 5 * b[x] + 4 * c[x] - d[x] + t * (3 * (b[x] - c[x]) + d[x] - a[x]))) + 0.5 * (c[x] - b[x]) * (t * t * (3 - 2 * t)));
      // Halfway between a smooth bend and a straight line; it winds a little, and not at the places themselves.
      const w = Math.sin(Math.PI * t) * Math.min(9, l * 0.12);
      out.push({ p: add(p, [noise(b[0] / 9 + t * 3, seed, b[2]) - 0.5, (noise(seed, b[0] / 9 + t * 3, 4) - 0.5) * 0.5, noise(7, seed, b[2] / 9 + t * 3) - 0.5], w * 2), t, a: line[i], b: line[i + 1], l });
    }
  }
  return out;
}

/** `state()`: { name, radius, caves }; opens over the map in `el`. */
export function makeCavern(el, { state, onClose }) {
  const box = document.createElement("div");
  box.className = "sc3"; box.hidden = true;
  box.innerHTML = `<svg class="sc3-names"></svg><div class="sc3-bar"><button type="button" class="btn small primary" data-a="close">◀ Back to the planet</button><label hidden>Cave <select></select></label></div><p class="sc3-note"></p>`;
  el.append(box);
  const svg = box.querySelector("svg"), note = box.querySelector(".sc3-note"), pick = box.querySelector("select");
  let scene = null, open = false, which = 0, shown = null, key = "";
  // The cave fills the view whatever its size: metres over `half`, from its middle.
  const put = (p) => [(p[0] - shown.mid[0]) / shown.half, (p[1] - shown.mid[1]) / shown.half, (p[2] - shown.mid[2]) / shown.half];

  function tube(line, seed, deepest) {
    const pts = along(line, seed), data = [], index = [];
    let side = [1, 0, 0];
    pts.forEach((q, i) => {
      const dir = unit(sub((pts[i + 1] ?? q).p, (pts[i - 1] ?? q).p));
      side = unit(cross([0, 1, 0], dir).some((v) => Math.abs(v) > 1e-3) && Math.abs(dir[1]) < 0.97 ? cross([0, 1, 0], dir) : side);
      const up = unit(cross(dir, side));
      // Wider at the places (chambers), narrower between them, never wider than the way is long.
      const end = Math.min(q.t, 1 - q.t) * q.l, room = (o) => Math.min(9, 3.5 + o.near * 0.13), o = q.t < 0.5 ? q.a : q.b, r = 3 + (room(o) - 3) * Math.exp(-((end / 9) ** 2));
      const col = rock(Math.max(0, Math.min(1, -q.p[1] / deepest)));
      for (let k = 0; k < AROUND; k++) {
        const a = (k / AROUND) * 2 * Math.PI, c = Math.cos(a), s = Math.sin(a), v = add(q.p, add([side[0] * c * 1.15, side[1] * c * 1.15, side[2] * c * 1.15], up, s), r);
        const lump = 0.68 + 0.7 * noise(v[0] / 5, v[1] / 5, v[2] / 5) + 0.3 * (noise(v[0] / 1.7, v[1] / 1.7, v[2] / 1.7) - 0.5), flat = s < -0.55 ? 0.8 : 1; // a floor to walk on
        const w = add(q.p, sub(v, q.p), lump * flat);
        data.push(w, col);
      }
      if (i) for (let k = 0; k < AROUND; k++) { const A = (i - 1) * AROUND + k, B = (i - 1) * AROUND + (k + 1) % AROUND, C = A + AROUND, D = B + AROUND; index.push(A, B, C, B, D, C); }
    });
    return { data, index };
  }

  function build() {
    const s = state(), cave = s.caves[which], pl = plan(cave, s.radius), box3 = [0, 1, 2].map((x) => [Math.min(...pl.all.map((q) => q.at[x])), Math.max(...pl.all.map((q) => q.at[x]))]);
    if (box3[1][1] < 0 && cave.mouth) box3[1][1] = 0;
    const deepest = Math.max(5, -box3[1][0]);
    shown = { ...pl, mid: box3.map(([a, b]) => (a + b) / 2), half: Math.max(18, ...box3.map(([a, b]) => (b - a) / 2 + 9)), deepest, mouth: cave.mouth };
    const step = [1, 2, 5, 10, 20, 50, 100].find((m) => deepest / m <= 14) ?? 200;
    shown.step = step;
    const pos = [], col = [], index = [];
    pl.lines.forEach((line, i) => {
      const t = tube(line, i * 13.7 + 2, deepest), off = pos.length;
      for (let k = 0; k < t.data.length; k += 2) { pos.push(t.data[k]); col.push(t.data[k + 1]); }
      for (const n of t.index) index.push(n + off);
    });
    // Light and shade from how the rock lies.
    const nor = pos.map(() => [0, 0, 0]);
    for (let i = 0; i < index.length; i += 3) { const [a, b, c] = index.slice(i, i + 3), n = cross(sub(pos[b], pos[a]), sub(pos[c], pos[a])); for (const k of [a, b, c]) nor[k] = add(nor[k], n); }
    const mesh = (ps, ns, cs, a) => { const d = new Float32Array(ps.length * 10); ps.forEach((p, i) => d.set([...put(p), ...(ns ? unit(ns[i]) : [0, 1, 0]), ...cs[i], a], i * 10)); return d; };
    // The way you walked: a glowing line on the floor.
    const path = [], pcol = [], pidx = [];
    pl.lines.forEach((line, i) => {
      const pts = along(line, i * 13.7 + 2), wide = Math.max(0.35, shown.half * 0.006);
      pts.forEach((q, k) => {
        const d = unit(sub((pts[k + 1] ?? q).p, (pts[k - 1] ?? q).p)), sd = unit([d[2], 0, -d[0]]), base = add(q.p, [0, -1.2, 0]);
        path.push(add(base, sd, wide), add(base, sd, -wide), add(base, [0, 1, 0], wide)); pcol.push([1, 0.77, 0.35], [1, 0.77, 0.35], [1, 0.87, 0.55]);
        if (k) { const n = path.length - 6; for (const [a, b] of [[0, 1], [1, 2], [2, 0]]) pidx.push(n + a, n + b, n + a + 3, n + a + 3, n + b, n + b + 3); }
      });
    });
    const g = shown.half * 1.4, m = shown.mid, top = [[m[0] - g, 0, m[2] - g], [m[0] + g, 0, m[2] - g], [m[0] - g, 0, m[2] + g], [m[0] + g, 0, m[2] + g]];
    const list = [];
    if (index.length) list.push({ data: mesh(pos, nor, col, step / shown.half), index: new Uint32Array(index), set: { kind: 0 }, inside: true }, { data: mesh(path, null, pcol, 1), index: new Uint32Array(pidx), set: { kind: 1 } });
    if (cave.mouth) list.push({ data: mesh(top, null, top.map(() => [0, 0, 0]), 1), index: new Uint32Array([0, 2, 1, 1, 2, 3]), set: { kind: 2 } });
    scene.set(list);
  }

  function draw() {
    if (!open || !scene) return;
    scene.draw({ gap: 0.25 });
    const { W, H } = scene.size(), s = state(), last = shown.lines[0]?.at(-1);
    svg.setAttribute("viewBox", `0 0 ${W} ${H}`);
    const flags = [...shown.all].map((q, i) => ({ q, i, at: scene.project(...put(q.at)) })).filter((f) => f.at.front).sort((a, b) => b.q.mouth - a.q.mouth || b.q.deep - a.q.deep);
    // Names keep clear of each other and of the other places: above, below or beside their own.
    const taken = flags.map(({ q, at }) => ({ q, b: [at.x - 6, at.y - 6, at.x + 6, at.y + 6] })), doors = [...shown.all].filter((q) => q.mouth).sort((a, b) => a.deep - b.deep);
    svg.innerHTML = flags.map(({ q, at }) => {
      const entrance = q.mouth && shown.mouth, height = `${q.deep < 0 ? "+" : "−"}${Math.abs(q.deep).toFixed(shown.deepest < 20 ? 1 : 0)} m`, text = !entrance ? height : doors[0] === q ? "Entrance" : `Entrance ${doors.indexOf(q) + 1}, ${height}`, w = text.length * 7.4 + 10, col = entrance ? "#7fe7ff" : q === last ? "#ffffff" : "#ffd68c";
      const spot = [[0, -22], [0, 34], [w / 2 + 14, 4], [-w / 2 - 14, 4]].map(([x, y]) => ({ x: at.x + x, y: at.y + y, side: x !== 0, b: [at.x + x - w / 2, at.y + y - 14, at.x + x + w / 2, at.y + y + 4] })).find(({ b }) => !taken.some((t) => t.q !== q && b[0] < t.b[2] && b[2] > t.b[0] && b[1] < t.b[3] && b[3] > t.b[1]));
      if (spot) taken.push({ b: spot.b });
      return `<circle cx="${n1(at.x)}" cy="${n1(at.y)}" r="${entrance ? 5 : 3.5}" fill="${col}" stroke="#05080d"/>${spot ? `${spot.side ? "" : `<line x1="${n1(at.x)}" y1="${n1(at.y)}" x2="${n1(at.x)}" y2="${n1(spot.y < at.y ? at.y - 18 : at.y + 20)}" stroke="${col}"/>`}<text x="${n1(spot.x)}" y="${n1(spot.y)}" text-anchor="middle" fill="${col}">${text}</text>` : ""}`;
    }).join("");
    let long = 0;
    for (const l of shown.lines) l.forEach((q, i) => { if (i) long += len(sub(q.at, l[i - 1].at)); });
    note.textContent = `${shown.mouth ? "Depth below the entrance" : "Depth below the ground outside"}. ${shown.all.length} places, ${far(long)} of way, ${far(Math.max(0, ...shown.all.map((q) => q.deep)))} deep at most. Lines every ${shown.step} m. Where it goes comes from ${s.friends ? "your and your friends'" : "your"} /showlocation; the rock is drawn by the app.`;
  }

  function show() {
    const s = state();
    which = Math.min(which, s.caves.length - 1);
    pick.innerHTML = s.caves.map((c, i) => `<option value="${i}"${i === which ? " selected" : ""}>${c.label}</option>`).join("");
    pick.parentElement.hidden = s.caves.length < 2;
    key = JSON.stringify(s.caves.map((c) => c.ways)); build(); draw();
  }
  box.addEventListener("click", (e) => { if (e.target.closest("button")?.dataset.a === "close") api.close(); });
  pick.addEventListener("change", () => { which = +pick.value; pick.blur(); scene.home(); show(); });
  new ResizeObserver(() => draw()).observe(box);

  const api = {
    open(i) {
      scene ??= makeScene(box, { vert: VERT, frag: FRAG, each: { at: 3, up: 3, col: 4 }, onMove: draw });
      if (!scene) return false;
      which = i; open = true; box.hidden = false; el.classList.add("in3d");
      scene.look({ yaw: 0.6, pitch: 0.42, far: 3, x: 0, y: 0, z: 0 });
      show();
      return true;
    },
    close() { if (!open) return; open = false; box.hidden = true; el.classList.remove("in3d"); onClose?.(); },
    isOpen: () => open,
    update() { if (!open) return; if (JSON.stringify(state().caves.map((c) => c.ways)) !== key) show(); },
    zoom: (times) => scene?.zoom(times), home: () => scene?.home(),
  };
  return api;
}
