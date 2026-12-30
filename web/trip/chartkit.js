// What the space map (chart.js) and the planet map (planet.js) of the Exploration page share: the frame with
// the stars, lines cut to the map, names where there's room, and the panel of a place.
import { KIND_LABEL } from "../placekinds.js";
import { chips, pinUrl } from "./pictures.js";
import { bigPictures } from "../bigpic.js";
import { coloursOf } from "./systems.js";

export const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
export const n1 = (v) => v.toFixed(1);
export const far = (m) => (m < 1000 ? `${Math.round(m)} m` : m < 1e6 ? `${+(m / 1000).toFixed(1)} km` : m < 1e9 ? `${Math.round(m / 1000).toLocaleString()} km` : `${+(m / 1e9).toFixed(2)} Gm`);
/** Slow at both ends, 0 to 1. */
export const ease = (x) => (x < 0.5 ? 2 * x * x : 1 - (2 - 2 * x) ** 2 / 2);
export const ramp = (a, b, x) => Math.max(0, Math.min(1, (x - a) / (b - a)));
/** From here (radius over the map's shorter side) a planet has the map to itself, and back. */
export const ENTER = 0.4, LEAVE = 0.34;

/** Stars and a faint cloud or two, in the colours of the star system: so far away that they stay put when the map moves. */
export function paintStars(el, canvas, system = "") {
  const c = canvas.getContext("2d"), w = (canvas.width = el.clientWidth), h = (canvas.height = el.clientHeight);
  let s = 7;
  const rnd = () => (s = (s * 16807) % 2147483647) / 2147483647;
  const [one, two] = coloursOf(system).sky;
  for (const [x, y, r, col] of [[0.24, 0.8, 0.42, one], [0.75, 0.25, 0.38, two]]) {
    const g = c.createRadialGradient(w * x, h * y, 0, w * x, h * y, w * r);
    g.addColorStop(0, `rgba(${col}, .42)`); g.addColorStop(1, `rgba(${col}, 0)`);
    c.fillStyle = g; c.fillRect(0, 0, w, h);
  }
  for (let i = 0; i < (w * h) / 2300; i++) {
    const b = rnd();
    c.globalAlpha = 0.2 + rnd() * 0.6;
    c.fillStyle = b > 0.93 ? "#ffe9c4" : b > 0.8 ? "#bcdcff" : "#fff";
    c.beginPath(); c.arc(rnd() * w, rnd() * h, 0.35 + b ** 6 * 1.5, 0, 7); c.fill();
  }
}

/** A line through these places on the map, only the part on it: dashes along the millions of pixels
 *  outside would take seconds. A place with `front` false (behind the planet) breaks the line. */
export function linePath(at, W, H) {
  const cut = (a, b) => {
    let t0 = 0, t1 = 1;
    for (const [p, d, top] of [[a.x, b.x - a.x, W], [a.y, b.y - a.y, H]]) {
      const u = (-60 - p) / d, w = (top + 60 - p) / d;
      if (!d) { if (p < -60 || p > top + 60) return null; } else { t0 = Math.max(t0, Math.min(u, w)); t1 = Math.min(t1, Math.max(u, w)); }
    }
    return t0 < t1 ? [t0, t1].map((t) => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t })) : null;
  };
  let d = "", end = null;
  for (let i = 1; i < at.length; i++) {
    const c = at[i - 1].front === false || at[i].front === false ? null : cut(at[i - 1], at[i]);
    if (!c) continue;
    d += `${end && Math.hypot(end.x - c[0].x, end.y - c[0].y) < 0.1 ? "" : `M${n1(c[0].x)} ${n1(c[0].y)}`}L${n1(c[1].x)} ${n1(c[1].y)}`;
    end = c[1];
  }
  return d;
}

/** Writes names with a second line (coordinates) on the first side of a drawing of radius r where
 *  nothing is yet; `taken`: the boxes in use, `letter`: how wide one is. */
export function namer(taken, W, H, letter = 7.4) {
  return (x, y, r, text, sub = "", cls = "") => {
    const w = Math.max(text.length * letter, sub.length * 6.2), h = sub ? 27 : 14;
    const sides = [["start", x + r + 7, y - 1], ["end", x - r - 7, y - 1], ["middle", x, y + r + 15], ["middle", x, y - r - h + 7], ["start", x + r + 3, y + r + 13], ["end", x - r - 3, y + r + 13], ["start", x + r + 3, y - r - h + 9], ["end", x - r - 3, y - r - h + 9],
      ["end", x - r - 3, y + r + 26], ["middle", x, y + r + 28], ["end", x - r - 3, y - r - h - 4], ["middle", x, y - r - h - 6]]; // a line further off
    for (const [anchor, tx, ty] of sides) {
      const l = anchor === "start" ? tx : anchor === "end" ? tx - w : tx - w / 2, box = [l, ty - 12, l + w, ty - 12 + h];
      if (box[0] < 2 || box[2] > W - 2 || box[1] < 2 || box[3] > H - 20 || taken.some((t) => box[0] < t[2] && box[2] > t[0] && box[1] < t[3] && box[3] > t[1])) continue;
      taken.push(box);
      return `<text class="ch-name ${cls}" x="${n1(tx)}" y="${n1(ty)}" text-anchor="${anchor}">${text}${sub ? `<tspan class="ch-xyz" x="${n1(tx)}" dy="14">${sub}</tspan>` : ""}</text>`;
    }
    return "";
  };
}

const kindPick = (kind, more = "") => `<select ${more}>${Object.entries(KIND_LABEL).map(([k, l]) => `<option value="${k}"${k === kind ? " selected" : ""}>${l}</option>`).join("")}</select>`;
/** The panel at the top right. */
export function makePanel(info, { onPick, onKind, onSize, onPicture, onSolid, onClose, onHere, onWater }) {
  let open = null, every = false; // the spot shown with its controls; all icons to pick from
  let last = null, noted = "", here = null; // draws the place shown again; the note shown; that place
  bigPictures(info, ".big-of", () => ({ b: here, name: info.querySelector("h4")?.textContent ?? "" }));
  info.addEventListener("click", (e) => {
    const what = e.target.closest("[data-do]")?.dataset.do;
    if (what === "close") onClose();
    if (what === "here") onHere?.();
    if (what === "water") onWater?.();
    if (what === "solid" && open != null) onSolid?.(open);
    if (what === "target" && open != null) onPick?.(open);
    const pic = e.target.closest("[data-pic]")?.dataset.pic, k = e.target.closest("[data-icon]")?.dataset.icon;
    if (pic === "icons") { every = !every; last?.(); } else if (pic && open != null) onPicture?.(pic, open);
    if (k && open != null) onPicture?.("icon", open, k);
  });
  info.addEventListener("change", (e) => {
    const k = e.target.value, d = e.target.dataset;
    if (e.target.matches("select[data-map]")) { e.target.blur(); onKind?.(null, k); return; }
    if (!e.target.matches("select") || open == null) return;
    e.target.blur();
    if (d.size != null) onSize?.(open, +k); else onKind?.(open, k);
  });
  const rowsOf = (rows) => rows.filter(([, b]) => b !== "" && b != null).map(([a, b]) => `<dt>${a}</dt><dd>${b}</dd>`).join("");
  return {
    hide() { info.hidden = true; open = null; info.dataset.id = ""; },
    /** What the pointer is on, or what the map is about; `is`: the type of the planet the map is about, to change it. */
    note(name, kind, rows, hint = "", is = "") {
      info.classList.remove("open"); info.dataset.id = ""; info.hidden = false; open = null;
      const html = `<h4>${name}</h4><p>${kind}</p><dl>${rowsOf(rows)}</dl>${hint ? `<p>${hint}</p>` : ""}${is ? `<label title="Not a ${KIND_LABEL[is].toLowerCase()}? Pick what it is">This is a ${kindPick(is, "data-map")}</label>` : ""}`;
      if (noted !== html || !info.querySelector("h4")) info.innerHTML = noted = html;
    },
    /** A pin put on any place of the ground, with a button that keeps it; `water`: another one that says the water is there. */
    pin(name, rows, button, water = "") {
      info.hidden = false; open = null; noted = ""; info.dataset.id = ""; info.dataset.key = "";
      const html = `<button type="button" class="ch-x" data-do="close" aria-label="Close">✕</button><h4>${name}</h4><dl>${rowsOf(rows)}</dl><button type="button" class="btn small primary" data-do="here">${button}</button>${water ? ` <button type="button" class="btn small" data-do="water">${water}</button>` : ""}`;
      if (!info.classList.contains("open") || info.innerHTML !== html) info.innerHTML = html;
      info.classList.add("open");
    },
    /** The place you flew to (a spot of the map): what it is, where, and what you can do with it.
     *  `sizes`: how far it can reach, [metres, chosen]; `solid`: a button for its 3D view; `busy`: what the AI
     *  does with its picture right now. */
    place(p, target, rows, sizes = null, solid = "", busy = "") {
      if (open !== p.id) every = false;
      last = () => this.place(p, target, rows, sizes, solid, busy);
      here = p;
      const kind = p.kind || "place", fresh = info.hidden || info.dataset.id !== String(p.id);
      info.hidden = false; open = p.id; noted = "";
      if (fresh) info.animate([{ opacity: 0, transform: "translateY(8px)" }, { opacity: 1, transform: "none" }], 500);
      const key = [p.id, p.full, kind, p.shot, p.note, p.near, p.area, solid, p.id === target, every, JSON.stringify(p.look), p.blocks?.length].join("|");
      if (info.dataset.key !== key || fresh) {
        info.innerHTML = `<button type="button" class="ch-x" data-do="close" aria-label="Close">✕</button><h4>${p.full}</h4>${p.near ? "<p>About here</p>" : ""}${p.shot ? `<button type="button" class="big-of" title="Click to open it big"><img src="${esc(pinUrl(p))}" alt="${p.look?.friend ? "Picture from a friend" : "Your screenshot"}"></button>` : ""}
          <label>This is a ${kindPick(kind)}</label>
          ${sizes ? `<label>Reaches <select data-size>${sizes.map(([m, is]) => `<option value="${m}"${is ? " selected" : ""}>${far(m)}</option>`).join("")}</select></label>` : ""}
          <div class="pic-chips">${chips(p, { all: every })}<button type="button" data-pic="icons">${every ? "Done" : p.look?.icons?.length ? "Icons…" : "＋ What is here"}</button></div>
          ${p.look?.about ? `<p class="ch-note">${esc(p.look.about)}</p>` : ""}<p class="pic-busy" hidden></p>
          ${p.shot ? `<div class="pic-acts"><button type="button" data-pic="describe" title="Gemma 4 looks at the picture on this PC: icons and a description">Describe with AI</button><button type="button" data-pic="about">Edit text</button><button type="button" data-pic="cut" title="Choose the part that shows, without chat and names">Cut</button><button type="button" data-pic="rename">Rename</button><button type="button" data-pic="discord">Post on Discord</button></div>` : ""}
          <dl></dl>${p.note ? `<p class="ch-note">${p.note}</p>` : ""}<button type="button" class="btn small${p.id === target ? " primary" : ""}" data-do="target">${p.id === target ? "◎ Clear waypoint" : "◎ Set waypoint"}</button>${p.space ? "" : ` <button type="button" class="btn small" data-pic="layout">▦ ${p.blocks?.length ? "Layout" : "Draw layout"}</button>`}${solid ? ` <button type="button" class="btn small" data-do="solid">${solid}</button>` : ""}`;
        info.querySelector("img")?.addEventListener("error", (e) => e.target.parentElement.remove());
        Object.assign(info.dataset, { key, id: String(p.id) });
        info.classList.add("open");
      }
      info.querySelector("dl").innerHTML = rowsOf(rows);
      const b = info.querySelector(".pic-busy");
      b.hidden = !busy; if (b.textContent !== busy) b.textContent = busy;
    },
  };
}

/** A flight over the map from one view to another: `s0`, `s1`: how much ground a pixel shows at first and at
 *  last, `way`: how far apart they are, `px`: the size of the map. Far apart it goes up until both ends come
 *  near each other (at most to `cap`) and down again. Gives for 0 to 1 the ground a pixel shows and the share
 *  of the way done, so that the ground passes by at an even pace. */
export function overFlight(s0, s1, way, px, cap) {
  const up = Math.max(0, Math.log(Math.min(cap, way / px) / Math.sqrt(s0 * s1))), N = 256, done = [0];
  const s = (e) => s0 * (s1 / s0) ** e * Math.exp(up * 4 * e * (1 - e));
  for (let i = 1; i <= N; i++) done.push(done[i - 1] + (s((i - 1) / N) + s(i / N)) / 2);
  return { up, at(e) { const i = Math.min(N - 1, Math.floor(e * N)), left = done[N] - done[i] - (done[i + 1] - done[i]) * (e * N - i); return { s: s(e), left: e >= 1 ? 0 : left / done[N] }; } };
}

/** The buttons that turn the view, for the frame of a map. */
export const WHEEL = `<div class="pl-wheel" role="group" aria-label="Turn the view" hidden><button type="button" data-w="left" title="Turn left (or drag with the right mouse button)" aria-label="Turn left">⟲</button><button type="button" data-w="north" title="Back to the usual view, north up" aria-label="North up"><i>▲</i><b>N</b></button><button type="button" data-w="right" title="Turn right (or drag with the right mouse button)" aria-label="Turn right">⟳</button><button type="button" data-w="up" title="Look more from the side" aria-label="Look more from the side">⌃</button><button type="button" data-w="down" title="Look more from above" aria-label="Look more from above">⌄</button><button type="button" data-w="orbit" title="Flies around this place by itself" aria-pressed="false">Orbit</button></div>`;
/** Makes them work. `begin()`: called before turning, gives `(by, more)`: turn around the middle by `by` radians and
 *  lean the view back by `more`; `can()`: whether the map still shows; `home()`: the usual view again. */
export function makeWheel(wheel, { begin, can, home }) {
  const orbit = wheel.querySelector("[data-w=orbit]"), needle = wheel.querySelector("i"), orbiting = () => orbit.getAttribute("aria-pressed") === "true";
  let turning = 0;
  /** Goes on turning, that many radians a second, until 0. */
  function spin(speed, more = 0) {
    cancelAnimationFrame(turning); turning = 0;
    orbit.setAttribute("aria-pressed", "false");
    if (!speed && !more) return;
    const walk = begin();
    let last = performance.now();
    const go = (t) => { const s = Math.max(0, Math.min(0.1, (t - last) / 1000)); last = t; if (!can()) { spin(0); return; } walk(speed * s, more * s); turning = requestAnimationFrame(go); };
    turning = requestAnimationFrame(go);
  }
  wheel.addEventListener("pointerdown", (e) => {
    const how = { left: [1.1, 0], right: [-1.1, 0], up: [0, 0.7], down: [0, -0.7] }[e.target.closest("[data-w]")?.dataset.w];
    if (!how) return;
    e.preventDefault(); wheel.setPointerCapture(e.pointerId); spin(...how);
  });
  for (const k of ["pointerup", "pointercancel"]) wheel.addEventListener(k, () => { if (!orbiting()) spin(0); });
  wheel.addEventListener("click", (e) => {
    const w = e.target.closest("[data-w]")?.dataset.w, was = orbiting();
    if (w === "orbit") { spin(was ? 0 : 0.25); if (!was) orbit.setAttribute("aria-pressed", "true"); }
    if (w === "north") { spin(0); home(); }
    // From the keyboard: one step.
    if (!e.detail && w in { left: 1, right: 1, up: 1, down: 1 }) begin()({ left: 0.26, right: -0.26 }[w] ?? 0, { up: 0.15, down: -0.15 }[w] ?? 0);
  });
  return { stop: () => spin(0), show(on, turned) { wheel.hidden = !on; needle.style.transform = `rotate(${n1((turned * 180) / Math.PI)}deg)`; } };
}
