// Plays the player's own music (crates/core/src/music.rs says which list when). One window plays: the app itself, or
// a browser on this PC when only the server runs. Where it is in each list is kept, so it goes on after a change of
// page or of list.
const KEY = "scdash.music", GONE = 6; // that many files in a row that won't play: give up
const read = () => { try { return JSON.parse(sessionStorage.getItem(KEY)) ?? {}; } catch { return {}; } };
let at = { lists: {}, manual: null, paused: false, ...read() };
const keep = () => sessionStorage.setItem(KEY, JSON.stringify(at));

let view = null, audio = null, playing = null, level = 0, goal = 0, quiet = 0, bad = 0, timer = 0, mixed = 0, mine = false, free = null;
const FADE_MS = 1000;
const told = new Set();
/** Called with { list, i, name, paused } or null whenever that changes. */
export function onMusic(f) { told.add(f); f(now()); }
export const now = () => (playing && audio ? { list: playing.id, i: playing.i, name: playing.files[playing.i], paused: at.paused } : null);
const tell = () => told.forEach((f) => f(now()));

const loud = () => ((view?.volume ?? 40) / 100) ** 1.6 * (Date.now() < quiet ? 0.35 : 1);
function mix() {
  if (!audio) { clearInterval(timer); timer = 0; return; }
  // By the clock: behind the game a window's timers only run about once a second.
  const t = Date.now(), step = Math.min(1, (t - mixed) / FADE_MS);
  mixed = t;
  level += Math.sign(goal - level) * Math.min(Math.abs(goal - level), step);
  const want = level * loud();
  audio.volume = Math.max(0, Math.min(1, audio.volume + (want - audio.volume) * Math.min(1, step * 6)));
  if (level === 0 && goal === 0) { drop(); next(); }
}
/** Ends what plays now, and keeps where it was. */
function drop() {
  if (!audio) return;
  remember(); audio.onended = audio.onerror = null; audio.pause(); audio.removeAttribute("src"); audio.load();
  audio = playing = null; tell();
}
function remember() { if (audio && playing) { Object.assign(at.lists[playing.id] ??= {}, { t: audio.currentTime }); keep(); } }

const mix_order = (n) => { const o = [...Array(n).keys()]; for (let i = n - 1; i > 0; i--) { const k = Math.floor(Math.random() * (i + 1)); [o[i], o[k]] = [o[k], o[i]]; } return o; };
function place(list) {
  const p = at.lists[list.id] ??= {};
  const n = list.files.length, how = `${n}|${list.shuffle}`;
  if (p.how !== how) Object.assign(p, { how, order: list.shuffle ? mix_order(n) : null, k: list.shuffle ? 0 : p.k ?? 0, t: 0 });
  if (p.k >= n) Object.assign(p, { order: list.shuffle ? mix_order(n) : null, k: 0, t: 0 });
  return { p, i: p.order ? p.order[p.k] : p.k };
}
function wanted() {
  if (!view) return null;
  const id = at.manual ?? (view.on ? view.now?.list : null);
  return view.lists.find((l) => l.id === id && l.files.length) ?? null;
}
/** Starts the wanted list, or fades the wrong one out first. */
function next() {
  const list = mine ? wanted() : null;
  if (audio) {
    goal = list && list.id === playing.id ? 1 : 0;
    // Tracks came or went: this one plays on if it still has its place.
    if (goal && list.files[playing.i] !== playing.files[playing.i]) { drop(); next(); }
    return;
  }
  if (!list || at.paused || bad >= GONE) return;
  const { p, i } = place(list);
  // Never the browser's kept copy: another file may have this number by now.
  audio = new Audio(`/api/music/file/${list.id}/${i}?${Date.now()}`);
  playing = { id: list.id, i, files: list.files };
  // A window behind the game may not get to fade it in for a minute.
  goal = 1; mixed = Date.now(); level = document.hidden ? 1 : 0; audio.volume = level * loud();
  if (p.t) audio.currentTime = p.t;
  const on = () => { drop(); p.k++; p.t = 0; keep(); next(); };
  audio.onended = on;
  audio.onerror = () => { bad++; on(); };
  audio.onplaying = () => { bad = 0; };
  // Not allowed before the first click in a browser: then with that click.
  audio.play().catch((e) => { if (e.name === "NotAllowedError") addEventListener("pointerdown", () => audio?.play().catch(() => {}), { once: true }); });
  timer ||= setInterval(mix, 60);
  keep(); tell();
}

/** The app plays by itself; a browser beside it would only repeat it. */
async function may() {
  if (window.top !== window.self || location.pathname.startsWith("/overlay/view")) return false;
  if ("__TAURI_INTERNALS__" in window) return true;
  const w = await fetch("/api/window").then((r) => r.json()).catch(() => null);
  return !!w && !w.desktop;
}
let started = null;
/** Call with every new state from the app. */
export async function setMusic(v) {
  view = v; bad = 0;
  if (at.manual != null && !v.lists.some((l) => l.id === at.manual)) at.manual = null;
  started ??= may().then((ok) => {
    if (!ok) return;
    if (!navigator.locks) { mine = true; next(); return; }
    // The other window closes: this one goes on.
    navigator.locks.request("scdash-music", () => new Promise((done) => { free = done; mine = true; at = { lists: {}, manual: null, paused: false, ...read() }; next(); tell(); }));
  });
  await started;
  next();
  if (audio && playing) playing.files = v.lists.find((l) => l.id === playing.id)?.files ?? playing.files;
  tell();
}
/** The buttons: a list by hand (null: back to playing by itself), the next track, pause. */
export function playList(id) { at.manual = id; at.paused = false; bad = 0; keep(); audio?.play().catch(() => {}); next(); tell(); }
export function skip() { if (audio) audio.onended(); }
export function pause() {
  at.paused = !at.paused; keep();
  if (at.paused) audio?.pause(); else if (audio) audio.play().catch(() => {}); else next();
  tell();
}
/** For the buttons: whether this window plays, what was picked by hand, paused, and whether its files won't play. */
export const how = () => ({ mine, manual: at.manual, paused: at.paused, broken: bad >= GONE });
/** The copilot speaks: softer for as long as that takes. */
export function hush(text) { quiet = Math.max(quiet, Date.now() + 1200 + String(text).length * 65); }
addEventListener("pagehide", () => { remember(); free?.(); });
setInterval(() => { if (audio && !at.paused) remember(); }, 2000);
