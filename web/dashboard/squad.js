// The Dashboard's Squad panel: who is there, who needs support and who comes, and the quick calls of the Squad page.
// Everything here comes from what players typed, picked, pressed or said, never from the game.
import { cap, pretty } from "../keys.js";

const SET = "scdash.dash.squadSet.v1", SAY = { coming: "On the way", hold: "Hold on", no: "Can't come" };
const SETS = [["fight", "Fight"], ["flight", "Flight"], ["roleplay", "Roleplay"], ["own", "My own"]];
const low = (t) => (t ?? "").trim().toLowerCase();
const make = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
const list = (l) => l.length < 2 ? l.join("") : `${l.slice(0, -1).join(", ")} and ${l.at(-1)}`;

export const SQUAD_BODY = `<div class="ds">
  <ul class="ds-knock" id="ds-knock" role="status" hidden></ul>
  <div class="ds-call" id="ds-call" hidden><b id="ds-head"></b><p id="ds-sub"></p><div class="ds-acts" id="ds-acts"></div></div>
  <div class="ds-who"><p class="sub" id="d-squad-role">Not in a squad session.</p><ul class="d-squad" id="d-squad"></ul></div>
  <div class="ds-quick"><div class="ds-sets" id="ds-sets" role="group" aria-label="Quick calls"></div><div class="ds-tiles" id="ds-tiles"></div></div>
  <form class="ds-say" id="ds-say"><input id="ds-words" type="text" maxlength="160" autocomplete="off" aria-label="Your character says"><button type="submit" id="ds-go">Say it</button><button type="submit" id="ds-sup" class="ask"></button></form>
  <p class="sub ds-msg" id="ds-msg" role="status" hidden></p>
</div>`;

export function mountSquad(es) {
  const $ = (id) => document.getElementById(id);
  let v = null, room = null, squad = null, set = localStorage.getItem(SET) ?? "fight", busy = false, soon = 0, fade = 0, queue = Promise.resolve();
  const drawn = {};
  /** Draws a part anew only when it changed, so that a click never hits a button that is being replaced. */
  const part = (id, key, f) => { const k = JSON.stringify(key); if (drawn[id] !== k) { drawn[id] = k; $(id).replaceChildren(...f()); } };
  const setText = (e, t) => { if (e.textContent !== t) e.textContent = t; };
  const note = (text = "") => { const m = $("ds-msg"); m.textContent = text; m.hidden = !text; clearTimeout(fade); if (text) fade = setTimeout(note, 7000); };

  async function api(path, body) {
    const r = await fetch(`/api/${path}`, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
    const d = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(d.error || `Error ${r.status}`);
    return d;
  }
  const load = () => queue = queue.then(async () => {
    try { [v, room, squad] = await Promise.all([api("radio"), api("command"), api("squad")]); draw(); } catch { /* restarting */ }
  });
  const later = () => { clearTimeout(soon); soon = setTimeout(load, 120); };
  async function run(f, done = "") {
    if (busy) return;
    busy = true;
    try { const r = await f(); note(typeof done === "function" ? done(r) : done); } catch (e) { note(e.message); }
    busy = false;
    load();
  }

  function model() {
    const inSquad = room.role !== "none" && room.ready && room.me, me = inSquad ? room.me : "me", mine = v.settings.callsign || "Pilot";
    const pilots = inSquad ? room.pilots.filter((p) => p.app || p.voice) : [];
    const calls = inSquad ? room.calls.map((c) => ({ ...c, mine: c.who === me, answers: c.answers.map((a) => ({ ...a, me: a.who === me })) })) : [];
    for (const h of v.hails.hails) if (!calls.some((c) => c.id === h.id && !h.test) && (!inSquad || h.test)) calls.push(h);
    const open = calls.filter((c) => !c.done), my = (c) => c.answers.findLast((a) => a.me)?.what;
    const c = open.find((c) => c.mine) ?? open.find((c) => my(c) === "coming") ?? open.at(-1);
    return { inSquad, me, mine, pilots, open, c, my: c && my(c), line: inSquad ? room.line : null, station: (inSquad && room.station) || v.place.speaks };
  }

  function callPart(m) {
    const { c, line, my } = m, k = v.settings.hails, box = $("ds-call");
    const ask = v.hails.askSpot;
    box.hidden = !c && !line && !ask;
    if (box.hidden) return;
    const b = (text, key, cls, f, on) => { const e = make("button", { type: "button", className: `${cls}${on ? " on" : ""}` }, make("span", { textContent: text })); if (key) e.append(make("kbd", { textContent: cap(key), title: pretty(key) })); if (on != null) e.setAttribute("aria-pressed", String(on)); e.onclick = f; return e; };
    const askKeys = ask?.keys && !line;
    const asks = ask && (!line || line.yes) ? () => [b("Send my position", askKeys ? k.coming : "", "yes", () => run(() => api("radio/hail", { do: "position", on: true }))), b("Don't send", askKeys ? k.no : "", "no", () => run(() => api("radio/hail", { do: "position", on: false })))] : null;
    if (asks) {
      box.dataset.is = "ask";
      setText($("ds-head"), "Send your position to those who come?");
      setText($("ds-sub"), "");
      part("ds-acts", ["position", askKeys, k], asks);
      return;
    }
    if (line) {
      box.dataset.is = "dir";
      setText($("ds-head"), line.on ? `You talk directly with ${line.with}` : line.yes ? `Waiting for ${line.with} to accept` : line.asks ? `${line.with} wants to talk with you directly` : `${m.station} connects you with ${line.with}`);
      setText($("ds-sub"), !line.on ? "" : v.callMic === "open" ? "Your microphone is open, just talk." : `Your microphone is muted${v.settings.talkKey ? `, hold ${pretty(v.settings.talkKey)} to talk` : ""}.`);
      const mic = b(v.callMic === "open" ? "Mute my microphone" : "Open my microphone", "", "", () => run(() => api("radio/call-mic", { on: v.callMic !== "open" })));
      const go = (yes) => () => run(() => api("command/line", { call: line.n, yes }));
      part("ds-acts", [line, k, v.callMic, v.desktop], () => line.yes ? [...(line.on && v.desktop ? [mic] : []), b(line.on ? "End the direct call" : "Cancel", k.direct, "", go(false))] : [b("Accept", k.coming, "yes", go(true)), b("Not now", k.no, "no", go(false))]);
      return;
    }
    const by = (w) => c.answers.filter((a) => a.what === w).map((a) => a.me ? "you" : a.name), come = by("coming"), hold = by("hold"), no = by("no"), are = (l, one, many) => l.length > 1 || l[0] === "you" ? many : one;
    box.dataset.is = come.length ? "ok" : "ask";
    setText($("ds-head"), c.mine ? come.length ? `${come.length} ${come.length > 1 ? "are" : "is"} on the way to you` : "Your squad has heard you" : `${c.name}${c.on ? ` near ${c.on}` : ""} needs support`);
    const parts = [come.length && `${list(come)} ${are(come, "comes", "come")}`, hold.length && `${list(hold)} ${are(hold, "asks", "ask")} to hold on`, no.length && `${list(no)} can't come`].filter(Boolean).join(", ");
    setText($("ds-sub"), [c.words && `“${c.words}”.`, parts ? `${parts[0].toUpperCase()}${parts.slice(1)}.` : "Nobody has answered yet.", m.open.length > 1 && `${m.open.length - 1} more open.`].filter(Boolean).join(" "));
    part("ds-acts", [c.id, c.mine, c.test, my, k], () => [
      ...(!c.mine || c.test ? [["coming", "On my way", "yes"], ["hold", "Hold on", "hold"], ["no", "Can't come", "no"]].map(([a, t, cls]) => b(t, k[a], cls, () => run(() => api("radio/hail", { do: "answer", id: c.id, answer: a })), my === a)) : []),
      ...(c.mine ? [b("I no longer need support", "", "", () => run(() => api("radio/hail", { do: "over" })))] : [])]);
  }

  /** The host lets people in from here too. */
  function knockPart() {
    const waiting = squad.door?.waiting ?? [];
    $("ds-knock").hidden = !waiting.length;
    part("ds-knock", waiting.map((w) => [w.id, w.handle]), () => waiting.map((w) => make("li", {}, make("span", { textContent: `${w.handle} wants to join your squad` }),
      ...[["Let in", true], ["No", false]].map(([textContent, yes]) => { const b = make("button", { type: "button", textContent }); b.onclick = () => run(() => api("squad/admit", { id: w.id, yes })); return b; }))));
  }

  function whoPart(m) {
    const role = $("d-squad-role");
    setText(role, squad.role === "none" ? "Not in a squad session." : squad.role === "host" ? `Hosting, code ${squad.code}` : `Member of ${squad.name || "a squad"}`);
    const state = (p) => {
      const a = m.c?.answers.findLast((a) => a.who === p.id)?.what, x = squad.members?.find((x) => low(x.handle) === low(p.name));
      if (m.open.some((c) => c.who === p.id)) return ["ask", "Needs support"];
      if (a) return [a, SAY[a]];
      if (x?.condition && x.condition !== "OK") return ["ask", x.condition];
      return ["", p.away ? "Away" : x?.activity || (p.app ? "" : "On Discord")];
    };
    const rows = m.inSquad ? m.pilots.map((p) => [`${p.name}${p.id === m.me ? " (you)" : ""}`, ...state(p)])
      : (squad.members ?? []).map((x) => [x.handle, x.condition && x.condition !== "OK" ? "ask" : "", [x.activity, x.condition !== "OK" && x.condition].filter(Boolean).join(", ")]);
    part("d-squad", [rows, squad.role], () => rows.length ? rows.map(([name, k, t]) => make("li", { className: k }, make("b", { textContent: name }), ...(t ? [make("span", { textContent: t })] : [])))
      : squad.role === "none" ? [make("li", { className: "link" }, make("a", { href: "/org/#setup", textContent: "Host or join a squad" }))] : []);
  }

  function quickPart() {
    const s = v.settings, group = (c) => v.kinds.find((k) => k.id === c.kind)?.group ?? "own", shown = s.calls.filter((c) => !c.hidden && c.kind !== "support");
    const sets = SETS.filter(([g]) => shown.some((c) => group(c) === g));
    if (!sets.some(([g]) => g === set)) set = sets[0]?.[0] ?? "fight";
    part("ds-sets", [set, sets], () => sets.length < 2 ? [] : sets.map(([id, name]) => { const b = make("button", { type: "button", className: id === set ? "on" : "", ariaPressed: String(id === set), textContent: name }); b.onclick = () => { set = id; localStorage.setItem(SET, id); quickPart(); }; return b; }));
    const here = [...shown.filter((c) => group(c) === set), ...(set === "own" ? [] : shown.filter((c) => group(c) === "answers" && c.kind !== "omw"))];
    part("ds-tiles", here.map((c) => [c.id, c.name, c.key]), () => here.length ? here.map((c) => { const b = make("button", { type: "button", title: c.key ? `${c.name}: ${pretty(c.key)}` : c.name }, make("span", { textContent: c.name }), ...(c.key ? [make("kbd", { textContent: cap(c.key) })] : [])); b.onclick = () => run(() => api("radio/press", { id: c.id }), (r) => `Said: ${r.said ?? c.name}`); return b; })
      : [make("a", { href: "/org/", textContent: "Pick your quick calls on the Squad page" })]);
  }

  function draw() {
    const m = model(), s = v.settings, app = s.out === "app" || s.out === "both";
    knockPart();
    callPart(m);
    whoPart(m);
    quickPart();
    const to = m.line?.on ? m.line.with : s.out === "me" ? "you alone" : !app ? "Discord" : v.only ? m.station : "everybody";
    $("ds-words").placeholder = `Your character says it to ${to}`;
    $("ds-say").hidden = !!m.line && !m.line.on;
    const key = s.calls.find((c) => c.kind === "support" && c.key)?.key ?? "";
    $("ds-sup").hidden = !!m.line || m.open.some((c) => c.mine);
    part("ds-sup", key, () => [make("span", { textContent: "I need support" }), ...(key ? [make("kbd", { textContent: cap(key), title: pretty(key) })] : [])]);
  }

  $("ds-say").onsubmit = (e) => {
    e.preventDefault();
    const i = $("ds-words"), words = i.value.trim(), support = e.submitter === $("ds-sup");
    if (busy || (!words && !support)) return i.focus();
    if (words) note("Your character gets ready to say it…");
    run(() => api("radio/say", { words, do: support ? "support" : "" }), (r) => { if (i.value.trim() === words) i.value = ""; return r.said ? `Said: ${r.said}` : "Your call for support is out, in writing."; });
  };
  for (const k of ["radio", "command", "hail"]) es.addEventListener(k, later);
  load();
  return { load, busy: () => !!squad && squad.role !== "none", summary: () => [!$("ds-knock").hidden ? "Somebody wants to join" : $("ds-call").hidden ? $("d-squad-role").textContent : $("ds-head").textContent] };
}
