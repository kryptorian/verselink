// The Gallery's footage: what is ready and what isn't, where everything is saved, and every video with what the
// player can do with it. boxes.js loads the black box and hands it over with "scdash-bb-info".
import { ask, askText } from "../dialog.js";
import { openReplay } from "../blackbox.js";

const $ = (id) => document.getElementById(id);
const el = (tag, text = "", cls = "") => { const e = document.createElement(tag); e.textContent = text; e.className = cls; return e; };
const button = (text, on, cls = "btn small") => { const b = el("button", text, cls); b.type = "button"; b.addEventListener("click", on); return b; };
async function post(path, body = {}) {
  const r = await fetch(path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `Error ${r.status}`);
  return v;
}
const say = (t, bad) => { $("ft-msg").textContent = t; $("ft-msg").classList.toggle("warn", !!bad); };
const when = (ms) => new Date(ms).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
const size = (b) => b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : `${Math.max(0.1, b / 1e6).toFixed(b < 1e7 ? 1 : 0)} MB`;
const clock = (s, fine) => { const n = fine ? Math.round(s * 10) / 10 : Math.round(s); return `${Math.floor(n / 60)}:${(n % 60).toFixed(fine ? 1 : 0).padStart(fine ? 4 : 2, "0")}`; };
const videoUrl = (id) => `/api/blackbox/video/${id}`;
const PROGRAM = { amd: "AMD Software", nvidia: "the NVIDIA app", gamebar: "Xbox Game Bar" };
const PLACE = { amd: "AMD Software: Record & Stream › Settings › Media Save Location", nvidia: "the settings of NVIDIA's own app", gamebar: "Windows Settings › Gaming › Captures" };
const STEP = 24;

let info = null, items = [], data = {}, show = "all", many = STEP, busy = false;
const pics = new Map();

async function load() {
  try { data = await (await fetch("/api/footage")).json(); } catch { return; }
  items = data.items ?? [];
  draw();
}
const refresh = () => window.dispatchEvent(new CustomEvent("scdash-blackbox"));
window.addEventListener("scdash-bb-info", (e) => { info = e.detail; load(); });
window.addEventListener("scdash-footage", refresh);
async function set(patch) { try { await post("/api/blackbox/settings", patch); say("Saved."); } catch (e) { say(e.message, true); } refresh(); }

// ---- what is ready ----

function openSettings(id) { $("bb-set").open = true; $(id).scrollIntoView({ block: "center" }); $(id).focus(); }

function ready() {
  const s = info.settings, video = s.recorder !== "off", rows = [];
  const program = PROGRAM[s.recorder] ?? "your recorder";
  rows.push(s.on
    ? ["ok", "Recording is on", { save: "Deaths and crashes are saved by themselves.", ask: "After a death or crash you choose if it is saved.", off: "Only what you save yourself is kept." }[s.auto]]
    : ["bad", "Recording is off", "Nothing is saved, whatever you press.", button("Turn it on", () => set({ on: true }), "btn small primary")]);
  rows.push(info.recording ? ["ok", "The game is sending", "The last minute can be saved now."] : ["wait", "Waiting for the game", s.on ? "Works as soon as Star Citizen sends telemetry." : "Shown once recording is on."]);
  if (!video) rows.push(["wait", "Video is off", "Replays show readings only.", button("Choose a recorder", () => openSettings("bb-recorder"))]);
  else {
    const f = info.folders ?? [];
    rows.push(!f.length ? ["bad", "No video folder found", `Choose the folder ${program} saves to.`, button("Choose folder…", () => $("bb-choose").click())]
      : info.newest ? ["ok", `${items.length === 1 ? "1 video" : `${items.length} videos`} found`, `Newest: ${when(info.newest.endMs)}`]
      : ["bad", "No video there yet", "The folder is right if your recorder saves there. Run the test to be sure."]);
    rows.push(s.recorder === "gamebar" ? ["ok", "Shortcut: Windows + Alt + G", "Press it yourself; VerseLink can't press that one."]
      : s.replayKey ? ["ok", `Shortcut: ${s.replayKey}`, `Must be the same in ${program}.`, button("Change", () => openSettings("bb-key-pick"))]
      : ["bad", "No shortcut chosen", "Set the same one here and in your recorder.", button("Choose", () => openSettings("bb-key-pick"))]);
    rows.push(tested());
  }
  $("bb-ready").replaceChildren(...rows.map(([k, head, text, act]) => {
    const li = el("li", "", k), t = el("div");
    li.append(el("i", { ok: "✓", bad: "!", wait: "…" }[k]), t);
    t.append(el("b", head), el("small", text));
    if (act) li.append(act);
    return li;
  }));
}

/** Keys no keyboard has: VerseLink presses those itself, also while the game is in front. */
const spare = (k) => /^F(1[3-9]|2[0-4])$/.test(k);
function tested() {
  const s = info.settings, t = data.tested, key = s.recorder === "gamebar" ? "Windows + Alt + G" : s.replayKey || "your recorder's shortcut";
  const go = button(t ? "Test again" : "Test my recorder", () => run("test"));
  if (t?.waiting) return ["wait", "Now switch to the game", spare(s.replayKey) ? `VerseLink presses ${key} 15 seconds after the start. The game must be in front by then.` : `Press ${key} there. VerseLink waits up to 3 minutes for the video and then tells you.`, button("Stop", () => run("stop"))];
  if (!t) return ["wait", "Recorder not tested", spare(s.replayKey) ? "Start it, then switch to the game. VerseLink looks where the video turns up." : `Start it, then press ${key} in the game. VerseLink looks where the video turns up.`, go];
  if (!t.video) return ["bad", "The test found no new video", why(t, key), go];
  if (!t.video.seen) return ["bad", "Your video went to another folder", t.video.folder, button("Look there too", () => set({ folder: t.video.folder }), "btn small primary")];
  return ["ok", "Your recorder works", `Saved ${t.video.name} in ${t.video.folder}`, go];
}
function why(t, key) {
  const amd = info.settings.recorder === "amd", p = PROGRAM[info.settings.recorder] ?? "your recorder";
  if (t.error) return t.error;
  if (!t.heard && info.settings.recorder !== "gamebar") return `VerseLink didn't notice ${key}. Press it while the game is in front, and check that it is the same in ${p}.`;
  return `${key} was pressed, but no folder got a video. Check in ${p} that ${amd ? "Instant Replay" : "replay recording"} is on and has this same shortcut, and let it run for a minute first.${amd ? " If AMD asks for Record Desktop while the game is in front, switch that on in Record & Stream › Settings. It can then also record other windows." : ""}`;
}
async function run(what) {
  try { await post(`/api/footage/${what}`); } catch (e) { say(e.message, true); }
  load();
}

// ---- where it is ----

function places() {
  const s = info.settings, off = s.recorder === "off";
  $("ft-only").textContent = off ? "" : PLACE[s.recorder] ? `To change where it saves, use ${PLACE[s.recorder]}. VerseLink can't change that for you.` : "Where it saves is set in your recorder's own program.";
  $("ft-library").textContent = data.library ?? "Not chosen yet";
  if (document.activeElement !== $("ft-path")) $("ft-path").value = s.library;
  $("ft-collect").value = s.collect;
  $("ft-collect").disabled = off || !!data.same;
  $("ft-collect-note").textContent = data.same ? "Your recorder already saves in this folder, so there is nothing to bring over."
    : { leave: "Your recorder's folder is left as it is. You can still move single videos below.", copy: "Every new Star Citizen video is copied here a few seconds after your recorder finishes it. The original stays, so it takes the room twice.", move: "Every new Star Citizen video is moved here a few seconds after your recorder finishes it. It then no longer shows in your recorder's own gallery." }[s.collect];
  $("ft-trouble").hidden = !data.trouble; $("ft-trouble").textContent = data.trouble ? `${data.trouble}. VerseLink tries again in two minutes.` : "";
}
$("ft-open").addEventListener("click", async () => { try { await post("/api/footage/open"); } catch (e) { say(e.message, true); } });
$("ft-choose").addEventListener("click", async () => {
  if (!info.canPick) { $("ft-form").hidden = !$("ft-form").hidden; if (!$("ft-form").hidden) $("ft-path").focus(); return; }
  try { await post("/api/blackbox/choose", { which: "library" }); say(""); } catch (e) { say(e.message, true); $("ft-form").hidden = false; }
  refresh();
});
$("ft-form").addEventListener("submit", (e) => { e.preventDefault(); set({ library: $("ft-path").value.trim() }); });
$("ft-collect").addEventListener("change", (e) => set({ collect: e.target.value }));

// ---- the videos ----

const listed = () => items.filter((c) => show === "all" || (show === "own") === c.own);

function draw() {
  if (!info) return;
  ready(); places();
  const mine = items.filter((c) => c.own), rest = items.filter((c) => !c.own), sum = (l) => l.reduce((n, c) => n + c.size, 0);
  $("ft-count").textContent = items.length ? `${items.length} · ${size(sum(items))}` : "";
  $("ft-tabs").replaceChildren(...[["all", `All (${items.length})`], ["own", `In my folder (${mine.length})`], ["rec", `With my recorder (${rest.length})`]].map(([k, t]) => {
    const b = button(t, () => { show = k; many = STEP; draw(); }, `chip${show === k ? " info on" : ""}`); b.setAttribute("aria-pressed", show === k); return b;
  }));
  $("ft-room").textContent = [mine.length && `${size(sum(mine))} in your folder`, data.free != null && `${size(data.free)} free on that drive`].filter(Boolean).join(" · ");
  $("ft-all").hidden = !rest.length || !!data.same; $("ft-all").disabled = busy;
  $("ft-all").textContent = `Move all ${rest.length} to my folder…`;
  const l = listed();
  $("ft-list").replaceChildren(...l.slice(0, many).map(card));
  $("ft-more").hidden = l.length <= many;
  $("ft-empty").hidden = l.length > 0;
  $("ft-empty").textContent = items.length ? "Nothing here." : "No videos yet. Save one with your recorder, or run “Test my recorder” above.";
}

function card(c) {
  const d = el("div", "", "ft-item"), pic = el("button", "", "ft-pic"), acts = el("div", "", "ft-acts");
  pic.type = "button"; pic.title = "Play"; pic.setAttribute("aria-label", `Play ${c.name}`); pic.dataset.id = c.id;
  pic.addEventListener("click", () => player(c));
  pic.append(el("i", "▶"), el("span", c.durMs ? clock(c.durMs / 1000) : ""));
  if (pics.get(c.id)) pic.prepend(pics.get(c.id)); else if (pics.has(c.id)) pic.classList.add("none"); else seen.observe(pic);
  const name = el("b", c.name); name.title = c.name;
  const place = el("small", `${c.stats ? "With your stats · " : ""}${c.own ? "My folder" : "Recorder"} · ${c.folder}`); place.title = c.folder;
  acts.append(button("Rename", () => rename(c)), button("Cut", () => player(c, true)));
  if (!c.own && !data.same) acts.append(button("Move to my folder", () => one("move", c)));
  acts.append(button("Show in folder", () => post("/api/blackbox/folder", { clip: c.id }).catch((e) => say(e.message, true))), button("Delete", () => remove(c), "btn small danger"));
  if (c.replay) acts.prepend(button("Replay, trim and save with stats", () => openReplay(c.replay.id), "btn small ft-replay"));
  d.append(pic, name, el("small", `${when(c.endMs)} · ${size(c.size)}`), place, acts);
  return d;
}

async function one(what, c, more = {}) {
  try { const v = await post(`/api/footage/${what}`, { id: c.id, ...more }); say({ move: "Moved.", rename: "Renamed.", delete: "In the recycle bin." }[what] ?? ""); refresh(); return v; } catch (e) { say(e.message, true); return null; }
}
async function rename(c) {
  const name = await askText("New name for this video", c.name.slice(0, c.name.lastIndexOf(".")), { ok: "Rename" });
  if (name != null) one("rename", c, { name });
}
async function remove(c) {
  if (await ask(`Delete this video? ${c.name} goes to the recycle bin.${c.replay ? " Its replay stays, without video." : ""}`, { ok: "Delete", danger: true })) one("delete", c);
}
$("ft-all").addEventListener("click", async () => {
  const l = items.filter((c) => !c.own);
  if (busy || !(await ask(`Move ${l.length} videos to your folder? ${size(l.reduce((n, c) => n + c.size, 0))} goes to ${data.library}. They no longer show in your recorder's own gallery.`, { ok: "Move them" }))) return;
  busy = true; let bad = "", n = 0;
  for (const [i, c] of l.entries()) {
    say(`Moving ${i + 1} of ${l.length}: ${c.name}`);
    try { await post("/api/footage/move", { id: c.id }); n++; } catch (e) { bad = e.message; }
  }
  busy = false; say(bad ? `Moved ${n} of ${l.length}. ${bad}` : `Moved ${n}.`, !!bad); refresh();
});
$("ft-more").addEventListener("click", () => { many += STEP; draw(); });

// Pictures, one video at a time and only for cards that are on the screen.
const line = []; let drawing = false;
const seen = new IntersectionObserver((l) => {
  for (const e of l) if (e.isIntersecting) { seen.unobserve(e.target); line.push(e.target.dataset.id); }
  picture();
});
async function picture() {
  if (drawing) return;
  drawing = true;
  const v = document.createElement("video"); v.muted = true; v.preload = "auto";
  const on = (what) => new Promise((ok, no) => { const t = setTimeout(no, 8000); v.addEventListener(what, () => { clearTimeout(t); ok(); }, { once: true }); v.addEventListener("error", () => { clearTimeout(t); no(); }, { once: true }); });
  while (line.length) {
    const id = line.shift();
    if (pics.has(id)) continue;
    let c = null;
    try {
      let r = on("loadeddata"); v.src = videoUrl(id); await r;
      r = on("seeked"); v.currentTime = (Number.isFinite(v.duration) ? v.duration : 2) / 2; await r;
      c = el("canvas"); c.width = 320; c.height = 180;
      const k = Math.max(320 / v.videoWidth, 180 / v.videoHeight), w = v.videoWidth * k, h = v.videoHeight * k;
      c.getContext("2d").drawImage(v, (320 - w) / 2, (180 - h) / 2, w, h);
    } catch { c = null; /* a kind of video this window can't show */ }
    pics.set(id, c);
    const p = document.querySelector(`.ft-pic[data-id="${id}"]`);
    if (p) c ? p.prepend(c) : p.classList.add("none");
  }
  v.removeAttribute("src"); v.load(); drawing = false;
}

// ---- watching and cutting ----

function player(c, cutting = false) {
  const d = el("dialog", "", "card arrange ft-player");
  d.setAttribute("aria-label", c.name);
  d.innerHTML = `<div class="card-head"><b></b><button class="btn small" type="button" data-x>Close</button></div><video controls autoplay playsinline></video><p class="sub warn" data-bad hidden>This window can't show this kind of video. Your own video player may.</p>
    <div class="ft-cut"><div class="ft-bar"><span></span></div><div class="row2"><button class="btn small" type="button" data-from>Start here</button><output data-a></output><button class="btn small" type="button" data-to>End here</button><output data-b></output><button class="btn small" type="button" data-try>Watch the piece</button><button class="btn small primary" type="button" data-cut>Save as a new video</button></div>
    <p class="sub" data-note role="status"></p></div><div class="row2" data-more></div>`;
  const q = (s) => d.querySelector(s), v = q("video"), note = q("[data-note]");
  const long = (c.durMs ?? 0) / 1000, mp4 = /\.(mp4|mov)$/i.test(c.name) && long > 0;
  let from = 0, to = long, stop = null;
  q("b").textContent = c.name; q(".ft-cut").hidden = !mp4;
  const marks = () => {
    q("[data-a]").textContent = clock(from, true); q("[data-b]").textContent = clock(to, true);
    Object.assign(q(".ft-bar span").style, { left: `${(from / long) * 100}%`, width: `${((to - from) / long) * 100}%` });
    q("[data-cut]").disabled = to - from < 0.2 || (from === 0 && to >= long);
  };
  note.textContent = cutting ? "Play the video. Press “Start here” and “End here” at the right moments." : "To keep only a piece, press “Start here” and “End here” at the right moments. The original stays.";
  q("[data-from]").addEventListener("click", () => { from = Math.min(v.currentTime, long); if (to <= from) to = long; marks(); });
  q("[data-to]").addEventListener("click", () => { to = Math.min(v.currentTime, long); if (from >= to) from = 0; marks(); });
  q("[data-try]").addEventListener("click", () => { v.currentTime = from; stop = to; v.play(); });
  v.addEventListener("timeupdate", () => { if (stop != null && v.currentTime >= stop) { v.pause(); stop = null; } });
  v.addEventListener("error", () => { if (v.getAttribute("src")) q("[data-bad]").hidden = false; });
  q("[data-cut]").addEventListener("click", async (e) => {
    e.target.disabled = true; note.textContent = "Saving…";
    try {
      const r = await post("/api/footage/cut", { id: c.id, from: Math.round(from * 1000), to: Math.round(to * 1000) }), early = from - r.start / 1000;
      note.textContent = `Saved ${clock(r.long / 1000, true)} as a new video next to this one.${early > 0.3 ? ` It starts ${early.toFixed(1)} s earlier than you chose, because a video can only be cut at certain pictures without losing quality.` : ""}`;
      refresh();
    } catch (x) { note.textContent = x.message; }
    marks();
  });
  const more = q("[data-more]"), shut = () => d.close();
  if (c.replay) more.append(button("Replay with stats", () => { shut(); openReplay(c.replay.id); }));
  more.append(button("Open in my video player", () => post("/api/blackbox/open", { clip: c.id }).catch((e) => say(e.message, true))));
  q("[data-x]").addEventListener("click", shut);
  d.addEventListener("keydown", (e) => e.stopPropagation());
  // Let go of the file, or Windows won't rename or delete it.
  d.addEventListener("close", () => { v.pause(); v.removeAttribute("src"); v.load(); d.remove(); }, { once: true });
  v.src = videoUrl(c.id); if (mp4) marks();
  document.body.append(d); d.showModal();
}
