// Draws the layout of a base: grey blocks on a plan in metres, north up, with your screenshots beside it.
// Kept with the spot on this PC; the planet map shows it when you zoom in.
import { KINDS, fresh, layoutSvg, outline, partsOf, spanOf } from "../trip/blocks.js";
import { shotUrl } from "../trip/pictures.js";
import { esc } from "../navview.js";
import { ask } from "/dialog.js";

const MOST = 60, FAR = 1000;
const FIELDS = [["w", 3, "Width", 3, 600], ["l", 4, "Length", 3, 600], ["h", 5, "Height", 2, 200], ["t", 6, "Turn", 0, 359]];
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v)), n1 = (v) => v.toFixed(1), whole = (v) => Math.round(v * 2) / 2;

export async function openLayout(b, { save, say }) {
  const d = document.createElement("dialog");
  d.className = "card arrange lay";
  d.setAttribute("aria-labelledby", "lay-head");
  d.innerHTML = `<div class="card-head"><h2 id="lay-head"></h2><button class="btn small ghost" type="button" data-do="close">Close</button></div>
    <div class="lay-bar">${Object.entries(KINDS).map(([k, v]) => `<button class="btn small" type="button" data-add="${k}">＋ ${v.name}</button>`).join("")}<span class="lay-zoom"><button class="btn small" type="button" data-zoom="1.4" aria-label="Show more ground">−</button><button class="btn small" type="button" data-zoom="0.71" aria-label="Closer">＋</button></span></div>
    <div class="lay-cols"><div><svg class="lay-plan" tabindex="0" role="application" aria-label="Plan of the base, north is up"></svg>
      <div class="lay-one"><span class="sub"></span>${FIELDS.map(([id, , t, lo, hi]) => `<label>${t} <input type="number" data-f="${id}" min="${lo}" max="${hi}" step="1"><i>${id === "t" ? "°" : "m"}</i></label>`).join("")}<button class="btn small" type="button" data-do="copy">Copy</button><button class="btn small ghost" type="button" data-do="remove">Remove</button></div></div>
      <div class="lay-side"><div class="lay-shot"><img alt="" hidden><p class="sub">Loading your screenshots…</p></div><div class="lay-strip"></div><svg class="lay-view" role="img" aria-label="The blocks from the side"></svg></div></div>
    <p class="sub">Drag a block to move it, its corner to resize it and the round knob to turn it. The arrow keys move it too, and Delete removes it. The cross is where you saved the spot.</p>
    <div class="row"><button class="btn primary" type="button" data-do="save">Save layout</button></div>`;
  const $ = (s) => d.querySelector(s), plan = $(".lay-plan"), one = $(".lay-one"), image = $(".lay-shot img");
  $("h2").textContent = `Layout of ${b.name}`;
  let blocks = structuredClone(b.blocks ?? []), on = blocks.length ? 0 : -1, held = null, was = JSON.stringify(blocks);
  // Half the height of the plan, in metres: the cross stays in the middle.
  let half = 120;
  /** Far enough out for all blocks; `least`: not closer than this. */
  const fitAll = (least) => { const wide = (plan.clientWidth || 640) / (plan.clientHeight || 420), all = blocks.flatMap(outline); half = clamp(Math.max(least, ...all.map((p) => Math.max(Math.abs(p[0]) / wide, Math.abs(p[1])) * 1.2)), 20, 1500); };

  function draw() {
    const W = plan.clientWidth || 640, H = plan.clientHeight || 420, k = H / 2 / half, at = ([x, y]) => [W / 2 + x * k, H / 2 - y * k], line = (l) => `M${l.map((p) => at(p).map(n1).join(" ")).join("L")}Z`;
    const step = [5, 10, 20, 50, 100, 200, 500].find((s) => s * k >= 34) ?? 500, across = W / 2 / k;
    let net = "";
    for (let m = -Math.floor(across / step) * step; m <= across; m += step) net += `M${n1(at([m, 0])[0])} 0V${H}`;
    for (let m = -Math.floor(half / step) * step; m <= half; m += step) net += `M0 ${n1(at([0, m])[1])}H${W}`;
    const shapes = blocks.map((q, i) => `<g data-i="${i}" class="lay-b${i === on ? " on" : ""}"><path d="${line(outline(q))}" class="lay-area"/>${partsOf(q).map((p) => `<path d="${line(p.at)}" class="lay-part"/>`).join("")}</g>`).join("");
    let grips = "";
    if (blocks[on]) {
      const o = outline(blocks[on]).map(at), top = [(o[0][0] + o[1][0]) / 2, (o[0][1] + o[1][1]) / 2], c = at(blocks[on].slice(1, 3)), l = Math.hypot(top[0] - c[0], top[1] - c[1]) || 1, knob = [top[0] + ((top[0] - c[0]) / l) * 24, top[1] + ((top[1] - c[1]) / l) * 24];
      grips = `<path d="M${top.map(n1).join(" ")}L${knob.map(n1).join(" ")}" class="lay-stem"/><circle cx="${n1(knob[0])}" cy="${n1(knob[1])}" r="8" class="lay-grip" data-grip="turn"/><rect x="${n1(o[2][0] - 7)}" y="${n1(o[2][1] - 7)}" width="14" height="14" class="lay-grip" data-grip="size"/>`;
    }
    plan.setAttribute("viewBox", `0 0 ${W} ${H}`);
    plan.innerHTML = `<path d="${net}" class="lay-net"/>${shapes}<path d="M${W / 2 - 9} ${H / 2}h18M${W / 2} ${H / 2 - 9}v18" class="lay-here"/>${grips}<text x="10" y="${H - 10}">One square is ${step} m</text><text x="${W / 2}" y="16" text-anchor="middle">N</text>`;
    const q = blocks[on];
    one.classList.toggle("off", !q);
    one.querySelector("span").textContent = q ? KINDS[q[0]].name : blocks.length ? "Click a block to change it" : "Add a block to start";
    for (const [id, i] of FIELDS) { const f = one.querySelector(`[data-f="${id}"]`); f.disabled = !q; if (document.activeElement !== f) f.value = q ? Math.round(q[i]) : ""; }
    for (const x of one.querySelectorAll("button")) x.disabled = !q;
    for (const x of d.querySelectorAll("[data-add]")) x.disabled = blocks.length >= MOST;
    const view = $(".lay-view"), VW = 360, VH = 170;
    let v = layoutSvg(blocks, { k: 1 });
    const fit = Math.min((VW - 24) / Math.max(1, v.right - v.left), (VH - 20) / Math.max(1, v.bottom - v.top), 6);
    v = layoutSvg(blocks, { k: fit });
    view.setAttribute("viewBox", `0 0 ${VW} ${VH}`);
    view.innerHTML = blocks.length ? `<g transform="translate(${n1(VW / 2 - (v.left + v.right) / 2)} ${n1(VH / 2 - (v.top + v.bottom) / 2)})">${v.svg}</g>` : "";
  }

  // ---- by hand
  const where = (e) => { const r = plan.getBoundingClientRect(), k = r.height / 2 / half; return [(e.clientX - r.left - r.width / 2) / k, (r.top + r.height / 2 - e.clientY) / k]; };
  plan.addEventListener("pointerdown", (e) => {
    const grip = e.target.closest("[data-grip]")?.dataset.grip, i = e.target.closest("[data-i]")?.dataset.i, p = where(e);
    if (!grip) on = i == null ? -1 : +i;
    if (blocks[on]) { held = { grip: grip ?? "move", p, q: [...blocks[on]] }; plan.setPointerCapture(e.pointerId); }
    draw();
  });
  plan.addEventListener("pointermove", (e) => {
    if (!held) return;
    const p = where(e), q = blocks[on], [, x, y, , , , turn] = held.q;
    if (held.grip === "move") { q[1] = whole(clamp(x + p[0] - held.p[0], -FAR, FAR)); q[2] = whole(clamp(y + p[1] - held.p[1], -FAR, FAR)); }
    // Every 5 degrees, so walls line up; the field takes any number.
    if (held.grip === "turn") q[6] = (Math.round(((Math.atan2(p[0] - x, p[1] - y) * 180) / Math.PI) / 5) * 5 + 360) % 360;
    if (held.grip === "size") { const a = (turn * Math.PI) / 180, e1 = p[0] - x, n = p[1] - y; q[3] = clamp(Math.round(2 * Math.abs(e1 * Math.cos(a) - n * Math.sin(a))), 3, 600); q[4] = clamp(Math.round(2 * Math.abs(e1 * Math.sin(a) + n * Math.cos(a))), 3, 600); }
    draw();
  });
  for (const k of ["pointerup", "pointercancel"]) plan.addEventListener(k, () => { held = null; });
  plan.addEventListener("wheel", (e) => { e.preventDefault(); zoom(Math.exp(e.deltaY * 0.0012)); }, { passive: false });
  const zoom = (f) => { half = clamp(half * f, 20, 1500); draw(); };
  const remove = () => { if (blocks[on]) { blocks.splice(on, 1); on = Math.min(on, blocks.length - 1); draw(); } };
  d.addEventListener("keydown", (e) => {
    e.stopPropagation();
    const q = blocks[on], by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
    if (!q || e.target.matches("input")) return;
    if (by) { e.preventDefault(); const s = e.shiftKey ? 10 : 1; q[1] = clamp(q[1] + by[0] * s, -FAR, FAR); q[2] = clamp(q[2] + by[1] * s, -FAR, FAR); draw(); }
    if (e.key === "Delete") remove();
  });
  one.addEventListener("input", (e) => { const f = FIELDS.find((x) => x[0] === e.target.dataset.f), v = parseFloat(e.target.value); if (f && blocks[on] && Number.isFinite(v)) { blocks[on][f[1]] = clamp(v, f[3], f[4]); draw(); } });
  const leave = async () => { if (JSON.stringify(blocks) === was || await ask("Close without saving? Your changes to this layout are lost.", { ok: "Close", danger: true })) d.close(); };
  d.addEventListener("cancel", (e) => { e.preventDefault(); leave(); });
  d.addEventListener("click", async (e) => {
    const t = e.target.closest("button"), add = t?.dataset.add, what = t?.dataset.do;
    // Beside the last one, so they don't lie on top of each other.
    if (add) { const last = blocks.at(-1), size = KINDS[add].size[0], x = last ? whole(clamp(Math.max(...outline(last).map((p) => p[0])) + 6 + size / 2, -FAR, FAR)) : 0; blocks.push(fresh(add, x, last ? last[2] : 0)); on = blocks.length - 1; fitAll(half); draw(); }
    if (t?.dataset.zoom) zoom(+t.dataset.zoom);
    if (t?.dataset.shot) show(t.dataset.shot);
    if (what === "remove") remove();
    if (what === "copy" && blocks[on] && blocks.length < MOST) { const q = [...blocks[on]]; q[1] = clamp(q[1] + q[3] * 0.6 + 4, -FAR, FAR); q[2] = clamp(q[2] - q[4] * 0.6 - 4, -FAR, FAR); blocks.push(q); on = blocks.length - 1; draw(); }
    if (what === "close") leave();
    if (what === "save") { t.disabled = true; const v = await save(blocks); t.disabled = false; if (v?.ok === false) { say(v.message, false); return; } was = JSON.stringify(blocks); d.close(); }
  });
  d.addEventListener("close", () => { watch.disconnect(); d.remove(); }, { once: true });

  // ---- your screenshots: the one of the spot, then those from around when you saved it
  const note = $(".lay-shot p");
  function show(s) { image.src = shotUrl("file", s); image.hidden = false; note.hidden = true; for (const x of d.querySelectorAll("[data-shot]")) x.setAttribute("aria-pressed", String(x.dataset.shot === s)); }
  image.addEventListener("error", () => { image.hidden = true; note.hidden = false; note.textContent = "Your screenshots only show on the PC."; });
  const watch = new ResizeObserver(draw);
  document.body.append(d); d.showModal(); fitAll(blocks.length ? 40 : 120); watch.observe(plan); draw();
  const items = (await fetch("/api/gallery").then((r) => (r.ok ? r.json() : null)).catch(() => null))?.items ?? [];
  const far = (i) => Math.abs(i.modifiedMs - b.saved_ms), all = [...new Set([b.shot, ...items.sort((x, y) => far(x) - far(y)).map((i) => `${i.src}/${i.name}`)].filter(Boolean))].slice(0, 24);
  $(".lay-strip").innerHTML = all.map((s) => `<button type="button" data-shot="${esc(s)}" aria-label="Show this screenshot"><img src="${esc(shotUrl("thumb", s))}" alt="" loading="lazy"></button>`).join("");
  if (all.length) show(all[0]); else note.textContent = "No screenshots yet. Take some of the base in the game and they show here.";
}
