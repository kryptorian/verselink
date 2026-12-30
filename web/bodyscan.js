// Body scan: everything the game reports about your body and the air around you, as twelve small cards.
// Nothing moves by itself and a card is changed only when its number changes, so it is the least work for
// the PC. The heart card can have a line with one dot that follows it at your heart rate (minibeat.js):
// in Performance Mode, and when the moving version is picked.
import { TrendEstimator } from "./vitals/trend.js";
import { isDead } from "./ecgtrace.js";
import { MiniBeat } from "./minibeat.js";
import { span } from "./when.js";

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
const table = (list, cols, x, y) => list.map((k, i) => card(k, x + (i % cols) * (W + GAP), y + Math.floor(i / cols) * (H + GAP))).join("");
// The cards in four arrangements: the one that makes them biggest in its place is shown.
const SHAPES = Object.fromEntries([["row", 6], ["cards", 4], ["tall", 3], ["slim", 2]].map(([name, cols]) => [name, { cols, w: cols * W + (cols - 1) * GAP, h: (12 / cols) * H + (12 / cols - 1) * GAP }]));

const CSS = `.bs{display:block;overflow:visible;--c:var(--bs-ok,#5fe3ff);font-family:var(--sans,sans-serif)}
.bs .b{fill:color-mix(in srgb,var(--c) 6%,rgba(4,10,18,.42));stroke:color-mix(in srgb,var(--c) 26%,transparent);stroke-width:1}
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
.bs-w.beats .bs-c[data-k=heart] .i{visibility:hidden}
.bs-w .mb[hidden]{display:none}.bs-w .mb{position:absolute;pointer-events:none;--mb:var(--bs-ok,#5fe3ff)}.bs-w .mb.warn{--mb:var(--bs-warn,#ffc247)}.bs-w .mb.bad,.bs-w .mb.dead{--mb:var(--bs-bad,#ff6b6b)}`;

const share = (g) => (g && g.max > 0 ? Math.max(0, Math.min(1, g.current / g.max)) : null);
const level = (p) => (p < 0.25 ? "bad" : p < 0.5 ? "warn" : "");
const place = (v, a, b) => Math.max(0, Math.min(1, (v - a) / (b - a)));
const TOX = ["Sober", "Mild", "High", "Overdose"];

export class BodyScan {
  /** @param {HTMLElement} box  @param {{ shape?: string, fixed?: boolean, live?: boolean, calm?: boolean }} [o]  fixed: its own size, not that of the box; live: the heartbeat moves; calm: it never does */
  constructor(box, o = {}) {
    this.box = box;
    this.o = o;
    this.wrap = document.createElement("div");
    this.wrap.className = `bs-w${o.fixed ? " fixed" : ""}`;
    this.svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    this.svg.classList.add("bs");
    if (!document.getElementById("bs-css")) { const s = document.createElement("style"); s.id = "bs-css"; s.textContent = CSS; document.head.append(s); }
    this.wrap.append(this.svg);
    box.append(this.wrap);
    this.trends = { oxygen: new TrendEstimator(), hunger: new TrendEstimator(), thirst: new TrendEstimator() };
    this.now = {};
    if (o.fixed) this.shape(SHAPES[o.shape] ? o.shape : "cards");
    else new ResizeObserver(() => this.fit()).observe(box);
    this.setLive(!!o.live);
  }

  fit() {
    const w = this.box.clientWidth, h = this.box.clientHeight;
    if (w < 20 || h < 20) return;
    const worth = ([, s]) => Math.min(w / s.w, h / s.h);
    this.shape(Object.entries(SHAPES).sort((a, b) => worth(b) - worth(a))[0][0]);
    this.put();
  }

  /** Lays the heartbeat over its card. */
  put() {
    if (!this.name || !this.mini) return;
    const s = SHAPES[this.name], w = this.o.fixed ? s.w + 2 : this.wrap.clientWidth, h = this.o.fixed ? s.h + 2 : this.wrap.clientHeight;
    const k = Math.min(w / (s.w + 2), h / (s.h + 2)), x = (w - (s.w + 2) * k) / 2 + k, y = (h - (s.h + 2) * k) / 2 + k;
    const [hx, hy] = this.heartAt;
    Object.assign(this.mini.el.style, { left: `${x + (hx + 28) * k}px`, top: `${y + (hy + 23) * k}px`, width: `${(W - 56) * k}px`, height: `${28 * k}px` });
  }

  shape(name) {
    if (name === this.name) return;
    this.name = name;
    const s = SHAPES[name];
    this.svg.setAttribute("viewBox", `-1 -1 ${s.w + 2} ${s.h + 2}`);
    if (this.o.fixed) { this.svg.setAttribute("width", s.w + 2); this.svg.setAttribute("height", s.h + 2); }
    else { this.svg.setAttribute("width", "100%"); this.svg.setAttribute("height", "100%"); }
    this.svg.innerHTML = table([...LEFT, ...RIGHT, ...AROUND], s.cols, 0, 0);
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
    if (this.parts && this.svg.getClientRects().length) this.paint();
  }

  paint() {
    const { v, env, est = {} } = this.now, none = { text: "—", cls: "none" };
    for (const k of ["health", "oxygen", "hunger", "thirst"]) {
      const p = share(v?.[k]), e = est[k];
      const left = e?.state === "falling" && e.secondsToEmpty < 7200 ? `~${span(Math.max(60, e.secondsToEmpty))} left` : "";
      this.set(k, p == null ? none : { text: `${Math.round(p * 100)}%`, cls: level(p), fill: p, note: left });
    }
    const dead = isDead(v), bpm = dead ? 0 : Math.round(v?.heart_rate ?? 0), fast = bpm > 140 ? "bad" : bpm > 110 ? "warn" : "";
    this.once("beat", dead, () => this.parts.heart.g.querySelector(".i").setAttribute("d", dead ? "M2 12H22" : ICON.heart));
    if (this.mini) { this.mini.set(bpm, dead); this.once("mini", fast, () => { this.mini.el.classList.toggle("warn", fast === "warn"); this.mini.el.classList.toggle("bad", fast === "bad"); }); }
    this.set("heart", dead ? { text: "0 bpm", cls: "bad", note: "No heartbeat" } : !v || !bpm ? none : { text: `${bpm} bpm`, cls: fast, mark: place(bpm, 40, 180) });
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

  /** Whether the heartbeat moves. In Performance Mode it always does (one dot), so the picture isn't dead still. */
  setLive(on) {
    on = !!on || document.documentElement.classList.contains("perf");
    if (on === this.live) return;
    this.live = on;
    if (on && !this.mini) {
      const el = document.createElement("span");
      this.wrap.append(el);
      this.mini = new MiniBeat(el, { still: this.o.calm });
      if (this.shown) { delete this.shown.mini; this.paint(); }
      this.put();
    }
    this.wrap.classList.toggle("beats", on);
    if (this.mini) this.mini.el.hidden = !on;
  }
}

/** A made-up moment on foot, for previews without the game. */
export const SAMPLE = { actor: {
  vitals: { health: { current: 82, max: 100 }, oxygen: { current: 97, max: 100 }, hunger: { current: 61, max: 100 }, thirst: { current: 38, max: 100 }, body_temperature: { current: 37.2, max: 40 }, heart_rate: 88, gravity: 0.4, pressure: 0.12, intoxication_level: 0 },
  environment: { external_temperature: -38, ambient_radiation_rate: 0, breathable_atmosphere: false } } };
