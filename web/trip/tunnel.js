// The flight through a jump point: its mouth opens, clouds and lightning rush past in the colours of the star
// system you leave and then of the one you come to, and the light at the end becomes the other side.
import { puff, rgbOf } from "./puffs.js";

const TOOK = 3600, TURN = 0.68; // milliseconds; when the other star system is put in behind it
const ramp = (a, b, x) => Math.max(0, Math.min(1, (x - a) / (b - a)));

/** Plays it over the map `el`. `from`, `to`: the jump colours of both systems, the lightest first (systems.js);
 *  `middle()`: called while the tunnel hides the map, `done()`: once it is gone. */
export function flyThrough(el, from, to, middle, done = () => {}) {
  el.querySelector(".tn")?.remove();
  const canvas = document.createElement("canvas"), c = canvas.getContext("2d"), still = document.documentElement.classList.contains("hud-off");
  canvas.className = "tn"; canvas.setAttribute("aria-hidden", "true");
  if (still) { middle(); done(); return; }
  const W = (canvas.width = Math.min(1100, el.clientWidth)), H = (canvas.height = Math.round((W * el.clientHeight) / el.clientWidth)), X = W / 2, Y = H / 2, far = Math.hypot(X, Y), t0 = performance.now();
  el.append(canvas);
  const [out, into] = [from, to].map(([hi, mid, lo]) => [puff(rgbOf(mid), 0), puff(rgbOf(lo), 1), puff(rgbOf(mid), 2), puff("3, 7, 14", 3), puff(rgbOf(lo), 4), puff(rgbOf(hi), 5)]);
  const bits = Array.from({ length: 210 }, (_, i) => ({ z: i / 210, a: Math.random() * 6.283, n: Math.floor(Math.random() * 5.2), s: 0.3 + Math.random() * 0.5 }));
  // Threads of gas along the wall, lit in places.
  const threads = Array.from({ length: 64 }, (_, i) => ({ a: (i / 64) * 6.283 + Math.random() * 0.2, wide: 0.5 + Math.random() ** 3 * 5, dark: Math.random() < 0.4, at: Math.random(), wave: 0.05 + Math.random() * 0.13, n: 5 + Math.random() * 8, o: 0.25 + Math.random() * 0.5 }));
  let turned = false;
  const bolt = (r, colour, wide) => {
    // From the wall towards you, with kinks.
    let a = Math.random() * 6.283, d = r;
    c.beginPath(); c.moveTo(X + Math.cos(a) * d, Y + Math.sin(a) * d);
    for (let i = 0; i < 9; i++) { a += (Math.random() - 0.5) * 0.34; d *= 1.24 + Math.random() * 0.14; c.lineTo(X + Math.cos(a) * d, Y + Math.sin(a) * d); }
    c.strokeStyle = colour; c.lineWidth = wide; c.stroke();
  };
  function step(now) {
    const x = Math.min(1, (now - t0) / TOOK), t = x * TOOK / 1000, speed = 0.35 + 1.15 * ramp(0, 0.35, x), open = ramp(0, 0.24, x) ** 1.6, end = ramp(0.72, 1, x);
    if (x >= TURN && !turned) { turned = true; middle(); }
    if (!el.isConnected || x >= 1) { if (!turned) middle(); canvas.remove(); done(); return; }
    canvas.style.opacity = (1 - ramp(0.8, 1, x)).toFixed(3);
    c.clearRect(0, 0, W, H);
    // The mouth: through it you see the tunnel, and it grows over the whole map.
    c.save(); c.beginPath(); c.arc(X, Y, Math.max(1, open * far * 1.15), 0, 7); c.clip();
    c.fillStyle = "#02050c"; c.fillRect(0, 0, W, H); c.lineCap = "round";
    for (const b of [...bits].sort((p, q) => q.z0 - p.z0 || 0)) {
      const z = (((b.z - t * speed * 0.32) % 1) + 1) % 1, near = 0.05 / (z * 0.95 + 0.05), r = far * near * 1.5, size = r * b.s, a = b.a + t * 0.35 + z * 2.2;
      b.z0 = z;
      const set = x - z * 0.3 > 0.42 ? into : out;
      c.globalAlpha = Math.min(1, (1 - z) * 2) * ramp(0, 0.06, z) * (b.n === 3 ? 0.95 : 0.85);
      c.drawImage(set[b.n], X + Math.cos(a) * r - size, Y + Math.sin(a) * r - size, size * 2, size * 2);
    }
    for (const w of threads) {
      const [hi1, , lo1] = x > 0.55 ? to : from;
      let was = null;
      for (let i = 0; i <= 22; i++) {
        const z = 0.9 * (1 - i / 22) ** 1.6, r = ((far * 0.05) / (z * 0.95 + 0.05)) * 1.15, a = w.a + t * 0.35 + z * 2.2 + Math.sin(z * w.n + t * 1.3 + w.a * 5) * w.wave, p = [X + Math.cos(a) * r, Y + Math.sin(a) * r];
        // Bright stretches race towards you.
        const lit = 0.25 + 0.75 * Math.max(0, Math.sin((z * 3 + t * speed * 1.1 + w.at) * 6.283)) ** 2;
        if (was) { c.globalAlpha = w.o * lit * ramp(0.9, 0.55, z) * (w.dark ? 1 : 0.8); c.strokeStyle = w.dark ? "#02060c" : w.wide > 2 ? lo1 : hi1; c.lineWidth = Math.max(0.5, (w.wide * r) / far * 3.2); c.beginPath(); c.moveTo(...was); c.lineTo(...p); c.stroke(); }
        was = p;
      }
    }
    c.globalAlpha = 1;
    const [hi, mid] = x < 0.45 ? from : to;
    if (Math.random() < 0.55) { c.globalAlpha = 0.85; c.shadowColor = mid; c.shadowBlur = 14; bolt(far * 0.09, hi, 1.4); c.shadowBlur = 0; }
    // The light at the end.
    const l = far * (0.12 + 0.05 * Math.sin(t * 9) * 0.3 + 1.5 * end ** 2.2), g = c.createRadialGradient(X, Y, 0, X, Y, l);
    g.addColorStop(0, "#fff"); g.addColorStop(0.16, hi); g.addColorStop(0.42, `rgba(${rgbOf(mid)}, .45)`); g.addColorStop(1, `rgba(${rgbOf(mid)}, 0)`);
    c.globalAlpha = 0.95; c.fillStyle = g; c.fillRect(0, 0, W, H);
    c.restore();
    c.globalAlpha = 1;
    if (open < 1) {
      const r = open * far * 1.15, rim = c.createRadialGradient(X, Y, r * 0.9, X, Y, r * 1.16 + 6);
      rim.addColorStop(0, `rgba(${rgbOf(from[1])}, 0)`); rim.addColorStop(0.42, from[0]); rim.addColorStop(1, `rgba(${rgbOf(from[1])}, 0)`);
      c.fillStyle = rim; c.fillRect(0, 0, W, H);
    }
    requestAnimationFrame(step);
  }
  requestAnimationFrame(step);
}
