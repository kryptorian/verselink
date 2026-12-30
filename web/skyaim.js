// Aiming at a waypoint in space by the sky. The game doesn't tell where the ship points, so nothing can be
// pinned to the waypoint in the game's picture. But the app knows where you are, and so in which direction
// the star, the planets and the stations are as seen from there. Here they are drawn around the waypoint as
// far apart as in the cockpit: once the real ones sit in their rings, the cross in the middle is the waypoint.
import { turnText } from "./spaceaim.js";
import { bodiesIn, bodyOf, isSpace, spaceNow, spaceOf } from "./navview.js";

const sub = (a, b) => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z }), dot = (a, b) => a.x * b.x + a.y * b.y + a.z * b.z;
const cross = (a, b) => ({ x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x });
const len = (a) => Math.hypot(a.x, a.y, a.z), unit = (a) => { const l = len(a) || 1; return { x: a.x / l, y: a.y / l, z: a.z / l }; };
const DEG = 180 / Math.PI, esc = (t) => String(t).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** What to aim by: { name, left (metres), marks: [{ name, kind, off (degrees), right, up, ahead (parts of a unit
 *  vector, seen with the waypoint in the middle), size (degrees across) }], goal }, nearest to the waypoint first; or null. */
export function skyAim(state, fromNose = false) {
  const f = state?.fix, a = state?.aim, g = state?.guidance, t = state?.bookmarks?.find((b) => b.id === state.target);
  if (!f || !a?.to || !g || !t || !isSpace(bodyOf(f))) return null;
  const space = bodyOf(f), here = spaceNow(state).pos, goal = { x: f.pos.x + a.to.x * g.distance_m, y: f.pos.y + a.to.y * g.distance_m, z: f.pos.z + a.to.z * g.distance_m };
  const gap = sub(goal, here), to = unit(gap), right = unit(cross(to, Math.abs(to.z) > 0.99 ? { x: 1, y: 0, z: 0 } : { x: 0, y: 0, z: 1 })), up = cross(right, to);
  const star = space.slice(7, -1);
  const things = [
    ...(star ? [{ name: `${star} (the star)`, kind: "star", pos: { x: 0, y: 0, z: 0 }, r: 7e8 }] : []),
    ...bodiesIn(state, space).filter((b) => !same(b.name, star)).map((b) => ({ name: b.name, kind: "planet", pos: b.pos, r: b.r, rough: b.rough })),
    ...state.bookmarks.filter((b) => b.id !== t.id && !b.near && ["station", "rockstation", "gate"].includes(b.kind) && b.pos && (bodyOf(b) === space || spaceOf(state, bodyOf(b)) === space) && len(b.pos) > 2e7).map((b) => ({ name: b.name, kind: "station", pos: b.pos, r: 0 })),
  ];
  const marks = things.map((o) => {
    const v = sub(o.pos, here), d = len(v), u = unit(v);
    // Too close, or a rough place that is near: its direction isn't sure.
    if (d < Math.max(5000, (o.r ?? 0) * 1.05) || (o.rough && d < 1e9)) return null;
    return { name: o.name, kind: o.kind, off: Math.acos(Math.max(-1, Math.min(1, dot(u, to)))) * DEG, right: dot(u, right), up: dot(u, up), ahead: dot(u, to), size: 2 * Math.asin(Math.min(1, (o.r ?? 0) / d)) * DEG };
  }).filter(Boolean).sort((p, q) => p.off - q.off);
  // From the nose of the ship instead, once the app knows it (`up_way`: which way is up in the cockpit).
  const n = fromNose && a.way && a.up_way, side = n && cross(a.way, a.up_way);
  return { name: t.name, left: len(gap), marks, goal: n ? { right: dot(to, side), up: dot(to, a.up_way), ahead: dot(to, a.way) } : null };
}
const same = (a, b) => a.trim().toLowerCase() === b.trim().toLowerCase();

/** What to do, in one or two sentences. */
export function skyWords(s) {
  const m = s.marks.filter((x) => x.off < 175 || x.kind === "star");
  if (!m.length) return "No planet, star or station the app knows in this system yet. Visit or calibrate one and it shows here.";
  if (m[0].off < 1.5) return `Aim straight at ${m[0].name}: your waypoint is right in front of it or behind it.`;
  const deg = (x) => `${Math.round(x.off)}°`;
  if (m.length === 1) return `Your waypoint is ${deg(m[0])} from ${m[0].name}. That gives the distance, not the side: one more known place would.`;
  return `Point at ${m[0].name}, then turn ${deg(m[0])} so that ${m[1].name} ends up ${deg(m[1])} from your nose. Roll until both are where they are drawn.`;
}

const COL = { star: "#ffd98a", planet: "#8fd0ff", station: "#7df0c4" };
/** The picture, `W` x `H` pixels; `focal`: pixels per tangent, from the game's field of view. Things outside
 *  the picture stand at its edge with the degrees to them. */
export function skySvg(s, W, H, focal) {
  const cx = W / 2, cy = H / 2, edge = { x: cx - 74, y: cy - 46 }, taken = [];
  const free = (x, y) => { let k = 0; while (taken.some((t) => Math.abs(t.x - x) < 130 && Math.abs(t.y - y) < 32) && k++ < 8) y += y > cy ? -34 : 34; taken.push({ x, y }); return y; };
  const draw = s.marks.slice(0, 7).map((m) => {
    const c = COL[m.kind], label = (x, y, txt, anchor = "middle") => `<text x="${x.toFixed(1)}" y="${y.toFixed(1)}" text-anchor="${anchor}" fill="${c}">${txt}</text>`;
    const x = (m.right / m.ahead) * focal, y = (-m.up / m.ahead) * focal;
    if (m.ahead > 0.05 && Math.abs(x) < edge.x && Math.abs(y) < edge.y) {
      const r = Math.max(13, Math.tan(m.size / 2 / DEG) * focal + 4), X = cx + x, Y = cy + y;
      if (r > Math.min(W, H)) return "";
      taken.push({ x: X, y: Y });
      return `<circle cx="${X.toFixed(1)}" cy="${Y.toFixed(1)}" r="${r.toFixed(1)}" stroke="${c}" stroke-width="2" ${m.kind === "station" ? 'stroke-dasharray="5 4"' : ""}/>${label(X, Y + r + 17, `${esc(m.name)} · ${Math.round(m.off)}°`)}`;
    }
    const l = Math.hypot(m.right, m.up) || 1, ux = m.right / l, uy = -m.up / l, k = Math.min(edge.x / Math.max(1e-6, Math.abs(ux)), edge.y / Math.max(1e-6, Math.abs(uy)));
    const X = cx + ux * k, Y = free(X, cy + uy * k), turn = Math.atan2(uy, ux) * DEG;
    return `<path d="M0 -8 L13 0 L0 8 Z" fill="${c}" stroke="none" transform="translate(${X.toFixed(1)} ${Y.toFixed(1)}) rotate(${turn.toFixed(1)})"/>${label(X, Y + (Y > cy ? -14 : 24), `${esc(m.name)} · ${Math.round(m.off)}°`)}`;
  }).join("");
  return `<svg class="sky-svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" fill="none" role="img" aria-label="Where planets and the star are around your waypoint">${draw}
    <g stroke="#ffc45a" stroke-width="2"><path d="M${cx} ${cy - 11} l11 11 -11 11 -11 -11 z"/><path d="M${cx - 34} ${cy}h16M${cx + 18} ${cy}h16M${cx} ${cy - 34}v16M${cx} ${cy + 18}v16"/></g></svg>`;
}
/** Degrees to turn by the ship's own heading number, once it is proven to follow the nose in space (aim.rs):
 *  minus = left; null when it isn't. */
export function headingTurn(state, frame) {
  const want = state?.aim?.heading_to, h = frame?.vehicle?.state?.flight?.instruments?.heading;
  return want == null || typeof h !== "number" ? null : ((want - h + 540) % 360) - 180;
}

/** The ping after a /showlocation: the middle is where your nose was then, the waypoint where it lies from
 *  there, both as wide apart as in the game; an arrow when that is outside the picture. */
export function pingSvg(s, a, W, H, focal) {
  const cx = W / 2, cy = H / 2, on = a.off != null && a.off < 5, col = a.off == null ? "#ffc45a" : on ? "#5ff0a0" : a.off < 45 ? "#ffc45a" : "#ff8f6b";
  const nose = `<path d="M${cx - 30} ${cy}h20M${cx + 10} ${cy}h20M${cx} ${cy - 30}v20M${cx} ${cy + 10}v20" stroke="#3fe0ff" stroke-width="2"/>`;
  let mark = "";
  const g = s.goal;
  if (on) mark = `<path d="M${cx} ${cy - 15}l15 15-15 15-15-15z" stroke="${col}" stroke-width="3"/>`;
  else if (a.step === 2) mark = `<path d="M${cx} ${cy - 44}V${cy - 120}" stroke="${col}" stroke-width="7"/><path d="M${cx} ${cy - 150}l20 32h-40z" fill="${col}"/>`;
  else if (g) {
    const x = (g.right / g.ahead) * focal, y = (-g.up / g.ahead) * focal, l = Math.hypot(g.right, g.up) || 1, ux = g.right / l, uy = -g.up / l;
    if (g.ahead > 0.05 && Math.abs(x) < cx - 60 && Math.abs(y) < cy - 60) {
      const X = cx + x, Y = cy + y, d = Math.hypot(x, y);
      mark = `${d > 70 ? `<line x1="${cx + ux * 40}" y1="${cy + uy * 40}" x2="${X - ux * 26}" y2="${Y - uy * 26}" stroke="${col}" stroke-width="3" stroke-dasharray="2 9" stroke-linecap="round"/>` : ""}<path d="M${X} ${Y - 18}l18 18-18 18-18-18z" stroke="${col}" stroke-width="3"/><circle class="sky-wave" cx="${X}" cy="${Y}" r="24" stroke="${col}" stroke-width="2"/>`;
    } else {
      const turn = Math.atan2(uy, ux) * DEG, at = (k) => `translate(${(cx + ux * k).toFixed(1)} ${(cy + uy * k).toFixed(1)}) rotate(${turn.toFixed(1)})`;
      mark = [0, 1, 2].map((k) => `<path class="sky-go" style="animation-delay:${k * 0.18}s" d="M-9 -20L11 0-9 20" transform="${at(78 + k * 26)}" stroke="${col}" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/>`).join("");
    }
  }
  return `<svg class="sky-svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" fill="none" role="img" aria-label="Where your waypoint is from your nose"><circle class="sky-ping" cx="${cx}" cy="${cy}" r="60" stroke="${col}" stroke-width="2"/>${nose}${mark}</svg>`;
}
/** What the ping says: [the turn, why or what next]. `seen`: the waypoint is inside the picture. */
export function pingWords(a, frameTurn, seen) {
  if (a.step === 1) return ["Fly straight 10 s, then /showlocation", "The app is finding which way you face, step 1 of 2"];
  if (a.step === 2) return ["Pull up 45°, fly straight 10 s, /showlocation", `${a.missed ? "That turn went the wrong way, so it learns again. " : ""}No roll, no left or right. Step 2 of 2`];
  if (a.off < 5) return ["Straight at it", "Keep going"];
  return [frameTurn ?? turnText(a), `${seen ? "Bring what you see behind the diamond under the cross" : "From where your nose was. Don't roll"}. Then fly straight a few seconds and /showlocation`];
}

/** The overlay. `fov`: the game's field of view in degrees across the screen. `ping`: shows where to turn at
 *  each /showlocation for `hold` seconds, then fades; else the sky around the waypoint, all the time. */
export function mountSkyAim(panel, { fov = 90, ping = true, hold = 20, least = 0, dist, wide = () => window.screen.width }) {
  panel.innerHTML = `<div class="sky-pic"></div><div class="sky-top"><b></b><span></span></div><div class="sky-turn" hidden></div><p class="sky-say"></p>`;
  panel.classList.toggle("ping", ping);
  const pic = panel.querySelector(".sky-pic"), top = panel.querySelector(".sky-top"), turn = panel.querySelector(".sky-turn"), say = panel.querySelector(".sky-say");
  const put = (e, t) => { if (e.textContent !== t) e.textContent = t; };
  let was = "";
  return (state, frame) => {
    const a = state.aim, left = ping && state.fix ? hold - (Date.now() - state.fix.at_ms) / 1000 : 1;
    // Longer while there is something to read first.
    if (left + (ping && a?.step ? 10 : 0) <= 0) return false;
    const s = skyAim(state, ping);
    if (!s) return false;
    const W = panel.clientWidth, H = panel.clientHeight, focal = wide() / 2 / Math.tan(fov / 2 / DEG), h = headingTurn(state, frame), r = Math.round(Math.abs(h ?? 0));
    const key = `${W}|${H}|${s.name}|${ping ? state.fix.at_ms + a.step : s.marks.map((m) => `${m.name}${m.right.toFixed(3)}${m.up.toFixed(3)}`).join()}`;
    if (key !== was && W && H) { was = key; pic.innerHTML = ping ? pingSvg(s, a, W, H, focal) : skySvg(s, W, H, focal); }
    panel.style.opacity = ping ? Math.max(least, Math.min(1, (left + (a.step ? 10 : 0)) / 3)).toFixed(2) : "";
    put(top.firstElementChild, `◆ ${s.name}`);
    put(top.lastElementChild, `${dist(s.left)}${!ping && a.off != null && a.step !== 1 ? ` · you flew ${Math.round(a.off)}° off it at your last /showlocation` : ""}`);
    const up = Math.round(a.level ?? 0), live = h == null ? null : `${r < 3 ? "Left and right: on it" : h > 0 ? `Turn ${r}° right ▸` : `◂ Turn ${r}° left`}${Math.abs(up) >= 3 ? ` · ${Math.abs(up)}° ${up > 0 ? "above" : "below"} level` : ""}`;
    const [go, why] = ping ? pingWords(a, a.step ? null : live, !!pic.querySelector(".sky-wave")) : [live, skyWords(s)];
    turn.hidden = !go;
    if (go) { put(turn, go); turn.dataset.ok = (ping && a.off != null && a.off < 5) || (h != null && r < 3) ? "1" : "0"; }
    put(say, why);
    return true;
  };
}
/** Made-up places for the preview on the Overlays page. */
export function sampleSky(turned = false) {
  const pos = { x: 6.4e9, y: -3.8e9, z: 0 }, space = "Space (Nyx)", at = (right, up, d) => { const a = 0.6 + right / DEG, e = up / DEG; return { x: pos.x + d * Math.cos(e) * Math.cos(a), y: pos.y - d * Math.cos(e) * Math.sin(a), z: pos.z + d * Math.sin(e) }; };
  const u = at(0, 0, 1), body = (id, name, kind, p) => ({ id, name, kind, pos: p, local: p, body: space, body_key: space, frame: space, path: ["Nyx"] });
  const w = at(turned ? -58 : -17, -7, 1), way = unit(sub(w, pos)), up_way = unit(cross(cross(way, { x: 0, y: 0, z: 1 }), way));
  return { target: 1, fix: { pos, at_ms: Date.now(), body: space, body_key: space, frame: space, path: ["Nyx"] }, guidance: { distance_m: 63000 }, aim: { step: 0, off: turned ? 58 : 18, right: turned ? 58 : 17, up: 7, way, up_way, to: { x: u.x - pos.x, y: u.y - pos.y, z: 0 } },
    spins: {}, spin_detail: { "Nyx I": { cx: at(-13, 0, 6e7).x, cy: at(-13, 0, 6e7).y, r_m: 1e6 } },
    bookmarks: [body(1, "My wreck", "wreck", at(0, 0, 63000)), body(2, "Station Delta", "station", at(15, -9, 2.4e5)), { ...body(3, "Camp", "base", at(-13, 0, 6e7)), body: "Nyx I", body_key: "Nyx I" }] };
}
