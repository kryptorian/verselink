// The OBS scene editor: pick modules, place them on a picture of the stream, and OBS shows it as one source
// (/obs/scene, drawn by scene.js). Places and sizes are in pixels of the scene.
import { TAGS, FORM, ROOM } from "./names.js";
import { OVERLAYS, OPTIONS, options } from "./catalog.js";
import { connectTelemetry } from "../common.js";
import { ask, askText } from "../dialog.js";
import { FOOT, askShip, placesName, seatName } from "./seats.js";

const $ = (id) => document.getElementById(id);
const stage = $("stage"), world = $("world");
const MIN = 0.3, MAX = 3, EDGE = 14;
const SIZES = [[1920, 1080, "Full HD"], [2560, 1440, "WQHD"], [3840, 2160, "4K"], [3440, 1440, "Ultrawide"], [2560, 1080, "Ultrawide"], [5120, 1440, "Super ultrawide"], [1280, 720, "HD"], [1080, 1920, "Upright, for Shorts and TikTok"]];
// Where a module goes when it is ticked for the first time: left, middle or right; top, middle or bottom.
const START = { stats: [0, 1], perf: [2, 0], ship: [0, 0], body: [0, 2], trip: [1, 0], copilot: [0, 2], compass: [1, 2], ball: [1, 2], aim: [1, 1], globe: [2, 2], terrain: [0, 2], marks: [2, 1], mapper: [1, 0], radio: [0, 0], hail: [2, 1], roleplay: [0, 1], alerts: [1, 0] };
const clamp = (n, a, b) => Math.max(a, Math.min(Math.max(a, b), n));
const round = (n) => Math.round(n * 1000) / 1000;
const form = (w) => FORM[w] ?? 900, scaled = (w) => typeof form(w) === "number";

let obs = null, scene = null, picked = null, theme = null, k = 1, panel = null;
let undo = [];
const boxes = new Map(); // w -> { el, frame, natural }
// Whose places are on the picture: "" the usual ones, a ship, or on foot.
let whose = "";
const lay = () => scene.ships.find((s) => s.ship === whose) ?? scene;
const shown = () => lay().items.filter((i) => !i.off);
const item = (w) => lay().items.find((i) => i.w === w);

// ---- sizes. An item keeps the size of its window (width, height), which has a little more room than the example needs.

const roomOf = (w) => (form(w) === "fill" ? [1, 1] : ROOM[w] ?? [1.05, 1.05]);
const naturalOf = (w) => boxes.get(w)?.natural;
function sizeOf(it) {
  const n = naturalOf(it.w), [rw, rh] = roomOf(it.w);
  if (scaled(it.w)) return n ? [n[0] * it.scale, n[1] * it.scale] : [it.width / rw, it.height / rh];
  return [it.width / rw, form(it.w) === "width" && n ? n[1] : it.height / rh];
}
function setSize(it, w, h) {
  const n = naturalOf(it.w), [rw, rh] = roomOf(it.w);
  if (scaled(it.w)) { if (n) setScale(it, w / n[0]); return; }
  it.width = Math.round(clamp(w, 140, scene.width) * rw);
  if (form(it.w) === "fill") it.height = Math.round(clamp(h, 90, scene.height) * rh);
}
function setScale(it, s) {
  const n = naturalOf(it.w), [rw, rh] = roomOf(it.w);
  it.scale = round(clamp(s, MIN, n ? Math.min(MAX, scene.width / n[0], scene.height / n[1]) : MAX));
  if (n) [it.width, it.height] = [Math.ceil(n[0] * it.scale * rw), Math.ceil(n[1] * it.scale * rh)];
}
const windowOf = (it) => { const [rw, rh] = roomOf(it.w); return [it.width / rw, it.height / rh]; };
function keepIn(it, [w, h] = sizeOf(it)) { it.x = Math.round(clamp(it.x, 0, scene.width - w)); it.y = Math.round(clamp(it.y, 0, scene.height - h)); }
function putAt(it, [col, row], [w, h] = sizeOf(it)) {
  it.x = [EDGE, (scene.width - w) / 2, scene.width - w - EDGE][col];
  it.y = [EDGE, (scene.height - h) / 2, scene.height - h - EDGE][row];
  keepIn(it, [w, h]);
}
function placeOf(it, [w, h] = sizeOf(it)) {
  const near = (a, b) => Math.abs(a - b) <= 2;
  const col = [EDGE, (scene.width - w) / 2, scene.width - w - EDGE].findIndex((x) => near(it.x, x)), row = [EDGE, (scene.height - h) / 2, scene.height - h - EDGE].findIndex((y) => near(it.y, y));
  return col < 0 || row < 0 ? -1 : row * 3 + col;
}

// ---- saving: at most one request on its way, always with the newest

let busy = false, again = false;
async function post(action, body) {
  const r = await fetch("/api/obs/" + action, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).catch(() => null);
  const v = await r?.json().catch(() => null);
  $("saved").textContent = r?.ok ? "Changes show in OBS right away. Nothing to paste again." : `Not saved: ${v?.error || "VerseLink doesn't answer."}`;
  $("saved").style.color = r?.ok ? "" : "var(--red)";
  return r?.ok ? v : null;
}
async function save() {
  if (busy) { again = true; return; }
  busy = true;
  do { again = false; await post("scene", scene); await new Promise((r) => setTimeout(r, 100)); } while (again);
  busy = false;
}
const snapshot = () => JSON.stringify(scene);
function remember(was) {
  if (was === snapshot() || was === undo.at(-1)) return;
  undo.push(was);
  if (undo.length > 50) undo.shift();
}
/** One change by the player: can be undone, is saved. */
function change(f) { const was = snapshot(); f(); remember(was); draw(); save(); }
$("undo").addEventListener("click", () => {
  if (!undo.length) return;
  scene = JSON.parse(undo.pop());
  if (lay() === scene && whose) show("");
  if (!item(picked) || item(picked).off) picked = null;
  panel = null; own = false; drawBar(); draw(); save();
});

// ---- drawing

function exampleOf(it) {
  const p = new URLSearchParams(it.query);
  for (const [key, v] of Object.entries({ w: it.w, preview: 1, relay: 1, board: 1 })) p.set(key, v);
  if (!p.get("fx")) p.set("fx", "light");
  if (it.w === "globe") p.set("sample", 1);
  return `/overlay/view.html?${p}`;
}
function makeBox(it) {
  const el = document.createElement("div"), frame = document.createElement("iframe"), name = document.createElement("b"), corner = document.createElement("i");
  const [title, colour] = TAGS[it.w];
  el.className = "box"; el.dataset.w = it.w; el.style.setProperty("--tag", colour); name.textContent = title;
  frame.tabIndex = -1; frame.title = title;
  el.append(frame, name, corner); world.append(el);
  el.addEventListener("pointerdown", (e) => grab(e, it.w, e.target === corner));
  el.addEventListener("wheel", (e) => { e.preventDefault(); pick(it.w); resizeBy(it.w, e.deltaY < 0 ? 1 : -1); }, { passive: false });
  const b = { el, frame, natural: null, query: null };
  boxes.set(it.w, b);
  return b;
}
function fit() {
  // A tall scene must not push everything else off the page.
  stage.style.maxWidth = `${Math.round((innerHeight * 0.78 * scene.width) / scene.height)}px`;
  stage.style.margin = "0 auto";
  stage.style.aspectRatio = `${scene.width} / ${scene.height}`;
  k = stage.clientWidth / scene.width || 1;
  Object.assign(world.style, { width: `${scene.width}px`, height: `${scene.height}px`, transform: `scale(${k})` });
  world.style.setProperty("--k", k);
}
function draw() {
  fit();
  for (const [w, b] of boxes) if (!item(w) || item(w).off) { b.el.remove(); boxes.delete(w); }
  const area = (it) => { const [w, h] = sizeOf(it); return w * h; }, order = shown().sort((a, b) => area(b) - area(a)); // small ones on top, so each can be reached
  for (const it of shown()) {
    const b = boxes.get(it.w) ?? makeBox(it);
    if (b.query !== it.query) { b.query = it.query; b.fresh = true; const src = exampleOf(it); if (b.frame.getAttribute("src")) b.frame.contentWindow.location.replace(src); else b.frame.src = src; }
    const [w, h] = sizeOf(it);
    Object.assign(b.el.style, { left: `${it.x}px`, top: `${it.y}px`, width: `${w}px`, height: `${h}px`, zIndex: order.indexOf(it) + 1 });
    b.frame.style.opacity = String(1 - (it.clear || 0) / 100);
    b.el.classList.toggle("on", it.w === picked);
    b.el.classList.toggle("low", it.y * k < 18);
    b.el.classList.toggle("left", it.x * k > stage.clientWidth - 190);
    if (scaled(it.w)) b.frame.contentWindow?.postMessage({ scdash: "scale", data: it.scale }, location.origin);
  }
  $("empty").hidden = shown().length > 0;
  $("undo").disabled = !undo.length;
  drawList(); drawOne();
}
const measure = (it) => { const [w, h] = sizeOf(it); return scaled(it.w) ? `${Math.round(it.scale * 100)} %` : `${Math.round(w)} × ${Math.round(h)}`; };
for (const o of OVERLAYS) {
  const li = document.createElement("li"), box = document.createElement("input"), b = document.createElement("button");
  li.dataset.w = o.w; li.style.setProperty("--tag", TAGS[o.w][1]);
  box.type = "checkbox"; box.setAttribute("aria-label", `Show ${TAGS[o.w][0]}`);
  b.type = "button"; b.append(document.createElement("span"), document.createElement("small")); b.children[0].textContent = TAGS[o.w][0]; b.title = o.desc;
  box.addEventListener("change", () => turn(o.w, box.checked));
  b.addEventListener("click", () => { if (item(o.w) && !item(o.w).off) pick(o.w); else turn(o.w, true); });
  li.append(box, b); $("list").append(li);
}
function drawList() {
  for (const li of $("list").children) {
    const it = item(li.dataset.w), on = !!it && !it.off;
    li.children[0].checked = on; li.classList.toggle("shown", on); li.classList.toggle("on", on && it.w === picked);
    li.querySelector("small").textContent = on ? measure(it) : "";
  }
}
function turn(w, on) {
  change(() => {
    const it = item(w);
    if (!on) { if (it) it.off = true; if (picked === w) picked = null; return; }
    if (it) delete it.off;
    else {
      const o = OVERLAYS.find((x) => x.w === w), s = scene.height > scene.width ? scene.width / 1080 : scene.height / 1080, [wide, high] = o.size.map((n) => Math.round(n * s));
      const made = { w, query: obs.items[w] ?? `w=${w}`, x: 0, y: 0, width: Math.min(wide, scene.width), height: Math.min(high, scene.height), ...(scaled(w) ? { scale: round(clamp(s, MIN, MAX)) } : {}) };
      lay().items.push(made);
      putAt(made, START[w]);
      // Its real size comes with the example; then it goes to its corner once more.
      made.start = START[w];
    }
    picked = w;
  });
}
function pick(w) { if (picked !== w) { picked = w; draw(); } }

for (let n = 0; n < 9; n++) {
  const b = document.createElement("button"), name = `${["Top", "Middle", "Bottom"][Math.floor(n / 3)]} ${["left", "centre", "right"][n % 3]}`;
  b.type = "button"; b.title = name; b.setAttribute("aria-label", name);
  b.addEventListener("click", () => change(() => putAt(item(picked), [n % 3, Math.floor(n / 3)])));
  $("pads").append(b);
}
function drawOne() {
  const it = item(picked), on = !!it && !it.off;
  $("one").hidden = !on; $("none").hidden = on;
  if (!on) { panel = null; return; }
  const [w, h] = sizeOf(it), put = (id, v) => { if (document.activeElement !== $(id)) $(id).value = Math.round(v); };
  $("one").style.setProperty("--tag", TAGS[it.w][1]); $("title").textContent = TAGS[it.w][0];
  put("x", it.x); put("y", it.y); put("w", w); put("h", h); put("scale", (it.scale || 1) * 100); put("clear", it.clear || 0);
  $("row-scale").hidden = !scaled(it.w); $("row-size").hidden = scaled(it.w); $("lab-h").hidden = form(it.w) !== "fill";
  const at = placeOf(it);
  [...$("pads").children].forEach((b, n) => b.classList.toggle("on", n === at));
  if (panel?.w !== it.w) {
    $("options").innerHTML = OPTIONS;
    panel = { w: it.w, ...options(OVERLAYS.find((o) => o.w === it.w), $("options")) };
    panel.set(it.query);
  }
}
$("options").addEventListener("change", () => { const it = item(picked); if (it) change(() => { it.query = panel.query(); }); });
const number = (id, f) => $(id).addEventListener("change", () => { const n = Number($(id).value); if (item(picked) && $(id).value !== "" && Number.isFinite(n)) change(() => { const it = item(picked); f(it, n); keepIn(it); }); $(id).blur(); drawOne(); });
number("x", (it, n) => { it.x = n; });
number("y", (it, n) => { it.y = n; });
number("w", (it, n) => setSize(it, n, sizeOf(it)[1]));
number("h", (it, n) => setSize(it, sizeOf(it)[0], n));
number("scale", (it, n) => setScale(it, n / 100));
number("clear", (it, n) => { it.clear = clamp(Math.round(n), 0, 90); });
$("hide").addEventListener("click", () => turn(picked, false));

// ---- moving and sizing with the mouse

let turning = 0, before = null;
function resizeBy(w, way) {
  const it = item(w);
  before ??= snapshot(); // one turn of the wheel is one step back for Undo
  const [x, y] = sizeOf(it);
  if (scaled(w)) setScale(it, Math.round((it.scale + 0.05 * way) * 20) / 20); else setSize(it, x * (1 + 0.05 * way), y * (1 + 0.05 * way));
  keepIn(it); draw(); save();
  clearTimeout(turning);
  turning = setTimeout(() => { remember(before); before = null; $("undo").disabled = !undo.length; }, 350);
}
/** The nearest edge or middle to snap to: [how far to move, the line]. */
function snap(ends, lines, near) {
  let best = [0, null];
  for (const e of ends) for (const l of lines) if (Math.abs(l - e) < near && (best[1] == null || Math.abs(l - e) < Math.abs(best[0]))) best = [l - e, l];
  return best;
}
function guide(id, side, at) { const g = $(id); g.hidden = at == null; if (at != null) g.style[side] = `${at}px`; }
function grab(e, w, corner) {
  if (e.button !== 0) return;
  e.preventDefault(); document.activeElement?.blur?.();
  pick(w);
  const it = item(w), el = boxes.get(w).el, was = snapshot(), from = { x: it.x, y: it.y, size: sizeOf(it) };
  // Screen pixels to scene pixels, also with the page's own zoom (Text size).
  const px = scene.width / world.getBoundingClientRect().width;
  const others = shown().filter((o) => o !== it).map((o) => [o.x, o.y, ...sizeOf(o)]);
  const across = [0, EDGE, scene.width / 2, scene.width - EDGE, scene.width, ...others.flatMap(([x, , ow]) => [x, x + ow])], down = [0, EDGE, scene.height / 2, scene.height - EDGE, scene.height, ...others.flatMap(([, y, , oh]) => [y, y + oh])];
  el.setPointerCapture(e.pointerId);
  const move = (m) => {
    const dx = (m.clientX - e.clientX) * px, dy = (m.clientY - e.clientY) * px, [sw, sh] = from.size;
    if (!dx && !dy) return;
    if (corner) setSize(it, scaled(w) ? sw * Math.max((sw + dx) / sw, (sh + dy) / sh) : sw + dx, sh + dy);
    else {
      let x = from.x + dx, y = from.y + dy, gx = null, gy = null;
      if (!m.altKey) {
        const [mx, lx] = snap([x, x + sw / 2, x + sw], across, 8 * px), [my, ly] = snap([y, y + sh / 2, y + sh], down, 8 * px);
        x += mx; y += my; gx = lx; gy = ly;
      }
      it.x = x; it.y = y; guide("gx", "left", gx); guide("gy", "top", gy);
    }
    delete it.start;
    keepIn(it); draw(); save();
  };
  el.addEventListener("pointermove", move);
  el.addEventListener("lostpointercapture", () => { el.removeEventListener("pointermove", move); guide("gx"); guide("gy"); remember(was); draw(); save(); }, { once: true });
}
stage.addEventListener("pointerdown", (e) => { if (!e.target.closest(".box") && picked) { picked = null; draw(); } });
addEventListener("keydown", (e) => {
  if (e.target.closest?.("input, select, textarea, dialog")) return;
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") { e.preventDefault(); $("undo").click(); return; }
  const to = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key], it = item(picked);
  if (!to || !it || it.off) return;
  e.preventDefault();
  if (e.shiftKey) { resizeBy(picked, to[0] - to[1]); return; }
  const step = e.ctrlKey ? 1 : 10;
  change(() => { it.x += to[0] * step; it.y += to[1] * step; keepIn(it); });
});
new ResizeObserver(() => { if (scene && Math.abs(stage.clientWidth / scene.width - k) > 1e-4) draw(); }).observe(stage);
addEventListener("resize", () => { if (scene) draw(); });

// ---- the scenes

const linkOf = (s) => `http://127.0.0.1:${obs.port}/obs/scene${s.id === 1 ? "" : `/${s.id}`}`;
function drawBar() {
  $("link").value = linkOf(scene);
  drawPlaces();
  $("how").textContent = `In OBS: Sources › + › Browser, paste the link once, width ${scene.width}, height ${scene.height}, and leave "Shutdown source when not visible" off. If you start OBS before VerseLink, press Refresh on the source.`;
  $("taken").hidden = obs.open;
  $("taken").textContent = `Port ${obs.port} is taken by another program or by Windows right now, so the link can't work yet. It works again by itself once it is free, or pick another port under “OBS: single overlays”.`;
  $("scenes").replaceChildren(...obs.scenes.map((s) => new Option(s.name, s.id)), new Option("New scene…", "new"));
  $("scenes").value = scene.id;
  $("remove").disabled = scene.id === 1; $("remove").title = scene.id === 1 ? "The first scene stays, so its link always works" : "";
  const known = SIZES.findIndex(([w, h]) => w === scene.width && h === scene.height);
  $("res").replaceChildren(...SIZES.map(([w, h, name], n) => new Option(`${w} × ${h} (${name})`, n)), new Option("Own size", "own"));
  $("res").value = known < 0 || own ? "own" : known;
  $("own").hidden = known >= 0 && !own; $("own-w").value = scene.width; $("own-h").value = scene.height;
}
let own = false;
function open(id) {
  scene = structuredClone(obs.scenes.find((s) => s.id === id) ?? obs.scenes[0]);
  own = false; undo = [];
  try { localStorage.setItem("scdash.obsScene", scene.id); } catch { /* storage blocked */ }
  show(scene.shown); drawBar(); draw();
}
/** Puts somebody else's places on the picture. */
function show(key) {
  whose = scene.ships.some((s) => s.ship === key) ? key : "";
  picked = null; panel = null;
  for (const b of boxes.values()) b.el.remove();
  boxes.clear();
  loadPicture();
}

// ---- places for each ship

function drawPlaces() {
  const shownNow = obs.scenes.find((s) => s.id === scene.id)?.shown ?? "", names = [FOOT, ...scene.ships.map((s) => s.ship).filter((n) => n !== FOOT).sort()].filter((n) => scene.ships.some((s) => s.ship === n));
  const option = (key) => new Option(placesName(key) + (key === shownNow ? " (in OBS now)" : ""), key);
  $("places").replaceChildren(option(""), ...names.map(option), ...(names.includes(FOOT) ? [] : [new Option("New: on foot", "+foot")]), new Option("New: a ship…", "+ship"));
  $("places").value = whose;
  const seat = obs.seat, has = seat && shownNow !== "";
  $("seat").textContent = seat ? `You're ${seat === FOOT ? "on foot" : `in the ${seat}`}. OBS shows ${shownNow === "" ? "the usual places" : shownNow === FOOT ? "your places for on foot" : "its own places"}.` : "When you enter a ship that has its own places, the modules move there by themselves.";
  $("mine").hidden = !seat || has;
  $("mine").textContent = seat === FOOT ? "Make places for on foot" : `Make places for the ${seat}`;
  $("drop").hidden = whose === "";
  $("drop").textContent = `Delete these places`;
}
/** A new layout starts as a copy of what is on the picture. */
function addPlaces(key) {
  if (!scene.ships.some((s) => s.ship === key)) {
    if (scene.ships.length >= 80) { say("80 ships are the most. Delete one first."); return; }
    const items = structuredClone(lay().items);
    change(() => { scene.ships.push({ ship: key, items }); });
  }
  show(key); drawPlaces(); draw();
}
$("places").addEventListener("change", async () => {
  const v = $("places").value;
  if (v === "+foot") addPlaces(FOOT);
  else if (v === "+ship") { const name = await askShip(obs.seat); if (name) addPlaces(name); else drawPlaces(); }
  else { show(v); drawPlaces(); draw(); }
});
$("mine").addEventListener("click", () => addPlaces(obs.seat));
$("drop").addEventListener("click", async () => {
  const key = whose;
  if (!(await ask(`Delete the places for ${seatName(key)}? OBS shows the usual places there again.`, { ok: "Delete", danger: true }))) return;
  change(() => { scene.ships = scene.ships.filter((s) => s.ship !== key); show(""); });
  drawPlaces();
});

// ---- the cockpit behind the modules

const say = (text, bad = true) => { $("saved").textContent = text; $("saved").style.color = bad ? "var(--red)" : ""; };
const pictureUrl = () => `/api/cockpit?ship=${encodeURIComponent(whose)}`;
let pictureTurn = 0;
function loadPicture() {
  const img = $("cockpit"), turn = ++pictureTurn, next = new Image();
  const put = (ok) => { if (turn !== pictureTurn) return; stage.classList.toggle("photo", ok); $("pic-off").hidden = $("pic-fit").hidden = !ok; if (ok) img.src = next.src; else img.removeAttribute("src"); };
  next.onload = () => put(true); next.onerror = () => put(false);
  next.src = `${pictureUrl()}&t=${Date.now()}`;
}
async function setPicture(blob, from) {
  const turn = pictureUrl(), bmp = await createImageBitmap(blob).catch(() => null);
  if (!bmp) { say("That file isn't a picture VerseLink can read."); return; }
  const k = Math.min(1, 2560 / bmp.width, 2560 / bmp.height), c = document.createElement("canvas");
  c.width = Math.round(bmp.width * k); c.height = Math.round(bmp.height * k);
  c.getContext("2d").drawImage(bmp, 0, 0, c.width, c.height);
  const r = await fetch(turn, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ data: c.toDataURL("image/jpeg", 0.86) }) }).catch(() => null);
  if (!r?.ok) { say((await r?.json().catch(() => null))?.error || "The picture couldn't be saved."); return; }
  loadPicture(); say(`${from} is behind ${whose ? `the places for ${seatName(whose)}` : "the usual places"} now. Only you see it, not your stream.`, false);
}
$("shot").addEventListener("click", async () => {
  const v = await fetch("/api/gallery").then((r) => r.json()).catch(() => null), newest = v?.items?.find((i) => i.src === "shots");
  if (!newest) { say("No game screenshot found. Take one in the cockpit with the game's own screenshot key (PrtScn), or choose a picture."); return; }
  const blob = await fetch(`/api/gallery/file/shots/${encodeURIComponent(newest.name)}`).then((r) => (r.ok ? r.blob() : null)).catch(() => null);
  if (blob) await setPicture(blob, `Your screenshot from ${new Date(newest.modified_ms).toLocaleString([], { dateStyle: "short", timeStyle: "short" })}`); else say("The newest screenshot couldn't be opened.");
});
$("pic").addEventListener("click", () => $("file").click());
$("file").addEventListener("change", () => { const f = $("file").files[0]; $("file").value = ""; if (f) setPicture(f, `“${f.name}”`); });
addEventListener("paste", (e) => { const f = [...(e.clipboardData?.files ?? [])].find((x) => x.type.startsWith("image/")); if (f) { e.preventDefault(); setPicture(f, "The picture you pasted"); } });
$("pic-off").addEventListener("click", async () => { await fetch(pictureUrl(), { method: "POST", headers: { "content-type": "application/json" }, body: '{"remove":true}' }).catch(() => {}); loadPicture(); });
function fitPicture() { const fill = stage.classList.contains("fill"); $("pic-fit").textContent = fill ? "Show the whole picture" : "Fill the scene"; }
$("pic-fit").addEventListener("click", () => { stage.classList.toggle("fill"); fitPicture(); try { localStorage.setItem("scdash.cockpitFill", stage.classList.contains("fill") ? "1" : ""); } catch { /* storage blocked */ } });
try { stage.classList.toggle("fill", localStorage.getItem("scdash.cockpitFill") === "1"); } catch { /* storage blocked */ }
fitPicture();

/** Another resolution: everything keeps its corner and its size on the picture. */
function resize(width, height) {
  change(() => {
    // Modules grow with the short side: as big on an ultrawide as on a normal screen of that height.
    const s = Math.min(width, height) / Math.min(scene.width, scene.height), now = whose, old = [];
    const all = ["", ...scene.ships.map((x) => x.ship)];
    // Real sizes are known only for the places on the picture; the others go by their windows.
    for (const key of all) { whose = key; for (const it of lay().items) { const [w, h] = key === now ? sizeOf(it) : windowOf(it); old.push([placeOf(it, [w, h]), it.x / Math.max(1, scene.width - w), it.y / Math.max(1, scene.height - h)]); } }
    scene.width = width; scene.height = height;
    for (const key of all) {
      whose = key;
      for (const it of lay().items) {
        if (key === now && scaled(it.w) && naturalOf(it.w)) setScale(it, it.scale * s);
        else {
          const k = scaled(it.w) ? clamp((it.scale || 1) * s, MIN, MAX) / (it.scale || 1) : s;
          if (scaled(it.w)) it.scale = round((it.scale || 1) * k);
          it.width = Math.round(it.width * k); it.height = Math.round(it.height * k);
        }
        const size = key === now ? sizeOf(it) : windowOf(it), [at, x, y] = old.shift();
        if (at >= 0) putAt(it, [at % 3, Math.floor(at / 3)], size); else { it.x = x * (width - size[0]); it.y = y * (height - size[1]); keepIn(it, size); }
      }
    }
    whose = now;
  });
  drawBar();
}
$("res").addEventListener("change", () => { const v = $("res").value; own = v === "own"; if (own) drawBar(); else resize(SIZES[v][0], SIZES[v][1]); });
for (const id of ["own-w", "own-h"]) $(id).addEventListener("change", () => resize(Math.round(clamp(Number($("own-w").value) || 1920, 320, 7680)), Math.round(clamp(Number($("own-h").value) || 1080, 240, 4320))));
$("scenes").addEventListener("change", async () => {
  if ($("scenes").value !== "new") { open(Number($("scenes").value)); return; }
  const name = (await askText("Name of the new scene", `Scene ${obs.scenes.length + 1}`))?.trim();
  const v = name && (await post("scene-new", { name, like: scene.id }));
  if (v) { obs = v; open(Math.max(...v.scenes.map((s) => s.id))); } else drawBar();
});
$("rename").addEventListener("click", async () => { const name = (await askText("Name of this scene", scene.name))?.trim(); if (name) { scene.name = name; const v = await post("scene", scene); if (v) obs = v; drawBar(); } });
$("remove").addEventListener("click", async () => { if (await ask(`Delete “${scene.name}”? Its link in OBS stays empty from then on.`, { ok: "Delete", danger: true })) { const v = await post("scene-remove", { id: scene.id }); if (v) { obs = v; open(1); } } });
$("copy").addEventListener("click", async () => { $("link").select(); try { await navigator.clipboard.writeText($("link").value); } catch { document.execCommand("copy"); } $("copy").textContent = "Copied"; setTimeout(() => { $("copy").textContent = "Copy"; }, 1500); });
// From over the game to the scene: as large a part of it as before, and what stands at an edge or in the middle still does.
// The other way the app does it, for the screen there is when the overlays show (server/layouts.rs).
function toScene(i) {
  const [ox, oy, ow, oh] = i.on ?? [0, 0, screen.width, screen.height], s = Math.min(scene.width / ow, scene.height / oh);
  const put = (p, w, from, to) => { const k = from - w > 1 ? p / (from - w) : 0.5; return Math.round(clamp(k < 0 ? p * s : k > 1 ? to - (from - p) * s : k * (to - w * s), 0, to - 40)); };
  return { w: i.w, query: i.query, x: put(i.x - ox, i.width, ow, scene.width), y: put(i.y - oy, i.height, oh, scene.height), width: Math.round(i.width * s), height: Math.round(i.height * s), ...(scaled(i.w) ? { scale: round(clamp((i.scale || 1) * s, MIN, MAX)) } : {}) };
}
$("same").addEventListener("click", async () => {
  const v = await fetch("/api/ingame").then((r) => r.json()).catch(() => null);
  const from = v?.profile === whose ? v.items : v?.layouts?.[whose] ?? v?.layouts?.[""] ?? v?.items;
  if (!from?.length) { say("No overlay is over the game yet, so there is nothing to copy."); return; }
  change(() => {
    lay().items = from.filter((i) => TAGS[i.w]).map(toScene);
    picked = null;
  });
});
$("to-game").addEventListener("click", async () => {
  const v = await fetch("/api/ingame").then((r) => r.json()).catch(() => null), had = v?.profile === whose ? v.items : v?.layouts?.[whose], who = whose ? `for ${seatName(whose)}` : "for everywhere else";
  if (had?.length && !(await ask(`Replace the overlays over the game ${who}? They get these modules, places and sizes.`, { ok: "Replace" }))) return;
  // The window as big as what stands in it here.
  for (const i of shown()) if (scaled(i.w) && naturalOf(i.w)) setScale(i, i.scale);
  const items = shown().map((i) => ({ w: i.w, query: i.query, x: i.x, y: i.y, width: i.width, height: i.height, ...(scaled(i.w) ? { scale: i.scale } : {}) }));
  const r = await fetch("/api/ingame/layout", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ key: whose, items, on: [0, 0, scene.width, scene.height], screen: [0, 0, screen.width, screen.height] }) }).catch(() => null);
  if (r?.ok) say(whose ? `Saved over the game for ${seatName(whose)}. ${whose === FOOT ? "They show when you walk." : "They show when you enter it."}` : "Saved as the usual places over the game.", false); else say((await r?.json().catch(() => null))?.error || "VerseLink doesn't answer.");
});

// ---- the examples: they say how big they are, and get their data from here

const toFrames = (kind, data) => { for (const b of boxes.values()) b.frame.contentWindow?.postMessage({ scdash: kind, data }, location.origin); };
addEventListener("message", (e) => {
  if (e.origin !== location.origin || !e.data?.natural) return;
  for (const [w, b] of boxes) if (b.frame.contentWindow === e.source) {
    if (b.ready !== b.query) { b.ready = b.query; if (theme) e.source.postMessage({ scdash: "overlaytheme", data: theme }, location.origin); }
    const [nw, nh] = e.data.natural, was = b.fresh ? null : b.natural, it = item(w);
    b.fresh = false;
    // It never gets smaller by itself: numbers come and go.
    const now = was ? [Math.max(was[0], nw), Math.max(was[1], nh)] : [nw, nh];
    if (form(w) === "width") now[1] = nh;
    if (b.natural && b.natural[0] === now[0] && b.natural[1] === now[1]) { if (b.natural && !it.start) return; }
    // What stands at an edge or in the middle stays there.
    const at = it.start ? START[w] : placeOf(it) >= 0 ? [placeOf(it) % 3, Math.floor(placeOf(it) / 3)] : null;
    b.natural = now;
    const saved = JSON.stringify(it);
    if (scaled(w)) setScale(it, it.scale); else if (form(w) === "width") it.height = Math.ceil(nh * roomOf(w)[1]);
    if (at) putAt(it, at); else keepIn(it);
    delete it.start;
    draw();
    if (JSON.stringify(it) !== saved) save();
    return;
  }
});
const es = connectTelemetry({ onFrame: (f) => toFrames("frame", f) });
es.addEventListener("overlaytheme", (e) => { theme = JSON.parse(e.data); toFrames("overlaytheme", theme); });
es.addEventListener("obs", (e) => { const v = JSON.parse(e.data); if (!obs) return; const moved = v.port !== obs.port || v.open !== obs.open, seat = JSON.stringify([obs.seat, obs.scenes.map((s) => s.shown)]) !== JSON.stringify([v.seat, v.scenes.map((s) => s.shown)]); obs = v; if (moved) drawBar(); else if (seat) drawPlaces(); });

const [v, t, win] = await Promise.all(["/api/obs", "/api/overlay-theme", "/api/window"].map((u) => fetch(u).then((r) => r.json()).catch(() => null)));
theme = t; obs = v;
for (const el of document.querySelectorAll(".game-only")) el.hidden = !win?.desktop;
$("same").hidden = $("to-game").hidden = !win?.desktop;
let last = 1;
try { last = Number(localStorage.getItem("scdash.obsScene")) || 1; } catch { /* storage blocked */ }
if (obs) open(last);
