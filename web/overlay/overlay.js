// Overlay builder: pick what each OBS browser source shows and copy its URL.
import { keyName } from "../keys.js";
import { TAGS } from "./names.js";
import { connectTelemetry } from "../common.js";
import { setIconText, fillIcons } from "../icons.js";
fillIcons();

const OVERLAYS = [
  { w: "stats", size: [620, 200], layouts: true, desc: "Counters the game doesn't show: deaths, downs, jumps, distance, time, aUEC.",
    fields: [["time", "Time", 1], ["deaths", "Deaths", 1], ["downed", "Downed", 1], ["respawns", "Respawns"], ["jumps", "QT jumps", 1], ["qdist", "QT distance", 1], ["flight", "Distance flown"], ["uec", "aUEC this session"], ["hits", "Times under fire"], ["objectives", "Objectives done"]] },
  { w: "perf", size: [620, 200], layouts: true, desc: "Client FPS, server FPS, ping and VRAM. Needs Game Telemetry Debug Info on in the game.",
    fields: [["fps", "FPS", 1], ["frametime", "Frame time"], ["gpu", "GPU time"], ["server", "Server FPS", 1], ["ping", "Ping", 1], ["loss", "Packet loss"], ["vram", "VRAM", 1], ["hitches", "Server hitches"], ["shard", "Shard name (helps stream snipers)"]] },
  { w: "ship", size: [460, 210], layouts: true, desc: "Shield ring per face, hull, master mode and quantum ETA.", fields: [] },
  { w: "body", size: [780, 420], desc: "Your body and the air around you on foot, in the same seven designs as the Vitals page: health, heart rate, blood oxygen, water, food, body temperature, air, outside temperature, pressure and gravity; radiation and intoxication show when they are above 0. A card turns amber or red when it needs you, and is drawn again only when it changes, so it's one of the lightest overlays. The cards arrange themselves to fill the size you give it.",
    selects: [["design", "Design", [["first", "What needs you first"], ["dials", "Precision dials"], ["rows", "Readout rows"], ["tubes", "Liquid capsules"], ["hex", "Honeycomb"], ["trend", "Trends, last 10 minutes"], ["", "Cards, compact"]]], ["look", "Shape", [["", "Wide"], ["tall", "Tall"], ["row", "Long and low"]]], ["cards", "Cards", [["", "All"], ["main", "Most important and alerts"]]], ["live", "Heartbeat", [["", "Still"], ["1", "Moving: one dot follows it"]]]], fields: [["seat", "Also show in a seat"]] },
  { w: "trip", size: [520, 170], layouts: true, desc: "Destination, progress, ETA and distance. Only visible while you're in quantum travel (and \"Arrived\" for a few seconds); invisible the rest of the time.", fields: [["arrived", "Show \"Arrived\" for 4 seconds", 1]] },
  { w: "copilot", size: [700, 240], desc: "An original drone character that talks and shows its answers to your questions and voice commands.", fields: [["alerts", "Also show spoken alerts"], ["always", "Always show the copilot (otherwise it flies in to talk, then leaves)"], ["head", "Look: 3D hologram head that moves its mouth (instead of the drone icon)"]] },
  { w: "compass", size: [440, 250], desc: "Your saved waypoint on a heading tape: how many degrees left or right, distance, speed and arrival time. Turns in a ship on a planet or moon you calibrated (Exploration page); elsewhere it shows distance and degrees off course from your last two /showlocation fixes. Shows only in a ship, or in a ground vehicle on a planet or moon.", selects: [["fx", "Animations", [["", "Full: opens like a hologram, scans at each /showlocation"], ["light", "Light: just fades in and out"], ["off", "Off"]]]], fields: [["dial", "Look: round dial instead of the heading tape"], ["foot", "Also show on foot"]] },
  { w: "ball", size: [270, 310], desc: "A ball around your ship with a dot for your waypoint in space. Full dot: it's in front of you. Hollow dot: it's behind you. Turn until the full dot is in the middle. The dot moves at each /showlocation, because the game doesn't tell the app where your ship points: the first two teach it your direction (fly straight, then pull up once). It goes pale when the app notices that you turned. Shows only in a ship in space with a waypoint set.", selects: [["fx", "Animations", [["", "Full: opens like a hologram, scans at each /showlocation"], ["light", "Light: just fades in and out"], ["off", "Off"]]]], fields: [] },
  { w: "aim", size: [1100, 760], desc: "Shows where to turn for a waypoint in space, over the middle of the screen. Each /showlocation is a ping: the waypoint appears where it lies from your nose, or an arrow points to it, then it fades until the next one. The game doesn't tell the app where your ship points, so it works that out from how you fly: the first two pings tell you to fly straight and to pull up once. After you turn, the marker is out of date until you ping again. The other look stays on screen: the star, planets and stations around the waypoint, to line up with the real ones. Shows only in a ship in space with a waypoint set.", selects: [["shows", "Shows", [["", "Ping: where to turn, at each /showlocation"], ["sky", "Stays: star and planets around the waypoint"]]], ["hold", "Ping fades after", [["", "20 seconds"], ["10", "10 seconds"], ["40", "40 seconds"], ["60", "1 minute"]]], ["fov", "Field of view set in the game", [["", "90"], ...[60, 65, 70, 75, 80, 85, 95, 100, 105, 110, 115, 120].map((v) => [String(v), String(v)])]], ["fx", "Animations", [["", "Full: opens like a hologram, scans at each /showlocation"], ["light", "Light: just fades in and out"], ["off", "Off"]]]], fields: [] },
  { w: "globe", size: [340, 380], desc: "Our own simple globe of the planet or moon you're on, with your saved spots, your position and the line to your waypoint. It turns as you fly, so you stay in the middle; near your waypoint or a spot it changes to a flat close-up map, north up. Spots outside the picture show small at the edge. In space with a waypoint your ship is in the middle of a disc, with the waypoint and the places you know around it (a post up: above you, a post down: below you); without a waypoint it is a star map with the line you fly along. The disc shows only in a ship. In space and on foot it comes up when you type /showlocation and fades out after 5 minutes; in a ship near a planet it stays.", fields: [["when", "Only with a waypoint set"]], selects: [["space", "In space", [["", "Your ship in the middle: where to turn"], ["map", "Star map in 3D: shows what is above or below you"], ["flat", "Star map from above"], ["rings", "Plain rings (lighter)"]]], ["range", "Places around your ship", [["", "All you know"], ["100000", "Up to 100 km"], ["1000000", "Up to 1,000 km"], ["10000000", "Up to 10,000 km"], ["100000000", "Up to 100,000 km"], ["1000000000", "Up to 1 Gm"], ["10000000000", "Up to 10 Gm"]]], ["shown", "Show it", [["", "In space and on foot: after /showlocation, then fade out"], ["near", "Always near a planet, also on foot"]]], ["view", "Map", [["", "Globe, close-up near a spot"], ["globe", "Always the globe"], ["close", "Always the close-up"]]], ["zoom", "Globe size", [["", "Fits by itself"], ["1", "Whole planet"], ["2", "2 times"], ["4", "4 times"], ["8", "8 times"], ["16", "16 times"], ["32", "32 times"]]], ["fx", "Animations", [["", "Full: opens like a hologram, scans at each /showlocation"], ["light", "Light: just fades in and out"], ["off", "Off"]]]] },
  { w: "terrain", size: [560, 390], desc: "The ground rises under your ship as you fly low (up to about 3 km over the ground), with a line for every step in height; ground you haven't flown over is a dark net. The game tells only the height straight below you, so the ground beside your line is worked out: fly back next to it and the two join into hills. It shows by itself in low flight and hides the rest of the time. Works on any planet or moon; with “Ground and water” colours it shows water in blue and bare ground in our colours for that planet: water is what you marked on the Exploration map, else ground about at sea level; to keep the ground on your Exploration map the planet has to be calibrated: type /showlocation once and every few minutes.", selects: [["fx", "Look", [["", "Full scan: light curtain, waves, ground that builds up"], ["light", "Light: no animations, least work for your PC"]]], ["col", "Colours", [["", "Blue scan"], ["ground", "Ground and water"]]], ["side", "Side view of the heights", [["", "Small, in the corner"], ["big", "Large, under the 3D view"], ["only", "Only the side view, no 3D (least work for your PC)"], ["off", "Off"]]]], fields: [] },
  { w: "marks", size: [420, 520], desc: "For one monitor: say “map terrain” (or “map space”), or press your own key for it, and a list of marks opens over the game: water, no water, island, beach, cave, ore and more on a planet, asteroids, nebula, station and more in space. Say the name or the number, or press the number keys you picked, and it closes again; it also closes by itself after 30 seconds. Set the keys on the Dashboard: Quick marks, then Set keys. Invisible the rest of the time.", fields: [] },
  { w: "mapper", size: [1100, 410], desc: "Big words over the game when you fly low and fast: each near miss, and a name for 2, 3, 5, 7, 10 and 15 in a row. When a streak of 3 or more ends, a card shows its totals, then turns over to show your session: title, points, near misses, distance flown low and area mapped. New titles and newly mapped sections show too. Invisible the rest of the time. All your numbers are on the Exploration page under Mapper; spoken call-outs are switched on there too.",
    selects: [["fx", "Animations", [["", "Full: words slam in, the card spins"], ["light", "Light: no movement, least work for the PC"]]]], fields: [] },
  { w: "roleplay", size: [600, 460], desc: "What to say to the other pilots when something happens to your ship or suit, and how to act it: report it, ask for support or give an order. You read it out yourself; nothing is sent to anyone. Say “report card”, “support card” or “order card” for another kind, “another line” for other words, and “close card” to put it away. Set your callsign and character on the Squad page, under My character, and switch it on there. Invisible the rest of the time.",
    selects: [["others", "Other cards", [["", "Show what else I can ask for"], ["0", "Only the card"]]], ["fx", "Animations", [["", "Full: slides in, with a time bar"], ["light", "Light: no movement"]]]], fields: [] },
  { w: "radio", size: [640, 220], desc: "Whoever speaks on your squad radio: their own picture, their name and the words. The station, and anyone without a picture, gets a voice wave. It shows for your own calls and your real voice, and for squadmates. While you hold your talk key it says whether VerseLink is listening, processing or done, or what went wrong; only you see that. If your station listens in the voice channel, it also shows who is talking there. When two others talk directly, it says so. You add your picture on the Squad page, under My character. Only you see this overlay. Invisible the rest of the time.", fields: [["words", "Show the words", 1], ["pics", "Show pictures (off: a voice wave for everybody)", 1], ["live", "Also show who talks in the voice channel (when your station listens)", 1]] },
  { w: "hail", size: [500, 440], desc: "Your squad in one small card. When somebody asks for support: who, what they need, who comes, and your keys to answer. Once you say that you come, their position is your waypoint and this shows how far it is. In a direct call: who you talk with, and the key that ends it. When all is quiet: your quick calls with their keys, while you hold your talk key. Set the keys on the Squad page, under My calls. Invisible the rest of the time.", selects: [["keys", "Your quick calls", [["", "Show while I hold my talk key"], ["1", "Always show when all is quiet"], ["0", "Never show"]]]], fields: [] },
  { w: "alerts", size: [700, 80], desc: "One line with the latest spoken alert.", fields: [] },
];

const THEMES = { default: "Star Citizen style", glass: "Holo Glass", amber: "Amber Cockpit", carbon: "Tactical Carbon", nebula: "Deep Nebula" };
const themeOptions = Object.entries(THEMES).map(([v, name]) => `<option value="${v}">${name}</option>`).join("");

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
  for (const c of document.querySelectorAll(".ov-card")) {
    const cb = c.querySelector(".ov-ingame input");
    if (cb) cb.checked = ingameOn(c.dataset.w);
  }
}

for (const o of OVERLAYS) {
  [o.title, o.colour] = TAGS[o.w];
  const card = document.createElement("section");
  card.className = "card ov-card";
  card.dataset.w = o.w;
  card.style.setProperty("--tag", o.colour);
  card.innerHTML = `<div class="card-head"><span class="eyebrow"></span><span class="chip"></span></div><p class="sub"></p><div class="ov-fields"></div>
    <label class="field-inline ov-layout" hidden>Layout <select><option value="grid">Grid</option><option value="line">One line</option><option value="column">Column</option></select></label>
    <label class="field-inline ov-layout ov-own-theme">Theme <select><option value="">Same as the overlay theme</option>${themeOptions}</select></label>
    <label class="check"><input type="checkbox" class="boxed" checked> Dark backing panel</label>
    <label class="check ov-ingame" hidden><input type="checkbox"> Show over the game (one monitor)</label>
    <div class="ov-url"><input readonly><button class="btn" type="button">Copy</button></div>
    ${o.w === "globe" ? `<div class="ov-where" role="group" aria-label="Preview">Preview <button type="button" class="btn on" data-s="1" aria-pressed="true">In space</button><button type="button" class="btn" data-s="" aria-pressed="false">At a planet</button><small></small></div>` : ""}
    ${["mapper", "roleplay", "radio", "hail"].includes(o.w) ? `<div class="ov-try"><button class="btn" type="button">Show an example in my overlay</button> <small>Plays once over the game and in OBS, so you can check where it sits.</small></div>` : ""}
    <div class="ov-preview"><iframe title="preview"></iframe></div>`;
  card.querySelector(".eyebrow").textContent = o.title;
  card.querySelector(".chip").textContent = `${o.size[0]} × ${o.size[1]}`;
  card.querySelector(".sub").textContent = o.desc;
  const fields = card.querySelector(".ov-fields");
  const checks = o.fields.map(([key, label, def]) => {
    const l = document.createElement("label");
    l.className = "check";
    l.innerHTML = "<input type=checkbox> <span></span>";
    l.querySelector("span").textContent = label;
    l.querySelector("input").checked = !!def;
    fields.appendChild(l);
    return [key, l.querySelector("input")];
  });
  const picks = (o.selects ?? []).map(([key, label, opts]) => {
    const l = document.createElement("label");
    l.className = "field-inline";
    l.innerHTML = `${label} <select>${opts.map(([v, t]) => `<option value="${v}">${t}</option>`).join("")}</select>`;
    fields.appendChild(l);
    return [key, l.querySelector("select")];
  });
  const input = card.querySelector(".ov-url input");
  const frame = card.querySelector("iframe");
  const layoutSel = card.querySelector(".ov-layout select");
  const themeSel = card.querySelector(".ov-own-theme select");
  card.querySelector(".ov-layout").hidden = !o.layouts;
  card.querySelector(".ov-own-theme").hidden = o.w === "mapper"; // each step of a streak has its own colour
  // Suggested OBS size for the chosen layout and number of stats shown.
  const sizeFor = () => {
    const lay = o.layouts ? layoutSel.value : "grid";
    const n = o.w === "ship" ? 4 : Math.max(1, checks.filter(([, c]) => c.checked).length);
    if (o.w === "trip") return lay === "line" ? [900, 64] : lay === "column" ? [320, 240] : o.size;
    if (o.w === "compass" || o.w === "globe") return o.w === "compass" && checks[0][1].checked ? [300, 330] : o.size;
    if (o.w === "body") {
      const [design, look, cards] = picks.map(([, s]) => s.value), k = cards ? 0.78 : 1, size = { tall: design ? [420, 680] : [372, 489], row: design ? [1120, 330] : [692, 263] }[look] ?? (design ? o.size : [479, 376]);
      return size.map((n) => Math.round(n * k));
    }
    if (lay === "line") return [Math.min(1920, 190 + n * 180), 70];
    if (lay === "column") return [o.w === "ship" ? 280 : 260, o.w === "ship" ? 380 : 70 + n * 52];
    if (["ship", "terrain", "aim", "ball", "marks", "mapper", "roleplay", "radio", "hail"].includes(o.w)) return o.size;
    return [620, 70 + Math.ceil(n / 3) * 62];
  };
  const update = () => {
    const [sw, sh] = sizeFor();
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
    const p = new URLSearchParams({ w: o.w });
    if (o.layouts && layoutSel.value !== "grid") p.set("layout", layoutSel.value);
    if (o.w === "copilot") { if (checks[0][1].checked) p.set("alerts", "1"); if (checks[1][1].checked) p.set("drone", "always"); if (checks[2][1].checked) p.set("style", "head"); }
    else if (o.w === "trip") { if (!checks[0][1].checked) p.set("arrived", "0"); }
    else if (o.w === "compass") { if (checks[0][1].checked) p.set("look", "dial"); if (checks[1][1].checked) p.set("foot", "1"); }
    else if (o.w === "globe") { if (checks[0][1].checked) p.set("when", "waypoint"); }
    else if (o.w === "body") { if (checks[0][1].checked) p.set("seat", "1"); }
    else if (o.w === "radio") { for (const [k, c] of checks) if (!c.checked) p.set(k, "0"); }
    else if (checks.length) p.set("show", checks.filter(([, c]) => c.checked).map(([k]) => k).join(","));
    for (const [key, s] of picks) if (s.value) p.set(key, s.value);
    if (!card.querySelector(".boxed").checked) p.set("box", "0");
    if (themeSel.value) p.set("theme", themeSel.value);
    const url = `${location.origin}/overlay/view.html?${p}`;
    input.value = url;
    card.dataset.query = p.toString();
    card.dataset.size = `${sw},${sh}`;
    // Already over the game: send the new options so the window follows.
    if (ingameOn(o.w) && !card.dataset.quiet) ingameAdd(o.w, card);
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
  card.querySelector(".ov-url button").onclick = async () => {
    input.select();
    try { await navigator.clipboard.writeText(input.value); } catch { document.execCommand("copy"); }
    card.querySelector(".ov-url button").textContent = "Copied";
    setTimeout(() => { card.querySelector(".ov-url button").textContent = "Copy"; }, 1500);
  };
  const quietUpdate = () => { card.dataset.quiet = "1"; update(); delete card.dataset.quiet; };
  quietUpdate();
  // An overlay that is already over the game: show the options it has there, so changing one of
  // them (its theme, say) keeps the others.
  card.showOptions = (query) => {
    const p = new URLSearchParams(query);
    if (o.layouts) layoutSel.value = p.get("layout") ?? "grid";
    themeSel.value = p.get("theme") ?? "";
    if (themeSel.selectedIndex < 0) themeSel.value = "";
    card.querySelector(".boxed").checked = p.get("box") !== "0";
    const shown = p.get("show")?.split(",");
    const special = { copilot: { alerts: p.get("alerts") === "1", always: p.get("drone") === "always", head: p.get("style") === "head" }, trip: { arrived: p.get("arrived") !== "0" }, compass: { dial: p.get("look") === "dial", foot: p.get("foot") === "1" }, globe: { when: p.get("when") === "waypoint" }, radio: { words: p.get("words") !== "0", pics: p.get("pics") !== "0", live: p.get("live") !== "0" } }[o.w];
    for (const [key, c] of checks) c.checked = special ? special[key] : shown ? shown.includes(key) : c.checked;
    for (const [key, s] of picks) { s.value = p.get(key) ?? ""; if (s.selectedIndex < 0) s.value = ""; }
    quietUpdate();
  };
  box.appendChild(card);
}
// Only in the desktop app (it opens the windows).
fetch("/api/window").then((r) => r.json()).then((w) => {
  if (!w.desktop) return;
  $("ingame-card").hidden = false;
  for (const el of document.querySelectorAll(".ov-ingame")) el.hidden = false;
  fetch("/api/ingame").then((r) => r.json()).then((v) => {
    for (const i of v.items) document.querySelector(`.ov-card[data-w="${i.w}"]`)?.showOptions(i.query);
    showIngame(v);
  }).catch(() => {});
}).catch(() => {});
addEventListener("focus", () => fetch("/api/ingame").then((r) => r.json()).then(showIngame).catch(() => {}));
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
es.addEventListener("overlaytheme", (e) => showTheme(JSON.parse(e.data)));
// The hotkey or the tray menu can lock and unlock too.
es.addEventListener("ingame", (e) => showIngame(JSON.parse(e.data)));
