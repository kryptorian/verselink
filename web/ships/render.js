// Draws our flat ship designs (flat.js) as SVG. All our own code and shapes.
// Gear, doors, engines and landing pad are always in the drawing; classes on the <svg>
// (gear, doors, burn, landed, wpn-off, shld-off, thr-bad) move them, so changes animate.
import { FLAT, PARTS } from './flat.js';

let uid = 0;
const n2 = v => +v.toFixed(2);
const P = p => p.map(([x, y]) => n2(x) + ',' + n2(y)).join(' L'), mir = p => p.map(([x, y]) => [-x, y]);
const closed = p => 'M' + P(p) + ' Z', full = p => [...p, ...mir(p).reverse()], sym = p => closed(full(p)), both = p => closed(p) + ' ' + closed(mir(p));
const line = (p, c) => `<path class="${c}" d="M${P(p)}"/>`, pair = (p, c) => line(p, c) + (p.some(q => q[0]) ? line(mir(p), c) : '');
const onAxis = p => p.some(q => q[0] == 0);

// ---- detail -------------------------------------------------------------
const dedupe = p => p.filter((a, i) => { const b = p[(i + 1) % p.length]; return Math.hypot(a[0] - b[0], a[1] - b[1]) > .05; });
/** Pulls an outline inwards by up to d, never past the middle of a thin part. */
function inset(p, d) {
  const n = p.length, area = p.reduce((s, a, i) => { const b = p[(i + 1) % n]; return s + a[0] * b[1] - b[0] * a[1]; }, 0), o = area > 0 ? 1 : -1;
  const nor = p.map((a, i) => { const b = p[(i + 1) % n], l = Math.hypot(b[0] - a[0], b[1] - a[1]); return [-(b[1] - a[1]) / l * o, (b[0] - a[0]) / l * o]; });
  const q = p.map((v, i) => {
    const a = nor[(i + n - 1) % n], b = nor[i]; let mx = a[0] + b[0], my = a[1] + b[1]; const k = Math.max(.35, 1 + a[0] * b[0] + a[1] * b[1]); mx /= k; my /= k;
    let t = 1e9;
    for (let j = 0; j < n; j++) { if (j == i || (j + 1) % n == i) continue; const c = p[j], e = p[(j + 1) % n], ex = e[0] - c[0], ey = e[1] - c[1], den = mx * ey - my * ex; if (Math.abs(den) < 1e-9) continue;
      const cx = c[0] - v[0], cy = c[1] - v[1], s = (cx * ey - cy * ex) / den, u = (cx * my - cy * mx) / den; if (s > .01 && u >= -.001 && u <= 1.001) t = Math.min(t, s); }
    const s = Math.min(d, t * .4); return [v[0] + mx * s, v[1] + my * s];
  });
  return { q, nor };
}
/** A chamfered armour edge: one shaded facet for each side of the outline. up = where the light comes from. */
function facets(p, d, up, k = 1) {
  p = dedupe(p); const { q, nor } = inset(p, d);
  return p.map((a, i) => { const j = (i + 1) % p.length, l = .5 - .5 * (nor[i][0] * up[0] + nor[i][1] * up[1]); return `<path class="fc" fill-opacity="${n2((.03 + .3 * l * l) * k)}" d="${closed([a, p[j], q[j], q[i]])}"/>`; }).join('') + `<path class="fe" d="${closed(q)}"/>`;
}
const inside = (p, x, y) => { let c = false; for (let i = 0, j = p.length - 1; i < p.length; j = i++) { const [a, b] = p[i], [e, f] = p[j]; if ((b > y) != (f > y) && x < (e - a) * (y - b) / (f - b) + a) c = !c; } return c; };
const bbox = p => { const x = p.map(q => q[0]), y = p.map(q => q[1]); return [Math.min(...x), Math.min(...y), Math.max(...x), Math.max(...y)]; };
/** Small hatches, vents and bolts scattered over free hull. The same ship always gets the same ones. */
function fittings(seed, poly, keep, count, size, mirror) {
  let h = 2166136261; for (const c of seed) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  const rnd = () => { h = Math.imul(h ^ h >>> 15, 2246822519) + 1 | 0; return ((h ^ h >>> 13) >>> 0) / 4294967296; };
  const [x0, y0, x1, y1] = bbox(poly), used = keep.map(b => [...b]); let out = '', lit = '';
  for (let i = 0, done = 0; i < 420 && done < count; i++) {
    const type = Math.floor(rnd() * 5), w = size * (.45 + rnd() * .55), l = size * (.7 + rnd() * 1.3), x = mirror ? rnd() * x1 : x0 + rnd() * (x1 - x0), y = y0 + rnd() * (y1 - y0);
    const b = [x - w / 2, y - l / 2, x + w / 2, y + l / 2]; if (mirror && b[0] < 1.2) continue;
    if (![[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]], [x, b[1]], [x, b[3]]].every(q => inside(poly, ...q))) continue;
    if (used.some(u => b[0] < u[2] + 1.6 && b[2] > u[0] - 1.6 && b[1] < u[3] + 1.6 && b[3] > u[1] - 1.6)) continue;
    used.push(b); done++;
    for (const f of mirror ? [1, -1] : [1]) {
      const X = v => n2(f * v), c = w * .28;
      if (type == 0) for (let k = 0; k < 4; k++) out += `M${X(b[0])},${n2(b[1] + l * (k + .5) / 4)} L${X(b[2])},${n2(b[1] + l * (k + .5) / 4)} `;
      else if (type == 1) out += closed([[b[0] + c, b[1]], [b[2], b[1]], [b[2], b[3] - c], [b[2] - c, b[3]], [b[0], b[3]], [b[0], b[1] + c]].map(q => [f * q[0], q[1]])) + `M${X(b[0] + c)},${n2(y)} L${X(b[2] - c)},${n2(y)} `;
      else if (type == 2) out += `M${X(b[0])},${n2(b[1])} V${n2(y - l * .1)} L${X(b[2])},${n2(y + l * .15)} V${n2(b[3])} `;
      else if (type == 3) out += closed([[b[0], b[1] + c], [x, b[1]], [b[2], b[1] + c], [b[2], b[3]], [b[0], b[3]]].map(q => [f * q[0], q[1]]));
      else lit += closed([[x - .5, b[1]], [x + .5, b[1]], [x + .5, b[1] + l * .6], [x - .5, b[1] + l * .6]].map(q => [f * q[0], q[1]]));
    }
  }
  return (out ? `<path class="gr" d="${out}"/>` : '') + (lit ? `<path class="li" d="${lit}"/>` : '');
}

// ---- parts --------------------------------------------------------------
const flame = (x, y, w, i = 0) => `<g transform="translate(${x} ${y})"><g class="fl" style="--i:${i}"><path class="fo" d="M${-w * .46},0 Q${-w * .55},${w * .7} 0,${w * 2} Q${w * .55},${w * .7} ${w * .46},0 Z"/><path class="fi" d="M${-w * .24},0 Q${-w * .25},${w * .4} 0,${w * 1.1} Q${w * .25},${w * .4} ${w * .24},0 Z"/><path class="sk" d="M${-w * .13},${w * .45} L0,${w * .3} L${w * .13},${w * .45} L0,${w * .6} Z M${-w * .09},${w * .85} L0,${w * .74} L${w * .09},${w * .85} L0,${w * .96} Z"/></g>
 <path class="nz" d="M${-w * .42},${-w * .3} H${w * .42} L${w * .56},${w * .1} L${w * .48},${w * .2} H${-w * .48} L${-w * .56},${w * .1} Z"/><path class="nr" d="M${-w * .2},${-w * .3} L${-w * .26},${w * .2} M0,${-w * .3} V${w * .2} M${w * .2},${-w * .3} L${w * .26},${w * .2} M${-w * .56},${w * .06} H${w * .56}"/></g>`;
const gun = (x, y, l) => `<g class="gn"><rect x="${x - .6}" y="${y - l * .45}" width="1.2" height="${l * .5}"/><rect x="${x - .95}" y="${y - l * .45}" width="1.9" height="${l * .07}"/><rect x="${x - 1.9}" y="${y}" width="3.8" height="${l * .42}" rx=".7"/><path d="M${x - 1.9},${y + l * .12} h3.8 M${x - 1.9},${y + l * .2} h3.8 M${x - 1.9},${y + l * .3} h3.8"/></g>`;
// Lowest hull edge at y in the side view, for legs and ramps to hang from.
const belly = (w, y) => { let m = 0; for (let i = 1; i < w.length; i++) { const [a, p] = w[i - 1], [b, q] = w[i]; if (p != q && (y - p) * (y - q) <= 0) m = Math.min(m, a + (b - a) * (y - p) / (q - p)); } return m; };
// A leg that swings out of the hull, then lets its foot down.
const leg = (z, y, gz, i) => { const L = gz - z, m = L * .55; return `<g transform="translate(${n2(z)} ${y})"><g class="lg" style="--i:${i}"><g class="ft" style="--l:${n2(-L * .45)}px"><rect x="${n2(L)}" y="-1" width="${n2(-L * .62)}" height="2"/><path d="M${n2(L + .6)},-6 L${n2(L + 1.8)},-3 V3 L${n2(L + .6)},6 H${n2(L - 2.4)} V-6 Z"/></g><path d="M3,-2 L${n2(m)},-1.7 V1.7 L3,2 Z"/><path d="M2,7 L${n2(m * .8)},1.5"/><circle cx="1" cy="0" r="1.6"/></g></g>`; };

// The bike's rider from above, facing the nose; ten units wide at the shoulders.
const riderTop = (x, y, z) => `<g transform="translate(${n2(x)} ${n2(y)}) scale(${n2(z)})"><g class="pl"><path d="M-5,1.4 L-4.1,-1 L-1.8,-1.7 H1.8 L4.1,-1 L5,1.4 L4.2,3.2 H-4.2 Z M-5,1.4 L-4.7,-4.4 L-2.3,-6.2 L-1.7,-5 L-3.4,-3.7 L-3.3,1 Z M5,1.4 L4.7,-4.4 L2.3,-6.2 L1.7,-5 L3.4,-3.7 L3.3,1 Z"/><path d="M-3.4,2.6 L-6,6 L-5.2,10.5 L-3.6,10.5 L-4,6.6 L-.6,4.6 V2.6 Z M3.4,2.6 L6,6 L5.2,10.5 L3.6,10.5 L4,6.6 L.6,4.6 V2.6 Z M-2,3 H2 L1.6,7 H-1.6 Z"/><path class="hm" d="M-1.1,-2.4 H1.1 L2.4,-1 V1.2 L1.2,2.6 H-1.2 L-2.4,1.2 V-1 Z"/><path class="vs" d="M-1.5,-1.4 L-.9,-1.9 H.9 L1.5,-1.4 L1.2,-.6 H-1.2 Z"/></g></g>`;
const headSide = (z, y, r) => `<path class="hm" d="M${n2(z + r)},${n2(y - r * .4)} V${n2(y + r * .5)} L${n2(z + r * .4)},${n2(y + r)} H${n2(z - r * .6)} L${n2(z - r)},${n2(y + r * .5)} V${n2(y - r * .5)} L${n2(z - r * .5)},${n2(y - r)} H${n2(z + r * .3)} Z"/><path class="vs" d="M${n2(z + r * .4)},${n2(y - r * .95)} L${n2(z + r * .5)},${n2(y - r * .2)} H${n2(z - r * .3)} V${n2(y - r)} Z"/>`;
// Weapon mounts come from mounts.js: one mark for each weapon. Marks on the far side of the ship
// are dashed, so the number of weapons is right in every view.
const barrels = (n, r, y0, y1) => { let o = ''; const m = Math.min(4, Math.max(1, n)), g = r * (m > 2 ? .42 : .62), w = r * (m > 2 ? .2 : .24); for (let i = 0; i < m; i++) o += `<rect x="${n2((i - (m - 1) / 2) * g - w / 2)}" y="${n2(y0)}" width="${n2(w)}" height="${n2(y1 - y0)}"/>`; return o; };
const oct = r => 'M' + [0, 1, 2, 3, 4, 5, 6, 7].map(i => { const a = (i + .5) * Math.PI / 4; return n2(r * Math.cos(a)) + ',' + n2(r * Math.sin(a)); }).join(' L') + ' Z';
const turret = (n, r) => `${barrels(n, r, -r * 2.1, 0)}<path d="${oct(r)}"/><path d="${oct(r * .62)}"/><circle r="${n2(r * .22)}"/>`;
const rack = l => `<path d="M-2.6,${n2(-l * .2)} L-1.3,${n2(-l * .5)} L0,${n2(-l * .2)} L1.3,${n2(-l * .5)} L2.6,${n2(-l * .2)} V${n2(l * .4)} H-2.6 Z M0,${n2(-l * .2)} V${n2(l * .4)} M-2.6,${n2(l * .12)} H2.6"/>`;
const tool = l => `<path d="M-2.2,${n2(l * .4)} V${n2(-l * .1)} L-3.6,${n2(-l * .4)} L-1.6,${n2(-l * .24)} H1.6 L3.6,${n2(-l * .4)} L2.2,${n2(-l * .1)} V${n2(l * .4)} Z M-2.2,${n2(l * .1)} H2.2"/>`;
const bodyOf = m => m.kind == 'turret' ? turret(m.n, m.r) : m.kind == 'rack' ? rack(m.l) : m.kind == 'tool' ? tool(m.l) : gun(0, 0, m.l);
function mark(m, view) {
  // The player's own turret: a ring around it.
  const halo = m.you ? `<circle class="yo" r="${n2(m.r * 2.5)}"/>` : '';
  if (m.barrel && !halo) return ''; // drawn with the tank itself
  const wrap = (x, y, turn, body, far) => `<g class="mt ${m.kind}${far ? ' far' : ''}${m.you ? ' you' : ''}" data-m="${m.id}" transform="translate(${n2(x)} ${n2(y)})${turn ? ` rotate(${turn})` : ''}">${halo}${m.barrel ? '' : body}</g>`;
  if (view == 'side') {
    if (m.x > 0 && m.pair) return '';
    const far = m.x > 0;
    if (m.kind == 'turret' && m.face != 'both') { const s = m.face == 'top' ? 1 : -1, r = m.r, back = m.turn == 180 ? -1 : 1, many = Math.min(m.n, 2); let b = '';
      for (let i = 0; i < many; i++) b += `<rect x="${n2(s * r * (.28 + i * .34) - r * .11)}" y="${n2(back > 0 ? -r * 2.2 : r * .2)}" width="${n2(r * .22)}" height="${n2(r * 2)}"/>`;
      return wrap(m.z, m.y, 0, b + `<path d="M0,${n2(-r)} L${n2(s * r * .7)},${n2(-r * .85)} L${n2(s * r * 1.1)},${n2(-r * .3)} V${n2(r * .3)} L${n2(s * r * .7)},${n2(r * .85)} L0,${n2(r)} Z M${n2(s * r * .35)},${n2(-r * .92)} V${n2(r * .92)}"/>`, far); }
    return wrap(m.z, m.y, m.turn == 180 ? 180 : 0, bodyOf(m), far);
  }
  const B = view == 'bottom';
  return wrap(B ? -m.x : m.x, m.y, B && Math.abs(m.turn) == 90 ? -m.turn : m.turn, bodyOf(m), m.face == (B ? 'top' : 'bottom'));
}

/** One view as SVG markup: view is 'top', 'side' or 'bottom'; marks are the weapon mounts to draw.
 *  tight: a side view cut to the ship's height, for a low, wide space. */
export function drawShip(k, view, { ring = false, state = '', marks = [], tight = false } = {}) {
  const cannon = marks.find((m) => m.barrel), long = (d) => `<g class="mt turret" data-m="${cannon.id}"><path class="hx" d="${d}"/></g>`;
  const s = FLAT[k], p2 = PARTS[k], id = 'c' + (++uid), B = view == 'bottom', side = view == 'side', flat = side && k != 'suit', up = side ? [1, 0] : [0, -1], sz = s.box ? 5 : 8;
  let hull, poly, over = '', under = '', can = '', floor = '', wheels = '';
  const pt = side ? [...s.u, ...s.w] : s.o.concat(...(s.x || [])); let hw = 0, y0 = 1e9, y1 = -1e9;
  for (const [x, y] of pt) { hw = Math.max(hw, Math.abs(x)); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  const low = Math.min(...s.w.map(p => p[0])), glass = p => `<path class="cn" d="${closed(p)}"/>${facets(p, 2.6, up, 1.3)}`;
  if (side) {
    poly = dedupe([...s.u, ...[...s.w].reverse()]); hull = closed(poly);
    for (const [z, y, r] of s.wheels || []) { let sp = ''; for (let a = 0; a < 6; a++) sp += `M${n2(z + r * .2 * Math.cos(a * 1.047))},${n2(y + r * .2 * Math.sin(a * 1.047))} L${n2(z + r * .55 * Math.cos(a * 1.047))},${n2(y + r * .55 * Math.sin(a * 1.047))} `; wheels += `<g class="wh"><circle cx="${z}" cy="${y}" r="${r}"/><circle cx="${z}" cy="${y}" r="${n2(r * .82)}"/><circle cx="${z}" cy="${y}" r="${n2(r * .55)}"/><path d="${sp}"/></g>`; hw = Math.max(hw, -z + r); }
    if (s.barrel && cannon) { const [z, a, b] = s.barrel; under += long(`M${z - 2},${a} h4 v11 h-1 V${b} h-2 V${a + 11} h-1 Z`); y0 = Math.min(y0, a); }
    over += facets(poly, 5, up) + `<path class="f2" d="${closed(inset(poly, 9).q)}"/>`;
    for (const p of s.sd) over += line(p, 'd1');
    over += fittings(k + 's', inset(poly, 5).q, [bbox(s.sc), ...(s.sx || []).map(bbox)], 12, sz * .8, false);
    for (const [z, y] of s.swin || []) over += `<rect class="wn" x="${z - 1.2}" y="${y}" width="2.4" height="6" rx=".8"/>`;
    for (const m of marks) if (m.kind == 'turret' && m.face != 'both') under += mark(m, view);
    let pods = ''; s.se.forEach((e, i) => { if (e[2]) e[3] ? pods += flame(e[0], e[1], e[2], i) : under += flame(e[0], e[1], e[2], i); });
    (s.sx || []).forEach((p, i) => { pods += `<path class="px" d="${closed(p)}"/>` + facets(p, 2.8, up, 1.1) + fittings(k + 'p' + i, inset(dedupe(p), 3).q, (s.sg || []).map(([z, y, l]) => [z - 2, y - l / 2, z + 2, y + l / 2]), 5, sz * .7, false); });
    for (const m of marks) if (m.kind != 'turret' || m.face == 'both') pods += mark(m, view);
    can = wheels + pods + glass(s.sc);
    if (k == 'bike') can += `<g class="pl"><path class="lm" stroke-width="7" d="M20,107 L31.5,90"/><path class="lm" stroke-width="3" d="M31,90 L22,80 L25,69"/><path class="lm" stroke-width="4.6" d="M18,107 L14,89 L3,97"/>${headSide(37, 86.5, 4.2)}</g>`;
    if (k == 'suit') can += `<clipPath id="${id}g"><path d="${closed(s.sc)}"/></clipPath><g clip-path="url(#${id}g)"><g class="pl"><path d="M-17,60 H-11 L-8,64 V88 H-22 L-21,66 Z"/><path class="hm" d="M-15.5,51 H-12 L-10.5,53 V58 L-12,60.5 H-16 L-18,58 V53.5 Z"/><path class="vs" d="M-18.2,53.6 L-14,53 V56.6 H-18.2 Z"/></g></g>`;
    if (p2.g.length) { const gz = low - 11; [...new Set(p2.g.map(p => p[1]))].forEach((y, i) => under += leg(belly(s.w, y), y, gz, i)); }
    if (p2.door) { const f = k == 'suit', h = f ? s.sc[0] : s.sc.reduce((a, b) => b[1] > a[1] ? b : a); can += `<g transform="translate(${h[0]} ${h[1]})"><path class="dr hinge" style="--a:${f ? 40 : k == 'tank' ? 70 : 36}deg" d="${closed(s.sc.map(([x, y]) => [x - h[0], y - h[1]]))}"/></g>`; }
    const ramp = (z, a, dx, dy) => `<g transform="translate(${n2(z)} ${a})"><g class="dr ramp" style="--a:${n2(90 - Math.atan2(dy, dx) * 180 / Math.PI)}deg"><path d="M0,0 L${n2(dx)},${dy} v3 L0,5 Z"/><path d="M${n2(dx * .3)},${n2(dy * .3 + 1)} v2 M${n2(dx * .55)},${n2(dy * .55 + 1)} v2 M${n2(dx * .8)},${n2(dy * .8)} v2"/></g></g>`;
    if (p2.ramp) { const [a, b] = p2.ramp, z = belly(s.w, a) + 2; under += ramp(z, a, low - 11 - z, b - a); }
    if (p2.tail) under += ramp(-4, 175, -24, 19);
  } else {
    poly = dedupe(full(s.o)); hull = closed(poly) + (s.h || []).map(h => ' ' + both(h)).join('');
    for (const p of (k == 'tank' ? [] : s.x) || []) under += `<path class="hx" d="${onAxis(p) ? sym(p) : both(p)}"/>` + (onAxis(p) ? facets(full(p), 2, up) : facets(p, 2.4, up) + facets(mir(p), 2.4, up));
    if (k == 'tank' && cannon) under += long(sym(s.x[1]));
    over += facets(poly, 5, up) + `<path class="f2" d="${closed(inset(poly, 9).q)}"/>`;
    const deck = (B ? s.bd : s.d)[0]; // the raised middle of the hull
    if (deck.length > 2 && deck.every(q => q[0] > 3)) over += `<path class="dk" d="${sym(deck)}"/>` + facets(full(deck), 3, up, .8);
    for (const y of s.r || []) over += `<path class="d2" d="M-200,${y} H200"/>`;
    for (const p of B ? s.bd : s.d) over += pair(p, 'd1');
    const keep = [], box = (x, y, r) => keep.push([x - r, y - r, x + r, y + r]);
    if (!B) keep.push(bbox(s.c)); else { keep.push(bbox(s.bb), ...(s.bx || []).map(bbox)); if (p2.ramp) keep.push([0, p2.ramp[0], p2.ramp[2], p2.ramp[1]]); }
    for (const [x, y, r] of (B ? s.bt : s.t) || []) keep.push([x - r, y - r * 2, x + r, y + r * 2]);
    for (const [x, y] of p2.g) box(x, y, B ? 7 : 3); for (const [x, y, l] of s.g || []) keep.push([x - 2, y - l / 2, x + 2, y + l / 2]); if (s.dish && !B) box(...s.dish); if (k == 'tank') box(0, 100, 34);
    over += fittings(k + view, inset(poly, 5).q, keep, 17, sz, true);
    if (!B) for (const [x, y] of s.win || []) over += [x, -x].map(x => `<circle class="wn" cx="${x}" cy="${y}" r="1.1"/>`).join('');
    if (B) for (const p of [s.bb, ...(s.bx || [])]) over += `<path class="by" d="${onAxis(p) ? sym(p) : both(p)}"/>` + (onAxis(p) ? facets(full(p), 1.8, up) + line([[0, Math.min(...p.map(q => q[1]))], [0, Math.max(...p.map(q => q[1]))]], 'd1') : '');
    else can = glass(full(s.c));
    let i = 0; for (const [x, y, w] of s.e) { under += flame(x, y, w, i) + (x ? flame(-x, y, w, i) : ''); i++; }
    for (const p of s.glow || []) over += `<path class="gl" d="${both(p)}"/>`;
    if (!B && s.dish) { const [x, y, r] = s.dish; can += `<g class="ds"><circle cx="${x}" cy="${y}" r="${r}"/><circle cx="${x}" cy="${y}" r="${r * .7}"/><circle cx="${x}" cy="${y}" r="${r * .18}"/><path d="M0,${y - r} V${y + r} M${-r},${y} H${r}"/></g>`; }
    if (k == 'tank') can = B ? '' : `<path class="hx" d="${sym(s.x[0])}"/>` + facets(full(s.x[0]), 4, up, 1.3) + glass(full(s.c));
    p2.g.forEach(([x, y], i) => {  for (const X of x ? [x, -x] : [0]) can += B
      ? `<g transform="translate(${X} ${y})" style="--i:${i}"><rect class="bay" x="-4.5" y="-8" width="9" height="16" rx="1"/><g class="wl"><rect x="-2.4" y="-5.5" width="4.8" height="11" rx="1.6"/><path d="M-2.4,-2 h4.8 M-2.4,2 h4.8"/></g><g transform="translate(-4.5 0)"><path class="lf" d="M0,-8 H4.5 V8 H0 Z"/></g><g transform="translate(4.5 0)"><path class="lf" d="M0,-8 H-4.5 V8 H0 Z"/></g></g>`
      : `<g transform="translate(${X} ${y})" style="--i:${i}"><circle class="lr" r="4.6"/><circle class="lt" r="2.8"/></g>`; });
    if (k == 'bike' && !B) can += riderTop(0, 99, 1.75);
    if (k == 'suit' && !B) can += '<g class="pl"><path d="M-3,61 L-10.5,64 L-13,71 L-10,79 H10 L13,71 L10.5,64 L3,61 Z"/><path class="hm" d="M-2.4,49.5 H2.4 L4.8,52 V57 L2.6,61 H-2.6 L-4.8,57 V52 Z"/><path class="vs" d="M-3.6,53 L-2,52 H2 L3.6,53 L2.8,56.4 H-2.8 Z"/></g>';
    if (p2.door && !B) can += `<path class="dr fade" d="${sym(s.c)}"/>`;
    if (p2.ramp) { const [a, b, w] = p2.ramp, l = b - a; can += `<g transform="translate(0 ${a})"><g class="dr slide${B ? '' : ' th'}"><path d="M${-w},0 H${w} V${l} H${-w} Z"/>` + (B ? `<path class="ch" d="M${-w * .5},${l * .35} L0,${l * .5} L${w * .5},${l * .35} M${-w * .5},${l * .6} L0,${l * .75} L${w * .5},${l * .6}"/>` : '') + '</g></g>'; }
    if (p2.tail) { const [a, b, w] = p2.tail; under += `<g transform="translate(0 ${a})"><g class="dr slide"><path d="M${-w},0 H${w} V${b - a} H${-w} Z"/></g></g>`; }
    if (p2.g.length && k != 'bike') { const tip = s.o.reduce((a, b) => b[0] > a[0] ? b : a); can += `<circle class="nv r" cx="${-tip[0]}" cy="${tip[1]}" r="1.5"/><circle class="nv g" cx="${tip[0]}" cy="${tip[1]}" r="1.5"/>`; }
  }
  if (!side) for (const m of [...marks].sort((a, b) => (a.kind == 'turret') - (b.kind == 'turret'))) can += mark(m, view);
  const cy = (y0 + y1) / 2, hh = (y1 - y0) / 2 + 14, box = ring ? Math.max(hh, hw, (s.box || 0) * .75) * 1.24 : Math.max(hh, hw * 1.02 + 4, s.box || 0), q = box * .95;
  if (flat) { const z = p2.g.length ? low - 13.6 : s.wheels ? Math.min(...s.wheels.map(w => w[0] - w[2])) - .6 : low - .6; floor = `<path class="gd" d="M${z},${y0 - 6} V${y1 + 8}"/>`; for (let y = y0; y < y1 + 6; y += 9) floor += `<path class="gt" d="M${z},${y} l-5,-5"/>`; }
  else if (side) floor = `<path class="gd" d="M-40,193 H40"/>`;
  else if (!B && k != 'suit') { const h = box * (ring ? .74 : .97), c = h * .22; for (const [i, j] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) floor += `<path class="gd" d="M${i * (h - c)},${cy + j * h} H${i * h} V${cy + j * (h - c)}"/>`; floor += `<path class="pd" d="M${-h},${cy - h} h${2 * h} v${2 * h} h${-2 * h} Z"/>`; }
  let arcs = '';
  if (ring) { const f = (t, r) => n2(r * Math.sin(t * Math.PI / 180)) + ',' + n2(cy - r * Math.cos(t * Math.PI / 180)); let tk = ''; for (let t = 0; t < 360; t += 5) tk += `M${f(t, q * 1.025)} L${f(t, q * (t % 45 ? 1.04 : 1.052))} `;
    arcs = `<g class="sh">` + [[-41, 41], [49, 131], [139, 221], [229, 311]].map(([a, b]) => `<g class="face"><path class="rg" d="M${f(a, q)} A${q},${q} 0 0 1 ${f(b, q)}"/><path class="r2" d="M${f(a + 4, q * .965)} A${q * .965},${q * .965} 0 0 1 ${f(b - 4, q * .965)}"/></g>`).join('') + `</g><path class="tk" d="${tk}"/><path class="ax" d="M0,${cy - q} V${cy + q} M${-q},${cy} H${q}"/>`; }
  const vb = flat ? [cy - box * 1.06, -box * 1.12, box * 2.24, box * 2.24] : [-box, cy - box, box * 2, box * 2];
  if (flat && tight) { const zs = [...s.u, ...s.w, ...s.sc, ...(s.sx || []).flat()].map((p) => p[0]), top = Math.max(...zs) + 20; vb[1] = -top; vb[3] = top - low + 24; }
  return `<svg class="shipd ${state}" viewBox="${vb.map(n2).join(' ')}" role="img" aria-label="${s.n}, ${view} view"><defs><clipPath id="${id}"><path clip-rule="evenodd" d="${hull}"/></clipPath></defs>${arcs}<g${flat ? ' transform="rotate(-90)"' : ''}><g class="fr">${floor}</g><g class="${flat && (p2.g.length || p2.hover) ? 'bob' : ''}">${under}<path class="hu" fill-rule="evenodd" d="${hull}"/><g clip-path="url(#${id})">${over}</g><path class="ho" d="${hull}"/>${can}</g></g></svg>`;
}
