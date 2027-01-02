// Talk: quick calls on the left, the squad as a ring, what the player can do now, and who hears them.
// Everything here comes from what players typed, picked, pressed or said, never from the game.
import { $, v, make, onRender, es, api, put, taken, say, hail, took, cap, pretty } from "./radio.js";
import { groupOf, colour } from "./calls.js";
import { discord } from "/discord.js";
import { voices } from "/command/voices.js";
import * as speech from "/command/speech.js";
import { sleep } from "/command/alive.js";
import { openMoves } from "/command/moves.js";
import { ask as sure } from "/dialog.js";

const SET = "scdash.squad.set.v1", SAY = { coming: "On the way", hold: "Hold on", no: "Can't come" };
const SETS = [["fight", "Fight"], ["flight", "Flight"], ["roleplay", "Roleplay"], ["own", "My own"]];
let on = false, room = null, set = localStorage.getItem(SET) ?? "fight", picked = 0, busy = false;

const low = (t) => (t ?? "").trim().toLowerCase();
const initials = (n) => { const w = n.trim().split(/\s+/); return (w.length > 1 ? [...w[0]][0] + [...w[1]][0] : [...n].slice(0, 2).join("")).toUpperCase(); };
const list = (l) => l.length < 2 ? l.join("") : `${l.slice(0, -1).join(", ")} and ${l.at(-1)}`;
const up = (t) => t[0].toUpperCase() + t.slice(1);
const time = (t) => new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
const setText = (e, t) => { if (e.textContent !== t) e.textContent = t; };

async function ask(what, body) {
  const r = await fetch(`/api/command${what}`, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const d = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(d.error || `Error ${r.status}`);
  return d;
}
async function act(what, body) {
  if (busy) return;
  busy = true;
  try { room = await ask(`/${what}`, body); say("msg", room.said ?? "", true); } catch (e) { say("msg", e.message); }
  busy = false;
  draw();
}
async function load() { try { room = await ask(""); draw(); } catch { /* restarting */ } }

/** The squad and its calls. Without a session: the player, their station, and whoever answers through the Discord channel. */
function model() {
  const s = v.settings, inSquad = room && room.role !== "none" && room.ready && room.me;
  const pilots = inSquad ? room.pilots.filter((p) => p.app || p.voice) : [{ id: "me", name: s.callsign || "Pilot", app: true }];
  const me = inSquad ? room.me : "me", calls = inSquad ? room.calls.map((c) => ({ ...c })) : [];
  const known = (name) => { const p = pilots.find((p) => low(p.name) === low(name)) ?? { id: `n:${low(name)}`, name, guest: true, voice: true }; if (!pilots.includes(p)) pilots.push(p); return p.id; };
  for (const h of v.hails.hails) {
    const c = calls.find((c) => c.id === h.id && !h.test);
    if (c) { Object.assign(c, { spot: h.spot, where: h.where, voice: h.voice }); continue; }
    if (inSquad && !h.test) continue;
    calls.push({ id: h.id, test: h.test, name: h.name, words: h.words, on: h.on, atMs: h.atMs, done: h.done, spot: h.spot, where: h.where, voice: h.voice, who: h.mine ? me : known(h.name), answers: h.answers.map((a) => ({ who: a.me ? me : known(a.name), name: a.name, what: a.what })) });
  }
  const open = calls.filter((c) => !c.done), mine = open.find((c) => c.who === me), my = (c) => c.answers.findLast((a) => a.who === me)?.what;
  const c = open.find((c) => c.id === picked) ?? mine ?? open.find((c) => my(c) === "coming") ?? open.at(-1) ?? null;
  const line = inSquad ? room.line : null, pairs = inSquad ? room.pairs ?? [] : [];
  return { inSquad, pilots, me, open, mine, c, my: c && my(c), line, pairs, station: (inSquad && room.station) || v.place.speaks, commands: inSquad && room.commands, name: (id) => pilots.find((p) => p.id === id)?.name ?? "Somebody" };
}

// ---------------------------------------------------------------- the table
/** The picture a pilot picked for themselves, if this PC shows it. */
function face(p, me) {
  if (p.id === me) return v.settings.look.image;
  const m = v.settings.matesPics && v.mates.find((m) => low(m.handle) === low(p.name) && !m.blocked);
  return m ? m.image : "";
}
/** The squad around its station: the same table as the command screen's Roleplay look, with larger pictures. */
function table(m) {
  const el = $("tk-scene"), ring = $("tk-ring"), mid = ring.parentElement, all = el.parentElement;
  if (!ring.offsetWidth) return;
  const { c, line, pairs, me } = m, alone = all.offsetWidth - mid.offsetWidth < 40, W = all.offsetWidth, H = alone ? mid.offsetTop + mid.offsetHeight : all.offsetHeight;
  const x = mid.offsetLeft, y = mid.offsetTop + ring.offsetTop - (ring.offsetParent === mid ? 0 : mid.offsetTop), w = ring.offsetWidth, h = ring.offsetHeight, small = w < 560;
  const rem = Math.max(14, Math.min(24, Math.min(w * .02, h * .026)));
  el.style.height = `${H}px`;
  el.style.setProperty("--r", `${rem.toFixed(1)}px`);
  const other = line && m.pilots.find((p) => low(p.name) === low(line.with))?.id, inCall = line?.on ? [me, other] : [], pairOf = (id) => pairs.find((q) => q.includes(id));
  const talks = (p) => speech.speaks(false, p.name);
  const state = (p) => {
    const a = c?.answers.findLast((a) => a.who === p.id)?.what, q = pairOf(p.id);
    const k = inCall.includes(p.id) ? "dir" : c && p.id === c.who ? "ask" : q ? "dir" : a ?? (m.open.some((o) => o.who === p.id) ? "own" : "none");
    return [k, talks(p) ? "Speaking" : p.away ? "Away" : inCall.includes(p.id) ? "Listening" : q ? `Talks with ${m.name(q.find((x) => x !== p.id))}` : k === "ask" ? "Needs support" : k === "own" ? "Own call" : SAY[k] ?? (c ? "No answer yet" : "Ready")];
  };
  const routes = [];
  if (c) for (const p of m.pilots) { const a = c.answers.findLast((a) => a.who === p.id)?.what; if (p.id !== c.who && !(inCall.includes(p.id) && inCall.includes(c.who)) && !(pairOf(p.id)?.includes(c.who)) && (a === "coming" || a === "hold")) routes.push([p.id, c.who, a, a === "hold"]); }
  if (other) routes.push([me, other, "dir", !line.on]);
  for (const [a, b] of pairs) if (!(inCall.includes(a) && inCall.includes(b))) routes.push([a, b, "dir"]);
  const has = (k, soft) => routes.some((r) => r[2] === k && !!r[3] === soft);
  const key = [["link", "var(--hi)", `Pilot to ${m.station}`], has("coming", false) && ["way", "var(--ans)", "Comes to help"], has("hold", true) && ["hold", "var(--hold)", "Asks to hold on"], has("dir", true) && ["wait", "var(--gold)", "Waits for a direct call"], has("dir", false) && ["dir", "var(--gold)", "Pilot to pilot"]].filter(Boolean);
  if ($("tk-key").dataset.is !== String(key)) { $("tk-key").dataset.is = String(key); $("tk-key").replaceChildren(...key.map(([k, color, t]) => { const e = make("span", { className: `k-${k}`, textContent: t }); e.style.setProperty("--c", color); return e; })); }
  voices(el, {
    v: { pilots: m.pilots, station: m.station }, c: inCall.length ? null : c, state, hole: [x, y, w, h], box: [W, H], rem, small, initials, routes,
    face: (p) => face(p, me), big: m.pilots.length > 10 ? 1.2 : 1.7, name: (p) => `${m.inSquad && m.pilots.length > 1 && p.id === room.commander ? "★ " : ""}${p.name}${p.id === me ? " (you)" : ""}`,
    label: (p) => p.id === me ? "You. Press to change your picture" : canRemove(m, p) ? `${p.name}. Press to remove them from the squad` : "",
  });
}
$("tk-moves").onclick = openMoves;
/** Only the host can take somebody out, and only who is in with VerseLink. */
const canRemove = (m, p) => m.inSquad && room.role === "host" && p.app && !p.host && p.id !== m.me;
$("tk-scene").addEventListener("click", async (e) => {
  const seat = e.target.closest("button.v-seat"), m = seat && model(), p = m?.pilots.find((p) => p.id === seat.dataset.pilot);
  if (!p || !canRemove(m, p)) { if (seat) location.hash = "#character"; return; }
  if (!(await sure(`Remove ${p.name} from the squad?${p.away ? " Their VerseLink hasn't answered for a while." : ""} They can join again with the invite link.`, { ok: "Remove", danger: true }))) return;
  try {
    const r = await fetch("/api/squad/kick", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ id: p.id }) });
    if (!r.ok) throw new Error((await r.json()).error);
    say("msg", `${p.name} is out of the squad.`, true);
    await load();
  } catch (e) { say("msg", e.message); }
});

// ---------------------------------------------------------------- what is going on, and what the player can do
function words(m) {
  const { c, line, me, my } = m, talk = v.settings.talkKey;
  if (v.hails.askSpot && (!line || line.yes)) return ["ask", "Send your position to those who come?", "Nobody has it yet. Only those who press “On my way” get it. Without an answer it is forgotten."];
  if (line?.on) return ["dir", `You talk directly with ${line.with}`, `${!v.desktop ? "To talk yourself, use the VerseLink program." : v.callMic === "open" ? "Your microphone is open, just talk." : `Your microphone is muted${talk ? `, hold ${pretty(talk)} to talk` : ""}.`} Quick calls and typed words go into this call too. ` + (room.overheard ? "The others only hear distant chatter with a word here and there." : "Only the two of you hear this. The others keep the main channel.")];
  if (line && !line.yes) return ["dir", line.asks ? `${line.with} wants to talk with you directly` : `${m.station} connects you with ${line.with}`, `The call starts when both accept.${v.settings.app.open_mic ? " Then your microphone is open for the two of you, and you can mute it." : ""}`];
  if (line) return ["dir", `Waiting for ${line.with} to accept`, "The question goes away by itself after 45 seconds."];
  if (c) {
    const by = (k) => c.answers.filter((a) => a.what === k).sort((a, b) => (b.who === me) - (a.who === me)).map((a) => a.who === me ? "you" : a.name), come = by("coming"), who = c.who === me ? "you" : c.name;
    const parts = [come.length && `${list(come)} ${come.length > 1 || come[0] === "you" ? "come" : "comes"}`, by("hold").length && `${list(by("hold"))} ${by("hold").length > 1 || by("hold")[0] === "you" ? "ask" : "asks"} to hold on`, by("no").length && `${list(by("no"))} can't come`].filter(Boolean);
    const spot = c.who === me ? (c.spot ? "Your position goes to those who come." : v.positionsOff ? "Sharing positions is switched off in the Dashboard's settings." : v.settings.hails.spot ? "Type /showlocation in the game chat if they should find you. It asks before it sends." : "") : my === "coming" ? (c.where ? "Their position is your waypoint." : "They haven't sent a position yet.") : c.spot ? "You get their position when you come." : "";
    const sub = [c.words && `“${c.words}”.`, parts.length ? up(`${parts.join(", ")}.`) : c.who === me ? "Nobody has answered yet." : "", spot].filter(Boolean).join(" ");
    if (come.length) return ["ok", c.who === me ? `${come.length} ${come.length > 1 ? "are" : "is"} on the way to you` : come.length === 1 && come[0] === "you" ? `You are on the way to ${c.name}` : `${come.length} are on the way to ${c.name}`.replace(/^1 are/, "1 is"), sub];
    return ["ask", c.who === me ? "Your squad has heard you" : `${c.name}${c.on ? ` near ${c.on}` : ""} needs support`, sub || `Say whether you come, so that ${who} knows.`];
  }
  const pair = m.pairs[0];
  if (pair) return ["", `${m.name(pair[0])} and ${m.name(pair[1])} talk directly`, room.overheard ? "You hear them far away, a word here and there." : "Nobody else hears them."];
  if (!m.inSquad) return ["", "Only you and your station", v.canHail ? "Your bot is in the voice channel, so you can ask for support." : "Host or join a squad under Squad and setup, and everybody shows up here."];
  return ["", "All quiet", m.pilots.length > 1 ? "Everybody is here. Say something, or ask for help." : `Nobody else is here yet. ${talk ? `${m.station} answers if you talk to it.` : ""}`];
}
const button = (text, key, f, cls = "") => { const b = make("button", { type: "button", className: `tk-b ${cls}` }, make("span", { textContent: text })); if (key) b.append(make("kbd", { textContent: cap(key), title: pretty(key) })); b.onclick = () => f(b); return b; };
function actions(m) {
  const { c, line, me, my } = m, k = v.settings.hails, out = [];
  const over = (t) => button(t, "", (b) => hail({ do: "over" }, b), "yes");
  const ask = v.hails.askSpot;
  if (ask && (!line || line.yes)) {
    const keys = ask.keys && !line;
    out.push(button("Send my position", keys ? k.coming : "", (b) => hail({ do: "position", on: true }, b), "yes"), button("Don't send", keys ? k.no : "", (b) => hail({ do: "position", on: false }, b), "no"));
  }
  if (line) {
    if (!line.yes) out.push(button("Accept", k.coming, () => act("line", { call: line.n, yes: true }), "yes"), button("Not now", k.no, () => act("line", { call: line.n, yes: false }), "no"));
    else out.push(button(line.on ? "End the direct call" : "Cancel", k.direct, () => act("line", { call: line.n, yes: false })));
    if (line.on && v.desktop) out.unshift(button(v.callMic === "open" ? "Mute my microphone" : "Open my microphone", "", () => api("call-mic", { on: v.callMic !== "open" }).then(took).catch((e) => say("msg", e.message)), v.callMic === "open" ? "" : "yes"));
    if (line.on && m.mine) out.push(over("I'm safe, thank you"));
    return out;
  }
  const free = (id) => m.pilots.find((p) => p.id === id)?.app && m.inSquad && room.connects && !m.pairs.some((p) => p.includes(id)) && !id.startsWith("n:");
  const talkTo = (id, key) => button(`Talk to ${m.name(id)}`, key, () => act("connect", { id: me, to: id }), "hot");
  if (c) {
    const come = c.answers.filter((a) => a.what === "coming" && a.who !== me);
    if (c.who !== me || c.test) for (const [a, t, cls] of [["coming", "On my way", "yes"], ["hold", "Hold on", "hold"], ["no", "Can't come", "no"]]) { const b = button(t, k[a], (b) => hail({ do: "answer", id: c.id, answer: a }, b), `${cls}${my === a ? " on" : ""}`); b.setAttribute("aria-pressed", String(my === a)); out.push(b); }
    if (c.voice && c.who !== me) out.push(button("That's me", "", (b) => hail({ do: "me", id: c.id }, b)));
    if (c.who === me) come.filter((a) => free(a.who)).slice(0, 3).reverse().forEach((a, i) => out.push(talkTo(a.who, i ? "" : k.direct)));
    else if (my === "coming" && free(c.who)) out.push(talkTo(c.who, k.direct));
    if (m.commands && c.who !== me) for (const a of come.slice(0, 2)) if (free(a.who) && free(c.who)) out.push(button(`Connect ${c.name} and ${a.name}`, "", () => act("connect", { id: c.who, to: a.who })));
    if (c.who === me) out.push(button("I no longer need support", "", (b) => hail({ do: "over" }, b)));
  }
  return out;
}

// ---------------------------------------------------------------- quick calls, and who hears the voice
async function press(id, name, b) {
  b.disabled = true;
  try { const r = await api("press", { id }); say("msg", `Said: ${r.said ?? name}`, true); } catch (e) { say("msg", e.message); }
  b.disabled = false;
}
let quick = "";
function tiles() {
  const s = v.settings, shown = s.calls.filter((c) => !c.hidden), has = (g) => shown.some((c) => groupOf(c) === g);
  const sets = SETS.filter(([g]) => g !== "own" || has("own"));
  if (!sets.some((x) => x[0] === set)) set = "fight";
  const here = [...shown.filter((c) => groupOf(c) === set), ...(set === "own" ? [] : shown.filter((c) => groupOf(c) === "answers" && c.kind !== "omw"))];
  const key = JSON.stringify([set, sets.length, here.map((c) => [c.id, c.name, c.key])]);
  if (key === quick) return;
  quick = key;
  $("tk-sets").replaceChildren(...sets.map(([id, name]) => { const b = make("button", { type: "button", className: id === set ? "on" : "", ariaPressed: String(id === set), textContent: name }); b.onclick = () => { set = id; localStorage.setItem(SET, id); tiles(); }; return b; }));
  const own = here.filter((c) => groupOf(c) === set), missing = v.kinds.filter((k) => k.group === set && !s.calls.some((c) => c.kind === k.id));
  $("tk-tiles").replaceChildren(...here.map((c) => { const b = make("button", { type: "button", className: `tk-tile c-${colour(c)}` }, make("kbd", { textContent: c.key ? cap(c.key) : "No key", title: c.key ? pretty(c.key) : "Click works too" }), make("span", { textContent: c.name })); b.onclick = () => press(c.id, c.name, b); return b; }),
    ...(!own.length && missing.length ? [(() => { const b = make("button", { type: "button", className: "tk-b wide", textContent: `Add the ${sets.find((x) => x[0] === set)[1].toLowerCase()} calls` }); b.onclick = () => put((s) => { for (const k of missing) s.calls.push({ id: 0, kind: k.id, name: "", words: "ready" }); }); return b; })()] : []));
  setText($("tk-hint"), `Press the key in game or click here.${here.some((c) => c.key.startsWith("Numpad") || /\+Numpad/.test(c.key)) ? " Plain numbers are on the number pad." : ""}`);
}
let holding = false;
function side(m) {
  const s = v.settings, app = s.out === "app" || s.out === "both", dir = m.line?.on, n = m.pilots.filter((p) => p.app).length - 1, dc = m.pilots.filter((p) => !p.app).length;
  const chans = dir ? [["dir", `Only ${m.line.with}`, room.overheard ? "others hear scraps" : "direct call", true]]
    : app ? [["all", "Everybody", n > 0 ? `${n} ${n > 1 ? "others" : "other"}${dc && room?.discord?.tell ? `, ${dc} on Discord` : ""}` : dc && room?.discord?.tell ? `${dc} on Discord` : "nobody else yet", !v.only], ["cmd", `Only ${m.station}`, "and it answers", v.only]]
    : [["out", { me: "Only you", mic: "Discord, as you", squad: "Only Discord, by a bot" }[s.out], "", true]];
  const key = JSON.stringify(chans);
  if ($("tk-chans").dataset.is !== key) {
    $("tk-chans").dataset.is = key;
    $("tk-chans").replaceChildren(...chans.map(([id, name, note, yes]) => { const b = make("button", { type: "button", className: yes ? "on" : "", ariaPressed: String(yes) }, make("span", { textContent: name }), make("small", { textContent: note })); b.onclick = () => { if (id === "all" || id === "cmd") api("only", { on: id === "cmd" }).then(took).catch((e) => say("msg", e.message)); }; return b; }));
  }
  const to = dir ? m.line.with : !app ? { me: "yourself", mic: "Discord", squad: "the channel" }[s.out] : v.only ? m.station : "everybody", t = v.talking?.phase, b = $("tk-talk");
  const live = t === "open" ? `On the air to ${to}` : { opening: "Opening your microphone…", processing: "Sending…", error: v.talking?.why }[t];
  b.disabled = !v.desktop || (s.out === "mic" && !dir) || (dir && v.callMic === "open");
  b.dataset.phase = t ?? "";
  setText(b.firstElementChild, live ?? (s.out === "mic" && !dir ? "Your friends hear you live" : !v.desktop ? "Talking works in the VerseLink program" : dir && v.callMic === "open" ? `Just talk, ${to} hears you` : `Hold ${s.talkKey ? `${pretty(s.talkKey)} or this button` : "this button"} to talk to ${to}`));
  if (t !== "open") b.lastElementChild.style.width = "0";
  $("tk-words").placeholder = `Type it, and your character says it to ${s.out === "me" && !dir ? "you alone" : to}`;
  const how = $("tk-how"), want = [app || dir ? "" : v.settings.out === "me" ? "Nobody else hears your calls now." : "", !s.talkKey && v.desktop && s.out !== "mic" ? "To talk while you fly, give “Hold to talk” a key." : "", app && v.inApp.no && !v.only ? v.inApp.no : "", !v.voiceReady ? NO_VOICES : ""].filter(Boolean).join(" ");
  const busy = taken(), free = want.includes("Hold to talk") ? ["F8", "F10", "F3"].find((k) => !busy.has(k)) : null;
  if (how.dataset.is !== want) { how.dataset.is = want; how.replaceChildren(want, ...(want.includes(NO_VOICES) ? [" ", make("a", { href: "/copilot/", textContent: "Download the voices" }), "."] : []), ...(want && !app ? [" ", make("a", { href: "#setup", textContent: "Change who hears you" }), "."] : []), ...(free ? [" ", (() => { const b = make("button", { type: "button", className: "tk-b", textContent: `Talk with ${free}` }); b.onclick = () => put((s) => { s.talkKey ||= free; }); return b; })()] : [])); }
  how.hidden = !want;
}
const NO_VOICES = "Your calls and typed words need the neural voices: one button on the Copilot page.";
const HOW = { me: "only you", mic: "on Discord", squad: "on Discord", host: "on Discord", answer: "", relay: "passed on", voice: "on Discord", discord: "told Discord", app: "", "voice app": "", "voice me": "only you", "voice host": "on Discord", "voice only": "only to the station", call: "in the direct call", notice: "to the channel", far: "far away" };
let fed = "";
function feed(m) {
  const said = v.seen.map((e) => ({ at: e.atMs, text: e.how === "far" ? `Talks with ${e.text}. You catch a word here and there.` : e.text || "In their own voice", how: e.via ? "" : HOW[e.how] ?? "", via: !!e.via, who: e.via ? `${e.who || m.station}, for ${e.via}` : e.who || m.station, st: ["answer", "relay", "notice", "discord"].includes(e.how), far: e.how === "far" }));
  const mine = low(v.settings.callsign), have = new Set(said.map((e) => low(e.text)));
  // What Command let the player know in writing, if it wasn't spoken.
  for (const n of m.inSquad ? room.notes ?? [] : []) if (!have.has(low(n.text))) said.push({ at: n.atMs, who: `${n.order?.by || m.station}, to ${n.all ? "all" : "you"}`, text: n.text, how: "", st: true });
  const l = said.sort((a, b) => b.at - a.at).slice(0, 30), key = JSON.stringify(l);
  if (key === fed) return;
  fed = key;
  $("tk-feed").replaceChildren(...(l.length ? l.map((e) => make("li", { className: e.far ? "far" : e.st ? "st" : low(e.who) === mine ? "me" : "" }, make("b", { textContent: e.who }), make("small", {}, ...(e.via ? [discord(`, ${time(e.at)}`)] : [[e.how, time(e.at)].filter(Boolean).join(", ")])), make("span", { textContent: e.text }))) : [make("li", { className: "sq-soft", textContent: "Nothing yet. What you and your squad say shows up here." })]));
}

let shown = "";
export function draw() {
  if (!v) return;
  const m = model();
  setText($("sq-name"), m.inSquad ? `${room.squad || "Squad"}, ${m.pilots.length} ${m.pilots.length > 1 ? "pilots" : "pilot"}` : "No squad session");
  if (!on) return;
  tiles();
  const [k, head, sub] = words(m);
  $("tk-head").className = k ? `h-${k}` : "";
  setText($("tk-head"), head); setText($("tk-sub"), sub);
  const several = m.open.length > 1 && !m.line;
  $("tk-calls").hidden = !several;
  if (several) $("tk-calls").replaceChildren(...m.open.map((c) => { const b = make("button", { type: "button", className: c === m.c ? "on" : "", ariaPressed: String(c === m.c), textContent: c.who === m.me ? "Your call" : `${c.name} needs support` }); b.onclick = () => { picked = c.id; draw(); }; return b; }));
  // Only anew when something changed, so that a click never hits a button that is being replaced.
  const now = JSON.stringify([m.c && [m.c.id, m.c.who, m.c.answers, m.c.test, m.c.voice], m.line, m.pairs, m.commands, m.me, v.callMic, v.settings.hails, v.hails.askSpot, m.pilots.map((p) => p.name)]);
  if (now !== shown) { shown = now; $("tk-acts").replaceChildren(...actions(m)); }
  $("tk-ask").hidden = !!m.line && !m.line.on;
  const b = $("tk-sup"), sup = v.settings.calls.find((c) => c.kind === "support" && c.key)?.key ?? "";
  if (b.dataset.key !== sup) { b.dataset.key = sup; b.replaceChildren(make("span", { textContent: "I need support" }), ...(sup ? [make("kbd", { textContent: cap(sup), title: pretty(sup) })] : [])); }
  b.classList.toggle("hot", !m.c);
  b.hidden = !!m.mine || !!m.line;
  side(m);
  feed(m);
  table(m);
}
// Typed words: the player's character says them. With the other button they are a call for support too.
let saying = false;
$("tk-ask").onsubmit = async (e) => {
  e.preventDefault();
  const i = $("tk-words"), words = i.value.trim(), support = e.submitter === $("tk-sup");
  if (saying || !words && !support) return i.focus();
  saying = true;
  for (const b of [$("tk-say"), $("tk-sup")]) b.disabled = true;
  say("msg", words ? "Your character gets ready to say it…" : "", true);
  try {
    const r = await api("say", { words, do: support ? "support" : "" });
    say("msg", r.said ? `Said: ${r.said}` : "Your call for support is out, in writing.", true);
    if (i.value.trim() === words) i.value = "";
  } catch (x) { say("msg", x.message); }
  for (const b of [$("tk-say"), $("tk-sup")]) b.disabled = false;
  saying = false;
  i.focus();
  load();
};

// The talk button: held down like the key. Its microphone is the program's, not the browser's.
const talk = (yes) => { if (yes === holding) return; holding = yes; api("mouth", { on: yes }).then((x) => { if (x?.settings) took(x); }).catch((e) => say("msg", e.message)); };
$("tk-talk").onpointerdown = (e) => { if (e.button === 0) { e.target.setPointerCapture?.(e.pointerId); talk(true); } };
for (const k of ["pointerup", "pointercancel", "lostpointercapture", "blur"]) $("tk-talk").addEventListener(k, () => talk(false));
$("tk-talk").onkeydown = (e) => { if ((e.key === " " || e.key === "Enter") && !e.repeat) { e.preventDefault(); talk(true); } };
$("tk-talk").onkeyup = (e) => { if (e.key === " " || e.key === "Enter") talk(false); };
addEventListener("blur", () => talk(false));

es.addEventListener("command", (e) => { room = JSON.parse(e.data); draw(); });
es.addEventListener("hail", () => load());
for (const [kind, f] of [["radio_speaker", speech.line], ["radio_live", speech.live], ["radio_talk", (m) => {
  if (!v) return;
  const x = model();
  speech.mine(m, x.name(x.me));
  if (m.phase === "level") { $("tk-talk").lastElementChild.style.width = `${m.level * 100}%`; } else setTimeout(() => side(model()), 0);
}]]) es.addEventListener(kind, (e) => f(JSON.parse(e.data)));
speech.onChange(() => { if (v && on) table(model()); });
// The table follows the window and everything around it.
let soon = 0;
const refit = () => { cancelAnimationFrame(soon); soon = requestAnimationFrame(() => { if (v && on) table(model()); }); };
new ResizeObserver(refit).observe($("tk-ring"));
new ResizeObserver(refit).observe($("tk-scene").parentElement);
document.fonts?.ready.then(refit);

export function showTalk(yes) { on = yes; if (yes) { load(); draw(); } else { speech.place($("tk-scene"), null); sleep($("tk-scene")); } }
onRender(draw);
load(); // the name of the squad stands on every tab
setInterval(() => { if (!document.hidden) load(); }, 10_000);
