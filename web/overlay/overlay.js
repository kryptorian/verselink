// Overlay builder: pick what each OBS browser source shows and copy its URL.
import { keyName } from "../keys.js";
import { TAGS } from "./names.js";
import { OVERLAYS, OPTIONS, THEMES, themeOptions, options } from "./catalog.js";
import { FOOT, seatName } from "./seats.js";
import { connectTelemetry } from "../common.js";
import { ask } from "../dialog.js";
import { setIconText, fillIcons } from "../icons.js";
fillIcons();

const $ = (id) => document.getElementById(id);
const box = $("overlays");

// Over the game (desktop app only): which overlays have their own window above the game.
let ingame = { enabled: false, editing: false, items: [] };
const ingameOn = (w) => ingame.items.some((i) => i.w === w);
async function ingamePost(action, body) {
  const r = await fetch("/api/ingame/" + action, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  if (r.ok) showIngame(await r.json());
}
function ingameAdd(w, card) {
  const [width, height] = card.dataset.size.split(",").map(Number);
  // Over the middle of the screen, where the nose of the ship is.
  // The streak alerts: at the top of it.
  const middle = w === "aim" || w === "mapper" ? { x: Math.max(0, (screen.width - width) / 2), y: w === "aim" ? Math.max(0, (screen.height - height) / 2) : 40 } : {};
  return ingamePost("add", { w, query: card.dataset.query, width, height, ...middle });
}
function showIngame(v) {
  ingame = v;
  $("ingame-on").checked = v.enabled;
  setIconText($("ingame-move"), v.editing ? "lock" : "move", v.editing ? "Lock in place" : "Move and resize");
  $("ingame-move").classList.toggle("primary", v.editing);
  $("ingame-move").disabled = !v.enabled || !v.items.length;
  $("ingame-chip").textContent = !v.enabled ? "Off" : v.editing ? "Moving: drag them" : v.items.length ? `${v.items.length} shown` : "None picked";
  if (document.activeElement !== $("ingame-key")) $("ingame-key").value = v.hotkey || "Ctrl+Shift+O";
  $("ingame-key-msg").textContent = v.hotkeyError || (v.enabled ? `Press ${v.hotkey} in game to arrange the overlays, again to go back.${document.documentElement.classList.contains("os-linux") ? "" : " The game lets go of the mouse in between, so stop your ship first."}` : "");
  $("ingame-key-msg").style.color = v.hotkeyError ? "var(--red)" : "";
  $("ingame-list").textContent = v.editing ? "Arrange them on the screen that opened, then press Done. Clicks go to the game again after that." : "";
  // Places for each ship: whose are in use, and what can be done about it.
  const own = v.profile || "", seat = v.seat || "";
  $("seat-text").textContent = own ? `In use: your places for ${seatName(own)}. What you tick and move now counts for ${own === FOOT ? "on foot" : "this ship"} only.` : seat ? `In use: the usual places. You're ${seat === FOOT ? "on foot" : `in the ${seat}`}.` : "In use: the usual places.";
  $("seat-add").hidden = !seat || !!own; $("seat-add").textContent = seat === FOOT ? "Make places for on foot" : `Make places for the ${seat}`;
  $("seat-drop").hidden = !own;
  for (const c of document.querySelectorAll(".ov-card")) {
    const cb = c.querySelector(".ov-ingame input");
    if (cb) cb.checked = ingameOn(c.dataset.w);
  }
}

// The links for OBS: one port and one short address for each overlay, whatever it shows.
let obs = await fetch("/api/obs").then((r) => r.json()).catch(() => ({ port: 8642, usual: 8642, open: true, items: {} }));
async function obsPost(action, body) {
  const r = await fetch("/api/obs/" + action, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).catch(() => null);
  const v = await r?.json().catch(() => null);
  if (r?.ok) showObs(v);
  return r?.ok ? "" : v?.error || "VerseLink doesn't answer.";
}
function showObs(v) {
  obs = v;
  for (const c of document.querySelectorAll(".ov-card")) {
    c.querySelector(".ov-url input").value = `http://127.0.0.1:${v.port}/obs/${c.dataset.w}`;
    c.dataset.long = `http://127.0.0.1:${v.port}/overlay/view.html?${c.dataset.query}`;
  }
  if (document.activeElement !== $("obs-port")) $("obs-port").value = v.port;
  $("obs-usual").hidden = v.port === v.usual;
  $("obs-taken").hidden = v.open;
  $("obs-taken").textContent = `Port ${v.port} is taken by another program or by Windows right now, so the links can't work yet. They work again by themselves once it is free. If this keeps happening, pick another port above, for example 18642, and paste the new links once.`;
}
async function setPort(port) {
  const was = obs.port, wrong = await obsPost("port", { port });
  $("obs-port-msg").textContent = wrong || (obs.port === was ? "" : "Saved. Paste the new links in OBS once; they stay like this from now on.");
  $("obs-port-msg").style.color = wrong ? "var(--red)" : "";
  $("obs-port").value = obs.port;
}
$("obs-port").addEventListener("change", () => setPort(Number($("obs-port").value)));
$("obs-usual").addEventListener("click", () => setPort(obs.usual));

for (const o of OVERLAYS) {
  [o.title, o.colour] = TAGS[o.w];
  const card = document.createElement("section");
  card.className = "card ov-card";
  card.dataset.w = o.w;
  card.style.setProperty("--tag", o.colour);
  card.innerHTML = `<div class="card-head"><span class="eyebrow"></span><span class="chip"></span></div><p class="sub"></p>${OPTIONS}
    <label class="check ov-ingame" hidden><input type="checkbox"> Show over the game (one monitor)</label>
    <div class="ov-url"><input readonly aria-label="Link for OBS"><button class="btn" type="button">Copy</button></div>
    <p class="sub ov-long">Need it twice in OBS with different options? <button type="button" class="link">Copy a link with these options fixed in it</button></p>
    ${o.w === "globe" ? `<div class="ov-where" role="group" aria-label="Preview">Preview <button type="button" class="btn on" data-s="1" aria-pressed="true">In space</button><button type="button" class="btn" data-s="" aria-pressed="false">At a planet</button><small></small></div>` : ""}
    ${["mapper", "roleplay", "radio", "hail"].includes(o.w) ? `<div class="ov-try"><button class="btn" type="button">Show an example in my overlay</button> <small>Plays once over the game and in OBS, so you can check where it sits.</small></div>` : ""}
    <div class="ov-preview"><iframe title="preview"></iframe></div>`;
  card.querySelector(".eyebrow").textContent = o.title;
  card.querySelector(".chip").textContent = `${o.size[0]} × ${o.size[1]}`;
  card.querySelector(".sub").textContent = o.desc;
  const opt = options(o, card);
  const input = card.querySelector(".ov-url input");
  const frame = card.querySelector("iframe");
  const update = () => {
    const [sw, sh] = opt.size();
    card.querySelector(".chip").textContent = `${sw} × ${sh}`;
    card.querySelector(".chip").title = "Suggested OBS browser source width × height";
    frame.style.width = `${sw}px`;
    frame.style.height = `${sh}px`;
    // Show the whole overlay at its real size if it fits, smaller if it's wider than the card.
    const fitPreview = () => {
      const pv = frame.parentElement;
      const fw = parseFloat(frame.style.width), fh = parseFloat(frame.style.height);
      const k = Math.min(1, (pv.clientWidth || fw) / fw);
      frame.style.transformOrigin = "0 0";
      frame.style.transform = k < 1 ? `scale(${k})` : "";
      pv.style.height = k < 1 ? `${Math.ceil(fh * k) + 2}px` : "";
      pv.style.overflow = k < 1 ? "hidden" : "";
      // WebKitGTK leaves a white strip in the preview where the page's text zoom is below 100 %.
      const z = parseFloat(document.documentElement.style.zoom) || 1, off = document.documentElement.classList.contains("os-linux") && z < 1 ? `${(1 - z) * 100 + 0.6}%` : "";
      frame.style.clipPath = off && `inset(0 ${off} ${off} 0)`;
    };
    requestAnimationFrame(fitPreview);
    if (!frame.dataset.fitWatch) { frame.dataset.fitWatch = "1"; addEventListener("resize", () => requestAnimationFrame(fitPreview)); }
    const p = opt.query();
    const url = `${location.origin}/overlay/view.html?${p}`;
    input.value = `http://127.0.0.1:${obs.port}/obs/${o.w}`;
    card.dataset.long = `http://127.0.0.1:${obs.port}/overlay/view.html?${p}`;
    card.dataset.query = p;
    card.dataset.size = `${sw},${sh}`;
    // Already over the game: send the new options so the window follows.
    if (ingameOn(o.w) && !card.dataset.quiet) ingameAdd(o.w, card);
    // And keep them for the link in OBS, which stays the same.
    if (!card.dataset.quiet) obsPost("options", { w: o.w, query: card.dataset.query });
    // The trip, compass and globe overlays hide themselves at times; the preview here always shows them.
    // relay=1: the preview gets its data from this page instead of opening its own stream
    // (browsers allow only 6 connections to the app, and every open stream holds one).
    const src = `${url}${["body", "trip", "compass", "globe", "terrain", "aim", "ball", "marks", "mapper", "roleplay", "radio", "hail"].includes(o.w) ? "&preview=1" : ""}${card.querySelector(".ov-where .on")?.dataset.s ? "&sample=1" : ""}&relay=1`;
    const note = card.querySelector(".ov-where small");
    if (note) note.textContent = card.querySelector(".ov-where .on").dataset.s ? "Example with made-up places. In the game it shows yours." : "Your own saved places.";
    // Reload the preview with the new address (setting src alone didn't reload it in WebView2/Chrome).
    if (frame.dataset.src !== src) {
      frame.dataset.src = src;
      if (frame.contentWindow && frame.getAttribute("src")) frame.contentWindow.location.replace(src); else frame.src = src;
    }
  };
  card.addEventListener("change", (e) => { if (!e.target.closest(".ov-ingame")) update(); });
  card.querySelector(".ov-where")?.addEventListener("click", (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    for (const x of card.querySelectorAll(".ov-where button")) { x.classList.toggle("on", x === b); x.setAttribute("aria-pressed", String(x === b)); }
    quietUpdate();
  });
  card.querySelector(".ov-try button")?.addEventListener("click", () => fetch(o.w === "radio" ? "/api/radio/face" : o.w === "hail" ? "/api/radio/hail" : `/api/${o.w}`, { method: "POST", headers: { "content-type": "application/json" }, body: o.w === "mapper" ? '{"demo":true}' : o.w === "radio" ? "{}" : o.w === "hail" ? '{"do":"example"}' : '{"show":"example"}' }).catch(() => {}));
  card.querySelector(".ov-ingame input").addEventListener("change", (e) => {
    if (e.target.checked) ingameAdd(o.w, card); else ingamePost("remove", { w: o.w, query: "" });
  });
  const copy = async (button, text) => {
    const was = button.textContent;
    try { await navigator.clipboard.writeText(text); } catch { const t = input.value; input.value = text; input.select(); document.execCommand("copy"); input.value = t; }
    if (was === "Copied") return;
    button.textContent = "Copied";
    setTimeout(() => { button.textContent = was; }, 1500);
  };
  card.querySelector(".ov-url button").onclick = (e) => copy(e.currentTarget, input.value);
  card.querySelector(".ov-long button").onclick = (e) => copy(e.currentTarget, card.dataset.long);
  const quietUpdate = () => { card.dataset.quiet = "1"; update(); delete card.dataset.quiet; };
  quietUpdate();
  // An overlay that is already over the game: show the options it has there, so changing one of
  // them (its theme, say) keeps the others.
  card.showOptions = (query) => { opt.set(query); quietUpdate(); };
  box.appendChild(card);
  if (obs.items[o.w]) card.showOptions(obs.items[o.w]);
}
showObs(obs);
// Only in the desktop app (it opens the windows).
fetch("/api/window").then((r) => r.json()).then((w) => {
  if (!w.desktop) return;
  desktop = true;
  document.querySelector(".ov-tabs .game-only").hidden = false;
  showTab();
  $("ingame-card").hidden = false;
  for (const el of document.querySelectorAll(".ov-ingame")) el.hidden = false;
  fetch("/api/ingame").then((r) => r.json()).then((v) => {
    showIngame(v);
  }).catch(() => {});
}).catch(() => {});
addEventListener("focus", () => fetch("/api/ingame").then((r) => r.json()).then(showIngame).catch(() => {}));
$("seat-add").addEventListener("click", () => ingamePost("layout", { key: ingame.seat }));
$("seat-drop").addEventListener("click", async () => { const key = ingame.profile; if (key && (await ask(`Delete the places for ${seatName(key)}? The usual places are used there again.`, { ok: "Delete", danger: true }))) ingamePost("layout", { key, remove: true }); });
$("ingame-on").addEventListener("change", () => ingamePost("enable", { on: $("ingame-on").checked }));
$("ingame-move").addEventListener("click", () => ingamePost("edit", { on: !ingame.editing }));
// Hotkey picker: click the box, press the combination (with Ctrl, Alt or Shift, or an F key).
$("ingame-key").addEventListener("focus", () => { $("ingame-key").value = "Press the keys…"; });
$("ingame-key").addEventListener("blur", () => { $("ingame-key").value = ingame.hotkey || "Ctrl+Shift+O"; });
$("ingame-key").addEventListener("keydown", (e) => {
  e.preventDefault();
  if (e.key === "Escape") { $("ingame-key").blur(); return; }
  const k = keyName(e);
  if (!k) return; // still holding modifiers
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean);
  if (!mods.length && !/^F\d/.test(k)) { $("ingame-key-msg").textContent = "Use Ctrl, Alt or Shift with it (or an F key), so normal typing never moves the overlays."; return; }
  const combo = [...mods, k].join("+");
  $("ingame-key").blur();
  ingamePost("hotkey", { key: combo });
});
$("ingame-key-reset").addEventListener("click", () => ingamePost("hotkey", { key: "" }));

// One stream for the page, passed on to every preview.
const relay = (kind, data) => { for (const f of document.querySelectorAll(".ov-preview iframe")) f.contentWindow?.postMessage({ scdash: kind, data }, location.origin); };

// The overlays' theme: the app's unless the player picks another.
const themeSelect = $("ov-theme");
themeSelect.innerHTML = `<option value="app"></option>${themeOptions}`;
function showTheme(v) {
  $("perf-note").hidden = !v.light;
  themeSelect.options[0].textContent = `Same as the app (${THEMES[v.app]})`;
  themeSelect.value = v.pick;
  relay("overlaytheme", v);
}
themeSelect.addEventListener("change", async () => {
  const r = await fetch("/api/overlay-theme", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ pick: themeSelect.value }) }).catch(() => null);
  if (r?.ok) showTheme(await r.json());
});
const es = connectTelemetry({ onFrame: (f) => relay("frame", f), onSay: (m) => relay("say", m) });
es.addEventListener("speech", (e) => relay("speech", JSON.parse(e.data)));
es.addEventListener("obs", (e) => showObs(JSON.parse(e.data)));
es.addEventListener("overlaytheme", (e) => showTheme(JSON.parse(e.data)));
// The hotkey or the tray menu can lock and unlock too.
es.addEventListener("ingame", (e) => showIngame(JSON.parse(e.data)));

// Two looks at the same list: over the game, or as single sources in OBS. The combined source is its own page (build.html).
let desktop = false;
function showTab() {
  let tab = location.hash.slice(1);
  try { if (["game", "obs"].includes(tab)) localStorage.setItem("scdash.overlayTab", tab); else tab = localStorage.getItem("scdash.overlayTab"); } catch { /* storage blocked */ }
  if (!desktop) tab = "obs"; else if (tab !== "obs") tab = "game";
  document.body.dataset.tab = tab;
  for (const a of document.querySelectorAll(".ov-tabs a")) { const on = a.hash === `#${tab}`; a.classList.toggle("on", on); if (on) a.setAttribute("aria-current", "page"); else a.removeAttribute("aria-current"); }
}
addEventListener("hashchange", showTab);
showTab();
