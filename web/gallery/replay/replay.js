// Plays one black box recording: the player's own game footage with the readings on top, and a
// timeline to drag. Without a video only the readings show. Everything comes from files on this PC.
import { KINDS, RECORDERS } from "/blackbox.js";
import { ask } from "/dialog.js";
import { record } from "./save.js";

const $ = (id) => document.getElementById(id);
const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const LIGHTS = ["Power", "Weapons", "Thrusters", "Shields", "Cooling", "Quantum", "Radar", "Proximity", "Hit", "Missile"];
const light = (w, i) => ((w ?? 0) >> (i * 2)) & 3;
const id = new URLSearchParams(location.search).get("id") ?? "example";
const calm = localStorage.getItem("scdash.motion") === "off";
const ICONS = {
  play: '<path class="f" d="M7 4.5v15l12.5-7.5z"/>', pause: '<path class="f" d="M6.5 5h4v14h-4zM13.5 5h4v14h-4z"/>',
  back: '<path d="M11 6l-6 6 6 6M19 6l-6 6 6 6"/>', fwd: '<path d="M13 6l6 6-6 6M5 6l6 6-6 6"/>',
  vol: '<path class="f" d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"/><path d="M15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11"/>', mute: '<path class="f" d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"/><path d="M16 9.5l5 5M21 9.5l-5 5"/>',
  gauge: '<path d="M4.5 17a8.5 8.5 0 1 1 15 0M12 14l4-5"/>', graph: '<path d="M4 4v16h16M7.5 15l3.5-5 3 3 5-7"/>', list: '<path d="M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01"/>',
  full: '<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>', small: '<path d="M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5"/>',
  cut: '<path d="M8 8l11 9M8 16l11-9"/><circle cx="6" cy="6.5" r="2.5"/><circle cx="6" cy="17.5" r="2.5"/>',
  x: '<path d="M6 6l12 12M18 6L6 18"/>', bin: '<path d="M5 7h14M10 7V4.5h4V7M7 7l1 12.5h8L17 7M10.5 10.5v6M13.5 10.5v6"/>', pin: '<path d="M7 4h10v16l-5-4-5 4z"/>',
};
const icon = (el, name) => { const g = el.matches("svg") ? el : el.querySelector("svg"); if (g.dataset.on === name) return; g.dataset.on = name; g.setAttribute("viewBox", "0 0 24 24"); g.setAttribute("aria-hidden", "true"); g.innerHTML = ICONS[name]; };
for (const g of document.querySelectorAll("svg[data-i]")) icon(g, g.dataset.i);
const store = (k, v) => localStorage.setItem(`scdash.${k}`, JSON.stringify(v));
const stored = (k, or) => { try { return JSON.parse(localStorage.getItem(`scdash.${k}`)) ?? or; } catch { return or; } };
const api = async (path, body) => {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `Error ${r.status}`);
  return v;
};
const clock = (ms) => { const s = Math.abs(ms) / 1000; return `${ms < -50 ? "−" : ms > 50 ? "+" : ""}${Math.floor(s / 60)}:${(s % 60).toFixed(1).padStart(4, "0")}`; };
const fast = (v) => (v >= 10000 ? [Math.round(v / 1000).toLocaleString(), "km/s"] : [Math.round(v).toLocaleString(), "m/s"]); // quantum
const dist = (m) => (m >= 10000 ? [`${(m / 1000).toFixed(m >= 1e5 ? 0 : 1)}`, "km"] : [Math.round(m).toLocaleString(), "m"]);

let box, S, T0, T1;
let t = 0, playing = false, last = 0;
let rate = Number(localStorage.getItem("scdash.replayRate")) || 1;

const close = () => (window.top !== window.self ? parent.postMessage("bb-close", location.origin) : location.assign("/gallery/"));
$("close").addEventListener("click", close);

// ---------------------------------------------------------------- reading the recording

/** The sample just before `at`. */
function index(at) {
  let a = 0, b = S.length - 1;
  while (a < b) { const m = (a + b + 1) >> 1; if (S[m].t <= at) a = m; else b = m - 1; }
  return a;
}
/** A value between two samples, for smooth movement. Gaps and ship changes don't blend. */
function value(key, i, at) {
  const a = S[i], b = S[i + 1], x = a[key], y = b?.[key];
  if (x == null) return null;
  if (y == null || b.ship !== a.ship || b.t - a.t > 1500) return x;
  let d = y - x;
  if (key === "hdg") d = ((d + 540) % 360) - 180;
  return x + d * clamp((at - a.t) / (b.t - a.t));
}

// ---------------------------------------------------------------- the stats on the picture

// Reading, name, how it's written, how full its line is (none = no line), when it turns amber or red.
let top = {};
const pct = (v) => [Math.round(v * 100), "%"];
const share = (v) => clamp(v);
const few = (v) => (v < 0.25 ? "bad" : v < 0.5 ? "hot" : "");
const STATS = [
  ["speed", "Speed", fast, (v) => v / Math.max(1, top.speed)],
  ["g", "G-force", (v) => [v.toFixed(1), "G"], (v) => Math.abs(v) / 10, (v) => (Math.abs(v) >= 6 ? "bad" : Math.abs(v) >= 4.5 ? "hot" : "")],
  ["ground", "Above ground", dist, null, (v, s) => (v < 150 && !s.landed && (s.climb ?? 0) < -20 ? "bad" : "")],
  ["climb", "Climb", (v) => [`${v > 0.5 ? "+" : ""}${Math.round(v)}`.replace("-", "−"), "m/s"]],
  ["hdg", "Heading", (v) => [`${Math.round((v + 360) % 360)}°`, ""]],
  ["boost", "Boost", pct, share, (v) => (v < 0.15 ? "hot" : "")],
  ["hull", "Hull", pct, share, few],
  ["shield", "Shields", (v, s) => (s.shields_off ? ["Off", ""] : pct(v)), (v, s) => (s.shields_off ? 0 : clamp(v)), (v, s) => (s.shields_off ? "" : few(v))],
  ["hp", "Health", pct, share, few],
  ["o2", "Oxygen", pct, share, few],
  ["heart", "Heart", (v) => [Math.round(v), "bpm"], null, (v) => (v > 140 ? "hot" : "")],
  ["food", "Food", pct, share, few],
  ["water", "Water", pct, share, few],
];
const PLACES = [["bottom", "Bottom"], ["top", "Top"], ["sides", "Sides"], ["off", "Off"]];
let place = stored("replayStatsPlace", "bottom");
if (!PLACES.some(([k]) => k === place)) place = "bottom";
let hidden = new Set(stored("replayStatsHidden", ["boost", "food", "water"]));
const parts = {};
function buildStats() {
  for (const [key] of STATS) top[key] = Math.max(0, ...S.filter((s) => key !== "speed" || !s.quantum).map((s) => s[key]).filter((v) => v != null));
  for (const [key, label] of STATS) {
    const d = document.createElement("div");
    d.innerHTML = "<span></span><b><em></em><small></small></b><i></i>";
    d.firstChild.textContent = label;
    $("stats").append(d);
    parts[key] = { d, n: d.querySelector("em"), u: d.querySelector("small") };
  }
  $("lights").append(...LIGHTS.map((n) => { const s = document.createElement("span"); s.textContent = n; return s; }));
  for (const [k, name] of PLACES) {
    const b = document.createElement("button");
    b.type = "button"; b.textContent = name; b.dataset.k = k;
    b.addEventListener("click", () => { place = k; store("replayStatsPlace", k); placeStats(); });
    $("hud-place").append(b);
  }
  for (const [key, label] of [...STATS, ["lights", "Warnings"], ["cap", "Events as text"]]) $("hud-what").append(check(label, !hidden.has(key), (on) => { on ? hidden.delete(key) : hidden.add(key); store("replayStatsHidden", [...hidden]); if (!playing) paint(); }));
  placeStats();
}
function check(label, on, then) {
  const l = document.createElement("label"), i = document.createElement("input");
  i.type = "checkbox"; i.checked = on; l.append(i, label);
  i.addEventListener("change", () => then(i.checked));
  return l;
}
function placeStats() {
  // Without a picture there is nothing to cover: the stats take the room.
  const p = !clip || broken ? "board" : apart() ? "off" : place;
  $("hud").dataset.place = p;
  if (trim && !savedId) drawTrim();
  for (const b of $("hud-place").children) b.setAttribute("aria-pressed", String(b.dataset.k === place));
  fit();
}
/** Keeps the stats on the picture itself, not on the black bars beside it. */
function fit() {
  const r = $("stage").getBoundingClientRect(), a = clip && !broken && video.videoWidth ? video.videoWidth / video.videoHeight : r.width / r.height;
  const w = Math.min(r.width, r.height * a), h = w / a;
  Object.assign($("hud").style, { left: `${(r.width - w) / 2}px`, top: `${(r.height - h) / 2}px`, width: `${w}px`, height: `${h}px` });
}
const text = (el, v) => { if (el.textContent !== v) el.textContent = v; };

function paint() {
  const i = index(t), s = S[i], v = {};
  for (const [key, , fmt, fill, cls] of STATS) {
    const x = (v[key] = value(key, i, t)), { d, n, u } = parts[key];
    d.hidden = x == null || hidden.has(key);
    if (d.hidden) continue;
    const [num, unit] = fmt(x, s);
    text(n, String(num)); text(u, unit);
    d.className = `${cls?.(x, s) ?? ""}${fill ? "" : " bare"}`;
    if (fill) d.style.setProperty("--p", clamp(fill(x, s)).toFixed(3));
  }
  // Only the warnings that are on.
  const lamps = $("lights").children;
  for (let k = 0; k < LIGHTS.length; k++) { const n = hidden.has("lights") || s.ship == null ? 0 : light(s.w, k); lamps[k].className = `s${n}`; lamps[k].hidden = !n; }
  // Captions, like subtitles.
  const end = t >= 0 && box.kind !== "manual";
  const m = end || hidden.has("cap") ? null : box.marks.filter((x) => x.t <= t && t - x.t < 2200 && x.sev < 3).at(-1);
  const cap = $("cap");
  cap.classList.toggle("on", end || !!m);
  cap.classList.toggle("end", end);
  if (end || m) text(cap, end ? KINDS[box.kind]?.title ?? "" : m.text);
  // Time, playhead, list.
  text($("time"), clock(t - T0).replace("+", ""));
  const p = (t - T0) / (T1 - T0);
  line.style.left = `${p * 100}%`;
  $("tracks").setAttribute("aria-valuenow", Math.round(t / 1000));
  $("tracks").setAttribute("aria-valuetext", `${clock(t)} from the moment`);
  for (const [el, key, fmt] of readouts) text(el, v[key] == null ? "—" : fmt(v[key]));
  if (video.duration && clip && !broken) $("strip-gone")?.style.setProperty("--to", `${clamp((videoStart() - T0) / (T1 - T0)) * 100}%`);
  let now = null;
  for (const b of $("marks").querySelectorAll("button")) { const mt = Number(b.dataset.t); b.classList.toggle("past", mt <= t); b.classList.remove("now"); if (mt <= t && t - mt < 2500) now = b; }
  if (now) { now.classList.add("now"); if (now !== lastNow && playing) { const ul = $("marks").closest(".rp-side"), y = now.offsetTop - ul.clientHeight / 2; ul.scrollTo({ top: y, behavior: calm ? "auto" : "smooth" }); } }
  lastNow = now;
}
let lastNow = null;

// ---------------------------------------------------------------- the timeline

const pc = (v) => `${Math.round(v * 100)}%`;
const TRACKS = [
  ["speed", "Speed", [["speed", "Speed", (v) => fast(v).join(" "), "--cyan"]]],
  ["ground", "Height", [["ground", "Height", (v) => dist(v).join(" "), "--cyan"]]],
  ["g", "G-force", [["g", "G-force", (v) => `${v.toFixed(1)} G`, "--cyan"]]],
  ["hull", "Hull and shields", [["hull", "Hull", pc, "--cyan"], ["shield", "Shields", pc, "--amber"]]],
  ["hp", "Health and oxygen", [["hp", "Health", pc, "--cyan"], ["o2", "Oxygen", pc, "--amber"]]],
];
let graphs = new Set(stored("replayGraphs", ["speed", "ground", "hull"]));
const RATIO = new Set(["hull", "shield", "hp", "o2", "food", "water"]);
let line = null;
const readouts = [];
function path(list, key, x0, x1, lo, hi) {
  let d = "", pen = false, prev = null;
  for (const s of list) {
    const v = s[key];
    if (v == null || (prev && s.t - prev.t > 15000 && !list.slow)) { pen = false; if (v == null) { prev = s; continue; } }
    if (prev && prev.ship !== s.ship) pen = false;
    d += `${pen ? "L" : "M"}${(((s.t - x0) / (x1 - x0)) * 1000).toFixed(1)} ${(38 - 36 * clamp((v - lo) / (hi - lo || 1))).toFixed(1)}`;
    pen = true; prev = s;
  }
  return d;
}
function buildTracks() {
  const root = $("tracks"), at = (v) => `${((v - T0) / (T1 - T0)) * 100}%`;
  root.innerHTML = '<div class="rp-ev" id="ev"></div><div class="rp-strip" id="strip" hidden><canvas></canvas><s id="strip-gone"></s></div><div id="lanes"></div><div class="rp-ax" id="ax"></div><div class="rp-out" id="out-a" hidden></div><div class="rp-out r" id="out-b" hidden></div><div class="rp-line" id="line"></div><button class="rp-grip" type="button" role="slider" id="grip-a" aria-label="Start of the piece" hidden></button><button class="rp-grip r" type="button" role="slider" id="grip-b" aria-label="End of the piece" hidden></button><div class="rp-peek" id="peek" hidden></div>';
  line = $("line");
  for (const m of box.marks) { const i = document.createElement("i"); i.className = `s${m.sev}`; i.style.left = at(m.t); $("ev").append(i); }
  for (let s = Math.ceil(T0 / 10000) * 10; s * 1000 <= T1; s += 10) { const e = document.createElement("span"); e.style.left = at(s * 1000); if (s * 1000 - T0 < 800) e.style.transform = "none"; e.textContent = s === 0 ? "0" : `${s < 0 ? "−" : "+"}${Math.abs(s)} s`; $("ax").append(e); }
  for (const [key, name, list] of TRACKS) {
    if (!list.some(([k]) => S.some((s) => s[k] != null))) continue;
    $("gr-what").append(check(name, graphs.has(key), (on) => { on ? graphs.add(key) : graphs.delete(key); store("replayGraphs", [...graphs]); buildLanes(); paint(); }));
  }
  buildLanes(); grips();
  root.setAttribute("aria-valuemin", Math.round(T0 / 1000)); root.setAttribute("aria-valuemax", Math.round(T1 / 1000));
  const when = (e) => { const r = root.getBoundingClientRect(); return T0 + clamp((e.clientX - r.left) / r.width) * (T1 - T0); };
  let was = false, drag = false;
  root.addEventListener("pointerdown", (e) => { drag = true; was = playing; play(false); root.setPointerCapture(e.pointerId); seek(when(e)); });
  root.addEventListener("pointermove", (e) => {
    const x = when(e), k = $("peek"), m = box.marks.filter((m) => Math.abs(m.t - x) < (T1 - T0) / 120).at(-1);
    k.hidden = false; k.style.left = at(x); text(k, m ? `${clock(m.t)}  ${m.text}` : clock(x));
    k.classList.toggle("l", x < T0 + (T1 - T0) * 0.1); k.classList.toggle("r", x > T1 - (T1 - T0) * 0.1);
    if (drag) seek(x);
  });
  root.addEventListener("pointerleave", () => { $("peek").hidden = true; });
  for (const n of ["pointerup", "pointercancel"]) root.addEventListener(n, () => { if (drag && was && t < T1) play(true); drag = false; });
}
function buildLanes() {
  readouts.length = 0;
  $("lanes").replaceChildren();
  for (const [id, , list] of TRACKS) {
    const has = list.filter(([k]) => S.some((s) => s[k] != null));
    if (!has.length || !graphs.has(id)) continue;
    const row = document.createElement("div"), lab = document.createElement("span");
    row.className = "rp-tr";
    let paths = "";
    for (const [key, name, fmt, c] of has) {
      const em = document.createElement("em"), b = document.createElement("b"), i = document.createElement("i");
      em.style.setProperty("--s", `var(${c})`);
      em.append(...(has.length > 1 ? [i] : []), name, b);
      lab.append(em); readouts.push([b, key, fmt]);
      const all = S.map((s) => s[key]).filter((v) => v != null);
      const [lo, hi] = RATIO.has(key) ? [0, 1] : [Math.min(0, ...all), Math.max(key === "g" ? 2 : 1, ...all)];
      paths += `<path d="${path(S, key, T0, T1, lo, hi)}" style="stroke:var(${c})"/>`;
    }
    row.innerHTML = `<svg viewBox="0 0 1000 40" preserveAspectRatio="none" aria-hidden="true">${paths}</svg>`;
    row.append(lab);
    $("lanes").append(row);
  }
}

/** Small pictures from the video along the timeline. Read by a second, silent player. */
let stripFor = "";
async function buildStrip() {
  const mine = clip?.id ?? "";
  $("strip").hidden = !mine || broken || !!apart();
  if (!mine || $("strip").hidden || stripFor === `${mine}${nudge}`) return;
  const tag = (stripFor = `${mine}${nudge}`), cv = $("strip").querySelector("canvas"), c = cv.getContext("2d");
  const a = video.videoWidth / video.videoHeight || 16 / 9, H = 96, W = $("strip").clientWidth * (H / $("strip").clientHeight);
  const n = Math.min(24, Math.max(4, Math.round(W / (H * a)))), w = W / n;
  cv.width = W; cv.height = H;
  const v = document.createElement("video");
  v.muted = true; v.preload = "auto"; v.src = video.src;
  const once = (e) => new Promise((ok) => { const f = setTimeout(ok, 4000, false); v.addEventListener(e, () => { clearTimeout(f); ok(true); }, { once: true }); });
  if (!(await once("loadeddata"))) return;
  for (let i = 0; i < n && tag === stripFor; i++) {
    const at = videoAt(T0 + ((i + 0.5) / n) * (T1 - T0));
    if (at < 0 || at >= v.duration) continue;
    v.currentTime = at;
    if (!(await once("seeked"))) break;
    // Fill the cell, cutting off the sides that don't fit.
    const sw = Math.min(v.videoWidth, v.videoHeight * (w / H)), sh = sw / (w / H);
    c.drawImage(v, (v.videoWidth - sw) / 2, (v.videoHeight - sh) / 2, sw, sh, i * w, 0, w, H);
  }
  v.removeAttribute("src"); v.load();
}

function buildSlow() {
  const list = box.slow ?? [];
  if (list.length < 3 || !list.some((s) => s.food != null || s.water != null)) return;
  $("slow-box").hidden = false;
  const a = list[0].t, b = list.at(-1).t, mk = Object.assign([...list], { slow: true });
  const two = [["food", "Food", "--cyan"], ["water", "Water", "--amber"]];
  $("slow").className = "rp-slow";
  $("slow").innerHTML = `<svg viewBox="0 0 1000 40" preserveAspectRatio="none" role="img" aria-label="Food and water over time">${two.map(([k, , c]) => `<path d="${path(mk, k, a, b, 0, 1)}" style="stroke:var(${c})"/>`).join("")}</svg><div class="k"></div>`;
  for (const [k, n, c] of two) { const e = document.createElement("em"); e.style.setProperty("--s", `var(${c})`); const x = list.at(-1)[k], y = list[0][k]; e.innerHTML = "<i></i><span></span><b></b>"; e.querySelector("span").textContent = n; e.querySelector("b").textContent = x == null ? "—" : y == null ? pc(x) : `${pc(y)} → ${pc(x)}`; $("slow").querySelector(".k").append(e); }
}

function buildMarks() {
  $("cause-guess").hidden = box.kind === "manual";
  $("cause").textContent = box.cause || (box.kind === "manual" ? "You saved this minute yourself." : "Not clear from the readings.");
  for (const m of box.marks) {
    const li = document.createElement("li"), b = document.createElement("button");
    b.type = "button"; b.className = `s${m.sev}`; b.dataset.t = m.t;
    b.innerHTML = "<time></time><i></i><span></span>";
    b.querySelector("time").textContent = clock(m.t).replace(/\.\d$/, "");
    b.querySelector("span").textContent = m.text;
    b.addEventListener("click", () => seek(m.t - 1500));
    li.append(b); $("marks").append(li);
  }
}

// ---------------------------------------------------------------- playing

function seek(to) {
  t = clamp(to, T0, T1);
  syncVideo(true);
  if (!playing) paint();
}
function play(on) {
  if (on && t >= T1 - 50) t = T0;
  playing = on;
  if (!on) stopAt = Infinity;
  icon($("play"), on ? "pause" : "play"); $("play").setAttribute("aria-label", on ? "Pause" : "Play");
  $("big").hidden = on || (t > T0 && t < T1); // paused halfway: nothing over the picture
  syncVideo(true);
  if (on) { last = performance.now(); requestAnimationFrame(step); } else paint();
}
let held = 0, stopAt = Infinity;
function step(now) {
  if (!playing) return;
  // A window left in the background comes back where it was, not at the end.
  const dt = Math.min(250, now - last);
  last = now;
  syncVideo(false);
  if (!video.paused && inVideo()) {
    // The picture leads, so the stats always belong to the frame that shows. Loading: wait for it.
    if (video.seeking || video.readyState < 3) held += dt; else { held = 0; t = replayAt(video.currentTime); }
    if (held > 3000) t += dt * rate;
  } else t += dt * rate;
  if (t >= stopAt) { t = stopAt; play(false); return; }
  if (t >= T1) { t = T1; play(false); return; }
  paint();
  requestAnimationFrame(step);
}
$("play").addEventListener("click", () => play(!playing));
$("big").addEventListener("click", () => play(true));
$("stage").addEventListener("click", (e) => { if (!e.target.closest("button") && !video.controls) play(!playing); });
$("stage").addEventListener("dblclick", (e) => { if (!e.target.closest("button") && !video.controls) fullscreen(); });
$("last").addEventListener("click", () => { seek(-15000); play(true); });
for (const b of document.querySelectorAll("[data-skip]")) b.addEventListener("click", () => seek(t + Number(b.dataset.skip)));
$("rate").value = String(rate);
$("rate").addEventListener("change", () => { rate = Number($("rate").value); localStorage.setItem("scdash.replayRate", rate); video.playbackRate = rate; });
document.addEventListener("keydown", (e) => {
  if (saving) { if (e.key !== "Tab" && !e.target.closest("#cut-stop")) e.preventDefault(); return; }
  if (e.key === "Escape") { if (openPop()) return pop(null); return close(); }
  if (!box || e.target.closest("select, input, button:not(.rp-big)") && e.key !== "ArrowLeft" && e.key !== "ArrowRight" || e.target.matches("select")) return;
  if (e.key === " ") { e.preventDefault(); play(!playing); }
  if (e.key === "ArrowLeft" || e.key === "ArrowRight") { e.preventDefault(); seek(t + (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 5000 : 1000)); }
  if (e.key === "f" || e.key === "F") fullscreen();
  if (e.key === "m" || e.key === "M") $("mute").click();
  if (trim && (e.key === "i" || e.key === "I")) edge("a", t);
  if (trim && (e.key === "o" || e.key === "O")) edge("b", t);
  if (e.key === "Home") seek(T0);
  if (e.key === "End") seek(T1);
});

// ---------------------------------------------------------------- menus, sound, full screen

const MENUS = [["hud-btn", "hud-pop"], ["gr-btn", "gr-pop"]];
const openPop = () => MENUS.find(([, p]) => !$(p).hidden);
function pop(which) { for (const [b, p] of MENUS) { $(p).hidden = p !== which; $(b).setAttribute("aria-expanded", String(p === which)); } }
for (const [b, p] of MENUS) $(b).addEventListener("click", () => pop($(p).hidden ? p : null));
document.addEventListener("pointerdown", (e) => { if (!e.target.closest(".rp-menu")) pop(null); });

function details(on) { document.body.classList.toggle("no-side", !on); $("side-btn").setAttribute("aria-pressed", String(on)); }
$("side-btn").addEventListener("click", () => { const on = document.body.classList.contains("no-side"); details(on); store("replayDetails", on); });
details(stored("replayDetails", true));

function fullscreen() { if (document.fullscreenElement) document.exitFullscreen(); else document.documentElement.requestFullscreen?.().catch(() => {}); }
$("full").addEventListener("click", fullscreen);
document.addEventListener("fullscreenchange", () => { const on = !!document.fullscreenElement; document.body.classList.toggle("fs", on); icon($("full"), on ? "small" : "full"); awake(); });
// In full screen the controls go away while nothing moves.
let sleep = 0;
function awake() {
  document.body.classList.remove("idle");
  clearTimeout(sleep);
  sleep = setTimeout(() => { if (playing && !openPop()) document.body.classList.add("idle"); else awake(); }, 2500);
}
for (const n of ["pointermove", "pointerdown", "keydown"]) document.addEventListener(n, awake);

// ---------------------------------------------------------------- the player's own video

const video = $("video");
let clip = null, recorder = "", broken = false, folders = [], newest = null, pressKey = "", waiting = false;
video.volume = clamp(stored("replayVolume", 1)); video.muted = stored("replayMuted", false);
function sound() { icon($("mute"), video.muted || !video.volume ? "mute" : "vol"); $("vol").value = video.muted ? 0 : video.volume; }
video.addEventListener("volumechange", sound); sound();
$("mute").addEventListener("click", () => { video.muted = !video.muted; if (!video.muted && !video.volume) video.volume = 0.5; store("replayMuted", video.muted); });
$("vol").addEventListener("input", () => { video.volume = Number($("vol").value); video.muted = !video.volume; store("replayVolume", video.volume); store("replayMuted", video.muted); });
const nudgeKey = `scdash.replaySync.${id}`;
let nudge = Number(localStorage.getItem(nudgeKey)) || 0;
/** Where in the video the replay is now, in seconds. The file's date is when the video ended. */
function videoAt(at = t) { return (at - videoStart()) / 1000; }
/** The replay's time when the video begins, and at a point in the video. */
function videoStart() { return clip.endMs - box.atMs - (clip.durMs ?? (video.duration || 0) * 1000) - nudge * 1000; }
const replayAt = (sec) => videoStart() + sec * 1000;
const inVideo = () => { if (!clip || broken || !video.duration || apart()) return false; const at = videoAt(); return at >= 0 && at < video.duration; };
function note(msg, jump = false) { $("note").hidden = !msg; if (msg) text($("note").firstChild, msg); $("jump").hidden = !jump; }
$("jump").addEventListener("click", () => { seek(videoStart() + 50); play(true); });
/** The video shows none of this replay's time: it plays on its own, with its own controls. */
function apart() {
  const len = clip.durMs ?? video.duration * 1000, end = clip.endMs - box.atMs + nudge * -1000;
  return end <= T0 ? end - T0 : end - len >= T1 ? end - len - T1 : 0;
}
function syncVideo(hard) {
  if (!clip || broken || !video.duration) return;
  const gap = apart();
  video.controls = !!gap;
  if (gap) { note(`This video is from ${gap < 0 ? "before" : "after"} the replay, so it plays on its own.`); return; }
  const at = videoAt(), inside = at >= 0 && at < video.duration;
  if (!inside) { if (!video.paused) video.pause(); video.classList.add("away"); note(at < 0 ? `Your video starts in ${Math.ceil(-at)} s` : "Your video ended before this", true); return; }
  video.classList.remove("away");
  note("");
  if (hard || Math.abs(video.currentTime - at) > 0.4 * Math.max(1, rate)) video.currentTime = at;
  // The browser may refuse sound before the first click: then it plays muted.
  if (playing && video.paused) { video.playbackRate = rate; video.play().catch((e) => { if (e.name === "NotAllowedError" && !video.muted) { video.muted = true; video.play().catch(() => {}); } }); }
  if (!playing && !video.paused) video.pause();
}
let begin = false;
video.addEventListener("loadedmetadata", () => {
  // Start where the footage starts, not with seconds of nothing.
  if (begin && !apart() && videoStart() > t && videoStart() < Math.min(T1, 0)) t = videoStart() + 50;
  begin = false;
  placeStats(); syncVideo(true); buildStrip(); trimState();
  if (!playing) paint();
});
video.addEventListener("error", () => {
  if (!clip) return;
  broken = true;
  video.hidden = true; $("vol-box").hidden = true;
  note(""); placeStats(); clipText(); buildStrip(); trimState();
});
function setNudge(d) { nudge = Math.round((nudge + d) * 10) / 10; localStorage.setItem(nudgeKey, nudge); syncVideo(true); clipText(); buildStrip(); trimState(); if (!playing) paint(); }
$("sync-back").addEventListener("click", () => setNudge(-0.5));
$("sync-on").addEventListener("click", () => setNudge(0.5));
for (const [el, what] of [["empty-open", "open"], ["clip-open", "open"], ["clip-folder", "folder"]]) $(el).addEventListener("click", () => api(`/api/blackbox/${what}`, { clip: clip.id }).catch((e) => { $("clip-text").textContent = e.message; }));
async function link(which) {
  try { await api("/api/blackbox/link", { id, clip: which }); } catch (e) { $("clip-text").textContent = e.message; return; }
  nudge = 0; localStorage.removeItem(nudgeKey);
  loadClip();
}
$("clip-pick").addEventListener("change", () => link($("clip-pick").value));
$("empty-use").addEventListener("click", () => link(newest.id));
async function changeFolder() {
  try { await api("/api/blackbox/choose", {}); } catch (e) { text($("clip-text"), e.message); text($("empty-text"), e.message); return; }
  looks = 0;
  loadClip();
}
for (const el of ["empty-dir", "clip-dir"]) $(el).addEventListener("click", changeFolder);
let linux = false;
fetch("/api/window").then((r) => r.json()).then((w) => { linux = w.os === "linux"; document.documentElement.classList.toggle("os-linux", linux); clipText(); }).catch(() => {});
let picked = "";
function clipText(linked = picked) {
  picked = linked;
  const r = RECORDERS[recorder];
  text($("sync-now"), nudge ? `${nudge > 0 ? "+" : "−"}${Math.abs(nudge)} s` : "0 s");
  const [title, why] = broken ? ["This video can't be shown here", linux ? "On Linux this needs the package gst-libav; the AppImage can't play these videos. The button opens it in your own video player." : "Your recorder probably saves in HEVC or AV1. Set it to H.264 (AVC) and the next ones play here."]
    : clip ? ["", clip.name]
    : id === "example" ? ["Your game footage plays here", "This example is made up, so it has no video. In your own replays these stats lie on top of the video from your recorder."]
    : linked === "none" ? ["No video", "You chose no video for this one."]
    : recorder === "off" ? ["No video", "Videos are switched off in the Gallery's black box settings."]
    : waiting ? ["Looking for your video…", `VerseLink is checking ${folders.join(" and ") || "your Videos folder"}. Press ${pressKey || r?.keys || "your recorder's save key"} now if you haven't yet.`]
    : !folders.length ? ["No video folder found", "In the Gallery, under “Black box”, choose the folder your recorder saves in."]
    : ["No video for this moment", `Nothing from this time in ${folders.join(" and ")}. ${newest ? `The newest one there is from ${new Date(newest.endMs).toLocaleString([], { dateStyle: "short", timeStyle: "medium" })}.` : "That folder has no videos yet."} ${r ? r.setup : ""}`];
  text($("clip-text"), why);
  $("empty").hidden = !!clip && !broken; $("empty").classList.toggle("wait", waiting && !clip);
  text($("empty-title"), title); text($("empty-text"), why); $("empty-open").hidden = !broken; $("empty-use").hidden = !!clip || waiting || !newest || id === "example" || !!linked || recorder === "off"; $("empty-dir").hidden = !!clip || linux || id === "example" || linked === "none" || recorder === "off"; $("clip-dir").hidden = linux;
}
let looks = 0;
async function loadClip() {
  let v;
  try { v = await api(`/api/blackbox/clips/${id}`); } catch { return; } // the example, or a tablet
  $("clip-box").hidden = false;
  recorder = v.recorder; folders = v.folders; newest = v.recent[0] ?? null; pressKey = v.pressKey;
  // Just happened: the recorder may still be writing, or the player hasn't pressed its key yet.
  // One that only comes close is shown, while a better one may still be on its way.
  waiting = !v.exact && !v.linked && recorder !== "off" && Date.now() - box.atMs < 5 * 60000 && looks < 60;
  if (v.clip?.id !== clip?.id) {
    clip = v.clip ?? null; broken = false;
    video.hidden = $("vol-box").hidden = !clip;
    begin = !!clip && t < 0;
    note("");
    if (clip) { video.src = `/api/blackbox/video/${clip.id}`; video.playbackRate = rate; } else video.removeAttribute("src");
    placeStats(); buildStrip(); trimState();
    if (!playing) requestAnimationFrame(() => paint());
  }
  $("clip-tools").hidden = !clip;
  clipText(v.linked);
  const pick = $("clip-pick");
  pick.replaceChildren(new Option("Find it by time", ""), new Option("No video", "none"), ...v.recent.map((c) => new Option(`${new Date(c.endMs).toLocaleString([], { dateStyle: "short", timeStyle: "short" })} · ${c.name}`, c.id)));
  pick.value = v.linked;
  // Quick at first: the recorder needs a few seconds to write its file.
  if (waiting) setTimeout(loadClip, looks++ < 15 ? 2000 : 6000);
}

// ---------------------------------------------------------------- trimming and saving a piece

let trim = null, saving = null, savedId = "";
const SHORTEST = 500;
/** What can be trimmed: the part of the replay that has a picture. */
const range = () => [Math.max(T0, videoStart()), Math.min(T1, videoStart() + video.duration * 1000)];
const canTrim = () => !!clip && !broken && video.duration > 0 && !apart() && range()[1] - range()[0] > SHORTEST;
function trimState() {
  const ok = canTrim();
  $("trim-btn").disabled = !ok && !trim;
  $("trim-btn").title = ok ? "Cut out a piece and save it as a video" : "Works once this replay has its video";
  if (trim && !ok && !saving) openTrim(false);
  else if (trim && !saving) { const [lo, hi] = range(); trim.a = clamp(trim.a, lo, hi - SHORTEST); trim.b = clamp(trim.b, trim.a + SHORTEST, hi); drawTrim(); }
}
function openTrim(on) {
  if (saving) return;
  const [lo, hi] = on ? range() : [];
  trim = on ? { a: lo, b: hi } : null;
  $("trim").hidden = !on; $("trim-btn").setAttribute("aria-pressed", String(on));
  for (const g of ["grip-a", "grip-b", "out-a", "out-b"]) $(g).hidden = !on;
  if (on) { result(""); drawTrim(); }
}
function drawTrim() {
  const at = (v) => ((v - T0) / (T1 - T0)) * 100, long = (trim.b - trim.a) / 1000;
  $("out-a").style.width = `${at(trim.a)}%`; $("out-b").style.width = `${100 - at(trim.b)}%`;
  for (const k of ["a", "b"]) {
    const g = $(`grip-${k}`), s = clock(trim[k] - T0).replace("+", "");
    g.style.left = `${at(trim[k])}%`; g.setAttribute("aria-valuetext", s); g.setAttribute("aria-valuenow", ((trim[k] - T0) / 1000).toFixed(1));
    text($(`cut-${k}-at`), s);
  }
  if (!savedId && !saving) text($("cut-msg"), `${long.toFixed(1)} seconds.${withStats() && place === "off" ? " Your stats are off: choose a place under Stats to have them on it." : withStats() ? " It's saved as you see it here. That takes as long as the piece is." : " Copied without losing quality. It may start a little earlier than you chose."}`);
}
const withStats = () => $("cut-what").value === "stats";
/** Moves the start or the end. The other one stays, unless they would cross. */
function edge(k, to, show = false) {
  if (!trim || saving) return;
  const [lo, hi] = range();
  result("");
  if (k === "a") { trim.a = clamp(to, lo, hi - SHORTEST); trim.b = Math.max(trim.b, trim.a + SHORTEST); } else { trim.b = clamp(to, lo + SHORTEST, hi); trim.a = Math.min(trim.a, trim.b - SHORTEST); }
  drawTrim();
  if (show) seek(k === "a" ? trim.a : trim.b - 40);
}
function grips() {
  for (const k of ["a", "b"]) {
    const g = $(`grip-${k}`); let drag = false;
    g.addEventListener("pointerdown", (e) => { e.stopPropagation(); drag = true; play(false); g.setPointerCapture(e.pointerId); });
    g.addEventListener("pointermove", (e) => { e.stopPropagation(); if (!drag) return; const r = $("tracks").getBoundingClientRect(); edge(k, T0 + clamp((e.clientX - r.left) / r.width) * (T1 - T0), true); });
    for (const n of ["pointerup", "pointercancel"]) g.addEventListener(n, (e) => { e.stopPropagation(); drag = false; });
    g.addEventListener("keydown", (e) => { const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (!d) return; e.preventDefault(); e.stopPropagation(); play(false); edge(k, trim[k] + d * (e.shiftKey ? 1000 : 100), true); });
  }
}
$("trim-btn").addEventListener("click", () => { if (trim || canTrim()) openTrim(!trim); });
for (const k of ["a", "b"]) $(`cut-${k}`).addEventListener("click", () => edge(k, t));
for (const b of document.querySelectorAll("[data-edge]")) b.addEventListener("click", () => { play(false); edge(b.dataset.edge, trim[b.dataset.edge] + Number(b.dataset.by), true); });
$("cut-all").addEventListener("click", () => { const [lo, hi] = range(); result(""); trim = { a: lo, b: hi }; drawTrim(); });
$("cut-play").addEventListener("click", () => { seek(trim.a); play(true); stopAt = trim.b; });
$("cut-size").value = stored("replaySaveSize", "1080"); if (!$("cut-size").value) $("cut-size").value = "1080";
$("cut-size").addEventListener("change", () => store("replaySaveSize", $("cut-size").value));
$("cut-what").addEventListener("change", () => { $("cut-size").hidden = !withStats(); result(""); drawTrim(); });
$("cut-open").addEventListener("click", () => api("/api/blackbox/open", { clip: savedId }).catch((e) => text($("cut-msg"), e.message)));
$("cut-folder").addEventListener("click", () => api("/api/blackbox/folder", { clip: savedId }).catch((e) => text($("cut-msg"), e.message)));
function result(msg, saved = "") { savedId = saved; if (msg) text($("cut-msg"), msg); $("cut-open").hidden = $("cut-folder").hidden = !saved; }
$("cut-stop").addEventListener("click", () => saving?.abort());
$("cut-save").addEventListener("click", async () => {
  if (saving || !trim) return;
  play(false); pop(null); result("");
  const { a, b } = trim, [size, fps] = $("cut-size").value.split("-").map(Number);
  saving = new AbortController();
  document.body.classList.add("saving"); $("cut-save").hidden = true;
  let msg = "", made = "";
  try {
    if (withStats()) {
      $("cut-stop").hidden = $("cut-bar").hidden = false;
      const v = await record({
        stage: $("stage"), hud: $("hud"), url: video.src, clip: clip.id, from: videoAt(a), to: Math.min(videoAt(b), video.duration), height: size, fps: fps || 30, signal: saving.signal,
        // The same drawing as on the page, at the moment the picture shows.
        show: (sec) => { t = clamp(replayAt(sec), T0, T1); paint(); },
        progress: (p, hint) => { $("cut-bar").value = p; text($("cut-msg"), hint || `Saving: ${Math.round(p * 100)} %. Keep this window open and in view.`); },
      });
      made = v.id; msg = `Saved ${v.name} in ${v.folder}. It's also under “Your footage” in the Gallery.`;
    } else {
      text($("cut-msg"), "Saving…");
      const v = await api("/api/footage/cut", { id: clip.id, from: Math.round(videoAt(a) * 1000), to: Math.round(videoAt(b) * 1000) }), early = videoAt(a) - v.start / 1000;
      made = v.id; msg = `Saved ${(v.long / 1000).toFixed(1)} seconds in ${v.folder}.${early > 0.3 ? ` It starts ${early.toFixed(1)} s earlier than you chose.` : ""} It's also under “Your footage” in the Gallery.`;
    }
  } catch (e) { msg = e.message; }
  saving = null;
  document.body.classList.remove("saving"); $("cut-save").hidden = false; $("cut-stop").hidden = $("cut-bar").hidden = true;
  result(msg, made);
  seek(a);
});

// ---------------------------------------------------------------- start

const kept = (on) => { $("keep").setAttribute("aria-pressed", String(on)); $("keep").lastChild.textContent = on ? "Kept" : "Keep"; };
$("keep").addEventListener("click", () => { box.keep = !box.keep; kept(box.keep); api("/api/blackbox/keep", { id, keep: box.keep }).catch(() => { box.keep = !box.keep; kept(box.keep); }); });
$("save-it").addEventListener("click", async () => {
  try { await api("/api/blackbox/savethis", { id }); box.unsaved = false; $("unsaved").hidden = true; $("keep").hidden = $("del").hidden = false; } catch (e) { $("meta").textContent = e.message; }
});
$("drop-it").addEventListener("click", async () => { try { await api("/api/blackbox/delete", { id }); } catch { /* gone already */ } close(); });
$("del").addEventListener("click", async () => {
  if (!(await ask("Delete this recording? Your video file stays.", { ok: "Delete", danger: true }))) return;
  try { await api("/api/blackbox/delete", { id }); close(); } catch (e) { $("meta").textContent = e.message; }
});
async function start() {
  const example = id === "example";
  try {
    box = await api(example ? "/api/blackbox/example" : `/api/blackbox/item/${encodeURIComponent(id)}`);
    if (!box.samples?.length) throw new Error("This recording is empty.");
  } catch (e) { $("title").textContent = "Black box"; $("none").hidden = false; $("none").textContent = e.message; return; }
  // Older replays kept a height in space too, even the game's "no reading" number.
  for (const s of box.samples) if (s.alt == null || s.alt > 1e30 || s.ground > 1e30) s.ground = s.climb = null;
  S = box.samples; T0 = S[0].t; T1 = S.at(-1).t;
  if (T1 - T0 < 100) T1 = T0 + 100;
  t = T0;
  $("kind").textContent = example ? "Example" : KINDS[box.kind]?.title ?? "Black box";
  $("kind").dataset.k = example ? "manual" : box.kind;
  const at0 = S[index(0)], ship = box.ships[at0.ship ?? S.filter((s) => s.t <= 0).findLast((s) => s.ship != null)?.ship];
  $("title").textContent = ship?.name || "On foot";
  $("meta").textContent = [box.place, example ? "a made-up fight, to show what a replay looks like" : new Date(box.atMs).toLocaleString([], { dateStyle: "medium", timeStyle: "medium" }), box.demo && !example ? "demo data" : ""].filter(Boolean).join(" · ");
  const tablet = await fetch("/api/client").then((r) => r.json()).then((c) => !!c.tablet).catch(() => false);
  $("keep").hidden = $("del").hidden = example || tablet || !!box.unsaved;
  $("unsaved").hidden = tablet || !box.unsaved;
  kept(!!box.keep); text($("time-of"), ` / ${clock(T1 - T0).replace("+", "").replace(/\.\d$/, "")}`);
  $("main").hidden = false;
  buildStats(); buildMarks(); buildTracks(); buildSlow(); clipText(""); trimState();
  new ResizeObserver(fit).observe($("stage"));
  if (!example && !tablet) await loadClip();
  play(true);
}
start();
