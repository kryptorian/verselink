// Shared by every dashboard page: the telemetry stream, the status pill and the passphrase prompt.
import { uiIcon } from "./icons.js";
import { KIND_LABEL, kindIcon } from "./placekinds.js";
import { onBlackbox } from "./blackbox.js";
const $ = (id) => document.getElementById(id);

const STATUS_WORDS = {
  live: "Live", mock: "Mock data", replay: "Replay", connecting: "Connecting", retrying: "Reconnecting",
  need_passphrase: "Passphrase needed", ended: "Replay ended", error: "Error", offline: "Server offline",
};

export function showStatus(s) {
  const st = $("status");
  if (st) {
    st.dataset.state = s.state;
    st.querySelector("span").textContent = STATUS_WORDS[s.state] ?? s.state;
    st.title = s.message ?? "";
  }
  const overlay = $("pass-overlay");
  if (overlay && window.top !== window.self) overlay.hidden = true;
  else if (overlay) overlay.hidden = s.state !== "need_passphrase";
  if (s.state === "need_passphrase" && $("pass-msg")) $("pass-msg").textContent = s.message ?? "";
}

function setupPassphraseForm() {
  const form = $("pass-form");
  if (!form) return;
  // "Remember" is offered only where the passphrase can be stored encrypted (secret.rs).
  fetch("/api/passphrase").then((r) => r.json()).then((v) => {
    if ($("pass-remember-row")) $("pass-remember-row").hidden = !v.canRemember;
    if ($("pass-remember")) $("pass-remember").checked = !!v.saved;
  }).catch(() => {});
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    $("pass-msg").textContent = "Connecting…";
    const remember = !!$("pass-remember")?.checked && !$("pass-remember-row")?.hidden;
    const r = await fetch("/api/passphrase", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ passphrase: $("pass-input").value, remember }) });
    if (!r.ok) $("pass-msg").textContent = await r.text();
    $("pass-input").value = "";
  });
}

// Copilot speech in this browser: off unless the player turns it on (Copilot page). The desktop
// app speaks by itself, so a browser on the same PC would only repeat it.
export const SPEAK_KEY = "scdash.speakInBrowser";
let speaking = Promise.resolve();

/** Speaks with the app's neural voice (made on this PC). Rejects if it isn't ready. */
export async function playNeural(text, opts = {}) {
  const r = await fetch("/api/voice/say", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ text, ...opts }) });
  if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error || "The neural voice isn't ready.");
  const url = URL.createObjectURL(await r.blob());
  try {
    await new Promise((resolve) => { const a = new Audio(url); a.onended = a.onerror = resolve; a.play().catch(resolve); });
  } finally { URL.revokeObjectURL(url); }
}

export function speak(text) {
  if (localStorage.getItem(SPEAK_KEY) !== "1" || window.top !== window.self) return;
  const browserVoice = () => new Promise((resolve) => {
    if (!("speechSynthesis" in window)) return resolve();
    const u = new SpeechSynthesisUtterance(text);
    const voice = speechSynthesis.getVoices().find((v) => v.name === localStorage.getItem("scdash.voice"));
    if (voice) u.voice = voice;
    u.onend = u.onerror = resolve;
    speechSynthesis.speak(u);
  });
  const run = () => playNeural(text).catch(browserVoice);
  // Only one tab speaks: the one holding the lock.
  speaking = speaking.then(() => (navigator.locks ? navigator.locks.request("scdash-speech", { ifAvailable: true }, (lock) => (lock ? run() : null)) : run()));
}

/** Opens the server's event stream. onStatus also gets an "offline" status when the server is gone. */
// Push-to-talk badge, on every page: shows when the key was seen, while listening, and what came of it.
const PTT_WORDS = { pressed: "Key pressed", busy: "Still listening", listening: "Listening… say one command", thinking: "Working it out…", heard: "Heard", suggest: "Did you mean (press and say the number)", nothing: "Didn't catch a command", sorting: "Working out what you mean…", asking: "Asking the AI", answered: "Copilot", taught: "Got it", error: "Voice problem" };
let pttTimer = null, lastLog = null;
export function showPtt(p, { badge = true } = {}) {
  window.dispatchEvent(new CustomEvent("scdash-ptt", { detail: p }));
  if (!badge || document.documentElement.classList.contains("embedded") || location.pathname.startsWith("/overlay")) return;
  let el = document.getElementById("ptt-badge");
  if (!el) {
    el = document.createElement("div");
    el.id = "ptt-badge";
    el.setAttribute("role", "status");
    el.innerHTML = '<i></i><b></b><span></span>';
    document.body.appendChild(el);
  }
  el.dataset.state = p.state;
  el.querySelector("b").textContent = PTT_WORDS[p.state] ?? p.state;
  if (p.state !== "suggest") el.querySelector("ol")?.remove();
  el.querySelector("span").textContent = p.state === "suggest" || p.state === "taught" || p.state === "pressed" || (p.state === "listening" && !p.detail?.startsWith("Say:")) ? "" : p.detail || "";
  if (p.state === "suggest" && lastLog?.result === "suggested") showOptions(lastLog);
  el.classList.add("show");
  clearTimeout(pttTimer);
  const lasting = p.state === "sorting" || p.state === "asking" || p.state === "listening" || p.state === "thinking" || p.state === "pressed";
  pttTimer = setTimeout(() => el.classList.remove("show"), lasting ? 12000 : p.state === "suggest" ? 30000 : p.state === "error" || p.state === "answered" ? 9000 : 5000);
}

/** "Did you mean": the options as a list in the badge, on every page. A click picks one, like saying its number. */
function showOptions(d) {
  const el = document.getElementById("ptt-badge");
  if (!el) return;
  el.querySelector("ol")?.remove();
  if (d.result !== "suggested") return;
  // The Copilot panel shows them already.
  const r = document.querySelector(".vbar-live")?.getBoundingClientRect();
  if (r?.height && r.top >= 0 && r.bottom <= innerHeight) return;
  el.querySelector("b").textContent = d.options.length > 1 ? "Did you mean… say the number" : "Did you mean… say yes";
  const ol = document.createElement("ol");
  ol.append(...d.options.map((o, i) => {
    const li = document.createElement("li"), b = document.createElement("button");
    b.type = "button";
    b.innerHTML = "<i></i><b></b><small></small>";
    b.children[0].textContent = i + 1; b.children[1].textContent = o; b.children[2].textContent = d.about?.[i] ?? "";
    b.onclick = () => { ol.remove(); fetch("/api/voice-log/pick", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ n: i + 1 }) }).catch(() => {}); };
    li.append(b);
    return li;
  }));
  if (d.said) { const q = document.createElement("p"); q.textContent = `You said “${d.said}”`; ol.prepend(q); }
  el.append(ol);
}

// "What is this spot?": after a /showlocation the app took by itself (Exploration page, Automatic), a small
// card offers the spot types. Saving only stores it in the app; nothing happens in the game.
let askTimer = 0, askAt = 0;
function closeAsk() { document.getElementById("nav-ask")?.remove(); clearTimeout(askTimer); askAt = 0; }
/** After a landing: is there anything here for the map? Yes asks what, no closes it. */
const SPACE_ONLY = ["planet", "moon", "asteroids", "nebula", "gate", "station", "rockstation"];
let landedOn = false; // the question is still on, not the choice after it
const closeLanded = () => { if (landedOn) { landedOn = false; closeAsk(); } };
function showLanded(v) {
  if (document.documentElement.classList.contains("embedded") || location.pathname.startsWith("/overlay")) return;
  closeAsk();
  landedOn = true;
  const el = document.createElement("div"), post = (a, b) => fetch(`/api/nav/${a}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(b) }).then((r) => r.json()).catch(() => ({ ok: false, message: "No answer from the app." }));
  el.id = "nav-ask";
  el.setAttribute("role", "dialog");
  el.setAttribute("aria-label", "You landed");
  el.innerHTML = `<div class="na-head"><b>You landed</b><button type="button" class="na-x" title="Close">✕</button></div>
    <p class="na-where" role="status"></p>
    <div class="na-foot"><span><button type="button" class="btn small primary" data-l="yes">Yes, mark it</button> <button type="button" class="btn small" data-l="no">No</button></span><button type="button" class="btn small ghost" data-l="never">Don't ask again</button></div>`;
  const where = el.querySelector(".na-where");
  where.textContent = `Is there anything ${v.ask.place ? `at ${v.ask.place}` : "here"} worth marking on your map?`;
  el.addEventListener("click", async (e) => {
    const l = e.target.closest("[data-l]")?.dataset.l;
    if (e.target.closest(".na-x")) { landedOn = false; closeAsk(); return; }
    if (!l) return;
    landedOn = false;
    post("landed", { yes: l === "yes", never: l === "never" });
    if (l !== "yes") { closeAsk(); return; }
    clearTimeout(askTimer);
    el.innerHTML = `<div class="na-head"><b>What is here?</b><button type="button" class="na-x" title="Close">✕</button></div>
      <p class="na-where" role="status"></p><div class="na-more"><input class="na-name" maxlength="60" placeholder="Name (optional)" aria-label="Name"></div>
      <div class="na-kinds">${Object.entries(KIND_LABEL).filter(([k]) => !SPACE_ONLY.includes(k)).map(([k, t]) => `<button type="button" class="btn small" data-k="${k}">${kindIcon(k)}<span>${t}</span></button>`).join("")}</div>`;
    const say = el.querySelector(".na-where"), name = el.querySelector(".na-name");
    say.textContent = v.ask.known ? "Type a name if you like, then pick what it is." : "Type /showlocation in the game chat first, so the app knows where you are. Then pick what it is.";
    name.focus();
    el.querySelector(".na-kinds").addEventListener("click", async (e) => {
      const k = e.target.closest("[data-k]")?.dataset.k;
      if (!k) return;
      const r = await post("save_here", { kind: k, name: name.value, here: true });
      if (!r.ok) { say.textContent = r.message; return; }
      el.querySelector(".na-more").remove(); el.querySelector(".na-kinds").remove();
      say.textContent = `${r.message} When you are ready, take a screenshot with the game's own key and it goes on it.`;
      askTimer = setTimeout(closeAsk, 15000);
    });
  });
  document.body.append(el);
  askTimer = setTimeout(closeLanded, v.left_ms);
}
function showNavAsk(a) {
  if (document.documentElement.classList.contains("embedded") || location.pathname.startsWith("/overlay")) return;
  closeAsk();
  askAt = a.fix?.at_ms || 0;
  const el = document.createElement("div");
  el.id = "nav-ask";
  el.setAttribute("role", "dialog");
  el.setAttribute("aria-label", "What is this spot?");
  const where = [a.fix?.body, a.fix?.place].filter((x, i, l) => x && l.indexOf(x) === i).join(" · ");
  el.innerHTML = `<div class="na-head"><b>What is this spot?</b><button type="button" class="na-x" title="Skip">✕</button></div>
    <p class="na-where"></p>
    <div class="na-kinds">${Object.entries(KIND_LABEL).map(([k, l]) => `<button type="button" class="btn small" data-k="${k}">${kindIcon(k)}<span>${l}</span></button>`).join("")}</div>
    <label class="check na-jump"><input type="checkbox"> <span>${uiIcon("quantum")}I can quantum travel here</span></label>
    <div class="na-more"><input class="na-name" maxlength="60" placeholder="Name (optional)"><input class="na-ore" maxlength="40" placeholder="Ore (optional)" hidden></div>
    <div class="na-foot"><span class="na-say">Or say "save cave", "save base", "save enemy"…</span><button type="button" class="btn small ghost na-skip">Skip</button></div>`;
  el.querySelector(".na-where").textContent = (where ? `Position taken at ${where}.` : "Position taken.") + (a.guidance ? ` ${a.guidance}` : "");
  const ore = el.querySelector(".na-ore");
  let picked = null;
  // Ticked already when you have quantum travelled to this place before.
  const jumpBox = el.querySelector(".na-jump input"), jumpKnown = !!a.fix?.jump;
  jumpBox.checked = jumpKnown;
  const save = (kind) => fetch("/api/nav/save", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ keep: true, kind, ore: kind === "mining" ? ore.value : "", name: el.querySelector(".na-name").value, ...(jumpBox.checked || jumpKnown ? { jump: jumpBox.checked } : {}) }) }).then(closeAsk, closeAsk);
  el.querySelector(".na-kinds").addEventListener("click", (e) => {
    const btn = e.target.closest("[data-k]"), k = btn?.dataset.k;
    if (!k) return;
    // Mining: one more click after typing the ore (or the same button again to skip it).
    if (k === "mining" && picked !== "mining") { picked = "mining"; ore.hidden = false; ore.focus(); btn.querySelector("span").textContent = "Save ore spot"; return; }
    save(k);
  });
  ore.addEventListener("keydown", (e) => { if (e.key === "Enter") save("mining"); });
  el.querySelector(".na-x").addEventListener("click", closeAsk);
  el.querySelector(".na-skip").addEventListener("click", closeAsk);
  el.addEventListener("focusin", () => clearTimeout(askTimer));
  document.body.append(el);
  askTimer = setTimeout(closeAsk, 60000);
}

// Planet calibration: a countdown pill on every page until the next /showlocation is due.
let calState = null, calTimer = 0;
function calPill(c) {
  if (document.documentElement.classList.contains("embedded") || location.pathname.startsWith("/overlay")) return;
  calState = c || null;
  let el = document.getElementById("cal-pill");
  if (!calState) { el?.remove(); clearInterval(calTimer); calTimer = 0; return; }
  if (!el) { el = document.createElement("div"); el.id = "cal-pill"; el.setAttribute("role", "status"); document.body.append(el); }
  const tick = () => {
    if (!calState) return;
    const c = calState, left = Math.ceil(((c.next_ms ?? 0) - Date.now()) / 1000);
    const now = !c.count || left <= 0;
    el.classList.toggle("now", now);
    el.textContent = !c.count ? `Calibrating ${c.body}: stand still and type /showlocation (1 of 3)`
      : now ? `Calibrating ${c.body}: type /showlocation now (${c.count + 1} of 3)`
      : `Calibrating ${c.body}: ${c.count} of 3 taken · next /showlocation in ${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
  };
  tick();
  if (!calTimer) calTimer = setInterval(tick, 1000);
}

// The player's own music: its player is only loaded once they turned it on, or started a playlist by hand.
let player = null;
function yourMusic(v) {
  window.dispatchEvent(new CustomEvent("scdash-music", { detail: v }));
  if (window.top !== window.self || (!player && !v.on && !sessionStorage.getItem("scdash.music"))) return;
  player ??= import("/music.js");
  player.then((p) => p.setMusic(v)).catch(() => {});
}

/**
 * Passes frames on less often: once a second while the page is hidden (enough to keep its place on the
 * map), 5 times a second in Performance Mode. A contract's details may come only once, so new ones always pass.
 */
function calmer(onFrame) {
  const perf = document.documentElement.classList.contains("perf");
  let last = 0, left = null, told = "";
  const contract = (f) => JSON.stringify(f.actor?.state?.tracked_contract?.details ?? null, (k, v) => (k === "ends_at_unix_ms" ? undefined : v));
  document.addEventListener("visibilitychange", () => { if (!document.hidden && left) { const d = left; left = null; onFrame(JSON.parse(d)); } });
  return (data) => {
    const now = performance.now(), wait = document.hidden ? 950 : perf ? 190 : 0;
    const early = now - last < wait, news = data.includes('"details":{');
    if (early && !news) { left = data; return; }
    const f = JSON.parse(data);
    if (wait && news) {
      const c = contract(f);
      if (early && c === told) { left = data; return; }
      told = c;
    }
    last = now; left = null;
    onFrame(f);
  };
}

/** `calm`: the page only shows the frames, so it may get fewer of them (see calmer). */
export function connectTelemetry({ onFrame, onStatus, onSay, onFlight, calm = false }) {
  setupPassphraseForm();
  const es = new EventSource("/api/stream");
  es.addEventListener("ptt", (e) => { const p = JSON.parse(e.data); showPtt(p); window.dispatchEvent(new CustomEvent("scdash-ptt", { detail: p })); });
  es.addEventListener("voice_log", (e) => { const d = JSON.parse(e.data); lastLog = d; showOptions(d); window.dispatchEvent(new CustomEvent("scdash-voice-log", { detail: d })); });
  for (const k of ["ai", "ai_text", "taught"]) es.addEventListener(k, (e) => window.dispatchEvent(new CustomEvent(`scdash-${k.replace("_", "-")}`, { detail: JSON.parse(e.data) })));
  es.addEventListener("marks", (e) => { const v = JSON.parse(e.data); if (v.ask) showLanded(v); else if (!v.landed) closeLanded(); });
  es.addEventListener("nav_ask", (e) => showNavAsk(JSON.parse(e.data)));
  // Saved by voice (or on another screen): the question is answered.
  es.addEventListener("nav", (e) => { const v = JSON.parse(e.data); calPill(v.calibrating); if (askAt && v.bookmarks?.some((b) => b.saved_ms === askAt)) closeAsk(); });
  fetch("/api/nav").then((r) => r.json()).then((v) => calPill(v.calibrating)).catch(() => {});
  es.addEventListener("footage", () => window.dispatchEvent(new CustomEvent("scdash-footage")));
  es.addEventListener("blackbox", (e) => onBlackbox(JSON.parse(e.data)));
  // Pre-flight check, G-force, air and lag: sent when something changes, so ask once at the start.
  if (onFlight) {
    let seen = false;
    es.addEventListener("flight", (e) => { seen = true; onFlight(JSON.parse(e.data)); });
    fetch("/api/flight").then((r) => r.json()).then((v) => { if (!seen && v) onFlight(v); }).catch(() => {});
  }
  es.addEventListener("shiplook", (e) => { const v = JSON.parse(e.data); window.scdashShipLook?.(v); window.dispatchEvent(new CustomEvent("scdash-shiplook", { detail: v })); });
  es.addEventListener("say", (e) => { const m = JSON.parse(e.data); speak(m.text); player?.then((p) => p.hush(m.text)); onSay?.(m); });
  es.addEventListener("kills", (e) => window.dispatchEvent(new CustomEvent("scdash-kills", { detail: JSON.parse(e.data) })));
  es.addEventListener("music", (e) => yourMusic(JSON.parse(e.data)));
  if (["127.0.0.1", "localhost"].includes(location.hostname) && window.top === window.self) fetch("/api/music").then((r) => r.json()).then(yourMusic).catch(() => {});
  const frame = !onFrame ? null : calm ? calmer(onFrame) : (data) => onFrame(JSON.parse(data));
  if (frame) es.addEventListener("frame", (e) => frame(e.data));
  es.addEventListener("overlaytheme", (e) => window.scdashPerfNow?.(JSON.parse(e.data)));
  es.addEventListener("status", (e) => { const s = JSON.parse(e.data); showStatus(s); onStatus?.(s); });
  es.onerror = () => { const s = { state: "offline", message: "Can't reach the dashboard server. Is it running?" }; showStatus(s); onStatus?.(s); };
  return es;
}
