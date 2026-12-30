// Smooth turning for the compass and heading strips. Telemetry comes in steps; this glides to each
// new heading on every screen refresh. It is an instrument, not decoration, so it also runs when
// Windows has animations turned off. It stops by itself once the heading is reached.
const norm = (d) => ((d % 360) + 360) % 360;
const diff = (a, b) => ((a - b + 540) % 360) - 180;
const TAU = 90; // ms: how closely it follows

/** draw(heading 0-360 or null) is called on screen refreshes while turning. */
export function smoothHeading(draw) {
  let shown = null, goal = null, raf = 0, last = 0;
  function step(now) {
    raf = 0;
    const dt = Math.min(100, now - last);
    last = now;
    const d = diff(goal, shown);
    if (Math.abs(d) < 0.03) { shown = goal; draw(shown); return; }
    shown = norm(shown + d * (1 - Math.exp(-dt / TAU)));
    draw(shown);
    raf = requestAnimationFrame(step);
  }
  return {
    set(h) {
      if (typeof h !== "number" || !isFinite(h)) {
        cancelAnimationFrame(raf); raf = 0;
        if (shown != null || goal != null) draw(null);
        shown = goal = null;
        return;
      }
      goal = norm(h);
      if (shown == null || document.hidden) { shown = goal; draw(shown); return; }
      if (!raf && shown !== goal) { last = performance.now(); raf = requestAnimationFrame(step); }
    },
    get: () => shown,
  };
}

const GLIDE = 450; // ms: the globe is calmer than the compass, a new fix can be far away

/**
 * Smooth following on a globe. draw({ lat, lon, r }) (radians) is called on screen refreshes while
 * the point moves far enough to see. set(point, jump): jump = go there at once (another planet).
 * seen(): the smallest move worth drawing, in radians (a zoomed-in map shows smaller ones).
 */
export function smoothPoint(draw, seen = () => 0.0005) {
  const wrap = (a) => Math.atan2(Math.sin(a), Math.cos(a));
  let shown = null, goal = null, drawn = null, raf = 0, last = 0;
  const away = (a, b) => Math.hypot(a.lat - b.lat, wrap(a.lon - b.lon) * Math.cos(b.lat));
  const put = () => { drawn = { ...shown }; draw(shown); };
  function step(now) {
    raf = 0;
    const k = 1 - Math.exp(-Math.min(100, now - last) / GLIDE);
    last = now;
    shown = { lat: shown.lat + (goal.lat - shown.lat) * k, lon: wrap(shown.lon + wrap(goal.lon - shown.lon) * k), r: goal.r };
    const s = seen();
    if (away(shown, drawn) >= s) put();
    if (away(goal, shown) >= s / 2) raf = requestAnimationFrame(step);
  }
  return {
    set(p, jump = false) {
      if (!p) { cancelAnimationFrame(raf); raf = 0; shown = goal = drawn = null; return; }
      goal = { lat: p.lat, lon: p.lon, r: p.r };
      if (!shown || jump || document.hidden) { cancelAnimationFrame(raf); raf = 0; shown = { ...goal }; put(); return; }
      if (!raf && away(goal, shown) >= seen() / 2) { last = performance.now(); raf = requestAnimationFrame(step); }
    },
    get: () => shown,
  };
}
