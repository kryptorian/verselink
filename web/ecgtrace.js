// Heart-rate trace (an illustration drawn from the heart rate, not a real ECG): a PQRST beat
// repeated at the current rate, scrolling right to left, red with a glow, on a faint grid.
// Used by the Vitals page and the Dashboard (Vitals and Pilot vitals panels).
// It follows the heart rate the game reports, so it beats faster when the pilot works harder.
// Moves even when Windows asks for less motion (it is live data); Animations "Off" (html.hud-off)
// draws a still trace instead. No heart rate: a flat grey line. Dead: a flat red one.

export const beatShape = (p) => {
  if (p < 0.1) return 0.08 * Math.sin((p / 0.1) * Math.PI);
  if (p < 0.16) return 0;
  if (p < 0.18) return -0.12;
  if (p < 0.21) return 1;
  if (p < 0.24) return -0.3;
  if (p < 0.4) return 0;
  if (p < 0.55) return 0.18 * Math.sin(((p - 0.4) / 0.15) * Math.PI);
  return 0;
};

/** Dead: the game reports health, and it is all gone. */
export const isDead = (v) => v?.health?.max > 0 && !(v.health.current > 0);

/**
 * @param {HTMLCanvasElement} c
 * @param {() => number} getBpm  current heart rate (0 = none)
 * @param {{ speed?: number, grid?: number, step?: number, onBeat?: () => void, dead?: () => boolean }} [o]
 */
export function mountEcg(c, getBpm, o = {}) {
  const speedCss = o.speed ?? 55; // px per second: a calm scroll, the beats themselves keep the real rate
  const gridCss = o.grid ?? 20;
  const stepCss = o.step ?? 0.5; // px between samples (fine, so a fast heart's narrow spikes keep their height)
  const pts = [];
  let phase = 0;
  let due = 0; // samples owed (fractions carry over to the next frame)
  let last = performance.now();
  let was = 0, drawn = "";
  const draw = (t) => {
    const still = document.documentElement.classList.contains("hud-off");
    if (still) setTimeout(() => requestAnimationFrame(draw), 400); else requestAnimationFrame(draw);
    if (!c.isConnected || !c.clientWidth || !c.clientHeight) { last = t; return; }
    const dpr = Math.min(devicePixelRatio || 1, 2);
    const W = Math.round(c.clientWidth * dpr), H = Math.round(c.clientHeight * dpr);
    if (c.width !== W) c.width = W;
    if (c.height !== H) c.height = H;
    const bpm = Math.max(0, getBpm() || 0), lit = bpm > 0 || !!o.dead?.();
    // A still trace is drawn again only when the rate or the size changes.
    const now = still ? `${W} ${H} ${Math.round(bpm)} ${lit}` : "";
    if (still && now === drawn) return;
    drawn = now;
    const step = stepCss * dpr;
    const max = Math.ceil(W / step) + 1;
    const dt = Math.min(0.25, (t - last) / 1000);
    last = t;
    if (bpm > 0 && !was) pts.length = 0; // the first heart rate fills the whole trace at once
    was = bpm;
    if (still) {
      // Animations off: a still trace at the current rate.
      pts.length = 0;
      for (let i = 0; i < max; i++) pts.push(bpm > 0 ? beatShape(((i * stepCss) / speedCss) * (bpm / 60) % 1) : 0);
    } else {
      // A fixed number of samples per second, whatever the screen's refresh rate (rounding up
      // to one sample per frame made the trace race on 120/144 Hz screens).
      const perSec = speedCss / stepCss;
      due += dt * perSec;
      const n = Math.floor(due);
      due -= n;
      for (let i = 0; i < n; i++) {
        const before = phase;
        phase += (1 / perSec) * (bpm / 60);
        if (bpm > 0 && Math.floor(phase) !== Math.floor(before)) o.onBeat?.();
        pts.push(bpm > 0 ? beatShape(phase % 1) : 0);
      }
      // A new or wider trace starts full, as if it had been running at this rate.
      for (let i = pts.length; i < max; i++) pts.unshift(bpm > 0 ? beatShape((((phase - (i / perSec) * (bpm / 60)) % 1) + 1) % 1) : 0);
      if (pts.length > max) pts.splice(0, pts.length - max);
    }
    const ctx = c.getContext("2d");
    ctx.clearRect(0, 0, W, H);
    ctx.strokeStyle = "rgba(79,209,255,.08)";
    ctx.lineWidth = 1;
    for (let x = 0; x < W; x += gridCss * dpr) { ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, H); ctx.stroke(); }
    for (let y = 0; y < H; y += gridCss * dpr) { ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(W, y); ctx.stroke(); }
    ctx.beginPath();
    pts.forEach((v, i) => { const x = i * step, y = H * 0.62 - v * H * 0.5; i ? ctx.lineTo(x, y) : ctx.moveTo(x, y); });
    ctx.strokeStyle = lit ? "#ff6b6b" : "rgba(125,151,176,.5)";
    ctx.lineWidth = 2 * dpr;
    ctx.shadowColor = "#ff6b6b";
    ctx.shadowBlur = lit ? 8 * dpr : 0;
    ctx.stroke();
    ctx.shadowBlur = 0;
  };
  requestAnimationFrame(draw);
}
