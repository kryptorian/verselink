// Boost page: live "what's holding FPS back" and the before/after test. Shows figures only; it
// never does anything in the game. Results are kept in this browser's own storage on this PC.
import { average, limitOf, sampleOf } from "./limit.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);
const KEY = "scdash.boostTests", SECONDS = 60, KEEP = 12;
let settings = [], recent = [], last = 0, lastFrame = 0, run = null;

export function setSettings(list) { settings = list; }

const placeOf = (f) => (f.actor?.state?.location?.hierarchy ?? []).map((l) => l.display_name).filter(Boolean).pop() ?? "";

export function onStatus(s) {
  if (s.state === "live" || s.state === "mock" || s.state === "replay") return;
  recent = [];
  idle("Waiting for the game…", "Start Star Citizen with telemetry connected to see this live.");
  if (run) stop("The game disconnected, so the test stopped.");
}

function idle(title, why, help = false) {
  $("limit").textContent = title;
  $("limit-why").textContent = why;
  $("limit-chip").textContent = "";
  $("perf-tiles").hidden = true;
  $("debug-help").hidden = !help;
  mark(null);
}

function mark(kind) {
  let done = 0;
  for (const tr of $("recs").children) tr.classList.toggle("first", !!kind && tr.dataset.helps.split(" ").includes(kind) && done++ < 3);
}

export function onFrame(f) {
  lastFrame = Date.now();
  if (lastFrame - last < 1000) return;
  last = lastFrame;
  const s = sampleOf(f);
  if (!s) {
    if (recent.length) recent = [];
    idle("The game isn't sending its FPS", "Open the game's console (the key above Tab), paste this and press Enter:", true);
    if (run) stop("The game stopped sending its FPS, so the test stopped.");
    return;
  }
  recent.push(s);
  if (recent.length > 5) recent.shift();
  show(average(recent));
  if (run) step(s, placeOf(f));
}

function show(a) {
  $("debug-help").hidden = true;
  const l = limitOf(a);
  $("limit").textContent = l.title;
  $("limit-chip").textContent = l.chip;
  const names = settings.filter((r) => r.helps.includes(l.kind)).slice(0, 3).map((r) => `${r.setting}: ${r.value}`);
  $("limit-why").textContent = l.why + (names.length && l.kind !== "cap" ? ` For your PC: ${names.join(", ")}.` : "") + (a.server != null && a.server < 10 ? " The game server is slow too: doors and enemies lag whatever you change." : "");
  mark(l.kind);
  const tiles = [["FPS", Math.round(a.fps)], ["Processor", `${a.cpu.toFixed(1)} ms`], ["Graphics card", a.gpu == null ? "—" : `${a.gpu.toFixed(1)} ms`], ["Video memory", a.vram == null ? "—" : `${Math.round(a.vram * 100)} %`], ["Server FPS", a.server == null ? "—" : Math.round(a.server)]];
  $("perf-tiles").hidden = false;
  $("perf-tiles").replaceChildren(...tiles.map(([k, v]) => {
    const d = document.createElement("div");
    d.className = "tile";
    d.innerHTML = '<span class="tag"></span><b></b>';
    d.children[0].textContent = k; d.children[1].textContent = v;
    return d;
  }));
}

// ---------------------------------------------------------------- before and after

const read = () => { try { const v = JSON.parse(localStorage.getItem(KEY)); return Array.isArray(v) ? v : []; } catch { return []; } };
const write = (v) => { try { localStorage.setItem(KEY, JSON.stringify(v)); } catch { /* storage off: the table still shows this visit */ } };
let tests = read();

function say(text, ok = true) { $("test-msg").textContent = text; $("test-msg").dataset.ok = ok; }

function stop(text) { run = null; $("test-go").textContent = "Measure"; say(text, false); }

function step(s, place) {
  run.list.push(s);
  if (run.place == null) run.place = place;
  else if (place !== run.place) run.moved = true;
  const left = SECONDS - run.list.length;
  if (left > 0) { say(`Measuring… ${left} s left. Stay where you are.`); return; }
  const a = average(run.list);
  tests.push({ name: run.name, place: run.place, moved: !!run.moved, at: Date.now(), fps: a.fps, low: a.low, limit: limitOf(a).chip });
  tests = tests.slice(-KEEP);
  write(tests);
  run = null;
  $("test-go").textContent = "Measure";
  $("test-name").value = "";
  say(verdict());
  draw();
}

/** The last result against the one before it. */
function verdict() {
  const n = tests.at(-1), o = tests.at(-2);
  if (!o) return `${Math.round(n.fps)} FPS on average. Now change one setting and measure again here.`;
  if (n.place !== o.place || n.moved) return "Done, but you moved or were in a different place, so the two can't be compared.";
  const p = (n.fps / o.fps - 1) * 100;
  if (Math.abs(p) < 4) return `${n.name} made no real difference (${p >= 0 ? "+" : ""}${p.toFixed(0)} %).`;
  return p > 0 ? `${n.name} helped: ${p.toFixed(0)} % more FPS.` : `${n.name} made it slower: ${(-p).toFixed(0)} % less FPS.`;
}

function draw() {
  $("test-table").hidden = !tests.length;
  $("tests").replaceChildren(...tests.map((t, i) => {
    const o = tests[i - 1], tr = document.createElement("tr");
    tr.innerHTML = "<td></td><td></td><td></td><td></td><td class='act'><button class='btn small ghost-plain' type='button' title='Remove'>✕</button></td>";
    const same = o && o.place === t.place && !t.moved && !o.moved, p = same ? (t.fps / o.fps - 1) * 100 : 0;
    tr.children[0].textContent = t.name + (t.place ? ` · ${t.place}` : "");
    tr.children[1].textContent = Math.round(t.fps);
    tr.children[2].textContent = Math.round(t.low);
    tr.children[3].textContent = !o ? "start" : same ? `${p >= 0 ? "+" : ""}${p.toFixed(0)} %` : o.place === t.place ? "you moved" : "other place";
    if (same && Math.abs(p) >= 4) tr.children[3].dataset.ok = String(p > 0);
    tr.querySelector("button").onclick = () => { tests.splice(i, 1); write(tests); draw(); };
    return tr;
  }));
}

$("test-go").onclick = () => {
  if (run) return stop("Test stopped.");
  if (!recent.length || Date.now() - lastFrame > 5000) return say("Connect to the game with its FPS showing first.", false);
  run = { name: $("test-name").value.trim() || (tests.length ? `Test ${tests.length + 1}` : "Before"), list: [], place: null };
  $("test-go").textContent = "Stop";
  say(`Measuring… ${SECONDS} s left. Stay where you are.`);
};
$("test-clear").onclick = async () => { if (tests.length && await ask("Clear all test results?", { ok: "Clear", danger: true })) { tests = []; write(tests); draw(); say(""); } };
$("copy-cmd").onclick = async () => {
  try { await navigator.clipboard.writeText($("debug-cmd").value); } catch { $("debug-cmd").select(); document.execCommand("copy"); }
  $("copy-cmd").textContent = "Copied";
  setTimeout(() => { $("copy-cmd").textContent = "Copy"; }, 2000);
};
draw();
