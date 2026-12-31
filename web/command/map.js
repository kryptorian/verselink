// The two pictures: A, the hologram deck with the star system, and B, the bridge's window and radar.
// Drawn from the shared positions only: who shares none is on no picture, only in the lists.
import { view, draw } from "./deck.js";
import { discord } from "/discord.js";
/** The mark on a pilot who is only on Discord, for words that are put together as text, and its length in letters. */
export const markOf = (p) => !p.app && p.voice ? ` ${discord().outerHTML}` : "", MARK = " ** Discord";
export const esc = (t) => String(t).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const local = (p) => Math.hypot(p.x, p.y, p.z) < 2e7;
const COLOR = (k) => `var(--s-${k})`;

/** Only what changed is drawn again, so that nothing starts over without a reason. */
export function show(e, html) { if (e.shown !== html) { e.shown = html; e.innerHTML = html; } }

/** Where a pilot is in the star system, or null when nobody can say. */
function place(p, globes) {
  const s = p.share;
  if (!s?.pos) return null;
  if (!local(s.pos)) return s.pos;
  // On the ground: at the planet, or at the one that this moon goes around.
  const g = globes.find((g) => [g.name, g.also].some((n) => n && n.toLowerCase() === s.on.toLowerCase()));
  return g ? (g.x == null ? { on: g.of ?? g.name } : g) : null;
}
/** Our own colours for each star and the mist around it. */
const STARS = { Pyro: { sun: [1.05, .62, .42], mist: [.36, .13, .04] }, Nyx: { sun: [.8, .95, 1.25], mist: [.03, .3, .34] } }, STAR = { sun: [1, 1, 1], mist: [.02, .24, .42] };
/** The asteroid belts, by their distance from the star: Stanton's Aaron Halo and Nyx's Glaciem Ring. */
const BELT = { Stanton: 2.03e10, Nyx: 1.5e10 };
/** Where planets are drawn whose place nobody has measured: in their order from the star, spread around it. */
const TURN = [200, 322, 78, 140, 20, 262];
const HUES = { "Pyro I": "#ff8a5c", Monox: "#ffc46b", Bloom: "#c9e08a", "Pyro V": "#ff9d6e", Terminus: "#c7b7ff", "Nyx I": "#8fd0ff", "Nyx II": "#b9a8ff", Delamar: "#c9b79a", "Nyx III": "#9ff0e0", Hurston: "#ff9a4d", Crusader: "#58b8ff", ArcCorp: "#ff6a3d", microTech: "#a8ecff" }, MORE = ["#7fd4ff", "#ffb469", "#9be8c4", "#d9a6ff", "#ffd98a", "#8fb8ff"];
const rgb = (h) => [1, 3, 5].map((i) => (parseInt(h.slice(i, i + 2), 16) / 255) ** 1.6);

/** Where a name may stand around its mark, in letters; a station's stays close, so that nobody takes it for another's. */
const AROUND = [[1, -1.5], [-1, -1.5], [1, .7], [-1, .7], [1, -3.2], [-1, -3.2], [1, 2.4], [-1, 2.4], [2.6, -2.4], [-2.6, -2.4], [2.6, 1.8], [-2.6, 1.8], [1, -5], [-1, -5], [1, 4.2], [-1, 4.2]], CLOSE = [[.7, 0], [-.7, 0], [.5, -1.1], [-.5, -1.1], [.5, 1.1], [-.5, 1.1]];
/** Labels that keep clear of each other and of the marks: tries places around the mark, then gives up on the second line. */
function labels(hole, rem) {
  const box = [];
  const free = (q) => q[0] >= hole[0] && q[2] <= hole[0] + hole[2] && q[1] >= hole[1] && q[3] <= hole[1] + hole[3] && !box.some((e) => q[0] < e[2] && q[2] > e[0] && q[1] < e[3] && q[3] > e[1]);
  return {
    keep: (x, y, r) => box.push([x - r, y - r, x + r, y + r]),
    block: (x, y, w, h) => box.push([x, y, x + w, y + h]),
    put(x, y, n, s, side, size = 1, spots = AROUND) {
      for (const t of s ? [s, ""] : [""]) {
        const w = Math.max(n.length * .6, t.length * .5) * rem * size + 6, hh = (t ? 2.3 : 1.2) * rem * size;
        for (const [dx, dy] of spots) {
          const g = Math.abs(dx) * 1.3 * rem, right = dx * side > 0, a = right ? x + g : x - g - w, b = y + dy * rem - hh / 2;
          if (free([a, b, a + w, b + hh])) { box.push([a, b, a + w, b + hh]); return { x: a, y: b, w, right, t, ex: right ? a - 4 : a + w + 4, ey: b + hh / 2 }; }
        }
      }
      return null;
    },
  };
}
const f1 = (n) => n.toFixed(1);

/** A. `box` is the whole screen, `hole` what the panels leave free. */
export function deck(el, { v, c, system, state, distance, hole, box, rem, zoom }) {
  const from = c && v.pilots.find((p) => p.id === c.who);
  const stations = (v.stations ?? []).filter((g) => g.system === system);
  // Where the places are known, a planet that nobody has placed yet is left out instead of being drawn anywhere.
  const globes = v.globes.filter((g) => g.system === system && (g.x != null || !stations.length));
  const seen = v.pilots.map((p) => ({ p, at: p.share?.system === system ? place(p, globes) : null, s: state(p, c), d: distance(p, c) })).filter((x) => x.at);
  const top = Math.max(2e10, ...seen.filter((x) => !x.at.on).map((x) => Math.hypot(x.at.x, x.at.y)), ...globes.filter((g) => g.x != null).concat(stations).map((g) => Math.hypot(g.x, g.y)));
  // Near the star there is more room than the numbers would give it.
  const R = (r) => 14.8 * Math.sqrt(r / top), xz = (q) => { if (q.on) { const g = put.find((o) => o.name === q.on); return g ? [g.x, g.z] : [6, 0]; } const r = Math.hypot(q.x, q.y), k = Math.max(R(r), 1.9), a = Math.atan2(q.y, q.x); return [k * Math.cos(a), -k * Math.sin(a)]; };
  const cam = view(hole), put = [], planets = globes.filter((g) => !g.of);
  planets.forEach((g, i) => { const k = 4.6 + i * 9.8 / Math.max(1, planets.length - 1), a = TURN[i % 6] * Math.PI / 180, [x, z] = g.x == null ? [k * Math.cos(a), -k * Math.sin(a)] : xz(g); if (!put.some((o) => Math.hypot(o.x - x, o.z - z) < .5)) put.push({ name: g.name, label: g.also === "Levski" ? g.also : g.name, x, z, y: .55, r: .55, c: rgb(HUES[g.name] ?? MORE[put.length % MORE.length]) }); });
  // Pilots who are close together would sit on each other: they stand around the spot instead, the caller nearest to it.
  const spots = [];
  for (const d of [...seen].sort((a, b) => (b.p === from) - (a.p === from) || (a.d.m ?? 1e99) - (b.d.m ?? 1e99))) {
    const [x0, z0] = xz(d.at), ok = (x, z) => !spots.some((o) => Math.hypot(o.x - x, o.z - z) < 2.5) && !put.some((o) => Math.hypot(o.x - x, o.z - z) < 1.35) && Math.hypot(x, z) > 1.8;
    let x = x0, z = z0;
    const a0 = d.p === from ? Math.PI / 2 : Math.atan2(z0, x0);
    for (let i = 0; i < 160 && !ok(x, z); i++) { const a = a0 + (i % 2 ? 1 : -1) * Math.ceil((i % 14) / 2) * .45, k = 1.5 + Math.floor(i / 14) * .8; x = x0 + k * Math.cos(a); z = z0 + k * Math.sin(a); }
    spots.push({ ...d, x, z, h: d.p === from ? 1 : 1.7 });
  }
  const canvas = el.querySelector("canvas"), belt = BELT[system] ? R(BELT[system]) : 0;
  canvas.hidden = !draw(canvas, cam, box[0], box[1], zoom, put, belt, STARS[system] ?? STAR);
  // The light over the table and the star's glow only move when effects are on (command.css).
  { const [x, y] = cam.at(0, .5, 0), w = cam.f * 18 / cam.D; el.querySelector(".fx").style.cssText = `--x:${f1(x)}px;--y:${f1(y)}px;--w:${f1(w)}px;--s:${cam.S.toFixed(3)};--sun:rgb(${(STARS[system] ?? STAR).sun.map((n, i) => Math.min(255, n * [255, 190, 110][i] | 0))})`; }

  const ring = (x, z, r) => { let d = ""; for (let i = 0; i <= 40; i++) { const a = i * Math.PI / 20, [sx, sy] = cam.at(x + r * Math.cos(a), 0, z + r * Math.sin(a)); d += `${i ? "L" : "M"}${f1(sx)} ${f1(sy)}`; } return `${d}Z`; };
  let s = `<defs><filter id="dg" x="-60%" y="-60%" width="220%" height="220%"><feGaussianBlur stdDeviation="${f1(rem * .55)}"/></filter><linearGradient id="db" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="#ffb040" stop-opacity=".6"/><stop offset="1" stop-color="#ffb040" stop-opacity="0"/></linearGradient></defs>`, o = "";
  if (canvas.hidden) { for (const r of [...put.map((g) => Math.hypot(g.x, g.z)), 18]) s += `<path d="${ring(0, 0, r)}" class="orbit"/>`; const [x, y, k] = cam.at(0, .5, 0); s += `<circle cx="${f1(x)}" cy="${f1(y)}" r="${f1(k * .95)}" fill="#ffe2b0"/>`; for (const g of put) { const [a, b, q] = cam.at(g.x, g.y, g.z); s += `<circle cx="${f1(a)}" cy="${f1(b)}" r="${f1(q * g.r)}" fill="rgb(${g.c.map((n) => n ** .62 * 255 | 0)})"/>`; } }
  const at = labels(hole, rem), call = spots.find((d) => d.p === from);
  for (const d of spots) { [d.sx, d.sy, d.k] = cam.at(d.x, d.h, d.z); [d.bx, d.by] = cam.at(d.x, 0, d.z); at.keep(d.sx, d.sy, .55 * rem); }
  for (const g of put) { [g.sx, g.sy, g.k] = cam.at(g.x, g.y, g.z); at.keep(g.sx, g.sy, g.k * g.r); }
  { const [x, y, k] = cam.at(0, .5, 0); at.keep(x, y, k); }
  // Stations in space lie on the table: a small hull with two arms and a light, our own sign.
  const docks = stations.map((g) => { const [x, z] = xz(g), [sx, sy, k] = cam.at(x, 0, z), q = Math.max(.3 * rem, Math.min(.62 * rem, k * .24)); at.keep(sx, sy, q); return { name: g.name, sx, sy, q }; });
  for (const { sx: x, sy: y, q } of docks) s += `<path class="dock" d="M${f1(x - q)} ${f1(y)}H${f1(x - q * .5)}M${f1(x + q * .5)} ${f1(y)}H${f1(x + q)}M${f1(x - q)} ${f1(y - q * .4)}V${f1(y + q * .4)}M${f1(x + q)} ${f1(y - q * .4)}V${f1(y + q * .4)}M${f1(x)} ${f1(y - q * .7)}L${f1(x + q * .5)} ${f1(y)}L${f1(x)} ${f1(y + q * .7)}L${f1(x - q * .5)} ${f1(y)}Z"/>`;
  // The call: rings on the table and a light over it.
  if (call) {
    for (const [r, a] of [[.5, .95], [.9, .7], [1.35, .42], [1.9, .22]]) s += `<path d="${ring(call.x, call.z, r)}" fill="none" stroke="#ffb040" stroke-width="2" opacity="${a}" class="fx-ring"/>`;
    const [x0, y0, k] = cam.at(call.x, 0, call.z), [x1, y1] = cam.at(call.x, 6.5, call.z);
    s += `<path d="M${f1(x0 - k * .16)} ${f1(y0)}L${f1(x1 - k * .6)} ${f1(y1)}H${f1(x1 + k * .6)}L${f1(x0 + k * .16)} ${f1(y0)}Z" fill="url(#db)"/>`;
    for (const d of spots.filter((d) => d.s[0] === "coming")) { const [mx, my] = cam.at((d.x + call.x) / 2, Math.max(d.h, call.h) + 1.6, (d.z + call.z) / 2); s += `<path d="M${f1(d.sx)} ${f1(d.sy)}Q${f1(mx)} ${f1(my)} ${f1(call.sx)} ${f1(call.sy)}" class="route"/>`; }
  }
  for (const d of spots) {
    const k = d.s[0], q = Math.max(.42 * rem, Math.min(rem, d.k * .34)), t = call && d !== call ? Math.atan2(call.sy - d.sy, call.sx - d.sx) : -Math.PI / 2;
    const P = (a, r) => `${f1(d.sx + Math.cos(t + a) * r)} ${f1(d.sy + Math.sin(t + a) * r)}`;
    s += `<g style="color:${COLOR(k)}"><path d="M${f1(d.sx)} ${f1(d.sy)}L${f1(d.bx)} ${f1(d.by)}" stroke="currentColor" opacity=".6"/><path d="${ring(d.x, d.z, .22)}" fill="none" stroke="currentColor" stroke-width="1.4" opacity=".9"/><circle cx="${f1(d.sx)}" cy="${f1(d.sy)}" r="${f1(q * 1.5)}" fill="currentColor" opacity=".55" filter="url(#dg)"/><path d="M${P(0, q * 1.25)}L${P(2.45, q)}L${P(Math.PI, q * .35)}L${P(-2.45, q)}Z" fill="currentColor"/></g>`;
  }
  // Words last, the caller's first, so that they get the best places.
  for (const d of spots) {
    const l = at.put(d.sx, d.sy, d.p.name + (markOf(d.p) && MARK), d === call ? d.s[1] : d.d.m != null ? `${d.s[1]}, ${d.d.t}` : d.s[1], d === call || d.sx > hole[0] + hole[2] * .8 || (call && d.sx < call.sx) ? (d === call ? 1 : -1) : 1);
    if (l) s += `<path d="M${f1(d.sx)} ${f1(d.sy)}L${f1(l.ex)} ${f1(l.ey)}" stroke="${COLOR(d.s[0])}" opacity=".55"/>`;
    const b = l ?? { x: d.sx - rem, y: d.sy - rem, w: 2 * rem, right: true, t: "" };
    o += `<button type="button" class="k-tag${l ? "" : " bare"}" data-pilot="${esc(d.p.id)}" aria-label="${esc(`${d.p.name}: ${d.s[1]}, ${d.d.t}`)}" style="left:${f1(b.x)}px;top:${f1(b.y)}px;width:${f1(b.w)}px;--c:${COLOR(d.s[0])};text-align:${b.right ? "left" : "right"}">${l ? `<b>${esc(d.p.name)}${markOf(d.p)}</b>${b.t ? `<span>${esc(b.t)}</span>` : ""}` : ""}</button>`;
  }
  for (const g of put) {
    const w = g.label.length * .5 * rem, y = g.sy + g.k * g.r + .3 * rem;
    if (g.k > 7) { o += `<span class="pl" style="left:${f1(g.sx - w / 2)}px;top:${f1(y)}px;width:${f1(w)}px">${esc(g.label)}</span>`; if (docks.length) at.block(g.sx - w / 2, y, w, 1.2 * rem); }
  }
  // The stations' names come after everybody else's: in full where there is room, else the part that tells them apart.
  for (const g of docks) {
    const side = g.sx < hole[0] + hole[2] / 2 ? -1 : 1;
    for (const n of new Set([g.name, g.name.replace(/^(People's Service|QV Breaker Station|Transit Point) /, "")])) {
      const l = at.put(g.sx, g.sy, n, "", side, .8, CLOSE);
      if (l) { o += `<span class="dock-n" style="left:${f1(l.x)}px;top:${f1(l.y)}px;width:${f1(l.w)}px;text-align:${l.right ? "left" : "right"}">${esc(n)}</span>`; break; }
    }
  }
  const guess = planets.some((g) => g.x == null);
  if (!planets.length || !seen.length || guess) o += `<p class="deck-note" style="left:${f1(hole[0])}px;width:${f1(hole[2])}px;bottom:${f1(box[1] - hole[1] - hole[3] + .5 * rem)}px">${esc([seen.length ? "" : v.pilots.some((p) => p.share?.pos) ? `Nobody shares a position in ${system} now.` : "Nobody shares a position now, so nobody is on the map.", guess ? `${system}'s planets are in the right order, but their places are only a sketch.` : planets.length ? "" : `The planets of ${system} aren't known here.`].filter(Boolean).join(" "))}</p>`;
  show(el.querySelector("svg"), s);
  show(el.querySelector(".words"), o);
}

/** B. The window with the planet, the frame around it, and a marker for the call. */
export function bridge(el, { v, c, system, hole, box, rem, small }) {
  const [W, H] = box, top = hole[1], b = hole[1] + hole[3], u = Math.min(W / 60, H / 26), n = small ? 1 : 3;
  const img = el.querySelector("img"), k = Math.max(W / 2400, hole[3] / 640);
  img.style.cssText = `left:${f1(W / 2 - 1200 * k)}px;top:${f1(top + hole[3] / 2 - 640 * k)}px;width:${f1(2400 * k)}px;height:${f1(1400 * k)}px`;
  let st = "", r = "";
  for (let i = 1; i < n; i++) { const x = W * i / n, d = (x - W / 2) * .1; st += `<path d="M${x - u * .42 - d} 0H${x + u * .42 - d}L${x + u * .62 + d} ${b}H${x - u * .62 + d}Z" fill="url(#h1)" stroke="#000"/><path d="M${x - u * .18 - d} 0L${x - u * .28 + d} ${b}" stroke="#ffffff20" stroke-width="1.500"/>`; }
  for (let i = 0; i < W / (u * 3); i++) r += `<circle cx="${f1(u * 1.5 + i * u * 3)}" cy="${f1(b)}" r="${f1(u * .09)}" fill="#0b0c0d" stroke="#6b7274" stroke-width=".7"/>`;
  let s = `<defs><linearGradient id="h1"><stop offset="0" stop-color="#4c4a47"/><stop offset=".18" stop-color="#25272a"/><stop offset=".8" stop-color="#121416"/><stop offset="1" stop-color="#2f3336"/></linearGradient><linearGradient id="h2" x2="0" y2="1"><stop offset="0" stop-color="#565c5f"/><stop offset=".03" stop-color="#2b2f32"/><stop offset=".12" stop-color="#1b1e20"/><stop offset="1" stop-color="#0c0d0f"/></linearGradient><linearGradient id="h3" x2="0" y2="1"><stop offset="0" stop-color="#08090a"/><stop offset=".85" stop-color="#1c1f21"/><stop offset="1" stop-color="#4d5254"/></linearGradient></defs>${st}
  <path d="M0 0H${W}V${top}H${W * .72}L${W * .7} ${top + u * .5}H${W * .3}L${W * .28} ${top}H0Z" fill="url(#h3)" stroke="#000"/>
  <path d="M0 ${b - u * .9}H${W * .12}L${W * .15} ${b - u * .35}H${W * .85}L${W * .88} ${b - u * .9}H${W}V${H}H0Z" fill="url(#h2)" stroke="#000"/><path d="M${W * .15} ${b - u * .3}H${W * .85}" stroke="#ffb25c" stroke-width="2" opacity=".75"/>${r}`;
  let o = "";
  const from = c && v.pilots.find((p) => p.id === c.who), q = 1.5 * rem, x = small ? q * 2 : W * .385, y = top + hole[3] * .4;
  if (c && !c.done) {
    const t = [c.words, from?.share?.on || c.on, system].filter(Boolean).join(", "), last = v.commands ? v.log?.findLast((l) => l.by !== "pilot" && (l.call === c.id || !l.call)) : v.notes.at(-1);
    s += `<path d="M${x - q} ${y - q * .45}V${y - q}H${x - q * .45}M${x + q} ${y - q * .45}V${y - q}H${x + q * .45}M${x - q} ${y + q * .45}V${y + q}H${x - q * .45}M${x + q} ${y + q * .45}V${y + q}H${x + q * .45}" fill="none" stroke="var(--s-ask)" stroke-width="2"/><circle cx="${x}" cy="${y}" r="3.5" fill="var(--s-ask)"/>`;
    o = `<button type="button" class="k-tag k-big" data-pilot="${esc(c.who)}" style="left:${f1(x + q * 1.4)}px;top:${f1(y - 1.7 * rem)}px;max-width:${f1((small ? W - x - q * 2 : W * .235))}px;--c:var(--s-ask)"><b>${esc(c.name)}</b><span>needs support</span>${t ? `<span class="soft">${esc(t)}</span>` : ""}${last && hole[3] > 9 * rem ? `<span class="said">“${esc(last.text)}”</span>` : ""}</button>`;
  } else o = `<p class="k-tag k-big quiet" style="left:0;width:${W}px;top:${f1(y - 1.5 * rem)}px"><b>All quiet</b><span class="soft">No open calls for support</span></p>`;
  show(el.querySelector("svg"), s);
  show(el.querySelector(".words"), o);
}

/** Around the caller, by distance: every ring is farther than the one inside it. */
export function radar(v, c, rows, quiet) {
  const R = 170, from = v.pilots.find((p) => p.id === (c ? c.who : v.me));
  const near = rows.filter((r) => r.d.m != null), top = Math.max(1e7, ...near.map((r) => r.d.m)), low = Math.min(1e6, ...near.map((r) => Math.max(r.d.m, 10)));
  const at = (m) => 34 + (R - 52) * Math.log(Math.max(m, low) / low) / Math.log(top / low);
  let s = "", t = "";
  for (let i = 0; i < 72; i++) { const a = i * Math.PI / 36, q = i % 6 ? R - 5 : R - 12; t += `M${f1(Math.cos(a) * q)} ${f1(Math.sin(a) * q)}L${f1(Math.cos(a) * R)} ${f1(Math.sin(a) * R)}`; }
  s += `<circle r="${R}" fill="none" stroke="#7d8a85" stroke-width="1.6"/><path d="${t}" stroke="#93a39d"/><path class="fx-sweep" d="M0 0L${R} 0A${R} ${R} 0 0 0 ${R * .5} ${-R * .866}Z" fill="var(--s-coming)" opacity=".09"/><path d="M0-${R}V${R}M-${R} 0H${R}" stroke="#38423f"/>`;
  for (const [m, n] of [[1e4, "10 km"], [1e6, "1,000 km"], [1e8, "100,000 km"], [1e10, "10 million km"]]) if (m > low && m < top) { const r = at(m); s += `<circle r="${f1(r)}" fill="none" stroke="#56645f"/><text y="${f1(r - 3)}" text-anchor="middle" class="ring">${n}</text>`; }
  if (quiet) return `<svg viewBox="-176 -176 352 352" role="group" aria-label="Radar">${s}<text y="4" text-anchor="middle" class="none">${esc(quiet)}</text></svg>`;
  const o = from?.share?.pos, used = [[0, 0], [0, 24]];
  near.forEach((r, i) => {
    const p = r.p.share.pos, same = o && local(o) === local(p), d = at(r.d.m), k = r.s[0], col = COLOR(k);
    // The direction seen from above; where nobody can tell it, spread out.
    let a = same ? Math.atan2(-(p.y - o.y), p.x - o.x) : -1 + i * 1.1;
    for (let j = 0; j < 24 && used.some((q) => Math.hypot((q[0] - d * Math.cos(a)) / 2.2, q[1] - d * Math.sin(a)) < 27); j++) a += .3;
    const x = d * Math.cos(a), y = d * Math.sin(a), left = x > 40;
    used.push([x, y]);
    if (k === "coming") s += `<path d="M${f1(x)} ${f1(y)}L${f1(x * 16 / d)} ${f1(y * 16 / d)}" stroke="${col}" stroke-width="2" stroke-dasharray="5 4"/>`;
    s += `<g data-pilot="${esc(r.p.id)}" tabindex="0" role="button" aria-label="${esc(`${r.p.name}: ${r.s[1]}, ${r.d.t}`)}" class="blip" style="--c:${col}"><circle cx="${f1(x)}" cy="${f1(y)}" r="15" fill="transparent"/><path d="M${f1(x)} ${f1(y - 7)}l6 12h-12z"/><text x="${f1(x + (left ? -11 : 11))}" y="${f1(y + 5)}" text-anchor="${left ? "end" : "start"}" class="nm">${esc(r.p.name)}${markOf(r.p) ? ", Discord" : ""}</text></g>`;
  });
  const has = o || near.length;
  s += has ? `<circle r="9" fill="none" stroke="var(--s-ask)" stroke-width="2"/><circle r="3.5" fill="var(--s-ask)"/><text y="26" text-anchor="middle" class="ctr">${esc(from?.name ?? "You")}</text>` : "";
  if (!near.length) s += `<text y="${has ? 60 : -4}" text-anchor="middle" class="none">${has ? "Nobody else shares" : c ? `${esc(c.name)} shares` : "You share"}</text><text y="${has ? 77 : 14}" text-anchor="middle" class="none">${has ? "a position now" : "no position"}</text>`;
  return `<svg viewBox="-176 -176 352 352" role="group" aria-label="Radar around ${esc(from?.name ?? "you")}, pilots by distance">${s}</svg>`;
}
