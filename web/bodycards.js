// The body cards in seven designs, all our own drawings (SVG). There is no drawing loop: a card is drawn again only
// when something on it changes, so all of them suit a low-end PC. The one thing that can move is the dot that
// follows the small heartbeat (minibeat.js).
import { BODY, BodyModel, cardsOff } from "./bodymodel.js";
import { MiniBeat, beatLine } from "./minibeat.js";

export const DESIGNS = [["first", "What needs you first"], ["dials", "Precision dials"], ["rows", "Readout rows"], ["tubes", "Liquid capsules"], ["hex", "Honeycomb"], ["trend", "Trends, last 10 minutes"], ["scan", "Cards, compact"]];
export const isDesign = (v) => DESIGNS.some(([k]) => k === v);

// Our own line icons, 24 x 24.
const ICON = {
  health: "M9 3h6v6h6v6h-6v6H9v-6H3V9h6Z",
  heart: "M12 20s-8-5-8-11a4.500 4.500 0 0 1 8-2.800A4.500 4.500 0 0 1 20 9c0 6-8 11-8 11Z",
  oxygen: "M12 3v8M12 9l-3 3M12 9l3 3M9 7C5 7 3 13 3 18c0 3 6 2 6-1ZM15 7c4 0 6 6 6 11 0 3-6 2-6-1Z",
  thirst: "M12 3c4 5 6.500 8 6.500 11.500a6.500 6.500 0 0 1-13 0C5.500 11 8 8 12 3ZM9 15a3 3 0 0 0 3 3",
  hunger: "M6 3v6a2.500 2.500 0 0 0 5 0V3M8.500 3v18M17.500 21v-7H15c0-6 1-10 2.500-11Z",
  temp: "M10 13.500V5a2 2 0 0 1 4 0v8.500a4.500 4.500 0 1 1-4 0ZM12 10v8M17 5h3M17 9h3",
  tox: "M8 3h8M10 3v6L4.500 18.500A1.700 1.700 0 0 0 6 21h12a1.700 1.700 0 0 0 1.500-2.500L14 9V3M7.500 15h9",
  air: "M3 9h11a3 3 0 1 0-3-3M3 13h15a3 3 0 1 1-3 3M3 17h7a2 2 0 1 1-2 2",
  out: "M8 12a4 4 0 1 1 8 0M3 12h2M19 12h2M12 3v2M5.600 5.600L7 7M18.400 5.600L17 7M3 16h18M6 20h12",
  rad: "M12 3L22 20H2ZM12 9v5M12 16.500v1",
  pressure: "M12 2v7M9 6l3 3 3-3M12 22v-7M9 18l3-3 3 3M3 12h18",
  gravity: "M12 3v12M8 11l4 4 4-4M4 20h16",
};
const FLAT = "M2 12H22";

// ---- small parts. Colours come from the card's class (--c), so every theme fits.

const n1 = (n) => +n.toFixed(1);
/** An icon with its middle at x, y. */
const icon = (d, x, y, s, cls = "") => `<path class="i ${cls}" transform="translate(${n1(x - 12 * s)} ${n1(y - 12 * s)}) scale(${s})" d="${d.dead ? FLAT : ICON[d.k]}"/>`;
const text = (x, y, size, s, cls = "", more = "") => `<text class="${cls}" x="${n1(x)}" y="${n1(y)}" font-size="${size}"${more}>${s}</text>`;
/** The number with its unit; `most`: the widest it may be. */
const value = (x, y, size, d, cls = "", most = 0) => {
  const units = d.u ? d.u.length * 0.26 + 0.1 : 0, wide = (d.v.length * (d.word ? 0.5 : 0.52) + units) * size;
  if (most && wide > most) size = n1((size * most) / wide);
  return `<text class="v ${cls}" x="${n1(x)}" y="${n1(y)}" font-size="${size}">${d.v}${d.u ? `<tspan class="u" font-size="${n1(size * 0.52)}" dx="${n1(size * 0.1)}">${d.u}</tspan>` : ""}</text>`;
};
const cut = (w, h, k = 9, x = 0, y = 0) => `M${n1(x + k)} ${n1(y)}H${n1(x + w)}V${n1(y + h - k)}L${n1(x + w - k)} ${n1(y + h)}H${n1(x)}V${n1(y + k)}Z`;
const polar = (cx, cy, r, a) => [cx + r * Math.sin((a * Math.PI) / 180), cy - r * Math.cos((a * Math.PI) / 180)];
const arc = (cx, cy, r, a, b) => { const p = polar(cx, cy, r, a), q = polar(cx, cy, r, b); return `M${n1(p[0])} ${n1(p[1])}A${r} ${r} 0 ${b - a > 180 ? 1 : 0} 1 ${n1(q[0])} ${n1(q[1])}`; };
/** A bar of `w`: filled, or a scale with its healthy part and a pointer. */
const bar = (d, x, y, w, h = 5) => {
  if (d.at === undefined) return `<path class="low" d="M${x} ${y}h${n1(w)}" stroke-width="${h}"/>${d.p > 0 ? `<path class="full" d="M${x} ${y}h${n1(w * d.p)}" stroke-width="${h}"/>` : ""}`;
  return `<path class="low" d="M${x} ${y}h${n1(w)}" stroke-width="${h}"/><path class="fine" d="M${n1(x + w * d.ok[0])} ${y}H${n1(x + w * d.ok[1])}" stroke-width="${h}"/>${d.at == null ? "" : `<path class="you" d="M${n1(x + w * d.at)} ${y - h - 1}V${y + h + 1}"/>`}`;
};

// ---- the designs: place(items, box) gives { w, h, at: [[card, x, y, w, h, kind]], extra }, draw gives one card

/** Every number of columns of equal cards. */
const grids = (items, w, h, gx, gy, more = (c) => ({})) => Array.from({ length: items.length }, (_, i) => i + 1).map((c) => ({
  w: c * w + (c - 1) * gx, h: Math.ceil(items.length / c) * (h + gy) - gy,
  at: items.map((d, i) => [d, ((i % c) + (Math.floor(i / c) * c + c > items.length ? (c - (items.length % c || c)) / 2 : 0)) * (w + gx), Math.floor(i / c) * (h + gy), w, h]), ...more(c),
}));

const D = {};

const DIAL_TICKS = (cx, cy, r) => Array.from({ length: 49 }, (_, n) => { const a = -135 + (n * 270) / 48, big = n % 12 === 0, p = polar(cx, cy, r + 6, a), q = polar(cx, cy, r + (big ? 11 : 9), a); return `<path class="tick${big ? " big" : ""}" d="M${n1(p[0])} ${n1(p[1])}L${n1(q[0])} ${n1(q[1])}"/>`; }).join("");
const TICKS = DIAL_TICKS(58, 58, 44);
D.dials = {
  place: (items) => grids(items, 116, 146, 6, 14),
  beat: [41, 29, 34, 17],
  draw(d, w, h, kind, id) {
    const cx = 58, cy = 58, r = 44;
    let s = `<circle cx="${cx}" cy="${cy}" r="57" fill="url(#${id}o${d.tone})"/>${TICKS}<path class="low" d="${arc(cx, cy, r, -135, 135)}" stroke-width="6"/>`;
    if (d.at !== undefined) {
      s += `<path class="fine" d="${arc(cx, cy, r, -135 + d.ok[0] * 270, -135 + d.ok[1] * 270)}" stroke-width="6"/>`;
      if (d.at != null) { const a = -135 + d.at * 270, p = polar(cx, cy, r + 7, a), q = polar(cx, cy, r - 8, a); s += `<path class="you" d="M${n1(p[0])} ${n1(p[1])}L${n1(q[0])} ${n1(q[1])}"/>`; }
    } else if (d.p > 0) {
      const e = -135 + d.p * 270, p = polar(cx, cy, r, e);
      s += `<path class="full" d="${arc(cx, cy, r, -135, e)}" stroke-width="6" stroke-linecap="round"/>${d.p < 0.995 ? `<circle class="dot" cx="${n1(p[0])}" cy="${n1(p[1])}" r="4.5"/>` : ""}`;
    }
    return s + icon(d, cx, cy - 18, 0.72, "c") + value(cx, cy + 15, d.word ? 20 : 29, d, "mid", 70) + text(cx, cy + 65, 14, d.n.toUpperCase(), "name mid b") + text(cx, cy + 82, 13.5, d.s, "say mid");
  },
};

D.rows = {
  place(items) {
    const w = 346, h = 49, step = 54, head = 24, list = (l, x, y) => l.map((d, i) => [d, x, y + i * step, w, h]);
    const a = items.filter((d) => BODY.includes(d.k)), b = items.filter((d) => !BODY.includes(d.k));
    const title = (x, y, s) => text(x, y + 11, 13, s, "head") + `<path class="line" d="M${x + s.length * 11 + 8} ${y + 7}H${x + w}"/>`;
    const plain = grids(items, w, h, 22, 5).slice(0, 3);
    if (!a.length || !b.length) return plain;
    return [
      ...(b.length > 2 ? [{ w: w * 2 + 22, h: head + Math.max(a.length, b.length) * step, at: [...list(a, 0, head), ...list(b, w + 22, head)], extra: title(0, 0, "YOUR BODY") + title(w + 22, 0, "AROUND YOU"), like: 1.12 }] : []),
      { w, h: head * 2 + items.length * step + 8, at: [...list(a, 0, head), ...list(b, 0, head * 2 + a.length * step + 8)], extra: title(0, 0, "YOUR BODY") + title(0, head + a.length * step + 8, "AROUND YOU") },
      ...plain,
    ];
  },
  beat: [10, 13, 30, 24],
  draw(d, w, h) {
    const x = 50, bw = 192;
    let s = d.needs ? `<path class="box" d="${cut(w, h, 7)}"/>` : "";
    s += `<path class="edge" d="M1.5 ${d.needs ? 7 : 3}V${h - 3}"/>` + icon(d, 25, 25, 0.96, "c") + text(x, 19, 16, d.n, "name") + text(x + bw, 19, 13.5, d.s, "say end");
    if (d.at !== undefined) s += bar(d, x, 34, bw);
    else if (d.word) { const parts = d.k === "tox" ? 3 : 1; for (let i = 0; i < parts; i++) s += `<rect class="${(i + 1) / parts <= d.p + 0.01 ? "on" : "un"}" x="${n1(x + (i * bw) / parts)}" y="30" width="${n1(bw / parts - (parts > 1 ? 3 : 0))}" height="8"/>`; }
    else { const lit = d.p > 0 ? Math.max(1, Math.round(d.p * 27)) : 0; s += `<path class="low" stroke-width="10" stroke-dasharray="5 2.200" d="M${x} 34h${bw}"/>${lit ? `<path class="full" stroke-width="10" stroke-dasharray="5 2.200" d="M${x} 34h${n1(lit * 7.2 - 2.2)}"/>` : ""}`; }
    return s + value(w - 8, 34, d.word ? 21 : 28, d, "end", 88);
  },
};

const TUBES = ["health", "oxygen", "thirst", "hunger"];
D.tubes = {
  place(items) {
    const tubes = items.filter((d) => TUBES.includes(d.k)), heart = items.filter((d) => d.k === "heart"), rest = items.filter((d) => !TUBES.includes(d.k) && d.k !== "heart");
    const th = 318, tw = 68, tube = tubes.map((d, i) => [d, i * 80, 0, tw, th, "tube"]), left = tubes.length ? tubes.length * 80 - 12 : 0;
    const side = (x, y, w, cols, high) => { // heart above tiles
      const out = [], rows = Math.ceil(rest.length / cols), hh = !heart.length ? 0 : high ? (rows ? Math.max(100, high - rows * 79) : high) : 104;
      if (heart.length) out.push([heart[0], x, y, w, hh, "trace"]);
      const y0 = y + (heart.length ? hh + 9 : 0), cw = (w - (cols - 1) * 9) / cols, ch = rows ? (high ? Math.min(90, (high - (y0 - y) - (rows - 1) * 9) / rows) : 66) : 0;
      // The last row is as wide as the others.
      rest.forEach((d, i) => { const r = Math.floor(i / cols), n = r === rows - 1 ? rest.length - r * cols : cols, wide = (w - (n - 1) * 9) / n; out.push([d, x + (i % cols) * (wide + 9), y0 + r * (ch + 9), wide, ch, "tile"]); });
      return { at: out, h: rows ? y0 - y + rows * (ch + 9) - 9 : hh, cw };
    };
    if (!heart.length && !rest.length) return [{ w: left, h: th, at: tube }];
    const all = [];
    for (const cols of [1, 2, 3]) {
      if (cols > Math.max(1, rest.length)) continue;
      for (const w of [240, 374]) {
        if ((w - (cols - 1) * 9) / cols < 116 || Math.ceil(rest.length / cols) > 3) continue;
        const s = side(left + (left ? 26 : 0), 0, w, cols, th);
        all.push({ w: left + (left ? 26 : 0) + w, h: Math.max(th, s.h), at: [...tube, ...s.at], like: cols === 1 && rest.length > 2 ? 0.9 : 1 });
      }
    }
    const w = Math.max(308, left), cols = rest.length === 1 ? 1 : 2, s = side(0, left ? th + 16 : 0, w, cols, 0);
    all.push({ w, h: (left ? th + 16 : 0) + s.h, at: [...tube.map(([d, x, ...r]) => [d, x + (w - left) / 2, ...r]), ...s.at] });
    return all;
  },
  beatAt: ([, x, y, w, h]) => [x + 16, y + 40, w - 32, h - 54],
  draw(d, w, h, kind, id) {
    if (kind === "trace") return `<path class="box soft" d="${cut(w, h)}"/>` + (d.live ? "" : icon(d, 24, 24, 0.8, "c")) + text(d.live ? 16 : 42, 29, 15, d.n, "name dim") + value(w - 14, 33, 30, d, "end") + (d.live ? "" : `<path class="wave" d="${d.bpm ? beatLine(16, 40, w - 32, h - 54) : `M16 ${n1(h - 32)}h${n1(w - 32)}`}"/>`);
    if (kind === "tile") return `<path class="box${d.needs ? "" : " soft"}" d="${cut(w, h)}"/>` + icon(d, 23, h / 2, 0.94, "c") + text(43, h / 2 - 9, 13.5, d.n, "name dim") + value(43, h / 2 + 16, d.word ? 21 : 25, d, "", w - 52);
    const tw = 58, x = 5, th = 250, r = 29, top = 7 + (th - 14) * (1 - (d.p ?? 0));
    const wave = `M${x} ${n1(top)}q${tw / 4} -6 ${tw / 2} 0t${tw / 2} 0`;
    return `<rect class="glass" x="${x}" y="0" width="${tw}" height="${th}" rx="${r}"/>${d.p > 0 ? `<g clip-path="url(#${id}tube)"><path d="${wave}V${th}H${x}Z" fill="url(#${id}f${d.tone})"/><path class="top" d="${wave}"/>${[[0.3, 0.2, 3], [0.62, 0.38, 2], [0.45, 0.6, 4], [0.7, 0.75, 2.5]].map(([a, b, s]) => `<circle class="bub" cx="${n1(x + tw * a)}" cy="${n1(top + (th - top) * b)}" r="${s}"/>`).join("")}</g>` : ""}<rect x="${x}" y="0" width="${tw}" height="${th}" rx="${r}" fill="url(#${id}gl)"/><path class="marks" d="${Array.from({ length: 9 }, (_, i) => `M${x + tw - 6} ${(i + 1) * 25}h${i === 4 ? -14 : -8}`).join("")}"/>`
      + icon(d, 34, th - 32, 1) + value(34, th + 31, 28, d, "mid", 66) + text(34, th + 48, 14, d.n, "name dim mid") + text(34, th + 64, 12.5, d.s, "say mid");
  },
};

const HEX = (cx, cy, r) => `M${[0, 60, 120, 180, 240, 300].map((a) => polar(cx, cy, r, a).map(n1).join(" ")).join("L")}Z`;
D.hex = {
  place: (items) => grids(items, 102, 138, 6, 12, (c) => {
    // Every second row stands half a cell to the side.
    const rows = Math.ceil(items.length / c), off = rows > 1 ? 54 : 0;
    return { w: c * 108 - 6 + off, at: items.map((d, i) => [d, (i % c) * 108 + (Math.floor(i / c) % 2) * off, Math.floor(i / c) * 150, 102, 138]) };
  }),
  beat: [33, 23, 36, 18],
  draw(d, w, h, kind, id) {
    const cx = 51, cy = 59, r = 58, lvl = d.p ?? d.at ?? 0, full = 2 * r - 10, y = cy + r - 5 - full * lvl;
    return `<path class="cell" d="${HEX(cx, cy, r)}"/><g clip-path="url(#${id}hex)">${lvl > 0 ? `<rect x="-4" y="${n1(y)}" width="110" height="${n1(full * lvl)}" fill="url(#${id}f${d.tone})"${d.at !== undefined ? ' opacity=".5"' : ""}/>${lvl < 1 ? `<path class="top" d="M-4 ${n1(y)}h110"/>` : ""}` : ""}</g><path class="inner" d="${HEX(cx, cy, r - 5)}"/>`
      + icon(d, cx, cy - 27, 0.92) + value(cx, cy + 14, d.word ? 23 : 30, d, "mid sh", 80) + text(cx, cy + 32, 13, d.n, "name mid sh", d.n.length > 10 ? ' textLength="68" lengthAdjust="spacingAndGlyphs"' : "") + text(cx, cy + r + 17, 13, d.s, "say mid");
  },
};

D.trend = {
  place: (items) => grids(items, 172, 112, 8, 8),
  beat: [9, 13, 26, 20],
  draw(d, w, h, kind, id) {
    const y = 68, gh = 34, x = 10, gw = w - 20, at = (p) => y + gh * (1 - Math.max(0, Math.min(1, p))), now = d.now;
    let s = `<path class="box${d.needs ? "" : " soft"}" d="${cut(w, h)}"/>` + icon(d, 22, 23, 0.86, "c") + text(40, 28, 15.5, d.n, "name") + value(12, 57, d.word ? 21 : 26, d, "", 84) + (d.word ? "" : text(w - 10, 55, 12.5, d.s, "say end"));
    if (d.ok) s += `<rect class="band" x="${x}" y="${n1(at(d.ok[1]))}" width="${gw}" height="${n1(gh * (d.ok[1] - d.ok[0]))}"/>`;
    s += `<path class="line" d="M${x} ${y + gh}h${gw}"/>`;
    if (d.cls === "none" || !d.past.length) return s;
    // The end of the line is now; ten minutes ago is at the left.
    const step = Math.floor(now / 10) * 10, pts = d.past.map(([t, p]) => [x + gw * Math.max(0, 1 - (step + 10 - t) / 610), at(p)]).concat([[x + gw, at(d.y)]]).map((p) => p.map(n1).join(" "));
    const first = pts[0].split(" ")[0], line = `M${pts.join("L")}`;
    return s + `<path d="${line}V${y + gh}H${first}Z" fill="url(#${id}s${d.tone})"/><path class="graph" d="${line}"/><circle class="dot" cx="${x + gw}" cy="${n1(at(d.y))}" r="3.5"/>`;
  },
};

D.first = {
  stretch: true,
  place(items, wide = 0) {
    const need = items.filter((d) => d.needs), fine = items.filter((d) => !d.needs), all = [];
    for (let cols = 2; cols <= 6; cols++) {
      if (wide && cols !== Math.min(6, Math.floor((wide + 8) / 144))) continue;
      const w = wide || cols * 144 - 8, at = [];
      let y = 0, extra = "";
      const head = (s, cls) => { extra += text(0, y + 11, 13, s, `head ${cls}`) + `<path class="line ${cls}" d="M${s.length * 11 + 8} ${y + 7}H${w}"/>`; y += 22; };
      if (need.length) {
        head("NEEDS YOU", "warn");
        const most = Math.max(1, Math.floor((w + 10) / 226)), rows = Math.ceil(need.length / most);
        need.forEach((d, i) => { const r = Math.floor(i / most), n = r === rows - 1 ? need.length - r * most : most, bw = (w - (n - 1) * 10) / n; at.push([d, (i % most) * (bw + 10), y + r * 142, bw, 132, "big"]); });
        y += rows * 142 + 4;
      }
      if (fine.length) {
        if (need.length) head("ALL FINE", "good");
        const rows = Math.ceil(fine.length / cols), c = Math.ceil(fine.length / rows);
        fine.forEach((d, i) => { const r = Math.floor(i / c), n = r === rows - 1 ? fine.length - r * c : c, bw = (w - (n - 1) * 8) / n; at.push([d, (i % c) * (bw + 8), y + r * 66, bw, 58, "small"]); });
        y += rows * 66 - 8;
      } else y -= 14;
      all.push({ w, h: y, at, extra });
    }
    return all;
  },
  beatAt: ([, x, y, w, h, kind]) => (kind === "big" ? [x + w - 72, y + 22, 54, 34] : [x + 8, y + 18, 28, 22]),
  draw(d, w, h, kind) {
    if (kind === "big") return `<path class="box strong" d="${cut(w, h, 12)}"/><path class="edge" stroke-width="4" d="M2 12V${h}"/>` + icon(d, w - 44, 40, 1.9, "c thin") + value(20, 54, d.word ? 34 : 46, d, "", w - 100) + text(20, 86, 20, d.act ?? d.s, "name b") + text(20, 106, 14.5, d.why ?? "", "name dim") + (d.at === undefined && !d.word ? bar(d, 20, 119, w - 40, 5) : "");
    return `<path class="box soft" d="${cut(w, h, 8)}"/>` + icon(d, 22, 29, 0.9, "c") + text(43, 21, 13.5, d.n, "name dim") + value(43, 45, d.word ? 21 : 25, d, "", w - 52) + (d.p > 0 && !d.word ? bar(d, 43, 52, w - 55, 3) : "");
  },
};

const ROUND = "M-19.800 19.800A28 28 0 1 1 19.800 19.800"; // three quarters of a circle
D.scan = {
  place: (items) => grids(items, 98, 104, 9, 9),
  beat: [28, 23, 42, 28],
  draw(d, w) {
    const lit = d.at !== undefined ? 0 : d.p > 0 && !(d.k === "air" && d.needs) ? Math.max(1, Math.round(d.p * 21)) : 0;
    return `<path class="box${d.needs || d.cls === "good" ? "" : " soft"}" d="${cut(w, 104, 8)}"/><g transform="translate(49 38)"><path class="low" pathLength="100" stroke-width="5" stroke-dasharray="3.5 1.327" d="${ROUND}"/>${lit ? `<path class="full" pathLength="100" stroke-width="5" stroke-dasharray="${"3.5 1.327 ".repeat(lit - 1)}3.5 200" d="${ROUND}"/>` : ""}${d.at != null ? `<path class="you" transform="rotate(${Math.round(-135 + d.at * 270)})" d="M0 -33V-22"/>` : ""}</g>`
      + icon(d, 49, 38, 1.1) + value(49, 83, 18, d.word ? d : { ...d, v: d.v + (d.u ? (d.u === "%" || d.u === "°C" ? "" : " ") + d.u : ""), u: "" }, "mid", 88) + text(49, 98, 11.5, d.needs || /left$/.test(d.s) ? d.s : d.k === "air" && d.cls !== "none" ? d.s : d.n, "name dim mid");
  },
};

const CSS = `.bc{position:relative;width:100%;height:100%;overflow:hidden}.bc.flow{height:auto}.bc.fixed{width:max-content;height:max-content}
.bc>svg{display:block;margin:auto;overflow:visible;font-family:var(--sans,sans-serif);--g:var(--bs-good,#4dfcb0)}.bc:not(.flow,.fixed)>svg{position:absolute;inset:0}
.bc g[data-k],.bc .head{--c:var(--bs-ok,#45dcff)}.bc g.good,.bc .good{--c:var(--bs-good,#4dfcb0)}.bc g.warn,.bc .warn{--c:var(--bs-warn,#ffb43b)}.bc g.bad,.bc .bad{--c:var(--bs-bad,#ff5d5d)}
.bc g.none{opacity:.5}
.bc text{fill:var(--text,#eaf6fc);font-weight:600}.bc text.mid{text-anchor:middle}.bc text.end{text-anchor:end}
.bc text.v,.bc text.b{font-weight:700}.bc .good>.v,.bc .warn>.v,.bc .bad>.v{fill:var(--c)}
.bc text.dim,.bc text.say,.bc .u{fill:var(--muted,#8aa3b5)}.bc .u{font-weight:600}.bc text.say{font-weight:500}.bc .warn>.say,.bc .bad>.say{fill:var(--c)}
.bc text.sh{paint-order:stroke;stroke:rgba(3,10,18,.55);stroke-width:3px;stroke-linejoin:round}
.bc text.head{fill:var(--muted,#8aa3b5);letter-spacing:.18em;font-weight:700}.bc text.head.warn,.bc text.head.good{fill:var(--c)}
.bc :where(path:not([fill])){fill:none}.bc .i{stroke:var(--text,#eaf6fc);stroke-width:1.6;stroke-linejoin:round;stroke-linecap:round}.bc .i.c{stroke:var(--c)}.bc .i.thin{stroke-width:1.1}
.bc .low{stroke:color-mix(in srgb,var(--c) 17%,transparent)}.bc .full{stroke:var(--c)}.bc .fine{stroke:color-mix(in srgb,var(--g) 58%,transparent)}
.bc .you{stroke:#fff;stroke-width:3;stroke-linecap:round}.bc .dot{fill:#fff}
.bc .tick{stroke:var(--c);stroke-width:.8;opacity:.35}.bc .tick.big{stroke-width:1.6;opacity:.8}
.bc .box{fill:color-mix(in srgb,var(--c) 11%,rgba(4,10,18,.45));stroke:color-mix(in srgb,var(--c) 72%,transparent)}
.bc .box.soft{fill:color-mix(in srgb,var(--c) 5%,rgba(4,10,18,.42));stroke:color-mix(in srgb,var(--c) 24%,transparent)}.bc .box.strong{stroke:var(--c);stroke-width:1.5}
.bc .edge{stroke:var(--c);stroke-width:3}.bc .line{stroke:color-mix(in srgb,var(--c,var(--bs-ok,#45dcff)) 26%,transparent)}
.bc .on{fill:var(--c)}.bc .un{fill:color-mix(in srgb,var(--c) 15%,transparent)}
.bc .glass{fill:rgba(4,14,24,.75);stroke:color-mix(in srgb,var(--c) 62%,transparent);stroke-width:1.5}.bc .top{stroke:var(--c);stroke-width:2.2}.bc .bub{fill:none;stroke:var(--c);opacity:.65}.bc .marks{stroke:rgba(255,255,255,.4)}
.bc .cell{fill:rgba(4,14,24,.75);stroke:color-mix(in srgb,var(--c) 52%,transparent);stroke-width:1.3}.bc .warn>.cell,.bc .bad>.cell{stroke:var(--c);stroke-width:2.2}.bc .inner{stroke:color-mix(in srgb,var(--c) 25%,transparent)}
.bc .band{fill:color-mix(in srgb,var(--g) 14%,transparent)}.bc .graph{stroke:var(--c);stroke-width:2;stroke-linejoin:round}.bc .wave{stroke:var(--red,#ff6b6b);stroke-width:2;stroke-linejoin:round;opacity:.62}.bc .none>.wave{stroke:var(--c)}
.bc .beats>.i{visibility:hidden}
.bc .mb{position:absolute;pointer-events:none;--mb:var(--bs-ok,#45dcff)}.bc .mb[hidden]{display:none}.bc .mb.red{--mb:var(--red,#ff6b6b)}.bc .mb.warn{--mb:var(--bs-warn,#ffb43b)}.bc .mb.bad,.bc .mb.dead{--mb:var(--bs-bad,#ff5d5d)}`;

let made = 0;
const TONES = [["c", "ok", "#45dcff"], ["g", "good", "#4dfcb0"], ["w", "warn", "#ffb43b"], ["b", "bad", "#ff5d5d"]];
const TONE = { good: "g", warn: "w", bad: "b" };
const defs = (id) => {
  const stop = (o, v, usual, a) => `<stop offset="${o}" style="stop-color:var(--bs-${v},${usual});stop-opacity:${a}"/>`;
  return `<defs><clipPath id="${id}tube"><rect x="10" y="5" width="48" height="240" rx="24"/></clipPath><clipPath id="${id}hex"><path d="${HEX(51, 59, 53)}"/></clipPath>
<linearGradient id="${id}gl"><stop offset="0" stop-color="#fff" stop-opacity=".16"/><stop offset=".25" stop-color="#fff" stop-opacity=".03"/><stop offset=".75" stop-opacity=".1"/><stop offset="1" stop-color="#fff" stop-opacity=".12"/></linearGradient>
${TONES.map(([t, v, u]) => `<linearGradient id="${id}f${t}" x1="0" y1="1" x2="0" y2="0">${stop(0, v, u, 0.16)}${stop(1, v, u, 0.6)}</linearGradient><linearGradient id="${id}s${t}" x1="0" y1="0" x2="0" y2="1">${stop(0, v, u, 0.34)}${stop(1, v, u, 0)}</linearGradient><radialGradient id="${id}o${t}">${stop(0, v, u, 0.18)}${stop(1, v, u, 0)}</radialGradient>`).join("")}</defs>`;
};

export class BodyCards {
  /**
   * @param {HTMLElement} box
   * @param {{ design?: string, main?: boolean, live?: boolean, still?: boolean, size?: () => [number, number], model?: BodyModel, flow?: boolean, off?: () => string[] }} [o]
   *   main: only the most important cards and what needs you; live: the heartbeat has its moving dot; still: it never
   *   moves (examples); size: the room it may take, instead of that of the box; model: readings shared with something else; flow: as wide as the box and as high as it needs
   */
  constructor(box, o = {}) {
    if (!document.getElementById("bc-css")) { const s = document.createElement("style"); s.id = "bc-css"; s.textContent = CSS; document.head.append(s); }
    this.box = box; this.o = o; this.id = `bc${++made}-`;
    this.model = o.model ?? new BodyModel();
    this.wrap = document.createElement("div");
    this.wrap.className = `bc${o.size ? " fixed" : o.flow ? " flow" : ""}`;
    this.svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    this.wrap.append(this.svg);
    box.append(this.wrap);
    this.design = isDesign(o.design) ? o.design : "scan"; this.main = !!o.main; this.live = !!o.live;
    this.groups = new Map(); this.drawn = new Map();
    this.paint();
    if (!o.size) new ResizeObserver(() => { const w = box.clientWidth, h = o.flow ? 0 : box.clientHeight; if (w !== this.bw || h !== this.bh) { this.bw = w; this.bh = h; this.plan = ""; this.paint(); } }).observe(box);
  }

  /** Another design, or which cards. */
  set({ design = this.design, main = this.main, live = this.live } = {}) {
    if (!isDesign(design)) design = "scan";
    if (design === this.design && main === this.main && live === this.live) return;
    Object.assign(this, { design, main, live, plan: "" });
    this.paint();
  }

  /** Other cards are switched on, or there is another size. */
  again() { this.plan = ""; this.paint(); }

  /** The newest frame of the game, or null when there is none. */
  update(f) { this.model.read(f); this.paint(); }

  room() {
    if (this.o.size) return this.o.size();
    const w = this.box.clientWidth;
    // As high as it needs: about half the window, or as much as it takes on a phone.
    return this.o.flow ? [w, w < 700 ? 4000 : Math.max(380, innerHeight * 0.58)] : [w, this.box.clientHeight];
  }

  paint() {
    if (!this.box.isConnected || (!this.o.size && !this.box.clientWidth)) return; // out of sight: drawn when it shows again
    const cards = this.model.cards, keys = this.model.pick({ main: this.main, off: this.o.off?.() ?? cardsOff() }), d = D[this.design];
    const items = keys.map((k) => { const c = cards[k]; c.tone = TONE[c.cls] ?? "c"; c.live = k === "heart" && (this.live || c.dead); return c; });
    const plan = `${this.design} ${keys} ${this.design === "first" ? items.filter((c) => c.needs).map((c) => c.k) : ""}`;
    if (plan !== this.plan) { this.plan = plan; this.lay(d, items); }
    for (const c of items) {
      const p = this.at.get(c.k);
      const s = d.draw(c, p[3], p[4], p[5], this.id), cls = `${c.cls}${c.live ? " beats" : ""}`;
      if (this.drawn.get(c.k) === cls + s) continue;
      this.drawn.set(c.k, cls + s);
      const g = this.groups.get(c.k);
      g.setAttribute("class", cls); g.innerHTML = s;
    }
    this.beat(cards.heart, keys.includes("heart"));
  }

  /** Puts the cards where they are biggest. */
  lay(d, items) {
    const [bw, bh] = this.room(), most = !this.o.flow ? 2.4 : bw < 700 ? 1.15 : 1.5;
    this.drawn.clear(); this.groups.clear();
    if (!items.length || bw < 20 || bh < 20) { this.svg.innerHTML = ""; this.at = new Map(items.map((c) => [c.k, [c, 0, 0, 10, 10]])); for (const c of items) this.groups.set(c.k, document.createElementNS("http://www.w3.org/2000/svg", "g")); this.k = 0; return; }
    const size = (p) => Math.min(bw / (p.w + 4), bh / (p.h + 4), most);
    let best = d.place(items).reduce((a, p) => { const x = size(p) * (p.like ?? 1), y = size(a) * (a.like ?? 1); return x > y + 0.001 || (x > y - 0.001 && p.h < a.h) ? p : a; });
    // Cards of any width take the room beside them too.
    if (d.stretch && bw / size(best) - 4 > best.w) best = d.place(items, Math.min(bw / size(best) - 4, best.w * 1.45))[0];
    const k = (this.k = size(best)), w = (best.w + 4) * k, h = (best.h + 4) * k;
    this.svg.setAttribute("viewBox", `-2 -2 ${n1(best.w + 4)} ${n1(best.h + 4)}`);
    this.svg.setAttribute("width", w); this.svg.setAttribute("height", h);
    this.svg.innerHTML = defs(this.id) + (best.extra ?? "");
    this.at = new Map();
    for (const p of best.at) {
      const g = document.createElementNS("http://www.w3.org/2000/svg", "g");
      g.dataset.k = p[0].k; g.setAttribute("transform", `translate(${n1(p[1])} ${n1(p[2])})`);
      this.svg.append(g); this.groups.set(p[0].k, g); this.at.set(p[0].k, p);
    }
    // Where the picture stands in its box, for the heartbeat on top of it.
    this.x = this.o.size ? 0 : (bw - w) / 2; this.y = this.o.size || this.o.flow ? 0 : (bh - h) / 2;
    const heart = this.at.get("heart");
    this.spot = heart && (d.beatAt ? d.beatAt(heart) : [heart[1] + d.beat[0], heart[2] + d.beat[1], d.beat[2], d.beat[3]]);
    if (this.mini && this.spot) this.put();
  }

  put() {
    const [x, y, w, h] = this.spot, k = this.k;
    Object.assign(this.mini.el.style, { left: `${this.x + (x + 2) * k}px`, top: `${this.y + (y + 2) * k}px`, width: `${w * k}px`, height: `${h * k}px` });
  }

  beat(c, shown) {
    const on = shown && !!this.k && (this.live || c.dead);
    if (!on && !this.mini) return;
    if (!this.mini) { const el = document.createElement("span"); this.wrap.append(el); this.mini = new MiniBeat(el, { still: this.o.still }); this.put(); }
    const e = this.mini.el;
    e.hidden = !on;
    if (!on) return;
    this.mini.set(c.bpm, c.dead);
    e.classList.toggle("warn", c.cls === "warn"); e.classList.toggle("bad", c.cls === "bad"); e.classList.toggle("red", this.design === "tubes");
  }
}
