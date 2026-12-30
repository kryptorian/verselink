// Body scan: everything the game reports about your body, your suit and the air around you, as one still
// picture. Made for on foot and for PCs with little to spare: nothing in it moves by itself. There is no
// drawing loop, no glow filter and no graphics-card work; a part is changed only when its number changes.
// The figure is our own, built below from a few measurements (a suited pilot, drawn as height lines).
import { TrendEstimator } from "./vitals/trend.js";
import { span } from "./when.js";

const r1 = (n) => Math.round(n * 10) / 10;

// ---- the figure: tubes with a width at each point, drawn as an outline and cross-lines

/** Points between the given ones, on a smooth curve through them: [x, y, half width]. */
function smooth(pts, gap) {
  const out = [];
  for (let i = 0; i < pts.length - 1; i++) {
    const a = pts[Math.max(0, i - 1)], b = pts[i], c = pts[i + 1], d = pts[Math.min(pts.length - 1, i + 2)];
    const n = Math.max(1, Math.round(Math.hypot(c[0] - b[0], c[1] - b[1]) / gap));
    for (let j = 0; j < n; j++) {
      const t = j / n;
      out.push([0, 1, 2].map((k) => 0.5 * (2 * b[k] + (c[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * t * t + (3 * b[k] - a[k] - 3 * c[k] + d[k]) * t ** 3)));
    }
  }
  out.push(pts.at(-1));
  return out;
}

/** One tube: { edge, lines } as path data. `bow`: how far the cross-lines bend, as on something round. */
function tube(pts, bow, gap = 3.4) {
  const p = smooth(pts, gap), left = [], right = [];
  let lines = "";
  p.forEach(([x, y, w], i) => {
    const a = p[Math.max(0, i - 1)], b = p[Math.min(p.length - 1, i + 1)], l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    const ax = (b[0] - a[0]) / l, ay = (b[1] - a[1]) / l; // along the tube
    const L = [x - ay * w, y + ax * w], R = [x + ay * w, y - ax * w];
    left.push(L); right.unshift(R);
    if (i && i < p.length - 1) lines += `M${r1(L[0])} ${r1(L[1])}Q${r1(x + ax * w * bow * 2)} ${r1(y + ay * w * bow * 2)} ${r1(R[0])} ${r1(R[1])}`;
  });
  return { edge: `M${[...left, ...right].map(([x, y]) => `${r1(x)} ${r1(y)}`).join("L")}Z`, lines };
}

const ARM = tube([[33, 71, 9], [39, 82, 9.6], [44, 98, 8.6], [48, 114, 7.2], [50, 122, 7.6], [53, 136, 7.4], [57, 152, 5.6], [59, 160, 5.2]], 0.3);
const HAND = tube([[59.5, 162, 6], [61, 169, 6.6], [62, 177, 5.8], [61, 186, 3]], 0.3);
const LEG = tube([[15, 158, 15], [16, 172, 15.4], [18, 192, 13.6], [19.5, 212, 11], [20.5, 226, 10], [21.5, 240, 10.8], [23, 256, 10.6], [24.5, 276, 8.2], [25.5, 292, 7.2]], 0.22);
const BOOT = tube([[25.5, 291, 8.8], [26.5, 303, 9], [28, 312, 10.4], [30, 319, 11.6], [30.5, 322, 11]], 0.18);
const TORSO = tube([[0, 57, 15], [0, 62, 27], [0, 69, 36], [0, 80, 36], [0, 94, 33], [0, 110, 28.5], [0, 124, 26], [0, 138, 27.5], [0, 150, 30], [0, 160, 29], [0, 168, 20]], 0.13);
const NECK = tube([[0, 45, 10], [0, 52, 11.5], [0, 59, 17]], 0.2);
const HEAD = tube([[0, 6, 6], [0, 10, 13.5], [0, 17, 18], [0, 26, 19.6], [0, 35, 18.6], [0, 42, 15], [0, 47, 9]], 0.28);
const both = (s) => `<g>${s}</g><g transform="scale(-1 1)">${s}</g>`;
const part = (t) => `<path class="e" d="${t.edge}"/><path class="l" d="${t.lines}"/>`;
const SUIT = both(part(ARM) + part(HAND) + part(LEG) + part(BOOT)) + part(NECK) + part(TORSO) + part(HEAD)
  // visor, collar ring, shoulder plates, chest pack, belt, knee plates, cuffs
  + `<path class="v" d="M-14.5 21Q0 14.5 14.5 21Q16.5 29 11.5 35.500Q0 41 -11.5 35.500Q-16.5 29 -14.5 21Z"/>`
  + `<path class="p" d="M-17 57Q0 66 17 57M-26 146Q0 155 26 146M-27 151Q0 160 27 151M-5 149.500h10v7h-10Z"/>`
  + both(`<path class="p" d="M22 62Q36 60 43 71L46 85Q38 80 28 80ZM12.5 220Q21 214 29.5 220L30 233Q21 240 12 233ZM52 154L63 151M15.5 288Q25 293 34.5 288"/>`);

// What sits inside, each in the colour of its value.
const LUNG = "M4.5 77C9 71.5 19 73.5 22 83C25 93 24.5 104 21.5 107C17 109 9 105 5.5 100C4.5 93 4.5 85 4.5 77Z";
const ORGANS = `<g class="bs-o" data-o="oxygen"><path d="${LUNG}"/><path transform="scale(-1 1)" d="${LUNG}"/><path class="k" d="M0 64V76M0 74L7 82M0 74L-7 82M10 88L17 95M11 85L18 86M-10 88L-17 95M-11 85L-18 86"/></g>`
  + `<g class="bs-o" data-o="heart"><path d="M7 101L1.5 94.500A4 4 0 0 1 7 89.500A4 4 0 0 1 12.5 94.500Z"/></g>`
  + `<g class="bs-o" data-o="hunger"><path d="M2 110C2 115 -2 115 -6 117C-13 120 -13 130 -5 131C5 132 11 125 10 117C9.5 112 6 110 2 110Z"/></g>`
  + `<g class="bs-o" data-o="thirst"><path d="M0 134C3.5 139 5.5 141.5 5.5 144.500A5.5 5.5 0 0 1 -5.5 144.500C-5.5 141.5 -3.5 139 0 134Z"/></g>`;

// ---- the cards

// Our own line icons, 24 x 24.
const ICON = {
  health: "M9 3h6v6h6v6h-6v6H9v-6H3V9h6Z",
  heart: "M2 12h4l2-3 3 9 4-14 2.5 8H22",
  oxygen: "M12 3v8M12 9l-3 3M12 9l3 3M9 7C5 7 3 13 3 18c0 3 6 2 6-1ZM15 7c4 0 6 6 6 11 0 3-6 2-6-1Z",
  thirst: "M12 3c4 5 6.5 8 6.5 11.500a6.5 6.5 0 0 1-13 0C5.5 11 8 8 12 3ZM9 15a3 3 0 0 0 3 3",
  hunger: "M6 3v6a2.5 2.5 0 0 0 5 0V3M8.5 3v18M17.5 21v-7H15c0-6 1-10 2.5-11Z",
  temp: "M10 13.500V5a2 2 0 0 1 4 0v8.500a4.5 4.5 0 1 1-4 0ZM12 10v8M17 5h3M17 9h3",
  tox: "M8 3h8M10 3v6L4.5 18.500A1.7 1.7 0 0 0 6 21h12a1.7 1.7 0 0 0 1.5-2.500L14 9V3M7.5 15h9",
  air: "M3 9h11a3 3 0 1 0-3-3M3 13h15a3 3 0 1 1-3 3M3 17h7a2 2 0 1 1-2 2",
  out: "M8 12a4 4 0 1 1 8 0M3 12h2M19 12h2M12 3v2M5.6 5.600L7 7M18.4 5.600L17 7M3 16h18M6 20h12",
  rad: "M12 3L22 20H2ZM12 9v5M12 16.500v1",
  pressure: "M12 2v7M9 6l3 3 3-3M12 22v-7M9 18l3-3 3 3M3 12h18",
  gravity: "M12 3v12M8 11l4 4 4-4M4 20h16",
};
const W = 98, H = 104, GAP = 9;
const ARC = "M-19.8 19.800A28 28 0 1 1 19.8 19.8"; // three quarters of a circle
const CARDS = {
  health: ["Health", "%"], heart: ["Heart", "bpm"], oxygen: ["Blood O₂", "%"], tox: ["Drugs", ""],
  thirst: ["Water", "%"], hunger: ["Food", "%"], temp: ["Body", "°C"],
  air: ["Air", ""], out: ["Outside", "°C"], rad: ["Radiation", ""], pressure: ["Pressure", "atm"], gravity: ["Gravity", "g"],
};
const card = (k, x, y) => `<g class="bs-c" data-k="${k}" transform="translate(${x} ${y})"><path class="b" d="M8 0H${W}V${H - 8}L${W - 8} ${H}H0V8Z"/><g transform="translate(${W / 2} 38)"><path class="t" pathLength="100" d="${ARC}"/><path class="f" pathLength="100" d="${ARC}"/><path class="m" d="M0 -33V-22"/><path class="i" transform="translate(-13.2 -13.2) scale(1.1)" d="${ICON[k]}"/></g><text class="n" x="${W / 2}" y="98">${CARDS[k][0]}</text><text class="x" x="${W / 2}" y="83">—</text></g>`;

const LEFT = ["health", "heart", "oxygen"], RIGHT = ["thirst", "hunger", "temp"], AROUND = ["air", "out", "rad", "pressure", "gravity", "tox"];
const col = (list, x, y) => list.map((k, i) => card(k, x, y + i * (H + GAP))).join("");
const table = (list, cols, x, y) => list.map((k, i) => card(k, x + (i % cols) * (W + GAP), y + Math.floor(i / cols) * (H + GAP))).join("");
const FIG_W = 180, MAIN = 2 * W + FIG_W + 2 * GAP, TALL = 3 * H + 2 * GAP;
const figure = (id) => `<g transform="translate(${W + GAP} 0)"><path class="b" d="M10 0H${FIG_W}V${TALL - 10}L${FIG_W - 10} ${TALL}H0V10Z"/>
  <path class="r" d="${Array.from({ length: 21 }, (_, i) => `M6 ${10 + i * 15.1}h${i % 5 ? 4 : 8}M${FIG_W - 6} ${10 + i * 15.1}h-${i % 5 ? 4 : 8}`).join("")}"/>
  <g transform="translate(${FIG_W / 2} 5) scale(.985)"><ellipse class="g" cx="0" cy="322" rx="62" ry="6"/><ellipse class="g" cx="0" cy="322" rx="44" ry="4"/>
  <clipPath id="${id}"><rect class="bs-lvl" x="-90" y="0" width="180" height="330"/></clipPath>
  <g class="bs-s dim">${SUIT}</g><g class="bs-s lit" clip-path="url(#${id})">${SUIT}</g>${ORGANS}</g></g>`;

// The picture in four arrangements: whichever fits its place best is shown. `like`: how much the figure is worth.
const SHAPES = {
  wide: { w: MAIN + 14 + 2 * W + GAP, h: TALL, like: 1.35, draw: (id) => col(LEFT, 0, 0) + figure(id) + col(RIGHT, W + FIG_W + 2 * GAP, 0) + `<path class="r" d="M${MAIN + 7} 4V${TALL - 4}"/>` + table(AROUND, 2, MAIN + 14, 0) },
  tall: { w: MAIN, h: TALL + 14 + 2 * H + GAP, like: 1.35, draw: (id) => col(LEFT, 0, 0) + figure(id) + col(RIGHT, W + FIG_W + 2 * GAP, 0) + `<path class="r" d="M4 ${TALL + 7}H${MAIN - 4}"/><g transform="translate(${(MAIN - 3 * W - 2 * GAP) / 2} ${TALL + 14})">${table(AROUND, 3, 0, 0)}</g>` },
  cards: { w: 4 * W + 3 * GAP, h: TALL, like: 1, draw: () => table([...LEFT, ...RIGHT, ...AROUND], 4, 0, 0) },
  row: { w: 6 * W + 5 * GAP, h: 2 * H + GAP, like: 1, draw: () => table([...LEFT, ...RIGHT, ...AROUND], 6, 0, 0) },
};

const CSS = `.bs{display:block;overflow:visible;--c:var(--bs-ok,#5fe3ff);font-family:var(--sans,sans-serif)}
.bs .b{fill:color-mix(in srgb,var(--c) 6%,rgba(4,10,18,.42));stroke:color-mix(in srgb,var(--c) 26%,transparent);stroke-width:1}
.bs .r,.bs .g{fill:none;stroke:color-mix(in srgb,var(--c) 34%,transparent);stroke-width:1}
.bs-c .t,.bs-c .f{fill:none;stroke-width:5;stroke:color-mix(in srgb,var(--c) 20%,transparent);stroke-dasharray:3.5 1.327}
.bs-c .f{stroke:var(--c);stroke-dasharray:0 200}
.bs-c .m{stroke:#fff;stroke-width:3;display:none}
.bs-c .i{fill:none;stroke:var(--text,#eef4fb);stroke-width:1.5;stroke-linejoin:round;stroke-linecap:round}
.bs-c text{text-anchor:middle;fill:var(--text,#eef4fb)}
.bs-c .x{font-size:17px;font-weight:600}.bs-c .n{font-size:11.500px;fill:var(--muted,#a6b4c6);letter-spacing:.04em}
.bs-c.good{--c:var(--bs-good,#5be49b)}.bs-c.warn{--c:var(--bs-warn,#ffc247)}.bs-c.bad{--c:var(--bs-bad,#ff6b6b)}
.bs-c.good .x,.bs-c.warn .x,.bs-c.bad .x{fill:var(--c)}.bs-c.warn .b,.bs-c.bad .b{stroke:var(--c);fill:color-mix(in srgb,var(--c) 14%,rgba(4,10,18,.5))}
.bs-c.none .i,.bs-c.none .x{opacity:.45}
.bs-s .e{fill:rgb(5,14,24);stroke:var(--c);stroke-width:1.1;stroke-linejoin:round}.bs-s .l{fill:none;stroke:var(--c);stroke-width:.6;opacity:.6}
.bs-s .v{fill:color-mix(in srgb,var(--c) 26%,rgb(5,14,24));stroke:var(--c);stroke-width:1}.bs-s .p{fill:none;stroke:var(--c);stroke-width:1.1;stroke-linejoin:round}
.bs-s.dim{opacity:.3}.bs-s.warn{--c:var(--bs-warn,#ffc247)}.bs-s.bad{--c:var(--bs-bad,#ff6b6b)}
.bs-o{--c:var(--text,#eef4fb)}.bs-o path{fill:color-mix(in srgb,var(--c) 34%,rgba(5,14,24,.55));stroke:var(--c);stroke-width:1}.bs-o .k{fill:none;stroke-width:.8}
.bs-o.warn{--c:var(--bs-warn,#ffc247)}.bs-o.bad{--c:var(--bs-bad,#ff6b6b)}.bs-o.none{opacity:.35}`;

const share = (g) => (g && g.max > 0 ? Math.max(0, Math.min(1, g.current / g.max)) : null);
const level = (p) => (p < 0.25 ? "bad" : p < 0.5 ? "warn" : "");
const place = (v, a, b) => Math.max(0, Math.min(1, (v - a) / (b - a)));
const TOX = ["Sober", "Mild", "High", "Overdose"];
let count = 0;

export class BodyScan {
  /** @param {HTMLElement} box  @param {{ shape?: string, fixed?: boolean }} [o]  fixed: its own size, not that of the box */
  constructor(box, o = {}) {
    this.box = box;
    this.o = o;
    this.id = `bs-clip-${++count}`;
    this.svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    this.svg.classList.add("bs");
    if (!document.getElementById("bs-css")) { const s = document.createElement("style"); s.id = "bs-css"; s.textContent = CSS; document.head.append(s); }
    box.append(this.svg);
    this.trends = { oxygen: new TrendEstimator(), hunger: new TrendEstimator(), thirst: new TrendEstimator() };
    this.now = {};
    if (o.fixed) this.shape(SHAPES[o.shape] ? o.shape : "wide");
    else new ResizeObserver(() => this.fit()).observe(box);
  }

  fit() {
    const w = this.box.clientWidth, h = this.box.clientHeight;
    if (w < 20 || h < 20) return;
    const worth = ([, s]) => Math.min(w / s.w, h / s.h) * s.like;
    this.shape(Object.entries(SHAPES).sort((a, b) => worth(b) - worth(a))[0][0]);
  }

  shape(name) {
    if (name === this.name) return;
    this.name = name;
    const s = SHAPES[name];
    this.svg.setAttribute("viewBox", `-1 -1 ${s.w + 2} ${s.h + 2}`);
    if (this.o.fixed) { this.svg.setAttribute("width", s.w + 2); this.svg.setAttribute("height", s.h + 2); }
    else { this.svg.setAttribute("width", "100%"); this.svg.setAttribute("height", "100%"); }
    this.svg.innerHTML = s.draw(this.id);
    this.parts = Object.fromEntries([...this.svg.querySelectorAll(".bs-c")].map((g) => [g.dataset.k, { g, f: g.querySelector(".f"), m: g.querySelector(".m"), x: g.querySelector(".x"), n: g.querySelector(".n") }]));
    this.organs = Object.fromEntries([...this.svg.querySelectorAll(".bs-o")].map((g) => [g.dataset.o, g]));
    this.lit = this.svg.querySelector(".bs-s.lit");
    this.lvl = this.svg.querySelector(".bs-lvl");
    this.shown = {};
    this.paint();
  }

  /** Runs `f` only when `key` has another value than last time. */
  once(key, value, f) { if (this.shown[key] !== value) { this.shown[key] = value; f(); } }

  /** fill: 0..1 of the arc; mark: 0..1 for a pointer on it instead; note: the line under the number, else its name. */
  set(k, { text, cls = "", fill = null, mark = null, note = "" }) {
    const p = this.parts[k];
    this.once(`${k}.x`, text, () => { p.x.textContent = text; });
    this.once(`${k}.c`, cls, () => p.g.setAttribute("class", `bs-c ${cls}`));
    this.once(`${k}.n`, note, () => { p.n.textContent = note || CARDS[k][0]; });
    // 21 blocks round the arc, whole blocks only.
    const n = fill == null ? 0 : fill <= 0 ? 0 : Math.max(1, Math.round(fill * 21));
    this.once(`${k}.f`, n, () => { p.f.style.strokeDasharray = n ? `${"3.5 1.327 ".repeat(n - 1)}3.5 200` : "0 200"; });
    const at = mark == null ? "" : `rotate(${Math.round(-135 + mark * 270)})`;
    this.once(`${k}.m`, at, () => { p.m.style.display = at ? "inline" : ""; if (at) p.m.setAttribute("transform", at); });
  }

  organ(k, cls) { const g = this.organs[k]; if (g) this.once(`o.${k}`, cls, () => g.setAttribute("class", `bs-o ${cls}`)); }

  /** The newest frame of the game, or null when there is none. */
  update(f) {
    const v = f?.actor?.vitals ?? null, now = performance.now() / 1000;
    this.now = { v, env: f?.actor?.environment ?? null, est: {} };
    for (const [k, t] of Object.entries(this.trends)) { const p = share(v?.[k]); if (p != null) this.now.est[k] = t.add(p, now); }
    // Out of sight: nothing to do until it shows again (fit() paints then).
    if (this.parts && this.svg.getClientRects().length) this.paint();
  }

  paint() {
    const { v, env, est = {} } = this.now, none = { text: "—", cls: "none" };
    for (const k of ["health", "oxygen", "hunger", "thirst"]) {
      const p = share(v?.[k]), e = est[k];
      const left = e?.state === "falling" && e.secondsToEmpty < 7200 ? `~${span(Math.max(60, e.secondsToEmpty))} left` : "";
      this.set(k, p == null ? none : { text: `${Math.round(p * 100)}%`, cls: level(p), fill: p, note: left });
      this.organ(k, p == null ? "none" : level(p));
    }
    const hp = share(v?.health);
    if (this.lvl) {
      const y = Math.round(330 * (1 - (hp ?? 0)));
      this.once("hp.y", y, () => { this.lvl.setAttribute("y", y); this.lvl.setAttribute("height", 330 - y); });
      this.once("hp.c", hp == null ? "" : level(hp), () => this.lit.setAttribute("class", `bs-s lit ${hp == null ? "" : level(hp)}`));
    }
    const bpm = Math.round(v?.heart_rate ?? 0), fast = bpm > 140 ? "bad" : bpm > 110 ? "warn" : "";
    this.set("heart", !v || !bpm ? none : { text: `${bpm} bpm`, cls: fast, mark: place(bpm, 40, 180) });
    this.organ("heart", !bpm ? "none" : fast);
    const t = v?.body_temperature?.max > 0 ? v.body_temperature.current : null;
    this.set("temp", t == null ? none : { text: `${t.toFixed(1)}°C`, cls: t < 35 || t > 39.5 ? "bad" : t < 36 || t > 38.3 ? "warn" : "", mark: place(t, 32, 42), note: t < 36 ? "Too cold" : t > 38.3 ? "Too hot" : "Body temp" });
    const x = v ? Math.max(0, Math.min(3, v.intoxication_level ?? 0)) : null;
    this.set("tox", x == null ? none : { text: TOX[x], cls: x > 2 ? "bad" : x ? "warn" : "", fill: x / 3, note: "Intoxication" });
    const num = (n) => (Number.isFinite(n) ? n : null), out = num(env?.external_temperature), rad = num(env?.ambient_radiation_rate), atm = v ? num(v.pressure) : null, g = v ? num(v.gravity) : null;
    this.set("air", !env ? none : { text: env.breathable_atmosphere ? "Safe" : "Helmet on", cls: env.breathable_atmosphere ? "good" : "warn", fill: env.breathable_atmosphere ? 1 : 0, note: env.breathable_atmosphere ? "Breathable" : "Can't breathe" });
    this.set("out", out == null ? none : { text: `${Math.round(out)}°C`, cls: out < -20 || out > 50 ? "warn" : "", mark: place(out, -120, 120) });
    this.set("rad", rad == null ? none : { text: rad >= 100 ? `${Math.round(rad)}` : rad.toFixed(rad > 0 ? 2 : 0), cls: rad > 0 ? "warn" : "", fill: rad > 0 ? place(Math.log10(1 + rad), 0, 3) : 0 });
    this.set("pressure", atm == null ? none : { text: `${atm.toFixed(2)} atm`, mark: place(atm, 0, 2) });
    this.set("gravity", g == null ? none : { text: `${g.toFixed(2)} g`, mark: place(g, 0, 2) });
  }
}

/** A made-up moment on foot, for previews without the game. */
export const SAMPLE = { actor: {
  vitals: { health: { current: 82, max: 100 }, oxygen: { current: 97, max: 100 }, hunger: { current: 61, max: 100 }, thirst: { current: 38, max: 100 }, body_temperature: { current: 37.2, max: 40 }, heart_rate: 88, gravity: 0.4, pressure: 0.12, intoxication_level: 0 },
  environment: { external_temperature: -38, ambient_radiation_rate: 0, breathable_atmosphere: false } } };
