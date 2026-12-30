// Copilot page: alert settings, voice commands (typed here to try them), local AI, and a log of
// what the copilot said. Nothing here presses a game action except a phrase the player sends.
import { connectTelemetry, SPEAK_KEY, playNeural } from "../common.js";
import { mountVoiceBar } from "../voicebar.js";
import { setupAi } from "./ai.js";
import { setupTeach } from "./teach.js";
import { setupMusic } from "./playlists.js";
import { setupKills } from "./kills.js";
import { setupRoleplay } from "./roleplay.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);
const ALERTS = [
  ["combat", "Combat: being hit (once, after a calm; quiet for the rest of the fight), missiles"],
  ["vitals", "Vitals: \"heal yourself\" after a fight, oxygen, health, food, water, downed"],
  ["helmet", "Helmet: when there's nothing to breathe and your oxygen drops"],
  ["air", "Air: whether you can breathe where you get out, and cold, heat or radiation"],
  ["preflight", "Pre-flight check: doors, shields, fuel and faults as you take off; landing gear left down"],
  ["service", "Repair and restock: after you land, when the hull is damaged, or decoys, noise, missiles or fuel are low"],
  ["gforce", "G-force: only when very high G is held and you may black out"],
  ["ship", "Ship: hull damage"],
  ["shieldAlerts", "Shields: a side low or down, all shields low or down, and when they're back up (not in NAV mode or with shields powered off)"],
  ["quantum", "Quantum: departure, shortly before arrival, arrival"],
  ["approach", "Marker in space: \"nearing\", a countdown and \"cut engines now\". You do it yourself, or say \"engines off\""],
  ["lag", "Lag: when it's the server or your connection, not your PC (needs the game's debug info on)"],
  ["contracts", "Contracts: new objective"],
  ["cheers", "Cheers: \"another one bites the dust\" when a kill objective counts up, a summary of finished objectives, contracts, payments"],
  ["killWords", "Kill words: praise when you call out a kill, and \"save clip\". Keeps the microphone open while you track a contract"],
];
let messages = [], limits = [], renderKills = null, renderRole = null, onRoleCard = null;
let settings = null;
// Linux has no built-in speech engine: other texts, and only the app's own recogniser.
let linux = false;
fetch("/api/window").then((r) => r.json()).then((w) => {
  linux = w.os === "linux";
  if (!linux) return;
  $("voice-engine").querySelector('[value="windows"]').textContent = "speech-dispatcher (if installed)";
  $("listen-engine").querySelector('[value="windows"]').remove();
}).catch(() => {});

async function api(path, body) {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(data.error || `Error ${r.status}`);
  return data;
}

async function save(patch, msgEl) {
  const next = { ...settings, ...patch, alerts: { ...settings.alerts, ...(patch.alerts ?? {}) } };
  try {
    await api("/api/copilot/settings", next);
    settings = next;
    if (msgEl) msgEl.textContent = "Saved.";
    render();
  } catch (err) {
    if (msgEl) msgEl.textContent = err.message;
    throw err;
  }
}

function render() {
  const box = $("alert-toggles");
  // Built again after each change: keep what is open, and the field in use.
  const open = new Set([...box.querySelectorAll("details[open]")].map((d) => d.dataset.group));
  const focus = box.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  box.replaceChildren();
  for (const [key, label] of ALERTS) {
    const l = document.createElement("label");
    l.className = "check";
    l.innerHTML = `<input type="checkbox"> <span></span>`;
    l.querySelector("span").textContent = label;
    const cb = l.querySelector("input");
    cb.checked = !!settings.alerts[key];
    cb.onchange = () => save({ alerts: { [key]: cb.checked } }).catch(() => { cb.checked = !cb.checked; });
    const row = document.createElement("div");
    row.className = "alert-row";
    row.append(l);
    const list = limits.filter((x) => x.group === key);
    if (list.length) row.append(limitBox(key, list, open.has(key)));
    box.appendChild(row);
  }
  if (focus) box.querySelector(`[data-id="${focus}"]`)?.focus();
  renderKills?.();
  renderRole?.();
  $("limits-reset").hidden = !Object.keys(settings.alerts.limits ?? {}).length;
  renderWords();
  $("voice-show").checked = settings.voiceShow;
  $("voice-key").value = settings.voiceKey;
  $("key-chip").textContent = `push-to-talk: ${settings.voiceKey}`;
  $("ai-url").value = settings.aiUrl;
  $("ai-model").value = settings.aiModel;
  $("voice-engine").value = settings.voiceEngine;
  $("listen-engine").value = !linux && settings.listenEngine === "windows" ? "windows" : settings.listenModel;
  if ($("neural-voice").options.length) $("neural-voice").value = settings.neuralVoice;
  $("voice-speed").value = settings.voiceSpeed;
  $("speed-out").textContent = `${Number(settings.voiceSpeed).toFixed(2)}×`;
}

// ---------------------------------------------------------------- when an alert speaks

function saveLimits(next) {
  $("limit-msg").textContent = "";
  return save({ alerts: { limits: next } }, $("limit-msg")).catch(() => render());
}
const NOTES = {
  service: "Hull, fuel, decoys and noise come from the game. Missiles don't: the game only lists weapons, with no \"missiles left\" number. The app compares that list with the longest one it has seen on this ship since it started, and reminds you if it got shorter. If you started with empty racks, or the list doesn't shrink when you fire, it can't tell. It also can't tell whether there is a repair shop where you landed.",
  shieldAlerts: "Percent of the full strength with every shield generator on. If you run with fewer generators, lower the \"back up\" value.",
  gforce: "The game doesn't tell the app when you are blacking out, and your suit changes how much you can take. Too early: raise these. No warning before a blackout: lower them. The Dashboard's G-force panel shows your peak.",
  lag: "The Dashboard still shows it at once. This is only about when the copilot speaks.",
  approach: "Only for a waypoint in space, and only words: the app never switches the engines by itself. The spot is an estimate from your last two /showlocation and your speed. A quantum jump covers thousands of km a second, so there it's rough: \"now\" can be far from the marker.",
  killWords: "The game doesn't tell apps about kills, so only what you call out counts. If the game itself counts for the contract (\"3/5\"), you hear one cheer, not two.",
  cheers: "A summary says how many objectives and in what time. The end of a contract always counts what you did for it.",
};
function limitBox(group, list, open) {
  const mine = settings.alerts.limits ?? {};
  const d = document.createElement("details");
  d.className = "limits";
  d.dataset.group = group;
  d.open = open;
  d.innerHTML = "<summary>When</summary>";
  d.classList.toggle("changed", list.some((x) => x.id in mine));
  for (const x of list) {
    const r = document.createElement("label");
    r.className = "limit";
    r.classList.toggle("changed", x.id in mine);
    r.innerHTML = `<span></span><input type="number"><span class="limit-unit"></span><button type="button" class="btn small ghost">↺</button>`;
    const [name, input, unit, back] = r.children;
    name.textContent = x.label;
    unit.textContent = x.unit;
    Object.assign(input, { min: x.min, max: x.max, step: x.step, value: mine[x.id] ?? x.standard });
    input.dataset.id = x.id;
    const set = (v) => { const next = { ...mine }; if (v === x.standard) delete next[x.id]; else next[x.id] = v; saveLimits(next); };
    input.onchange = () => { if (input.value === "") { input.value = mine[x.id] ?? x.standard; return; } set(Number(input.value)); };
    back.title = `Back to ${x.standard} ${x.unit}`;
    back.setAttribute("aria-label", back.title);
    back.onclick = (e) => { e.preventDefault(); set(x.standard); };
    d.append(r);
  }
  if (NOTES[group]) { const p = document.createElement("p"); p.className = "sub"; p.textContent = NOTES[group]; d.append(p); }
  return d;
}

// ---------------------------------------------------------------- the player's own words

const wording = () => ({ texts: { ...settings.alerts.wording?.texts }, muted: [...(settings.alerts.wording?.muted ?? [])] });
function saveWords(w) {
  $("own-msg").textContent = "";
  return save({ alerts: { wording: w } }, $("own-msg"));
}
function buildWords() {
  const box = $("own-list");
  for (const [key, label] of ALERTS) {
    const list = messages.filter((m) => m.group === key);
    if (!list.length) continue;
    const h = document.createElement("div");
    h.className = "tag";
    h.textContent = label.split(":")[0];
    box.append(h);
    for (const m of list) {
      const row = document.createElement("div");
      row.className = "own-row";
      row.dataset.id = m.id;
      row.innerHTML = `<label class="check"><input type="checkbox"> <span></span></label><div class="own-edit"><textarea rows="1" maxlength="300" spellcheck="true"></textarea><button type="button" class="btn small own-hear" title="Hear it">▶</button><button type="button" class="btn small ghost own-back" title="Back to the standard text">↺</button></div><div class="own-vars"></div>`;
      const on = row.querySelector("input"), text = row.querySelector("textarea");
      row.querySelector("label span").textContent = m.when;
      text.setAttribute("aria-label", m.when);
      text.placeholder = m.text;
      const grow = () => { text.style.height = "auto"; if (text.scrollHeight) text.style.height = `${text.scrollHeight + 2}px`; };
      const store = () => {
        const w = wording(), v = text.value.trim();
        if (v === (w.texts[m.id] ?? m.text)) return;
        if (!v || v === m.text) delete w.texts[m.id]; else w.texts[m.id] = v;
        saveWords(w).catch(() => {});
      };
      on.onchange = () => { const w = wording(); w.muted = w.muted.filter((x) => x !== m.id); if (!on.checked) w.muted.push(m.id); saveWords(w).catch(() => { on.checked = !on.checked; }); };
      text.oninput = grow;
      text.onfocus = grow;
      text.onchange = store;
      text.onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); text.blur(); } };
      row.querySelector(".own-hear").onclick = () => api("/api/copilot/test", { id: m.id, text: text.value.trim() || m.text }).catch((e) => { $("own-msg").textContent = e.message; });
      row.querySelector(".own-back").onclick = () => { text.value = m.text; grow(); store(); };
      for (const v of m.vars) {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "chip";
        b.textContent = `{${v.name}}`;
        b.title = `For example: ${v.example}`;
        // Keeps the cursor where it was in the text.
        b.onpointerdown = (e) => e.preventDefault();
        b.onclick = () => { text.focus(); text.setRangeText(`{${v.name}}`, text.selectionStart, text.selectionEnd, "end"); grow(); };
        row.querySelector(".own-vars").append(b);
      }
      box.append(row);
    }
  }
  $("own-words").addEventListener("toggle", () => { for (const t of box.querySelectorAll("textarea")) t.oninput(); });
  $("own-reset").onclick = async () => { if (await ask("Put every alert back to the standard text, and switch the unticked ones on again?", { ok: "Put back" })) saveWords({ texts: {}, muted: [] }).catch(() => {}); };
}
function renderWords() {
  const w = wording();
  for (const row of $("own-list").querySelectorAll(".own-row")) {
    const m = messages.find((x) => x.id === row.dataset.id), text = row.querySelector("textarea");
    row.querySelector("input").checked = !w.muted.includes(m.id);
    if (document.activeElement !== text) { text.value = w.texts[m.id] ?? m.text; text.oninput(); }
    row.classList.toggle("changed", m.id in w.texts);
    row.classList.toggle("muted", w.muted.includes(m.id) || !settings.alerts[m.group]);
  }
  const n = Object.keys(w.texts).length + w.muted.length;
  $("own-count").hidden = !n;
  $("own-count").textContent = `${n} changed`;
}

let listenTimer = null;
async function refreshListen() {
  const v = await api("/api/listen");
  const msg = $("listen-status");
  const windows = !linux && settings?.listenEngine === "windows";
  const m = v.models.find((x) => x.id === v.model);
  $("listen-about").textContent = windows ? "The speech recognition that comes with Windows. It only knows the phrases on the list." : `${ABOUT_LISTEN[v.model] ?? ""} Uses about ${m.memoryMb} MB of memory and ${m.diskMb} MB on the disk.`;
  $("listen-progress").hidden = !v.downloading;
  $("listen-progress").value = v.progress;
  $("listen-download").hidden = v.installed || windows;
  $("listen-download").textContent = `Download ${v.name} (${m.sizeMb} MB)`;
  $("listen-download").disabled = v.downloading;
  $("listen-remove").hidden = !v.installed || windows;
  $("listen-remove").textContent = `Remove ${v.name} files`;
  $("listen-remove").disabled = v.downloading;
  $("mic-test").disabled = !v.ready;
  const instead = v.active ? `Until then, ${v.activeName} is used.` : linux ? "" : "Until then, Windows speech is used.";
  if (v.unpacking) msg.textContent = `Unpacking ${v.downloadingName}… This can take a minute.`;
  else if (v.downloading) msg.textContent = `Downloading ${v.downloadingName}… ${Math.round(v.progress * 100)}% of ${v.sizeMb} MB`;
  else if (v.error) msg.textContent = `Recogniser problem: ${v.error}`;
  else if (!v.runtime) msg.textContent = linux ? "ONNX Runtime (libonnxruntime.so) isn't next to the app, so voice commands are off." : "ONNX Runtime (onnxruntime.dll) isn't next to the app, so Windows speech is used.";
  else if (windows) msg.textContent = "";
  else if (v.installed) msg.textContent = `${v.name} is ready.`;
  else msg.textContent = `${v.name} needs a one-time ${v.sizeMb} MB download from GitHub. ${instead}`;
  clearTimeout(listenTimer);
  if (v.downloading) listenTimer = setTimeout(refreshListen, 700);
  else refreshPtt();
}

/** What each recogniser is good for. Sizes come from the app. */
const ABOUT_LISTEN = {
  moonshine: "Best for short commands, and the lightest while you play.",
  parakeet: "Better at whole sentences: questions, your own words and kill words. English only.",
  nemotron: "Better at whole sentences, like Parakeet, but takes about twice as long to answer. English only.",
};

/** Records a few seconds from the mic, as 16 kHz mono float32. */
async function recordMic(seconds = 3.5) {
  // The Linux window has no microphone of its own: the app records, with the same microphone as
  // push-to-talk. (Not from a tablet: that would listen in the room where the PC is.)
  if (linux && ["localhost", "127.0.0.1"].includes(location.hostname)) {
    const r = await fetch(`/api/listen/record?seconds=${seconds}`, { method: "POST", headers: { "content-type": "application/json" }, body: "{}" });
    if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error || `Error ${r.status}`);
    return new Float32Array(await r.arrayBuffer());
  }
  const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
  try {
    const ctx = new AudioContext();
    const src = ctx.createMediaStreamSource(stream);
    const node = ctx.createScriptProcessor(4096, 1, 1);
    const chunks = [];
    node.onaudioprocess = (e) => chunks.push(new Float32Array(e.inputBuffer.getChannelData(0)));
    src.connect(node); node.connect(ctx.destination);
    await new Promise((r) => setTimeout(r, seconds * 1000));
    node.disconnect(); src.disconnect();
    const total = chunks.reduce((n, c) => n + c.length, 0);
    const all = new Float32Array(total);
    let o = 0; for (const c of chunks) { all.set(c, o); o += c.length; }
    const rate = ctx.sampleRate;
    await ctx.close();
    const off = new OfflineAudioContext(1, Math.ceil(total * 16000 / rate), 16000);
    const buf = off.createBuffer(1, total, rate);
    buf.copyToChannel(all, 0);
    const s = off.createBufferSource(); s.buffer = buf; s.connect(off.destination); s.start();
    return (await off.startRendering()).getChannelData(0);
  } finally { stream.getTracks().forEach((t) => t.stop()); }
}

let voiceTimer = null;
async function refreshVoice() {
  const v = await api("/api/voice");
  const sel = $("neural-voice");
  if (!sel.options.length) {
    sel.replaceChildren(...v.voices.map((x) => new Option(x.label, x.id)));
    sel.value = settings.neuralVoice;
  }
  const msg = $("model-status");
  const prog = $("model-progress");
  prog.hidden = !v.downloading;
  prog.value = v.progress;
  $("model-download").hidden = v.installed;
  $("model-download").disabled = v.downloading;
  $("model-remove").hidden = !v.installed;
  $("preview-voice").disabled = !v.ready;
  if (v.downloading) msg.textContent = `Downloading the voice… ${Math.round(v.progress * 100)}% of ${v.sizeMb} MB`;
  else if (v.error) msg.textContent = `Voice problem: ${v.error}`;
  else if (!v.runtime) msg.textContent = linux ? "ONNX Runtime (libonnxruntime.so) isn't next to the app, so the neural voice is off." : "ONNX Runtime (onnxruntime.dll) isn't next to the app, so the Windows voices are used.";
  else if (v.ready) msg.textContent = `Neural voice ready. Files in ${v.folder}`;
  else msg.textContent = `The neural voice needs a one-time ${v.sizeMb} MB download from GitHub.`;
  clearTimeout(voiceTimer);
  if (v.downloading) voiceTimer = setTimeout(refreshVoice, 700);
  return v;
}

function addLog(m) {
  const ol = $("log");
  ol.querySelector(".empty")?.remove();
  const li = document.createElement("li");
  li.dataset.kind = m.kind;
  li.innerHTML = "<time></time><span></span>";
  li.children[0].textContent = new Date(m.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  li.children[1].textContent = m.text;
  ol.prepend(li);
  while (ol.children.length > 60) ol.lastChild.remove();
}

function fillVoices() {
  const sel = $("voice-pick");
  const voices = "speechSynthesis" in window ? speechSynthesis.getVoices() : [];
  sel.replaceChildren(new Option("Default", ""), ...voices.map((v) => new Option(`${v.name} (${v.lang})`, v.name)));
  sel.value = localStorage.getItem("scdash.voice") ?? "";
}

async function main() {
  const info = await api("/api/copilot");
  settings = info.settings;
  messages = info.messages ?? [];
  limits = info.limits ?? [];
  buildWords();
  render();
  $("limits-reset").onclick = async () => { if (await ask("Put all values behind the alerts back to standard?", { ok: "Put back" })) saveLimits({}); };

  const groups = { action: [], question: [], location: [], roleplay: [] };
  // An unknown kind must never stop the rest of this page (voice, microphone test) from loading.
  for (const p of info.phrases) (groups[p.kind] ??= []).push(p);
  const ph = $("phrases");
  for (const [kind, title] of [["action", "Controls (one action each)"], ["question", "Questions (nothing is pressed)"], ["location", "Locations (after /showlocation)"], ["roleplay", "Roleplay cards (nothing is pressed)"]]) {
    const h = document.createElement("div");
    h.className = "tag";
    h.textContent = title;
    const ul = document.createElement("ul");
    ul.className = "phrase-list";
    for (const p of groups[kind]) {
      const li = document.createElement("li");
      li.innerHTML = "<b></b><span></span>";
      li.children[0].textContent = `“${p.phrase}”`;
      li.children[1].textContent = p.label ?? "";
      li.onclick = () => { $("cmd").value = p.phrase; $("cmd").focus(); };
      ul.appendChild(li);
    }
    ph.append(h, ul);
  }

  $("speak-browser").checked = localStorage.getItem(SPEAK_KEY) === "1";
  $("speak-browser").onchange = (e) => localStorage.setItem(SPEAK_KEY, e.target.checked ? "1" : "0");
  fillVoices();
  if ("speechSynthesis" in window) speechSynthesis.onvoiceschanged = fillVoices;
  $("voice-pick").onchange = (e) => localStorage.setItem("scdash.voice", e.target.value);
  $("test-voice").onclick = () => api("/api/copilot/test", {});
  await refreshVoice().catch(() => {});
  await refreshListen().catch(() => {});
  $("listen-engine").onchange = (e) => save(e.target.value === "windows" ? { listenEngine: "windows" } : { listenEngine: "builtin", listenModel: e.target.value }).catch(() => {}).finally(refreshListen);
  $("listen-download").onclick = async () => { await api("/api/listen/download", {}).catch((e) => { $("listen-status").textContent = e.message; }); refreshListen(); };
  $("listen-remove").onclick = async () => { await api("/api/listen/remove", {}).catch((e) => { $("listen-status").textContent = e.message; }); refreshListen(); };
  $("mic-test").onclick = async () => {
    const b = $("mic-test"), out = $("mic-result");
    b.disabled = true;
    try {
      const talk = settings.aiTalk;
      out.textContent = talk ? "Listening… say a phrase or ask a question." : "Listening… say one phrase, like “gear down”.";
      const audio = await recordMic(talk ? 6 : 3.5);
      out.textContent = "Checking…";
      const r = await fetch("/api/listen/hear", { method: "POST", headers: { "content-type": "application/octet-stream" }, body: audio.buffer });
      const d = await r.json();
      if (!r.ok) throw new Error(d.error || `Error ${r.status}`);
      out.textContent = d.question ? `Heard the question “${d.question}” (${d.ms} ms). Push-to-talk would ask the local AI.` : d.heard ? `Heard “${d.heard}” (${d.ms} ms). Nothing was pressed: this is only a test.` : `Didn't catch a phrase from the list (${d.ms} ms). Try again, a little closer to the mic.`;
      if (d.said) out.textContent += ` The words: “${d.said}”.`;
      out.dataset.ok = !!(d.heard || d.question);
    } catch (err) { out.textContent = err.message; }
    b.disabled = false;
  };
  $("voice-engine").onchange = (e) => save({ voiceEngine: e.target.value }).catch(() => {});
  $("neural-voice").onchange = (e) => save({ neuralVoice: e.target.value }).catch(() => {});
  $("voice-speed").oninput = (e) => { $("speed-out").textContent = `${Number(e.target.value).toFixed(2)}×`; };
  $("voice-speed").onchange = (e) => save({ voiceSpeed: Number(e.target.value) }).catch(() => {});
  $("preview-voice").onclick = async () => {
    const b = $("preview-voice");
    b.disabled = true;
    b.textContent = "Making…";
    try { await playNeural("Quantum travel to Hurston in two minutes. Shields at eighty percent.", { voice: $("neural-voice").value, speed: Number($("voice-speed").value) }); }
    catch (err) { $("model-status").textContent = err.message; }
    b.disabled = false;
    b.textContent = "Preview here";
  };
  $("model-download").onclick = async () => { await api("/api/voice/download", {}).catch((e) => { $("model-status").textContent = e.message; }); refreshVoice(); };
  $("model-remove").onclick = async () => { await api("/api/voice/remove", {}).catch((e) => { $("model-status").textContent = e.message; }); refreshVoice(); };

  $("key-form").addEventListener("submit", (e) => { e.preventDefault(); save({ voiceKey: $("voice-key").value.trim() }, $("cmd-reply")).then(() => { $("cmd-reply").textContent = "Saved. The new key works right away."; refreshPtt(); }).catch(() => {}); });
  $("ai-form").addEventListener("submit", (e) => { e.preventDefault(); save({ aiUrl: $("ai-url").value.trim(), aiModel: $("ai-model").value.trim() }, $("ai-msg")).catch(() => {}); });
  $("cmd-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const text = $("cmd").value.trim();
    if (!text) return;
    $("cmd-reply").textContent = "…";
    try {
      const r = await api("/api/copilot/voice", { text });
      $("cmd-reply").textContent = `“${r.heard}” → ${r.reply}`;
      $("cmd-reply").dataset.ok = r.ok;
    } catch (err) { $("cmd-reply").textContent = err.message; }
  });
  $("voice-show").onchange = (e) => save({ voiceShow: e.target.checked }).catch(() => {});
  setupTeach({ api, recordMic, isDesktop: () => !!pttInfo?.desktop, phrases: () => info.phrases.map((p) => p.phrase) });
  setupMusic({ api, linux: () => linux });
  setupAi({ api, save, settings: () => settings });
  renderKills = setupKills({ api, save, settings: () => settings });
  renderRole = setupRoleplay({ api, save, settings: () => settings, onCard: (f) => { onRoleCard = f; } });

  const es = connectTelemetry({ onSay: addLog });
  es.addEventListener("roleplay", (e) => onRoleCard?.(JSON.parse(e.data)));
  setupPttCheck();
  setupVoiceLog();
}
main();

// ---------------------------------------------------------------- push-to-talk check

const PTT_RESULT = { pressed: "Key seen, starting to listen", busy: "Still listening to the last press", listening: "Listening…", thinking: "Working it out…", heard: "Heard", nothing: "Didn't catch a command", asking: "Asked the AI", answered: "Answer", error: "Problem", idle: "—" };
let pttInfo = null;
function renderPtt() {
  const p = pttInfo;
  if (!p) return;
  $("ptt-key").textContent = p.key || "—";
  $("ptt-method").textContent = !p.desktop ? "Only in the desktop app" : p.setupError ? p.setupError : p.method === "keyboard watcher" ? "Keyboard and mouse watcher (works with the game in front)" : p.method === "hotkey" ? "Windows hotkey" : p.method || "—";
  $("ptt-method").classList.toggle("bad", !!p.setupError);
  $("ptt-last").textContent = p.lastPressMs ? `${new Date(p.lastPressMs).toLocaleTimeString()} (${Math.max(0, Math.round((Date.now() - p.lastPressMs) / 1000))} s ago)` : "not seen yet";
  $("ptt-engine").textContent = p.engine === "builtin" ? `${p.model ?? "Built-in"} (on this PC)` : p.engine === "none" ? "None downloaded yet: voice commands are off" : p.builtinReady ? "Windows speech (chosen)" : "Windows speech (no other downloaded)";
  $("ptt-result").textContent = `${PTT_RESULT[p.state] ?? p.state}${p.detail && p.state !== "pressed" ? `: ${p.detail}` : ""}`;
  $("ptt-result").classList.toggle("bad", p.state === "error");
}
async function refreshPtt() {
  try { pttInfo = await (await fetch("/api/ptt")).json(); renderPtt(); } catch { /* offline */ }
}
function setupPttCheck() {
  refreshPtt();
  setInterval(renderPtt, 1000);
  window.addEventListener("scdash-ptt", (e) => { pttInfo = { ...(pttInfo ?? {}), ...e.detail }; renderPtt(); });
  $("ptt-listen").addEventListener("click", async () => {
    const r = await fetch("/api/ptt/press", { method: "POST", headers: { "content-type": "application/json" }, body: "{}" }).catch(() => null);
    if (!pttInfo?.desktop) $("ptt-result").textContent = "Listening needs the desktop app.";
    else if (!r?.ok) $("ptt-result").textContent = "Couldn't start listening.";
  });
}

// ---------------------------------------------------------------- voice log

const RESULT_WORDS = { heard: "Heard", suggested: "Not sure, asked", nothing: "Didn't catch it", picked: "Picked option", cancelled: "Cancelled", asked: "Asked the AI" };
const showSaid = () => settings?.voiceShow !== false;
let voiceLog = [];
let pending = null;
function renderVoiceLog() {
  const ol = $("voice-log");
  ol.replaceChildren();
  if (!voiceLog.length) { const li = document.createElement("li"); li.className = "sub"; li.textContent = "Nothing yet. Press your push-to-talk key and say a command."; ol.appendChild(li); }
  for (const e of voiceLog.slice(0, 15)) {
    const li = document.createElement("li");
    li.className = `vl-${e.result}`;
    const head = document.createElement("div");
    head.className = "vl-head";
    const t = document.createElement("span"); t.className = "vl-time"; t.textContent = new Date(e.atMs).toLocaleTimeString();
    const r = document.createElement("b"); r.textContent = RESULT_WORDS[e.result] ?? e.result;
    const what = document.createElement("span");
    what.textContent = e.result === "asked" ? "" : e.result === "heard" ? `“${e.heard}”` : e.result === "picked" ? `${e.pick}${e.engine === "click" ? " (clicked)" : ""}` : e.result === "suggested" ? (e.options ?? []).map((o, i) => `${i + 1}: ${o}`).join("   ") : e.speech === false ? "no speech" : "";
    const eng = document.createElement("span"); eng.className = "vl-engine"; eng.textContent = e.engine ?? "";
    head.append(t, r, what, eng);
    li.appendChild(head);
    if (showSaid() && (e.said || e.reply)) {
      const said = document.createElement("div");
      said.className = "vl-said";
      if (e.said) { const b = document.createElement("b"); b.textContent = `“${e.said}”`; said.append("You said ", b); }
      if (e.reply) { const r2 = document.createElement("span"); r2.className = e.ok ? "ok" : "bad"; r2.textContent = e.reply; said.append(e.said ? " → " : "", r2); }
      li.appendChild(said);
    }
    if (e.top?.length && e.top[0].score !== 0) {
      const top = document.createElement("div");
      top.className = "vl-top";
      top.textContent = "Closest: " + e.top.map((x) => (x.score == null ? x.phrase : `${x.phrase} (${x.score.toFixed(2)})`)).join(", ");
      li.appendChild(top);
    }
    ol.appendChild(li);
  }
  const box = $("voice-pending");
  box.replaceChildren();
  box.hidden = !pending?.length;
  if (pending?.length) {
    const lab = document.createElement("span");
    lab.textContent = "Did you mean:";
    box.appendChild(lab);
    pending.forEach((p, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "btn small";
      b.textContent = `${i + 1}  ${p}`;
      b.title = "Sends this command once";
      b.addEventListener("click", async () => {
        pending = null;
        renderVoiceLog();
        await fetch("/api/voice-log/pick", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ n: i + 1 }) }).catch(() => {});
      });
      box.appendChild(b);
    });
  }
}
async function refreshVoiceLog() {
  try { const r = await (await fetch("/api/voice-log")).json(); voiceLog = r.log ?? []; pending = r.pending; renderVoiceLog(); } catch { /* offline */ }
}
function setupVoiceLog() {
  mountVoiceBar($("vbar"), { input: $("cmd") });
  refreshVoiceLog();
  window.addEventListener("scdash-voice-log", (e) => {
    voiceLog.unshift(e.detail);
    voiceLog = voiceLog.slice(0, 40);
    pending = e.detail.result === "suggested" ? e.detail.options : null;
    renderVoiceLog();
  });
  // Options run out after 30 seconds.
  setInterval(() => { if (pending) refreshVoiceLog(); }, 5000);
}
