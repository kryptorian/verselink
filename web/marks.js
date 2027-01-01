// Quick marks: one press marks what is below you on a planet, or around you in space, on our own map.
// Each button shows the words that do the same by voice, and the player's own key for it.
import { esc, onPlanet } from "./navview.js";
import { KIND_COLOR, KIND_LABEL, kindIcon } from "./placekinds.js";
import { combo } from "./keys.js";
import { ICONS } from "./trip/pictures.js";

const ICON = {
  water: ["#4aa8ff", '<path d="M3 9c2-2 4-2 6 0s4 2 6 0 4-2 6 0M3 15c2-2 4-2 6 0s4 2 6 0 4-2 6 0"/>'],
  land: ["#d9b88c", '<path d="M2.5 18.500L9 7l4 6.500L15.500 10l6 8.500z"/>'],
  island: ["#7fd98a", '<path d="M5 15c1-5 4-7.500 7-7.500s6 2.500 7 7.500z"/><path d="M2.500 19.500c2-1.500 4-1.500 6 0s4 1.500 6 0 4-1.500 7 0"/>'],
  beach: ["#ffd68c", '<path d="M4.500 11a7.500 7.500 0 0 1 15 0z"/><path d="M12 3.500V20M3 20c3-1.500 6-1.500 9 0s6 1.500 9 0"/>'],
  stop: ["#ff8a7a", '<rect x="6" y="6" width="12" height="12" rx="1.500"/>'],
};
/** What the ground is like at a mission's objective, drawn as on the pictures of places. */
const GROUND = { sand: "#ffd68c", rock: "#b9a894", grass: "#8fe07a", leafy: "#4fd08a", snow: "#dff1ff" };
/** The picture of a mark: our own drawing, or that of the type of spot it saves. */
export const markIcon = (id) => (ICON[id] ? `<svg class="nv-kico" viewBox="0 0 24 24" fill="none" stroke="${ICON[id][0]}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICON[id][1]}</svg>` : GROUND[id] && ICONS[id] ? `<svg class="nv-kico" viewBox="0 0 24 24" fill="none" stroke="${GROUND[id]}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[id][1]}</svg>` : kindIcon(KIND_LABEL[id] ? id : "other"));
export const markColour = (id) => ICON[id]?.[0] ?? GROUND[id] ?? KIND_COLOR[id] ?? KIND_COLOR.other;
const STOP = { phrase: "stop filling", label: "Stop filling", icon: "stop" };
const PICKS = [["Alt+", "Alt and 1 to 9"], ["Ctrl+", "Ctrl and 1 to 9"], ["Shift+", "Shift and 1 to 9"], ["Numpad", "Number pad 1 to 9"], ["", "1 to 9"]];

const post = async (url, body) => {
  const r = await fetch(url, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).catch(() => null);
  const v = await r?.json().catch(() => null);
  return !r ? { ok: false, message: "No answer from the app." } : { ...v, ok: r.ok && v?.ok !== false, message: v?.message ?? v?.error ?? "" };
};

const photoText = (p, name) => (p.taken ? `Your screenshot is on ${name}.` : p.folder ? `When you are ready, take a screenshot with the game's own key. It goes on ${name}.` : "To add screenshots, pick the game's screenshot folder on the Gallery page.");
const picture = (p) => `/api/pins/picture/${p.id}?${Math.round(p.end)}`;

/** Asks what the spot just marked is called, and shows its screenshot once it is there. */
let asking = null;
function askName(photo, { kind, off, stop }) {
  asking?.close();
  const d = asking = document.createElement("dialog"), id = photo.id;
  d.className = "card arrange ask qm-ask";
  d.setAttribute("aria-labelledby", "qm-ask-head");
  d.innerHTML = `<form method="dialog"><h2 id="qm-ask-head"></h2><label class="qm-name">Name<input type="text" maxlength="60" autocomplete="off"></label><div class="qm-photo"><img alt="" hidden><p role="status"></p><button class="btn small ghost" type="button"></button></div>
    <div class="row"><button class="btn primary" type="submit">Done</button></div></form>`;
  const input = d.querySelector("input"), [pic, words, no] = d.querySelector(".qm-photo").children;
  d.querySelector("h2").textContent = `${kind} saved. What is it called?`;
  input.value = photo.name;
  let kept = photo.name;
  const keep = async () => { const name = input.value.trim(); if (!name || name === kept) return; kept = name; const v = await post("/api/nav/rename", { id, name }); if (!v.ok) words.textContent = v.message; };
  pic.addEventListener("error", () => { pic.hidden = true; });
  no.addEventListener("click", stop);
  // Nothing here is a shortcut of the page, or a click beside an open panel.
  for (const k of ["keydown", "pointerdown", "mousedown", "click"]) d.addEventListener(k, (e) => e.stopPropagation());
  input.addEventListener("change", keep);
  // Off to the game for the screenshot: the name typed so far counts.
  addEventListener("blur", keep);
  d.show = (p) => {
    const on = p?.id === id;
    d.querySelector(".qm-photo").hidden = !on;
    if (!on) return;
    d.querySelector(".qm-photo").classList.toggle("taken", p.taken);
    words.textContent = photoText(p, "this spot");
    no.textContent = p.taken ? "Not this one" : "No picture";
    no.hidden = off() || !p.folder;
    if (p.taken && !off() && pic.getAttribute("src") !== picture(p)) { pic.hidden = false; pic.src = picture(p); }
  };
  d.addEventListener("close", () => { keep(); removeEventListener("blur", keep); d.remove(); if (asking === d) asking = null; }, { once: true });
  document.body.append(d);
  d.show(photo);
  d.showModal();
  input.select();
}

/** The Dashboard's panel. `nav`: the shared location state; returns { frame } to follow the telemetry. */
export function mountMarks(el, { es, nav }) {
  let data = null, planet = true, picked = null, setting = false, waiting = null, until = 0;
  el.innerHTML = `<div class="qm-seg" role="group" aria-label="What to mark"><button class="btn small" type="button" data-p="1">On a planet</button><button class="btn small" type="button" data-p="">In space</button></div>
    <p class="sub qm-say" role="status"></p><div class="qm-photo" hidden><img alt="" hidden><p role="status"></p><button class="btn small ghost" type="button" data-photo></button></div><div class="qm-grid"></div>
    <div class="qm-foot"><button class="btn small" type="button" data-say="undo mark"></button><button class="btn small" type="button" data-say="find the marker" title="Makes a waypoint of a marker in the game: fly straight at it and say how far away it is"></button><button class="btn small qm-list" type="button" data-say="map terrain"></button><button class="btn small qm-keys" type="button" aria-pressed="false">Set keys</button><a class="btn small" href="/explore/">Older pictures</a></div>
    <label class="field-inline qm-pick" hidden>Pick from the list over the game with <select>${PICKS.map(([v, t]) => `<option value="${v}">${t}</option>`).join("")}</select></label>
    <label class="check qm-picture" hidden><input type="checkbox"> Ask me for a screenshot when I come to a place that has no picture yet</label>
    <label class="check qm-landing" hidden><input type="checkbox"> Ask me after a landing what is here</label>
    <label class="check qm-name-ask" hidden><input type="checkbox"> Ask me what a spot is called when I save it by voice or key</label>`;
  const naming = el.querySelector(".qm-name-ask"), namingBox = naming.querySelector("input");
  const landing = el.querySelector(".qm-landing"), landingBox = landing.querySelector("input"), wants = el.querySelector(".qm-picture"), wantsBox = wants.querySelector("input");
  const grid = el.querySelector(".qm-grid"), say = el.querySelector(".qm-say"), pick = el.querySelector(".qm-pick select"), keysBtn = el.querySelector(".qm-keys");
  const tell = (text, bad = false, ms = 9000) => { say.textContent = text; say.classList.toggle("bad", bad); until = Date.now() + ms; };
  const find = (phrase) => [...data.ground, ...data.space, ...data.more].find((m) => m.phrase === phrase);
  const keyText = (m) => (waiting === m.phrase ? "Press the keys…" : m.key || (setting ? "No key" : ""));
  const inside = (m) => `<span class="qm-t"><b>${esc(m.label)}</b><small>“${esc(m.phrase)}”</small></span>${keyText(m) ? `<kbd>${esc(keyText(m))}</kbd>` : ""}`;
  function draw() {
    if (!data) return;
    photo();
    const ground = picked ?? planet;
    for (const b of el.querySelectorAll(".qm-seg button")) { const on = !!b.dataset.p === ground; b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); }
    let list = ground ? data.ground : data.space;
    if (ground && nav.get()?.filling) list = [{ ...STOP, key: find(STOP.phrase)?.key }, ...list.slice(1)];
    const html = list.map((m) => `<button type="button" class="qm-b${waiting === m.phrase ? " wait" : ""}" data-say="${esc(m.phrase)}" style="--c:${markColour(m.icon)}">${markIcon(m.icon)}${inside(m)}</button>`).join("");
    if (grid.dataset.html !== html) { const had = grid.contains(document.activeElement) && document.activeElement.dataset.say; grid.dataset.html = html; grid.innerHTML = html; if (had) grid.querySelector(`[data-say="${had}"]`)?.focus(); }
    for (const b of el.querySelectorAll(".qm-foot [data-say]")) { const m = find(b.dataset.say); b.innerHTML = inside({ ...m, label: m.phrase === "undo mark" ? "Undo last mark" : m.phrase === "find the marker" ? "Find a marker" : "List over the game" }); b.classList.toggle("wait", waiting === m.phrase); }
    keysBtn.hidden = !data.can_set;
    keysBtn.textContent = setting ? "Done" : "Set keys";
    keysBtn.setAttribute("aria-pressed", String(setting));
    el.classList.toggle("setting", setting);
    el.querySelector(".qm-pick").hidden = !setting;
    landing.hidden = !data.can_set; landingBox.checked = data.ask_landing; naming.hidden = !data.can_set; namingBox.checked = data.ask_name; wants.hidden = !data.can_set; wantsBox.checked = data.ask_picture;
    if (document.activeElement !== pick) pick.value = data.pick;
    if (Date.now() > until) { say.classList.remove("bad"); say.textContent = setting ? "Click a mark, then press the keys for it. Delete takes its key away." : ""; }
  }
  // The spot just marked waits for the screenshot you take in the game; the app never presses a key there.
  const box = el.querySelector(".qm-photo"), [pic, words, no] = box.children;
  pic.addEventListener("error", () => { pic.hidden = true; });
  function photo() {
    const p = data?.photo, left = p ? Math.ceil((p.end - Date.now()) / 1000) : 0;
    box.hidden = left <= 0;
    if (box.hidden) { pic.hidden = true; pic.removeAttribute("src"); return; }
    box.classList.toggle("taken", p.taken);
    const text = photoText(p, p.name);
    if (words.textContent !== text) words.textContent = text;
    no.textContent = p.taken ? "Not this one" : "No picture";
    no.hidden = !data.can_set || !p.folder;
    const src = picture(p);
    if (p.taken && data.can_set && pic.getAttribute("src") !== src) { pic.hidden = false; pic.src = src; }
  }
  const take = (v) => { data = { ...v, can_set: v.can_set ?? data?.can_set, photo: v.photo && { ...v.photo, end: Date.now() + v.photo.left_ms } }; asking?.show(data.photo); draw(); };
  const load = async () => { const r = await fetch("/api/marks").catch(() => null); if (r?.ok) take(await r.json()); };
  const wait = (phrase) => { waiting = phrase; post("/api/marks/hold", { on: !!phrase }); draw(); };
  const setKey = async (phrase, key) => {
    const v = await post("/api/marks/key", { phrase, key });
    waiting = null;
    if (v.ok) take(v); else post("/api/marks/hold", { on: false });
    tell(v.ok ? (key ? `${key} now does “${phrase}”. The game sees the key too, so pick one it doesn't use.` : `“${phrase}” has no key now.`) : v.message, !v.ok);
    draw();
  };
  const stop = async () => { const v = await post("/api/marks/photo", {}); if (v.ok) take(v); };
  let busy = false;
  el.addEventListener("click", async (e) => {
    const b = e.target.closest("button");
    if (!b || !data) return;
    if (b.dataset.p != null) { picked = !!b.dataset.p; draw(); return; }
    if (b === no) { stop(); return; }
    if (b === keysBtn) { setting = !setting; until = 0; if (waiting) wait(null); draw(); return; }
    const phrase = b.dataset.say;
    if (!phrase) return;
    if (setting) { wait(waiting === phrase ? null : phrase); return; }
    if (busy) return;
    busy = true;
    const v = await post("/api/nav/mark", { phrase });
    busy = false;
    tell(v.message || (v.ok ? "Done." : "That didn't work."), !v.ok);
    nav.load();
    if (v.photo) askName({ ...v.photo, end: Date.now() + v.photo.left_ms }, { kind: find(phrase)?.label ?? "Spot", off: () => !data.can_set, stop });
  });
  addEventListener("keydown", (e) => {
    if (!waiting) return;
    e.preventDefault(); e.stopPropagation();
    if (e.key === "Escape") { wait(null); return; }
    if (e.key === "Delete" || e.key === "Backspace") { setKey(waiting, ""); return; }
    const k = combo(e);
    if (k && !e.repeat) setKey(waiting, k);
  }, true);
  addEventListener("blur", () => { if (waiting) wait(null); });
  pick.addEventListener("change", async () => { const v = await post("/api/marks/pick", { with: pick.value }); if (v.ok) take(v); else { tell(v.message, true); pick.value = data.pick; } });
  landingBox.addEventListener("change", async () => { const v = await post("/api/marks/landing", { on: landingBox.checked }); if (v.ok) take(v); else { landingBox.checked = data.ask_landing; tell(v.message, true); } });
  namingBox.addEventListener("change", async () => { const v = await post("/api/marks/name", { on: namingBox.checked }); if (v.ok) take(v); else { namingBox.checked = data.ask_name; tell(v.message, true); } });
  wantsBox.addEventListener("change", async () => { const v = await post("/api/marks/picture", { on: wantsBox.checked }); if (v.ok) take(v); else { wantsBox.checked = data.ask_picture; tell(v.message, true); } });
  es.addEventListener("marks", (e) => { if (data) take(JSON.parse(e.data)); });
  es.addEventListener("nav", () => setTimeout(draw, 0));
  setInterval(() => { if (!document.hidden) draw(); }, 1000);
  load();
  return { frame(f) { const p = onPlanet(f); if (p !== planet) { planet = p; picked = null; draw(); } }, summary: () => ((picked ?? planet) ? "On a planet" : "In space") };
}
