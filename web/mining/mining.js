// Mining page: signal lookup, a break estimate, where ores are (UEX), refinery timers and the
// player's blueprint list. Nothing here uses or sends telemetry.
import { connectTelemetry } from "../common.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);
const num = (n) => Math.round(n).toLocaleString();

// ---------------------------------------------------------------- tabs
function showTab(t) {
  for (const b of document.querySelectorAll(".mn-tabs [data-tab]")) { b.classList.toggle("on", b.dataset.tab === t); b.setAttribute("aria-selected", String(b.dataset.tab === t)); }
  for (const p of document.querySelectorAll(".mn-panel")) p.hidden = p.dataset.panel !== t;
  localStorage.setItem("scdash.miningTab", t);
  if (t === "ores") loadOres();
}
for (const b of document.querySelectorAll(".mn-tabs [data-tab]")) b.addEventListener("click", () => showTab(b.dataset.tab));

// ---------------------------------------------------------------- signature lookup
// One rock's (or deposit's) radar signature, game patch 4.10. The player can edit the table.
const RS_DEFAULT = `Quantainium, 3170
Stileron, 3185
Savrilium, 3200
Ouratite, 3370
Riccite, 3385
Lindinium, 3400
Beryl, 3540
Taranite, 3555
Borase, 3570
Gold, 3585
Bexalite, 3600
Laranite, 3825
Aslarite, 3840
Titanium, 3855
Tungsten, 3870
Agricium, 3885
Torite, 3900
Hephaestanite, 4180
Tin, 4195
Quartz, 4210
Corundum, 4225
Copper, 4240
Silicon, 4255
Iron, 4270
Aluminium, 4285
Ice, 4300
Salvage panel, 2000
Hand-mining deposit (FPS), 3000
Ground vehicle deposit (ROC), 4000
I-type asteroid, 4000
C-type asteroid, 4700
S-type asteroid, 4720
P-type asteroid, 4750
M-type asteroid, 4850
Q-type asteroid, 4870
E-type asteroid, 4900`;

function rsTable() {
  return (localStorage.getItem("scdash.rsTable") ?? RS_DEFAULT).split("\n").map((l) => {
    const i = l.lastIndexOf(",");
    const name = l.slice(0, i).trim(), v = Number(l.slice(i + 1).replace(/[^\d.]/g, ""));
    return i > 0 && name && v > 0 ? { name, v } : null;
  }).filter(Boolean);
}

function lookup() {
  const out = $("rs-out");
  out.replaceChildren();
  const v = Number($("rs").value);
  if (!(v > 0)) return;
  const hits = [];
  for (const r of rsTable()) {
    const n = Math.round(v / r.v);
    if (n < 1 || n > 40) continue;
    const off = Math.abs(v - n * r.v);
    if (off <= Math.max(2, v * 0.001)) hits.push({ ...r, n, off });
  }
  hits.sort((a, b) => a.off - b.off || a.n - b.n);
  if (!hits.length) {
    const li = document.createElement("li");
    li.innerHTML = "<span></span>";
    li.querySelector("span").textContent = "No match in the table. Check the number, or the table may need this patch's values.";
    out.appendChild(li);
    return;
  }
  for (const h of hits.slice(0, 8)) {
    const li = document.createElement("li");
    li.innerHTML = "<span></span><b></b><small></small>";
    li.querySelector("span").textContent = h.n === 1 ? `1 × ${h.name}` : `${h.n} × ${h.name}`;
    li.querySelector("b").textContent = h.off ? `≈ ${num(h.n * h.v)}` : "exact";
    li.querySelector("small").textContent = `${num(h.v)} each`;
    out.appendChild(li);
  }
}
$("rs").addEventListener("input", lookup);
$("rs-table").value = localStorage.getItem("scdash.rsTable") ?? RS_DEFAULT;
$("rs-save").addEventListener("click", () => { localStorage.setItem("scdash.rsTable", $("rs-table").value); $("rs-msg").textContent = `Saved, ${rsTable().length} entries.`; lookup(); });
$("rs-default").addEventListener("click", () => { localStorage.removeItem("scdash.rsTable"); $("rs-table").value = RS_DEFAULT; $("rs-msg").textContent = "Patch 4.10 values back."; lookup(); });

// ---------------------------------------------------------------- break calculator
const B_KEY = "scdash.breakCalc";
const saved = JSON.parse(localStorage.getItem(B_KEY) || "{}");
let lasers = saved.lasers?.length ? saved.lasers : [{ name: "My laser", power: "" }];
function drawLasers() {
  const box = $("b-lasers");
  box.replaceChildren();
  lasers.forEach((l, i) => {
    const row = document.createElement("div");
    row.className = "inline-form";
    row.innerHTML = '<label class="field-inline">Laser <input class="b-name" style="width:160px"></label><label class="field-inline">Power <input class="b-pow" type="number" min="0" step="10" style="width:110px"></label><button class="btn small ghost-plain" type="button">Remove</button>';
    row.querySelector(".b-name").value = l.name;
    row.querySelector(".b-pow").value = l.power;
    row.querySelector(".b-name").addEventListener("input", (e) => { l.name = e.target.value; calc(); });
    row.querySelector(".b-pow").addEventListener("input", (e) => { l.power = e.target.value; calc(); });
    row.querySelector("button").hidden = lasers.length < 2;
    row.querySelector("button").addEventListener("click", () => { lasers.splice(i, 1); drawLasers(); calc(); });
    box.appendChild(row);
  });
}
$("b-add").addEventListener("click", () => { lasers.push({ name: `Laser ${lasers.length + 1}`, power: "" }); drawLasers(); calc(); });
for (const id of ["b-mass", "b-res", "b-resmod", "b-powmod", "b-k"]) {
  $(id).value = saved[id] ?? (id === "b-k" ? "0.36" : "");
  $(id).addEventListener("input", calc);
}
function calc() {
  const g = (id) => Number($(id).value) || 0;
  localStorage.setItem(B_KEY, JSON.stringify({ lasers, ...Object.fromEntries(["b-mass", "b-res", "b-resmod", "b-powmod", "b-k"].map((id) => [id, $(id).value])) }));
  const out = $("b-out");
  const mass = g("b-mass"), power = lasers.reduce((a, l) => a + (Number(l.power) || 0), 0);
  if (!mass || !power) { out.textContent = "Enter the rock's mass and at least one laser's power."; out.dataset.v = ""; return; }
  const res = Math.min(0.99, Math.max(0, (g("b-res") / 100) * (1 + g("b-resmod") / 100)));
  const delivered = power * (1 + g("b-powmod") / 100) * (1 - res);
  const needed = mass * (g("b-k") || 0.36);
  const ratio = delivered / needed;
  const verdict = ratio >= 1.15 ? ["ok", "Should break"] : ratio >= 1 ? ["close", "Just enough: keep it in the green zone"] : ratio >= 0.8 ? ["close", "Marginal: a gadget that lowers resistance, or a second laser, should do it"] : ["no", "Too much for this setup: add lasers or pick a smaller rock"];
  out.dataset.v = verdict[0];
  out.innerHTML = "<b></b><span></span><small></small>";
  out.querySelector("b").textContent = `${Math.round(ratio * 100)}%`;
  out.querySelector("span").textContent = verdict[1];
  out.querySelector("small").textContent = `Power after resistance ${num(delivered)} against ${num(needed)} needed (resistance ${Math.round(res * 100)}%). Rocks up to about ${num(delivered / (g("b-k") || 0.36))} kg at this resistance.`;
}
drawLasers();
calc();

// ---------------------------------------------------------------- where ores are (UEX)
let oreRows = null;
const ids = (v) => (Array.isArray(v) ? v : String(v ?? "").split(",")).map((x) => Number(x)).filter((x) => x > 0);
async function uex(resource) {
  const r = await fetch(`/api/uex/${resource}`);
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `Error ${r.status}`);
  return Array.isArray(v.data) ? v.data : [];
}
async function loadOres() {
  if (oreRows) return drawOres();
  $("ore-msg").textContent = "Asking UEX…";
  try {
    const [coms, planets, moons, systems] = await Promise.all([uex("commodities"), uex("planets"), uex("moons"), uex("star_systems")]);
    const name = (list) => new Map(list.map((x) => [x.id, x.name]));
    const P = name(planets), M = name(moons), S = name(systems);
    oreRows = coms.filter((c) => (c.is_raw || c.is_extractable || c.is_harvestable) && (c.ids_star_systems || c.ids_planets || c.ids_moons)).map((c) => ({
      name: c.name,
      systems: ids(c.ids_star_systems).map((i) => S.get(i)).filter(Boolean),
      places: [...ids(c.ids_planets).map((i) => P.get(i)), ...ids(c.ids_moons).map((i) => M.get(i))].filter(Boolean),
    })).sort((a, b) => a.name.localeCompare(b.name));
    $("ore-msg").textContent = "";
    drawOres();
  } catch (e) { $("ore-msg").textContent = e.message; }
}
function drawOres() {
  const q = $("ore-q").value.trim().toLowerCase();
  const rows = oreRows.filter((r) => !q || r.name.toLowerCase().includes(q) || r.places.some((p) => p.toLowerCase().includes(q)) || r.systems.some((p) => p.toLowerCase().includes(q)));
  const t = $("ores");
  t.replaceChildren();
  const h = t.createTHead().insertRow();
  for (const x of ["Ore", "Systems", "Planets and moons"]) { const th = document.createElement("th"); th.textContent = x; h.appendChild(th); }
  const body = t.createTBody();
  for (const r of rows) {
    const tr = body.insertRow();
    tr.insertCell().textContent = r.name;
    tr.insertCell().textContent = r.systems.join(", ") || "—";
    tr.insertCell().textContent = r.places.join(", ") || "not reported";
  }
}
$("ore-q").addEventListener("input", () => oreRows && drawOres());

// ---------------------------------------------------------------- saved lists (on this PC)
async function getList(kind) {
  const r = await fetch(`/api/lists/${kind}`);
  return (await r.json()).items ?? [];
}
async function setList(kind, items) {
  const r = await fetch(`/api/lists/${kind}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ items }) });
  if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error || "Couldn't save");
  return (await r.json()).items;
}
const newId = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 6);

// ---------------------------------------------------------------- refinery timers
let jobs = [];
const left = (ms) => {
  if (ms <= 0) return "Ready";
  const s = Math.ceil(ms / 1000), h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
  return h ? `${h}h ${String(m).padStart(2, "0")}m` : m ? `${m}m ${String(s % 60).padStart(2, "0")}s` : `${s}s`;
};
function drawJobs() {
  const list = $("ref-list");
  list.replaceChildren();
  const now = Date.now();
  jobs.sort((a, b) => a.readyAt - b.readyAt);
  for (const j of jobs) {
    const li = document.createElement("li");
    const done = j.readyAt <= now;
    li.className = done ? "done" : "";
    li.innerHTML = '<div class="grow"><b></b> <span class="sub"></span><div class="mn-prog"><i></i></div></div><span class="mn-left"></span><button class="btn small ghost-plain" type="button"></button>';
    li.querySelector("b").textContent = j.station;
    li.querySelector(".sub").textContent = [j.ores, j.method].filter(Boolean).join(" · ");
    const total = Math.max(1, j.readyAt - j.started);
    li.querySelector("i").style.width = `${Math.min(100, ((now - j.started) / total) * 100)}%`;
    li.querySelector(".mn-left").textContent = done ? "✓ Ready" : left(j.readyAt - now);
    li.querySelector(".mn-left").title = new Date(j.readyAt).toLocaleString();
    const btn = li.querySelector("button");
    btn.textContent = done ? "Collected" : "Remove";
    btn.addEventListener("click", async () => { jobs = await setList("refinery", jobs.filter((x) => x.id !== j.id)); drawJobs(); });
    list.appendChild(li);
  }
  if (!jobs.length) list.innerHTML = '<li class="sub">No jobs running.</li>';
  const running = jobs.filter((j) => j.readyAt > now).length, ready = jobs.length - running;
  $("ref-count").textContent = jobs.length ? (ready ? `${ready} ready` : `${running}`) : "";
}
$("ref-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const ms = ((Number($("ref-h").value) || 0) * 60 + (Number($("ref-m").value) || 0)) * 60000;
  if (!ms) { $("ref-h").focus(); return; }
  const now = Date.now();
  jobs = await setList("refinery", [...jobs, { id: newId(), station: $("ref-station").value.trim(), method: $("ref-method").value.trim(), ores: $("ref-ores").value.trim(), started: now, readyAt: now + ms, alerted: false }]);
  $("ref-ores").value = ""; $("ref-h").value = ""; $("ref-m").value = "";
  drawJobs();
});
setInterval(drawJobs, 1000);
// Refinery stations for the list (UEX), only as suggestions; any name can be typed.
uex("terminals").then((ts) => {
  const names = [...new Set(ts.filter((t) => t.is_refinery).map((t) => t.space_station_name || t.displayname || t.name))].sort();
  $("ref-stations").replaceChildren(...names.map((n) => new Option(n)));
}).catch(() => {});

// ---------------------------------------------------------------- blueprints
let bps = [];
function drawBps() {
  const q = $("bp-q").value.trim().toLowerCase(), hide = $("bp-hide").checked;
  const list = $("bp-list");
  list.replaceChildren();
  const shown = bps.filter((b) => (!hide || !b.found) && (!q || [b.name, b.kind, b.where, b.needs].join(" ").toLowerCase().includes(q)));
  shown.sort((a, b) => Number(a.found) - Number(b.found) || a.name.localeCompare(b.name));
  for (const b of shown) {
    const li = document.createElement("li");
    li.className = b.found ? "done" : "";
    li.innerHTML = '<label class="check"><input type="checkbox"> <b></b></label><span class="chip"></span><span class="grow sub"></span><button class="btn small ghost-plain" type="button" title="Delete">✕</button>';
    li.querySelector("input").checked = !!b.found;
    li.querySelector("b").textContent = b.name;
    li.querySelector(".chip").textContent = b.kind;
    li.querySelector(".grow").textContent = [b.where && `Where: ${b.where}`, b.needs && `Needs: ${b.needs}`].filter(Boolean).join(" · ");
    li.querySelector("input").addEventListener("change", async (e) => { b.found = e.target.checked; bps = await setList("blueprints", bps); drawBps(); });
    li.querySelector("button").addEventListener("click", async () => { if (await ask(`Delete ${b.name} from the list?`, { ok: "Delete", danger: true })) { bps = await setList("blueprints", bps.filter((x) => x.id !== b.id)); drawBps(); } });
    list.appendChild(li);
  }
  const have = bps.filter((b) => b.found).length;
  $("bp-progress").textContent = bps.length ? `${have} of ${bps.length} found` : "";
  $("bp-count").textContent = bps.length ? `${have}/${bps.length}` : "";
  if (!bps.length) list.innerHTML = '<li class="sub">Nothing on the list yet.</li>';
}
$("bp-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  bps = await setList("blueprints", [...bps, { id: newId(), name: $("bp-name").value.trim(), kind: $("bp-kind").value, where: $("bp-where").value.trim(), needs: $("bp-needs").value.trim(), found: false }]);
  $("bp-name").value = ""; $("bp-where").value = ""; $("bp-needs").value = "";
  drawBps();
});
$("bp-q").addEventListener("input", drawBps);
$("bp-hide").addEventListener("change", drawBps);

async function reload(kind) {
  if (!kind || kind === "refinery") { jobs = await getList("refinery"); drawJobs(); }
  if (!kind || kind === "blueprints") { bps = await getList("blueprints"); drawBps(); }
}
const es = connectTelemetry({});
// Another window or the tablet changed a list, or a job was announced.
es.addEventListener("lists", (e) => reload(JSON.parse(e.data).kind).catch(() => {}));
reload().catch(() => {});
showTab(location.hash.slice(1) || localStorage.getItem("scdash.miningTab") || "sig");
