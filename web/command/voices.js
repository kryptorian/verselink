// The third look, Roleplay: no map, no radar and no distances. The squad sits around the station and each
// pilot's seat shows what they answered. Nothing here reads a shared position. The bars around the station
// stand up at whoever speaks; speech.js moves them. Here they are drawn still: low, and higher at a speaker.
import { view } from "./deck.js";
import { esc, show, markOf, MARK } from "./map.js";
import { ROWS, place, speaks } from "./speech.js";
const f1 = (n) => n.toFixed(1), RAD = Math.PI / 180, ORDER = ["coming", "hold", "no", "none", "own"];

/** Who sits where, in degrees: the caller in front, the others around from the left, grouped by their answer. */
function seats(v, c, state) {
  const all = v.pilots.map((p) => ({ p, s: state(p, c) })), from = c && all.find((x) => x.p.id === c.who), rest = all.filter((x) => x !== from);
  const groups = ORDER.map((k) => ({ k, l: rest.filter((x) => x.s[0] === k) })).filter((g) => g.l.length), gap = 5;
  if (from) { from.a = 270; from.r = 11.4; }
  // Without a call the first group sits in front: behind the station its name would cover them.
  const start = from ? 238 : 90, whole = from ? 296 : 360, each = (whole - gap * (groups.length + (from ? 1 : 0))) / Math.max(1, rest.length), two = rest.length > 9;
  let a = start - gap / 2, n = 0;
  const arcs = from ? [{ k: "ask", a0: 241, a1: 299 }] : [];
  for (const g of groups) {
    // One pilot alone needs no whole circle.
    const w = Math.min(each, 62), extra = (each - w) * g.l.length;
    a -= extra / 2;
    arcs.push({ k: g.k, a0: a - w * g.l.length, a1: a });
    for (const x of g.l) { x.a = a - w / 2; x.r = two ? (n++ % 2 ? 12.9 : 10.2) : 11.4; a -= w; }
    a -= extra / 2 + gap;
  }
  return { list: from ? [from, ...rest] : rest, arcs };
}

export function voices(el, { v, c, state, hole, box, rem, small, initials, said }) {
  el.querySelector("canvas").hidden = true;
  const up = (small ? 2.2 : 4.2) * rem, cam = view([hole[0], hole[1] + up, hole[2], Math.max(60, hole[3] - up)]);
  const at = (r, a, y = 0) => cam.at(r * Math.cos(a * RAD), y, -r * Math.sin(a * RAD)), P = (q) => `${f1(q[0])} ${f1(q[1])}`;
  const arc = (r, a0, a1, back) => { const n = Math.max(2, Math.ceil(Math.abs(a1 - a0) / 4)); let d = ""; for (let i = 0; i <= n; i++) d += `${i || back ? "L" : "M"}${P(at(r, a0 + (a1 - a0) * i / n))}`; return d; };
  const band = (r0, r1, a0, a1) => `${arc(r0, a0, a1)}${arc(r1, a1, a0, true)}Z`;
  const { list, arcs } = seats(v, c, state);

  // The table.
  let s = `<defs><filter id="vb" x="-80%" y="-80%" width="260%" height="260%"><feGaussianBlur stdDeviation="${f1(rem * .5)}"/></filter><radialGradient id="vc"><stop offset="0" stop-color="#fff4dc"/><stop offset=".16" stop-color="#ffd28a" stop-opacity=".9"/><stop offset=".45" stop-color="#ffb24d" stop-opacity=".28"/><stop offset="1" stop-color="#ffa030" stop-opacity="0"/></radialGradient><radialGradient id="vt"><stop offset="0" stop-color="#0b4f7c" stop-opacity=".55"/><stop offset=".65" stop-color="#062b47" stop-opacity=".45"/><stop offset="1" stop-color="#041a2c" stop-opacity=".15"/></radialGradient></defs>`;
  let thin = "", spokes = "", ticks = "", long = "";
  for (let r = 2; r < 18; r += 2) thin += `${arc(r, 0, 360)}Z`;
  for (let a = 0; a < 360; a += 10) { spokes += `M${P(at(2, a))}L${P(at(17.6, a))}`; long += `M${P(at(18.6, a + 1))}L${P(at(19.3, a + 1))}`; }
  for (let a = 0; a < 360; a += 2) ticks += `M${P(at(18.55, a))}L${P(at(18.8, a))}`;
  s += `<path d="${arc(18, 0, 360)}Z" fill="url(#vt)" stroke="#2f9fd6" stroke-width="2.2" opacity=".9"/><path d="${arc(18.4, 0, 360)}Z" class="v-l" stroke="#2f9fd6" opacity=".45"/><path d="${thin}" class="v-l" stroke="#2f86b4" opacity=".3"/><path d="${spokes}" class="v-l" stroke="#2f86b4" opacity=".16"/><path d="${ticks}" class="v-l" stroke="#49b9ef" opacity=".5"/><path d="${long}" fill="none" stroke="#49b9ef" stroke-width="2.4" opacity=".6"/>`;
  for (const g of arcs) s += `<g style="color:var(--s-${g.k})"><path d="${band(8.9, 14.2, g.a0, g.a1)}" fill="currentColor" opacity="${g.k === "none" ? .1 : .17}"/><path d="${band(14.6, 15.1, g.a0, g.a1)}" fill="currentColor" opacity=".22"/><path d="${arc(14.2, g.a0, g.a1)}" fill="none" stroke="currentColor" stroke-width="3" opacity=".95"/><path d="${arc(8.9, g.a0, g.a1)}" class="v-l" stroke="currentColor" opacity=".7"/></g>`;

  // The bars, back to front, one path for each colour and side so that the core stands between them.
  const command = speaks(true), loud = list.map((x) => ({ ...x, on: speaks(false, x.p.name) })).filter((x) => x.on || !["none", "own"].includes(x.s[0])), bars = { back: {}, front: {} };
  let seed = 11;
  const rnd = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  ROWS.forEach(([R, n], k) => {
    for (let i = 0; i < n; i++) {
      const a = i * 360 / n;
      let lift = command ? .5 : .12, top = 0, who = "";
      for (const x of loud) { const d = Math.abs((a - x.a + 540) % 360 - 180), q = (x.on ? 1.2 : x.s[0] === "ask" ? .4 : x.s[0] === "coming" ? .32 : .2) * Math.exp(-d * d / 150) * (1.1 - k * .2); lift += q; if (q > top) { top = q; who = x.s[0]; } }
      const t = Math.max(.1, Math.min(1.6, lift) * (.55 + rnd() * .95) * 1.5), side = bars[a < 180 ? "back" : "front"], key = top > .12 ? who : "", o = side[key] ??= ["", ""];
      o[0] += `M${P(at(R, a))}L${P(at(R, a, t))}`;
      o[1] += `M${P(at(R, a))}L${P(at(R, a, t * .5))}`;
    }
  });
  const wide = f1(Math.max(1, cam.at(0, 0, 0)[2] * .055)), wall = (b) => Object.entries(b).map(([k, [d, e]]) => `<g class="fx-bar" fill="none" stroke="${k ? `var(--s-${k})` : "#4fc8ff"}" stroke-width="${wide}"><path d="${d}" opacity=".5"/><path d="${e}" opacity=".75"/></g>`).join("");
  s += wall(bars.back);
  const [x0, y0, k0] = cam.at(0, 1.7, 0);
  s += `<circle cx="${f1(x0)}" cy="${f1(y0)}" r="${f1(k0 * 2.9)}" fill="url(#vc)"/>`;
  const hoop = (r, x, z) => { let d = ""; for (let i = 0; i <= 48; i++) { const t = i * Math.PI / 24, a = r * Math.cos(t), b = r * Math.sin(t), y = b * Math.cos(x), q = -b * Math.sin(x); d += `${i ? "L" : "M"}${P(cam.at(a * Math.cos(z) - y * Math.sin(z), 1.7 + a * Math.sin(z) + y * Math.cos(z), q))}`; } return d; };
  s += `<g fill="none" stroke="#ffd59a" stroke-width="1.6"><path d="${hoop(1.3, .2, 0)}" opacity=".95"/><path d="${hoop(1.3, 1.2, .5)}${hoop(1.3, 1.2, -.5)}${hoop(1.3, 1.5, 1.4)}" opacity=".6"/><path d="${hoop(.85, .9, 0)}${hoop(.85, 1.2, 1.1)}${hoop(.85, 1.2, 2.1)}" opacity=".75"/></g>`;
  s += wall(bars.front);

  // The seats, and a line to the station for everybody who answered.
  const hex = (x, r) => { const q = [x.r * Math.cos(x.a * RAD), -x.r * Math.sin(x.a * RAD)]; let d = ""; for (let i = 0; i < 6; i++) d += `${i ? "L" : "M"}${P(cam.at(q[0] + r * Math.cos(i * 60 * RAD), .05, q[1] + r * Math.sin(i * 60 * RAD)))}`; return `${d}Z`; };
  const tight = list.length > 10 ? .72 : 1;
  for (const x of [...list].sort((a, b) => Math.sin(b.a * RAD) - Math.sin(a.a * RAD))) {
    const [px, py, k] = at(x.r, x.a), on = x.s[0] !== "none";
    s += `<g style="color:var(--s-${x.s[0]})"${x.p.away ? ' opacity=".45"' : ""}><ellipse cx="${f1(px)}" cy="${f1(py)}" rx="${f1(k * .85 * tight)}" ry="${f1(k * .55 * tight)}" fill="currentColor" opacity=".6" filter="url(#vb)"/><path d="${hex(x, .95 * tight)}" fill="none" stroke="currentColor" stroke-width="2"/><path d="${hex(x, 1.28 * tight)}${hex(x, 1.6 * tight)}" class="v-l" stroke="currentColor" opacity=".35"/>${on && x.s[0] !== "own" ? `<path d="M${P(at(8.7, x.a, .2))}Q${P(at(7.5, x.a, 1.5))} ${P(at(6.3, x.a, .2))}" class="v-l" stroke="currentColor" style="stroke-width:2.4;stroke-dasharray:6 4" data-flow=""/>` : ""}</g>`;
  }

  // The words: where two would cover each other, the later one gets shorter.
  const taken = [], [W0, W1, H0] = [hole[0] + 2, hole[0] + hole[2] - 2, hole[1]];
  const hit = (q) => taken.some((e) => q[0] < e[2] && q[2] > e[0] && q[1] < e[3] && q[3] > e[1]);
  const size = Math.max(1.45 * rem, Math.min((small ? 2 : 3) * rem, cam.at(0, 0, 0)[2] * 1.75 * tight)), wOf = (t, k) => t.length * k * rem;
  const cut = (t) => t.length > 32 ? `${t.slice(0, 31).trimEnd()}…` : t;
  let o = "";
  const core = said?.command ? cut(said.command) : "";
  { const w = Math.max(wOf(v.station, .62), wOf(core, .5)) + .8 * rem, two = core && !small, hh = (two ? 2.6 : 1.4) * rem, y = list.length > 10 ? y0 + k0 * 1.45 : y0 - k0 * 1.5 - hh; taken.push([x0 - w / 2, y, x0 + w / 2, y + hh]); o += `<div class="v-seat s-ask" data-station="" style="left:${f1(x0)}px;top:${f1(y)}px"><b>${esc(v.station)}</b>${two ? `<span>“${esc(core)}”</span>` : ""}</div>`; }
  for (const x of [...list].sort((a, b) => (b.s[0] === "ask") - (a.s[0] === "ask") || ORDER.indexOf(a.s[0]) - ORDER.indexOf(b.s[0]))) {
    const [px, py] = at(x.r, x.a), q = said?.[x.p.id] ? `“${cut(said[x.p.id])}”` : x.p.away ? "Away" : x.s[1];
    let best = null;
    for (const lines of small ? [1, 0] : [2, 1, 0]) {
      const w = Math.max(size, lines ? wOf(x.p.name + (markOf(x.p) && MARK), .62) : 0, lines > 1 ? wOf(q, .5) + .8 * rem : 0), hh = size + [0, 1.25, 2.5][lines] * rem, cx = Math.min(W1 - w / 2, Math.max(W0 + w / 2, px)), y = Math.max(H0, py - .5 * rem - hh), b = [cx - w / 2, y, cx + w / 2, y + hh];
      if (!hit(b) || !lines) { best = { b, lines, cx, y }; break; }
    }
    taken.push(best.b);
    o += `<button type="button" class="v-seat s-${x.s[0]}" data-pilot="${esc(x.p.id)}" data-name="${esc(x.p.name)}" aria-label="${esc(`${x.p.name}: ${x.p.away ? "Away" : x.s[1]}`)}" style="left:${f1(best.cx)}px;top:${f1(best.y)}px;--a:${f1(size)}px"><i class="k-av">${esc(initials(x.p.name))}</i>${best.lines ? `<b>${esc(x.p.name)}${markOf(x.p)}</b>` : ""}${best.lines > 1 ? `<span>${esc(q)}</span>` : ""}</button>`;
  }
  { const [x, y] = cam.at(0, 1.7, 0); el.querySelector(".fx").style.cssText = `--x:${f1(x)}px;--y:${f1(y)}px;--w:${f1(cam.f * 18 / cam.D)}px;--s:${cam.S.toFixed(3)};--sun:#ffbe6e`; }
  show(el.querySelector("svg"), s);
  show(el.querySelector(".words"), o);
  place(el, { cam, list, rem, box });
}
