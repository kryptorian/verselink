// One OBS overlay, chosen by the URL: ?w=stats | perf | ship | body | trip | copilot | alerts | compass | globe | terrain | aim
// Shows only this player's own data, from the app on this PC.
import { span } from "../when.js";
import { TAGS, FORM } from "./names.js";
import { overlayFx } from "./fx.js";
const q = new URLSearchParams(location.search);
const W = q.get("w") ?? "stats";
const SHOW = (q.get("show") ?? "").split(",").filter(Boolean);
const root = document.getElementById("root");
// On the arranging screen (board.js): one example that stands still, in a frame of its real size.
const BOARD = q.get("board") === "1";
document.documentElement.classList.toggle("over-game", BOARD || q.get("ingame") === "1");
// Performance Mode (Settings): every overlay uses its light version. The app says so with the theme; the
// last word is remembered here, and a change loads the overlay again.
const PERF = (() => { try { return localStorage.getItem("scdash.overlayPerf") === "1"; } catch { return false; } })();
document.documentElement.classList.toggle("perf", PERF);
function sharedPerf(on) {
  if (typeof on !== "boolean" || on === PERF) return;
  try { localStorage.setItem("scdash.overlayPerf", on ? "1" : "0"); if (localStorage.getItem("scdash.overlayPerf") !== (on ? "1" : "0")) return; } catch { return; }
  location.reload();
}
const FX = ["light", "off"].includes(q.get("fx")) ? q.get("fx") : PERF ? "light" : "full"; // compass, globe, ball, aim: how they move (fx.js)
document.body.classList.toggle("box", q.get("box") !== "0");
// Layout: grid (default), line (everything in one row) or column (one stat under another).
const LAYOUT = ["line", "column"].includes(q.get("layout")) ? q.get("layout") : "grid";
document.body.classList.add(`layout-${LAYOUT}`);
if (q.get("accent")) document.documentElement.style.setProperty("--accent", `#${q.get("accent").replace(/[^0-9a-f]/gi, "").slice(0, 6)}`);
// Colour theme: the app's (or the player's pick on the Overlays page), unless this overlay has its
// own: ?theme=glass | amber | carbon | nebula | default. The last one is remembered, so an overlay
// doesn't flash in another look while it loads.
const THEMES = ["glass", "amber", "carbon", "nebula"];
const OWN_THEME = [...THEMES, "default"].includes(q.get("theme")) ? q.get("theme") : null;
let themeChanged = () => {};
function setTheme(t) {
  const html = document.documentElement;
  if (THEMES.includes(t)) html.dataset.theme = t; else delete html.dataset.theme;
  themeChanged();
}
function sharedTheme(v) {
  sharedPerf(v?.light);
  if (OWN_THEME || !v?.theme) return;
  try { localStorage.setItem("scdash.overlayTheme", v.theme); } catch { /* storage blocked */ }
  setTheme(v.theme);
  tint(v.colour);
}
// The colour linked to the ship you're in (Engineering page). ?accent= in the URL keeps its own.
function tint(c) {
  window.scdashTint?.(c);
  try { if (c) localStorage.setItem("scdash.overlayTint", c); else localStorage.removeItem("scdash.overlayTint"); } catch { /* storage blocked */ }
  themeChanged();
}
try { setTheme(OWN_THEME ?? localStorage.getItem("scdash.overlayTheme")); } catch { setTheme(OWN_THEME); }
if (!OWN_THEME) try { window.scdashTint?.(localStorage.getItem("scdash.overlayTint")); } catch { /* storage blocked */ }
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
const num = (n) => Math.round(n).toLocaleString();
const km = (k) => (k >= 1e6 ? `${(k / 1e6).toFixed(1)}M km` : k >= 1e4 ? `${Math.round(k / 1e3)}k km` : `${num(k)} km`);
const dur = (s) => { s = Math.round(s); const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60); return h ? `${h}h ${String(m).padStart(2, "0")}m` : `${m}m ${String(s % 60).padStart(2, "0")}s`; };

function statPanel(title, defs) {
  const keys = SHOW.length ? defs.filter((d) => SHOW.includes(d.key)) : defs.filter((d) => d.def);
  const panel = el("div", "panel");
  if (q.get("title") !== "0") panel.appendChild(el("div", "title", q.get("label") ?? title));
  const grid = el("div", "grid");
  grid.style.setProperty("--cols", LAYOUT === "column" ? 1 : q.get("cols") ?? Math.min(3, keys.length));
  const cells = keys.map((d) => { const c = el("div", "stat"); c.append(el("span", null, d.label), el("b", null, "—")); grid.appendChild(c); return { d, c, b: c.querySelector("b") }; });
  panel.appendChild(grid);
  root.appendChild(panel);
  return (src) => {
    for (const { d, c, b } of cells) {
      const v = d.get(src);
      const text = v == null ? "—" : String(v);
      if (b.textContent !== text) { if (d.bump && b.textContent !== "—") { b.classList.remove("bump"); void b.offsetWidth; b.classList.add("bump"); } b.textContent = text; }
      c.className = `stat ${d.cls?.(src) ?? ""}`;
    }
  };
}

function stream(handlers) {
  handlers.overlaytheme = sharedTheme;
  // In the Overlays page preview, the page passes its own stream on (see overlay.js).
  if (q.get("relay") === "1" && window.parent !== window) {
    addEventListener("message", (e) => {
      if (e.origin !== location.origin || !e.data?.scdash) return;
      handlers[e.data.scdash]?.(e.data.data);
    });
    return;
  }
  const take = (kind, data) => handlers[kind]?.(JSON.parse(data));
  if (!navigator.locks || !window.BroadcastChannel) { listen(take); return; }
  // One overlay listens to the app and passes everything on to the others. Browsers allow only
  // 6 open connections to one address: with a stream each, many overlays would use them all up
  // and the rest (the stats, the hologram head's points) would never load. When the listening
  // overlay closes, the next one takes over.
  const others = new BroadcastChannel("scdash-overlays");
  others.onmessage = (e) => { if (e.data.kind) take(e.data.kind, e.data.data); };
  others.postMessage({ hello: true });
  navigator.locks.request("scdash-overlay-stream", () => {
    const last = new Map();
    others.onmessage = (e) => { if (e.data.hello) for (const [kind, data] of last) others.postMessage({ kind, data }); };
    listen((kind, data) => {
      if (kind === "frame" || kind === "overlaytheme") last.set(kind, data); // for overlays opened later
      others.postMessage({ kind, data });
      take(kind, data);
    });
    return new Promise(() => {}); // held until this page closes
  });
}

function listen(take) {
  const es = new EventSource("/api/stream");
  for (const kind of ["frame", "say", "speech", "overlaytheme", "nav", "sky", "explored", "marks", "mapper", "roleplay", "radio_speaker", "radio_talk", "hail"]) es.addEventListener(kind, (e) => take(kind, e.data));
}

if (W === "stats") {
  const update = statPanel("Session", [
    { key: "time", label: "Time", def: true, get: (s) => s && dur((s.endedMs - s.startedMs) / 1000) },
    { key: "deaths", label: "Deaths", def: true, bump: true, get: (s) => s?.deaths, cls: (s) => (s?.deaths ? "bad" : "") },
    { key: "downed", label: "Downed", def: true, bump: true, get: (s) => s?.downed },
    { key: "respawns", label: "Respawns", bump: true, get: (s) => s?.respawns },
    { key: "jumps", label: "QT jumps", def: true, bump: true, get: (s) => s?.jumps.length },
    { key: "qdist", label: "QT distance", def: true, get: (s) => s && km(s.quantumKm) },
    { key: "flight", label: "Flown", get: (s) => s && km(s.flightKm) },
    { key: "uec", label: "aUEC", get: (s) => (s?.uecEnd != null && s?.uecStart != null ? `${s.uecEnd - s.uecStart >= 0 ? "+" : ""}${num(s.uecEnd - s.uecStart)}` : null), cls: (s) => (s?.uecEnd > s?.uecStart ? "good" : "") },
    { key: "hits", label: "Under fire", bump: true, get: (s) => s?.hitEpisodes },
    { key: "objectives", label: "Objectives", bump: true, get: (s) => s?.objectivesDone },
  ]);
  const poll = async () => {
    try {
      update(await (await fetch("/api/session")).json());
      sharedTheme(await (await fetch("/api/overlay-theme")).json());
    } catch { /* app restarting */ }
  };
  poll();
  setInterval(poll, 2000);
} else if (W === "perf") {
  const d = (f) => f?.game?.debug;
  const update = statPanel("Performance", [
    { key: "fps", label: "FPS", def: true, get: (f) => d(f) && Math.round(d(f).fps), cls: (f) => (d(f)?.fps < 30 ? "bad" : d(f)?.fps < 50 ? "warn" : "") },
    { key: "frametime", label: "Frame", get: (f) => d(f) && `${d(f).frame_time_ms.toFixed(1)} ms` },
    { key: "gpu", label: "GPU", get: (f) => d(f)?.gpu_ms != null && `${d(f).gpu_ms.toFixed(1)} ms` },
    { key: "server", label: "Server FPS", def: true, get: (f) => d(f)?.server && Math.round(d(f).server.fps), cls: (f) => (d(f)?.server?.fps < 10 ? "bad" : d(f)?.server?.fps < 20 ? "warn" : "") },
    { key: "ping", label: "Ping", def: true, get: (f) => d(f)?.network && `${Math.round(d(f).network.ping_ms)} ms`, cls: (f) => (d(f)?.network?.ping_ms > 150 ? "bad" : d(f)?.network?.ping_ms > 80 ? "warn" : "") },
    { key: "loss", label: "Loss", get: (f) => d(f)?.network && `${d(f).network.packet_loss_percent.toFixed(1)}%` },
    { key: "vram", label: "VRAM", def: true, get: (f) => d(f)?.vram && `${(d(f).vram.used_mb / 1024).toFixed(1)}/${(d(f).vram.budget_mb / 1024).toFixed(0)} GB` },
    { key: "hitches", label: "Srv hitches", get: (f) => d(f)?.server?.hitch_count },
    // Off unless asked for by name: showing the shard on stream helps stream snipers find you.
    { key: "shard", label: "Shard", get: (f) => d(f)?.shard_name ?? null },
  ]);
  stream({ frame: update });
} else if (W === "ship") {
  const panel = el("div", "panel");
  panel.appendChild(el("div", "title", q.get("label") ?? "Ship"));
  const row = el("div", "row");
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 100 100");
  svg.classList.add("ring");
  svg.innerHTML = '<circle class="bg" cx="50" cy="50" r="40"/><g class="arcs"></g><text x="50" y="57" text-anchor="middle">—</text>';
  const grid = el("div", "grid");
  grid.style.setProperty("--cols", LAYOUT === "column" ? 1 : 2);
  const cell = (label) => { const c = el("div", "stat"); c.append(el("span", null, label), el("b", null, "—")); grid.appendChild(c); return c; };
  const name = cell("Ship"), hull = cell("Hull"), mode = cell("Mode"), eta = cell("QT ETA");
  name.classList.add("span");
  panel.classList.add("ship-panel");
  row.append(svg, grid);
  panel.appendChild(row);
  root.appendChild(panel);
  const color = (h) => (h > 0.6 ? "var(--accent)" : h > 0.3 ? "var(--warn)" : "var(--bad)");
  stream({ frame: (f) => {
    const v = f.vehicle?.state;
    name.querySelector("b").textContent = v?.name ?? "On foot";
    name.className = "stat span";
    hull.querySelector("b").textContent = v?.health != null ? `${Math.round(v.health * 100)}%` : "—";
    hull.className = `stat ${v?.health < 0.3 ? "bad" : v?.health < 0.6 ? "warn" : ""}`;
    mode.querySelector("b").textContent = v?.master_mode?.mode?.replace("VEHICLE_MASTER_MODE_", "").replace("NAVIGATION", "NAV").replace("QUANTUM", "QT") ?? "—";
    const qt = v?.quantum_travel;
    eta.querySelector("b").textContent = qt?.state === "QUANTUM_TRAVEL_STATE_TRAVELING" && qt.eta_seconds != null ? dur(qt.eta_seconds) : "—";
    const faces = v?.shields?.faces?.length ? v.shields.faces : v?.shields ? [v.shields.level] : [];
    const g = svg.querySelector(".arcs");
    g.innerHTML = "";
    const n = faces.length, gap = n > 1 ? 10 : 0, C = 2 * Math.PI * 40;
    // Faces in the game's order (front, back, left, right) drawn at top, bottom, left, right.
    const centre = n === 4 ? [0, 180, 270, 90] : n === 2 ? [0, 180] : [0];
    const span = n ? 360 / n : 0;
    faces.forEach((h, i) => {
      const c = document.createElementNS(ns, "circle");
      c.setAttribute("class", "arc"); c.setAttribute("cx", 50); c.setAttribute("cy", 50); c.setAttribute("r", 40);
      const len = ((span - gap) / 360) * C * Math.max(0.02, Math.min(1, h));
      c.setAttribute("stroke-dasharray", `${len} ${C}`);
      c.setAttribute("transform", `rotate(${centre[i] - 90 - (span - gap) / 2} 50 50)`);
      c.style.stroke = color(h);
      g.appendChild(c);
    });
    svg.querySelector("text").textContent = v?.shields ? `${Math.round((v.shields.level ?? 0) * 100)}%` : "—";
  } });
} else if (W === "body") {
  // Your body and the air around you, only on foot (or always, ?seat=1), in one of the designs (?design=), as big as
  // the window allows. A still heartbeat, or a moving one (?live=1).
  const [{ BodyCards }, { SAMPLE }] = await Promise.all([import("../bodycards.js"), import("../bodymodel.js")]);
  const panel = el("div", "panel body-ov");
  root.appendChild(panel);
  const scan = new BodyCards(panel, { design: q.get("design") || "scan", main: q.get("cards") === "main", live: q.get("live") === "1", still: BOARD, size: () => [Math.max(120, innerWidth - 52), Math.max(90, innerHeight - 42)], off: q.has("off") ? () => q.get("off").split(",") : () => ["rad", "tox"] });
  addEventListener("resize", () => scan.again());
  if (q.get("preview") === "1") scan.update(SAMPLE);
  else {
    const walking = (f) => /_(ON_FOOT|EVA)$/.test(f.actor?.state?.locomotion ?? "") || !f.vehicle?.state;
    let frameAt = 0, seenAt = 0;
    panel.hidden = true;
    stream({ frame: (f) => {
      const now = Date.now(), v = f.actor?.vitals, yes = !!v?.health?.max && (q.get("seat") === "1" || walking(f));
      frameAt = now;
      if (yes) seenAt = now;
      // A seat change can flicker for a moment, so it goes away after a second.
      const show = yes || (!panel.hidden && now - seenAt < 1000);
      if (panel.hidden === show) panel.hidden = !show;
      if (yes) scan.update(f);
    } });
    setInterval(() => { if (Date.now() - frameAt > 5000 && !panel.hidden) panel.hidden = true; }, 1000);
  }
} else if (W === "trip") {
  // Quantum trip: shown only while travelling (and "Arrived" for a few seconds), hidden otherwise.
  const panel = el("div", "panel trip-ov");
  if (q.get("title") !== "0") panel.appendChild(el("div", "title", q.get("label") ?? "Quantum travel"));
  const dest = el("div", "trip-dest", "");
  const rail = el("div", "trip-rail");
  const fill = el("i");
  const ship = el("b", "trip-ship");
  rail.append(fill, ship);
  const grid = el("div", "grid");
  grid.style.setProperty("--cols", LAYOUT === "column" ? 1 : 2);
  const cell = (label) => { const c = el("div", "stat"); c.append(el("span", null, label), el("b", null, "—")); grid.appendChild(c); return c.querySelector("b"); };
  const eta = cell("ETA"), rem = cell("Remaining");
  panel.append(dest, rail, grid);
  root.appendChild(panel);
  const PREVIEW = q.get("preview") === "1"; // Overlays page only: stays visible as a sample
  const hideTrip = () => { if (PREVIEW) { panel.classList.add("sample"); dest.textContent = BOARD ? "to Pyro Gateway" : "Shows here while you're in quantum"; } else document.body.classList.add("trip-hidden"); };
  hideTrip();
  const dist = (m) => (m == null ? "—" : m >= 1e9 ? `${(m / 1e9).toFixed(2)} Gm` : m >= 1e6 ? `${(m / 1e6).toFixed(1)} Mm` : m >= 1e3 ? `${Math.round(m / 1e3)} km` : `${Math.round(m)} m`);
  const clock = (sec) => { sec = Math.max(0, Math.round(sec)); if (sec >= 86400) return span(sec); const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), x = sec % 60; return h ? `${h}:${String(m).padStart(2, "0")}:${String(x).padStart(2, "0")}` : `${m}:${String(x).padStart(2, "0")}`; };
  let was = false, maxRem = 0, lastDest = "", hideT = 0;
  stream({ frame: (f) => {
    const qt = f.vehicle?.state?.quantum_travel;
    const travelling = qt?.state === "QUANTUM_TRAVEL_STATE_TRAVELING" || qt?.eta_seconds != null || qt?.remaining_distance_m != null;
    const name = qt?.destination?.display_name || qt?.destination?.id || "";
    if (travelling) {
      if (!was) { maxRem = 0; lastDest = ""; }
      clearTimeout(hideT);
      if (name) lastDest = name;
      const r = qt?.remaining_distance_m;
      if (r != null) maxRem = Math.max(maxRem, r);
      const prog = maxRem && r != null ? 1 - r / maxRem : null;
      dest.textContent = lastDest ? `to ${lastDest}` : "Quantum jump";
      rail.classList.toggle("sweep", prog == null);
      fill.style.width = prog == null ? "" : `${(prog * 100).toFixed(1)}%`;
      ship.style.setProperty("--at", prog == null ? 0.5 : prog.toFixed(4));
      eta.textContent = qt?.eta_seconds != null ? clock(qt.eta_seconds) : "In jump";
      rem.textContent = dist(r);
      panel.classList.remove("arrived", "sample");
      document.body.classList.remove("trip-hidden");
    } else if (was) {
      if (q.get("arrived") !== "0") {
        panel.classList.add("arrived");
        dest.textContent = lastDest ? `Arrived at ${lastDest}` : "Arrived";
        fill.style.width = "100%"; ship.style.setProperty("--at", 1); eta.textContent = "0:00"; rem.textContent = "—";
        hideT = setTimeout(hideTrip, 4000);
      } else hideTrip();
    }
    was = travelling;
  } });
} else if (W === "compass" || W === "globe") {
  // Waypoint compass (heading tape, distance, speed, arrival) or the planet globe with your spots.
  const { mountNav, onPlanet, onJump, flyingToWaypoint, spaceWay, inShip, aboard, GONE_MS } = await import("../navview.js");
  const panel = el("div", `panel navv-ov navv-ov-${W}`);
  root.appendChild(panel);
  const on = {}; // what the app sends about positions, passed on to the map
  // In space, for the preview: made-up flights, a new one every few seconds.
  const made = W === "globe" && q.get("sample") === "1" && q.get("preview") === "1" ? await import("./sample.js") : null;
  let look = null, looks = 0;
  const sample = () => { if (!look || Date.now() - look.fix.at_ms > 5000) look = made.sampleSpace(looks++); return look; };
  const nav = mountNav(panel, { es: made ? { sample } : { poll: true, addEventListener: (k, f) => { on[k] = (data) => f({ data: JSON.stringify(data) }); } }, globe: W === "globe", compass: W === "compass", look: q.get("look") === "dial" ? "dial" : "tape", chart: q.get("space") !== "rings", solid: q.get("space") !== "flat", disc: !q.get("space"), range: Number(q.get("range")) || 0, wave: true, ask: false, follow: true, view: q.get("view") ?? "auto", zoom: Number(q.get("zoom")) > 0 ? Math.max(1, Math.min(60, Number(q.get("zoom")))) : null });
  // Shown only on or near a planet or moon (settles 2 s), unless &always=1 or in the builder preview.
  const always = q.get("always") === "1" || q.get("preview") === "1";
  // Hidden until the game says you're there, and again soon after it stops sending.
  let seen = { v: always, since: 0 }, show = always, frameAt = 0;
  panel.hidden = !show;
  const fx = overlayFx(panel, FX, { slow: W === "globe" && FX === "light" ? 2000 : 0 });
  if (q.get("preview") === "1") fx.demo();
  // In space and on foot the map comes up at each /showlocation and fades out after 5
  // minutes: enough to see whether you go the right way. In a ship near a planet it stays
  // (?shown=near: everywhere as before 0.4.121).
  const fades = W === "globe" && q.get("shown") !== "near", FADE_MS = 300000;
  const fresh = (st, n) => !!st?.fix && n - st.fix.at_ms < FADE_MS && (q.get("when") !== "waypoint" || st.target != null);
  const set = (v) => { show = v; fx.set(v); };
  // Finding your direction in space: in a ship, up to a waypoint there.
  const learning = (st, f) => !!st?.aim?.step && inShip(f) && spaceWay(st, f);
  setInterval(() => { if (show && !always && Date.now() - frameAt > GONE_MS) { set(false); seen = { v: false, since: 0 }; } }, 1000);
  if (made) { const go = () => { nav.update(made.SAMPLE_FRAME); fx.see(look, learning(look, made.SAMPLE_FRAME)); }; go(); setInterval(go, 250); }
  else stream({ nav: (d) => on.nav?.(d), sky: (d) => on.sky?.(d), frame: (f) => {
    const n = frameAt = Date.now();
    // The globe also stays in quantum to a place on a planet or moon. (onJump runs for the compass
    // too: it has to see jumps to know that the last position is out of date.)
    const st = nav.state.get(), jumping = onJump(st, f) && W === "globe", wp = W === "globe" && q.get("when") === "waypoint";
    const brief = fades && !(f.vehicle && onPlanet(f)), now = brief && fresh(st, n);
    // The disc and the compass are for a ship; on a planet the compass also for a ground vehicle.
    const may = W === "compass" ? (onPlanet(f) ? aboard(f) : inShip(f)) || (q.get("foot") === "1" && !aboard(f)) : !!q.get("space") || onPlanet(f) || !spaceWay(st, f) || inShip(f);
    const v = always || (may && (brief ? now || (jumping && (!wp || st?.target != null)) : spaceWay(st, f) || (wp ? flyingToWaypoint(st, f) || (jumping && st?.target != null) : onPlanet(f) || jumping)));
    if (v !== seen.v) seen = { v, since: n };
    if (v !== show && (now || (brief && !jumping) || n - seen.since >= 2000)) set(v);
    if (show) { nav.update(f); fx.see(st, learning(st, f)); }
  } });
} else if (W === "aim") {
  // Where the star, planets and stations are around your waypoint in space, to line up with the real ones.
  const { mountSkyAim, sampleSky } = await import("../skyaim.js");
  const { navState, moveOn, onPlanet, onJump, isLost, inShip, dist, GONE_MS } = await import("../navview.js");
  const preview = q.get("preview") === "1", panel = el("div", "panel sky-ov");
  root.style.padding = "10px"; root.appendChild(panel);
  const fov = Math.max(40, Math.min(130, Number(q.get("fov")) || 90)), on = {};
  const fx = overlayFx(panel, FX, { iris: true, shown: preview });
  const draw = mountSkyAim(panel, { fov, least: FX === "full" ? 0.35 : 0, ping: q.get("shows") !== "sky", hold: Math.max(5, Math.min(120, Number(q.get("hold")) || 20)), dist, ...(preview ? { wide: () => 1920 } : {}) });
  if (preview) {
    // Two made-up pings in turn: the waypoint in the picture, then far to the side.
    let s = null, n = 0;
    setInterval(() => { if (!s || Date.now() - s.fix.at_ms > 24000) s = sampleSky(n++ % 2 === 1); draw(s, null); }, 250);
    fx.demo();
  }
  else {
    const st = navState(null, { poll: true, addEventListener: (k, f) => { on[k] = (d) => f({ data: JSON.stringify(d) }); } });
    let frameAt = 0;
    panel.hidden = true;
    stream({ nav: (d) => on.nav?.(d), sky: (d) => on.sky?.(d), frame: (f) => {
      frameAt = Date.now();
      const s = st.get();
      if (s) moveOn(s, f);
      // Only in a ship in space with a waypoint there.
      const show = !!(s && inShip(f) && s.aim && !onPlanet(f) && !onJump(s, f) && !isLost());
      const was = panel.hidden;
      if (show) panel.hidden = false; // it has to have a size to draw
      const ok = show && draw(s, f);
      if (!ok && was) panel.hidden = true; else fx.set(ok);
      if (ok) fx.see(s, !!s.aim.step);
    } });
    setInterval(() => { if (Date.now() - frameAt > GONE_MS) fx.set(false); }, 1000);
  }
} else if (W === "marks") {
  // "Map terrain": the marks to choose from, then for a moment what came of the choice.
  const { markIcon, markColour } = await import("../marks.js");
  const { esc } = await import("../navview.js");
  const panel = el("div", "panel marks-ov");
  panel.innerHTML = `<div class="title"></div><ol></ol><p></p>`;
  root.appendChild(panel);
  const preview = q.get("preview") === "1", fx = overlayFx(panel, FX, { shown: preview });
  const [title, list, foot] = panel.children;
  let off = 0;
  const show = (v) => {
    clearTimeout(off);
    if (!v.open && !v.reply) { fx.set(false); return; }
    title.textContent = v.landed ? "You landed. Anything to mark here?" : v.open ? (v.space_now ? "What is around you?" : "What is below you?") : v.reply.title ?? (v.reply.ok ? "Marked" : "Not marked");
    panel.dataset.bad = v.open || v.reply.ok ? "" : "1";
    list.hidden = !v.open;
    list.innerHTML = v.list.map((m, i) => `<li style="--c:${markColour(m.icon)}"><b>${i + 1}</b>${markIcon(m.icon)}<span>${esc(m.label)}<small>“${v.landed ? (i ? "no" : "yes") : esc(m.phrase)}”</small></span>${m.key ? `<kbd>${esc(m.key)}</kbd>` : ""}</li>`).join("");
    foot.textContent = v.landed ? `Say yes or no, or press ${v.pick === "Numpad" ? "number pad 1" : `${v.pick}1`} or 2.` : v.open ? `Say the number or the words, or press ${v.pick === "Numpad" ? "number pad 1" : `${v.pick}1`} to ${v.list.length}. “Cancel” closes it.` : v.reply.text + (v.reply.ok && v.photo && !v.photo.taken ? " Take a screenshot now and it goes on it." : "");
    fx.set(true);
    if (!preview) off = setTimeout(() => fx.set(false), v.open ? v.left_ms : 6000);
  };
  const load = () => fetch("/api/marks").then((r) => r.json()).then((v) => { if (preview) show({ ...v, open: true, space_now: false, list: v.ground.slice(0, 9) }); else if (v.open) show(v); }).catch(() => {});
  if (!preview) panel.hidden = true;
  load();
  stream({ marks: preview ? load : show });
} else if (W === "ball") {
  // The space compass: a full dot in front of you, a hollow one behind you.
  const { aimSvg, around, turnText } = await import("../spaceaim.js");
  const { navState, moveOn, spaceNow, onPlanet, onJump, isLost, inShip, turnedOff, dist, GONE_MS } = await import("../navview.js");
  const panel = el("div", "panel ball-ov"), on = {};
  panel.innerHTML = `<b class="ball-name"></b><div class="ball-pic"></div><b class="ball-turn"></b><small></small>`;
  root.appendChild(panel);
  const fx = overlayFx(panel, FX, { shown: q.get("preview") === "1" });
  const [name, pic, turn, small] = panel.children, put = (e, t) => { if (e.textContent !== t) e.textContent = t; };
  let was = "";
  const show = (a, label, far, at, stale) => {
    const p = around(a), key = JSON.stringify([a.step, a.off, a.right, a.up, stale]);
    if (key !== was) { was = key; pic.innerHTML = aimSvg(a, 190, stale); }
    put(name, `◆ ${label} · ${far}`);
    put(turn, a.step === 1 ? "Fly straight 10 s, then /showlocation" : a.step === 2 ? "Nose up 45°, fly straight 10 s, /showlocation" : p && p.ahead < 0 ? `Behind you: ${turnText(a)}` : turnText(a));
    turn.dataset.ok = !a.step && a.off < 5 ? "1" : "0";
    put(small, stale ? "Out of date: /showlocation again" : `From /showlocation ${Math.round((Date.now() - at) / 1000)} s ago`);
  };
  if (q.get("preview") === "1") {
    const looks = [{ off: 140, right: 135, up: 20 }, { off: 58, right: -55, up: 18 }, { off: 22, right: 20, up: -9 }, { off: 2, right: 1, up: 1 }];
    const next = () => show({ step: 0, ...looks[Math.floor(Date.now() / 2500) % looks.length] }, "My wreck", "63.0 km", Date.now() - 4000, false);
    next(); setInterval(next, 500); fx.demo();
  } else {
    const st = navState(null, { poll: true, addEventListener: (k, f) => { on[k] = (d) => f({ data: JSON.stringify(d) }); } });
    let frameAt = 0;
    panel.hidden = true;
    stream({ nav: (d) => on.nav?.(d), sky: (d) => on.sky?.(d), frame: (f) => {
      frameAt = Date.now();
      const s = st.get(), t = s?.bookmarks.find((b) => b.id === s.target);
      if (s) moveOn(s, f);
      const yes = !!(t && inShip(f) && s.aim && s.guidance && !onPlanet(f) && !onJump(s, f) && !isLost());
      if (yes) {
        const h = spaceNow(s).pos, o = s.fix.pos, d = s.guidance.distance_m, g = s.aim.to;
        show(s.aim, t.name, dist(Math.hypot(o.x + g.x * d - h.x, o.y + g.y * d - h.y, o.z + g.z * d - h.z)), s.fix.at_ms, !s.aim.step && turnedOff(s));
      }
      fx.set(yes);
      if (yes) fx.see(s, !!s.aim.step);
    } });
    setInterval(() => { if (Date.now() - frameAt > GONE_MS) fx.set(false); }, 1000);
  }
} else if (W === "mapper") {
  // The mapper game: big words for low flying streaks, new titles and mapped sections, and a card with the totals.
  const { streakAlerts, playExample } = await import("./streaks.js");
  const canvas = el("canvas", "mg-alerts");
  document.body.append(canvas);
  await Promise.all([600, 700].map((w) => document.fonts.load(`${w} 40px "HUD Sans"`))).catch(() => {});
  const alerts = streakAlerts(canvas, { calm: FX !== "full", band: q.get("box") !== "0" });
  if (q.get("preview") === "1") {
    const again = () => setTimeout(again, playExample(alerts) + 1500);
    again();
  } else stream({ mapper: (v) => { if (v.demo) playExample(alerts); else if (v.news?.length) alerts.news(v.news, v); } });
} else if (W === "roleplay") {
  // What to say on the radio about what just happened, and how to act it. Invisible until there is a card.
  const { roleCard } = await import("../rolecard.js");
  const box = el("div", "rp-ov");
  root.appendChild(box);
  let timer = null, gone = null;
  const hide = () => {
    clearTimeout(timer);
    const c = box.firstChild;
    if (!c) return;
    if (FX !== "full") { box.replaceChildren(); return; }
    gone = c.animate([{ opacity: 1 }, { opacity: 0, transform: "translateY(12px)" }], { duration: 260, easing: "ease-in", fill: "forwards" });
    gone.onfinish = () => { if (box.firstChild === c) box.replaceChildren(); };
  };
  const show = (v) => {
    if (v.close) { hide(); return; }
    if (!v.line) return;
    clearTimeout(timer); gone?.cancel();
    const c = roleCard(v, { others: q.get("others") !== "0" });
    box.replaceChildren(c);
    if (FX === "full") {
      c.animate([{ opacity: 0, transform: "translateY(26px)" }, { opacity: 1, transform: "none" }], { duration: 380, easing: "cubic-bezier(.2, .8, .3, 1)" });
      c.querySelector(".rk-time i").animate([{ transform: "scaleX(1)" }, { transform: "scaleX(0)" }], { duration: v.ms, fill: "forwards" });
    } else c.classList.add("rk-still");
    timer = setTimeout(hide, v.ms);
  };
  if (q.get("preview") === "1") {
    const { samples } = await (await fetch("/api/roleplay")).json();
    let i = 0;
    const next = () => { show({ ...samples[i++ % samples.length], ms: 6000 }); setTimeout(next, 6600); };
    // Arranging: the longest one, so the others fit too.
    if (BOARD) { show({ ...samples.reduce((a, b) => ((b.line + b.why + b.tip).length > (a.line + a.why + a.tip).length ? b : a)), ms: 1e6 }); clearTimeout(timer); } else next();
  } else stream({ roleplay: show });
} else if (W === "radio") {
  // Whoever speaks on the squad radio: their own picture or a voice wave, their name and the words.
  const { VoiceWave } = await import("../wave.js");
  const box = el("div", "rad"), left = el("div", "rad-left"), words = el("div", "rad-words");
  const pic = el("img", "rad-pic"), name = el("b"), role = el("span", "rad-role"), text = el("p");
  pic.alt = "";
  const gap = FX === "full" ? 33 : 80;
  left.append(pic);
  // A narrow wave under a picture, a big one instead of it.
  const small = new VoiceWave(left, { width: 130, height: 22, gap }), big = new VoiceWave(left, { width: 210, height: 96, gap });
  let wave = big;
  words.append(name, role, text);
  box.append(left, words);
  root.appendChild(box);
  let gone = null, stopT = null, lineT = null, mine = null, busy = false, live = new Map();
  const queue = [];
  const away = () => { box.classList.remove("on"); stopT = setTimeout(() => { small.stop(); big.stop(); }, 500); };
  const show = (m) => {
    clearTimeout(gone); clearTimeout(stopT);
    const colour = m.bad ? "#ff7a6b" : m.station ? "#ffb547" : "#3fe0ff", image = m.station || q.get("pics") === "0" ? "" : m.look?.image;
    box.style.setProperty("--who", colour);
    const use = (has) => {
      wave = has ? small : big;
      const other = has ? big : small;
      pic.hidden = !has; wave.canvas.hidden = false; other.canvas.hidden = true;
      other.stop(); wave.setColor(colour); wave.start();
    };
    pic.onerror = () => { const { say } = wave; use(false); wave.say = say; };
    if (image) pic.src = image.startsWith("data:") ? image : `/api/radio/picture/${image}`;
    use(!!image);
    name.textContent = m.who || "Pilot";
    role.textContent = m.look?.line || (m.station ? "Station" : "Squad");
    text.textContent = q.get("words") === "0" && !m.state ? "" : m.text ?? "";
    text.hidden = !text.textContent;
    box.classList.add("on");
  };
  const next = () => {
    const m = queue.shift();
    if (m) {
      busy = true;
      show(m);
      if (m.levels?.length) wave.speakLevels(m.levels, m.step || 40, m.ms); else wave.speak(m.text, m.ms);
      lineT = setTimeout(next, m.ms + 250);
      return;
    }
    busy = false;
    const now = [...live.values()].pop();
    if (now) { show(now); wave.speakLive(true); return; }
    wave.say = null;
    gone = setTimeout(away, 1400);
  };
  // The player's own voice, from the key press until it is out. What others say meanwhile waits.
  const talk = (m) => {
    if (m.phase === "level") { if (mine) wave.speakNow(m.level); return; }
    const text = { opening: "Opening your microphone…", open: "Listening. Talk now.", processing: "Processing…", sent: { me: "Played for you", bot: "On the air", host: "Sent to the host's bot", app: "Your squad hears it", call: "Only your call heard it", station: { yes: "The station heard you", unclear: "The station didn't understand you", deaf: "The station can't understand speech yet" }[m.station] ?? "To your station" }[m.to] ?? "Done", error: m.why }[m.phase];
    if (!text) return;
    clearTimeout(lineT); clearTimeout(mine);
    busy = true;
    show({ who: m.who, look: m.look, state: true, bad: m.phase === "error", text });
    wave.speakNow(m.phase === "processing" ? 0.12 : 0);
    // The longest message has 20 seconds. If nothing comes after that, the app was closed.
    mine = setTimeout(() => { mine = null; next(); }, { sent: queue.length ? 0 : 700, error: 7000 }[m.phase] ?? 25_000);
  };
  const speaker = (m) => {
    if ("live" in m) {
      if (q.get("live") === "0") return;
      live.delete(m.who);
      if (m.live) live.set(m.who, m);
      if (!busy) next();
      return;
    }
    // Late by more than a few lines: a page that slept. Only the newest count.
    if (queue.length > 4) queue.length = 0;
    setTimeout(() => { queue.push(m); if (!busy) next(); }, busy || queue.length ? 0 : m.after || 0);
  };
  if (q.get("preview") === "1") {
    // A made-up badge stands in for somebody's picture.
    const badge = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect width="96" height="96" fill="#16324a"/><path d="M48 14 80 74 48 60 16 74z" fill="#8fdcff"/><path d="M48 14 48 60 16 74z" fill="#4aa6d6"/></svg>');
    const own = (await fetch("/api/radio").then((r) => r.json()).catch(() => null))?.settings.look;
    const lines = [
      { who: "Talon two", look: own?.image ? own : { image: badge, line: own?.line }, text: "Command, this is Talon two. Moving to your position now." },
      { who: "Command", station: true, text: "Copy, Talon two. The way is clear." },
      { who: "Viper", text: "Viper here. I have two ships on my left." },
    ];
    let i = 0;
    const loop = () => { const m = lines[i++ % lines.length]; speaker({ ...m, ms: m.text.length * 65, levels: [] }); setTimeout(loop, m.text.length * 65 + 1200); };
    if (BOARD) { show(lines[0]); wave.speakNow(0.4); } else loop();
  } else stream({ radio_speaker: speaker, radio_talk: talk });
} else if (W === "hail") {
  // Calls for support: who asks, the keys to answer, who comes, and how far it is.
  const { dist } = await import("../navview.js");
  const box = el("div", "hl");
  root.appendChild(box);
  let now = null, nav = null, back = null, was = "";
  const card = (h, keys, station) => {
    const c = el("div", `hl-card${h.mine ? " mine" : ""}${h.done ? " done" : ""}`), p = (cls, t) => { if (t) { const e = el("p", cls); e.textContent = t; c.append(e); } };
    const g = nav?.guidance, far = g && g.target === `${h.name} needs support` && !g.frames_differ ? dist(g.distance_m) : null;
    p("hl-top", h.test && h.mine ? "Test: your call" : h.test ? "Test: support requested" : h.mine ? "Your call for support" : h.done ? "Call for support" : h.my === "coming" ? "You're on the way" : "Support requested");
    if (!h.mine) p("hl-name", h.name);
    if (!h.done) p("hl-words", h.words);
    if (h.done) p("hl-note", { over: h.mine ? "Call ended." : "No longer needs support.", nobody: h.mine ? "Nobody can come right now." : "Nobody could come.", gone: "The call is over." }[h.done]);
    else if (h.mine) {
      for (const a of h.answers) p(`hl-who ${a.what}`, `${a.name} ${{ coming: "is on the way", hold: "asks you to hold on", no: "can't come" }[a.what]}`);
      if (!h.answers.length) p("hl-note", "Waiting for an answer…");
      p("hl-note", h.spot ? "Position sent to those who come" : keys.spot ? "Type /showlocation in chat to show them where you are" : "");
    } else if (h.my === "coming") p("hl-note", h.where ? (far ? `${far} away. It's your waypoint.` : "Their position is your waypoint.") : "No position from them yet");
    else if (h.my === "hold") p("hl-note", "You asked them to hold on");
    if (!h.mine && !h.done && h.my !== "coming") {
      const row = el("div", "hl-keys"), set = [["coming", "On my way"], ["hold", "Hold on"], ["no", "Can't come"]].filter(([k]) => keys[k] && k !== h.my);
      for (const [k, t] of set) { const i = el("span"), b = el("kbd"); b.textContent = keys[k]; i.append(b, t); row.append(i); }
      if (set.length) c.append(row); else p("hl-note", `Say “${station}, on my way” or “${station}, hold on”`);
    }
    return c;
  };
  const draw = () => {
    // Whoever can't come isn't asked any more.
    const list = (now?.hails ?? []).flatMap((h) => h.test ? [h, { ...h, mine: false }] : [h]).filter((h) => h.mine || h.my !== "no").slice(-3).reverse(), key = JSON.stringify([list.map((h) => ({ ...h, where: h.where?.n })), now?.keys, nav?.guidance?.target, Math.round((nav?.guidance?.distance_m ?? 0) / 10)]);
    if (key === was) return;
    was = key;
    box.replaceChildren(...list.map((h) => card(h, now.keys, now.station)));
    box.classList.toggle("on", !!list.length);
  };
  const EXAMPLE = [{ id: 1, name: "Viper", words: "Engine is dead, I'm on Daymar", mine: false, my: null, spot: true, answers: [], done: null }];
  const show = (v) => {
    clearTimeout(back);
    if (!v.demo) { now = v; draw(); return; }
    const real = now;
    now = { ...v, hails: EXAMPLE }; draw();
    back = setTimeout(() => { now = real; draw(); }, 8000);
  };
  const load = () => fetch("/api/radio").then((r) => r.json()).then((v) => v.hails).catch(() => null);
  if (q.get("preview") === "1") {
    const set = await load() ?? { keys: {}, station: "Command" };
    const looks = [EXAMPLE[0], { ...EXAMPLE[0], my: "coming", where: { n: 1 } }, { id: 2, name: "You", mine: true, words: "", spot: false, answers: [{ name: "Raven", what: "coming" }, { name: "Odin", what: "hold" }], done: null }];
    let i = 0;
    const next = () => { now = { ...set, hails: [looks[i++ % looks.length]] }; draw(); };
    next(); if (!BOARD) setInterval(next, 4000);
  } else {
    stream({ hail: show, nav: (d) => { nav = d; draw(); } });
    nav = await fetch("/api/nav").then((r) => r.json()).catch(() => null);
    const v = await load();
    if (v && !now) show(v);
  }
} else if (W === "terrain") {
  // The ground rises under your ship while you fly low.
  const { mountFlyover } = await import("./flyover.js");
  const panel = el("div", "panel fly-ov");
  root.appendChild(panel);
  const fly = mountFlyover(panel, { preview: q.get("preview") === "1", light: FX === "light", colours: q.get("col") === "ground", side: q.get("side") ?? "" });
  let going = null;
  stream({ frame: (f) => fly.frame(f), explored: () => fly.changed(), nav: (d) => { if (d.target !== going) { going = d.target; fly.changed(); } } });
} else if (W === "copilot" || W === "alerts") {
  // Kinds shown: answers to questions and voice commands; alerts too if asked (?alerts=1, default on for w=alerts).
  const kinds = new Set(["ai", "voice", "test"]);
  if (W === "alerts" || q.get("alerts") === "1") kinds.add("alert");
  const hold = Math.max(3, Math.min(30, Number(q.get("hold")) || 8)) * 1000;
  const wrap = el("div", W === "copilot" ? "cop" : "panel");
  let drone = null;
  if (W === "copilot") {
    wrap.innerHTML = `<div class="drone-box">
      <svg class="drone idle" viewBox="0 0 120 120" aria-hidden="true">
        <g class="orbits"><circle class="orbit" cx="60" cy="8" r="3"/><circle class="orbit" cx="112" cy="60" r="2.2"/><circle class="orbit" cx="20" cy="96" r="2.6"/></g>
        <polygon class="shell" points="60,18 96,39 96,81 60,102 24,81 24,39"/>
        <polygon class="inner" points="60,30 86,45 86,75 60,90 34,75 34,45"/>
        <circle class="eye" cx="60" cy="60" r="11"/>
        <g class="bars"><rect class="bar" x="45" y="50" width="4" height="20" rx="2"/><rect class="bar" x="51" y="46" width="4" height="28" rx="2"/><rect class="bar" x="57" y="42" width="4" height="36" rx="2"/><rect class="bar" x="63" y="46" width="4" height="28" rx="2"/><rect class="bar" x="69" y="50" width="4" height="20" rx="2"/></g>
      </svg></div>`;
    drone = wrap.querySelector(".drone");
  }
  // ?style=head: a 3D hologram android head instead of the drone icon (three.js, loaded only then).
  let head = null;
  if (W === "copilot" && q.get("style") === "head") {
    const box = wrap.querySelector(".drone-box");
    box.innerHTML = "";
    box.classList.add("head-box");
    drone = null;
    import("../holohead.js").then(({ HoloHead }) => {
      const accentNow = () => getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || "#3fe0ff";
      const accent = accentNow();
      head = new HoloHead(box, { size: Number(q.get("headsize")) || 170, color: accent });
      head.baseColor = accent;
      themeChanged = () => {
        const wasBase = head.color === head.baseColor;
        head.baseColor = accentNow();
        if (!wasBase) return; // speaking an alert: back to the new colour with the next line
        if (head.mat) head.setColor(head.baseColor); else head.color = head.baseColor;
      };
      if (always || !wrap.classList.contains("away")) head.start();
    }).catch((e) => console.warn("hologram head failed to load", e));
  }
  const bubble = el("div", W === "copilot" ? "bubble" : "alert-line");
  wrap.appendChild(bubble);
  root.appendChild(wrap);
  let timer = null, typing = null, talkTimer = null, awayTimer = null;
  // The drone flies in when it has something to say and leaves afterwards (?drone=always keeps it).
  const always = q.get("drone") === "always" || BOARD;
  const arrive = () => {
    if (W !== "copilot") return;
    clearTimeout(awayTimer);
    head?.start();
    if (wrap.classList.contains("away")) { wrap.classList.remove("away"); wrap.classList.remove("arrive"); void wrap.offsetWidth; wrap.classList.add("arrive"); }
  };
  const leaveLater = (ms) => { if (W === "copilot" && !always) { clearTimeout(awayTimer); awayTimer = setTimeout(() => { wrap.classList.add("away"); setTimeout(() => { if (wrap.classList.contains("away")) head?.stop(); }, 700); }, ms); } };
  if (W === "copilot" && !always) wrap.classList.add("away");
  const warnColor = () => getComputedStyle(document.documentElement).getPropertyValue("--warn").trim() || "#ffb347";
  // Moves the mouth (and the drone's bars) for one stretch of speech: by the real loudness when the
  // desktop app sends it, otherwise timed from the words.
  const talkFor = (text, ms, sp) => {
    clearTimeout(talkTimer);
    if (drone) drone.setAttribute("class", `drone talking ${bubble.classList.contains("alert") ? "alert" : ""}`);
    if (head) { if (sp?.levels?.length) head.speakLevels(sp.levels, sp.step || 40, ms); else head.speak(text, ms); }
    talkTimer = setTimeout(() => drone?.setAttribute("class", "drone idle"), ms);
  };
  const typeIn = (txt, add, over) => {
    clearInterval(typing);
    const base = txt.textContent ? `${txt.textContent} ` : "";
    const step = Math.max(12, Math.min(45, over / Math.max(1, add.length)));
    let i = 0;
    typing = setInterval(() => { txt.textContent = base + add.slice(0, ++i); if (i >= add.length) clearInterval(typing); }, step);
  };
  // Shows a line. `sp` is the "speech" event of its first sentence when the line is spoken aloud.
  const begin = (m, sp) => {
    clearTimeout(timer); clearInterval(typing); clearTimeout(talkTimer);
    current = m.id;
    if (W === "alerts") {
      bubble.textContent = m.text; bubble.classList.add("show");
      timer = setTimeout(() => bubble.classList.remove("show"), (sp ? sp.ms : 0) + hold);
      return;
    }
    arrive();
    bubble.className = `bubble show ${m.kind === "alert" ? "alert" : ""}`;
    bubble.innerHTML = `<span class="who">${q.get("name")?.replace(/[<>&"]/g, "") || "COPILOT"}</span><span class="txt"></span>`;
    if (head) head.setColor(m.kind === "alert" ? warnColor() : head.baseColor);
    const txt = bubble.querySelector(".txt");
    if (sp) { more(sp); return; }
    const talk = Math.min(hold, 600 + m.text.length * 60);
    talkFor(m.text, talk);
    typeIn(txt, m.text, m.text.length * 28);
    timer = setTimeout(() => bubble.classList.remove("show"), hold + m.text.length * 28);
    leaveLater(hold + m.text.length * 28 + 500);
  };
  // Next sentence of a spoken line: its words appear and the mouth moves as it plays.
  const more = (sp) => {
    clearTimeout(timer); clearTimeout(awayTimer);
    const txt = bubble.querySelector(".txt");
    if (txt) typeIn(txt, sp.text, sp.ms * 0.8);
    talkFor(sp.text, sp.ms, sp);
    const keep = sp.ms + (sp.last ? hold : 6000);
    timer = setTimeout(() => bubble.classList.remove("show"), keep);
    leaveLater(keep + 500);
  };
  // Spoken lines wait for their sound (the desktop app says when each sentence starts); if no
  // sound comes (app closed, voice off), the line shows anyway after a few seconds.
  const waiting = new Map();
  let current = null;
  stream({
    say: (m) => {
      if (!kinds.has(m.kind)) return;
      if (!m.voiced || m.id == null) { begin(m, null); return; }
      const t = setTimeout(() => { if (waiting.delete(m.id)) begin(m, null); }, 12000);
      waiting.set(m.id, { m, t });
    },
    speech: (sp) => {
      const w = waiting.get(sp.id);
      if (w) { clearTimeout(w.t); waiting.delete(sp.id); begin(w.m, sp); return; }
      if (sp.id === current) more(sp);
    },
  });
  if (BOARD) { begin({ kind: W === "alerts" ? "alert" : "ai", text: W === "alerts" ? "Shields at 40 percent on the left side" : "Your shields are at 40 percent on the left side. The hull is fine, and you have fuel for two more jumps." }, null); clearTimeout(timer); }
  // The Overlays page preview shows the drone coming and going once, so you can see it.
  if (W === "copilot" && q.get("relay") === "1" && !always) {
    setTimeout(() => { arrive(); head?.speak("Hello pilot, copilot online.", 2200); leaveLater(3500); }, 700);
  }
}

// Fit the browser source: if the overlay is wider or taller than the OBS source (for example one
// line with many stats), it shrinks to fit instead of being cut off. It never grows, unless the player
// made it bigger over the game: then `scale` says how big it is drawn.
let fitQueued = false, scale = 0;
const CAP = FORM[W]; // on the arranging screen: how long a line may be before it wraps
function measure(room) {
  root.style.zoom = "1";
  root.style.width = room ? "max-content" : "";
  root.style.maxWidth = room ? `${room}px` : "";
  if (room) root.style.setProperty("--vw", `${room}px`); else root.style.removeProperty("--vw");
  return [Math.max(root.scrollWidth, ...[...root.children].map((c) => c.scrollWidth + c.offsetLeft)), root.scrollHeight];
}
function fitToSource() {
  fitQueued = false;
  if (BOARD) {
    const [w, h] = measure(typeof CAP === "number" ? CAP : 0);
    if (typeof CAP === "number") root.style.zoom = String(scale || 1);
    parent.postMessage({ natural: [Math.ceil(w) + 2, Math.ceil(h) + 2] }, location.origin);
    return;
  }
  const [w, h] = measure(scale ? innerWidth / scale : 0);
  const s = Math.min(scale || 1, (innerWidth - 2) / Math.max(1, w), (innerHeight - 2) / Math.max(1, h));
  root.style.zoom = Math.abs(s - 1) > 0.005 ? String(Math.max(0.3, s)) : "1";
}
const queueFit = () => { if (!fitQueued) { fitQueued = true; requestAnimationFrame(fitToSource); } };
const setScale = (s) => { if (s !== scale && (typeof CAP === "number" || CAP === undefined)) { scale = s; queueFit(); } };
new MutationObserver(queueFit).observe(root, { childList: true, subtree: true, characterData: true });
addEventListener("resize", queueFit);
queueFit();
if (BOARD) {
  addEventListener("message", (e) => { if (e.origin === location.origin && e.data?.scdash === "scale") setScale(e.data.data); });
  setInterval(queueFit, 1000); // fonts and pictures that came later
}

// Over the game (desktop app, ?ingame=1). While the player arranges the overlays, Windows shows them on
// the arranging screen instead and this one hides. On Linux a frame shows the window's edges and the
// whole window drags.
if (q.get("ingame") === "1") {
  const LINUX = /Linux/.test(navigator.userAgent);
  window.scdashIngame = (editing, key = "", size = 0) => {
    setScale(size);
    if (!LINUX) { document.documentElement.classList.toggle("ingame-away", editing); return; }
    let cover = document.getElementById("ingame-edit");
    if (editing && !cover) {
      cover = document.createElement("div");
      cover.id = "ingame-edit";
      const [name, colour] = TAGS[W] ?? [W, "#3fe0ff"];
      cover.style.setProperty("--tag", colour);
      cover.innerHTML = "<b></b><span></span>";
      cover.querySelector("b").textContent = name;
      document.body.appendChild(cover);
    } else if (!editing && cover) cover.remove();
    if (cover && editing) cover.querySelector("span").textContent = `✥ drag to move, drag an edge to resize · ${key ? `press ${key} to lock` : "lock on the Overlays page"}`;
  };
  fetch("/api/ingame").then((r) => r.json()).then((v) => window.scdashIngame(!!v.editing, v.hotkey || "", v.items.find((i) => i.w === W)?.scale || 0)).catch(() => {});
}
