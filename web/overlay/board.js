// The arranging screen over the game: every overlay at its real size with example content. The desktop
// app opens it over the whole screen when the player presses the move hotkey, and closes it again.
import { TAGS, FORM, ROOM } from "./names.js";

const $ = (id) => document.getElementById(id);
const q = new URLSearchParams(location.search);
// Where this screen starts, in the coordinates the overlays are saved in.
const OX = Number(q.get("x")) || 0, OY = Number(q.get("y")) || 0;
const MIN = 0.3, MAX = 3;
const clamp = (n, a, b) => Math.max(a, Math.min(Math.max(a, b), n));
const round = (n) => Math.round(n * 1000) / 1000;

let items = [], picked = null, hotkey = "", theme = null;
const undo = [];
const boxes = new Map(); // w -> { el, frame, natural }

const post = (action, body) => fetch("/api/ingame/" + action, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).catch(() => {});
const form = (w) => FORM[w] ?? 900;
const scaled = (w) => typeof form(w) === "number";

/** The size of the overlay itself on this screen. */
function sizeOf(it) {
  const n = boxes.get(it.w)?.natural;
  if (scaled(it.w)) return n ? [n[0] * scaleOf(it), n[1] * scaleOf(it)] : [it.width, it.height];
  return [it.wide, form(it.w) === "width" && n ? n[1] : it.high];
}
/** Before it was ever arranged here: as big as it was drawn in its window. */
function scaleOf(it) {
  if (it.scale) return it.scale;
  const n = boxes.get(it.w)?.natural;
  return n ? clamp(Math.min(1, it.width / n[0], it.height / n[1]), MIN, 1) : 1;
}
/** The empty rim around an overlay in its window: the frame, snapping and the screen's edge leave it out. */
const rimOf = (it) => (it.w === "mapper" ? 0 : 10 * (scaled(it.w) ? scaleOf(it) : 1));
const here = (it) => { const x = it.x - OX + it.width / 2, y = it.y - OY + it.height / 2; return x >= 0 && y >= 0 && x < innerWidth && y < innerHeight; };
function keepIn(it) {
  const [w, h] = sizeOf(it), r = rimOf(it);
  it.x = OX + clamp(it.x - OX, -r, innerWidth - w + r);
  it.y = OY + clamp(it.y - OY, -r, innerHeight - h + r);
}

// ---- saving

let saving = Promise.resolve(), later = 0;
function saveNow() {
  clearTimeout(later);
  const out = items.filter((i) => !i.away).map((it) => {
    const [w, h] = sizeOf(it), [rw, rh] = form(it.w) === "fill" ? [1, 1] : ROOM[it.w] ?? [1.05, 1.05];
    return { w: it.w, x: round(it.x), y: round(it.y), width: Math.ceil(w * rw), height: Math.ceil(h * rh), ...(scaled(it.w) && boxes.get(it.w)?.natural ? { scale: round(scaleOf(it)) } : {}) };
  });
  saving = saving.then(() => post("place", { items: out, on: [OX, OY, innerWidth, innerHeight] }));
  return saving;
}
const saveSoon = () => { clearTimeout(later); later = setTimeout(saveNow, 300); };
const snapshot = () => JSON.stringify(items);
function remember(was) {
  if (was === snapshot() || was === undo.at(-1)) return;
  undo.push(was);
  if (undo.length > 50) undo.shift();
  $("undo").disabled = false;
}
/** One change by the player: can be undone, is saved. */
function change(f) { const was = snapshot(); f(); remember(was); draw(); saveNow(); }
async function takeBack() {
  if (!undo.length) return;
  const old = JSON.parse(undo.pop()), gone = old.filter((o) => !items.some((i) => i.w === o.w));
  items = old;
  $("undo").disabled = !undo.length;
  draw();
  for (const it of gone) await post("add", { w: it.w, query: it.query, width: it.width, height: it.height, x: Math.max(0, it.x), y: Math.max(0, it.y) });
  await saveNow();
}

// ---- drawing

function makeBox(it) {
  const el = document.createElement("div"), frame = document.createElement("iframe"), name = document.createElement("b"), corner = document.createElement("i");
  const [title, colour] = TAGS[it.w] ?? [it.w, "#3fe0ff"];
  el.className = "box"; el.dataset.w = it.w; el.style.setProperty("--tag", colour);
  el.classList.toggle("wide", form(it.w) === "width");
  name.textContent = title;
  const p = new URLSearchParams(it.query);
  // Its real look with an example in it, standing still.
  for (const [k, v] of Object.entries({ w: it.w, preview: 1, relay: 1, board: 1 })) p.set(k, v);
  if (!p.get("fx")) p.set("fx", "light");
  if (it.w === "globe") p.set("sample", 1);
  frame.src = `/overlay/view.html?${p}`; frame.tabIndex = -1; frame.title = title;
  el.append(frame, name, corner);
  $("boxes").append(el);
  const b = { el, frame, natural: null };
  el.addEventListener("pointerdown", (e) => grab(e, it.w, e.target === corner));
  el.addEventListener("wheel", (e) => { e.preventDefault(); pick(it.w); resizeBy(it.w, e.deltaY < 0 ? 1 : -1); }, { passive: false });
  boxes.set(it.w, b);
  return b;
}

function draw() {
  for (const [w, b] of boxes) if (!items.some((i) => i.w === w)) { b.el.remove(); boxes.delete(w); }
  const area = (it) => { const [w, h] = sizeOf(it); return w * h; };
  const order = [...items].sort((a, b) => area(b) - area(a)); // small ones on top, so each can be reached
  for (const it of items) {
    const b = boxes.get(it.w) ?? makeBox(it);
    b.el.hidden = !!it.away;
    const [w, h] = sizeOf(it);
    Object.assign(b.el.style, { left: `${it.x - OX}px`, top: `${it.y - OY}px`, width: `${w}px`, height: `${h}px`, zIndex: order.indexOf(it) + 1 });
    b.el.style.setProperty("--rim", `${rimOf(it)}px`);
    b.el.classList.toggle("on", it.w === picked);
    b.el.classList.toggle("low", it.y - OY + rimOf(it) < 18);
    if (scaled(it.w)) b.frame.contentWindow?.postMessage({ scdash: "scale", data: scaleOf(it) }, location.origin);
  }
  drawPanel();
}

const measure = (it) => { if (it.away) return "other screen"; if (scaled(it.w)) return `${Math.round(scaleOf(it) * 100)} %`; const [w, h] = sizeOf(it); return `${Math.round(w)} × ${Math.round(h)}`; };
function drawPanel() {
  const list = $("list");
  while (list.children.length > items.length) list.lastChild.remove();
  items.forEach((it, n) => {
    let row = list.children[n]?.firstChild;
    if (!row) {
      const li = document.createElement("li");
      row = document.createElement("button"); row.type = "button"; row.append(document.createElement("span"), document.createElement("small"));
      row.addEventListener("click", () => { const i = items.find((x) => x.w === row.dataset.w); if (i.away) change(() => { delete i.away; i.x = OX + (innerWidth - i.width) / 2; i.y = OY + (innerHeight - i.height) / 2; keepIn(i); }); pick(row.dataset.w); });
      li.append(row); list.append(li);
    }
    const [title, colour] = TAGS[it.w] ?? [it.w, "#3fe0ff"];
    row.dataset.w = it.w; row.style.setProperty("--tag", colour); row.classList.toggle("on", it.w === picked);
    row.children[0].textContent = title; row.children[1].textContent = measure(it);
    row.title = it.away ? "Click to bring it to this screen" : "";
  });
  const it = items.find((i) => i.w === picked);
  $("one").hidden = !it || !!it.away;
  if (it) $("size").textContent = scaled(it.w) ? measure(it) : `${Math.round(sizeOf(it)[0])} px`;
}
function pick(w) { if (picked !== w) { picked = w; draw(); } }

// ---- moving and sizing

function setSize(it, w, h) {
  delete it.window;
  const n = boxes.get(it.w)?.natural;
  if (scaled(it.w)) { if (n) it.scale = round(clamp(w / n[0], MIN, Math.min(MAX, innerWidth / n[0], innerHeight / n[1]))); return; }
  it.wide = Math.round(clamp(w, 140, innerWidth + 20));
  if (form(it.w) === "fill") it.high = Math.round(clamp(h, 90, innerHeight + 20));
}
let turning = 0, before = null;
function resizeBy(w, way) {
  const it = items.find((i) => i.w === w);
  if (!it || it.away) return;
  // One turn of the wheel is one step back for Undo.
  before ??= snapshot();
  const [x, y] = sizeOf(it), k = 1 + 0.05 * way;
  delete it.window;
  if (scaled(w)) it.scale = round(clamp(Math.round((scaleOf(it) + 0.05 * way) * 20) / 20, MIN, MAX)); else setSize(it, x * k, y * k);
  keepIn(it); draw();
  clearTimeout(turning);
  turning = setTimeout(() => { remember(before); before = null; saveNow(); }, 350);
}

/** The nearest edge or middle to snap to: [how far to move, the line]. */
function snap(ends, lines) {
  let best = [0, null];
  for (const e of ends) for (const l of lines) if (Math.abs(l - e) < 8 && (best[1] == null || Math.abs(l - e) < Math.abs(best[0]))) best = [l - e, l];
  return best;
}
function guide(id, side, at) { const g = $(id); g.hidden = at == null; if (at != null) g.style[side] = `${at}px`; }

function grab(e, w, corner) {
  if (e.button !== 0) return;
  e.preventDefault(); window.focus();
  pick(w);
  const it = items.find((i) => i.w === w), el = boxes.get(w).el, was = snapshot(), from = { x: it.x, y: it.y, size: sizeOf(it) };
  const others = items.filter((o) => o !== it && !o.away).map((o) => { const [ow, oh] = sizeOf(o); const r = rimOf(o); return [o.x - OX + r, o.y - OY + r, ow - 2 * r, oh - 2 * r]; });
  const across = [0, innerWidth / 2, innerWidth, ...others.flatMap(([x, , ow]) => [x, x + ow])], down = [0, innerHeight / 2, innerHeight, ...others.flatMap(([, y, , oh]) => [y, y + oh])];
  el.setPointerCapture(e.pointerId);
  const move = (m) => {
    const dx = m.clientX - e.clientX, dy = m.clientY - e.clientY, [sw, sh] = from.size;
    if (corner) setSize(it, scaled(w) ? sw * Math.max((sw + dx) / sw, (sh + dy) / sh) : sw + dx, sh + dy);
    else {
      let x = from.x - OX + dx, y = from.y - OY + dy, gx = null, gy = null;
      if (!m.altKey) {
        const r = rimOf(it), [mx, lx] = snap([x + r, x + sw / 2, x + sw - r], across), [my, ly] = snap([y + r, y + sh / 2, y + sh - r], down);
        x += mx; y += my; gx = lx; gy = ly;
      }
      it.x = OX + x; it.y = OY + y;
      keepIn(it);
      guide("gx", "left", gx); guide("gy", "top", gy);
    }
    draw();
  };
  const end = () => {
    el.removeEventListener("pointermove", move);
    guide("gx"); guide("gy");
    keepIn(it); remember(was); draw(); saveNow();
  };
  el.addEventListener("pointermove", move);
  el.addEventListener("lostpointercapture", end, { once: true });
}

// The panel can be moved out of the way too.
$("panel").querySelector("header").addEventListener("pointerdown", (e) => {
  if (e.target.closest("button")) return;
  const p = $("panel"), head = e.currentTarget, x = e.clientX - p.offsetLeft, y = e.clientY - p.offsetTop;
  head.setPointerCapture(e.pointerId);
  const move = (m) => putPanel(m.clientX - x, m.clientY - y);
  head.addEventListener("pointermove", move);
  head.addEventListener("lostpointercapture", () => { head.removeEventListener("pointermove", move); try { localStorage.setItem("scdash.boardPanel", JSON.stringify([p.offsetLeft, p.offsetTop])); } catch { /* storage blocked */ } }, { once: true });
});
function putPanel(x, y) { const p = $("panel"); p.style.left = `${clamp(x, 0, innerWidth - p.offsetWidth)}px`; p.style.top = `${clamp(y, 0, innerHeight - p.offsetHeight)}px`; }
$("fold").addEventListener("click", () => { const f = $("inside").hidden = !$("inside").hidden; $("fold").textContent = f ? "▴" : "▾"; $("fold").title = f ? "Open" : "Fold"; $("fold").setAttribute("aria-label", $("fold").title); });

const done = () => saveNow().then(() => post("edit", { on: false }));
$("done").addEventListener("click", done);
$("undo").addEventListener("click", takeBack);
$("less").addEventListener("click", () => resizeBy(picked, -1));
$("more").addEventListener("click", () => resizeBy(picked, 1));
$("off").addEventListener("click", () => {
  const was = snapshot(), w = picked;
  items = items.filter((i) => i.w !== w); picked = null;
  remember(was); draw();
  post("remove", { w });
});

addEventListener("keydown", (e) => {
  if (e.key === "Escape" || (e.key === "Enter" && !e.target.closest?.("button"))) { e.preventDefault(); if (!e.repeat) done(); return; }
  if (e.key === "Tab") {
    e.preventDefault();
    const all = items.filter((i) => !i.away), n = all.findIndex((i) => i.w === picked);
    if (all.length) pick(all[(n + (e.shiftKey ? -1 : 1) + all.length) % all.length].w);
    return;
  }
  const to = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key], it = items.find((i) => i.w === picked);
  if (!to || !it || it.away) return;
  e.preventDefault();
  if (e.shiftKey) { resizeBy(picked, to[0] - to[1]); return; }
  const step = e.ctrlKey ? 1 : 10;
  change(() => { it.x += to[0] * step; it.y += to[1] * step; keepIn(it); });
});
addEventListener("contextmenu", (e) => e.preventDefault());

// ---- the examples: they say how big they are, and get their data from here

const toFrames = (kind, data) => { for (const b of boxes.values()) b.frame.contentWindow?.postMessage({ scdash: kind, data }, location.origin); };
addEventListener("message", (e) => {
  if (e.origin !== location.origin || !e.data?.natural) return;
  for (const [w, b] of boxes) if (b.frame.contentWindow === e.source) {
    if (b.ready !== e.source) { b.ready = e.source; if (theme) e.source.postMessage({ scdash: "overlaytheme", data: theme }, location.origin); }
    const [nw, nh] = e.data.natural, was = b.natural;
    // It never gets smaller again: numbers come and go.
    b.natural = was ? [Math.max(was[0], nw), Math.max(was[1], nh)] : [nw, nh];
    if (form(w) === "width") b.natural[1] = nh;
    if (was && was[0] === b.natural[0] && was[1] === b.natural[1]) return;
    const it = items.find((i) => i.w === w);
    // Too big for its window: there it was drawn as big as fits, so it starts like that here.
    // Its numbers come a moment later and make it wider, so this counts until the player sizes it.
    if (it?.scale && it.window && scaled(w) && b.natural[0] * it.scale > it.window) it.scale = round(clamp(it.window / b.natural[0], 0.1, MAX));
    if (it && !it.away) { keepIn(it); draw(); saveSoon(); }
    return;
  }
});
const es = new EventSource("/api/stream");
es.addEventListener("frame", (e) => toFrames("frame", JSON.parse(e.data)));
es.addEventListener("overlaytheme", (e) => { theme = JSON.parse(e.data); toFrames("overlaytheme", theme); });

// Did Windows let go of the mouse? If not, say what helps.
setInterval(() => { $("stuck").hidden = document.hasFocus(); }, 700);

const [v, t] = await Promise.all(["/api/ingame", "/api/overlay-theme"].map((u) => fetch(u).then((r) => r.json()).catch(() => null)));
theme = t;
// Places for each ship: whose are arranged here, and a press to give this ship its own.
if (v?.profile || v?.seat) {
  const name = (k) => (k === "@foot" ? "on foot" : `the ${k}`), own = v.profile;
  $("whose").hidden = false;
  $("whose").firstChild.textContent = own ? `Places for ${name(own)}.` : "The usual places.";
  // Taking them away again is on the Overlays page, which asks first.
  $("seat").hidden = !!own;
  $("seat").textContent = `Make places for ${name(v.seat)}`;
  $("seat").addEventListener("click", async () => { await saveNow(); await post("layout", { key: v.seat }); location.reload(); });
}
hotkey = v?.hotkey || "";
items = (v?.items ?? []).map((i) => ({ ...i, wide: i.width, high: i.height, window: i.width }));
for (const it of items) {
  if (!here(it)) it.away = true;
  // The window has a little more room than the overlay.
  else if (form(it.w) !== "fill") { const r = ROOM[it.w]?.[0] ?? 1.05; if (r > 1 && !scaled(it.w)) it.wide = it.width / r; }
}
$("keys").textContent = `Arrows move the picked one, Shift + arrows change its size, Tab picks the next. ${hotkey ? `${hotkey} or ` : ""}Enter: back to the game.`;
draw();
let at = null;
try { at = JSON.parse(localStorage.getItem("scdash.boardPanel")); } catch { /* storage blocked */ }
putPanel(at?.[0] ?? (innerWidth - 290) / 2, at?.[1] ?? (innerHeight - $("panel").offsetHeight) / 2);
window.focus();
