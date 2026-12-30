// The small heartbeat of Performance Mode: a line of two beats that never changes, and one dot that follows
// it, twice as fast at twice the heart rate. Only the dot moves: 12 small steps a second, without drawing
// anything again, and none while it can't be seen. Dead, or no heart rate: a flat line and no dot.
import { beatShape } from "./ecgtrace.js";

const BEATS = 2, STEP_MS = 83;
const Y = (v) => 66 - v * 56; // in percent of the height
const LINE = Array.from({ length: 241 }, (_, i) => [(i / 240) * 100, Y(beatShape(((i / 240) * BEATS) % 1))]);
// Where the dot is at each part of its way. It takes longer over the spikes, so the eye can follow it up and down;
// each beat still takes the same time.
const WAY = (() => {
  const sum = [0];
  for (let i = 1; i < LINE.length; i++) sum.push(sum[i - 1] + Math.hypot((LINE[i][0] - LINE[i - 1][0]) * 1.6, (LINE[i][1] - LINE[i - 1][1]) * 0.45));
  const all = sum.at(-1), out = [];
  for (let n = 0, i = 1; n <= 200; n++) {
    const at = (n / 200) * all;
    while (i < sum.length - 1 && sum[i] < at) i++;
    const k = (at - sum[i - 1]) / (sum[i] - sum[i - 1] || 1);
    out.push([0, 1].map((a) => LINE[i - 1][a] + (LINE[i][a] - LINE[i - 1][a]) * k));
  }
  return out;
})();
const BEAT = `M${LINE.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join("L")}`, FLAT = `M0 ${Y(0)}H100`;

/** The same two beats as a still line in a box of an SVG. */
export const beatLine = (x, y, w, h) => `M${LINE.map(([a, b]) => `${(x + (a * w) / 100).toFixed(1)} ${(y + (b * h) / 100).toFixed(1)}`).join("L")}`;

const CSS = `.mb{position:relative;display:block;color:var(--mb,#ff6b6b)}
.mb.framed{padding:0 14px}.mb.framed::before,.mb.framed::after{content:"";position:absolute;top:0;bottom:0;width:8px;border:2px solid color-mix(in srgb,var(--text,#eef4fb) 70%,transparent)}
.mb.framed::before{left:0;border-right:0}.mb.framed::after{right:0;border-left:0}
.mb-in{position:relative;display:block;width:100%;height:100%}
.mb svg{position:absolute;inset:0;width:100%;height:100%;overflow:visible}
.mb path{fill:none;stroke:currentColor;stroke-width:2;stroke-linejoin:round;vector-effect:non-scaling-stroke;opacity:.62}
.mb.dead path{opacity:1}.mb.none path{stroke:var(--dim,#7d97b0);opacity:.5}
.mb-dot{position:absolute;inset:0;will-change:transform,opacity;pointer-events:none}
.mb-dot::after{content:"";position:absolute;left:0;top:0;height:4%;min-height:3px;max-height:5px;aspect-ratio:1;border-radius:50%;translate:-50% -50%;background:#fff;box-shadow:0 0 0 1px currentColor}
.mb.dead .mb-dot,.mb.none .mb-dot,.mb.still .mb-dot{display:none}`;

export class MiniBeat {
  /** @param {HTMLElement} el  gets the heartbeat; its size is the stylesheet's  @param {{ framed?: boolean, still?: boolean }} [o] */
  constructor(el, o = {}) {
    if (!document.getElementById("mb-css")) { const s = document.createElement("style"); s.id = "mb-css"; s.textContent = CSS; document.head.append(s); }
    this.el = el;
    this.still = !!o.still;
    el.classList.add("mb", "none");
    el.classList.toggle("framed", !!o.framed);
    el.classList.toggle("still", this.still);
    el.setAttribute("aria-hidden", "true");
    el.innerHTML = `<span class="mb-in"><svg viewBox="0 0 100 100" preserveAspectRatio="none"><path d="${FLAT}"/></svg><i class="mb-dot"></i></span>`;
    this.path = el.querySelector("path");
    this.dot = el.querySelector(".mb-dot");
    this.bpm = 0; this.at = 0; this.state = "none";
    new IntersectionObserver((e) => { this.seen = e.at(-1).isIntersecting; this.run(); }).observe(el);
    document.addEventListener("visibilitychange", () => this.run());
  }

  /** The heart rate now (0: none), and whether the pilot is dead. */
  set(bpm, dead = false) {
    this.bpm = dead ? 0 : Math.max(0, bpm || 0);
    const state = dead ? "dead" : this.bpm ? "beat" : "none";
    if (state === this.state) return;
    this.state = state;
    this.el.classList.toggle("dead", state === "dead");
    this.el.classList.toggle("none", state === "none");
    this.path.setAttribute("d", state === "beat" ? BEAT : FLAT);
    this.run();
  }

  run() {
    const on = this.seen && !this.still && this.state === "beat" && !document.hidden;
    if (on === !!this.timer) return;
    clearInterval(this.timer);
    this.timer = 0;
    if (!on) return;
    let last = performance.now();
    const step = () => {
      const now = performance.now();
      this.at = (this.at + (Math.min(250, now - last) / 60000) * (this.bpm / BEATS)) % 1;
      last = now;
      const [x, y] = WAY[Math.round(this.at * 200)], edge = Math.min(1, this.at * 12, (1 - this.at) * 12); // comes and goes softly at the ends
      this.dot.style.transform = `translate(${x.toFixed(1)}%,${y.toFixed(1)}%)`;
      this.dot.style.opacity = edge.toFixed(2);
    };
    step();
    this.timer = setInterval(step, STEP_MS);
  }
}
