// The command screen: everybody in the squad, what they answered to a call for support, who said what
// to whom, and where those are who chose to share it. Three looks: two show where, the third, Roleplay, leaves every location out. What it shows comes
// from what players typed, picked or said, never from the game.
import { pretty } from "/keys.js";
import { ask } from "/dialog.js";
import { discord } from "/discord.js";
import { sample, sampleLoad, sampleLoads } from "./sample.js";
import { deck, bridge, radar, show } from "./map.js";
import { voices } from "./voices.js";
import * as speech from "./speech.js";
import { sleep } from "./alive.js";
import { openMoves } from "./moves.js";

const $ = (id) => document.getElementById(id);
const LOOK = "scdash.command.look.v1", WHERE = "scdash.command.where.v1";
const SAY = { coming: "On the way", hold: "Hold on", no: "Can't come" };
let v = null, call = 0, sys = "", heardOf = null, demo = false, load = null, loadBefore = null;

const h = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, x] of Object.entries(attrs)) k.startsWith("on") ? e.addEventListener(k.slice(2), x) : x === true ? e.setAttribute(k, "") : x !== false && x != null && e.setAttribute(k, x);
  e.append(...kids.flat().filter((k) => k != null && k !== false));
  return e;
};
async function api(path = "", body) {
  const r = await fetch(`/api/command${path}`, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const d = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(d.error || `Error ${r.status}`);
  return d;
}
let quiet = 0;
function note(t, bad = false) {
  $("note").textContent = t;
  $("note").classList.toggle("bad", bad);
  clearTimeout(quiet);
  if (t) quiet = setTimeout(() => note(""), 9000);
}
/** Does it, or says why not. */
async function act(what, body) {
  if (demo) return note("This is only an example, so nothing is sent.");
  try { v = await api(`/${what}`, body); note(v.said ?? ""); render(); return true; } catch (e) { note(e.message, true); return false; }
}
async function radio(body) {
  if (demo) return note("This is only an example, so nothing is sent.");
  const r = await fetch("/api/radio/hail", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  if (!r.ok) note((await r.json().catch(() => ({}))).error ?? "That didn't work.", true);
}

export function far(m) {
  if (m < 1000) return `${Math.round(m)} m`;
  if (m < 1e5) return `${(m / 1000).toFixed(1)} km`;
  if (m < 1e9) return `${Math.round(m / 1000).toLocaleString("en-US")} km`;
  return `${(m / 1e9).toFixed(1)} million km`;
}
const ago = (t) => { const s = Math.max(0, Math.round((Date.now() - t) / 1000)); return s < 60 ? `${s} s ago` : `${Math.floor(s / 60)} min ago`; };
const time = (t) => new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false });
const pilot = (id) => v.pilots.find((p) => p.id === id);
const open = () => v.calls.filter((c) => !c.done);
const list = (l) => l.length < 2 ? l.join("") : `${l.slice(0, -1).join(", ")} and ${l.at(-1)}`;

/** The look without locations: no distances, no places, no waypoints. */
const talk = () => $("cmd").dataset.look === "voices";
/** The star system of a call: the one its pilot shares, or that they or Command named. "" for not known. */
const inSystem = (c) => (c && (pilot(c.who)?.share?.system || c.system)) || "";
/** The star system on the map: the one picked, or the chosen call's. */
const shownSystem = (c) => sys || inSystem(c) || pilot(v.me)?.share?.system || v.sharing?.system || v.pilots.find((p) => p.share?.system)?.share.system || "Stanton";
/** The commander looks at another star system than the chosen call's. */
const elsewhere = (c) => !talk() && !!sys && !!inSystem(c) && inSystem(c) !== sys;
/** A call that just came in, and is in a star system that isn't on the map. */
function newCalls() {
  const l = open(), fresh = heardOf ? l.filter((x) => !heardOf.has(x.id) && x.who !== v.me) : [];
  heardOf = new Set(v.calls.map((x) => x.id));
  if (talk()) return;
  const x = fresh.at(-1), s = inSystem(x);
  if (x && s && s !== shownSystem(chosen())) note(`${x.name} needs support in ${s}. Press ${s} on the map to go there.`);
}
/** One button for each star system, with how many share a place there. Amber: somebody there needs support. */
function renderSystems(c) {
  $("moves").hidden = !talk();
  const box = $("systems"), now = shownSystem(c), all = [...new Set([...v.systems, ...v.pilots.map((p) => p.share?.system), ...open().map(inSystem)])].filter(Boolean);
  box.hidden = talk();
  if (box.hidden) return;
  box.replaceChildren(...all.map((s) => {
    const calls = open().filter((x) => inSystem(x) === s), n = v.pilots.filter((p) => p.share?.system === s).length;
    return h("button", { type: "button", class: calls.length ? "ask" : "", "aria-pressed": String(s === now), title: `${n} ${n === 1 ? "pilot shares" : "pilots share"} a position in ${s}`, onclick: () => { sys = s; if (calls.length && inSystem(c) !== s) call = calls[0].id; render(); } },
      s, calls.length ? h("b", {}, `${calls.length === 1 ? calls[0].name : `${calls.length} calls`}`) : n ? h("small", {}, String(n)) : null);
  }));
}

/** The last thing each pilot said to this call, and the station, as far as this PC knows it. */
function lastSaid(c) {
  const o = { at: {} }, l = (v.log ?? []).filter((s) => !c || s.call === c.id || !s.call);
  for (const s of l) { const p = s.by === "pilot" ? v.pilots.find((x) => x.name === s.from) : null; if (p && c) { o[p.id] = s.text; o.at[p.id] = s.atMs; } else if (s.by !== "pilot") o.command = s.text; }
  if (!v.commands) o.command = v.notes.at(-1)?.text;
  return o;
}

/** The pictures that pilots picked for themselves: name -> picture. Only what the player lets this PC show. */
const faces = new Map(), low = (t) => (t ?? "").trim().toLowerCase();
const face = (p) => demo ? "" : faces.get(p.id === v.me ? "" : low(p.name)) ?? "";
async function pictures() {
  if (demo || document.hidden) return;
  try {
    const d = await (await fetch("/api/radio")).json(), was = JSON.stringify([...faces]);
    faces.clear();
    if (d.settings.look.image) faces.set("", d.settings.look.image);
    if (d.settings.matesPics) for (const m of d.mates) if (m.image && !m.blocked) faces.set(low(m.handle), m.image);
    if (v && was !== JSON.stringify([...faces])) fit();
  } catch { /* restarting */ }
}

/** What this pilot is to the chosen call. */
function state(p, c) {
  const own = open().find((x) => x.who === p.id);
  if (c && c.who === p.id) return ["ask", "Needs support"];
  const a = c?.answers.find((x) => x.who === p.id);
  if (a) return [a.what, SAY[a.what] ?? a.what];
  if (own) return ["own", "Own call"];
  if (p.away) return ["none", "Away"];
  return ["none", c && !c.done ? "No answer yet" : "Ready"];
}
function distance(p, c) {
  const d = p.far?.[c ? c.id : "me"];
  // Who shares none is on no picture, only in the list.
  if (!p.share?.pos) return { t: "no position" };
  if (d?.system) return { t: `in ${p.share.system}, other system` };
  if (d?.m != null) return { t: (d.about ? "about " : "") + far(d.m), m: d.m };
  return { t: p.share.on || (Math.hypot(p.share.pos.x, p.share.pos.y, p.share.pos.z) < 2e7 ? "planet unknown" : p.share.system) };
}
const APP = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M2.500 4h19v13h-19zM8 21h8M12 17v4"/></svg>', EAR = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 15v-3a8 8 0 0 1 16 0v3M2.500 14h5v7h-5zM16.500 14h5v7h-5z"/></svg>';
const onDiscord = (p) => !p.app && p.voice;
function icons(p) {
  if (onDiscord(p)) return discord();
  const e = h("span", { class: "ic" });
  e.innerHTML = `<i class="${p.app ? "" : "off"}" title="${p.app ? "In VerseLink" : "Without VerseLink"}">${APP}</i><i class="${p.voice ? "" : "off"}" title="${p.voice ? "In the voice channel" : p.voice === false ? "Not in the voice channel" : "Unknown, because the station doesn't listen"}">${EAR}</i>`;
  return e;
}
// ---------------------------------------------------------------- the parts

const heardBy = (s) => {
  if (s.by === "pilot") return null;
  const t = [], one = s.to.length === 1;
  if (s.voice === "said") t.push("said aloud");
  if (s.voice === "waiting") t.push("waiting to speak");
  if (s.got.length) t.push(one ? "on their screen" : `on ${s.got.length} ${s.got.length === 1 ? "screen" : "screens"}`);
  const bad = [];
  if (s.voice === "failed") bad.push("couldn't be said aloud");
  if (s.not.length) bad.push(one ? "not on their screen yet" : `not yet: ${list(s.not)}`);
  return h("small", {}, t.length ? h("span", { class: "ok" }, `✓ ${t.join(", ")}`) : null, bad.length ? h("span", { class: "bad" }, `${t.length ? " · " : ""}${bad.join(", ")}`) : null);
};
function renderLog(c) {
  const box = $("log");
  if (v.commands) {
    $("log-title").textContent = "Who was told what";
    const l = (v.log ?? []).filter((s) => !c || s.call === c.id || s.call === 0).reverse();
    box.replaceChildren(...l.map((s) => h("div", { class: `step ${s.by}` },
      h("div", {}, h("b", {}, s.by === "pilot" ? s.from : `${v.station} to ${s.to.length ? list(s.to) : "all"}`, s.by === "pilot" && v.pilots.some((p) => p.name === s.from && onDiscord(p)) ? h("span", {}, " ", discord()) : ""), h("time", {}, time(s.atMs))), h("p", {}, s.text, " ", heardBy(s)))));
    if (!l.length) box.append(h("p", { class: "nothing" }, "Quiet so far. Calls for support, the answers and what the station passes on appear here."));
  } else {
    $("log-title").textContent = `From ${v.station}`;
    box.replaceChildren(...[...v.notes].reverse().map((n) => h("div", { class: "step command" }, h("div", {}, h("b", {}, n.all ? "To all" : "To you"), h("time", {}, time(n.atMs))), h("p", {}, n.text))));
    if (!v.notes.length) box.append(h("p", { class: "nothing" }, "Nothing for you. The host and the station controller see who said what to whom."));
  }
}

function ranked(c) {
  return v.pilots.filter((p) => p.id !== (c ? c.who : v.me)).map((p) => ({ p, d: distance(p, c), s: state(p, c) })).sort((a, b) => (a.d.m ?? 1e99) - (b.d.m ?? 1e99) || a.p.name.localeCompare(b.p.name));
}
const nearest = (c, rows) => rows.find((r) => r.d.m != null && !["no", "own"].includes(r.s[0]) && !r.p.away);
const askToGo = (c, p) => act("say", { call: c.id, to: p.id, text: `You're nearest to ${c.name}. Can you go?` });
/** Ready lines for the station, instead of who is nearest. */
function renderLines(c, rows) {
  const l = [], on = c && !c.done, coming = rows.filter((r) => r.s[0] === "coming").length;
  if (on) {
    for (const r of rows.filter((r) => r.s[0] === "none" && !r.p.away && r.p.id !== v.me).slice(0, 2)) l.push([r.p.id, `${r.p.name}, can you support ${c.name}?`]);
    if (c.who !== v.me && pilot(c.who)) l.push([c.who, coming ? `${c.name}, ${coming === 1 ? "one is" : `${coming} are`} on the way.` : `${c.name}, stand by. I'm looking for somebody.`]);
  }
  l.push(["", "All pilots, report your status."], ["", on ? "Stand down, thank you." : "Radio check. Do you hear me?"]);
  if (!on) l.push(["", "Stand by for orders."], ["", "Good flying, everybody."]);
  $("near-title").textContent = "Say on the channel";
  $("near").replaceChildren(...l.map(([to, text]) => h("div", { class: "k-r" }, h("span", { class: "k-line" }, `“${text}”`), h("button", { type: "button", class: "k-do", "aria-label": `Say: ${text}`, onclick: () => act("say", { call: c?.id ?? 0, to, text }) }, "Say"))));
}
function renderNear(c, rows) {
  // Only the station speaks for Command, so the others have no ready lines.
  $("near-box").hidden = $("near-tab").hidden = talk() && !v.commands;
  $("near-tab").textContent = talk() ? "Say" : "Nearest";
  if ($("near-box").hidden && $("cmd").dataset.tab === "near") tab("call");
  if (talk()) return renderLines(c, rows);
  if (elsewhere(c)) {
    const l = v.pilots.filter((p) => p.share?.system === sys);
    $("near-title").textContent = `Pilots in ${sys}`;
    $("near").replaceChildren(...l.map((p) => h("div", { class: `k-r s-${state(p, c)[0]}` }, h("button", { type: "button", class: "k-who", onclick: () => showPilot(p.id) }, h("b", {}, p.name), h("em", {}, p.share.on || (p.share.pos ? "in space" : "place not typed yet"))),
      p.id !== v.me && p.share.pos ? h("button", { type: "button", class: "k-do", disabled: v.waypoint === p.id, onclick: () => act("go", { id: p.id }) }, v.waypoint === p.id ? "Waypoint set" : "Waypoint") : null)),
      l.length ? "" : h("p", { class: "nothing" }, `Nobody shares a position in ${sys}.`), h("button", { type: "button", class: "k-do wide", onclick: () => { sys = ""; render(); } }, `Back to ${c.name} in ${inSystem(c)}`));
    return;
  }
  const who = c ? c.name : "you", from = pilot(c ? c.who : v.me), near = $("near"), open = c && !c.done, far = rows.filter((r) => r.d.m != null), same = c && inSystem(c), more = same ? rows.filter((r) => r.d.m == null && r.p.share?.system).sort((a, b) => (b.p.share.system === same) - (a.p.share.system === same)) : [];
  $("near-title").textContent = `Nearest to ${who}`;
  near.replaceChildren(...far.map((r) => {
    const p = r.p, set = v.waypoint === p.id, ask = open && v.commands && p.id !== v.me && !p.away && !["coming", "own"].includes(r.s[0]);
    return h("div", { class: `k-r s-${r.s[0]}` }, h("button", { type: "button", class: "k-who", onclick: () => showPilot(p.id) }, h("b", {}, p.name), h("em", {}, r.d.t)),
      ask ? h("button", { type: "button", class: "k-do", onclick: () => askToGo(c, p) }, "Ask to go") : p.id !== v.me ? h("button", { type: "button", class: "k-do", disabled: set, onclick: () => act("go", { id: p.id }) }, set ? "Waypoint set" : "Waypoint") : null);
  }));
  // Who is there too but without numbers to compare, then those in other star systems.
  near.append(...more.map((r) => h("div", { class: `k-r s-${r.s[0]}` }, h("button", { type: "button", class: "k-who", onclick: () => showPilot(r.p.id) }, h("b", {}, r.p.name), h("em", {}, r.p.share.system === same ? `${r.p.share.on || "somewhere"} in ${same}` : `in ${r.p.share.system}, needs a jump`)))));
  let say = "";
  if (c && !from?.share?.pos) say = `${who} shares no position with the squad.${c.spot ? " Only those who come have it." : ""}`;
  else if (!c && !from?.share?.pos) say = v.sharing ? "Type /showlocation in the game chat to see who is nearest to you." : "Share your position to see who is nearest to you.";
  else if (!far.length && !more.length) say = "Nobody else shares a position now.";
  if (say) near.append(h("p", { class: "nothing" }, say));
  if (c && from?.share?.pos && from.id !== v.me) near.append(h("button", { type: "button", class: "k-do wide", disabled: v.waypoint === from.id, onclick: () => act("go", { id: from.id }) }, v.waypoint === from.id ? `${c.name} is your waypoint` : `Set ${c.name} as my waypoint`));
}
const initials = (n) => { const w = n.trim().split(/\s+/); return (w.length > 1 ? [...w[0]][0] + [...w[1]][0] : [...n].slice(0, 2).join("")).toUpperCase(); };
const ORDER = { ask: 0, coming: 1, hold: 2, none: 3, own: 3, no: 4 };
function renderCall(c, rows) {
  const box = $("call-box"), was = box.querySelector(".k-rows")?.scrollTop ?? 0, from = c && pilot(c.who);
  const l = [...(c ? [] : [{ p: pilot(v.me), s: state(pilot(v.me), null), d: distance(pilot(v.me), null) }].filter((r) => r.p)), ...rows].sort((a, b) => ORDER[a.s[0]] - ORDER[b.s[0]] || (a.p.away - b.p.away));
  const told = c && (v.commands ? v.log?.findLast((s) => s.by !== "pilot" && s.call === c.id && (!s.to.length || s.to.includes(c.name))) : null), got = told && (told.got.includes(c.name) || told.voice === "said");
  const when = talk() ? lastSaid(c).at : {};
  box.classList.toggle("calm", !c || !!c.done);
  box.replaceChildren(
    c ? h("button", { type: "button", class: "k-head s-ask", onclick: () => showPilot(c.who) }, h("span", { class: "k-av" }, initials(c.name)), h("span", { class: "k-m" }, h("strong", {}, c.name), h("small", {}, `${c.done ? "no longer needs support" : "needs support"}${!talk() && (from?.share?.on || c.on) ? ` near ${from?.share?.on || c.on}` : ""}${!talk() && inSystem(c) ? ` in ${inSystem(c)}` : ""}`, c.words ? h("q", {}, c.words) : "")), c.done ? null : h("time", { id: "since" }, since(c)))
      : h("div", { class: "k-head" }, h("span", { class: "k-m" }, h("strong", {}, "All quiet"), h("small", {}, "No open calls for support"))),
    ...links(),
    c && !c.done && !talk() && !inSystem(c) && (v.commands || c.who === v.me) ? h("div", { class: "k-where" }, h("span", {}, c.who === v.me ? "Which star system are you in?" : `Which star system is ${c.name} in?`), ...v.systems.map((s) => h("button", { type: "button", class: "k-do", onclick: () => act("where", { call: c.id, system: s }) }, s))) : "",
    c ? h("div", { class: "k-sum", "aria-hidden": "true" }, ...l.map((r) => h("i", { class: `s-${r.s[0]}` }))) : "",
    h("div", { class: "k-rows" }, ...l.map((r) => h("button", { type: "button", class: `k-r s-${r.s[0]}`, onclick: () => showPilot(r.p.id) }, h("span", { class: "k-av" }, initials(r.p.name)), h("span", { class: "k-m" }, h("b", {}, r.p.name, r.p.id === v.me ? h("small", {}, " you") : r.p.control ? h("small", {}, " station") : ""), h("em", {}, r.s[1])), icons(r.p), h("span", { class: "k-d" }, !talk() ? r.d.t : when[r.p.id] ? time(when[r.p.id]).slice(0, 5) : "")))),
    told ? h("p", { class: `k-told${got ? " ok" : ""}` }, `${got ? "✓ " : ""}${c.name} ${got ? "was told" : "is being told"}: ${told.text}`) : "");
  box.querySelector(".k-rows").scrollTop = was;
}
/** Private calls: the player's own, and for Command all of them. */
function links() {
  const l = v.line, end = (n, t) => h("button", { type: "button", class: "k-do", onclick: () => act("line", { call: n, yes: false }) }, t), out = [];
  if (l && !l.yes) out.push(h("div", { class: "k-link ask" }, h("span", {}, l.asks ? `${l.with} wants to talk with you directly.` : `Command wants to connect you with ${l.with}.`, v.openMic ? " Accepting opens your microphone for the two of you." : ""), h("button", { type: "button", class: "k-do", onclick: () => act("line", { call: l.n, yes: true }) }, "Accept"), end(l.n, "Not now")));
  else if (l) out.push(h("div", { class: `k-link${l.on ? " on" : ""}` }, h("span", {}, l.on ? `Direct call with ${l.with}. ${v.callMic === "open" ? "Your microphone is open, just talk." : v.talkKey ? `Hold ${pretty(v.talkKey)} to talk.` : "Your microphone is muted. Open it on the Squad page."}${v.overheard ? " The others hear scraps of it." : ""}` : `Waiting for ${l.with} to accept.`), end(l.n, l.on ? "Hang up" : "Cancel")));
  for (const x of v.lines ?? []) if (x.n !== l?.n) out.push(h("div", { class: `k-link${x.on ? " on" : ""}` }, h("span", {}, x.on ? `${list(x.names)} talk directly.` : `Asking ${list(x.names)} to talk.`), end(x.n, "End")));
  return out;
}
const since = (c) => { const s = Math.max(0, Math.floor((Date.now() - c.atMs) / 1000)); return s < 3600 ? `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}` : `${Math.floor(s / 3600)} h`; };
setInterval(() => { const e = $("since"), c = e && !document.hidden && chosen(); if (c) e.textContent = since(c); }, 1000);
const km = (m) => (m / 1000).toLocaleString("en-US", { maximumFractionDigits: 1 });

function renderSay(c, rows) {
  const mine = open().find((x) => x.who === v.me), my = c?.answers.find((a) => a.who === v.me)?.what, b = [];
  const btn = (t, f, cls = "", on) => b.push(h("button", { type: "button", class: cls, onclick: f, "aria-pressed": on === undefined ? null : String(on) }, t));
  const best = c && !c.done && v.commands && !talk() ? nearest(c, rows) : null;
  if (best && best.s[0] !== "coming" && best.p.id !== v.me) btn(`Ask ${best.p.name} to go`, () => askToGo(c, best.p), "hot");
  if (c && !c.done && c.who !== v.me) for (const [k, t] of [["coming", "I'm on my way"], ["hold", "Hold on"], ["no", "I can't come"]]) btn(t, () => radio({ do: "answer", id: c.id, answer: k }), my === k ? "on" : "", my === k);
  if (mine) btn("I no longer need support", () => radio({ do: "over" }), "warn");
  else btn("I need support", () => radio({ do: "ask" }), "warn");
  if (c && !c.done && v.commands) {
    btn("Ask again", () => act("again", { call: c.id }));
    if (c.who !== v.me) btn("Close call", async () => { if (await ask(`End ${c.name}'s call for support? Everybody hears that they no longer need it.`, { ok: "Close call", danger: true })) act("close", { call: c.id }); });
  }
  if (v.talkKey && v.callMic !== "open") b.push(h("span", { class: "hint" }, `Hold ${v.talkKey} to talk`));
  $("acts").replaceChildren(...b);
  $("say").hidden = !v.commands;
  const to = $("say-to"), was = to.value;
  to.replaceChildren(h("option", { value: "" }, "To all"), ...v.pilots.filter((p) => p.id !== v.me).map((p) => h("option", { value: p.id }, `To ${p.name}`)));
  to.value = v.pilots.some((p) => p.id === was) ? was : "";
}

const share = (n) => n == null ? "…" : n === 0 ? "0 %" : n < .05 ? "<0.1 %" : `${n < 10 ? n.toFixed(1) : Math.round(n)} %`;
const gb = (m) => m >= 1000 ? `${(m / 1024).toFixed(1)} GB` : `${Math.round(m)} MB`;
const amount = (b) => b < 1e3 ? `${Math.round(b)} B` : b < 1e6 ? `${(b / 1e3).toFixed(1)} KB` : `${(b / 1e6).toFixed(1)} MB`;
const lasting = (s) => s < 90 ? `${s} s` : s < 5400 ? `${Math.round(s / 60)} min` : `${(s / 3600).toFixed(1)} h`;
/** What hosting works in percent of the processor, all its jobs together. */
const hostCpu = (l) => l.hosting?.parts.some((p) => p.cpu == null) ? null : l.hosting?.parts.reduce((a, p) => a + p.cpu, 0) ?? null;
/** The last minutes of VerseLink and of hosting alone, as one small picture. */
function curve() {
  const l = loads.filter((x) => x.cpu), W = 600, H = 70, top = Math.max(1, ...l.map((x) => x.cpu.own)) * 1.1;
  if (l.length < 3) return h("p", { class: "nothing" }, "The curve starts after some seconds.");
  const line = (f) => l.map((x, i) => `${i ? "L" : "M"}${(i / (l.length - 1) * W).toFixed(1)} ${(H - Math.max(0, f(x) ?? 0) / top * (H - 3) - 1).toFixed(1)}`).join("");
  const e = h("figure", { class: "lo-curve" });
  e.innerHTML = `<svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" role="img" aria-label="Processor use over time"><path class="all" d="${line((x) => x.cpu.own)}"/><path class="host" d="${line(hostCpu)}"/></svg><figcaption><span class="host">Hosting</span><span class="all">All of VerseLink</span><small>Processor, last ${lasting(Math.round((l.at(-1).at - l[0].at) / 1000))}, top of the picture ${top.toFixed(1)} %</small></figcaption>`;
  return e;
}
const PARTS = {
  squad: ["Squad line", (p) => `${v.pilots.filter((x) => x.app && !x.host).length} connected, ${p.times} requests answered`],
  bot: ["Discord bot", (p) => p.avg ? "Sends and receives the voice channel" : "Off"],
  listen: ["Understanding speech", (p) => p.times ? `${p.times} ${p.times === 1 ? "message" : "messages"}, ${p.each.toFixed(1)} s of processor time each` : "Nothing to understand yet"],
  speak: ["Station's voice", (p) => p.times ? `${p.times} ${p.times === 1 ? "line" : "lines"}, ${p.each.toFixed(1)} s of processor time each` : "Nothing said yet"],
};
const PROGRAMS = { main: ["VerseLink itself", "Game data, squad, voice and speech"], window: ["Window and overlays", "Draws the pages. Performance Mode makes this smaller"], ai: ["Local AI engine", "For your copilot and the station's wording. Hosting works without it, and you can turn it off on the Copilot page"], other: ["Helpers", "Small programs that VerseLink started"] };
function renderLoad() {
  $("load-chip").hidden = v?.role !== "host";
  if (!load || v?.role !== "host") { $("load-chip").textContent = "This PC"; return; }
  const all = load.vram ? Math.max(load.vram.own + load.vram.rest, 1) : 1, o = load.hosting, host = hostCpu(load), th = (...t) => h("div", { class: "lo-r lo-th" }, ...t.map((x) => h("span", {}, x)));
  $("load-chip").replaceChildren("Hosting ", h("b", {}, share(host)), " VerseLink ", h("b", {}, load.cpu ? share(load.cpu.own) : "…"), h("b", {}, gb(load.ram.own)));
  if (!$("load-d").open) return;
  const was = $("load").scrollTop, row = (n, small, ...c) => h("div", { class: "lo-r" }, h("span", {}, h("b", {}, n), h("small", {}, small)), ...c.map((x) => h("span", { class: "n" }, x)));
  const peak = Math.max(0, ...loads.map(hostCpu)), avg = o?.parts.reduce((a, p) => a + p.avg, 0) ?? 0, held = o?.parts.reduce((a, p) => a + p.ram, 0) ?? 0;
  const out = [];
  if (o) out.push(
    h("div", { class: "lo-big" }, ...[["Processor now", share(host)], ["Average", share(avg)], ["Highest seen", share(peak)], ["Memory", held ? gb(held) : "very little"], ["Internet", o.perSecond == null ? "…" : `${amount(o.perSecond)}/s`]].map(([t, n]) => h("div", {}, h("small", {}, t), h("b", {}, n)))),
    curve(),
    th("What hosting does", "Now", "Average", "Memory"),
    ...o.parts.map((p) => row(PARTS[p.id][0], PARTS[p.id][1](p), share(p.cpu), share(p.avg), p.ram ? gb(p.ram) : "")),
    h("p", { class: "nothing" }, `Hosting for ${lasting(o.seconds)}. Percent of your whole processor with its ${o.cores} threads. The speech and voice models stay in memory for your copilot too, so that part may be there without hosting. Hosting uses no graphics card.`));
  const r = load.relay;
  if (r) {
    const min = loadBefore?.relay ? Math.max(0, r.messages - loadBefore.relay.messages) : null;
    out.push(h("p", { class: "nothing" }, r.connected ? `Relay: connected, ${amount(r.bytes)} so far${min == null ? "" : `, ${min} messages in the last minute. An hour like this takes ${(min * 60 / 20 / 1000).toFixed(min ? 2 : 0)} % of what Cloudflare gives free each day`}.` : "Relay: not connected."));
  }
  if (load.programs?.length) out.push(h("h3", {}, "All of VerseLink, by program"), th("Program", "Processor", "Memory", "Graphics card"),
    ...load.programs.map((p) => row(...PROGRAMS[p.id], share(p.cpu), gb(p.ram), p.gpu == null ? "not known" : `${share(p.gpu)}, ${gb(p.vram)}`)));
  const pct = (p) => p && [p.rest, p.own, `${share(p.own)} of ${Math.round(p.own + p.rest)} % in use`], mb = (p, all) => p && [p.rest / all * 100, p.own / all * 100, `${gb(p.own)} of ${gb(p.own + p.rest)} in use`];
  out.push(h("h3", {}, "Next to the game and everything else"), ...[["Processor", pct(load.cpu)], ["Memory", load.ramTotal ? mb(load.ram, load.ramTotal) : null], ["Graphics card", pct(load.gpu)], ["Graphics memory", load.vram ? mb(load.vram, all) : null]].map(([n, r]) => {
    const [rest, own, t] = r ?? [0, 0, load.cpu ? "not known" : "measuring"];
    return h("div", { class: "lo" }, h("span", {}, n), h("span", { class: "lo-bar" }, h("i", { style: `width:${Math.min(100, rest)}%` }), h("i", { class: "own", style: `width:${r ? Math.max(own, .6) : 0}%` })), h("b", {}, t));
  }), h("p", { class: "nothing" }, h("span", { class: "own" }, "Amber is VerseLink"), ", blue is everything else, mostly the game."));
  $("load").replaceChildren(...out);
  $("load").scrollTop = was;
}

function renderShare() {
  const b = $("share"), s = v.sharing;
  // Without locations there is nothing to share, but whoever still shares must see it and can stop it.
  b.hidden = v.role === "none" || !v.ready || (talk() && !s);
  b.disabled = v.positionsOff && !s;
  b.classList.toggle("on", !!s);
  b.title = v.positionsOff && !s ? "Sharing positions is switched off in the Dashboard's settings, under Privacy." : s ? "Your squad gets the positions you type with /showlocation. Press to stop." : "Your squad doesn't get your position. Press to read what sharing does.";
  b.textContent = s ? `Sharing on (${s.on || s.system})` : "Sharing off";
}

const chosen = () => v?.calls.find((x) => x.id === call) ?? open()[0] ?? v?.calls.at(-1) ?? null;
function render() {
  if (!v) return;
  const on = v.role !== "none" && v.ready;
  $("stage").hidden = !on;
  $("empty").hidden = on;
  document.body.classList.toggle("in-room", on);
  $("title").textContent = demo ? "Example squad" : v.squad || "Squad command";
  renderShare();
  if (!on) {
    $("calls").replaceChildren();
    $("empty").replaceChildren(...(v.role === "none"
      ? [h("h2", {}, "No squad session yet"), h("p", {}, "Host or join one on the Squad page. This screen then shows everybody, who asked for support, who comes and who is nearest."), h("div", { class: "row" }, h("a", { class: "btn primary", href: "/org/" }, "Open the Squad page"), h("button", { class: "btn", type: "button", onclick: example }, "See an example"))]
      : [h("h2", {}, "The host's VerseLink is too old"), h("p", {}, "They need 0.4.212 or newer for this screen. Calls for support still work, on the Squad page."), h("div", { class: "row" }, h("button", { class: "btn", type: "button", onclick: example }, "See an example"))]));
    return;
  }
  if (sys && !v.pilots.some((p) => p.share?.system === sys) && !v.systems.includes(sys)) sys = "";
  const calls = v.calls, c = chosen();
  $("calls").replaceChildren(...calls.map((x) => { const n = x.answers.filter((a) => a.what === "coming").length; return h("button", { type: "button", "aria-pressed": String(x === c), class: x.done ? "over" : "", onclick: () => { call = x.id; sys = ""; render(); } }, h("b", {}, x.name), !talk() && inSystem(x) ? ` ${inSystem(x)},` : "", ` ${x.done ? "over" : n ? `${n} on the way` : "asking"}`); }),
    ...(demo ? [h("button", { type: "button", class: "leave-demo", onclick: () => { demo = false; speech.example(false); load = null; loads.length = 0; sys = ""; heardOf = null; start(); } }, "Leave the example")] : []));
  // One call needs no buttons to choose from.
  $("calls").classList.toggle("one", calls.length < 2);
  const rows = ranked(c);
  renderSystems(c);
  renderCall(c, rows);
  renderLog(c);
  renderNear(c, rows);
  renderSay(c, rows);
  renderLoad();
  fit();
}

// ---------------------------------------------------------------- the size

let last = "";
/** Everything follows the window: which places the parts take, how big the letters are, and the picture in what is left. */
function fit() {
  const m = $("cmd"), root = document.documentElement;
  if (!v || $("stage").hidden) { m.style.height = root.style.fontSize = ""; document.body.classList.remove("cmd-over"); last = ""; return; }
  const zoom = Number(root.style.zoom) || 1, whole = !!document.fullscreenElement;
  document.body.classList.toggle("cmd-over", innerWidth <= 760 || innerHeight <= 560);
  const over = whole || document.body.classList.contains("cmd-over"), winH = innerHeight / zoom;
  // The page's own zoom: rectangles may or may not count it, so it is measured.
  const k = m.getBoundingClientRect().width / m.offsetWidth || 1;
  m.style.height = `${Math.floor(over ? winH : Math.max(300, winH - (m.getBoundingClientRect().top + scrollY) / k))}px`;
  const W = m.clientWidth, H = m.clientHeight, vw = W * zoom, vh = H * zoom;
  const size = vw <= 760 ? "small" : vw / vh < 1.1 ? "tall" : "wide";
  m.dataset.fit = size;
  m.classList.toggle("low", vh < 660);
  // The player's own text size still counts, but only as far as everything fits.
  const own = localStorage.getItem("scdash.textSize") || "auto", wish = own === "auto" ? 1 : Math.min(1.15, Math.max(.88, Number(own) / 100 || 1));
  const px = size === "small" ? (vh < 620 ? 12.5 : 14) : size === "tall" ? Math.min(22, Math.max(13, Math.min(vh * .015, vw * .02))) : Math.min(30, Math.max(12.5, Math.min(vh * .0175, vw * .0102)));
  const rem = px * wish / zoom;
  root.style.fontSize = `${rem.toFixed(2)}px`;
  scene(W, H, rem, zoom, size);
}
/** Who comes to whom, and who talks directly with whom, as lines from pilot to pilot. */
function routes(c) {
  const id = (n) => v.pilots.find((p) => p.name === n)?.id, o = c && !c.done ? c.answers.filter((a) => a.what !== "no").map((a) => [a.who, c.who, a.what, a.what === "hold"]) : [];
  const l = [...(v.lines ?? []).map((x) => [...x.names.map(id), "dir", !x.on]), ...(v.pairs ?? []).map(([a, b]) => [a, b, "dir", false])];
  if (v.line) l.push([v.me, id(v.line.with), "dir", !v.line.on]);
  // One line between two is enough, and the direct call says more.
  const two = (r) => [r[0], r[1]].sort().join(), seen = new Set(l.map(two));
  return [...o.filter((r) => !seen.has(two(r))), ...new Map(l.map((r) => [two(r), r])).values()];
}
function scene(W, H, rem, zoom, size) {
  const m = $("cmd"), c = chosen(), base = m.getBoundingClientRect(), k = base.width / m.offsetWidth || 1, table = m.dataset.look !== "bridge";
  const box = (s) => { const e = m.querySelector(s); if (!e || getComputedStyle(e).display === "none") return null; const r = e.getBoundingClientRect(); return { l: (r.left - base.left) / k, t: (r.top - base.top) / k, r: (r.right - base.left) / k, b: (r.bottom - base.top) / k }; };
  const top = box(".k-top").b, call = box(".k-call"), log = box(".k-log"), say = box(".k-say"), tabs = box(".k-tabs"), g = .5 * rem;
  const hole = size === "small" ? [0, top, W, tabs.t - top] : size === "tall" || !table ? [0, top, W, call.t - top] : [call.r + g, top, log.l - call.r - 2 * g, say.t - top - g];
  const el = $("scene"), rows = ranked(c);
  const sy = $("systems"), system = shownSystem(c);
  if (!sy.hidden) {
    // On the bridge at the side of the window, so that the call stays in view.
    const side = !table && size !== "small";
    sy.style.cssText = `left:${side ? 1.5 * rem : hole[0] + hole[2] / 2}px;top:${hole[1] + (side ? .9 : .5) * rem}px;max-width:${hole[2]}px;transform:${side ? "none" : "translateX(-50%)"}`;
    const d = sy.offsetHeight + .6 * rem;
    if (table) { hole[1] += d; hole[3] -= d; }
  }
  if (el.dataset.system !== system && !talk()) { if (el.dataset.system) { el.classList.remove("jump"); void el.offsetWidth; el.classList.add("jump"); } el.dataset.system = system; }
  if (!talk()) { speech.place(el, null); sleep(el); }
  if (talk()) voices(el, { routes: routes(c), v, c, state, hole, box: [W, H], rem, small: size === "small", initials, said: lastSaid(c), face, big: faces.size ? 1.35 : 1 });
  else if (table) deck(el, { v, c, system, state, distance, hole, box: [W, H], rem, zoom });
  else { bridge(el, { v, c: elsewhere(c) ? null : c, system: inSystem(c), hole, box: [W, H], rem, small: size === "small" }); show($("radar"), radar(v, c, rows, elsewhere(c) ? `No call from ${sys}` : "")); }
  last = sizes();
}
for (const box of [$("scene"), $("radar")]) {
  const on = (e) => e.target.closest("[data-pilot]")?.dataset.pilot;
  box.addEventListener("click", (e) => { if (on(e)) showPilot(on(e)); });
  box.addEventListener("keydown", (e) => { if ((e.key === "Enter" || e.key === " ") && on(e) && e.target.tagName !== "BUTTON") { e.preventDefault(); showPilot(on(e)); } });
}
const sizes = () => [innerWidth, innerHeight, devicePixelRatio, document.documentElement.style.zoom, $("cmd").offsetWidth, !!document.fullscreenElement].join();
let soon = 0;
const refit = () => { cancelAnimationFrame(soon); soon = requestAnimationFrame(() => { if (sizes() !== last) fit(); }); };
addEventListener("resize", refit);
new ResizeObserver(refit).observe($("cmd"));
document.fonts?.ready.then(() => { last = ""; fit(); });
// The other look has other letters, which may load only then.
document.fonts?.addEventListener?.("loadingdone", () => fit());
$("scene").querySelector("canvas").addEventListener("redraw", () => fit());

// ---------------------------------------------------------------- one pilot

function showPilot(id) {
  const p = pilot(id), d = $("pilot");
  if (!p) return;
  const c = chosen(), s = p.share, me = p.id === v.me;
  $("pilot-h").replaceChildren(p.name, " ", onDiscord(p) ? discord() : "");
  const facts = [["Is", [p.host ? "the host" : p.control ? "at the station" : p.id === v.commander ? "the commander" : onDiscord(p) ? "in the Discord channel, without VerseLink" : "a pilot", me ? "you" : null, p.away ? "away" : null].filter(Boolean).join(", ")], ["Reached by", [p.app ? "their screen" : null, p.voice ? "the voice channel on Discord" : null].filter(Boolean).join(" and ") || "nothing now"]];
  if (c && !me) facts.push([`To ${c.name}'s call`, state(p, c)[1]]);
  if (!talk()) facts.push(["Position", !s ? "Not shared" : !s.pos ? `Agreed to share, nothing typed in the last 10 minutes (${s.system})` : `${s.on ? `${s.on}, ` : ""}${s.system}, typed ${ago(s.at)}`]);
  if (s?.pos && !talk()) facts.push(["Coordinates", `x ${km(s.pos.x)}, y ${km(s.pos.y)}, z ${km(s.pos.z)} km`]);
  const b = [], btn = (t, f, cls = "") => b.push(h("button", { class: `btn ${cls}`, type: "button", onclick: () => { d.close(); f(); } }, t));
  if (s?.pos && !me && !talk()) btn("Set as my waypoint", () => act("go", { id }), "primary");
  if (v.commands && !me) btn("Say something to them", () => { tab("log"); $("say-to").value = id; $("say-text").focus(); });
  // Command connects this pilot with another one.
  const free = (q) => q.app && !q.away && ![...(v.lines ?? []), ...(v.line ? [{ names: [v.line.with, pilot(v.me)?.name] }] : [])].some((x) => x.names.includes(q.name));
  const others = v.commands && v.connects && free(p) ? v.pilots.filter((q) => q.id !== p.id && free(q)) : [];
  const near = (q) => { const a = p.share?.pos, b = q.share?.pos; return a && b && !talk() && p.share.system === q.share.system && (p.share.on || "") === (q.share.on || "") ? Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z) : null; };
  others.sort((a, b) => (near(a) ?? 1e99) - (near(b) ?? 1e99) || a.name.localeCompare(b.name));
  let link = "";
  if (others.length) {
    const s = h("select", { "aria-label": `Connect ${p.name} with` }, ...others.map((q) => h("option", { value: q.id }, `${q.name}${q.id === v.me ? " (you)" : ""}${near(q) != null ? `, ${far(near(q))} away` : ""}`)));
    if (c && !c.done && others.some((q) => q.id === c.who)) s.value = c.who;
    link = h("div", { class: "k-connect" }, h("label", {}, "Private call with", s), h("button", { class: "btn", type: "button", onclick: () => { d.close(); act("connect", { id, to: s.value }); } }, "Connect"), h("p", { class: "sub" }, "Both are asked first. Then their microphones open for each other, and nobody else hears them."));
  }
  if (v.role === "host" && p.app && !p.host) btn(p.control ? "Take the station back" : "Put at the station", () => act("control", { id, yes: !p.control }));
  const leads = p.id === v.commander;
  if (v.role === "host" && p.app && v.commander && (!p.host || !leads)) btn(leads ? "Take the command back" : p.host ? "Lead the squad yourself" : "Make commander", () => act("commander", { id, yes: !p.host && !leads }));
  if (v.role === "host" && p.app && !p.host) btn("Remove from the squad", async () => {
    if (!(await ask(`Remove ${p.name} from the squad? They can join again with the invite link.`, { ok: "Remove", danger: true }))) return;
    if (demo) return;
    try {
      const r = await fetch("/api/squad/kick", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ id }) });
      if (!r.ok) throw new Error((await r.json()).error);
    } catch (e) { note(e.message, true); }
  });
  b.push(h("button", { class: "btn", type: "button", onclick: () => d.close() }, "Close"));
  $("pilot-in").replaceChildren(h("dl", {}, ...facts.flatMap(([k, t]) => [h("dt", {}, k), h("dd", {}, t)])), v.role === "host" && p.app && !p.host && !p.control ? h("p", { class: "sub" }, "Whoever is at the station sees who said what to whom, and can speak for Command. One squadmate at a time.") : "", link, h("div", { class: "row" }, ...b));
  d.showModal();
}

// ---------------------------------------------------------------- sharing

$("share").onclick = async () => {
  if (v.sharing) return act("unshare", {});
  const w = JSON.parse(localStorage.getItem(WHERE) ?? "{}");
  $("agree-system").replaceChildren(h("option", { value: "" }, "Pick your star system"), ...v.systems.map((s) => h("option", {}, s)));
  $("agree-system").value = v.systems.includes(w.system) ? w.system : "";
  $("agree-body").replaceChildren(h("option", { value: "" }, "No, in space"), ...v.bodies.map((s) => h("option", {}, s)));
  $("agree-ok").checked = false;
  $("agree-msg").textContent = "";
  can();
  $("agree").showModal();
};
const can = () => { $("agree-go").disabled = !$("agree-ok").checked || !$("agree-system").value; };
$("agree-ok").onchange = $("agree-system").onchange = can;
$("agree-no").onclick = () => $("agree").close();
$("agree-form").onsubmit = async (e) => {
  e.preventDefault();
  const w = { system: $("agree-system").value, on: $("agree-body").value };
  if (demo) { $("agree").close(); return note("This is only an example, so nothing is shared."); }
  try {
    v = await api("/share", { ...w, yes: $("agree-ok").checked });
    localStorage.setItem(WHERE, JSON.stringify({ system: w.system }));
    $("agree").close();
    note("Now type /showlocation in the game chat. Your squad sees it for 10 minutes.");
    render();
  } catch (x) { $("agree-msg").textContent = x.message; }
};

// ---------------------------------------------------------------- around it

$("say").onsubmit = async (e) => {
  e.preventDefault();
  const c = chosen();
  if (await act("say", { call: c?.id ?? 0, to: $("say-to").value, text: $("say-text").value })) $("say-text").value = "";
};
function look(l) {
  $("cmd").dataset.look = l;
  localStorage.setItem(LOOK, l);
  for (const b of document.querySelectorAll(".looks button")) b.setAttribute("aria-pressed", String(b.dataset.look === l));
  render();
}
for (const b of document.querySelectorAll(".looks button")) b.onclick = () => look(b.dataset.look);
$("moves").onclick = openMoves;
$("full").onclick = () => document.fullscreenElement ? document.exitFullscreen() : $("cmd").requestFullscreen?.().catch(() => note("Full screen isn't possible here. Press F11 instead.", true));
document.addEventListener("fullscreenchange", () => { refit(); $("full").textContent = document.fullscreenElement ? "Leave full screen" : "Full screen"; });

const tab = (t) => { $("cmd").dataset.tab = t; for (const b of document.querySelectorAll(".k-tabs button")) b.setAttribute("aria-pressed", String(b.dataset.tab === t)); };
for (const b of document.querySelectorAll(".k-tabs button")) b.onclick = () => tab(b.dataset.tab);
tab("call");
$("load-chip").onclick = () => { $("load-d").showModal(); renderLoad(); };
$("load-no").onclick = () => $("load-d").close();

function example() { demo = true; v = sample(); load = sampleLoad; loadBefore = null; loads.length = 0; loads.push(...sampleLoads()); call = 1; sys = ""; note("An example squad. Nothing here is real."); render(); speech.example(true); }
async function start() { if (demo) return; try { const n = await api(); if (!demo) { v = n; render(); } } catch { /* restarting */ } }
/** Only while somebody looks, and only on the host's PC. */
const loads = [];
async function measure() {
  if (demo || document.hidden || v?.role !== "host") return;
  try {
    load = await api("/load");
    load.at = Date.now();
    loads.push(load);
    if (loads.length > 121) loads.shift();
    // About a minute ago, for what the relay carried since.
    loadBefore = loads.findLast((l) => load.at - l.at >= 57_000 && load.at - l.at < 75_000) ?? null;
    renderLoad();
  } catch { /* the session ended */ }
}
// A recorded test: what VerseLink takes while the player uses the radio. The program measures, also when this page is left.
let test = null;
function renderTest() {
  const on = !!test?.on, s = test?.seconds ?? 0;
  $("lt-go").textContent = on ? "Stop the test" : "Record a test";
  $("lt-now").textContent = on ? `Recording, ${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}` : "";
  $("load-chip").classList.toggle("rec", on);
  $("lt-out").hidden = on || !test?.text;
  if ($("lt-text").value !== (test?.text ?? "")) $("lt-text").value = test?.text ?? "";
}
async function askTest(body) {
  try {
    const r = await fetch("/api/command/test", body && { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
    if (r.ok) test = await r.json();
  } catch { /* the program closed */ }
  renderTest();
}
$("lt-go").onclick = () => { const c = document.documentElement.classList; askTest({ on: !test?.on, perf: c.contains("perf"), still: c.contains("hud-off"), width: innerWidth, height: innerHeight, waves: speech.pictures() }); };
$("lt-copy").onclick = async () => {
  try { await navigator.clipboard.writeText($("lt-text").value); } catch { $("lt-text").select(); document.execCommand("copy"); }
  $("lt-copy").textContent = "Copied";
  setTimeout(() => { $("lt-copy").textContent = "Copy the text"; }, 2000);
};
askTest();
setInterval(() => { if (test?.on && !document.hidden) askTest(); }, 1000);
const es = new EventSource("/api/stream");
es.addEventListener("command", (e) => { if (!demo) { v = JSON.parse(e.data); newCalls(); render(); } });
// Who is heard now. Only the Roleplay look shows it.
speech.onChange(() => { if (v && talk()) fit(); });
for (const [kind, f] of [["radio_speaker", speech.line], ["radio_live", speech.live], ["radio_talk", (m) => { const p = v && pilot(v.me); if (p) speech.mine(m, p.name); }]]) es.addEventListener(kind, (e) => { if (!demo) f(JSON.parse(e.data)); });
es.addEventListener("nav", () => { if (!demo && !document.hidden && v?.waypoint) start(); });
look(["bridge", "voices"].find((l) => l === localStorage.getItem(LOOK)) ?? "table");
start().then(() => { measure(); setTimeout(measure, 1500); });
setInterval(measure, 5000);
pictures();
setInterval(pictures, 10_000);
// "2 min ago" goes on by itself.
setInterval(() => { if (!document.hidden && !document.querySelector("dialog[open]")) (demo ? render() : start()); }, 15_000);
