// Scenes: what the player's character says and does on foot. They build them here, one set for each character.
// A press, a click or the player's own words do a scene. What others say only brings up its card.
import { $, es, make, pretty, say, api as radioApi } from "./radio.js";
import { combo } from "/keys.js";
import { ask, askText } from "/dialog.js";

let v = null, pick = null, waiting = false, on = false, writing = "", offTimer = 0;
const call = async (body) => {
  const r = await fetch("/api/scenes", body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {}), d = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(d.error || `Error ${r.status}`);
  return d;
};
const who = () => v.set.cast.find((c) => c.id === v.set.now) ?? v.set.cast[0];
const scene = () => who().scenes.find((s) => s.id === pick) ?? null;
export const emote = (id) => v.emotes.find((e) => e.id === id)?.name ?? (id ? id.replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase()) : "No emote");

// One change after the other: each one starts from what the last one saved.
let queue = Promise.resolve(), saving = 0;
function put(change, done) {
  saving++;
  queue = queue.then(async () => {
    const set = structuredClone(v.set);
    change(set, set.cast.find((c) => c.id === set.now) ?? set.cast[0]);
    try { v = await call({ do: "save", set }); say("msg"); done?.(); } catch (e) { say("msg", e.message); }
    saving--;
    draw(true);
  });
  return queue;
}
const edit = (change) => { const id = pick; return put((_, c) => { const s = c.scenes.find((s) => s.id === id); if (s) change(s); }); };
const newest = () => { pick = Math.max(0, ...who().scenes.map((s) => s.id)); setTimeout(show); };
const load = async () => { v = await call(); draw(); };

/** Does it: speaks and sends the emote. */
export async function go(body, b) {
  if (b) b.disabled = true;
  // What was just typed is saved first.
  await queue;
  try { const r = await call(body); if (r.said) say("msg", r.said, !/No emote:|wasn't spoken/.test(r.said)); } catch (e) { say("msg", e.message); }
  if (b) b.disabled = !v.set.on && !["confirm", "dismiss", "order"].includes(body.do);
}

/** The card that waits for a yes, above every tab. */
function offer() {
  const o = v.offer, box = $("sc-offer");
  box.hidden = !o;
  if (!o) { box.replaceChildren(); return; }
  const yes = make("button", { type: "button", className: "tk-b yes", textContent: "Do it" }), no = make("button", { type: "button", className: "tk-b", textContent: "No" });
  yes.onclick = () => go({ do: "confirm" }, yes);
  no.onclick = () => go({ do: "dismiss" }, no);
  box.replaceChildren(make("p", {}, make("b", { textContent: o.name }), make("span", { textContent: o.why }), o.line ? make("em", { textContent: `“${o.line}”` }) : "", o.emote ? make("i", { textContent: `Emote: ${o.emote}` }) : ""),
    make("div", {}, yes, ...o.others.map((x) => { const b = make("button", { type: "button", className: "tk-b", textContent: x.name, title: x.line }); b.onclick = () => go({ do: "play", id: x.scene }, b); return b; }), no));
  clearTimeout(offTimer);
  offTimer = setTimeout(() => { if (v.offer?.id === o.id) { v.offer = null; offer(); } }, o.ms);
}

function cast() {
  $("sc-cast").replaceChildren(...v.set.cast.map((c) => {
    const b = make("button", { type: "button", className: `btn small${c.id === who().id ? " on" : ""}`, textContent: c.name });
    b.setAttribute("aria-pressed", String(c.id === who().id));
    b.onclick = () => { pick = null; put((s) => { s.now = c.id; }); };
    return b;
  }));
  for (const [id, k] of [["sc-name", "name"], ["sc-about", "about"]]) if (document.activeElement !== $(id)) $(id).value = who()[k];
  $("sc-gone").disabled = v.set.cast.length < 2;
  $("sc-all").disabled = !v.ai || !!writing;
  $("sc-all-how").textContent = writing || (v.ai ? "It writes four lines for every scene, from who your character is. Your own lines are replaced." : "");
  $("sc-no-ai").hidden = v.ai;
  for (const id of ["sc-words", "sc-type"]) $(id).disabled = !v.ai || !v.set.on;
  for (const [id, k] of [["sc-on", "on"], ["sc-offer-on", "offer"], ["sc-ship", "ship"], ["sc-voices", "voices"]]) $(id).checked = v.set[k];
  for (const id of ["sc-ship", "sc-voices"]) $(id).disabled = !v.set.offer;
  $("sc-key-note").textContent = v.key ? `Say “do it” or press ${pretty(v.key)} for yes, and “no” to close it.` : "Say “do it” for yes, and “no” to close it. For a key, set “Send the roleplay card” under Calls and keys.";
  const not = [!v.game && "The game isn't connected, so this is the usual list of emotes and none can be sent.", v.missing.length && `Your game doesn't offer: ${v.missing.map(emote).join(", ")}.`, !v.voice && "Your character has no voice yet. Download the voices on the Copilot page.", !v.listens && "To start scenes with your words, download a recogniser on the Copilot page."].filter(Boolean);
  $("sc-not").replaceChildren(...not.map((t) => make("li", { textContent: t })));
  $("sc-not").hidden = !not.length;
}

function list() {
  $("sc-list").replaceChildren(...who().scenes.map((s) => {
    const open = make("button", { type: "button", className: `sc-row${s.id === pick ? " on" : ""}` }, make("b", { textContent: s.name }), make("span", { textContent: s.say.length ? `“${s.say[0]}”` : "no words" }), make("i", { textContent: emote(s.emote) }), make("kbd", { textContent: s.key ? pretty(s.key) : "", hidden: !s.key }));
    open.setAttribute("aria-pressed", String(s.id === pick));
    open.onclick = () => { stopKey(); pick = s.id; draw(); show(); };
    const play = make("button", { type: "button", className: "tk-b small", textContent: "Do it", disabled: !v.set.on, title: v.set.on ? "Says a line and sends the emote now" : "Switch scenes on first" });
    play.setAttribute("aria-label", `Do “${s.name}” now`);
    play.onclick = () => go({ do: "play", id: s.id }, play);
    return make("li", {}, open, play);
  }));
}

/** On a narrow page the editor is below the list. */
function show() {
  const c = $("sc-edit").closest(".card");
  if (c.getBoundingClientRect().top > innerHeight * 0.6) c.scrollIntoView({ block: "start" });
}

/** Words as chips, with a field for more. */
function words(box, list, what, hint) {
  const chips = list.map((w) => {
    const b = make("button", { type: "button", className: "chip", textContent: `${w} ×`, title: "Take this out" });
    b.setAttribute("aria-label", `Take out “${w}”`);
    b.onclick = () => edit((s) => { s[what] = s[what].filter((x) => x !== w); });
    return b;
  });
  const i = make("input", { maxLength: 40, placeholder: hint, autocomplete: "off" }), add = make("button", { type: "submit", className: "btn small", textContent: "Add" }), f = make("form", { className: "sc-add" }, i, add);
  i.setAttribute("aria-label", what === "say" ? "More words of yours" : "More words of others");
  f.onsubmit = (e) => { e.preventDefault(); const t = i.value.trim(); if (t) { i.value = ""; edit((s) => { s[what].push(t); }); } };
  box.replaceChildren(...chips, f);
}

function editor(force) {
  const s = scene(), box = $("sc-edit");
  $("sc-pick").hidden = !!s;
  box.hidden = !s;
  if (!s) return;
  const busy = box.contains(document.activeElement) && ["INPUT", "TEXTAREA"].includes(document.activeElement.tagName) && box.dataset.id === `${who().id}.${s.id}`;
  box.dataset.id = `${who().id}.${s.id}`;
  $("sc-key").textContent = waiting ? "Press a key" : s.key ? pretty(s.key) : "Set key";
  $("sc-key").classList.toggle("wait", waiting);
  // Not while the player types in it, unless it was just saved.
  if (busy && !force) return;
  const at = busy ? document.activeElement : null;
  if (at !== $("sc-sname")) $("sc-sname").value = s.name;
  const typing = at?.closest(".sc-add")?.parentElement.id;
  words($("sc-say"), s.say, "say", "hold here");
  words($("sc-calls"), s.calls, "calls", "hold position");
  if (typing) $(typing).querySelector("input").focus();
  if (at !== $("sc-lines")) { $("sc-lines").value = s.lines.join("\n"); $("sc-lines").rows = Math.max(4, s.lines.length + 1); }
  $("sc-moment").replaceChildren(new Option("Nothing", ""), ...v.moments.map((m) => new Option(m.name, m.id)));
  $("sc-moment").value = s.moment;
  const e = $("sc-emote");
  e.replaceChildren(new Option("No emote", ""), ...v.emotes.map((x) => new Option(x.name, x.id)));
  if (s.emote && !v.emotes.some((x) => x.id === s.emote)) e.add(new Option(`${emote(s.emote)} (${v.missing.includes(s.emote) ? "not in your game" : "the nearest one is used"})`, s.emote));
  e.value = s.emote;
  $("sc-write").disabled = $("sc-what").disabled = !v.ai || !!writing;
  for (const id of ["sc-do", "sc-show"]) $(id).disabled = !v.set.on;
}
/** The commander's orders are kept with the scenes (orders.js). */
const also = [];
export const state = () => v, putSet = (change, done) => put((s) => change(s), done), onScenes = (f) => { also.push(f); if (v) f(); };
function draw(force = false) {
  if (!v) return;
  also.forEach((f) => f());
  offer();
  if (!on) return;
  cast(); list(); editor(force);
}

// ---------------------------------------------------------------- a key for the scene
function stopKey() { if (waiting) { waiting = false; radioApi("hold", { on: false }).catch(() => {}); } }
$("sc-key").onclick = () => { if (waiting) stopKey(); else { waiting = true; radioApi("hold", { on: true }).catch(() => {}); } editor(); };
addEventListener("keydown", (e) => {
  if (!waiting || e.key === "Tab" || e.key === "Enter" || e.key === " ") return;
  e.preventDefault();
  if (e.key === "Escape") { stopKey(); editor(); return; }
  const k = e.key === "Backspace" || e.key === "Delete" ? "" : combo(e);
  if (k === null || k === undefined || (k === "" && !["Backspace", "Delete"].includes(e.key))) return;
  stopKey();
  edit((s) => { s.key = k; });
}, true);

// ---------------------------------------------------------------- the editor
$("sc-sname").onchange = (e) => { const t = e.target.value; edit((s) => { s.name = t; }); };
$("sc-lines").onchange = (e) => { const l = e.target.value.split("\n"); edit((s) => { s.lines = l; }); };
$("sc-moment").onchange = (e) => { const t = e.target.value; edit((s) => { s.moment = t; }); };
$("sc-emote").onchange = (e) => { const t = e.target.value; edit((s) => { s.emote = t; }); };
$("sc-do").onclick = (e) => go({ do: "play", id: pick }, e.target);
$("sc-show").onclick = (e) => go({ do: "show", id: pick }, e.target);
$("sc-copy").onclick = () => { const s = structuredClone(scene()); put((_, c) => c.scenes.push({ ...s, id: 0, name: `${s.name} 2`.slice(-30), key: "", say: [], calls: [], moment: "" }), newest); };
$("sc-del").onclick = async () => { const s = scene(); if (await ask(`Delete the scene “${s.name}”?`, { ok: "Delete", danger: true })) { pick = null; put((_, c) => { c.scenes = c.scenes.filter((x) => x.id !== s.id); }); } };
$("sc-new").onclick = async () => {
  const name = (await askText("What is the scene called?", "", { ok: "Add" }))?.trim();
  // A scene can't be empty: it starts with a line to change.
  if (name) put((_, c) => c.scenes.push({ id: 0, name, lines: [name] }), newest);
};
/** Four lines and an emote from the AI, for this scene. */
const write = (s, what = "") => call({ do: "write", who: who().name, about: who().about, scene: s.name, what: what || (s.calls.length ? `Somebody said “${s.calls[0]}”.` : "") });
$("sc-write").onclick = async () => {
  const s = scene(), id = who().id, had = s.emote;
  writing = "The AI is writing…"; draw();
  $("sc-write-how").textContent = writing;
  try {
    const r = await write(s, $("sc-what").value.trim());
    if (who().id === id) await put((_, c) => { const x = c.scenes.find((x) => x.id === s.id); if (x) { x.lines = r.lines; if (r.emote) x.emote = r.emote; } });
    $("sc-write-how").textContent = r.emote && r.emote !== had ? `It picked the emote “${emote(r.emote)}”. Change what doesn't fit.` : "Change what doesn't fit.";
  } catch (e) { $("sc-write-how").textContent = e.message; }
  writing = ""; draw(true);
};

// ---------------------------------------------------------------- the characters
$("sc-name").onchange = (e) => { const t = e.target.value; put((_, c) => { c.name = t; }); };
$("sc-about").onchange = (e) => { const t = e.target.value; put((_, c) => { c.about = t; }); };
for (const [id, k] of [["sc-on", "on"], ["sc-offer-on", "offer"], ["sc-ship", "ship"], ["sc-voices", "voices"]]) $(id).onchange = (e) => { const t = e.target.checked; put((s) => { s[k] = t; }); };
$("sc-add").onclick = async () => {
  const name = (await askText("What is your new character called?", "", { ok: "Create" }))?.trim();
  if (!name) return;
  pick = null;
  // The scenes of the one that is played, to change or to have rewritten. Their keys may be the same.
  await put((s, c) => { const id = Math.max(...s.cast.map((x) => x.id)) + 1; s.cast.push({ id, name, about: "", scenes: structuredClone(c.scenes) }); s.now = id; }, () => $("sc-about").focus());
};
$("sc-gone").onclick = async () => { const c = who(); if (await ask(`Delete ${c.name} and all ${c.scenes.length} scenes?`, { ok: "Delete", danger: true })) { pick = null; put((s) => { s.cast = s.cast.filter((x) => x.id !== c.id); }); } };
$("sc-all").onclick = async () => {
  const c = who(), n = c.scenes.length;
  if (!c.about.trim()) { say("msg", "Describe your character first."); $("sc-about").focus(); return; }
  if (!await ask(`Write new lines for all ${n} scenes of ${c.name}? The lines there now are replaced. Words, keys and emotes stay.`, { ok: "Write them" })) return;
  let bad = 0;
  for (const [i, s] of c.scenes.entries()) {
    writing = `Writing ${i + 1} of ${n}: ${s.name}…`; draw();
    try {
      const r = await write(s);
      // The player may have switched to another character meanwhile.
      await put((set) => { const x = set.cast.find((x) => x.id === c.id)?.scenes.find((x) => x.id === s.id); if (x) x.lines = r.lines; });
    } catch (e) { bad++; if (bad > 2) { say("msg", e.message); break; } }
  }
  writing = ""; draw(true);
  if (bad < 3) say("msg", bad ? `Done, but ${bad} kept their old lines.` : `${c.name} has new lines for every scene.`, true);
};
$("sc-typed").onsubmit = async (e) => {
  e.preventDefault();
  const words = $("sc-words").value.trim();
  if (!words) return;
  $("sc-type").disabled = true; $("sc-type-how").textContent = "Thinking how they would say it…";
  try { await call({ do: "type", words }); $("sc-words").value = ""; $("sc-type-how").textContent = "See the card at the top. It goes out when you say yes."; } catch (x) { $("sc-type-how").textContent = x.message; }
  draw();
};

es.addEventListener("roleplay", (e) => {
  const c = JSON.parse(e.data);
  if (!v) return;
  // Any other card takes this one's place.
  if (c.call === "scene") v.offer = c; else if (c.close || c.line) v.offer = null; else return;
  offer();
});
es.addEventListener("scenes", () => { if (!saving) call().then((n) => { v = n; draw(); }).catch(() => {}); });
export const showScenes = (x) => { on = x; if (!x) stopKey(); load().catch((e) => say("msg", e.message)); };
load().catch(() => {});
