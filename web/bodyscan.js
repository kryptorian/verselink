// Body scan: everything the game reports about your body, your suit and the air around you, in one picture:
// a suited pilot, lit up to your health, with a reading on every side. Two versions of it:
//   still     for PCs with little to spare. Nothing moves by itself: no drawing loop, no graphics-card work,
//             and a part is changed only when its number changes. The pilot is a finished picture.
//             In Performance Mode one dot follows a small heartbeat (minibeat.js).
//   animated  the same pilot in 3D (suit3d.js): turns, breathes, and the heart beats at your heart rate.
//             At most 30 pictures a second, none while out of sight. Without a graphics card: the still one.
import { TrendEstimator } from "./vitals/trend.js";
import { beatShape, isDead } from "./ecgtrace.js";
import { MiniBeat } from "./minibeat.js";
import { span } from "./when.js";

// ---- the pilot's still picture: three parts side by side (see tools/make_suit_still.mjs)

let still = null;
function loadStill() {
  return (still ??= new Promise((ok, no) => {
    const i = new Image();
    i.onload = () => {
      const w = i.width / 3, h = i.height, c = document.createElement("canvas");
      c.width = i.width; c.height = h;
      const x = c.getContext("2d", { willReadFrequently: true });
      x.drawImage(i, 0, 0);
      ok({ w, h, px: [0, 1, 2].map((n) => x.getImageData(n * w, 0, w, h).data) });
    };
    i.onerror = () => { still = null; no(new Error("suit-still.webp")); };
    i.src = new URL("./suit-still.webp", import.meta.url);
  }));
}

/** Colours the still picture: the suit in `c`, dim above `level` (0..1), and the organs each in their own colour. */
function colourStill(canvas, { w, h, px: [suit, inside, cover] }, c, organs, level) {
  canvas.width = w; canvas.height = h;
  const x = canvas.getContext("2d"), out = x.createImageData(w, h), o = out.data;
  const top = h * 0.985 - level * h * 0.965, water = Math.round(h * 0.40); // below the belt line the first colour is the water
  for (let y = 0, i = 0; y < h; y++) {
    const on = level > 0 && y >= top ? 1 : 0.34, cut = level < 1 && level > 0 && Math.abs(y - top) < 1.6 ? 0.8 : 0, first = y > water ? organs[3] : organs[0];
    for (let n = 0; n < w; n++, i += 4) {
      const all = cover[i];
      if (!all) continue;
      const t = (suit[i] / 255) * on + cut, s = (suit[i + 1] / 255) * on, a = 1 - cover[i + 1] / 255;
      for (let k = 0; k < 3; k++) o[i + k] = (c[k] * t + s) * a * 255 + inside[i] * first[k] + inside[i + 1] * organs[1][k] + inside[i + 2] * organs[2][k];
      o[i + 3] = all;
    }
  }
  x.putImageData(out, 0, 0);
}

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
const figure = () => `<g transform="translate(${W + GAP} 0)"><path class="b" d="M10 0H${FIG_W}V${TALL - 10}L${FIG_W - 10} ${TALL}H0V10Z"/>
  <path class="r" d="${Array.from({ length: 21 }, (_, i) => `M6 ${10 + i * 15.1}h${i % 5 ? 4 : 8}M${FIG_W - 6} ${10 + i * 15.1}h-${i % 5 ? 4 : 8}`).join("")}"/>
  <g transform="translate(${FIG_W / 2} 319)"><ellipse class="g" rx="66" ry="7"/><ellipse class="g" rx="48" ry="4.5"/></g></g>`;
// Where the pilot stands, in the units of the picture (from the left of the figure's frame).
const PILOT = { x: 1, y: 4, w: 178, h: 318 };

// The picture in four arrangements: whichever fits its place best is shown. `like`: how much the figure is worth.
const SHAPES = {
  wide: { figure: true, w: MAIN + 14 + 2 * W + GAP, h: TALL, like: 1.35, draw: () => col(LEFT, 0, 0) + figure() + col(RIGHT, W + FIG_W + 2 * GAP, 0) + `<path class="r" d="M${MAIN + 7} 4V${TALL - 4}"/>` + table(AROUND, 2, MAIN + 14, 0) },
  tall: { figure: true, w: MAIN, h: TALL + 14 + 2 * H + GAP, like: 1.35, draw: () => col(LEFT, 0, 0) + figure() + col(RIGHT, W + FIG_W + 2 * GAP, 0) + `<path class="r" d="M4 ${TALL + 7}H${MAIN - 4}"/><g transform="translate(${(MAIN - 3 * W - 2 * GAP) / 2} ${TALL + 14})">${table(AROUND, 3, 0, 0)}</g>` },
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
.bs-w{position:relative;width:100%;height:100%;overflow:hidden}.bs-w.fixed{width:max-content;height:max-content}
.bs-w canvas{position:absolute;pointer-events:none}.bs-w canvas[hidden]{display:none}
.bs-w.moving .bs-c[data-k=heart]:not(.none) .i,.bs-w.beats .bs-c[data-k=heart] .i{visibility:hidden}
.bs-w .mb{position:absolute;pointer-events:none;--mb:var(--bs-ok,#5fe3ff)}.bs-w .mb.warn{--mb:var(--bs-warn,#ffc247)}.bs-w .mb.bad,.bs-w .mb.dead{--mb:var(--bs-bad,#ff6b6b)}`;

const share = (g) => (g && g.max > 0 ? Math.max(0, Math.min(1, g.current / g.max)) : null);
const level = (p) => (p < 0.25 ? "bad" : p < 0.5 ? "warn" : "");
const place = (v, a, b) => Math.max(0, Math.min(1, (v - a) / (b - a)));
const TOX = ["Sober", "Mild", "High", "Overdose"];
const FPS = 30;
const probe = document.createElement("canvas").getContext("2d");
const rgb = (css, usual) => { probe.fillStyle = usual; probe.fillStyle = css.trim() || usual; const f = probe.fillStyle; return f[0] === "#" ? [1, 3, 5].map((i) => parseInt(f.slice(i, i + 2), 16) / 255) : (f.match(/[\d.]+/g) ?? [0, 0, 0]).slice(0, 3).map((n) => n / 255); };

export class BodyScan {
  /** @param {HTMLElement} box  @param {{ shape?: string, fixed?: boolean, live?: boolean, calm?: boolean }} [o]  fixed: its own size, not that of the box; live: animated; calm: not even the dot of Performance Mode moves */
  constructor(box, o = {}) {
    this.box = box;
    this.o = o;
    this.wrap = document.createElement("div");
    this.wrap.className = `bs-w${o.fixed ? " fixed" : ""}`;
    this.svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    this.svg.classList.add("bs");
    this.pilot = document.createElement("canvas");
    if (!document.getElementById("bs-css")) { const s = document.createElement("style"); s.id = "bs-css"; s.textContent = CSS; document.head.append(s); }
    this.wrap.append(this.svg, this.pilot);
    box.append(this.wrap);
    if (document.documentElement.classList.contains("perf")) {
      const el = document.createElement("span");
      this.wrap.append(el); this.wrap.classList.add("beats");
      this.mini = new MiniBeat(el, { still: o.calm });
    }
    this.trends = { oxygen: new TrendEstimator(), hunger: new TrendEstimator(), thirst: new TrendEstimator() };
    this.now = {};
    this.look = { level: 0, state: "none", organs: ["none", "none", "none", "none"] };
    this.cost = { fps: 0, ms: null };
    if (o.fixed) this.shape(SHAPES[o.shape] ? o.shape : "wide");
    else new ResizeObserver(() => this.fit()).observe(box);
    // Another theme or the colour of your ship: the pilot is coloured again.
    new MutationObserver(() => this.stand()).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "style", "class"] });
    this.setLive(!!o.live);
  }

  fit() {
    const w = this.box.clientWidth, h = this.box.clientHeight;
    if (w < 20 || h < 20) return;
    const worth = ([, s]) => Math.min(w / s.w, h / s.h) * s.like;
    this.shape(Object.entries(SHAPES).sort((a, b) => worth(b) - worth(a))[0][0]);
    this.put();
  }

  /** Lays the pilot (and the moving heart line) over the picture. */
  put() {
    if (!this.name) return;
    const s = SHAPES[this.name], w = this.o.fixed ? s.w + 2 : this.wrap.clientWidth, h = this.o.fixed ? s.h + 2 : this.wrap.clientHeight;
    const k = Math.min(w / (s.w + 2), h / (s.h + 2)), x = (w - (s.w + 2) * k) / 2 + k, y = (h - (s.h + 2) * k) / 2 + k;
    const at = (c, a) => { if (c) Object.assign(c.style, { left: `${x + a.x * k}px`, top: `${y + a.y * k}px`, width: `${a.w * k}px`, height: `${a.h * k}px` }); };
    const p = { ...PILOT, x: PILOT.x + W + GAP };
    at(this.pilot, p); at(this.glass, p);
    const [hx, hy] = this.heartAt;
    at(this.pulse, { x: hx + 28, y: hy + 23, w: W - 56, h: 28 });
    at(this.mini?.el, { x: hx + 28, y: hy + 23, w: W - 56, h: 28 });
    this.pilot.hidden = this.seen || !s.figure;
    if (this.glass) this.glass.hidden = !this.seen || !s.figure;
    this.shrink();
  }

  shape(name) {
    if (name === this.name) return;
    this.name = name;
    const s = SHAPES[name];
    this.svg.setAttribute("viewBox", `-1 -1 ${s.w + 2} ${s.h + 2}`);
    if (this.o.fixed) { this.svg.setAttribute("width", s.w + 2); this.svg.setAttribute("height", s.h + 2); }
    else { this.svg.setAttribute("width", "100%"); this.svg.setAttribute("height", "100%"); }
    this.svg.innerHTML = s.draw();
    this.parts = Object.fromEntries([...this.svg.querySelectorAll(".bs-c")].map((g) => [g.dataset.k, { g, f: g.querySelector(".f"), m: g.querySelector(".m"), x: g.querySelector(".x"), n: g.querySelector(".n") }]));
    this.heartAt = this.parts.heart.g.getAttribute("transform").match(/[\d.]+/g).map(Number);
    this.shown = {};
    this.paint();
    this.put();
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

  /** The newest frame of the game, or null when there is none. */
  update(f) {
    const v = f?.actor?.vitals ?? null, now = performance.now() / 1000;
    this.now = { v, env: f?.actor?.environment ?? null, est: {} };
    for (const [k, t] of Object.entries(this.trends)) { const p = share(v?.[k]); if (p != null) this.now.est[k] = t.add(p, now); }
    // Out of sight: nothing to do until it shows again (the next frame paints then).
    if (this.parts && this.svg.getClientRects().length) { this.paint(); if (this.look.dirty) this.stand(); }
  }

  paint() {
    const { v, env, est = {} } = this.now, none = { text: "—", cls: "none" };
    for (const k of ["health", "oxygen", "hunger", "thirst"]) {
      const p = share(v?.[k]), e = est[k];
      const left = e?.state === "falling" && e.secondsToEmpty < 7200 ? `~${span(Math.max(60, e.secondsToEmpty))} left` : "";
      this.set(k, p == null ? none : { text: `${Math.round(p * 100)}%`, cls: level(p), fill: p, note: left });
    }
    const dead = isDead(v), bpm = dead ? 0 : Math.round(v?.heart_rate ?? 0), fast = bpm > 140 ? "bad" : bpm > 110 ? "warn" : "";
    this.dead = dead;
    this.once("beat", dead, () => this.parts.heart.g.querySelector(".i").setAttribute("d", dead ? "M2 12H22" : ICON.heart));
    if (this.mini) { this.mini.set(bpm, dead); this.once("mini", fast, () => { this.mini.el.classList.toggle("warn", fast === "warn"); this.mini.el.classList.toggle("bad", fast === "bad"); }); }
    this.set("heart", dead ? { text: "0 bpm", cls: "bad", note: "No heartbeat" } : !v || !bpm ? none : { text: `${bpm} bpm`, cls: fast, mark: place(bpm, 40, 180) });
    const hp = share(v?.health), of = (p) => (p == null ? "none" : level(p));
    const look = { level: hp ?? 0, state: of(hp), organs: [bpm ? fast : "none", of(share(v?.oxygen)), of(share(v?.hunger)), of(share(v?.thirst))] };
    const key = JSON.stringify([Math.round(look.level * 100), look.state, look.organs]);
    this.bpm = bpm;
    if (key !== this.key) { this.key = key; this.look = { ...look, dirty: true }; }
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

  // ---- the pilot

  colours() {
    const css = getComputedStyle(this.wrap), of = (n, usual) => rgb(css.getPropertyValue(n), usual);
    const ok = of("--bs-ok", "#5fe3ff"), warn = of("--bs-warn", "#ffc247"), bad = of("--bs-bad", "#ff6b6b"), pale = ok.map((n) => n * 0.45 + 0.55), none = ok.map((n) => n * 0.35);
    return { suit: { none: ok, "": ok, warn, bad }, organ: { none, "": pale, warn, bad } };
  }

  /** The still picture, coloured for the values now. */
  async stand() {
    this.look.dirty = false;
    if (this.seen || !SHAPES[this.name]?.figure) { this.look.dirty = !this.seen; return; }
    const s = await loadStill().catch(() => null);
    if (!s) return;
    const c = this.colours(), l = this.look;
    const key = JSON.stringify([c.suit[l.state], l.organs.map((o) => c.organ[o]), Math.round(l.level * 100)]);
    if (key === this.stood) return;
    this.stood = key;
    colourStill((this.full ??= document.createElement("canvas")), s, c.suit[l.state], l.organs.map((o) => c.organ[o]), l.level);
    this.shrink(true);
  }

  /** The coloured picture at the size it is shown: scaled here once, it stays sharp without flicker. */
  shrink(again = false) {
    if (!this.full || this.pilot.hidden) return;
    const q = this.pilot.getBoundingClientRect(), k = Math.min(devicePixelRatio || 1, 3), w = Math.round(q.width * k), h = Math.round(q.height * k), c = this.pilot;
    if (w < 8 || (!again && c.width === w && c.height === h)) return;
    let from = this.full;
    while (from.width > w * 2) { // by halves: every point counts
      const n = document.createElement("canvas"); n.width = Math.round(from.width / 2); n.height = Math.round(from.height / 2);
      n.getContext("2d").drawImage(from, 0, 0, n.width, n.height); from = n;
    }
    c.width = w; c.height = h;
    const x = c.getContext("2d"); x.imageSmoothingQuality = "high"; x.drawImage(from, 0, 0, w, h);
  }

  /** Switches between the animated and the still version. */
  setLive(on) {
    if (on === this.live) return;
    this.live = on;
    const turn = (this.turn = (this.turn ?? 0) + 1);
    if (!on) { this.rest(); this.stand(); return; }
    this.stand(); // until the 3D one is there
    this.glass = document.createElement("canvas"); this.pulse = document.createElement("canvas");
    this.glass.hidden = true;
    this.wrap.append(this.glass, this.pulse);
    let soft = false;
    try { soft = !!localStorage.getItem("scdash.softwareGl"); } catch { /* no */ } // for tests on a PC without a graphics card
    import("./suit3d.js").then((m) => m.Suit3d.on(this.glass, { soft })).then((g) => {
      if (turn !== this.turn) { g?.end(); return; }
      if (!g) { this.failed = true; this.rest(); return; }
      this.suit = g;
      Object.assign(this, { clock: 0, beats: 0, breaths: 0, level: this.look.level, times: [], last: 0, due: 0 });
      const tick = (t) => { if (turn !== this.turn) return; requestAnimationFrame(tick); this.frame(t); };
      requestAnimationFrame(tick);
    }).catch((e) => { console.warn("Body scan can't be drawn in 3D:", e.message); if (turn === this.turn) { this.failed = true; this.rest(); } });
  }

  /** Back to the still picture. */
  rest() {
    this.suit?.end(); this.suit = null; this.seen = false; this.stood = "";
    this.glass?.remove(); this.pulse?.remove(); this.glass = this.pulse = null;
    this.wrap.classList.remove("moving");
    this.cost = { fps: 0, ms: null };
    if (this.parts) this.put();
    this.stand();
  }

  frame(now) {
    if (now < this.due || !this.name) return;
    this.due = Math.max(this.due + 1000 / FPS, now + 1000 / FPS - 9); // steps on the beat of the screen
    const dt = Math.min(0.1, (now - (this.last || now)) / 1000), off = document.documentElement.classList.contains("hud-off");
    this.last = now;
    while (this.times[0] < now - 1000) this.times.shift();
    this.cost.fps = this.times.length;
    const r = this.wrap.getBoundingClientRect();
    if (!r.width || r.bottom < 0 || r.right < 0 || r.top > innerHeight || r.left > innerWidth) return;
    if (this.suit.lost) { this.failed = true; this.turn++; this.rest(); return; }
    // No values from the game, or Animations off: the still picture.
    const moving = !off && !!this.now.v;
    if (moving !== !!this.seen) { this.seen = moving; this.wrap.classList.toggle("moving", moving); this.put(); this.stood = ""; this.stand(); }
    if (!moving) { this.pulse.width = 0; return; }
    const bpm = this.bpm || 0;
    this.clock += dt; this.beats += (dt * bpm) / 60; this.breaths += dt * Math.min(0.5, Math.max(0.2, (bpm || 60) / 290));
    this.level += (this.look.level - this.level) * Math.min(1, dt * 2.5);
    if (SHAPES[this.name].figure) {
      const g = this.glass, q = g.getBoundingClientRect(), k = Math.min(1000, Math.max(640, q.height * Math.min(devicePixelRatio || 1, 2))) / Math.max(1, q.height), w = Math.round(q.width * k), h = Math.round(q.height * k);
      if (g.width !== w || g.height !== h) { g.width = w; g.height = h; }
      if (!this.tones || now - this.tonesAt > 1000) { this.tones = this.colours(); this.tonesAt = now; }
      const l = this.look, low = 0.65 + 0.35 * Math.sin(this.clock * 4.2); // what needs you now goes up and down
      const p = this.clock / 24, b = this.beats % 1, br = 0.5 - 0.5 * Math.cos(this.breaths * Math.PI * 2);
      this.suit.draw({
        yaw: Math.PI * 2 * p - 0.8 * Math.sin(Math.PI * 2 * p), tilt: 0.05, // slow at the front, quicker round the back
        beat: bpm ? Math.exp(-b * 9) + 0.55 * Math.exp(-(((b - 0.28) / 0.07) ** 2)) : 0, breath: br,
        colour: this.tones.suit[l.state], organs: l.organs.map((o) => { const c = this.tones.organ[o]; return o === "bad" ? c.map((n) => n * low) : c; }),
        level: this.level, sweep: ((this.clock % 8) / 5) * 1.95,
      });
      this.cost.ms = this.suit.ms;
    }
    this.line(bpm);
    this.times.push(now);
  }

  /** The heart line in its card, at your heart rate. */
  line(bpm) {
    const c = this.pulse, q = c.getBoundingClientRect(), k = Math.min(devicePixelRatio || 1, 2), w = Math.round(q.width * k), h = Math.round(q.height * k);
    if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
    const x = c.getContext("2d");
    x.clearRect(0, 0, w, h);
    if ((!bpm && !this.dead) || !w) return;
    const tone = this.dead ? "bad" : this.look.organs[0], [r, g, b] = (this.tones ?? this.colours()).organ[tone].map((n) => Math.round(n * 255)), shade = x.createLinearGradient(0, 0, w, 0);
    shade.addColorStop(0, `rgba(${r},${g},${b},0)`); shade.addColorStop(0.35, `rgba(${r},${g},${b},.7)`); shade.addColorStop(1, `rgb(${r},${g},${b})`);
    x.strokeStyle = shade; x.lineWidth = Math.max(1, h / 17); x.lineJoin = "round";
    x.beginPath();
    for (let i = 0; i <= w; i++) { const y = h * 0.66 - (this.dead ? 0 : 1) * beatShape((((this.beats - (1 - i / w) * 1.6 * (bpm / 60)) % 1) + 1) % 1) * h * 0.56; if (i) x.lineTo(i, y); else x.moveTo(i, y); }
    x.stroke();
  }
}

/** A made-up moment on foot, for previews without the game. */
export const SAMPLE = { actor: {
  vitals: { health: { current: 82, max: 100 }, oxygen: { current: 97, max: 100 }, hunger: { current: 61, max: 100 }, thirst: { current: 38, max: 100 }, body_temperature: { current: 37.2, max: 40 }, heart_rate: 88, gravity: 0.4, pressure: 0.12, intoxication_level: 0 },
  environment: { external_temperature: -38, ambient_radiation_rate: 0, breathable_atmosphere: false } } };
