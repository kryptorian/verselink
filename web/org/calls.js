// Calls and keys: a list of all calls, a drawn keyboard, and the words of the one that is picked.
import { $, v, es, make, onRender, api, put, putCall, say, hear, linesBox, countsKill, setTo, taken, waitFor, waits, SPECIAL, pretty, cap } from "./radio.js";
import { ask } from "/dialog.js";

export const GROUPS = [["fight", "Fight"], ["answers", "Answers"], ["flight", "Flight"], ["roleplay", "Roleplay"]];
const ABOUT = {
  coming: "Answers the open call for support, or accepts a direct call.",
  hold: "Answers the open call for support: they should wait for you.",
  no: "Answers the open call for support, or turns a direct call down.",
  direct: "Accepts a direct call. Without one it asks whoever comes to you, or whom you come to. In a call it hangs up.",
  kill: "Counts one kill for you. Nobody else hears it. To tell your squad too, use “Target down”.",
  landing: "Asks for a place to land, or to leave. The station you are at answers, and only you hear it. See the Landing tab.",
  card: "Says the roleplay card that is up now, in your chosen voice. Without numbers, places or your ship. See Roleplay cards under My character. On a scene's card it says the line and does the emote.",
  talk: "Hold it and talk with your real voice. Let go to send it. In a direct call the other one hears you live.",
  place: "Switches your radio sound between in ship and on foot. Only you know which it is, so VerseLink doesn't guess.",
};
/** What Star Citizen often has on these keys by itself. */
const GAME = new Set(["F1", "F2", "F4", "F5", "F6", "F7", "F8", "F11", "F12"]);
export const groupOf = (c) => v.kinds.find((k) => k.id === c.kind)?.group ?? "own";
/** The colour of a call: asks, answers, says or roleplay. */
export const colour = (c) => ["support", "medic"].includes(c.kind) ? "ask" : ({ answers: "ans", roleplay: "rp" })[groupOf(c)] ?? "say";

let group = "fight", pick = null, on = false;
const call = (id) => v.settings.calls.find((c) => c.id === id);
/** All of a group: the player's calls, the ready-made ones they don't have yet, and the keys that aren't calls. */
function rows(g) {
  if (g === "own") return v.settings.calls.filter((c) => !c.kind).map((c) => ({ id: c.id, name: c.name, key: c.key, c: colour(c), has: true }));
  const out = [];
  if (g === "answers") for (const id of ["coming", "hold", "no", "direct"]) { const [name, at] = SPECIAL[id], [o, k] = at(v.settings); out.push({ id, name, key: o[k], c: id === "direct" ? "dir" : "ans", has: true }); }
  for (const k of v.kinds.filter((k) => k.group === g)) {
    const mine = v.settings.calls.filter((c) => c.kind === k.id);
    if (mine.length) for (const c of mine) out.push({ id: c.id, name: c.name, key: c.key, c: colour(c), has: true });
    else out.push({ id: `k:${k.id}`, name: k.name, key: "", c: colour({ kind: k.id }), has: false });
  }
  if (g === "fight") { const [name, at] = SPECIAL.kill, [o, k] = at(v.settings); out.push({ id: "kill", name, key: o[k], c: "say", has: true }); }
  if (g === "flight") { const [name, at] = SPECIAL.landing, [o, k] = at(v.settings); out.push({ id: "landing", name, key: o[k], c: "say", has: true }); }
  if (g === "roleplay") { const [name, at] = SPECIAL.card, [o, k] = at(v.settings); out.push({ id: "card", name, key: o[k], c: "rp", has: true }); }
  if (g === "answers") for (const id of ["talk", "place"]) { const [name, at] = SPECIAL[id], [o, k] = at(v.settings); out.push({ id, name, key: o[k], c: "say", has: true }); }
  return out;
}
const all = () => [...GROUPS.map((g) => g[0]), "own"].flatMap(rows);
function choose(id) {
  pick = id;
  waitFor(id);
  draw();
}

const clock = (t) => new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
/** The last key the program received, what it is for, and why that failed. */
function seen() {
  const k = v.saw, e = $("ck-seen");
  e.hidden = !v.desktop;
  e.classList.toggle("ra-warn", !!k?.why);
  e.textContent = !k?.key ? "No key received yet. Press one to try it." : `Last key received: ${pretty(k.key)}, ${clock(k.atMs)}. ${k.why ?? (k.does ? `It is “${k.does}”.` : "No call has this key.")}`;
  $("ck-voices").hidden = v.voiceReady;
}
es.addEventListener("radio_key", (e) => { if (v) { v.saw = JSON.parse(e.data); if (on) seen(); } });
function board() {
  const keys = taken(), cols = new Map(all().map((r) => [r.id, r.c])), one = (k, cls = "") => {
    const t = keys.get(k), c = t && cols.get(t[0]), game = !t && GAME.has(k);
    const b = make("button", { type: "button", className: `ck-key${c ? ` c-${c}` : ""}${game ? " game" : ""}${t && t[0] === pick ? " on" : ""} ${cls}` }, make("b", { textContent: cap(k) }), make("span", { textContent: t?.[1] ?? (game ? "Game" : "") }));
    b.setAttribute("aria-label", `${pretty(k)}: ${t?.[1] ?? (game ? "often used by the game" : "free")}`);
    b.onclick = () => { if (pick === null) { if (t) choose(t[0]); else say("msg", "Pick a call on the left first."); } else if (t?.[0] === pick) waitFor(pick); else { const id = pick; waitFor(null); setTo(id, k); } };
    return b;
  };
  $("ck-f").replaceChildren(...Array.from({ length: 12 }, (_, i) => one(`F${i + 1}`)));
  const n = (x) => `Numpad${x}`;
  $("ck-pad").replaceChildren(...["Divide", "Multiply", "Subtract"].map((x) => one(n(x))), one(n("Add"), "tall"), ...[7, 8, 9, 4, 5, 6, 1, 2, 3].map((x) => one(n(x))), one(n(0), "wide"));
  $("ck-others").replaceChildren(...[...keys].filter(([k]) => !/^(F([1-9]|1[0-2])|Numpad(\d|Add|Subtract|Multiply|Divide))$/.test(k)).map(([k, [id, name]]) => {
    const b = make("button", { type: "button", className: id === pick ? "on" : "" }, make("kbd", { textContent: pretty(k) }), name);
    b.onclick = () => choose(id);
    return make("li", {}, b);
  }));
}

function panel() {
  const box = $("ck-one"), r = pick === null ? null : all().find((x) => x.id === pick);
  // Not while the player types in it.
  if (r && box.dataset.id === `${pick}` && box.contains(document.activeElement) && ["INPUT", "TEXTAREA"].includes(document.activeElement.tagName)) return;
  box.dataset.id = `${pick}`;
  if (!r) return box.replaceChildren(make("h2", { textContent: "This call" }), make("p", { className: "sq-soft", textContent: "Pick a call to see its words and to give it a key." }));
  const b = (text, f, cls = "") => { const e = make("button", { type: "button", className: `tk-b ${cls}`, textContent: text }); e.onclick = () => f(e); return e; };
  const keyline = make("p", { className: "ck-now" }, waits() === pick ? "Waiting for your key press…" : r.key ? "Its key: " : "It has no key yet.", ...(waits() === pick || !r.key ? [] : [make("kbd", { textContent: pretty(r.key) })]));
  if (waits() !== pick) keyline.append(b(r.key ? "Change" : "Set a key", () => waitFor(pick), "small"));
  if (!call(pick)) {
    const kind = `${pick}`.startsWith("k:") && pick.slice(2);
    return box.replaceChildren(make("h2", { textContent: kind ? "This call" : "This key" }), make("strong", { className: "ck-name", textContent: r.name }),
      make("p", { className: "sq-soft", textContent: kind ? "Ready to use, with lines for your character. Give it a key, or put it on Talk without one." : ABOUT[pick] }), keyline,
      ...(kind ? [b("Put it on Talk", () => put((s) => { s.calls.push({ id: 0, kind, name: "", words: "ready" }); }).then(() => { pick = v.settings.calls.findLast((c) => c.kind === kind)?.id ?? null; draw(); }))] : []));
  }
  const c = call(pick), name = make("input", { className: "ck-name", value: c.name, maxLength: 40, ariaLabel: "Name of this call" });
  name.onchange = () => { const t = name.value; putCall(c.id, (x) => { x.name = t; }); };
  const lines = linesBox(c, { words: "words", own: "lines", ai: "ai" }, v.examples[c.id] ?? [], c.name, !!c.kind);
  const tick = make("input", { type: "checkbox", checked: !c.hidden });
  tick.onchange = () => putCall(c.id, (x) => { x.hidden = !tick.checked; });
  const kill = make("input", { type: "checkbox", checked: countsKill(c) });
  kill.onchange = () => putCall(c.id, (x) => { x.kill = kill.checked; });
  const answer = v.settings.station.on ? linesBox(c, { words: "reply", own: "replies", ai: "ai_replies" }, v.answers[c.id] ?? [], `the answer to ${c.name}`, true) : null;
  box.replaceChildren(make("h2", { textContent: "This call" }), name,
    make("p", { className: "sq-soft", textContent: c.kind === "support" || c.kind === "medic" ? "Opens a call for support, and everybody can answer." : "Your squad hears one of these lines. A press picks one." }), keyline,
    make("div", { className: "ck-words" }, lines.lines), lines.tools,
    make("div", { className: "row" }, b("Listen", (e) => hear(c.id, e)), b("Send it now", () => api("press", { id: c.id }).then((x) => say("msg", `Said: ${x.said}`, true)).catch((e) => say("msg", e.message)))),
    make("label", { className: "check" }, tick, " Show it on Talk and over the game"),
    make("label", { className: "check" }, kill, " Each press also counts a kill for me"),
    ...(answer ? [make("div", { className: "ra-answer" }, make("span", { className: "tag", textContent: `${v.settings.station.name} answers` }), answer.lines, answer.tools)] : []),
    b("Remove this call", async () => { if (await ask(`Remove “${c.name}”? A ready-made call can come back later, your own words can't.`, { ok: "Remove", danger: true })) { pick = null; put((s) => { s.calls = s.calls.filter((x) => x.id !== c.id); }); } }, "bad"));
}

function draw() {
  if (!v || !on) return;
  // A ready-made call that just got its key is one of the player's now.
  if (`${pick}`.startsWith("k:")) pick = v.settings.calls.find((c) => c.kind === pick.slice(2))?.id ?? pick;
  else if (typeof pick === "number" && !call(pick)) pick = null;
  const sets = [...GROUPS, ...(v.settings.calls.some((c) => !c.kind) ? [["own", "My own"]] : [])];
  if (!sets.some((g) => g[0] === group)) group = "fight";
  $("ck-sets").replaceChildren(...sets.map(([id, name]) => { const b = make("button", { type: "button", textContent: name, ariaPressed: String(id === group), className: id === group ? "on" : "" }); b.onclick = () => { group = id; draw(); }; return b; }));
  $("ck-list").replaceChildren(...rows(group).map((r) => {
    const b = make("button", { type: "button", className: `ck-row c-${r.c}${r.id === pick ? " on" : ""}${r.has ? "" : " new"}`, ariaPressed: String(r.id === pick) }, make("i"), make("span", { textContent: r.name }), make("kbd", { textContent: r.key ? pretty(r.key) : "No key" }));
    b.onclick = () => choose(r.id);
    return b;
  }));
  const r = pick === null ? null : all().find((x) => x.id === pick);
  $("ck-say").textContent = !r ? "Your keys work while you play, over the game." : waits() === pick ? `Now press or click the key for “${r.name}”. Esc stops, Backspace takes its key away.` : r.key ? `“${r.name}” is on ${pretty(r.key)}.` : `“${r.name}” has no key.`;
  $("ck-off").disabled = !r?.key;
  board();
  panel();
  seen();
}
$("ck-off").onclick = () => { const id = pick; waitFor(null); setTo(id, ""); };
$("ck-own").onclick = () => put((s) => { s.calls.push({ id: 0, kind: "", name: "", words: "own" }); }).then(() => { pick = v.settings.calls.at(-1).id; group = "own"; draw(); $("ck-one").querySelector("textarea")?.focus(); });

const READY = [["attack", "Numpad1"], ["support", "Numpad2"], ["medic", "Numpad3"], ["down", "Numpad4"], ["break", "Numpad5"], ["regroup", "Numpad6"], ["coming", "Numpad7"], ["hold", "Numpad8"], ["no", "Numpad9"], ["copy", "Numpad0"], ["direct", "NumpadAdd"], ["smalltalk", "NumpadMultiply"], ["status", "NumpadDivide"], ["ready", "NumpadSubtract"]];
$("ck-set").onclick = async () => {
  if (!(await ask("Fill the free keys of your number pad with a ready-made set? 1 to 6 are for a fight, 7 to 9 answer a call for support, 0 is “Copy that”, and + is the direct call. The keys you chose yourself stay.", { ok: "Fill them" }))) return;
  waitFor(null);
  const busy = taken();
  await put((s) => {
    for (const [id, key] of READY) {
      if (busy.has(key)) continue;
      if (SPECIAL[id]) { const [o, k] = SPECIAL[id][1](s); if (!o[k]) o[k] = key; continue; }
      const c = s.calls.find((c) => c.kind === id);
      if (!c) s.calls.push({ id: 0, kind: id, name: "", words: "ready", key }); else if (!c.key) c.key = key;
    }
  });
  if (!$("msg").textContent) say("msg", "Your number pad is ready. Num Lock has to be on.", true);
};

export function showCalls(yes) {
  if (on && !yes) waitFor(null);
  on = yes;
  draw();
}
onRender(draw);
