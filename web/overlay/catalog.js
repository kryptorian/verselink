// Every overlay and its options, for the Overlays page and the OBS scene editor.
export const OVERLAYS = [
  { w: "stats", size: [620, 200], layouts: true, desc: "Counters the game doesn't show: deaths, downs, jumps, distance, time, aUEC.",
    fields: [["time", "Time", 1], ["deaths", "Deaths", 1], ["downed", "Downed", 1], ["respawns", "Respawns"], ["jumps", "QT jumps", 1], ["qdist", "QT distance", 1], ["flight", "Distance flown"], ["uec", "aUEC this session"], ["hits", "Times under fire"], ["objectives", "Objectives done"]] },
  { w: "perf", size: [620, 200], layouts: true, desc: "Client FPS, server FPS, ping and VRAM. Needs Game Telemetry Debug Info on in the game.",
    fields: [["fps", "FPS", 1], ["frametime", "Frame time"], ["gpu", "GPU time"], ["server", "Server FPS", 1], ["ping", "Ping", 1], ["loss", "Packet loss"], ["vram", "VRAM", 1], ["hitches", "Server hitches"], ["shard", "Shard name (helps stream snipers)"]] },
  { w: "ship", size: [460, 210], layouts: true, desc: "Shield ring per face, hull, master mode and quantum ETA.", fields: [] },
  { w: "body", size: [780, 420], desc: "Your body and the air around you on foot, in the same seven designs as the Vitals page: health, heart rate, blood oxygen, water, food, body temperature, air, outside temperature, pressure and gravity; radiation and intoxication show when they are above 0. A card turns amber or red when it needs you, and is drawn again only when it changes, so it's one of the lightest overlays. The cards arrange themselves to fill the size you give it.",
    selects: [["design", "Design", [["first", "What needs you first"], ["dials", "Precision dials"], ["rows", "Readout rows"], ["tubes", "Liquid capsules"], ["hex", "Honeycomb"], ["trend", "Trends, last 10 minutes"], ["", "Cards, compact"]]], ["look", "Shape", [["", "Wide"], ["tall", "Tall"], ["row", "Long and low"]]], ["cards", "Cards", [["", "All"], ["main", "Most important and alerts"]]], ["live", "Heartbeat", [["", "Still"], ["1", "Moving: one dot follows it"]]]], fields: [["seat", "Also show in a seat"]] },
  { w: "trip", size: [520, 170], layouts: true, desc: "Destination, progress, ETA and distance. Only visible while you're in quantum travel (and \"Arrived\" for a few seconds); invisible the rest of the time.", fields: [["arrived", "Show \"Arrived\" for 4 seconds", 1]] },
  { w: "copilot", size: [700, 240], desc: "An original drone character that talks and shows its answers to your questions and voice commands.", fields: [["alerts", "Also show spoken alerts"], ["always", "Always show the copilot (otherwise it flies in to talk, then leaves)"], ["head", "Look: 3D hologram head that moves its mouth (instead of the drone icon)"]] },
  { w: "compass", size: [440, 190], desc: "Your saved waypoint on a heading tape: how many degrees left or right, its name, and the flight's figures: distance, speed, arrival, altitude and climb. No explanations unless you tick them. A small level mark shows whether your way goes up, level or down and how close the ground is; near the ground it turns amber, then red, with the seconds left. It follows the way you fly, because the game doesn't tell where your nose points. Turns in a ship on a planet or moon you calibrated (Exploration page); elsewhere it shows distance and degrees off course from your last two /showlocation fixes. Shows only in a ship, or in a ground vehicle on a planet or moon.", selects: [["fx", "Animations", [["", "Full: opens like a hologram, scans at each /showlocation"], ["light", "Light: just fades in and out"], ["off", "Off"]]]], fields: [["dial", "Look: round dial instead of the heading tape"], ["foot", "Also show on foot"], ["jump", "How much higher for a quantum jump, and when you are high enough", 1], ["info", "Explanations too: flight path, height advice and tips"], ["name", "Only the name and the distance, no other figures"], ["kmh", "Speed and climb in km/h instead of m/s"], ["level", "Small level mark for the dark: flying up, level or down, and how close the ground is", 1]] },
  { w: "ball", size: [270, 310], desc: "A ball around your ship with a dot for your waypoint in space. Full dot: it's in front of you. Hollow dot: it's behind you. Turn until the full dot is in the middle. The dot moves at each /showlocation, because the game doesn't tell the app where your ship points: the first two teach it your direction (fly straight, then pull up once). It goes pale when the app notices that you turned. Shows only in a ship in space with a waypoint set.", selects: [["fx", "Animations", [["", "Full: opens like a hologram, scans at each /showlocation"], ["light", "Light: just fades in and out"], ["off", "Off"]]]], fields: [] },
  { w: "aim", size: [1100, 760], desc: "Shows where to turn for a waypoint in space, over the middle of the screen. Each /showlocation is a ping: the waypoint appears where it lies from your nose, or an arrow points to it, then it fades until the next one. The game doesn't tell the app where your ship points, so it works that out from how you fly: the first two pings tell you to fly straight and to pull up once. After you turn, the marker is out of date until you ping again. The other look stays on screen: the star, planets and stations around the waypoint, to line up with the real ones. Shows only in a ship in space with a waypoint set.", selects: [["shows", "Shows", [["", "Ping: where to turn, at each /showlocation"], ["sky", "Stays: star and planets around the waypoint"]]], ["hold", "Ping fades after", [["", "20 seconds"], ["10", "10 seconds"], ["40", "40 seconds"], ["60", "1 minute"]]], ["fov", "Field of view set in the game", [["", "90"], ...[60, 65, 70, 75, 80, 85, 95, 100, 105, 110, 115, 120].map((v) => [String(v), String(v)])]], ["fx", "Animations", [["", "Full: opens like a hologram, scans at each /showlocation"], ["light", "Light: just fades in and out"], ["off", "Off"]]]], fields: [] },
  { w: "globe", size: [340, 380], desc: "Our own simple globe of the planet or moon you're on, with your saved spots, your position and the line to your waypoint. It turns as you fly, so you stay in the middle; near your waypoint or a spot it changes to a flat close-up map, north up. Spots outside the picture show small at the edge. In space with a waypoint your ship is in the middle of a disc, with the waypoint and the places you know around it (a post up: above you, a post down: below you); without a waypoint it is a star map with the line you fly along. The disc shows only in a ship. In space and on foot it comes up when you type /showlocation and fades out after 5 minutes; in a ship near a planet it stays.", fields: [["when", "Only with a waypoint set"]], selects: [["space", "In space", [["", "Your ship in the middle: where to turn"], ["map", "Star map in 3D: shows what is above or below you"], ["flat", "Star map from above"], ["rings", "Plain rings (lighter)"]]], ["range", "Places around your ship", [["", "All you know"], ["100000", "Up to 100 km"], ["1000000", "Up to 1,000 km"], ["10000000", "Up to 10,000 km"], ["100000000", "Up to 100,000 km"], ["1000000000", "Up to 1 Gm"], ["10000000000", "Up to 10 Gm"]]], ["shown", "Show it", [["", "In space and on foot: after /showlocation, then fade out"], ["near", "Always near a planet, also on foot"]]], ["view", "Map", [["", "Globe, close-up near a spot"], ["globe", "Always the globe"], ["close", "Always the close-up"]]], ["zoom", "Globe size", [["", "Fits by itself"], ["1", "Whole planet"], ["2", "2 times"], ["4", "4 times"], ["8", "8 times"], ["16", "16 times"], ["32", "32 times"]]], ["fx", "Animations", [["", "Full: opens like a hologram, scans at each /showlocation"], ["light", "Light: just fades in and out"], ["off", "Off"]]]] },
  { w: "terrain", size: [560, 390], desc: "The ground rises under your ship as you fly low (up to about 3 km over the ground), with a line for every step in height; ground you haven't flown over is a dark net. The game tells only the height straight below you, so the ground beside your line is worked out: fly back next to it and the two join into hills. It shows by itself in low flight and hides the rest of the time. Works on any planet or moon; with “Ground and water” colours it shows water in blue and bare ground in our colours for that planet: water is what you marked on the Exploration map, else ground about at sea level; to keep the ground on your Exploration map the planet has to be calibrated: type /showlocation once and every few minutes.", selects: [["fx", "Look", [["", "Full scan: light curtain, waves, ground that builds up"], ["light", "Light: no animations, least work for your PC"]]], ["col", "Colours", [["", "Blue scan"], ["ground", "Ground and water"]]], ["side", "Side view of the heights", [["", "Small, in the corner"], ["big", "Large, under the 3D view"], ["only", "Only the side view, no 3D (least work for your PC)"], ["off", "Off"]]]], fields: [] },
  { w: "marks", size: [420, 520], desc: "For one monitor: say “map terrain” (or “map space”), or press your own key for it, and a list of marks opens over the game: water, no water, island, beach, cave, ore and more on a planet, asteroids, nebula, station and more in space. Say the name or the number, or press the number keys you picked, and it closes again; it also closes by itself after 30 seconds. Set the keys on the Dashboard: Quick marks, then Set keys. Invisible the rest of the time.", fields: [] },
  { w: "mapper", size: [1100, 410], desc: "Big words over the game when you fly low and fast: each near miss, and a name for 2, 3, 5, 7, 10 and 15 in a row. When a streak of 3 or more ends, a card shows its totals, then turns over to show your session: title, points, near misses, distance flown low and area mapped. New titles and newly mapped sections show too. Invisible the rest of the time. All your numbers are on the Exploration page under Mapper; spoken call-outs are switched on there too.",
    selects: [["fx", "Animations", [["", "Full: words slam in, the card spins"], ["light", "Light: no movement, least work for the PC"]]]], fields: [] },
  { w: "roleplay", size: [600, 460], desc: "What to say to the other pilots when something happens to your ship or suit, and how to act it: report it, ask for support or give an order. Read it out yourself, or send it in your chosen voice with a press, without your numbers or place. On foot it shows your scenes with their emote, waiting for your yes.",
    selects: [["others", "Other cards", [["", "Show what else I can ask for"], ["0", "Only the card"]]], ["fx", "Animations", [["", "Full: slides in, with a time bar"], ["light", "Light: no movement"]]]], fields: [] },
  { w: "radio", size: [640, 220], desc: "Whoever speaks on your squad radio: their own picture, their name and the words. The station, and anyone without a picture, gets a voice wave. It shows for your own calls and your real voice, and for squadmates. While you hold your talk key it says whether VerseLink is listening, processing or done, or what went wrong; only you see that. If your station listens in the voice channel, it also shows who is talking there. When two others talk directly, it says so. You add your picture on the Squad page, under My character. Only you see this overlay. Invisible the rest of the time.", fields: [["words", "Show the words", 1], ["pics", "Show pictures (off: a voice wave for everybody)", 1], ["live", "Also show who talks in the voice channel (when your station listens)", 1]] },
  { w: "hail", size: [500, 440], desc: "Your squad in one small card. While your own call is open and you type /showlocation, it asks if your position may be sent. When somebody asks for support: who, what they need, who comes, and your keys to answer. Once you say that you come, their position is your waypoint and this shows how far it is. In a direct call: who you talk with, and the key that ends it. When all is quiet: your quick calls with their keys, while you hold your talk key. Set the keys on the Squad page, under My calls. Invisible the rest of the time.", selects: [["keys", "Your quick calls", [["", "Show while I hold my talk key"], ["1", "Always show when all is quiet"], ["0", "Never show"]]]], fields: [] },
  { w: "alerts", size: [700, 80], desc: "One line with the latest spoken alert.", fields: [] },
];

export const THEMES = { default: "Star Citizen style", glass: "Holo Glass", amber: "Amber Cockpit", carbon: "Tactical Carbon", nebula: "Deep Nebula" };
export const themeOptions = Object.entries(THEMES).map(([v, name]) => `<option value="${v}">${name}</option>`).join("");

/** The options of one overlay; `options` fills it in. */
export const OPTIONS = `<div class="ov-fields"></div>
    <label class="field-inline ov-layout" hidden>Layout <select><option value="grid">Grid</option><option value="line">One line</option><option value="column">Column</option></select></label>
    <label class="field-inline ov-layout ov-own-theme">Theme <select><option value="">Same as the overlay theme</option>${themeOptions}</select></label>
    <label class="check"><input type="checkbox" class="boxed" checked> Dark backing panel</label>`;

/** Fills in OPTIONS inside `card` for overlay `o`. query(): what is picked, as in the address. size(): the size that suits it. set(query): shows what was picked. */
export function options(o, card) {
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
  const layoutSel = card.querySelector(".ov-layout select");
  const themeSel = card.querySelector(".ov-own-theme select");
  card.querySelector(".ov-layout").hidden = !o.layouts;
  card.querySelector(".ov-own-theme").hidden = o.w === "mapper"; // each step of a streak has its own colour
  // Suggested OBS size for the chosen layout and number of stats shown.
  const sizeFor = () => {
    const lay = o.layouts ? layoutSel.value : "grid";
    const n = o.w === "ship" ? 4 : Math.max(1, checks.filter(([, c]) => c.checked).length);
    if (o.w === "trip") return lay === "line" ? [900, 64] : lay === "column" ? [320, 240] : o.size;
    if (o.w === "compass" || o.w === "globe") return o.w === "compass" && checks[3][1].checked ? (checks[0][1].checked ? [300, 330] : [440, 250]) : checks[0][1].checked ? [300, 290] : o.size;
    if (o.w === "body") {
      const [design, look, cards] = picks.map(([, s]) => s.value), k = cards ? 0.78 : 1, size = { tall: design ? [420, 680] : [372, 489], row: design ? [1120, 330] : [692, 263] }[look] ?? (design ? o.size : [479, 376]);
      return size.map((n) => Math.round(n * k));
    }
    if (lay === "line") return [Math.min(1920, 190 + n * 180), 70];
    if (lay === "column") return [o.w === "ship" ? 280 : 260, o.w === "ship" ? 380 : 70 + n * 52];
    if (["ship", "terrain", "aim", "ball", "marks", "mapper", "roleplay", "radio", "hail"].includes(o.w)) return o.size;
    return [620, 70 + Math.ceil(n / 3) * 62];
  };
  const query = () => {
    const p = new URLSearchParams({ w: o.w });
    if (o.layouts && layoutSel.value !== "grid") p.set("layout", layoutSel.value);
    if (o.w === "copilot") { if (checks[0][1].checked) p.set("alerts", "1"); if (checks[1][1].checked) p.set("drone", "always"); if (checks[2][1].checked) p.set("style", "head"); }
    else if (o.w === "trip") { if (!checks[0][1].checked) p.set("arrived", "0"); }
    else if (o.w === "compass") { if (checks[0][1].checked) p.set("look", "dial"); if (checks[1][1].checked) p.set("foot", "1"); if (!checks[2][1].checked) p.set("jump", "0"); if (checks[3][1].checked) p.set("info", "full"); else if (checks[4][1].checked) p.set("info", "name"); if (checks[5][1].checked) p.set("unit", "kmh"); if (!checks[6][1].checked) p.set("level", "0"); }
    else if (o.w === "globe") { if (checks[0][1].checked) p.set("when", "waypoint"); }
    else if (o.w === "body") { if (checks[0][1].checked) p.set("seat", "1"); }
    else if (o.w === "radio") { for (const [k, c] of checks) if (!c.checked) p.set(k, "0"); }
    else if (checks.length) p.set("show", checks.filter(([, c]) => c.checked).map(([k]) => k).join(","));
    for (const [key, s] of picks) if (s.value) p.set(key, s.value);
    if (!card.querySelector(".boxed").checked) p.set("box", "0");
    if (themeSel.value) p.set("theme", themeSel.value);
    return p.toString();
  };
  const set = (query) => {
    const p = new URLSearchParams(query);
    if (o.layouts) layoutSel.value = p.get("layout") ?? "grid";
    themeSel.value = p.get("theme") ?? "";
    if (themeSel.selectedIndex < 0) themeSel.value = "";
    card.querySelector(".boxed").checked = p.get("box") !== "0";
    const shown = p.get("show")?.split(",");
    const special = { copilot: { alerts: p.get("alerts") === "1", always: p.get("drone") === "always", head: p.get("style") === "head" }, trip: { arrived: p.get("arrived") !== "0" }, compass: { dial: p.get("look") === "dial", foot: p.get("foot") === "1", jump: p.get("jump") !== "0", info: p.get("info") === "full", name: p.get("info") === "name", kmh: p.get("unit") === "kmh", level: p.get("level") !== "0" }, globe: { when: p.get("when") === "waypoint" }, radio: { words: p.get("words") !== "0", pics: p.get("pics") !== "0", live: p.get("live") !== "0" } }[o.w];
    for (const [key, c] of checks) c.checked = special ? special[key] : shown ? shown.includes(key) : c.checked;
    for (const [key, s] of picks) { s.value = p.get(key) ?? ""; if (s.selectedIndex < 0) s.value = ""; }
  };
  return { query, size: sizeFor, set };
}
