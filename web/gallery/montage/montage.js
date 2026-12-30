// The montage: cuts the kills out of the player's own videos and plays them once, one after another, into a canvas
// that is recorded. Everything happens in this window, on this PC; the result goes into VerseLink's own folder.
import { tier, txt, words } from "../../overlay/streaks.js";

const $ = (id) => document.getElementById(id);
const el = (tag, text = "", cls = "") => Object.assign(document.createElement(tag), { textContent: text, className: cls });
const videoUrl = (id) => `/api/blackbox/video/${encodeURIComponent(id)}`, madeUrl = (n) => `/api/montage/file/${encodeURIComponent(n)}`;
const say = (t) => { $("msg").textContent = t; };
const time = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
const many = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;
const read = (key, def) => { try { return { ...def, ...JSON.parse(localStorage.getItem(key)) }; } catch { return def; } };

/** Kills closer together than this are one streak, as in the app (when no called kill says otherwise). */
const CHAIN = 90, TITLE = 2.4, TOTALS = 3.4, FPS = 30;
/** Our own names, from this many in a row on. */
const NAMES = [[10, "Ace of the verse"], [7, "Storm front"], [5, "Clean sweep"], [4, "Four down"], [3, "Hat trick"], [2, "Two down"], [1, "Kill"]];
const nameOf = (n) => NAMES.find((x) => n >= x[0])[1];

const cfg = read("scdash.montage", { title: "", before: 8, after: 2.5, order: "old", size: "1080", vol: 1, mvol: 0.5, words: true, counter: true, end: true });
/** Kills the player changed by hand, by video: {id: [{at, row?}]}. */
const edits = read("scdash.montageKills", {});
let clips = [], open = null, made = [], busy = null;
/** WebKitGTK (Linux) has a MediaRecorder that can't write any kind of video. */
const canRecord = typeof MediaRecorder !== "undefined" && ["video/mp4", "video/webm"].some((t) => MediaRecorder.isTypeSupported(t));

/** The kills in a clip, in seconds from its start. `call` is when it was called out, to spot the same kill in two videos. */
function kills(c) {
  if (edits[c.id]) return edits[c.id];
  if (!c.dur) return [];
  return c.kills.map((k) => ({ at: Math.max(0, Math.min(c.dur, c.dur - k.beforeEnd / 1000)), row: k.row, call: c.endMs - k.beforeEnd })).sort((a, b) => a.at - b.at);
}

/** The pieces to play, in order: {c, from, to, kills: [{at, n, total}]}. */
function plan() {
  const list = clips.filter((c) => c.on && c.dur).sort((a, b) => a.endMs - b.endMs), parts = [], seen = [];
  for (const c of list) {
    const all = kills(c), mine = all.filter((k) => k.call == null || !seen.some((t) => Math.abs(t - k.call) < 1500));
    seen.push(...mine.map((k) => k.call).filter((t) => t != null));
    if (!all.length) { parts.push({ c, from: Math.max(0, c.dur - 10), to: c.dur, kills: [] }); continue; }
    let last = null;
    for (const k of mine) {
      const from = Math.max(0, k.at - cfg.before), to = Math.min(c.dur, k.at + cfg.after), n = k.row ?? (last && k.at - last.at < CHAIN ? last.n + 1 : 1);
      last = { at: k.at, n };
      const p = parts.at(-1);
      if (p?.c === c && from <= p.to) { p.to = Math.max(p.to, to); p.kills.push(last); } else parts.push({ c, from, to, kills: [last] });
    }
  }
  if (cfg.order === "new") parts.reverse();
  const top = (p) => Math.max(0, ...p.kills.map((k) => k.n));
  if (cfg.order === "best") parts.sort((a, b) => top(a) - top(b));
  let total = 0;
  for (const p of parts) for (const k of p.kills) k.total = ++total;
  return { parts, total, best: Math.max(0, ...parts.map(top)), secs: parts.reduce((s, p) => s + p.to - p.from, 0) + (cfg.title ? TITLE : 0) + (cfg.end && total ? TOTALS : 0) };
}

// ---- the list and the settings ----

function tile(c) {
  const box = el("div", "", "mo-clip"), tick = el("input"), b = el("button"), pic = el("canvas"), line = el("span"), n = kills(c).length;
  tick.type = "checkbox"; tick.checked = c.on; tick.setAttribute("aria-label", `Use ${c.name}`);
  tick.addEventListener("change", () => { c.on = tick.checked; draw(); });
  b.type = "button"; b.title = c.name;
  pic.width = 320; pic.height = 180;
  if (c.pic) pic.getContext("2d").drawImage(c.pic, 0, 0);
  line.append(el("b", new Date(c.endMs).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })), el("small", c.dur ? time(c.dur) : c.bad ? "can't be played" : ""));
  b.append(pic, line);
  b.addEventListener("click", () => look(c));
  tick.disabled = !!c.bad;
  box.classList.toggle("on", c.on); box.classList.toggle("open", open === c);
  box.append(b, tick);
  if (n) box.append(el("em", many(n, "kill")));
  return box;
}

function draw() {
  $("clips").replaceChildren(...clips.map(tile));
  $("empty").hidden = clips.length > 0;
  $("count").textContent = clips.length ? many(clips.length, "video") : "";
  const p = plan();
  $("sum").textContent = p.parts.length ? `${many(p.total, "kill")} · ${time(p.secs)}` : "Tick a clip";
  $("make").disabled = !p.parts.length || !!busy || !canRecord;
  if (open) marks();
}

function look(c) {
  open = c;
  $("edit").hidden = false; $("edit-name").textContent = c.name;
  if ($("look").dataset.id !== c.id) { $("look").dataset.id = c.id; $("look").src = videoUrl(c.id); }
  const k = kills(c)[0];
  if (k) $("look").currentTime = Math.max(0, k.at - 3);
  draw();
}

function marks() {
  const c = open, list = kills(c), at = (s) => `${(100 * s) / (c.dur || 1)}%`;
  $("line").replaceChildren(
    ...list.map((k) => { const u = el("u"), a = Math.max(0, k.at - cfg.before); u.style.left = at(a); u.style.width = at(Math.min(c.dur, k.at + cfg.after) - a); return u; }),
    ...list.map((k) => { const i = el("i"); i.style.left = at(k.at); return i; }),
  );
  $("marks").replaceChildren(...list.map((k, i) => {
    const chip = el("span", "", "chip"), go = el("button", `Kill at ${time(k.at)}`), x = el("button", "×");
    go.type = x.type = "button"; x.setAttribute("aria-label", `Remove the kill at ${time(k.at)}`);
    go.addEventListener("click", () => { $("look").currentTime = Math.max(0, k.at - 3); $("look").play().catch(() => {}); });
    x.addEventListener("click", () => change(c, list.filter((_, j) => j !== i)));
    chip.append(go, x);
    return chip;
  }));
}

function change(c, list) {
  edits[c.id] = list.sort((a, b) => a.at - b.at);
  // Only the newest changes are worth keeping.
  for (const id of Object.keys(edits).slice(0, -60)) delete edits[id];
  localStorage.setItem("scdash.montageKills", JSON.stringify(edits));
  draw();
}
$("mark").addEventListener("click", () => {
  if (!open?.dur) return;
  const at = Math.round($("look").currentTime * 10) / 10;
  open.on = true;
  if (!kills(open).some((k) => Math.abs(k.at - at) < 0.5)) change(open, [...kills(open), { at }]);
});

for (const id of ["title", "before", "after", "order", "size", "vol", "mvol"]) {
  const i = $(id), number = i.type === "number" || i.type === "range";
  i.value = cfg[id];
  i.addEventListener("change", () => {
    cfg[id] = number ? Math.max(+i.min, Math.min(+i.max, +i.value || +i.min)) : i.value.trim();
    i.value = cfg[id];
    keep();
  });
}
for (const id of ["words", "counter", "end"]) { $(id).checked = cfg[id]; $(id).addEventListener("change", (e) => { cfg[id] = e.target.checked; keep(); }); }
function keep() { localStorage.setItem("scdash.montage", JSON.stringify(cfg)); draw(); }

/** Resolves on `ok`, gives up on an error or after `ms`. */
const once = (v, ok, ms = 15000) => new Promise((yes, no) => {
  const end = (f, x) => { clearTimeout(t); v.removeEventListener(ok, good); v.removeEventListener("error", bad); f(x); };
  const good = () => end(yes), bad = () => end(no, new Error("This video can't be played here.")), t = setTimeout(() => end(no, new Error("This video took too long to open.")), ms);
  v.addEventListener(ok, good); v.addEventListener("error", bad);
});
const player = () => Object.assign(document.createElement("video"), { playsInline: true, preload: "auto" });

/** Lengths and pictures, one video at a time so the page never holds many files open. */
async function pictures() {
  const v = player(); v.muted = true;
  for (const c of clips) {
    if (busy) await busy.catch(() => {});
    try {
      let ready = once(v, "loadedmetadata"); v.src = videoUrl(c.id); await ready;
      if (Number.isFinite(v.duration)) c.dur = v.duration;
      ready = once(v, "seeked"); v.currentTime = Math.max(0, (kills(c)[0]?.at ?? c.dur - 5) - 1); await ready;
      c.pic = el("canvas"); c.pic.width = 320; c.pic.height = 180;
      cover(c.pic.getContext("2d"), v, 320, 180);
    } catch { c.bad = true; c.on = false; }
    draw();
  }
  v.removeAttribute("src"); v.load();
}
function cover(g, v, W, H) {
  const k = Math.max(W / v.videoWidth, H / v.videoHeight), w = v.videoWidth * k, h = v.videoHeight * k;
  g.drawImage(v, (W - w) / 2, (H - h) / 2, w, h);
}

function finished() {
  $("made-box").hidden = !made.length;
  $("made").replaceChildren(...made.slice(0, 12).map((n) => {
    const b = el("button", new Date(+n.match(/\d+/)[0]).toLocaleString([], { dateStyle: "medium", timeStyle: "short" }), "btn small");
    b.type = "button"; b.addEventListener("click", () => { $("result").src = madeUrl(n); $("result").play().catch(() => {}); });
    return b;
  }));
  if (made.length && !$("result").getAttribute("src")) $("result").src = madeUrl(made[0]);
}
$("folder").addEventListener("click", async () => {
  const r = await fetch("/api/montage/open", { method: "POST", headers: { "content-type": "application/json" }, body: "{}" });
  if (!r.ok) say((await r.json().catch(() => ({}))).error ?? "The folder couldn't be opened.");
});

// ---- making it ----

/** Words in the middle of a full picture: the title, the totals. */
function plate(g, W, H, t, stay, x) {
  g.fillStyle = "#050b14"; g.fillRect(0, 0, W, H);
  const l = g.createRadialGradient(W / 2, H / 2, 0, W / 2, H / 2, W * 0.6);
  l.addColorStop(0, `${x.col}30`); l.addColorStop(1, `${x.col}00`); g.fillStyle = l; g.fillRect(0, 0, W, H);
  g.save(); g.scale(W / 1500, W / 1500); g.translate(0, (H * 1500) / W / 2 - 196); words(g, t, x, stay, false); g.restore();
}
function over(g, W, H, part, at, gap) {
  const u = W / 1920, k = part.kills.findLast((x) => at >= x.at);
  if (gap < 0.25) { g.fillStyle = `rgba(0,0,0,${1 - gap / 0.25})`; g.fillRect(0, 0, W, H); }
  if (cfg.counter && part.kills.length) {
    const n = k ? k.total : part.kills[0].total - 1;
    g.save(); g.scale(u, u); txt(g, String(n), 1860, 110, 84, "#ffc14d", { a: "right" }); txt(g, n === 1 ? "KILL" : "KILLS", 1860, 144, 28, "#fff", { a: "right", sp: 3 }); g.restore();
  }
  if (!cfg.words || !k) return;
  const next = part.kills.find((x) => x.at > at)?.at ?? Infinity, stay = Math.min(2.4, next - k.at, Math.max(0.9, part.to - k.at)), T = tier(k.n);
  g.save(); g.translate(W * 0.2, H * 0.56); g.scale((W * 0.6) / 1500, (W * 0.6) / 1500);
  words(g, at - k.at, { title: nameOf(k.n), text: k.n > 1 ? `${k.n} kills in a row` : "", n: k.n, small: k.n < 2, col: T[1], dark: T[2], power: Math.max(0.3, T[4]) }, stay, true);
  g.restore();
}

const KINDS = ["avc1.640028,mp4a.40.2", "avc1.42E028,mp4a.40.2", "avc1.42E01F,mp4a.40.2", "avc1.640028,opus", "avc1.42E01F,opus"].map((c) => `video/mp4;codecs=${c}`).concat("video/mp4", "video/webm;codecs=vp9,opus", "video/webm");

async function make() {
  const { parts, total, best, secs } = plan(), stage = $("stage"), g = stage.getContext("2d", { alpha: false });
  const H = +cfg.size, W = (H * 16) / 9, type = KINDS.find((k) => MediaRecorder.isTypeSupported(k));
  if (!type) throw new Error("This window can't record video.");
  stage.width = W; stage.height = H; stage.hidden = $("bar").hidden = $("stop").hidden = false;
  $("look").pause(); $("result").pause();
  await Promise.all([600, 700].map((w) => document.fonts.load(`${w} 40px "HUD Sans"`))).catch(() => {});

  const sound = new AudioContext(), out = sound.createMediaStreamDestination(), game = sound.createGain(), tune = sound.createGain();
  game.gain.value = cfg.vol; tune.gain.value = cfg.mvol; game.connect(out); tune.connect(out);
  // Silence all along, or the sound track would stop between clips.
  const hush = sound.createConstantSource(); hush.offset.value = 0; hush.connect(out); hush.start();
  const pair = [player(), player()];
  for (const v of pair) sound.createMediaElementSource(v).connect(game);
  const file = $("music").files[0], music = file && Object.assign(new Audio(URL.createObjectURL(file)), { loop: true });
  if (music) sound.createMediaElementSource(music).connect(tune);

  const rec = new MediaRecorder(new MediaStream([...stage.captureStream(FPS).getVideoTracks(), ...out.stream.getAudioTracks()]), { mimeType: type, videoBitsPerSecond: H > 720 ? 16e6 : 8e6, audioBitsPerSecond: 192e3 });
  const bits = []; let failed = null, stopped = false, playing = null, waiting = false, done = 0;
  rec.ondataavailable = (e) => { if (e.data.size) bits.push(e.data); };
  rec.onerror = (e) => { failed = e.error ?? new Error("Recording failed."); };
  $("stop").onclick = () => { stopped = true; };

  // Hidden windows draw nothing, so everything waits until this one is back.
  const rest = () => document.hidden || waiting;
  const hold = () => {
    if (rest()) { if (rec.state === "recording") rec.pause(); music?.pause(); playing?.pause(); }
    else { if (rec.state === "paused") rec.resume(); music?.play().catch(() => {}); playing?.play().catch(() => {}); }
    if (document.hidden) say("Waiting: open this window again to go on.");
  };
  document.addEventListener("visibilitychange", hold);
  /** Calls `f(seconds)` for every picture until it says stop. */
  const run = (f) => new Promise((yes, no) => {
    let t = 0, last = performance.now();
    const step = (now) => {
      if (failed || stopped) return no(failed ?? new Error("Stopped."));
      if (!rest()) t += Math.min(0.1, (now - last) / 1000);
      last = now;
      try { if (!rest() && f(t) === false) return yes(); } catch (e) { return no(e); }
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  });
  const progress = (t) => { $("bar").value = (done + t) / secs; say(`Making it: ${time(Math.min(secs, done + t))} of ${time(secs)}. Keep this window open and in view.`); };
  const card = async (stay, x) => { await run((t) => { plate(g, W, H, t, stay, x); progress(t); return t < stay; }); done += stay; };
  const prepare = async (v, p) => { let r = once(v, "loadedmetadata"); v.src = videoUrl(p.c.id); await r; r = once(v, "seeked"); v.currentTime = p.from; await r; };

  try {
    await sound.resume();
    let ready = prepare(pair[0], parts[0]);
    await ready;
    rec.start(1000);
    hold();
    if (cfg.title) await card(TITLE, { title: cfg.title, text: "", n: 0, col: "#ffc14d", dark: "#a4500e", power: 0.8 });
    for (let i = 0; i < parts.length; i++) {
      const p = parts[i], v = pair[i % 2], next = parts[i + 1];
      waiting = true; hold();
      await ready;
      await v.play();
      playing = v; waiting = false; hold();
      if (next) { ready = prepare(pair[(i + 1) % 2], next); ready.catch(() => {}); }
      let still = 0, was = -1;
      await run((t) => {
        const at = v.currentTime;
        g.fillStyle = "#000"; g.fillRect(0, 0, W, H); cover(g, v, W, H); over(g, W, H, p, at, at - p.from);
        progress(Math.max(0, at - p.from));
        if (at !== was) { was = at; still = t; }
        if (t - still > 8) throw new Error(`${p.c.name} stopped playing.`);
        return at < p.to && !v.ended;
      });
      v.pause(); playing = null;
      done += p.to - p.from;
    }
    if (cfg.end && total) {
      if (music) tune.gain.linearRampToValueAtTime(0, sound.currentTime + TOTALS);
      await card(TOTALS, { title: many(total, "kill"), text: best > 1 ? `Best streak: ${best} in a row` : "", n: 0, col: tier(best)[1], dark: tier(best)[2], power: 0.8 });
    }
    const end = new Promise((yes) => { rec.onstop = yes; });
    rec.stop(); await end;
    if (failed) throw failed;
    say("Saving…");
    const r = await fetch(`/api/montage/save?ext=${type.includes("mp4") ? "mp4" : "webm"}`, { method: "POST", headers: { "content-type": "application/octet-stream" }, body: new Blob(bits) });
    const a = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(a.error ?? "It couldn't be saved.");
    made.unshift(a.name); finished();
    $("result").src = madeUrl(a.name);
    say("Done. Your montage is below, and in the folder.");
    $("made-box").scrollIntoView({ behavior: "smooth", block: "nearest" });
  } finally {
    document.removeEventListener("visibilitychange", hold);
    if (rec.state !== "inactive") rec.stop();
    for (const v of pair) { v.pause(); v.removeAttribute("src"); v.load(); }
    if (music) { music.pause(); URL.revokeObjectURL(music.src); }
    sound.close();
    stage.hidden = $("bar").hidden = $("stop").hidden = true;
  }
}
$("make").addEventListener("click", async () => {
  busy = make(); $("make").disabled = true;
  try { await busy; } catch (e) { say(e.message); }
  busy = null; draw();
});

const first = await fetch("/api/montage").then((r) => r.json()).catch(() => ({ clips: [] }));
clips = first.clips.map((c) => ({ ...c, dur: c.durMs ? c.durMs / 1000 : null, on: c.kills.length > 0 || !!edits[c.id]?.length }));
made = first.made ?? [];
if (first.dir) $("folder").title = first.dir;
draw(); finished(); pictures();
