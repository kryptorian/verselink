// The radio's voice wave: mirrored bars that run along with what is said. Without anybody
// speaking it is a flat line. It only draws while shown, at most 30 frames a second.
const { sin, abs, min, max, round, PI } = Math;

export class VoiceWave {
  /** `gap`: milliseconds between two pictures, at least. */
  constructor(box, { width, height, color = "#3fe0ff", gap = 33 }) {
    const dpr = min(2, devicePixelRatio || 1);
    const c = this.canvas = document.createElement("canvas");
    c.width = width * dpr; c.height = height * dpr;
    c.style.cssText = `display:block;width:${width}px;height:${height}px`;
    c.setAttribute("aria-hidden", "true");
    box.append(c);
    this.g = c.getContext("2d");
    this.g.scale(dpr, dpr);
    Object.assign(this, { w: width, h: height, color, gap, say: null, level: 0, last: 0, on: false });
    this.past = new Array(Math.floor(width / 5)).fill(0);
    this.loop = this.loop.bind(this);
  }
  setColor(c) { this.color = c; }
  start() { if (!this.on) { this.on = true; requestAnimationFrame(this.loop); } }
  stop() { this.on = false; this.say = null; this.past.fill(0); }
  /** How loud it is, 0 to 1, every `step` milliseconds. */
  speakLevels(levels, step, ms) { this.say = { t: performance.now(), levels, step, ms }; }
  /** Only the words are known: a wave that rises and falls with them. */
  speak(text, ms) { this.say = { t: performance.now(), text, ms }; }
  /** Somebody speaks for as long as they like, until speakLive(false). */
  speakLive(on) { this.say = on ? { t: performance.now(), ms: Infinity } : null; }

  /** How loud somebody is at this moment, 0 to 1. */
  speakNow(level) { this.say = { t: performance.now(), level, ms: Infinity }; }

  /** How loud it is now. */
  loud(now) {
    const s = this.say;
    if (!s) return 0;
    const t = now - s.t;
    if (t > s.ms) { this.say = null; return 0; }
    if ("level" in s) return s.level;
    if (s.levels) return s.levels[Math.floor(t / s.step)] ?? 0;
    if (s.text && /[ ,.!?]/.test(s.text[Math.floor((t / s.ms) * s.text.length)] ?? " ")) return 0.06;
    return min(1, 0.25 + 0.55 * abs(sin(t / 97)) * (0.6 + 0.4 * sin(t / 311)) + 0.2 * abs(sin(t / 41)));
  }
  loop(now) {
    if (!this.on) return;
    requestAnimationFrame(this.loop);
    if (now - this.last < this.gap) return;
    this.last = now;
    this.level += (this.loud(now) - this.level) * 0.55;
    this.past.push(this.level); this.past.shift();
    const { g, w, h, past } = this, n = past.length, mid = h / 2;
    g.clearRect(0, 0, w, h);
    g.fillStyle = this.color;
    for (let i = 0; i < n; i++) {
      // Newest in the middle, running out to both sides, where it fades.
      const far = abs(i - (n - 1) / 2) / (n / 2), back = round(far * n * 0.45);
      const v = past[n - 1 - back] * (0.55 + 0.45 * abs(sin(i * 2.4 + back * 0.7))) * sin((1 - far) * PI / 2 + 0.05);
      const y = max(1.2, v * (h / 2 - 1));
      g.globalAlpha = 0.25 + 0.75 * (1 - far * far);
      g.fillRect(i * 5 + 1, mid - y, 3, y * 2);
    }
    g.globalAlpha = 1;
  }
}
