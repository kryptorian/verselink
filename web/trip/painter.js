// The paint tool: water on a planet and fields on the map of space, painted with the pointer in a brush as big
// on the map as its ring, so zooming in paints finer. Island and peninsula draw the water around them.
import { GROUND, island, peninsula } from "./ground.js";
import { apart } from "./globe.js";
import { ask } from "/dialog.js";

const SIZES = { S: 16, M: 34, L: 70 };
/** How the ground looks; heat and lines need measured heights. */
const LOOKS = {
  soil: ["Ground", "The ground you have explored, in quiet colours; the game gives heights only, so the colours are a guess"],
  heat: ["Heatmap", "Colours by height: each type of planet has its own. They fit the ground in view, so zoom in to see small hills; the bar at the bottom says how high"],
  lines: ["Height lines", "Green valleys to orange peaks, with black lines of the same height"], simple: ["Simple 2D", "Flat colours without mountains: the least work for your PC"],
};
const SHAPES = { island: ["Island", "Click where it is: land with water all around"], peninsula: ["Peninsula", "Press at its tip and drag to the mainland: water on both sides"] };

/** What it paints on a planet; the map of space has its own (FIELDS). A place is { lat, lon } there and { x, y } here. */
const PLANET = {
  kinds: GROUND, shapes: SHAPES, open: "🖌 Mark water", title: "Draw lakes, rivers and the sea: heights alone can't tell water from flat ground", group: "Water",
  tilt: "Mountains stand up on the planet; zoomed in, you see them from the side",
  hint: "The wheel zooms, the right button turns the planet.", clear: (n) => `Take all marked water off ${n}? Maps from friends go too. You can't undo it.`,
  far: apart, dab: (p, r, kind) => [p.lat, p.lon, r, kind],
};
export const FIELDS = {
  kinds: { asteroids: ["Asteroids", "#a08a6c"], nebula: ["Nebula", "var(--nebula, #9a6bd8)"] }, shapes: {}, open: "🖌 Paint a field", title: "Draw how far an asteroid field or a nebula reaches", group: "Kind of field",
  tilt: "Look at space from the side and turn it (or drag with the right mouse button)",
  hint: "Paint where the field is, or press Here at your last /showlocation. The wheel zooms, the right button moves the map.", clear: (n) => `Take all painted fields off the map of ${n}?`,
  far: (a, b) => Math.hypot(a.x - b.x, a.y - b.y), dab: (p, r, kind) => [p.x, p.y, r, kind],
};

/** `pxPerRad()`: pixels per radian of the planet, or per metre in space. */
export function makePainter(el, { onPaint, at, pxPerRad, you, redraw, onLook, on3d, onCave, what = PLANET }) {
  let on = false, tool = Object.keys(what.kinds)[0], size = "M", stroke = null, waiting = [], pointer = null, key = "", busy = false;
  const swatch = (k, [label, colour]) => `<button type="button" data-t="${k}" title="${label}"><i style="background:${colour}"></i>${label}</button>`;
  el.innerHTML = `<button type="button" class="btn small pt-open" title="${what.title}">${what.open}</button>${onLook ? `<div class="pt-look" role="group" aria-label="Look of the ground">${Object.entries(LOOKS).map(([k, [l, t]]) => `<button type="button" data-look="${k}" title="${t}">${l}</button>`).join("")}</div>` : ""}<button type="button" class="btn small pt-3d" hidden title="${what.tilt}">◆ 3D</button><button type="button" class="btn small pt-cave" hidden title="The caves you walked through, to turn and look into">◗ 3D caves</button>
    <div class="pt-box" hidden><div class="pt-kinds" role="group" aria-label="${what.group}">${Object.entries(what.kinds).map(([k, g]) => swatch(k, g)).join("")}</div>
    <div class="pt-kinds pt-shapes" role="group" aria-label="Shapes">${Object.entries(what.shapes).map(([k, [l, t]]) => `<button type="button" data-t="${k}" title="${t}">${l}</button>`).join("")}<button type="button" data-t="" title="Takes paint off">Rub out</button></div>
    <div class="pt-row"><span class="pt-sizes" role="group" aria-label="Brush size">${Object.keys(SIZES).map((s) => `<button type="button" data-s="${s}" title="Brush size">${s}</button>`).join("")}</span><button type="button" data-a="here" title="One dab where your last /showlocation was">Here</button><button type="button" data-a="undo">Undo</button><button type="button" data-a="clear">Clear</button></div>
    <p class="pt-hint"></p><button type="button" class="btn small primary" data-a="done">Done</button></div>`;
  const box = el.querySelector(".pt-box"), button = el.querySelector(".pt-open"), looks = el.querySelector(".pt-look"), hint = el.querySelector(".pt-hint"), solid = el.querySelector(".pt-3d"), cave = el.querySelector(".pt-cave");
  const r = () => SIZES[size] / pxPerRad();
  let info = {};

  function show() {
    box.hidden = !on; button.hidden = on; solid.hidden = on || !info.heights || info.look === "simple"; if (looks) looks.hidden = on; cave.hidden = on || !info.caves; solid.setAttribute("aria-pressed", !!info.solid); looks?.querySelectorAll("button").forEach((b) => { b.setAttribute("aria-pressed", b.dataset.look === info.look); b.disabled = !info.heights && (b.dataset.look === "heat" || b.dataset.look === "lines"); }); el.classList.toggle("on", on);
    el.querySelectorAll("[data-t]").forEach((b) => b.setAttribute("aria-pressed", b.dataset.t === tool));
    el.querySelectorAll("[data-s]").forEach((b) => b.setAttribute("aria-pressed", b.dataset.s === size));
    el.querySelector("[data-a=here]").disabled = !you();
    el.querySelector("[data-a=undo]").disabled = !info.undo;
    el.querySelector("[data-a=clear]").disabled = !info.any;
    const text = `${what.shapes[tool] ? `${SHAPES[tool][1]}. ` : ""}${what.hint}${info.air ? ` Outside where you are: ${info.air}.` : ""}`;
    if (hint.textContent !== text) hint.textContent = text;
  }
  el.addEventListener("click", async (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    if (b.dataset.look) { onLook(b.dataset.look); return; }
    if (b === solid) { on3d(); return; }
    if (b === cave) { onCave(); return; }
    if (b === button) on = true;
    if (b.dataset.t != null) tool = b.dataset.t;
    if (b.dataset.s) size = b.dataset.s;
    const a = b.dataset.a;
    if (a === "done") on = false;
    if (a === "undo") send("undo");
    if (a === "clear" && await ask(what.clear(info.name), { ok: "Take it off", danger: true })) send("clear");
    if (a === "here" && you()) { const p = you(); send(make(p, p)); }
    show(); redraw();
  });

  const make = (p, to) => (tool === "island" ? island(p, r() * 1.6) : tool === "peninsula" ? peninsula(p, to, r()) : [what.dab(p, r(), tool)]);
  /** Shows the paint at once, until the app has saved it. */
  async function send(stroke1) {
    const mine = Array.isArray(stroke1) ? stroke1 : [];
    waiting.push(mine); busy = true;
    try { await onPaint?.(stroke1); } finally { waiting = waiting.filter((w) => w !== mine); busy = false; redraw(); }
  }
  show();
  return {
    on: () => on,
    stop() { on = false; stroke = null; show(); },
    dabs: () => [...waiting.flat(), ...(stroke?.dabs ?? [])],
    state(i) { info = i; const k = JSON.stringify([i, on, !!you()]); if (k !== key) { key = k; show(); } },
    down(e) {
      const p = at(e);
      if (!p) return;
      stroke = { from: p, last: p, dabs: make(p, p) };
      redraw();
    },
    move(e) {
      pointer = on ? e : null;
      if (stroke) {
        const p = at(e);
        if (p && tool === "peninsula") { stroke.dabs = peninsula(stroke.from, p, r()); redraw(); }
        else if (p && tool !== "island" && what.far(p, stroke.last) > r() * 0.35 && stroke.dabs.length < 1500) { stroke.dabs.push(what.dab(p, r(), tool)); stroke.last = p; redraw(); }
      }
      this.ring();
    },
    up(e) {
      const s = stroke;
      stroke = null;
      if (s && e.type === "pointerup") send(s.dabs); else if (s) redraw();
    },
    leave() { pointer = null; this.ring(); },
    /** The brush's ring around the pointer. */
    ring(c = el.parentElement.querySelector(".pt-brush")) {
      if (!c) return;
      const b = c.ownerSVGElement.getBoundingClientRect(), show = on && pointer && !busy;
      c.setAttribute("r", show ? SIZES[size] * (tool === "island" ? 1.6 : 1) : 0);
      if (show) { c.setAttribute("cx", pointer.clientX - b.left); c.setAttribute("cy", pointer.clientY - b.top); }
    },
  };
}
