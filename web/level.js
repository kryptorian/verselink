// The small level mark in the waypoint compass, for flying in the dark: is the way you fly going up,
// level or down, and how close is the ground below. The telemetry has no pitch or roll, so this is
// the ship's path (climb rate against speed), not where its nose points.
const DEG = 180 / Math.PI;
const NEAR = 1000; // metres: the ground comes into the picture below this
const TRUST = 3000; // metres: higher up the game's height isn't always the height over the ground
const SINK = 15; // m/s: slower than this is a landing, not a danger

/** Path angle in degrees, up is positive, from climb rate and speed (both m/s). */
export function pathAngle(vs, speed) {
  if (!Number.isFinite(vs) || Math.abs(vs) < 1) return 0;
  return Math.asin(Math.max(-1, Math.min(1, vs / Math.max(Math.abs(vs), speed || 0)))) * DEG;
}

/** How fast the ground comes closer (m/s), from heights [{ t (ms), m }]. The middle value, so one cliff or roof doesn't count. */
export function closing(list) {
  const v = list.slice(1).map((x, i) => ((list[i].m - x.m) * 1000) / (x.t - list[i].t)).sort((a, b) => a - b);
  return v.length < 3 ? 0 : v[Math.floor(v.length / 2)];
}

/** Seconds until the ground if nothing changes, or null while that is no worry. */
export function toGround(m, rate) {
  if (!(m > 0) || m > TRUST || rate < SINK) return null;
  const s = m / rate;
  return s < 10 ? s : null;
}

/** Draws into `el`. Returns update(frame), for every telemetry frame. */
export function mountLevel(el) {
  el.hidden = true;
  el.innerHTML = `<svg viewBox="0 0 64 40" aria-hidden="true"><path class="lv-zero" d="M2 16H14M50 16H62"/><g class="lv-ship"><path d="M17 18.5 20 12.5 25 14.5 38 13.8 47 16.6 38 18.8Z"/></g><g class="lv-ground"><path d="M4 0H60M10 1l-4 5M20 1l-4 5M30 1l-4 5M40 1l-4 5M50 1l-4 5M60 1l-4 5"/></g></svg><b></b>`;
  const ship = el.querySelector(".lv-ship"), ground = el.querySelector(".lv-ground"), text = el.querySelector("b");
  let angle = null, last = 0, heights = [], key = "";
  return (frame, now = Date.now()) => {
    const fl = frame?.vehicle?.state?.flight, i = fl?.instruments;
    // Only near a planet or moon (the game gives an altitude only there), and not while landed.
    const on = typeof i?.altitude === "number" && fl.state?.is_landed !== true;
    if (el.hidden === on) el.hidden = !on;
    if (!on) { angle = null; heights = []; return; }
    const goal = pathAngle(i.vertical_speed_indicator ?? 0, i.speed), m = i.radar_altitude > 0 ? i.radar_altitude : null;
    angle = angle == null || now - last > 1000 ? goal : angle + (goal - angle) * (1 - Math.exp(-(now - last) / 200));
    last = now;
    const end = heights.at(-1);
    if (m == null || (end && now - end.t > 1000)) heights = [];
    if (m != null && (!heights.length || now - end.t >= 100)) { heights.push({ t: now, m }); if (heights.length > 9) heights.shift(); }
    const left = m == null ? null : toGround(m, closing(heights));
    const a = Math.round(angle), size = Math.abs(angle);
    // Small angles are drawn bigger, or nobody would see them.
    const turn = Math.round(Math.sign(angle) * Math.min(40, 4 * size ** 0.7)), y = m == null || m > NEAR ? null : Math.round((23 + 11 * Math.sqrt(m / NEAR)) * 2) / 2;
    const tone = left != null ? (left < 5 ? "bad" : "warn") : a > 0 ? "up" : a < 0 ? "down" : "level";
    const say = left != null ? `${Math.max(1, Math.round(left))} s` : a === 0 ? "level" : `${a > 0 ? "▲" : "▼"} ${Math.abs(a)}°`;
    const k = `${turn}|${y}|${tone}|${say}`;
    if (k === key) return;
    key = k;
    el.dataset.tone = tone;
    text.textContent = say;
    ship.setAttribute("transform", `rotate(${-turn} 32 16)`);
    ground.style.display = y == null ? "none" : "";
    if (y != null) ground.setAttribute("transform", `translate(0 ${y})`);
  };
}
