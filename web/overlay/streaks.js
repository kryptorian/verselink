// The mapper game's alerts, drawn over the game: big words for every step of a low flying streak, and one card with
// the totals when it ends, which turns over to show the session's. Nothing is drawn in between.
const W = 1500, H = 560, CX = W / 2, CY = 196, TAU = Math.PI * 2, CW = 330, CH = 470;
const cl = (v) => Math.max(0, Math.min(1, v)), seg = (t, a, d) => cl((t - a) / d), mix = (a, b, k) => a + (b - a) * k;
const out = (k) => 1 - (1 - k) ** 4, inn = (k) => k ** 3, io = (k) => (k < 0.5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2);
const num = (v) => Math.round(v ?? 0).toLocaleString("en-US"), few = (v) => (v >= 100 ? num(v) : (v ?? 0).toFixed(1));
/** From this many in a row on: the light colour, the dark one, the emblem, how hard it lands. The names are mapper.rs's. */
const TIERS = [[2, "#a5e072", "#3f6d1c", "grass", 0.3], [3, "#5fe3ff", "#0b6f8c", "dust", 0.45], [5, "#ffc14d", "#a4500e", "canyon", 0.7], [7, "#8fb4ff", "#27479c", "stone", 0.8], [10, "#ff6a4a", "#8c1230", "shadow", 1], [15, "#ff86d3", "#8a1c74", "planet", 1]];
export const tier = (n) => TIERS.findLast((t) => n >= t[0]) ?? [1, "#d5e6f3", "#5b7488", "", 0];
const COLOURS = { section: ["#7fe0a0", "#1d6b45"], planet: ["#7fe0a0", "#1d6b45"], rank: ["#ffc14d", "#a4500e"] };
/** How long each stays, in seconds; a small one is a pass without a name. */
const STAY = { small: 2.1, pass: 3.35, news: 4.4, streak: 11 }, TURN = 5.2;

let seed = 1;
const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const font = (g, size, w, sp) => { g.font = `${w} ${size}px "HUD Sans", "Segoe UI", sans-serif`; g.letterSpacing = `${sp}px`; };
export function txt(g, s, x, y, size, col, { w = 700, a = "left", sp = 0, edge = true } = {}) {
  font(g, size, w, sp); g.textAlign = a; g.textBaseline = "alphabetic";
  if (edge) { g.lineJoin = "round"; g.lineWidth = Math.max(3, size * 0.09); g.strokeStyle = "rgba(3,8,14,.75)"; g.strokeText(s, x, y); }
  g.fillStyle = col; g.fillText(s, x, y);
}
const wide = (g, s, size, w = 700, sp = 0) => { font(g, size, w, sp); return g.measureText(s).width; };
/** The biggest size, up to `size`, that keeps `s` within `room`. */
const fit = (g, s, size, room, w = 700, sp = 0) => size * Math.min(1, room / wide(g, s, size, w, sp));
function poly(g, p) { g.beginPath(); p.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y))); g.closePath(); }
function ship(g, x, y, s, a = 0) { g.save(); g.translate(x, y); g.rotate(a); g.scale(s, s); poly(g, [[14, 0], [-10, -8], [-5, 0], [-10, 8]]); g.fill(); g.restore(); }

/** Our own emblems: the ship over what it skims. */
function emblem(g, kind, r, col) {
  g.save(); g.lineCap = g.lineJoin = "round"; g.strokeStyle = g.fillStyle = col; g.lineWidth = r * 0.08;
  const line = (...p) => { g.beginPath(); p.forEach(([x, y], i) => (i ? g.lineTo(x * r, y * r) : g.moveTo(x * r, y * r))); g.stroke(); }, s = r * 0.045, dim = g.globalAlpha * 0.55;
  if (kind === "grass") { ship(g, 0.1 * r, -0.34 * r, s, -0.08); line([-1, 0.75], [1, 0.75]); for (let i = 0; i < 9; i++) { const x = -0.9 + i * 0.22; line([x, 0.75], [x - 0.14, 0.75 - 0.36 - (i % 3) * 0.1]); } }
  else if (kind === "dust") { ship(g, 0.34 * r, -0.3 * r, s, -0.12); line([-1, 0.72], [1, 0.72]); g.globalAlpha = dim; g.beginPath(); for (const [x, y, q] of [[-0.72, 0.3, 0.36], [-0.36, 0.42, 0.28], [-0.06, 0.52, 0.19], [0.16, 0.6, 0.11]]) { g.moveTo((x + q) * r, y * r); g.arc(x * r, y * r, q * r, 0, TAU); } g.rect(-1.02 * r, 0.4 * r, 1.2 * r, 0.3 * r); g.fill(); }
  else if (kind === "canyon") { ship(g, 0, 0, s, -Math.PI / 2); for (const m of [-1, 1]) line([m, -0.75], [m * 0.72, -0.35], [m * 0.74, 0.02], [m * 0.42, 0.32], [m * 0.36, 0.72], [m * 0.1, 0.8]); }
  else if (kind === "stone") { ship(g, 0.5 * r, -0.36 * r, s, -0.3); for (const [x, q] of [[-0.75, 0.25], [-0.22, 0.28], [0.32, 0.26]]) { g.beginPath(); g.arc(x * r, 0.5 * r, q * r, Math.PI, 0); g.stroke(); } g.globalAlpha = dim; line([-1, 0.72], [-0.4, 0.72]); line([-0.2, 0.72], [0.3, 0.72]); line([0.5, 0.72], [1, 0.72]); }
  else if (kind === "shadow") { ship(g, 0.14 * r, -0.2 * r, s * 1.3); line([-1, -0.42], [-0.55, -0.42]); line([-1.05, -0.2], [-0.68, -0.2]); line([-0.95, 0.02], [-0.55, 0.02]); line([-1, 0.82], [1, 0.82]); g.globalAlpha = dim * 0.8; ship(g, -0.06 * r, 0.5 * r, s * 1.3); }
  else { ship(g, 0.42 * r, -0.5 * r, s, -0.7); g.beginPath(); g.arc(-0.15 * r, 0.95 * r, 0.85 * r, Math.PI * 1.02, Math.PI * 1.98); g.stroke(); g.globalAlpha = dim; g.beginPath(); g.arc(-0.35 * r, 0.75 * r, 1.25 * r, Math.PI * 1.32, Math.PI * 1.68); g.stroke(); }
  g.restore();
}

/** The words: {title, text, points, n, small, within} in a colour. Lands, stays, and leaves cut in two. */
export function words(g, t, x, stay, band) {
  const power = x.small ? 0 : x.power, k = x.small ? 0.76 : 1, leave = seg(t, stay - 0.3, 0.3);
  if (leave >= 1) return;
  g.save(); g.translate(CX, CY); g.scale(k, k); g.translate(-CX, -CY);
  const glow = seg(t, 0.1, 0.1) * (1 - seg(t, 0.2, 0.9)) * power;
  if (glow > 0) { g.save(); g.translate(CX, CY); g.scale(1, 0.26); const l = g.createRadialGradient(0, 0, 60, 0, 0, 730); l.addColorStop(0, x.col); l.addColorStop(1, `${x.col}00`); g.globalAlpha = glow * 0.75; g.fillStyle = l; g.fillRect(-740, -740, 1480, 1480); g.restore(); }
  const shake = (1 - seg(t, 0.16, 0.45)) * (t > 0.16) * 14 * power;
  g.translate(Math.sin(t * 95) * shake, Math.cos(t * 120) * shake * 0.6);
  const fly = seg(t, 0.12, 0.75);
  if (power && fly > 0 && fly < 1) {
    seed = 77 + x.n;
    for (let i = 0; i < 26 + 55 * power; i++) { const s = rnd() < 0.5 ? -1 : 1, y = CY + (rnd() - 0.5) * 270, at = CX + s * (80 + (200 + rnd() * 560) * out(fly)), len = (100 + rnd() * 320) * (1 - fly); g.globalAlpha = (1 - fly) * (0.3 + rnd() * 0.7); g.fillStyle = rnd() < 0.3 ? "#fff" : x.col; poly(g, [[at, y], [at + s * len, y - 1.5 - rnd() * 3], [at + s * len, y + 1.5]]); g.fill(); }
    g.globalAlpha = 1;
  }
  const title = x.title.toUpperCase(), ns = x.n > 1 ? `×${x.n}` : "", size = 214, nw = ns ? wide(g, ns, size) + 34 : 0, ts = fit(g, title, 104, 1180 - nw, 700, 4), tw = Math.max(wide(g, title, ts, 700, 4), wide(g, x.text, 32, 600) + (x.points ? 60 + wide(g, `+${num(x.points)}`, 40) : 0)), left = CX - (nw + tw) / 2;
  const half = (low) => {
    g.save();
    if (leave > 0) { g.beginPath(); if (low) { g.moveTo(-400, CY + 45); g.lineTo(W + 400, CY - 23); g.lineTo(W + 400, H); g.lineTo(-400, H); } else { g.moveTo(-400, -200); g.lineTo(W + 400, -200); g.lineTo(W + 400, CY - 23); g.lineTo(-400, CY + 45); } g.clip(); g.globalAlpha = 1 - leave; g.translate(inn(leave) * 900 * (low ? 1 : -1), 0); }
    const base = g.globalAlpha, bw = out(seg(t, 0.1, 0.35)), bx = Math.max(560, (nw + tw) / 2 + 60) * bw;
    if (band && bw) { const r = bx + 80, l = g.createLinearGradient(CX - r, 0, CX + r, 0); l.addColorStop(0, "rgba(4,10,18,0)"); l.addColorStop(0.2, "rgba(4,10,18,.86)"); l.addColorStop(0.8, "rgba(4,10,18,.86)"); l.addColorStop(1, "rgba(4,10,18,0)"); g.fillStyle = l; poly(g, [[CX - r, CY + 74], [CX - r + 50, CY - 72], [CX + r, CY - 72], [CX + r - 50, CY + 74]]); g.fill(); }
    g.fillStyle = x.col; g.fillRect(CX - bx, CY - 75, bx * 1.3, 5); g.fillRect(CX - bx * 0.3, CY + 71, bx * 1.3, 5);
    g.save(); g.transform(1, 0, -0.2, 1, CY * 0.2, 0);
    if (ns) for (let i = 2; i >= 0; i--) { const q = seg(t - i * 0.035, 0, 0.18), s = mix(2.3, 1, inn(q)); if (!q || (i && (q >= 1 || !power))) continue; g.save(); g.globalAlpha = base * (i ? 0.22 : 1) * q; g.translate(left + nw / 2 - 17, CY); g.scale(s, s); const l = g.createLinearGradient(0, -80, 0, 80); l.addColorStop(0, "#fff"); l.addColorStop(0.45, x.col); l.addColorStop(1, x.dark); txt(g, ns, 0, 70, size, l, { a: "center" }); g.restore(); }
    let at = left + nw;
    for (let i = 0; i < title.length; i++) { const q = out(seg(t, (ns ? 0.2 : 0.08) + i * 0.022, 0.22)), c = wide(g, title[i], ts, 700, 4); if (q) { g.globalAlpha = base * q; txt(g, title[i], at + (1 - q) * 200, CY + 18, ts, "#fff", { sp: 4 }); } at += c; }
    g.globalAlpha = base * out(seg(t, 0.5, 0.3));
    txt(g, x.text, left + nw + 4, CY + 60, 32, "#dbe9f5", { w: 600 });
    if (x.points) txt(g, `+${num(x.points * cl(1.01 * out(seg(t, 0.55, 0.7))))}`, left + nw + tw - 4, CY + 60, 40, x.col, { a: "right" });
    g.restore();
    const c = seg(t, 0.7, 0.25);
    if (x.within && c) { const l = cl(1 - t / x.within), w = 460; g.globalAlpha = base * c; g.fillStyle = "rgba(4,10,18,.7)"; g.fillRect(CX - w / 2 - 4, CY + 92, w + 8, 14); g.fillStyle = "rgba(255,255,255,.2)"; g.fillRect(CX - w / 2, CY + 96, w, 6); g.fillStyle = x.col; g.fillRect(CX - w / 2, CY + 96, w * l, 6); if (!x.small) txt(g, `Next pass within ${Math.ceil(x.within * l)} s keeps it going`, CX, CY + 140, 28, "#e6f0f8", { a: "center", w: 600 }); }
    g.restore();
  };
  half(0); if (leave > 0) half(1);
  g.restore();
}

/** One side of the totals card, drawn once at twice its size. */
function side(e, v, back) {
  const c = document.createElement("canvas"), g = c.getContext("2d"), cut = 26, gold = "#ffc14d", T = tier(e.n);
  c.width = CW * 2; c.height = CH * 2; g.scale(2, 2);
  const shape = () => poly(g, [[cut, 0], [CW, 0], [CW, CH - cut], [CW - cut, CH], [0, CH], [0, cut]]), rim = e.crash && !back ? "#ff8a7a" : back ? "#5fe3ff" : gold;
  shape(); g.save(); g.clip();
  const l = g.createLinearGradient(0, 0, CW * 0.5, CH); l.addColorStop(0, back ? "#12283b" : T[2]); l.addColorStop(0.6, "#0a1420"); l.addColorStop(1, "#070d16"); g.fillStyle = l; g.fillRect(0, 0, CW, CH);
  g.strokeStyle = back ? "#5fe3ff" : T[1]; g.lineWidth = 1.2;
  for (let i = 1; i <= 13; i++) { g.globalAlpha = 0.28 * (i % 3 ? 0.5 : 1); g.beginPath(); for (let a = 0; a <= TAU + 0.05; a += 0.06) { const r = i * 14 * (1 + 0.2 * Math.sin(a * 3 + i * 0.14) + 0.12 * Math.sin(a * 5 - i * 0.2)); g.lineTo(CW * 0.6 + Math.cos(a) * r * 1.25, 95 + Math.sin(a) * r); } g.stroke(); }
  g.globalAlpha = 1;
  const flat = { edge: false }, rows = (list, y0, gap) => list.forEach(([a, b], i) => { const y = y0 + i * gap; g.fillStyle = "rgba(255,255,255,.14)"; g.fillRect(22, y - gap * 0.7, CW - 44, 1); txt(g, a, 22, y, 27, "#c3d2e0", { ...flat, w: 600 }); txt(g, b, CW - 22, y, 34, "#fff", { ...flat, a: "right" }); });
  const strip = (s, col, ink) => { g.fillStyle = col; g.fillRect(0, CH - 52, CW, 52); txt(g, s, CW / 2 - 6, CH - 17, fit(g, s, 28, CW - 60), ink, { ...flat, a: "center" }); };
  if (!back) {
    txt(g, e.crash ? "Crashed" : "Streak over", 22, 54, 42, "#fff", flat);
    const ns = String(e.n); txt(g, ns, 20, 172, 138, gold, flat); txt(g, "in a row", 28 + wide(g, ns, 138), 170, 32, gold, { ...flat, w: 600 });
    const list = [["Points", num(e.points)]]; if (e.m != null) list.push(["Lowest", `${num(e.m)} m`]); if (e.v != null) list.push(["Fastest", `${num(e.v)} m/s`]);
    rows(list, 236, 48);
    const got = TIERS.filter((t) => e.n >= t[0]), step = Math.min(50, (CW - 60) / got.length), y = 236 + list.length * 48 + 8;
    got.forEach((t, i) => { g.save(); g.translate(CW / 2 + (i - (got.length - 1) / 2) * step, y); emblem(g, t[3], Math.min(19, step * 0.4), t[1]); g.restore(); });
    if (e.best) strip("Your best streak yet", gold, "#1a1204"); else strip(`Your best: ${num(v.all.streak)} in a row`, "rgba(255,255,255,.1)", "#fff");
  } else {
    const s = v.session, next = v.next;
    txt(g, "This session", 22, 54, 42, "#fff", flat); txt(g, v.rank, 22, 104, fit(g, v.rank, 34, CW - 44), gold, flat);
    g.fillStyle = "rgba(255,255,255,.18)"; g.fillRect(22, 118, CW - 44, 7); g.fillStyle = gold; g.fillRect(22, 118, (CW - 44) * (next ? cl((v.points - v.from) / (next.at - v.from)) : 1), 7);
    const to = next ? `${num(next.at - v.points)} points to ${next.name}` : `${num(v.points)} points`;
    txt(g, to, 22, 152, fit(g, to, 24, CW - 44, 600), "#dbe9f5", { ...flat, w: 600 });
    rows([["Points", num(s.points)], ["Near misses", num(s.passes)], ["Best streak", num(s.streak)], ["Flown low", `${few(s.low_km)} km`], ["Area mapped", `${few(s.area_km2)} km²`]], 204, 47);
    strip(`Best session: ${num(v.all.best)} points`, "rgba(255,255,255,.1)", "#fff");
  }
  g.restore(); shape(); g.strokeStyle = rim; g.lineWidth = 4; g.stroke();
  return c;
}
/** `turn`: 0 the front, PI the back. In strips, so it leans as it turns. */
function card(g, faces, x, y, s, rot, turn, shine) {
  const front = Math.cos(turn) > 0, img = faces[front ? 0 : 1], w = Math.abs(Math.cos(turn)), lean = Math.sin(turn) * (front ? 1 : -1) * 0.12;
  g.save(); g.translate(x, y); g.rotate(rot); g.scale(s, s);
  if (w > 0.995) g.drawImage(img, -CW / 2, -CH / 2, CW, CH);
  else for (let i = 0, n = 44; i < n; i++) { const h = CH * (1 + ((i + 0.5) / n - 0.5) * 2 * lean); g.drawImage(img, (i * CW * 2) / n, 0, (CW * 2) / n, CH * 2, (-CW / 2) * w + (i * CW * w) / n, -h / 2, (CW * w) / n + 0.7, h); }
  if (shine > 0 && shine < 1 && w > 0.9) { poly(g, [[-CW / 2 + 26, -CH / 2], [CW / 2, -CH / 2], [CW / 2, CH / 2 - 26], [CW / 2 - 26, CH / 2], [-CW / 2, CH / 2], [-CW / 2, -CH / 2 + 26]]); g.clip(); g.globalCompositeOperation = "screen"; const p = mix(-CW * 1.3, CW * 1.3, shine), l = g.createLinearGradient(p - 120, -60, p + 120, 60); ["rgba(95,227,255,0)", "rgba(95,227,255,.45)", "rgba(255,255,255,.7)", "rgba(255,150,210,.45)", "rgba(255,150,210,0)"].forEach((c, i) => l.addColorStop(i / 4, c)); g.fillStyle = l; g.fillRect(-CW, -CH, CW * 2, CH * 2); }
  g.restore();
}
function totals(g, t, x, stay, calm) {
  const y = H / 2, land = seg(t, 0.42, 0.6), gone = inn(seg(t, stay - 0.4, 0.4));
  if (gone >= 1) return;
  if (calm) { card(g, x.faces, CX, y, 1.02, 0, t < TURN ? 0 : Math.PI, 0); return; }
  if (land > 0 && land < 1) {
    const r = out(land); seed = 5 + x.n; g.globalAlpha = 1 - r;
    for (let i = 0; i < 20 + Math.min(15, x.n) * 5; i++) { const a = rnd() * TAU, d = 170 + r * (120 + rnd() * 420), e = 5 + rnd() * 9; g.fillStyle = rnd() < 0.35 ? "#fff" : x.col; g.save(); g.translate(CX + Math.cos(a) * d * 1.4, y + Math.sin(a) * d * 0.7); g.rotate(a + r * 4); g.fillRect(-e, -e / 3, e * 2, e / 1.5); g.restore(); }
    g.globalAlpha = 1;
  }
  const come = out(seg(t, 0, 0.55)), over = io(seg(t, TURN - 0.35, 0.7));
  g.globalAlpha = 1 - gone;
  card(g, x.faces, CX, y + gone * 120, mix(0.35, 1.02, come) * (1 - gone * 0.3) * (1 - Math.sin(over * Math.PI) * 0.06), mix(0.7, 0, come), mix(Math.PI * 2, 0, out(seg(t, 0.05, 0.75))) + over * Math.PI, Math.max(seg(t, 0.95, 0.8) % 1, seg(t, TURN + 0.5, 0.8) % 1));
  g.globalAlpha = 1;
}

/** What to draw for a piece of news from the app. */
function item(x, v) {
  const m = x.more ?? {}, n = m.n ?? 0, T = tier(n);
  if (x.kind === "streak") { const e = { ...m, points: x.points }; return { kind: "streak", n, col: T[1], faces: [side(e, v, false), side(e, v, true)], stay: STAY.streak }; }
  if (x.kind === "pass") { const text = m.m != null ? `${num(m.m)} m above ground   ${num(m.v)} m/s` : x.text.replace(/^\d+ in a row · /, ""); return { kind: "pass", title: x.title, text, points: x.points, n, small: !m.call, col: T[1], dark: T[2], power: T[4], within: (m.within_ms ?? 0) / 1000, stay: m.call ? STAY.pass : STAY.small }; }
  const [col, dark] = COLOURS[x.kind] ?? COLOURS.section;
  return { kind: "news", title: x.title, text: x.text, points: x.points, n: 0, col, dark, power: x.kind === "rank" ? 0.8 : 0.3, stay: STAY.news };
}

/** Draws into `canvas`, which fills its window. `calm`: no movement, a new picture only when something changes. */
export function streakAlerts(canvas, { calm = false, band = true } = {}) {
  const g = canvas.getContext("2d");
  let queue = [], now = null, since = 0, going = false;
  const size = () => { const d = Math.min(2, devicePixelRatio || 1); canvas.width = Math.round(innerWidth * d); canvas.height = Math.round(innerHeight * d); };
  addEventListener("resize", size); size();
  function paint(t) {
    g.setTransform(1, 0, 0, 1, 0, 0); g.globalAlpha = 1; g.clearRect(0, 0, canvas.width, canvas.height);
    if (!now) return;
    const k = Math.min(canvas.width / W, canvas.height / H);
    g.setTransform(k, 0, 0, k, (canvas.width - W * k) / 2, 0);
    if (now.kind === "streak") totals(g, t, now, now.stay, calm); else words(g, calm ? Math.max(1.6, Math.min(t, now.stay - 0.31)) : t, now, now.stay, band);
    // Nothing is cut hard by the window's sides.
    if (!calm && now.kind !== "streak") { g.setTransform(1, 0, 0, 1, 0, 0); g.globalAlpha = 1; g.globalCompositeOperation = "destination-in"; const l = g.createLinearGradient(0, 0, canvas.width, 0); l.addColorStop(0, "rgba(0,0,0,0)"); l.addColorStop(0.06, "#000"); l.addColorStop(0.94, "#000"); l.addColorStop(1, "rgba(0,0,0,0)"); g.fillStyle = l; g.fillRect(0, 0, canvas.width, canvas.height); g.globalCompositeOperation = "source-over"; }
  }
  function step() {
    let t = (performance.now() - since) / 1000;
    // More waiting: big words make room sooner.
    if (now && queue.length && now.kind !== "streak" && t > 2) now.stay = Math.min(now.stay, t + 0.3);
    if (!now || t >= now.stay) { now = queue.shift() ?? null; since = performance.now(); t = 0; }
    paint(t);
    if (!now) { going = false; return; }
    if (calm) setTimeout(step, 250); else requestAnimationFrame(step);
  }
  return {
    news(list, v) {
      const add = list.map((x) => item(x, v)), pass = add.some((x) => x.kind === "pass");
      // A new pass takes the place of an older one and of the last streak's card.
      if (pass) { queue = queue.filter((x) => x.kind === "news"); if (now && now.kind !== "news") now.stay = 0; }
      queue = [...queue, ...add].slice(-5);
      if (add.length && !going) { going = true; step(); }
    },
    /** For the tests: one moment of a piece of news. */
    still(x, v, t) { now = item(x, v); paint(t); now = null; },
  };
}

/** Made-up news for the preview and the "Show an example" button. */
export const EXAMPLE = {
  view: { points: 3180, rank: "Surveyor", from: 3000, next: { at: 8000, name: "Cartographer" }, session: { points: 2070, area_km2: 412, low_km: 96.4, drive_km: 3.2, passes: 14, streak: 10 }, all: { best: 2070, streak: 10 } },
  /** [seconds after the one before, news] */
  news: [
    [0, { kind: "pass", title: "Very close", text: "", points: 25, more: { n: 1, call: false, m: 18, v: 214, within_ms: 20000 } }],
    [2.6, { kind: "pass", title: "Dust raiser", text: "", points: 75, more: { n: 3, call: true, m: 18, v: 214, within_ms: 20000 } }],
    [4, { kind: "pass", title: "Shadow racer", text: "", points: 500, more: { n: 10, call: true, m: 6, v: 312, within_ms: 20000 } }],
    [4, { kind: "rank", title: "Surveyor", text: "New title at 3,000 points", points: 0 }],
    [5, { kind: "streak", title: "Streak over", text: "", points: 1920, more: { n: 10, m: 6, v: 312, best: true, crash: false } }],
  ],
};
/** Plays the example once; returns how long it takes, in ms. */
export function playExample(alerts) {
  let at = 0;
  for (const [wait, x] of EXAMPLE.news) { at += wait * 1000; setTimeout(() => alerts.news([x], EXAMPLE.view), at); }
  return at + STAY.streak * 1000;
}
