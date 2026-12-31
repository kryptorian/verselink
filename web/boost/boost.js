// Boost page: power plan, heavy apps (close on press), Windows game settings, shader cache.
import { inWords, onPick, openMoves } from "/command/moves.js";
import { connectTelemetry } from "../common.js";
import { onFrame, onStatus, setSettings } from "./perf.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);

async function api(path, body) {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(data.error || `Error ${r.status}`);
  return data;
}

async function act(path, body, msgEl) {
  try { const r = await api(path, body); msgEl.textContent = r.message ?? "Done."; msgEl.dataset.ok = true; }
  catch (err) { msgEl.textContent = err.message; msgEl.dataset.ok = false; }
  await load();
}

async function load() {
  const b = await api("/api/boost");
  const p = b.power;
  if (!p.available) {
    $("plan-chip").textContent = "";
    $("power-on").disabled = $("power-off").disabled = $("auto").disabled = true;
    $("power-msg").textContent = p.error || "Power plans aren't available here.";
  } else {
    $("plan-chip").textContent = p.active ? p.active.name : "";
    $("power-on").disabled = !p.fast || (p.active && p.fast.guid === p.active.guid);
    $("power-on").textContent = p.fast ? `Use ${p.fast.name}` : "No High performance plan";
    $("power-off").disabled = !p.saved;
    $("power-off").textContent = p.saved ? `Restore ${p.saved.name}` : "Restore my plan";
    $("auto").disabled = !p.fast;
  }
  $("auto").checked = b.auto;

  const c = b.checks;
  const row = (label, state, page, good) => {
    const li = document.createElement("li");
    li.innerHTML = "<span></span><b></b><button class='btn small' type='button'>Open Settings</button>";
    li.children[0].textContent = label;
    li.children[1].textContent = state == null ? "unknown" : state ? "on" : "off";
    li.children[1].dataset.ok = state == null ? "" : String(state === good);
    li.children[2].onclick = () => act("/api/boost/settings", { page }, $("power-msg"));
    return li;
  };
  $("checks").replaceChildren(row("Game Mode (recommended on)", c.gameMode, "gamemode", true), row("Hardware-accelerated GPU scheduling (usually best on; try off if you get stutters)", c.gpuScheduling, "graphics", true), row("Background recording (recommended off)", c.recording, "capture", false), row("Power mode", null, "power", true));
  $("checks").lastChild.children[1].textContent = "check";

  const s = b.shader;
  $("shader-chip").textContent = s.exists ? `${s.sizeMb} MB` : "empty";
  $("shader-folder").textContent = s.folder ? `Folder: ${s.folder}` : "";
  $("clear-shaders").disabled = !s.exists || b.gameRunning;
  if (b.gameRunning) $("shader-msg").textContent = "Star Citizen is running: close it to clear the cache.";
}

async function loadApps() {
  const tb = $("apps");
  $("refresh-apps").disabled = true;
  try {
    const apps = await api("/api/boost/apps");
    tb.replaceChildren();
    if (!apps.length) tb.innerHTML = "<tr><td colspan='4' class='sub'>Nothing heavy running. Nice.</td></tr>";
    for (const a of apps) {
      const tr = document.createElement("tr");
      tr.innerHTML = "<td></td><td></td><td></td><td class='act'><button class='btn small' type='button'>Close</button> <button class='btn small ghost' type='button' hidden>Force close</button></td>";
      tr.children[0].textContent = a.name;
      tr.children[1].textContent = a.memMb >= 1024 ? `${(a.memMb / 1024).toFixed(1)} GB` : `${a.memMb} MB`;
      tr.children[2].textContent = `${a.cpu.toFixed(0)} %`;
      const [close, force] = tr.querySelectorAll("button");
      close.onclick = async () => {
        close.disabled = true;
        try {
          const r = await api("/api/boost/close", { pid: a.pid, name: a.name, started: a.started, force: false });
          $("apps-msg").textContent = r.message; $("apps-msg").dataset.ok = true;
          setTimeout(loadApps, 4000);
        } catch (err) {
          $("apps-msg").textContent = err.message; $("apps-msg").dataset.ok = false;
          force.hidden = false;
        }
        close.disabled = false;
      };
      force.onclick = async () => {
        if (!(await ask(`Force close ${a.name}? Unsaved work in it will be lost.`, { ok: "Force close", danger: true }))) return;
        try { const r = await api("/api/boost/close", { pid: a.pid, name: a.name, started: a.started, force: true }); $("apps-msg").textContent = r.message; }
        catch (err) { $("apps-msg").textContent = err.message; }
        loadApps();
      };
      tb.appendChild(tr);
    }
  } catch (err) { $("apps-msg").textContent = err.message; }
  $("refresh-apps").disabled = false;
}

$("power-on").onclick = () => act("/api/boost/power-on", {}, $("power-msg"));
$("power-off").onclick = () => act("/api/boost/power-off", {}, $("power-msg"));
$("auto").onchange = (e) => act("/api/boost/auto", { on: e.target.checked }, $("power-msg"));
$("clear-shaders").onclick = async () => { if (await ask("Clear Star Citizen's shader cache? The next game start loads slower while it rebuilds.", { ok: "Clear cache" })) act("/api/boost/clear-shaders", {}, $("shader-msg")); };
$("refresh-apps").onclick = loadApps;

// Performance Mode: VerseLink's own load (theme.js).
const perfOn = document.documentElement.classList.contains("perf");
$("perf-mode").checked = perfOn;
$("perf-chip").textContent = perfOn ? "On" : "Off";
$("perf-mode").onchange = async (e) => {
  try { await window.scdashSetPerf(e.target.checked); }
  catch (err) { e.target.checked = perfOn; $("perf-msg").textContent = err.message; $("perf-msg").dataset.ok = false; }
};

// What moves on the squad's table is picked on its own.
const movesNow = () => { $("table-moves-now").textContent = inWords(); };
$("table-moves").onclick = openMoves;
onPick(movesNow);
movesNow();

// This PC and the settings that suit it.
function recRows(tbody, list) {
  tbody.replaceChildren(...list.map((r) => {
    const tr = document.createElement("tr");
    tr.dataset.helps = r.helps.join(" ");
    tr.innerHTML = "<td><b></b><span></span></td><td></td>";
    tr.querySelector("b").textContent = r.setting;
    tr.querySelector("span").textContent = r.why;
    tr.lastChild.textContent = r.value;
    return tr;
  }));
}

async function loadPc() {
  let d;
  try { d = await api("/api/boost/pc"); } catch (err) { $("pc-msg").textContent = err.message; $("pc-msg").dataset.ok = false; return; }
  const { pc, gpu } = d, gb = (mb) => Math.round(mb / 1024);
  const low = [gpu && (gpu.integrated || gb(gpu.vramMb) < 8) && "its graphics card", pc.ramMb > 0 && gb(pc.ramMb) <= 16 && `${gb(pc.ramMb)} GB of memory`].filter(Boolean);
  if (low.length && !perfOn) $("perf-msg").textContent = `Recommended for this PC, because of ${low.join(" and ")}.`;
  $("gpu-chip").textContent = gpu ? { nvidia: "NVIDIA", amd: "AMD", intel: "Intel" }[gpu.vendor] ?? "" : "";
  const parts = pc.gpus.map((g) => ["Graphics card", `${g.name}${g.integrated ? " (built into the processor)" : ` · ${gb(g.vramMb)} GB`}${g.driver ? ` · driver ${g.driver}` : ""}`]);
  if (!parts.length) parts.push(["Graphics card", "Couldn't read it on this PC."]);
  if (pc.cpu) parts.push(["Processor", `${pc.cpu} · ${pc.threads} threads`]);
  if (pc.game) parts.push(["Game", pc.game.folder]);
  $("pc-parts").replaceChildren(...parts.flatMap(([k, v]) => { const a = document.createElement("dt"), b = document.createElement("dd"); a.textContent = k; b.textContent = v; return [a, b]; }));
  $("pc-notes").replaceChildren(...d.notes.map((n) => {
    const li = document.createElement("li");
    li.innerHTML = "<span></span><b></b>";
    li.children[0].textContent = `${n.label}: ${n.detail}`;
    li.children[1].textContent = n.ok ? "ok" : "look";
    li.children[1].dataset.ok = String(n.ok);
    if (n.page) {
      const b = document.createElement("button");
      b.className = "btn small"; b.type = "button"; b.textContent = "Open Settings";
      b.onclick = () => act("/api/boost/settings", { page: n.page }, $("pc-msg"));
      li.append(b);
    }
    return li;
  }));
  const ch = d.choice;
  $("choice").hidden = !ch.offer && !ch.saved;
  $("gpu-on").disabled = !ch.found || ch.high === true;
  $("gpu-on").textContent = !ch.found ? "Star Citizen not found" : ch.high ? "Star Citizen uses the fast card" : "Use the fast card for Star Citizen";
  $("gpu-off").disabled = !ch.saved;
  $("settings-card").hidden = !d.settings.length;
  recRows($("recs"), d.settings);
  $("driver-box").hidden = !d.driver.length;
  $("driver-title").textContent = gpu?.vendor === "nvidia" ? "In the NVIDIA app or Control Panel:" : "In AMD Software (Adrenalin):";
  recRows($("driver-recs"), d.driver);
  setSettings(d.settings);
}
$("gpu-on").onclick = async () => { await act("/api/boost/gpu-on", {}, $("pc-msg")); loadPc(); };
$("gpu-off").onclick = async () => { await act("/api/boost/gpu-off", {}, $("pc-msg")); loadPc(); };

load();
loadPc();
loadApps();
connectTelemetry({ onFrame, onStatus });
