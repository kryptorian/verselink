// The command screen: everybody in the squad, what they answered to a call for support, who said what
// to whom, and where those are who chose to share it. Two looks, the same content. What it shows comes
// from what players typed, picked or said, never from the game.
import { ask } from "/dialog.js";
import { sample, sampleLoad } from "./sample.js";
import { map, radar, esc } from "./map.js";

const $ = (id) => document.getElementById(id);
const LOOK = "scdash.command.look.v1", WHERE = "scdash.command.where.v1";
const SAY = { coming: "On the way", hold: "Hold on", no: "Can't come" };
let v = null, call = 0, demo = false, load = null, loadBefore = null;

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
  if (!p.share) return { t: "not shared" };
  if (!p.share.pos) return { t: "nothing typed lately" };
  if (d?.system) return { t: `in ${p.share.system}, other system` };
  if (d?.m != null) return { t: (d.about ? "about " : "") + far(d.m), m: d.m };
  return { t: p.share.on || (Math.hypot(p.share.pos.x, p.share.pos.y, p.share.pos.z) < 2e7 ? "planet unknown" : p.share.system) };
}
const APP = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M2.500 4h19v13h-19zM8 21h8M12 17v4"/></svg>', EAR = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 15v-3a8 8 0 0 1 16 0v3M2.500 14h5v7h-5zM16.500 14h5v7h-5z"/></svg>';
function icons(p) {
  const e = h("span", { class: "ic" });
  e.innerHTML = `<i class="${p.app ? "" : "off"}" title="${p.app ? "In VerseLink" : "Without VerseLink"}">${APP}</i><i class="${p.voice ? "" : "off"}" title="${p.voice ? "In the voice channel" : p.voice === false ? "Not in the voice channel" : "Unknown, because the station doesn't listen"}">${EAR}</i>`;
  return e;
}
const wave = (n = 7) => { const e = h("span", { class: "wave", "aria-hidden": "true" }); for (let i = 0; i < n; i++) e.append(h("i", { style: `height:${[8, 20, 32, 16, 26, 12, 22, 30, 10][i % 9]}px` })); return e; };

// ---------------------------------------------------------------- the parts

const heardBy = (s) => {
  if (s.by === "pilot") return null;
  const t = [], one = s.to.length === 1;
  if (s.voice === "said") t.push("said in the channel");
  if (s.voice === "waiting") t.push("waiting to speak");
  if (s.got.length) t.push(one ? "on their screen" : `on ${s.got.length} ${s.got.length === 1 ? "screen" : "screens"}`);
  const bad = [];
  if (s.voice === "failed") bad.push("couldn't be said in the channel");
  if (s.not.length) bad.push(one ? "not on their screen yet" : `not yet: ${list(s.not)}`);
  return h("small", {}, t.length ? h("span", { class: "ok" }, `✓ ${t.join(", ")}`) : null, bad.length ? h("span", { class: "bad" }, `${t.length ? " · " : ""}${bad.join(", ")}`) : null);
};
function renderLog(c) {
  const box = $("log"), at = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  if (v.commands) {
    $("log-title").textContent = "Who said what";
    const l = (v.log ?? []).filter((s) => !c || s.call === c.id || s.call === 0);
    box.replaceChildren(...l.map((s) => h("div", { class: `step ${s.by}` },
      h("div", {}, h("b", {}, s.by === "pilot" ? s.from : `${v.station} to ${s.to.length ? list(s.to) : "all"}`), h("time", {}, time(s.atMs))), h("p", {}, s.text, " ", heardBy(s)))));
    if (!l.length) box.append(h("p", { class: "nothing" }, "Quiet so far. Calls for support, the answers and what the station passes on appear here."));
  } else {
    $("log-title").textContent = `From ${v.station}`;
    box.replaceChildren(...v.notes.map((n) => h("div", { class: "step command" }, h("div", {}, h("b", {}, n.all ? "To all" : "To you"), h("time", {}, time(n.atMs))), h("p", {}, n.text))));
    if (!v.notes.length) box.append(h("p", { class: "nothing" }, "Nothing for you. The host and the station controller see who said what to whom."));
  }
  if (at || !box.dataset.shown) box.scrollTop = box.scrollHeight;
  if (box.clientHeight) box.dataset.shown = 1;
}

function ranked(c) {
  return v.pilots.filter((p) => p.id !== (c ? c.who : v.me)).map((p) => ({ p, d: distance(p, c), s: state(p, c) })).sort((a, b) => (a.d.m ?? 1e99) - (b.d.m ?? 1e99) || a.p.name.localeCompare(b.p.name));
}
function renderNear(c, rows) {
  const who = c ? c.name : "you", from = c ? pilot(c.who) : pilot(v.me);
  $("near-title").textContent = `Nearest to ${who}`;
  const near = $("near");
  near.replaceChildren(...rows.map((r, i) => h("button", { type: "button", class: `row-${r.s[0]}`, onclick: () => showPilot(r.p.id) },
    h("span", {}, r.d.m != null ? String(i + 1) : "–"), h("b", {}, r.p.name), h("em", {}, r.s[1]), h("span", { class: "km" }, r.d.t))));
  if (!rows.length) near.append(h("p", { class: "nothing" }, "Nobody else is here yet."));
  // Who could go, said once and only when it's useful.
  const best = rows.find((r) => r.d.m != null && !["no", "own"].includes(r.s[0]) && !r.p.away);
  let say = "";
  if (c && !from?.share?.pos && !rows.some((r) => r.d.m != null)) say = `${who} shares no position with the squad.${c.spot ? " Only those who come have it." : ""}`;
  else if (!c && !from?.share?.pos) say = "Share your position to see who is nearest to you.";
  else if (best) say = best.s[0] === "coming" ? `${best.p.name} is nearest and already on the way.` : c && !c.done ? `${best.p.name} is nearest and hasn't said they come.` : "";
  if (say) near.append(h("p", { class: "tip" }, say));
  if (best && c && !c.done && v.commands && best.s[0] !== "coming" && best.p.id !== v.me) near.append(h("button", { type: "button", class: "cta", onclick: () => act("say", { call: c.id, to: best.p.id, text: `You're nearest to ${c.name}. Can you go?` }) }, `Ask ${best.p.name} to go`));
  if (c && from?.share?.pos && from.id !== v.me) near.append(h("button", { type: "button", class: "cta", disabled: v.waypoint === from.id, onclick: () => act("go", { id: from.id }) }, v.waypoint === from.id ? `${c.name} is your waypoint` : `Set ${c.name} as my waypoint`));
}
function renderList(c) {
  $("list").replaceChildren(...v.pilots.map((p) => { const [k, t] = state(p, c); return h("button", { type: "button", class: `ch s-${k}`, onclick: () => showPilot(p.id) }, h("b", {}, p.name), icons(p), wave(6), h("em", {}, t), h("i", { class: "lamp", "aria-hidden": "true" })); }));
}
function renderWin(c) {
  const next = open().find((x) => x !== c), s = v.commands ? v.log?.findLast((x) => x.by !== "pilot" && (!c || x.call === c.id || !x.call)) : v.notes.at(-1);
  const won = c ? c.answers.filter((a) => a.what === "coming").length : 0;
  const w = $("win");
  w.replaceChildren(
    h("div", { class: "w-side" }, next ? [h("b", {}, `Next: ${next.name} needs support`), h("span", {}, next.words || "Asking the squad")] : null),
    h("div", { class: "w-mid" }, c ? [h("span", {}, c.done ? "This call is over" : `Call open for ${Math.max(0, Math.floor((Date.now() - c.atMs) / 60000))} min, ${won} on the way`), h("strong", {}, `${c.name} needs support`), h("span", { class: "w-words" }, [c.words, c.on].filter(Boolean).join(", "))] : [h("span", {}, v.squad ?? ""), h("strong", {}, "All quiet"), h("span", { class: "w-words" }, "No open calls for support")],
      s ? h("span", { class: "w-say" }, wave(5), h("q", {}, s.text), wave(5)) : null),
    h("div", { class: "w-side end" }, h("b", {}, `${v.pilots.length} ${v.pilots.length === 1 ? "pilot" : "pilots"}`), h("span", {}, demo ? "Example, not real" : v.squad ?? "")));
  const from = c && pilot(c.who), pos = from?.share?.pos;
  $("map-title").textContent = c ? `${c.name}${c.on || from?.share?.on ? ` on ${from?.share?.on || c.on}` : ""}` : "Your squad";
  $("map-sub").textContent = pos ? `x ${km(pos.x)}  y ${km(pos.y)}  z ${km(pos.z)} km, typed ${ago(from.share.at)}` : c ? "No position shared with the squad" : "";
}
const km = (m) => (m / 1000).toLocaleString("en-US", { maximumFractionDigits: 1 });

function renderSay(c) {
  const s = v.commands ? v.log?.findLast((x) => x.by !== "pilot") : v.notes.at(-1);
  $("last").replaceChildren(...(s ? [wave(9), h("div", {}, h("small", {}, `${v.station} to ${s.to ? (s.to.length ? list(s.to) : "all") : s.all ? "all" : "you"}, ${ago(s.atMs)}`), h("strong", {}, s.text))] : [h("div", {}, h("small", {}, v.station), h("strong", {}, "Standing by"))]));
  const mine = open().find((x) => x.who === v.me), my = c?.answers.find((a) => a.who === v.me)?.what, b = [];
  const btn = (t, f, cls = "", on) => b.push(h("button", { type: "button", class: cls, onclick: f, "aria-pressed": on === undefined ? null : String(on) }, t));
  if (c && !c.done && c.who !== v.me) for (const [k, t] of [["coming", "I'm on my way"], ["hold", "Hold on"], ["no", "I can't come"]]) btn(t, () => radio({ do: "answer", id: c.id, answer: k }), my === k ? "on" : "", my === k);
  if (mine) btn("I no longer need support", () => radio({ do: "over" }), "warn");
  else btn("I need support", () => radio({ do: "ask" }), "warn");
  if (c && !c.done && v.commands) {
    btn("Ask the squad again", () => act("again", { call: c.id }));
    if (c.who !== v.me) btn("Close call", async () => { if (await ask(`End ${c.name}'s call for support? Everybody hears that they no longer need it.`, { ok: "Close call", danger: true })) act("close", { call: c.id }); }, "warn");
  }
  if (v.talkKey) b.push(h("span", { class: "hint" }, `Hold ${v.talkKey} to talk`));
  $("acts").replaceChildren(...b);
  $("say").hidden = !v.commands;
  const to = $("say-to"), was = to.value;
  to.replaceChildren(h("option", { value: "" }, "Everybody"), ...v.pilots.filter((p) => p.id !== v.me).map((p) => h("option", { value: p.id }, p.name)));
  to.value = v.pilots.some((p) => p.id === was) ? was : "";
}

function renderLoad() {
  $("load-box").hidden = v?.role !== "host";
  if (!load || v?.role !== "host") return;
  const pct = (p) => p && [p.rest, p.own, `${Math.round(p.own)} %`], mb = (p, all, t) => p && [p.rest / all * 100, p.own / all * 100, t];
  const gb = (m) => m >= 1000 ? `${(m / 1024).toFixed(1)} GB` : `${Math.round(m)} MB`;
  const all = load.vram ? Math.max(load.vram.own + load.vram.rest, 1) : 1;
  const rows = [["Processor", pct(load.cpu)], ["Memory", load.ramTotal ? mb(load.ram, load.ramTotal, gb(load.ram.own)) : null], ["Graphics card", pct(load.gpu)], ["Graphics memory", load.vram ? mb(load.vram, all, gb(load.vram.own)) : null]];
  const arc = (from, to) => { const p = (q) => { const a = (150 + q * 2.4) * Math.PI / 180; return `${(60 + 43 * Math.cos(a)).toFixed(1)} ${(60 + 43 * Math.sin(a)).toFixed(1)}`; }; to = Math.min(100, Math.max(to, from + .1)); return `M${p(from)}A43 43 0 ${(to - from) * 2.4 > 180 ? 1 : 0} 1 ${p(to)}`; };
  $("load").replaceChildren(...rows.map(([n, r]) => {
    const [rest, own, t] = r ?? [0, 0, load.cpu ? "not known" : "measuring"], e = h("div", { class: "lo" }, h("span", {}, n), h("span", { class: "lo-bar" }, h("i", { style: `width:${Math.min(100, rest)}%` }), h("i", { class: "own", style: `width:${r ? Math.max(own, 1) : 0}%` })), h("b", {}, t));
    e.insertAdjacentHTML("afterbegin", `<svg viewBox="0 0 120 118" aria-hidden="true"><circle cx="60" cy="60" r="54"/><path class="g0" d="${arc(0, 100)}"/>${r ? `<path class="g1" d="${arc(0, rest)}"/><path class="g2" d="${arc(rest, rest + Math.max(own, 1.5))}"/>` : ""}</svg>`);
    return e;
  }), h("p", { class: "nothing" }, `The bright part is VerseLink, the rest is everything else, mostly the game.${load.relay ? ` Relay: ${load.relay.connected ? "connected" : "not connected"}${loadBefore?.relay ? `, ${Math.max(0, load.relay.messages - loadBefore.relay.messages)} messages in the last minute` : ""}.` : ""}`));
}

function renderShare() {
  const b = $("share"), s = v.sharing;
  b.hidden = v.role === "none" || !v.ready;
  b.classList.toggle("on", !!s);
  b.textContent = s ? `Sharing the positions you type (${s.on || s.system})` : "Position sharing is off";
}

function render() {
  if (!v) return;
  const on = v.role !== "none" && v.ready;
  $("stage").hidden = !on;
  $("empty").hidden = on;
  document.body.classList.toggle("in-room", on);
  renderShare();
  if (!on) {
    $("calls").replaceChildren();
    $("empty").replaceChildren(...(v.role === "none"
      ? [h("h2", {}, "No squad session yet"), h("p", {}, "Host or join one on the Squad page. This screen then shows everybody, who asked for support, who comes and who is nearest."), h("div", { class: "row" }, h("a", { class: "btn primary", href: "/org/" }, "Open the Squad page"), h("button", { class: "btn", type: "button", onclick: example }, "See an example"))]
      : [h("h2", {}, "The host's VerseLink is too old"), h("p", {}, "They need 0.4.212 or newer for this screen. Calls for support still work, on the Squad radio page."), h("div", { class: "row" }, h("button", { class: "btn", type: "button", onclick: example }, "See an example"))]));
    return;
  }
  const calls = v.calls, c = calls.find((x) => x.id === call) ?? open()[0] ?? calls.at(-1) ?? null;
  $("calls").replaceChildren(...calls.map((x) => { const n = x.answers.filter((a) => a.what === "coming").length; return h("button", { type: "button", "aria-pressed": String(x === c), class: x.done ? "over" : "", onclick: () => { call = x.id; render(); } }, h("b", {}, `${x.name} needs support`), ` ${x.done ? "over" : n ? `${n} on the way` : "asking"}`); }),
    ...(demo ? [h("button", { type: "button", class: "leave-demo", onclick: () => { demo = false; load = null; start(); } }, "Leave the example")] : []));
  const rows = ranked(c), look = $("cmd").dataset.look;
  renderWin(c);
  renderLog(c);
  renderNear(c, rows);
  renderList(c);
  renderSay(c);
  renderLoad();
  $("map").innerHTML = look === "bridge" ? radar(v, c, rows, state) : map(v, c, state, distance, far);
  for (const e of $("map").querySelectorAll("[data-pilot]")) {
    e.addEventListener("click", () => showPilot(e.dataset.pilot));
    e.addEventListener("keydown", (k) => { if (k.key === "Enter" || k.key === " ") { k.preventDefault(); showPilot(e.dataset.pilot); } });
  }
}

// ---------------------------------------------------------------- one pilot

function showPilot(id) {
  const p = pilot(id), d = $("pilot");
  if (!p) return;
  const c = v.calls.find((x) => x.id === call) ?? open()[0], s = p.share, me = p.id === v.me;
  $("pilot-h").textContent = p.name;
  const facts = [["Is", [p.host ? "the host" : p.control ? "at the station" : "a pilot", me ? "you" : null, p.away ? "away" : null].filter(Boolean).join(", ")], ["Reached by", [p.app ? "their screen" : null, p.voice ? "the voice channel" : null].filter(Boolean).join(" and ") || "nothing now"]];
  if (c && !me) facts.push([`To ${c.name}'s call`, state(p, c)[1]]);
  facts.push(["Position", !s ? "Not shared" : !s.pos ? `Agreed to share, nothing typed in the last 10 minutes (${s.system})` : `${s.on ? `${s.on}, ` : ""}${s.system}, typed ${ago(s.at)}`]);
  if (s?.pos) facts.push(["Coordinates", `x ${km(s.pos.x)}, y ${km(s.pos.y)}, z ${km(s.pos.z)} km`]);
  const b = [], btn = (t, f, cls = "") => b.push(h("button", { class: `btn ${cls}`, type: "button", onclick: () => { d.close(); f(); } }, t));
  if (s?.pos && !me) btn("Set as my waypoint", () => act("go", { id }), "primary");
  if (v.commands && !me) btn("Say something to them", () => { $("say-to").value = id; $("say-text").focus(); });
  if (v.role === "host" && p.app && !p.host) btn(p.control ? "Take the station back" : "Put at the station", () => act("control", { id, yes: !p.control }));
  b.push(h("button", { class: "btn", type: "button", onclick: () => d.close() }, "Close"));
  $("pilot-in").replaceChildren(h("dl", {}, ...facts.flatMap(([k, t]) => [h("dt", {}, k), h("dd", {}, t)])), v.role === "host" && p.app && !p.host && !p.control ? h("p", { class: "sub" }, "Whoever is at the station sees who said what to whom, and can speak for Command. One squadmate at a time.") : "", h("div", { class: "row" }, ...b));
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
  const c = v.calls.find((x) => x.id === call) ?? open()[0];
  if (await act("say", { call: c?.id ?? 0, to: $("say-to").value, text: $("say-text").value })) $("say-text").value = "";
};
function look(l) {
  $("cmd").dataset.look = l;
  localStorage.setItem(LOOK, l);
  for (const b of document.querySelectorAll(".looks button")) b.setAttribute("aria-pressed", String(b.dataset.look === l));
  render();
}
for (const b of document.querySelectorAll(".looks button")) b.onclick = () => look(b.dataset.look);
$("full").onclick = () => document.fullscreenElement ? document.exitFullscreen() : $("cmd").requestFullscreen?.().catch(() => note("Full screen isn't possible here. Press F11 instead.", true));
document.addEventListener("fullscreenchange", () => { $("full").textContent = document.fullscreenElement ? "Leave full screen" : "Full screen"; });

function example() { demo = true; v = sample(); load = sampleLoad; loadBefore = null; call = 1; note("An example squad. Nothing here is real."); render(); }
async function start() { if (demo) return; try { const n = await api(); if (!demo) { v = n; render(); } } catch { /* restarting */ } }
/** Only while somebody looks, and only on the host's PC. */
const loads = [];
async function measure() {
  if (demo || document.hidden || v?.role !== "host") return;
  try {
    load = await api("/load");
    loads.push(load);
    if (loads.length > 13) loads.shift();
    loadBefore = loads.length > 12 ? loads[0] : null;
    renderLoad();
  } catch { /* the session ended */ }
}
const es = new EventSource("/api/stream");
es.addEventListener("command", (e) => { if (!demo) { v = JSON.parse(e.data); render(); } });
es.addEventListener("nav", () => { if (!demo && !document.hidden && v?.waypoint) start(); });
look(localStorage.getItem(LOOK) === "bridge" ? "bridge" : "table");
start().then(() => { measure(); setTimeout(measure, 1500); });
setInterval(measure, 5000);
// "2 min ago" goes on by itself.
setInterval(() => { if (!document.hidden && !document.querySelector("dialog[open]")) (demo ? render() : start()); }, 15_000);
