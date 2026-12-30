// Gallery: the player's own screenshots, a small image editor, and the Dashboard background.
// Edits happen in this page; only the result is saved (as a new copy, never over the original).
import { measure, backgroundLook } from "../bgdim.js";
import { ask } from "/dialog.js";
import { fmtLatLon } from "../trip/globe.js";
import { ICONS, icon } from "../trip/pictures.js";
const $ = (id) => document.getElementById(id);

async function api(path, body) {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `Error ${r.status}`);
  return v;
}
const enc = encodeURIComponent;
const fileUrl = (it, kind = "file") => `/api/gallery/${kind}/${it.src}/${enc(it.name)}`;

// ------------------------------------------------------------------ grid

let info = { items: [] };
let filter = "all";

async function load() {
  try {
    info = await api("/api/gallery");
  } catch (e) {
    $("folder-note").textContent = e.message;
    return;
  }
  if (document.activeElement !== $("folder")) $("folder").value = info.folderSet ? info.folder : "";
  $("folder").placeholder = info.folder && !info.folderSet ? `Found: ${info.folder}` : "…\\StarCitizen\\LIVE\\ScreenShots";
  $("folder-note").textContent = info.folder
    ? info.detected?.length > 1 && !info.folderSet ? `Also found: ${info.detected.slice(1).join(", ")}` : ""
    : "Couldn't find the game's ScreenShots folder. Paste its path (for example C:\\Program Files\\Roberts Space Industries\\StarCitizen\\LIVE\\ScreenShots).";
  renderGrid();
  renderBackground();
}

/** Where a picture was taken (your /showlocation around that time), and the way to put it on the map. */
function placeOf(it) {
  const d = document.createElement("div"), shot = enc(`${it.src}/${it.name}`), f = it.fix, km = (v) => (v / 1000).toLocaleString("en-US", { maximumFractionDigits: 1 });
  d.className = "gal-place";
  d.innerHTML = `<b></b><span class="xyz"></span><span class="pic-chips small"></span><a class="btn small"></a>`;
  const [name, at, icons, go] = d.children;
  name.textContent = it.spot?.name ?? ""; name.hidden = !it.spot;
  at.textContent = f ? `${f.body ? `${f.body}: ` : ""}${f.local && !f.body.startsWith("Space") ? fmtLatLon(f.local) : `x ${km(f.pos.x)}  y ${km(f.pos.y)}  z ${km(f.pos.z)} km`}` : it.spot ? "On your map" : "No /showlocation around that time";
  icons.innerHTML = (it.spot?.icons ?? []).filter((k) => ICONS[k]).map((k) => `<span title="${ICONS[k][0]}">${icon(k)}</span>`).join(""); icons.hidden = !icons.innerHTML;
  [go.href, go.textContent] = it.spot ? [`/explore/#show=${it.spot.id}`, "Show on the map"] : f ? [`/explore/#put=${shot}`, "Put on the map"] : [`/explore/#pick=${shot}`, "Pick its place on the map"];
  go.classList.toggle("primary", !it.spot && !!f);
  return d;
}

function renderGrid() {
  const grid = $("grid");
  grid.replaceChildren();
  const items = info.items.filter((it) => filter === "all" || it.src === filter);
  $("count").textContent = `${items.length} image${items.length === 1 ? "" : "s"}`;
  if (!items.length) {
    const p = document.createElement("p");
    p.className = "sub";
    p.textContent = "No images yet. Take a screenshot in the game and press Refresh.";
    grid.appendChild(p);
  }
  for (const it of items) {
    const card = document.createElement("button");
    card.type = "button";
    card.className = "gal-item";
    card.innerHTML = `<img loading="lazy" alt=""><span class="gal-cap"><b></b><small></small></span>`;
    card.querySelector("img").src = fileUrl(it, "thumb");
    card.querySelector("b").textContent = new Date(it.modifiedMs).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
    card.querySelector("small").textContent = it.src === "saved" ? "Edited copy" : `${(it.size / 1048576).toFixed(1)} MB`;
    if (info.background?.src === it.src && info.background?.name === it.name) card.classList.add("is-bg");
    card.addEventListener("click", () => openEditor(it));
    const box = document.createElement("article");
    box.className = "gal-box";
    box.append(card, placeOf(it));
    grid.appendChild(box);
  }
}

$("tabs").addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  filter = b.dataset.src;
  for (const x of $("tabs").children) x.classList.toggle("on", x === b), x.classList.toggle("info", x === b);
  renderGrid();
});
$("refresh").addEventListener("click", load);
$("folder-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  try {
    await api("/api/gallery/folder", { folder: $("folder").value.trim() });
    load();
  } catch (err) {
    $("folder-note").textContent = err.message;
  }
});

// ------------------------------------------------------------------ background

function renderBackground() {
  const bg = info.background;
  const box = $("bg-preview");
  box.replaceChildren();
  if (bg?.name) {
    const img = document.createElement("img");
    img.src = `/api/background?t=${Date.now()}`;
    const show = (bright) => {
      img.style.filter = `blur(${bg.blur / 4}px) brightness(${bright})`;
      $("bg-dim").value = 1 - bright;
    };
    show(1 - bg.dim);
    box.appendChild(img);
    if (bg.autoDim) measure(`/api/background?of=${encodeURIComponent(bg.src + "/" + bg.name)}`).then((peak) => { if (img.isConnected) show(backgroundLook(bg, peak).bright); }).catch(() => {});
  } else {
    const s = document.createElement("span");
    s.className = "sub";
    s.textContent = "None. Open an image and press “Use as Dashboard background”.";
    box.appendChild(s);
  }
  if (!bg?.name) $("bg-dim").value = 0.55;
  $("bg-auto").checked = bg?.autoDim ?? true;
  $("bg-blur").value = bg?.blur ?? 2;
  $("bg-dim").disabled = $("bg-auto").disabled = $("bg-blur").disabled = $("bg-clear").disabled = !bg?.name;
}
let bgTimer = null;
for (const id of ["bg-dim", "bg-blur"]) {
  $(id).addEventListener("input", () => {
    clearTimeout(bgTimer);
    bgTimer = setTimeout(async () => {
      const v = await api("/api/gallery/background", id === "bg-dim" ? { dim: +$("bg-dim").value } : { blur: +$("bg-blur").value }).catch(() => null);
      if (v) { info.background = v.background; renderBackground(); }
    }, 250);
  });
}
$("bg-auto").addEventListener("change", async () => {
  const v = await api("/api/gallery/background", { autoDim: $("bg-auto").checked }).catch(() => null);
  if (v) { info.background = v.background; renderBackground(); }
});
$("bg-clear").addEventListener("click", async () => {
  const v = await api("/api/gallery/background", { clear: true }).catch(() => null);
  if (v) { info.background = null; renderBackground(); renderGrid(); }
});

// ------------------------------------------------------------------ editor

const SLIDERS = [
  { key: "brightness", label: "Brightness", min: 0.3, max: 1.8, step: 0.02, def: 1 },
  { key: "contrast", label: "Contrast", min: 0.3, max: 1.8, step: 0.02, def: 1 },
  { key: "saturate", label: "Colour", min: 0, max: 2.2, step: 0.02, def: 1 },
  { key: "hue", label: "Hue", min: -180, max: 180, step: 1, def: 0 },
  { key: "sepia", label: "Warm tone", min: 0, max: 1, step: 0.02, def: 0 },
  { key: "blur", label: "Soften", min: 0, max: 8, step: 0.25, def: 0 },
];
let cur = null; // the item being edited
let src = null; // its full-size image
let ed = null; // edit state

function freshEdits() {
  return { rot: 0, fh: false, fv: false, crop: null, vignette: false, frame: false, stamp: "", pos: "bl", ...Object.fromEntries(SLIDERS.map((s) => [s.key, s.def])) };
}

function buildSliders() {
  const box = $("sliders");
  const head = document.createElement("span");
  head.className = "ed-label";
  head.textContent = "Adjust";
  box.appendChild(head);
  for (const s of SLIDERS) {
    const l = document.createElement("label");
    l.className = "ed-slider";
    l.innerHTML = `<span></span><input type="range"><output></output>`;
    l.querySelector("span").textContent = s.label;
    const inp = l.querySelector("input");
    Object.assign(inp, { min: s.min, max: s.max, step: s.step, id: `sl-${s.key}` });
    inp.addEventListener("input", () => { ed[s.key] = +inp.value; syncControls(); draw(); });
    inp.addEventListener("dblclick", () => { ed[s.key] = s.def; syncControls(); draw(); });
    box.appendChild(l);
  }
}

function syncControls() {
  for (const s of SLIDERS) {
    $(`sl-${s.key}`).value = ed[s.key];
    $(`sl-${s.key}`).nextElementSibling.textContent = s.key === "hue" ? `${ed.hue}°` : s.key === "blur" ? ed.blur : `${Math.round(ed[s.key] * 100)}%`;
  }
  $("vignette").checked = ed.vignette;
  $("frame").checked = ed.frame;
  $("stamp").value = ed.stamp;
  $("stamp-pos").value = ed.pos;
}

async function openEditor(it) {
  cur = it;
  ed = freshEdits();
  $("ed-title").textContent = it.src === "saved" ? "Edited copy" : "Screenshot";
  $("ed-delete").hidden = it.src !== "saved";
  $("ed-msg").textContent = "Loading…";
  $("editor").hidden = false;
  document.body.classList.add("modal-open");
  src = new Image();
  src.src = fileUrl(it);
  try { await src.decode(); } catch { $("ed-msg").textContent = "Couldn't open this image."; return; }
  $("ed-msg").textContent = `${src.naturalWidth} × ${src.naturalHeight}`;
  syncControls();
  endCrop();
  draw();
}

function closeEditor() {
  $("editor").hidden = true;
  document.body.classList.remove("modal-open");
  src = null;
}
$("ed-close").addEventListener("click", closeEditor);
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !$("editor").hidden) closeEditor(); });

/** The image turned and flipped (no crop), at `scale` of full size. */
function oriented(scale) {
  const w = src.naturalWidth * scale, h = src.naturalHeight * scale;
  const side = ed.rot % 180 !== 0;
  const c = document.createElement("canvas");
  c.width = Math.round(side ? h : w);
  c.height = Math.round(side ? w : h);
  const x = c.getContext("2d");
  x.translate(c.width / 2, c.height / 2);
  x.rotate((ed.rot * Math.PI) / 180);
  x.scale(ed.fh ? -1 : 1, ed.fv ? -1 : 1);
  x.drawImage(src, -w / 2, -h / 2, w, h);
  return c;
}

/** The finished picture. `maxSide` limits the size for the on-screen preview. */
function render(maxSide, showWholeForCrop = false) {
  const full = Math.max(src.naturalWidth, src.naturalHeight);
  const scale = maxSide ? Math.min(1, maxSide / full) : 1;
  const o = oriented(scale);
  const cr = !showWholeForCrop && ed.crop ? { x: ed.crop.x * o.width, y: ed.crop.y * o.height, w: ed.crop.w * o.width, h: ed.crop.h * o.height } : { x: 0, y: 0, w: o.width, h: o.height };
  const out = document.createElement("canvas");
  out.width = Math.max(1, Math.round(cr.w));
  out.height = Math.max(1, Math.round(cr.h));
  const x = out.getContext("2d");
  x.filter = `brightness(${ed.brightness}) contrast(${ed.contrast}) saturate(${ed.saturate}) hue-rotate(${ed.hue}deg) sepia(${ed.sepia}) blur(${(ed.blur * out.width) / 1600}px)`;
  x.drawImage(o, cr.x, cr.y, cr.w, cr.h, 0, 0, out.width, out.height);
  x.filter = "none";
  if (showWholeForCrop) return out;
  const W = out.width, H = out.height, u = Math.max(W, H) / 1000;
  if (ed.vignette) {
    const g = x.createRadialGradient(W / 2, H / 2, Math.min(W, H) * 0.35, W / 2, H / 2, Math.hypot(W, H) / 2);
    g.addColorStop(0, "rgba(0,0,0,0)");
    g.addColorStop(1, "rgba(0,0,0,0.65)");
    x.fillStyle = g;
    x.fillRect(0, 0, W, H);
  }
  if (ed.frame) {
    x.strokeStyle = "rgba(95,227,255,0.9)";
    x.shadowColor = "#5fe3ff";
    x.shadowBlur = 8 * u;
    x.lineWidth = 3 * u;
    const m = 24 * u, L = 70 * u;
    for (const [cx, cy, dx, dy] of [[m, m, 1, 1], [W - m, m, -1, 1], [m, H - m, 1, -1], [W - m, H - m, -1, -1]]) {
      x.beginPath();
      x.moveTo(cx, cy + dy * L);
      x.lineTo(cx, cy);
      x.lineTo(cx + dx * L, cy);
      x.stroke();
    }
    x.shadowBlur = 0;
  }
  if (ed.stamp) {
    const size = Math.round(30 * u);
    x.font = `600 ${size}px "HUD Sans", "Segoe UI", sans-serif`;
    x.textBaseline = "alphabetic";
    const tw = x.measureText(ed.stamp.toUpperCase()).width;
    const pad = 40 * u;
    const pos = {
      bl: [pad, H - pad], br: [W - pad - tw, H - pad], tl: [pad, pad + size], tr: [W - pad - tw, pad + size], c: [(W - tw) / 2, H / 2 + size / 3],
    }[ed.pos];
    x.fillStyle = "rgba(0,0,0,0.45)";
    x.fillRect(pos[0] - 12 * u, pos[1] - size - 6 * u, tw + 24 * u, size + 18 * u);
    x.fillStyle = "#e6fbff";
    x.shadowColor = "#5fe3ff";
    x.shadowBlur = 10 * u;
    x.fillText(ed.stamp.toUpperCase(), pos[0], pos[1]);
    x.shadowBlur = 0;
  }
  return out;
}

let cropping = false;
function draw() {
  if (!src) return;
  const stage = $("stage");
  const pic = render(1600, cropping);
  const c = $("canvas");
  c.width = pic.width;
  c.height = pic.height;
  c.getContext("2d").drawImage(pic, 0, 0);
  const fit = Math.min((stage.clientWidth - 24) / pic.width, (stage.clientHeight - 24) / pic.height, 1.5);
  c.style.width = `${pic.width * fit}px`;
  c.style.height = `${pic.height * fit}px`;
}
window.addEventListener("resize", () => !$("editor").hidden && draw());

$("editor").addEventListener("click", (e) => {
  const b = e.target.closest("[data-do]");
  if (!b) return;
  const d = b.dataset.do;
  if (d === "rotl") ed.rot = (ed.rot + 270) % 360;
  if (d === "rotr") ed.rot = (ed.rot + 90) % 360;
  if (d === "fliph") ed.fh = !ed.fh;
  if (d === "flipv") ed.fv = !ed.fv;
  ed.crop = null; // the crop was chosen on the old orientation
  draw();
});
$("vignette").addEventListener("change", () => { ed.vignette = $("vignette").checked; draw(); });
$("frame").addEventListener("change", () => { ed.frame = $("frame").checked; draw(); });
$("stamp").addEventListener("input", () => { ed.stamp = $("stamp").value; draw(); });
$("stamp-pos").addEventListener("change", () => { ed.pos = $("stamp-pos").value; draw(); });
$("stamp-auto").addEventListener("click", async () => {
  let place = "";
  try { const s = await api("/api/session"); place = s?.places?.[s.places.length - 1] ?? ""; } catch { /* none */ }
  const when = new Date(cur.modifiedMs).toLocaleDateString([], { dateStyle: "medium" });
  ed.stamp = [place, when].filter(Boolean).join(" · ");
  syncControls();
  draw();
});
$("ed-reset").addEventListener("click", () => { ed = freshEdits(); endCrop(); syncControls(); draw(); });

// Crop: drag a box on the whole (uncropped) picture, then Apply.
let sel = null;
$("crop-start").addEventListener("click", () => {
  cropping = true;
  sel = null;
  $("crop-apply").hidden = false;
  $("crop-hint").hidden = false;
  $("crop-box").hidden = true;
  draw();
});
$("crop-clear").addEventListener("click", () => { ed.crop = null; endCrop(); draw(); });
$("crop-apply").addEventListener("click", () => {
  if (sel && sel.w > 0.02 && sel.h > 0.02) ed.crop = sel;
  endCrop();
  draw();
});
function endCrop() {
  cropping = false;
  $("crop-apply").hidden = true;
  $("crop-hint").hidden = true;
  $("crop-box").hidden = true;
}
let dragFrom = null;
$("canvas").addEventListener("pointerdown", (e) => {
  if (!cropping) return;
  const r = $("canvas").getBoundingClientRect();
  dragFrom = { x: (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height, r };
  $("canvas").setPointerCapture(e.pointerId);
});
$("canvas").addEventListener("pointermove", (e) => {
  if (!dragFrom) return;
  const r = dragFrom.r;
  let x2 = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
  let y2 = Math.min(1, Math.max(0, (e.clientY - r.top) / r.height));
  const ratio = +$("crop-ratio").value;
  if (ratio) {
    // Keep the chosen shape (ratio is width/height in pixels).
    const wPx = Math.abs(x2 - dragFrom.x) * r.width;
    const hPx = wPx / ratio;
    y2 = dragFrom.y + Math.sign(y2 - dragFrom.y || 1) * (hPx / r.height);
    y2 = Math.min(1, Math.max(0, y2));
    const hFix = Math.abs(y2 - dragFrom.y) * r.height;
    x2 = dragFrom.x + Math.sign(x2 - dragFrom.x || 1) * ((hFix * ratio) / r.width);
  }
  sel = { x: Math.min(dragFrom.x, x2), y: Math.min(dragFrom.y, y2), w: Math.abs(x2 - dragFrom.x), h: Math.abs(y2 - dragFrom.y) };
  const box = $("crop-box");
  const sr = $("stage").getBoundingClientRect();
  box.hidden = false;
  Object.assign(box.style, { left: `${r.left - sr.left + sel.x * r.width}px`, top: `${r.top - sr.top + sel.y * r.height}px`, width: `${sel.w * r.width}px`, height: `${sel.h * r.height}px` });
});
$("canvas").addEventListener("pointerup", () => { dragFrom = null; });

// Output
function finalDataUrl() {
  const pic = render(0);
  const jpeg = !/\.png$/i.test(cur.name);
  return jpeg ? pic.toDataURL("image/jpeg", 0.92) : pic.toDataURL("image/png");
}
async function saveCopy() {
  $("ed-msg").textContent = "Saving…";
  const v = await api("/api/gallery/save", { name: cur.name, data: finalDataUrl() });
  $("ed-msg").textContent = `Saved as ${v.name}`;
  return v;
}
const edited = () => JSON.stringify(ed) !== JSON.stringify(freshEdits());
$("ed-save").addEventListener("click", async () => {
  try { await saveCopy(); load(); } catch (e) { $("ed-msg").textContent = e.message; }
});
$("ed-download").addEventListener("click", () => {
  const a = document.createElement("a");
  a.href = finalDataUrl();
  a.download = cur.name.replace(/(\.[a-z]+)$/i, edited() ? "-edit$1" : "$1");
  a.click();
});
$("ed-bg").addEventListener("click", async () => {
  try {
    // An edited picture is saved as a copy first; the original is used as it is.
    const target = edited() ? await saveCopy() : cur;
    const v = await api("/api/gallery/background", { src: target.src, name: target.name });
    info.background = v.background;
    $("ed-msg").textContent = "Set as the Dashboard background.";
    load();
  } catch (e) {
    $("ed-msg").textContent = e.message;
  }
});
$("ed-delete").addEventListener("click", async () => {
  if (!(await ask("Delete this edited copy?", { ok: "Delete", danger: true }))) return;
  try { await api("/api/gallery/delete", { name: cur.name }); closeEditor(); load(); } catch (e) { $("ed-msg").textContent = e.message; }
});

buildSliders();
load();
