// Squad calls over the game, in one small card: a direct call with one squadmate, else the open calls for
// support with who comes and the keys to answer, else the player's quick calls while they hold their talk key.
import { dist } from "../navview.js";
import { VoiceWave } from "../wave.js";
import { cap } from "../keys.js";
import { discord } from "../discord.js";

const SAY = { coming: "is on the way", hold: "asks you to hold on", no: "can't come" };
const low = (t) => (t ?? "").trim().toLowerCase();
const initials = (n) => { const w = n.trim().split(/\s+/); return (w.length > 1 ? [...w[0]][0] + [...w[1]][0] : [...n].slice(0, 2).join("")).toUpperCase(); };

/** `keys`: when the quick calls show: "" while the talk key is held, "1" always, "0" never. */
export async function mountSquad({ el, root, stream, keys: when, preview, still, gap }) {
  const box = el("div", "hl"), hails = el("div", "hl"), one = el("div", "hl-card dir"), quick = el("div", "hl-card quick");
  box.append(one, quick, hails);
  root.append(box);
  let now = null, room = null, nav = null, set = null, back = null, was = "", talk = false, talkOff = 0;

  const line = (c, cls, t) => { if (t) c.append(el("p", cls, t)); };
  /** Keys with what they do. Without a key it isn't shown: over the game there is nothing to click. */
  const row = (c, l) => {
    const r = el("div", "hl-keys");
    for (const [key, text, cls = ""] of l) if (key) { const s = el("span", cls); s.append(el("kbd", "", cap(key)), text); r.append(s); }
    if (r.children.length) c.append(r);
    return r.children.length;
  };
  const hex = (name, cls, x, y, big) => { const e = el("i", `hl-hex ${cls}${big ? " big" : ""}`, initials(name)); e.style.left = `${x}%`; e.style.top = `${y}%`; return e; };
  /** Who asks in the middle, who comes close by and joined to it, the others further out. */
  const ring = (h) => {
    const call = !h.test && room?.calls?.find((c) => c.id === h.id), pilots = call ? room.pilots.filter((p) => (p.app || p.voice) && p.id !== call.who) : [];
    const what = new Map(h.answers.map((a) => [low(a.name), [a.name, a.what]]));
    for (const p of pilots) if (!what.has(low(p.name))) what.set(low(p.name), [p.name, p.id === room.me && h.my ? h.my : "none"]);
    const all = [...what.values()].slice(0, 12);
    if (!all.length) return null;
    const r = el("div", "hl-ring"), come = all.filter((a) => a[1] === "coming"), rest = all.filter((a) => a[1] !== "coming"), links = [];
    const put = (l, rx, ry, from) => l.forEach(([name, k], i) => {
      const a = (from + i * 360 / l.length) * Math.PI / 180, x = 50 + rx * Math.cos(a), y = 50 - ry * Math.sin(a);
      if (k === "coming" || k === "hold") links.push(`<line class="${k}" x1="${x}" y1="${y}" x2="50" y2="50"/>`);
      r.append(hex(name, k, x, y));
      if (pilots.some((q) => !q.app && low(q.name) === low(name))) { const d = discord(); Object.assign(d.style, { position: "absolute", left: `${x}%`, top: `${y}%`, transform: "translate(-50%, 20px)", fontSize: "11px", padding: "0 4px", background: "#01070dcc" }); r.append(d); }
    });
    put(come, 26, 27, 200); put(rest, 44, 40, 65);
    r.insertAdjacentHTML("afterbegin", `<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><ellipse cx="50" cy="50" rx="44" ry="40"/><ellipse class="in" cx="50" cy="50" rx="26" ry="27"/>${links.join("")}</svg>`);
    r.append(hex(h.mine && call ? room.pilots.find((p) => p.id === room.me)?.name ?? h.name : h.name, "ask", 50, 50, true));
    return r;
  };
  /** Whom the player can talk with directly now: who comes to them, or whom they come to. */
  const partner = (h) => {
    if (h.test || h.done || !now.keys.direct || !room?.connects || room.line) return null;
    const c = room.calls?.find((c) => c.id === h.id), id = h.mine ? c?.answers.findLast((a) => a.what === "coming" && a.who !== room.me)?.who : h.my === "coming" ? c?.who : null;
    return id && !(room.pairs ?? []).some((p) => p.includes(id)) ? room.pilots.find((p) => p.id === id && p.app)?.name : null;
  };
  const card = (h, first) => {
    const { keys, station } = now, c = el("div", `hl-card${h.mine ? " mine" : ""}${h.done ? " done" : ""}`), p = (cls, t) => line(c, cls, t);
    const g = nav?.guidance, far = g && g.target === `${h.name} needs support` && !g.frames_differ ? dist(g.distance_m) : null;
    p("hl-top", h.test && h.mine ? "Test: your call" : h.test ? "Test: support requested" : h.mine ? "Your call for support" : h.done ? "Call for support" : h.my === "coming" ? "You're on the way" : "Support requested");
    const on = (name) => !h.test && room?.pilots?.some((x) => !x.app && x.voice && low(x.name) === low(name));
    if (!h.mine) { p("hl-name", h.name); if (on(h.name)) c.append(discord()); }
    if (!h.done) p("hl-words", h.words);
    const r = !h.done && first && ring(h);
    if (r) c.append(r);
    if (h.done) p("hl-note", { over: h.mine ? "Call ended." : "No longer needs support.", nobody: h.mine ? "Nobody can come right now." : "Nobody could come.", gone: "The call is over." }[h.done]);
    else if (h.mine) {
      for (const a of h.answers) { p(`hl-who ${a.what}`, `${a.name} ${SAY[a.what]}`); if (on(a.name)) c.lastChild.append(" ", discord()); }
      if (!h.answers.length) p("hl-note", "Waiting for an answer…");
      if (now.askSpot) p("hl-name", "Send your position?");
      else p("hl-note", h.spot ? "Position sent to those who come" : keys.spot ? "Type /showlocation in chat to show them where you are" : "");
    } else if (h.my === "coming") p("hl-note", h.where ? (far ? `${far} away. It's your waypoint.` : "Their position is your waypoint.") : "No position from them yet");
    else if (h.my === "hold") p("hl-note", "You asked them to hold on");
    const other = partner(h), direct = other ? [[keys.direct, `Talk to ${other}`, "dir"]] : [];
    if (!h.mine && !h.done && h.my !== "coming") {
      if (!row(c, [...[["coming", "On my way"], ["hold", "Hold on"], ["no", "Can't come"]].filter(([k]) => k !== h.my).map(([k, t]) => [keys[k], t, k]), ...direct])) p("hl-note", `Say “${station}, on my way” or “${station}, hold on”`);
    } else if (h.mine && !h.done && now.askSpot) {
      const a = now.askSpot.keys;
      if (!(a && row(c, [[keys.coming, "Send it", "coming"], [keys.no, "Don't send", "no"]]))) p("hl-note", "Say “send my position” or “don't send”");
    } else row(c, direct);
    return c;
  };

  // The direct call. Its wave moves only while one of the two speaks.
  let wave = null, waveOff = 0;
  const loud = (level) => {
    if (!wave || !room?.line?.on) return;
    wave.start(); wave.speakNow(level);
    clearTimeout(waveOff);
    waveOff = setTimeout(() => { wave?.speakNow(0); waveOff = setTimeout(() => wave?.stop(), 900); }, 600);
  };
  const call = () => {
    const l = room.line, { keys } = now, me = room.pilots?.find((p) => p.id === room.me)?.name ?? "You";
    wave?.stop(); wave = null;
    one.replaceChildren();
    line(one, "hl-top", l.on ? "Direct call" : l.yes ? `Waiting for ${l.with}` : l.asks ? `${l.with} wants to talk with you` : `${now.station} connects you with ${l.with}`);
    if (l.on) line(one, "hl-name", l.with);
    const r = el("div", "hl-two"), mid = el("div", "hl-wave");
    r.append(hex(me, "dir", 14, 50, true), mid, hex(l.with, l.on ? "dir" : "none", 86, 50, true));
    one.append(r);
    if (l.on) { wave = new VoiceWave(mid, { width: 200, height: 64, color: "#ffcf7d", gap }); wave.start(); setTimeout(() => wave?.say || wave?.stop(), 400); }
    if (l.on && set?.callMic) line(one, "hl-note", set.callMic === "open" ? "Your microphone is open" : "Your microphone is muted");
    line(one, "hl-note", l.on ? (room.overheard ? "The others hear scraps of it, far away." : "Only the two of you hear this.") : l.yes ? "" : set?.settings.app.open_mic ? "It starts when both accept, and then your microphone is open." : "It starts when both accept.");
    if (now.askSpot) line(one, "hl-note", "Send your position to those who come? Answer on Talk.");
    row(one, l.on ? [...(set?.callMic === "open" ? [] : [[set?.settings.talkKey, "Hold to talk"]]), [keys.direct, "End the call", "no"]] : l.yes ? [[keys.direct, "Cancel", "no"]] : [[keys.coming || keys.direct, "Accept", "coming"], [keys.no, "Not now", "no"]]);
  };
  const calls = () => {
    const s = set?.settings, group = (c) => set.kinds.find((k) => k.id === c.kind)?.group;
    quick.replaceChildren();
    return !!s && row(quick, s.calls.filter((c) => c.key && !c.hidden).slice(0, 10).map((c) => [c.key, c.name, ["support", "medic"].includes(c.kind) ? "ask" : { answers: "coming", roleplay: "rp" }[group(c)] ?? ""])) > 0;
  };
  const draw = () => {
    if (!now) return;
    // Whoever can't come isn't asked any more.
    const l = (now.hails ?? []).flatMap((h) => h.test ? [h, { ...h, mine: false }] : [h]).filter((h) => h.mine || h.my !== "no").slice(-3).reverse(), direct = !!room?.line;
    const list = direct ? [] : l, keys = !direct && !list.length && when !== "0" && (when === "1" || talk);
    const key = JSON.stringify([list.map((h) => ({ ...h, where: h.where?.n })), now.keys, now.askSpot, nav?.guidance?.target, Math.round((nav?.guidance?.distance_m ?? 0) / 10), direct && [room.line, room.overheard], keys && set?.settings.calls, list.length && [room?.calls, room?.pairs, room?.pilots?.map((p) => [p.name, p.app, p.voice])]]);
    if (key === was) return;
    was = key;
    if (direct) call(); else { wave?.stop(); wave = null; }
    one.hidden = !direct;
    quick.hidden = !(keys && calls());
    hails.replaceChildren(...list.map((h, i) => card(h, !i)));
    box.classList.toggle("on", direct || !quick.hidden || !!list.length);
  };

  const EXAMPLE = { id: 1, name: "Viper", words: "Engine is dead, I'm on Daymar", mine: false, my: null, spot: true, answers: [], done: null };
  const names = ["You", "Viper", "Raven", "Doc", "Nomad"], ROOM = (answers, more = {}) => ({ me: 0, connects: true, overheard: true, line: null, pairs: [], pilots: names.map((name, id) => ({ id, name, app: true })), calls: [{ id: 1, who: 1, answers }, { id: 2, who: 0, answers }], ...more });
  const show = (v) => {
    clearTimeout(back);
    if (!v.demo) { now = v; draw(); return; }
    const real = [now, room];
    [now, room] = [{ ...v, hails: [{ ...EXAMPLE, answers: [{ name: "Raven", what: "coming" }] }] }, ROOM([])]; draw();
    back = setTimeout(() => { [now, room] = real; back = null; draw(); }, 8000);
  };
  const get = (p) => fetch(p).then((r) => r.ok ? r.json() : null).catch(() => null);
  const load = async () => { set = await get("/api/radio") ?? set; };
  if (preview) {
    await load();
    const k = set?.hails ?? { keys: {}, station: "Command" }, keys = { ...k.keys, coming: k.keys.coming || "Numpad7", hold: k.keys.hold || "Numpad8", no: k.keys.no || "Numpad9", direct: k.keys.direct || "NumpadAdd" };
    const answers = [{ name: "Raven", what: "coming" }, { name: "Doc", what: "coming" }, { name: "Nomad", what: "hold" }], who = answers.map((a) => ({ ...a, who: names.indexOf(a.name) }));
    const looks = [
      [[{ ...EXAMPLE, answers }], ROOM(who)],
      [[{ ...EXAMPLE, my: "coming", where: { n: 1 }, answers: answers.slice(2) }], ROOM(who.slice(2))],
      [[{ ...EXAMPLE, id: 2, name: "You", mine: true, words: "", spot: false, answers }], ROOM(who)],
      [[], ROOM([], { line: { n: 1, with: "Viper", on: true, yes: true } })],
    ];
    let i = 0;
    const next = () => { now = { station: k.station, keys, hails: looks[i][0] }; room = looks[i][1]; i = (i + 1) % looks.length; draw(); };
    next();
    if (!still) { setInterval(next, 4000); setInterval(() => { if (room.line) loud(.2 + Math.random() * .6); }, 300); }
    return;
  }
  stream({
    hail: (v) => { show(v); if (!v.demo) load().then(draw); },
    nav: (d) => { nav = d; draw(); },
    command: (d) => { room = d; draw(); },
    radio_live: (m) => { if (m.on) loud(m.level ?? .4); },
    radio_talk: (m) => {
      if (m.phase === "level") { loud(m.level); return; }
      const held = ["opening", "open"].includes(m.phase);
      clearTimeout(talkOff);
      if (held && !talk) { talk = true; load().then(draw); } else if (!held) talkOff = setTimeout(() => { talk = false; draw(); }, 2500);
    },
  });
  [nav, room] = await Promise.all([get("/api/nav"), get("/api/command"), load()]);
  if (set && !now) show(set.hails);
  // Keys and calls that were changed on the Squad page, and a call that ended while this page slept.
  setInterval(async () => { const r = await get("/api/command"); if (r && !back) room = r; if (when === "1") await load(); draw(); }, 15_000);
}
