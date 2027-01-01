// The Gallery's black box section: saved last minutes, and how they are recorded.
import { connectTelemetry } from "../common.js";
import { KINDS, RECORDERS, openReplay } from "../blackbox.js";

const $ = (id) => document.getElementById(id);
async function api(path, body) {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `Error ${r.status}`);
  return v;
}
const msg = (t) => { $("bb-msg").textContent = t; };

const keyName = (e) => {
  const c = e.code;
  if (/^Key[A-Z]$/.test(c)) return c.slice(3);
  if (/^Digit\d$/.test(c)) return c.slice(5);
  if (/^F\d{1,2}$/.test(c)) return c;
  if (/^Numpad\d$/.test(c)) return c;
  return { Home: "Home", End: "End", Insert: "Insert", PageUp: "PageUp", PageDown: "PageDown" }[c] ?? null;
};

let info = { items: [], settings: {} };

/** One curve as a path in a 100 × 30 box. Gaps stay gaps. */
function spark(list, ratio) {
  const max = ratio ? 1 : Math.max(1, ...list.filter((v) => v != null));
  let d = "", pen = false;
  list.forEach((v, i) => {
    if (v == null) return;
    d += `${pen ? "L" : "M"}${((i / Math.max(1, list.length - 1)) * 100).toFixed(1)} ${(28 - 26 * Math.min(1, Math.max(0, v / max))).toFixed(1)}`;
    pen = true;
  });
  return d;
}

function tile(it) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "bb-item";
  b.dataset.k = it.kind;
  // What tells the story best: speed in a ship, health on foot.
  const fly = (it.speed ?? []).some((v) => v != null);
  const line = fly ? it.speed : it.hp ?? [];
  const zero = ((0 - it.from) / Math.max(1, it.to - it.from)) * 100;
  b.innerHTML = `<span class="bb-top"><b></b><em></em></span><svg viewBox="0 0 100 30" preserveAspectRatio="none" aria-hidden="true"><line x1="${zero}" x2="${zero}" y1="0" y2="30"/><path d="${spark(line, !fly)}"/></svg><span class="bb-lab"></span><span class="bb-info"><span></span><small></small></span><i class="bb-play">▶</i>`;
  b.querySelector("b").textContent = KINDS[it.kind]?.title ?? "Black box";
  b.classList.toggle("unsaved", !!it.unsaved);
  b.querySelector("em").textContent = [it.unsaved && "Not saved yet", it.keep && "Kept", it.demo && "Practice data"].filter(Boolean).join(" · ");
  b.querySelector(".bb-lab").textContent = fly ? "Speed" : "Health";
  b.querySelector(".bb-info span").textContent = [it.ship || "On foot", it.place].filter(Boolean).join(" · ");
  b.querySelector("small").textContent = `${when(it.atMs)} · ${it.video ? "with video" : "no video"}`;
  b.title = it.cause || "";
  b.addEventListener("click", () => openReplay(it.id));
  if (!it.unsaved) return b;
  const box = document.createElement("div"), row = document.createElement("div");
  box.className = "bb-wait"; row.className = "bb-acts2";
  for (const [name, what, cls] of [["Save it", "savethis", "btn small primary"], ["Don't save", "delete", "btn small"]]) {
    const x = document.createElement("button");
    x.type = "button"; x.className = cls; x.textContent = name;
    x.addEventListener("click", async () => { x.disabled = true; try { await api(`/api/blackbox/${what}`, { id: it.id }); msg(what === "savethis" ? "Saved." : "Not saved."); } catch (e) { msg(e.message); } load(); });
    row.append(x);
  }
  box.append(b, row);
  return box;
}

// Linux has none of the three Windows recorders, but OBS and GPU Screen Recorder can do the same.
let linux = false;
fetch("/api/window").then((r) => r.json()).then((w) => {
  linux = w.os === "linux";
  if (!linux) return;
  for (const v of ["nvidia", "amd", "gamebar"]) $("bb-recorder").querySelector(`[value="${v}"]`).remove();
  $("bb-recorder").querySelector('[value="auto"]').textContent = "OBS, GPU Screen Recorder or another";
  $("bb-folder").placeholder = "/home/you/Videos/Star Citizen";
  load();
}).catch(() => {});

async function load() {
  try { info = await api("/api/blackbox"); } catch (e) { msg(e.message); return; }
  const n = info.items.length, open = info.items.filter((x) => x.unsaved).length;
  $("bb-count").textContent = [n - open && `${n - open} saved`, open && `${open} not saved yet`].filter(Boolean).join(" · ");
  $("bb-list").replaceChildren(...info.items.map(tile));
  $("bb-empty").hidden = n > 0;
  $("bb-save").disabled = !info.recording;
  $("bb-save").title = info.recording ? "Save the last minute now" : info.settings.on ? "Works while the game is sending telemetry" : "Turn recording on first";
  const s = info.settings;
  $("bb-on").checked = s.on; $("bb-damage").checked = s.damage; $("bb-after").value = s.after; $("bb-auto-save").value = s.auto;
  $("bb-auto-note").textContent = { save: "", ask: "It waits in this list until you press “Save it”. What you don't save is gone when you close VerseLink. “Save the last minute” by voice or your shortcut within a minute saves it too.", off: "Only “Save the last minute”, your voice or your recorder's shortcut saves something." }[s.auto];
  $("bb-damage").disabled = s.auto === "off"; $("bb-after-row").hidden = s.auto === "off"; $("bb-remind").checked = s.remind;
  $("bb-recorder").value = s.recorder;
  if (document.activeElement !== $("bb-folder")) $("bb-folder").value = s.folder;
  const r = RECORDERS[s.recorder];
  $("bb-help").textContent = r ? `Right after something happens, ${spare(s.replayKey) && s.pressKey ? "say “save clip”" : `press ${s.replayKey || r.keys}`}. ${r.setup} VerseLink doesn't record video itself.`
    : s.recorder === "off" ? "Replays show without video."
    : linux ? "Finds videos in your Videos folder by their time. In OBS switch on the Replay Buffer (Settings › Output) and give it a key, then press that key yourself right after something happens. VerseLink doesn't record video itself."
    : "Finds videos from all three. Pick your own recorder to see its key here and to be reminded by voice.";
  $("bb-dir").textContent = info.dir;
  where(s);
  shortcuts(s);
  $("bb-press").checked = s.pressKey; $("bb-press").disabled = !s.replayKey;
  $("bb-desktop").hidden = s.recorder !== "amd" || !s.replayKey || !s.pressKey;
  // Game Bar's shortcut has the Windows key in it, which can't be set here.
  $("bb-key-row").hidden = s.recorder === "off" || s.recorder === "gamebar";
  $("bb-choose").hidden = s.recorder === "off";
  $("bb-auto").hidden = !s.folder || s.recorder === "off";
  $("bb-remind-row").hidden = !r;
  window.dispatchEvent(new CustomEvent("scdash-bb-info", { detail: info }));
}
// Shortcuts that no hand presses by accident in the game, then the recorders' own standard ones.
const SAFE = ["Ctrl+Alt+F10", "Ctrl+Alt+F8", "Ctrl+Alt+F7", "Ctrl+Alt+Home", "Ctrl+Alt+Insert"];
/** Keys no keyboard has: the only ones VerseLink presses while the game is in front, and only when asked by voice. */
const SPARE = ["F13", "F14", "F15"], spare = (k) => /^F(1[3-9]|2[0-4])$/.test(k);
const USUAL = { amd: "Ctrl+Shift+S", nvidia: "Alt+F10" };
const lastKey = (k) => k.split("+").pop();
/** Letters and digits with only Ctrl or Shift: keys that are held in the game anyway. */
const risky = (k) => /^(Ctrl\+|Shift\+)*[A-Z0-9]$/.test(k);
let ownKeys = false;

function shortcuts(s) {
  const pick = $("bb-key-pick"), now = s.replayKey;
  // Push-to-talk also hears its key when Ctrl or Alt is held with it.
  const list = SAFE.filter((k) => lastKey(k) !== lastKey(info.voiceKey || "F9"));
  const usual = USUAL[s.recorder];
  if (usual && !list.includes(usual)) list.push(usual);
  if (!linux) list.push(...SPARE);
  if (now && !list.includes(now)) list.push(now);
  pick.replaceChildren(new Option("Not set", ""), ...list.map((k) => new Option(k === usual ? `${k} (your recorder's standard)` : spare(k) ? `${k} (VerseLink presses it for you)` : k, k)), new Option("Other: press my own keys", "own"));
  pick.value = ownKeys ? "own" : now;
  $("bb-key-own").hidden = !ownKeys;
  if (document.activeElement !== $("bb-key")) $("bb-key").value = now || "Click here";
  $("bb-key-warn").hidden = !risky(now);
  $("bb-f13-press").hidden = !spare(now);
  $("bb-key-warn").textContent = `${now} is easy to press by accident: Ctrl, Shift and ${lastKey(now)} are also keys you hold in the game. A choice with Ctrl+Alt is safer.`;
  $("bb-key-where").textContent = s.recorder === "amd" ? " (AMD Software › Hotkeys)" : "";
}
const FROM = { you: "your choice", amd: "set in AMD Software", usual: "usual place" };
const when = (ms) => new Date(ms).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });

/** Which folders are looked in for videos, and the newest one found there. */
function where(s) {
  const off = s.recorder === "off";
  $("bb-folders").replaceChildren(...(off ? [] : info.folders ?? []).map((f, i) => {
    const row = document.createElement("div"), path = document.createElement("code"), from = document.createElement("small"), b = document.createElement("button");
    path.textContent = f.path; from.textContent = FROM[f.from] ?? "";
    b.type = "button"; b.className = "btn small"; b.textContent = "Open folder";
    b.addEventListener("click", () => openDir(i));
    row.append(path, from, b);
    return row;
  }));
  if (off) $("bb-folders").textContent = "Video is off in the black box settings.";
  else if (!info.folders?.length) $("bb-folders").textContent = "No folder found. Press “Look in another folder…”.";
}
async function openDir(which) { try { await api("/api/blackbox/opendir", { which }); } catch (e) { msg(e.message); } }

async function set(patch) {
  try { await api("/api/blackbox/settings", patch); msg("Saved."); } catch (e) { msg(e.message); }
  load();
}

for (const k of ["on", "damage", "remind"]) $(`bb-${k}`).addEventListener("change", (e) => set({ [k]: e.target.checked }));
$("bb-auto-save").addEventListener("change", (e) => set({ auto: e.target.value }));
for (const k of ["after", "recorder"]) $(`bb-${k}`).addEventListener("change", (e) => set({ [k]: e.target.value }));
$("bb-folder-form").addEventListener("submit", (e) => { e.preventDefault(); set({ folder: $("bb-folder").value.trim() }); });
$("bb-dir-open").addEventListener("click", () => openDir(null));
$("bb-choose").addEventListener("click", async () => {
  // Without Windows' own folder window: type it.
  if (!info.canPick) { $("bb-folder-form").hidden = !$("bb-folder-form").hidden; if (!$("bb-folder-form").hidden) $("bb-folder").focus(); return; }
  try { await api("/api/blackbox/choose", {}); msg(""); } catch (e) { msg(e.message); $("bb-folder-form").hidden = false; }
  load();
});
$("bb-auto").addEventListener("click", () => set({ folder: "" }));
$("bb-press").addEventListener("change", (e) => set({ pressKey: e.target.checked }));
$("bb-key-pick").addEventListener("change", (e) => {
  ownKeys = e.target.value === "own";
  if (ownKeys) { shortcuts(info.settings); $("bb-key").focus(); } else set({ replayKey: e.target.value });
});
$("bb-key").addEventListener("focus", () => { $("bb-key").value = "Press the keys…"; });
$("bb-key").addEventListener("blur", () => { $("bb-key").value = info.settings.replayKey || "Click here"; });
$("bb-key").addEventListener("keydown", (e) => {
  if (e.key === "Tab") return;
  e.preventDefault();
  if (e.key === "Escape") { $("bb-key").blur(); return; }
  const k = keyName(e);
  if (!k) return; // still holding Ctrl, Alt or Shift
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean);
  if (!mods.length && !/^F\d/.test(k)) { msg("Use Ctrl, Alt or Shift with it, or an F key, so normal typing never saves anything."); return; }
  info.settings.replayKey = [...mods, k].join("+");
  ownKeys = false;
  $("bb-key").blur();
  set({ replayKey: info.settings.replayKey });
});
$("bb-f13-press").addEventListener("click", async () => {
  try { await api("/api/blackbox/presskey", {}); msg("Now click the hotkey's box in your recorder. The key is pressed once in 5 seconds."); } catch (e) { msg(e.message); }
});
$("bb-example").addEventListener("click", () => openReplay("example"));
$("bb-save").addEventListener("click", async () => {
  $("bb-save").disabled = true;
  try {
    const v = await api("/api/blackbox/save", {});
    msg(v.key?.error && !v.video ? `Saved, but your recorder's shortcut wasn't pressed: ${v.key.error}` : v.already ? "This minute was already saved, so that replay opened." : v.video ? `Saved with your video ${v.video}.` : "Saved.");
    await load(); openReplay(v.id);
  } catch (e) { msg(e.message); load(); }
});
window.addEventListener("scdash-blackbox", load);
// Kept or deleted in the replay.
new MutationObserver((l) => { if (l.some((m) => [...m.removedNodes].some((n) => n.id === "bb-modal"))) load(); }).observe(document.body, { childList: true });
connectTelemetry({ onStatus: load });
load();
