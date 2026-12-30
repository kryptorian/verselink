// The two pictures: the hologram table with the star system, and the radar around the caller.
// Drawn from the shared positions only. All of it is our own drawing.
export const esc = (t) => String(t).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const local = (p) => Math.hypot(p.x, p.y, p.z) < 2e7;
const COLOR = (k) => `var(--s-${k})`;

/** Where a pilot is in the star system, or null when nobody can say. */
function place(p, globes) {
  const s = p.share;
  if (!s?.pos) return null;
  if (!local(s.pos)) return s.pos;
  return globes.find((g) => g.name === s.on) ?? null;
}

const W = 860, H = 700, CX = 430, CY = 470, RX = 330, RY = 142;
export function map(v, c, state, distance) {
  const from = c && v.pilots.find((p) => p.id === c.who), me = v.pilots.find((p) => p.id === v.me);
  const system = from?.share?.system || me?.share?.system || v.pilots.find((p) => p.share?.pos)?.share.system || "Stanton";
  const globes = v.globes.filter((g) => g.system === system);
  const here = v.pilots.map((p) => ({ p, at: p.share?.system === system ? place(p, globes) : null, s: state(p, c), d: distance(p, c) }));
  const top = Math.max(2e10, ...here.filter((x) => x.at).map((x) => Math.hypot(x.at.x, x.at.y)), ...globes.map((g) => Math.hypot(g.x, g.y)));
  // Near the star there is more room than the numbers would give it.
  const xy = (q) => { const r = Math.hypot(q.x, q.y), k = Math.sqrt(r / top) * .93, a = Math.atan2(q.y, q.x); return [CX + RX * k * Math.cos(a), CY - RY * k * Math.sin(a)]; };
  let s = `<svg viewBox="0 0 ${W} ${H}" class="table" role="group" aria-label="Hologram map of the ${esc(system)} system with the squad">
  <defs><radialGradient id="m1"><stop offset="0" stop-color="#1fa6cc" stop-opacity=".45"/><stop offset=".6" stop-color="#0f6484" stop-opacity=".22"/><stop offset="1" stop-color="#0a3a50" stop-opacity=".1"/></radialGradient><linearGradient id="m2" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#6fe6ff" stop-opacity="0"/><stop offset="1" stop-color="#6fe6ff" stop-opacity=".3"/></linearGradient><linearGradient id="m3" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#17303d"/><stop offset="1" stop-color="#050c11"/></linearGradient><filter id="mg" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="8"/></filter></defs>
  <path d="M${CX - RX - 16} ${CY + 8}A${RX + 16} ${RY + 12} 0 0 0 ${CX + RX + 16} ${CY + 8}L${CX + RX - 24} ${CY + 82}A${RX - 24} ${RY - 12} 0 0 1 ${CX - RX + 24} ${CY + 82}Z" fill="url(#m3)" stroke="#23566b"/>
  <ellipse cx="${CX}" cy="${CY + 6}" rx="${RX + 16}" ry="${RY + 12}" fill="#071820" stroke="#3f9db8" stroke-width="2"/><ellipse cx="${CX}" cy="${CY}" rx="${RX}" ry="${RY}" fill="url(#m1)" stroke="#6fe6ff" stroke-width="1.5"/>`;
  let t = "";
  for (let a = 0; a < 360; a += 3) { const q = a * Math.PI / 180, r = a % 15 ? .965 : .94; t += `M${(CX + RX * Math.cos(q)).toFixed(1)} ${(CY + RY * Math.sin(q)).toFixed(1)}L${(CX + RX * r * Math.cos(q)).toFixed(1)} ${(CY + RY * r * Math.sin(q)).toFixed(1)}`; }
  s += `<path d="${t}" stroke="#6fe6ff" stroke-opacity=".6"/>`;
  t = "";
  for (let i = -5; i < 6; i++) { const y = RY * Math.sqrt(1 - (i / 6) ** 2), x = RX * Math.sqrt(1 - (i / 6) ** 2); t += `M${CX + RX * i / 6} ${CY - y}V${CY + y}M${CX - x} ${CY + RY * i / 6}H${CX + x}`; }
  s += `<path d="${t}" stroke="#6fe6ff" stroke-opacity=".1"/>`;
  // Orbits only of planets this PC knows, the bigger one of any two that would sit on each other.
  const put = [];
  for (const g of [...globes].sort((a, b) => a.name.localeCompare(b.name))) { const [x, y] = xy(g); if (!put.some((o) => Math.hypot(o.x - x, o.y - y) < 14)) put.push({ g, x, y }); }
  for (const { g } of put) { const k = Math.sqrt(Math.hypot(g.x, g.y) / top) * .93; s += `<ellipse cx="${CX}" cy="${CY}" rx="${(RX * k).toFixed(1)}" ry="${(RY * k).toFixed(1)}" fill="none" stroke="#6fe6ff" stroke-opacity=".5" stroke-dasharray="2 5"/>`; }
  s += `<circle cx="${CX}" cy="${CY}" r="22" fill="#ffd9a0" opacity=".5" filter="url(#mg)"/><circle cx="${CX}" cy="${CY}" r="9" fill="#fff0d2"/>`;
  for (const { g, x, y } of put) s += `<ellipse cx="${x}" cy="${y + 11}" rx="15" ry="5" fill="#6fe6ff" opacity=".2"/><circle cx="${x}" cy="${y}" r="9" fill="#0c4256" stroke="#6fe6ff" stroke-width="1.5"/><path d="M${x - 9} ${y}Q${x} ${y + 6} ${x + 9} ${y}M${x} ${y - 9}Q${x + 6} ${y} ${x} ${y + 9}" fill="none" stroke="#6fe6ff" stroke-opacity=".6"/><text x="${x}" y="${y + 27}" text-anchor="middle" class="pl">${esc(g.name)}</text>`;
  if (!globes.length) s += `<text x="${CX}" y="${CY + 58}" text-anchor="middle" class="pl">${esc(system)}</text>`;

  // The caller's planet or moon, thrown up from the table.
  const call = here.find((x) => x.p === from), cxy = call?.at ? xy(call.at) : null, on = from?.share?.on || c?.on;
  if (on) s += `${cxy ? `<path d="M${cxy[0]} ${cxy[1]}L${CX - 74} 128L${CX + 74} 128Z" fill="url(#m2)" opacity=".5"/>` : ""}<image href="globe.webp" x="${CX - 90}" y="2" width="180" height="180"/><text x="${CX}" y="204" text-anchor="middle" class="on">${esc(on)}</text>`;

  // The cards: beside the table, each on the side its pilot is on, those without a place on the shorter side.
  const n = here.length, big = n <= 10, cw = 118, ch = big ? 94 : 46, per = Math.ceil(n / 2), side = [[], []];
  const dots = here.map((x) => ({ ...x, xy: x.at ? xy(x.at) : null }));
  for (const d of dots.filter((d) => d.xy).sort((a, b) => a.xy[0] - b.xy[0])) (d.xy[0] < CX ? (side[0].length < per ? side[0] : side[1]) : side[1].length < per ? side[1] : side[0]).push(d);
  for (const d of dots.filter((d) => !d.xy)) (side[0].length <= side[1].length ? side[0] : side[1]).push(d);
  let lines = "", pts = "", cards = "";
  side.forEach((l, i) => {
    l.sort((a, b) => (a.xy?.[1] ?? 1e4) - (b.xy?.[1] ?? 1e4));
    const gap = Math.min(ch + 22, (H - 20) / Math.max(1, l.length)), y0 = Math.max(4, (H - gap * l.length) / 2);
    l.forEach((d, j) => {
      const x = i ? W - cw - 2 : 2, y = y0 + j * gap, k = d.s[0], col = COLOR(k), cx = x + cw / 2, name = d.p.name.length > 13 ? `${d.p.name.slice(0, 12)}…` : d.p.name;
      if (d.xy) lines += `<path d="M${i ? x : x + cw} ${y + ch / 2}L${d.xy[0].toFixed(1)} ${d.xy[1].toFixed(1)}" stroke="${col}" stroke-width="1.5" stroke-opacity=".85"/>`;
      if (d.xy) pts += `<circle cx="${d.xy[0].toFixed(1)}" cy="${d.xy[1].toFixed(1)}" r="${k === "ask" ? 6 : 4}" fill="${col}"/>`;
      const off = (b) => b ? "" : ' class="off"';
      cards += `<g data-pilot="${esc(d.p.id)}" tabindex="0" role="button" aria-label="${esc(`${d.p.name}: ${d.s[1]}, ${d.d.t}`)}" class="pc${k === "ask" ? " hot" : ""}" style="--c:${col}"><rect x="${x}" y="${y}" width="${cw}" height="${ch}"/><path d="M${x} ${y + ch}h${cw}" stroke-width="3"/>`
        + (big ? `<circle cx="${cx}" cy="${y + 22}" r="16"/><text x="${cx}" y="${y + 28}" class="ini">${esc(d.p.name.slice(0, 2))}</text><g class="i"><path${off(d.p.app)} d="M${x + 8} ${y + 9}h13v9h-13zM${x + 11} ${y + 21}h7"/><path${off(d.p.voice)} d="M${x + cw - 22} ${y + 17}v-2a6 6 0 0 1 12 0v2M${x + cw - 23} ${y + 16}h3v5h-3zM${x + cw - 12} ${y + 16}h3v5h-3z"/></g><text x="${cx}" y="${y + 54}" class="nm">${esc(name)}</text><text x="${cx}" y="${y + 70}" class="st">${esc(d.s[1])}</text><text x="${cx}" y="${y + 86}" class="km">${esc(d.d.t)}</text>`
          : `<text x="${cx}" y="${y + 18}" class="nm">${esc(name)}</text><text x="${cx}" y="${y + 36}" class="st">${esc(d.s[1])}</text>`) + "</g>";
    });
  });
  s += lines;
  if (cxy) {
    for (const [r, o] of [[14, .9], [26, .6], [40, .3]]) s += `<ellipse cx="${cxy[0]}" cy="${cxy[1]}" rx="${r}" ry="${r * .42}" fill="none" stroke="${COLOR("ask")}" stroke-width="2" opacity="${o}"/>`;
    for (const d of dots.filter((d) => d.s[0] === "coming" && d.xy)) s += `<path d="M${d.xy[0]} ${d.xy[1]}Q${(d.xy[0] + cxy[0]) / 2} ${Math.min(d.xy[1], cxy[1]) - 34} ${cxy[0]} ${cxy[1]}" fill="none" stroke="${COLOR("coming")}" stroke-width="3.500"/>`;
  }
  // The station's pad, and to whom its last words went.
  const last = v.log?.findLast((x) => x.by !== "pilot" && (!c || x.call === c.id)), to = last ? dots.filter((d) => d.xy && (last.to.length ? last.to.includes(d.p.name) : true)) : [];
  const px = CX, py = CY + RY + 4;
  for (const d of to) s += `<path class="beam" d="M${px} ${py}Q${(px + d.xy[0]) / 2} ${d.xy[1] + 34} ${d.xy[0]} ${d.xy[1]}"/>`;
  return `${s}${pts}<ellipse cx="${px}" cy="${py}" rx="50" ry="16" fill="#0b3a4c" stroke="#6fe6ff" stroke-width="2"/><ellipse cx="${px}" cy="${py}" rx="66" ry="22" fill="none" stroke="#6fe6ff" stroke-opacity=".4"/><text x="${px}" y="${py + 5}" class="nm">${esc(v.station)}</text>${cards}</svg>`;
}

/** Around the caller, by distance: every ring is ten times farther than the one inside it. */
export function radar(v, c, rows) {
  const R = 172, CX2 = 222, CY2 = 200, am = "#ffb54a", from = v.pilots.find((p) => p.id === (c ? c.who : v.me));
  const near = rows.filter((r) => r.d.m != null), top = Math.max(1e7, ...near.map((r) => r.d.m)), low = Math.min(1e6, ...near.map((r) => Math.max(r.d.m, 10)));
  const at = (m) => 34 + (R - 46) * Math.log(Math.max(m, low) / low) / Math.log(top / low);
  let s = `<svg viewBox="0 0 444 ${CY2 + R + 14}" class="radar" role="group" aria-label="Radar around ${esc(from?.name ?? "you")}, pilots by distance"><defs><radialGradient id="r1"><stop offset="0" stop-color="${am}" stop-opacity=".22"/><stop offset="1" stop-color="${am}" stop-opacity=".03"/></radialGradient><linearGradient id="r2" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${am}" stop-opacity="0"/><stop offset="1" stop-color="${am}" stop-opacity=".45"/></linearGradient></defs>
  <circle cx="${CX2}" cy="${CY2}" r="${R}" fill="url(#r1)" stroke="${am}" stroke-width="2"/><path d="M${CX2} ${CY2}V${CY2 - R}A${R} ${R} 0 0 1 ${CX2 + R * .866} ${CY2 - R / 2}Z" fill="url(#r2)" opacity=".7"/><path d="M${CX2 - R} ${CY2}H${CX2 + R}M${CX2} ${CY2 - R}V${CY2 + R}" stroke="${am}" stroke-opacity=".25"/>`;
  let t = "";
  for (let i = 0; i < 72; i++) { const a = i * Math.PI / 36, r = i % 6 ? R - 8 : R - 16; t += `M${(CX2 + R * Math.cos(a)).toFixed(1)} ${(CY2 + R * Math.sin(a)).toFixed(1)}L${(CX2 + r * Math.cos(a)).toFixed(1)} ${(CY2 + r * Math.sin(a)).toFixed(1)}`; }
  s += `<path d="${t}" stroke="${am}" stroke-opacity=".8"/>`;
  for (const [m, n] of [[1e4, "10 km"], [1e6, "1,000 km"], [1e8, "100,000 km"], [1e10, "10 million km"]]) if (m > low && m < top) { const r = at(m); s += `<circle cx="${CX2}" cy="${CY2}" r="${r.toFixed(1)}" fill="none" stroke="${am}" stroke-opacity=".45" stroke-dasharray="3 5"/><text x="${CX2 + 4}" y="${(CY2 + r - 4).toFixed(1)}" class="ring">${n}</text>`; }
  const o = from?.share?.pos, used = [];
  near.forEach((r, i) => {
    const p = r.p.share.pos, same = o && local(o) === local(p);
    // The direction seen from above; where nobody can tell it, spread out.
    let a = same ? Math.atan2(-(p.y - o.y), p.x - o.x) : -1 + i * 1.1;
    const d = at(r.d.m);
    for (let k = 0; k < 24 && used.some((u) => Math.hypot(u[0] - (CX2 + d * Math.cos(a)), u[1] - (CY2 + d * Math.sin(a))) < 26); k++) a += .3;
    const x = CX2 + d * Math.cos(a), y = CY2 + d * Math.sin(a), k = r.s[0], col = COLOR(k), left = x > CX2 + 70;
    used.push([x, y]);
    if (k === "coming") { const ux = (CX2 - x) / d, uy = (CY2 - y) / d; s += `<path d="M${x} ${y}L${CX2 - ux * 20} ${CY2 - uy * 20}" stroke="${col}" stroke-width="3"/><path d="M${CX2 - ux * 13} ${CY2 - uy * 13}L${CX2 - ux * 25 - uy * 7} ${CY2 - uy * 25 + ux * 7}L${CX2 - ux * 25 + uy * 7} ${CY2 - uy * 25 - ux * 7}Z" fill="${col}"/>`; }
    s += `<g data-pilot="${esc(r.p.id)}" tabindex="0" role="button" aria-label="${esc(`${r.p.name}: ${r.s[1]}, ${r.d.t}`)}" class="blip" style="--c:${col}"><circle cx="${x}" cy="${y}" r="16" fill="transparent"/><path d="M${x} ${y - 8}L${x + 7} ${y + 6}H${x - 7}Z"/><text x="${left ? x - 12 : x + 12}" y="${y + 5}" text-anchor="${left ? "end" : "start"}">${esc(r.p.name)}</text></g>`;
  });
  s += `<circle cx="${CX2}" cy="${CY2}" r="8" fill="${COLOR("ask")}"/><circle cx="${CX2}" cy="${CY2}" r="15" fill="none" stroke="${COLOR("ask")}" stroke-width="2"/><text x="${CX2}" y="${CY2 + 32}" text-anchor="middle" class="ctr">${esc(from?.name ?? "You")}</text>`;
  if (!near.length) s += `<text x="${CX2}" y="${CY2 + 70}" text-anchor="middle" class="ring">No distances yet</text>`;
  return `${s}</svg>`;
}
