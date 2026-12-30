// Session recap: sessions saved on this PC, their stats, and an optional recap written by the local AI.
import { connectTelemetry } from "../common.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);
let selected = null;
let current = null;

async function api(path, body) {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(data.error || `Error ${r.status}`);
  return data;
}

const dur = (s) => { s = Math.round(s); const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60); return h ? `${h}h ${m}m` : m ? `${m}m ${s % 60}s` : `${s}s`; };
const when = (ms) => new Date(ms).toLocaleString([], { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
const num = (n) => Math.round(n).toLocaleString();
const km = (k) => (k >= 1e6 ? `${(k / 1e6).toFixed(1)} million km` : `${num(k)} km`);

function tile(box, label, value, cls = "") {
  const d = document.createElement("div");
  d.className = `tile ${cls}`;
  d.innerHTML = "<span class=tag></span><b></b>";
  d.children[0].textContent = label;
  d.children[1].textContent = value;
  box.appendChild(d);
}

async function loadList() {
  const r = await api("/api/recap");
  current = r.current;
  $("count").textContent = `${r.sessions.length} saved`;
  $("folder-note").textContent = `Saved on this PC only, in ${r.folder}. The newest ${r.keep} are kept.`;
  const ul = $("sessions");
  ul.replaceChildren();
  for (const s of r.sessions) {
    const li = document.createElement("li");
    li.innerHTML = "<b></b><span></span>";
    li.children[0].textContent = when(s.startedMs) + (s.id === current ? " · now" : "");
    li.children[1].textContent = [dur((s.endedMs - s.startedMs) / 1000), `${s.jumps} jumps`, s.ships[0]].filter(Boolean).join(" · ");
    li.classList.toggle("on", s.id === selected);
    li.onclick = () => show(s.id);
    ul.appendChild(li);
  }
  if (!r.sessions.length) ul.innerHTML = '<li class="empty">No sessions yet. Play with the app running.</li>';
  if (!selected && r.sessions.length) show(r.sessions[0].id);
}

async function show(id) {
  selected = id;
  for (const li of $("sessions").children) li.classList.remove("on");
  const s = await api(`/api/recap/${id}`);
  const live = id === current;
  $("rc-when").textContent = live ? "This session (live)" : "Session";
  $("rc-title").textContent = when(s.startedMs);
  $("rc-sub").textContent = [s.player, s.ships.join(", ")].filter(Boolean).join(" · ");
  $("rc-del").disabled = live;
  $("rc-summary").textContent = "";
  const t = $("tiles");
  t.replaceChildren();
  const uec = s.uecEnd != null && s.uecStart != null ? s.uecEnd - s.uecStart : null;
  tile(t, "Time played", dur((s.endedMs - s.startedMs) / 1000));
  tile(t, "aUEC", uec == null ? "—" : `${uec >= 0 ? "+" : ""}${num(uec)}`, uec > 0 ? "good" : uec < 0 ? "bad" : "");
  tile(t, "Quantum jumps", s.jumps.length);
  tile(t, "Quantum distance", km(s.quantumKm));
  tile(t, "Flight distance", km(s.flightKm));
  tile(t, "Flying / on foot / quantum", `${dur(s.secondsSeated)} / ${dur(s.secondsOnFoot)} / ${dur(s.secondsQuantum)}`, "wide");
  tile(t, "Under fire", s.hitEpisodes);
  tile(t, "Missile warnings", s.missileWarnings);
  tile(t, "Lowest hull", s.lowestHull == null ? "—" : `${Math.round(s.lowestHull * 100)}%`);
  tile(t, "Downed", s.downed, s.downed ? "bad" : "");
  tile(t, "Deaths", s.deaths, s.deaths ? "bad" : "");
  if (s.calledKills) tile(t, "Kills called", s.calledKills);
  tile(t, "Objectives done", s.objectivesDone);

  const jb = $("jumps");
  jb.replaceChildren();
  for (const j of s.jumps) {
    const tr = document.createElement("tr");
    for (const v of [j.from || "—", j.to || "—", km(j.distanceKm), dur(j.seconds)]) { const td = document.createElement("td"); td.textContent = v; tr.appendChild(td); }
    jb.appendChild(tr);
  }
  if (!s.jumps.length) jb.innerHTML = '<tr><td colspan="4" class="sub">No jumps.</td></tr>';
  $("places").textContent = s.places.join("  →  ") || "—";
  const cl = $("contracts");
  cl.replaceChildren();
  for (const c of Object.values(s.contracts)) {
    const li = document.createElement("li");
    li.textContent = `${c.title}${c.giver ? ` (${c.giver})` : ""}: ${c.objectivesCompleted}/${c.objectivesTotal} objectives`;
    cl.appendChild(li);
  }
  if (!cl.children.length) cl.innerHTML = '<li class="sub">None tracked.</li>';
  const p = $("perf");
  p.replaceChildren();
  $("perf-chip").textContent = s.perf.samples ? `${s.perf.samples} samples` : "no data";
  if (s.perf.samples) {
    tile(p, "Avg FPS", Math.round(s.perf.fpsAvg));
    tile(p, "Lowest FPS", Math.round(s.perf.fpsMin));
    tile(p, "Server FPS", Math.round(s.perf.serverFpsAvg));
    tile(p, "Avg ping", `${Math.round(s.perf.pingAvg)} ms`);
    tile(p, "Worst ping", `${Math.round(s.perf.pingMax ?? 0)} ms`);
    tile(p, "Server hitches", s.perf.serverHitches);
    tile(p, "Peak VRAM", `${(s.perf.vramMaxMb / 1024).toFixed(1)} GB`);
  }
  loadList();
}

$("rc-ai").onclick = async () => {
  if (!selected) return;
  $("rc-summary").textContent = "The copilot is writing…";
  try { $("rc-summary").textContent = (await api(`/api/recap/${selected}/summary`, {})).summary; }
  catch (err) { $("rc-summary").textContent = `${err.message} (set up the local AI on the Copilot page)`; }
};
$("rc-del").onclick = async () => {
  if (!selected || !(await ask("Delete this session from this PC?", { ok: "Delete", danger: true }))) return;
  try { await api(`/api/recap/${selected}/delete`, {}); selected = null; loadList(); }
  catch (err) { $("rc-summary").textContent = err.message; }
};

connectTelemetry({});
loadList();
setInterval(() => { if (selected && selected === current) show(selected); }, 10000);
