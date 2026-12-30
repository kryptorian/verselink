// Squad radio (experimental): the player's calls, their voice, and their Discord bot.
// Nothing on this page reads the game.
import { combo } from "/keys.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);
const make = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
let v = null, about = null, channels = null, waiting = null;

async function api(action, body) {
  const r = await fetch(action ? `/api/radio/${action}` : "/api/radio", body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  if (r.headers.get("content-type") === "audio/wav") return r.blob();
  const d = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(d.error || `Error ${r.status}`);
  return d;
}
const say = (id, text = "", good = false) => { $(id).textContent = text; $(id).classList.toggle("good", good); };

// One change after the other: each starts from what the last one saved.
let queue = Promise.resolve(), refused = "";
function put(change, box = "msg") {
  queue = queue.then(async () => {
    const s = structuredClone(v.settings);
    change(s);
    try { v = await api("save", { settings: s }); say(box); refused = ""; } catch (e) { say(box, e.message); refused = box === "en-msg" ? e.message : ""; }
    render();
  });
  return queue;
}
const putCall = (id, change) => put((s) => { const c = s.calls.find((c) => c.id === id); if (c) change(c); });

function route() {
  const s = v.settings, on = v.bot?.phase === "on";
  if (s.out === "me") return v.desktop ? "Only you hear your calls, on this PC." : "Only you hear your calls. Keys and sound need the VerseLink program, not a browser.";
  if (s.out === "mic") {
    if (!v.mic) return "Speaking through your own Discord microphone works in the VerseLink program on Windows.";
    if (v.mic.phase === "on") return "Your calls go out through your own Discord microphone.";
    return v.mic.phase === "error" ? `Calls can't go out: ${v.mic.error}` : "Your virtual microphone is off. Switch it on in “Your voice on Discord”.";
  }
  if (s.out === "app") return v.inApp.no ?? "Everybody in your squad session hears your calls in VerseLink. This needs no Discord.";
  if (on) return "Your bot says your calls in the voice channel.";
  if (v.squad.role === "member" && !v.bot) return v.squad.radio ? "Your calls go to the bot of your squad's host." : "The host of your squad session hasn't opened their bot yet.";
  return "Your bot isn't in a voice channel yet, so calls go nowhere. Set it up on the right, or join the squad session of a friend who has one.";
}

// Where the station's answers are heard now.
function stationRoute() {
  const s = v.settings, on = v.bot?.phase === "on";
  if (!s.station.on) return "";
  if (s.out === "me") return "Only you hear it, on this PC.";
  if (s.out === "app") return v.squad.role === "member" ? "The station of your squad's host answers, if it is on." : v.inApp.no ?? "Everybody in your squad session hears it in VerseLink.";
  if (on) return "Your bot answers in the voice channel.";
  if (v.squad.role === "host" && !v.bot && !v.inApp.no) return "It speaks to your squad in VerseLink.";
  if (v.squad.role === "member" && !v.bot && (s.out === "squad" ? v.squad.radio : v.squad.station)) return "The bot of your squad's host answers, if its station is on.";
  return "It speaks through your bot. Let the bot join your voice channel, or nobody answers.";
}

const phaseNow = () => v.bot?.phase ?? "off";
function earsText() {
  const e = v.ears ?? {};
  if (!v.settings.station.listen) return "";
  if (v.earsNeed) return v.earsNeed;
  if (e.phase === "error") return e.error;
  if (phaseNow() !== "on") return "It listens once your bot joins the voice channel. The bot tells everybody there first.";
  if (e.phase !== "on") return "It tells the people in the channel that it listens, and hears nobody until then.";
  const out = e.out ? ` ${e.out} asked not to be heard.` : "";
  const small = v.recogniser === "moonshine" ? " Moonshine often misses the name. Parakeet or Nemotron on the Copilot page hear it better." : "";
  return `It hears ${e.hears === 1 ? "1 person" : `${e.hears} people`} in the channel.${out}${small}`;
}

// Whose sound comes, as one short line each, and what to do if it doesn't.
const SOUND = {
  quiet: ["", "No sound from them right now"],
  coming: ["on", "Sound is coming"],
  speaking: ["on", "Speaking"],
  faint: ["bad", "Sound is coming, but too quiet for words. They could turn their microphone up in Discord."],
  transport: ["bad", "Sound is coming, but the connection to Discord garbles it. Let the bot leave and join again."],
  nobody: ["bad", "Sound is coming, but the bot can't open it. It joins again by itself if that lasts."],
  nokeys: ["bad", "Sound is coming, but Discord hasn't given the bot the keys for it yet. It joins again by itself if that lasts."],
  wrongkey: ["bad", "Sound is coming, but the bot's key for it doesn't fit. It joins again by itself if that lasts."],
};
function person(p) {
  const [look, text] = p.out ? ["", "Asked not to be heard"]
    : p.sound === "quiet" && p.muted ? ["bad", "Their microphone is off in Discord"]
    : !p.told && ["coming", "speaking", "faint"].includes(p.sound) ? ["bad", "Speaking, but the bot hasn't told them yet that it listens"]
    : p.busy ? ["on", "Understanding what they said…"] : SOUND[p.sound];
  const li = make("li", { className: look }, make("i"), make("span", { textContent: p.name }), make("small", { textContent: text }));
  if (p.key) {
    const b = make("button", { type: "button", className: "btn small", textContent: "Listen again", ariaLabel: `Listen to ${p.name} again` });
    b.onclick = async () => {
      if (!(await ask(`Listen to ${p.name} again? They asked not to be heard, so only do this if they want it. The bot tells them first.`, { ok: "They want it" }))) return;
      try { v = await api("listen-again", { key: p.key }); say("msg"); } catch (e) { say("msg", e.message); }
      render();
    };
    li.append(b);
  }
  return li;
}
const BECAME = {
  hail: () => "About support: passed on, or answered",
  passed: (n) => `Began with “${n}”, passed on`,
  name: (n) => `Only “${n}”, so it said go ahead`,
  out: () => "Asked not to be heard",
  short: () => "Too short to pass on, so the station asks again",
  call: () => "One of VerseLink's own calls, ignored",
  other: (n) => `Understood, but it didn't begin with “${n}”`,
  almost: (n) => `The beginning sounded like “${n}”, but the recogniser wrote something else`,
  nothing: () => "Sound came, but the recogniser found no words in it",
  late: () => "Left out, because it was still busy with earlier messages",
};
function renderHearing(on) {
  const h = v.hearing, name = v.settings.station.name;
  $("st-live").hidden = !on;
  if (!on || !h) return;
  const rows = h.people.map(person);
  if (h.stranger !== "quiet") rows.push(person({ name: "Somebody", told: true, sound: h.stranger === "coming" ? "nobody" : h.stranger }));
  $("st-people").replaceChildren(...(rows.length ? rows : [make("li", {}, make("i"), make("span", { textContent: "Nobody else is in the bot's channel." }))]));
  $("st-words").checked = h.want;
  $("st-log").replaceChildren(...(h.log.length ? h.log.map((l) => make("li", {},
    make("span", { textContent: l.words ? `“${l.words}”` : l.who }), make("small", { textContent: new Date(l.atMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" }) }),
    make("small", { textContent: `${l.words ? `${l.who}. ` : ""}${BECAME[l.what](name)}` })))
    : [make("li", { className: "empty", textContent: h.want && !h.shown ? "The bot tells the channel first." : "Nothing heard yet." })]));
}

// The player's own picture, and the squad's.
function renderPicture() {
  const s = v.settings, image = s.look.image;
  $("pic").hidden = !image; $("pic-none").hidden = !!image; $("pic-gone").hidden = !image;
  if (image && $("pic").dataset.is !== image) { $("pic").dataset.is = image; $("pic").src = `/api/radio/picture/${image}`; }
  $("pic-pick").textContent = image ? "Choose another" : "Choose a picture";
  if (document.activeElement !== $("line")) $("line").value = s.look.line;
  for (const id of ["share_pic", "mates_pics"]) $(id).checked = s[key(id)];
  $("mates").replaceChildren(...v.mates.map((m) => {
    const act = (text, action, body) => { const b = make("button", { type: "button", className: "btn small", textContent: text, ariaLabel: `${text} the picture of ${m.handle}` }); b.onclick = () => api(action, { handle: m.handle, ...body }).then((r) => { v = r; say("pic-msg"); render(); }).catch((e) => say("pic-msg", e.message)); return b; };
    const pic = m.image && s.matesPics ? make("img", { src: `/api/radio/picture/${m.image}`, alt: "" }) : make("i");
    return make("li", {}, pic, make("span", {}, m.handle, make("small", { textContent: m.blocked ? "Picture blocked" : m.here ? "In your session" : "From an earlier session" })),
      ...(m.here || m.blocked ? [] : [act("Remove", "mate-forget")]), act(m.blocked ? "Unblock" : "Block", "mate-block", { on: !m.blocked }));
  }));
}
const key = (id) => id.replace(/_(.)/g, (_, c) => c.toUpperCase());

// Moving and zooming a picture before it is used. What the square shows is all that is kept.
const crop = { img: null, x: 0, y: 0, z: 1 };
function drawCrop() {
  const c = $("crop-view"), n = c.width, { img } = crop, k = (n / Math.min(img.width, img.height)) * crop.z, w = img.width * k, h = img.height * k;
  crop.x = Math.min(0, Math.max(n - w, crop.x)); crop.y = Math.min(0, Math.max(n - h, crop.y));
  const g = c.getContext("2d");
  g.fillStyle = "#0a1118"; g.fillRect(0, 0, n, n);
  g.imageSmoothingQuality = "high";
  g.drawImage(img, crop.x, crop.y, w, h);
}
function zoomTo(z, x = 192, y = 192) {
  z = Math.min(5, Math.max(1, z));
  crop.x = x - (x - crop.x) * (z / crop.z); crop.y = y - (y - crop.y) * (z / crop.z); crop.z = z;
  $("crop-zoom").value = z;
  drawCrop();
}
$("pic-pick").onclick = () => $("pic-file").click();
$("pic-file").onchange = async () => {
  const f = $("pic-file").files[0];
  $("pic-file").value = "";
  if (!f) return;
  try { crop.img = await createImageBitmap(f); } catch { return say("pic-msg", "That isn't a picture VerseLink can read. Use a JPEG, PNG or WebP file."); }
  say("pic-msg");
  const { img } = crop, k = 384 / Math.min(img.width, img.height);
  Object.assign(crop, { z: 1, x: (384 - img.width * k) / 2, y: (384 - img.height * k) / 2 });
  $("crop-zoom").value = 1;
  drawCrop();
  $("crop").showModal();
};
$("crop-zoom").oninput = () => zoomTo(+$("crop-zoom").value);
$("crop-view").onwheel = (e) => { e.preventDefault(); const r = e.target.getBoundingClientRect(), q = 384 / r.width; zoomTo(crop.z * (e.deltaY < 0 ? 1.1 : 1 / 1.1), (e.clientX - r.left) * q, (e.clientY - r.top) * q); };
$("crop-view").onpointerdown = (e) => { e.target.setPointerCapture(e.pointerId); crop.from = [e.clientX, e.clientY]; };
$("crop-view").onpointermove = (e) => {
  if (!crop.from) return;
  const q = 384 / e.target.getBoundingClientRect().width;
  crop.x += (e.clientX - crop.from[0]) * q; crop.y += (e.clientY - crop.from[1]) * q; crop.from = [e.clientX, e.clientY];
  drawCrop();
};
$("crop-view").onpointerup = $("crop-view").onpointercancel = () => { crop.from = null; };
$("crop-view").onkeydown = (e) => {
  const d = { ArrowLeft: [-12, 0], ArrowRight: [12, 0], ArrowUp: [0, -12], ArrowDown: [0, 12] }[e.key];
  if (!d) return;
  e.preventDefault(); crop.x += d[0]; crop.y += d[1]; drawCrop();
};
$("crop-no").onclick = () => $("crop").close();
$("crop-yes").onclick = async () => {
  const picture = $("crop-view").toDataURL("image/jpeg", 0.92).split(",")[1];
  $("crop").close();
  try { v = await api("picture", { picture }); say("pic-msg"); } catch (e) { say("pic-msg", e.message); }
  render();
};
$("pic-gone").onclick = () => put((s) => { s.look.image = ""; }, "pic-msg");
$("line").onchange = () => { const t = $("line").value; put((s) => { s.look.line = t; }, "pic-msg"); };
for (const id of ["share_pic", "mates_pics"]) $(id).onchange = () => { const on = $(id).checked; put((s) => { s[key(id)] = on; }, "pic-msg"); };

let playing = null;
const hear = (id, button) => listen("hear", { id }, button);
async function listen(what, body, button, box = "msg") {
  playing?.pause();
  button.disabled = true;
  try {
    const url = URL.createObjectURL(await api(what, body));
    playing = new Audio(url);
    playing.onended = () => URL.revokeObjectURL(url);
    await playing.play();
    say(box);
  } catch (e) { say(box, e.message); }
  button.disabled = false;
}

function setKey(id) {
  waiting = waiting === id ? null : id;
  api("hold", { on: waiting !== null }).catch(() => {});
  render();
}
addEventListener("keydown", (e) => {
  if (waiting === null) return;
  e.preventDefault();
  const id = waiting;
  const done = (key) => {
    waiting = null; api("hold", { on: false }).catch(() => {});
    if (["coming", "hold", "no"].includes(id)) put((s) => { s.hails[id] = key; }, "ha-msg");
    else if (id === "talk") put((s) => { s.talkKey = key; });
    else if (id === "place") put((s) => { s.places.key = key; });
    else putCall(id, (c) => { c.key = key; });
  };
  if (e.key === "Escape") return setKey(id);
  if (e.key === "Backspace" || e.key === "Delete") return done("");
  const k = combo(e);
  if (k) done(k);
}, true);

const WORDS = { ready: "Ready-made lines", own: "My own lines", ai: "Written by the AI" };
// The words of a call, or of the station's answer to it (f: the names of its three fields).
function linesBox(c, f, list, what, ready) {
  const words = make("select", { ariaLabel: `Words for ${what}` });
  for (const [k, t] of Object.entries(WORDS)) if (k !== "ready" || ready) words.add(new Option(t, k));
  words.value = c[f.words];
  words.onchange = () => { const w = words.value; putCall(c.id, (x) => { x[f.words] = w; }); };
  const tools = make("div", { className: "ra-tools" }, words);
  const lines = make("div", { className: "ra-lines" });
  if (c[f.words] === "own") {
    const t = make("textarea", { rows: Math.max(2, Math.min(5, c[f.own].length + 1)), value: c[f.own].join("\n"), placeholder: "One line per row. If there are several, a press picks one.", title: "CosyVoice 3 also plays [sigh], [cough] and [quick_breath]", ariaLabel: `Lines for ${what}` });
    t.onchange = () => { const l = t.value.split("\n"); putCall(c.id, (x) => { x[f.own] = l; }); };
    lines.append(t);
    return { lines, tools };
  }
  const ai = c[f.words] === "ai";
  lines.append(make("ul", {}, ...(ai ? c[f.ai] : list).map((t, i) => {
    const li = make("li", {}, `“${t}”`);
    const how = c.styles[t];
    if (ai && how) li.append(make("small", { className: "ra-mood", textContent: MOODS[how.emotion], title: how.instruct_prompt }));
    if (ai) {
      const x = make("button", { type: "button", className: "ra-x", textContent: "×", ariaLabel: `Take out “${t}”` });
      x.onclick = () => putCall(c.id, (q) => { q[f.ai].splice(i, 1); });
      li.append(x);
    }
    return li;
  })));
  if (ai) {
    const w = make("button", { type: "button", className: "btn small", textContent: v.writing ? "Writing…" : c[f.ai].length ? "Write new ones" : "Write lines", disabled: v.writing || !v.ai });
    w.onclick = async () => { v.writing = true; render(); try { v = await api("write", { id: c.id, reply: f.words === "reply" }); say("msg"); } catch (e) { v = await api(); say("msg", e.message); } render(); };
    tools.append(w);
    if (!v.ai) tools.append(make("span", { className: "sub" }, "This needs the local AI. ", make("a", { href: "/copilot/", textContent: "Set it up on the Copilot page" })));
  }
  return { lines, tools };
}
function callRow(c) {
  const name = make("input", { className: "ra-name", value: c.name, maxLength: 40, ariaLabel: "Name of this call" });
  name.onchange = () => { const t = name.value; putCall(c.id, (x) => { x.name = t; }); };
  const key = make("button", { type: "button", className: `btn small ra-key${waiting === c.id ? " wait" : ""}`, textContent: waiting === c.id ? "Press a key" : c.key || "Set key", title: "Esc cancels, Backspace takes the key away" });
  key.setAttribute("aria-label", `Key for ${c.name}: ${c.key || "none"}`);
  key.onclick = () => setKey(c.id);
  const listen = make("button", { type: "button", className: "btn small", textContent: "Listen", title: "Hear it here. Nobody else does." });
  listen.onclick = () => hear(c.id, listen);
  const send = make("button", { type: "button", className: "btn small", textContent: "Send", disabled: v.settings.out === "me" && !v.desktop });
  send.onclick = () => api("press", { id: c.id }).then((r) => say("msg", `Said: ${r.said}`, true)).catch((e) => say("msg", e.message));

  const box = linesBox(c, { words: "words", own: "lines", ai: "ai" }, v.examples[c.id] ?? [], c.name, !!c.kind);
  const tools = box.tools;
  const answer = v.settings.station.on ? linesBox(c, { words: "reply", own: "replies", ai: "ai_replies" }, v.answers[c.id] ?? [], `the answer to ${c.name}`, true) : null;
  const gone = make("button", { type: "button", className: "ra-x right", textContent: "Remove" });
  gone.onclick = () => put((s) => { s.calls = s.calls.filter((x) => x.id !== c.id); });
  tools.append(gone);
  const li = make("li", {}, make("div", { className: "ra-top" }, name, key, listen, send), box.lines, tools);
  if (answer) li.append(make("div", { className: "ra-answer" }, make("span", { className: "tag", textContent: `${v.settings.station.name} answers` }), answer.lines, answer.tools));
  li.dataset.id = c.id;
  return li;
}

function fill(sel, list, value, none) {
  sel.replaceChildren(...(none ? [new Option(none, "")] : []), ...list.map((x) => new Option(x.name ?? x.label, x.id)));
  sel.value = list.some((x) => x.id === value) ? value : none ? "" : sel.value;
}

// A picked device that is unplugged stays in the list.
const plugged = (l = [], id) => id && !l.some((d) => d.id === id) ? [...l, { id, name: "Not plugged in" }] : l;
function renderMic() {
  const m = v.mic, s = v.settings.mic, here = document.activeElement;
  $("mic").hidden = v.settings.out !== "mic" && !s.on;
  $("mic-no").hidden = !!m;
  $("mic-set").hidden = !m;
  $("mic-chip").textContent = !m ? "Not here" : { on: "On", off: "Off", error: "Not working" }[m.phase];
  $("mic-chip").className = `chip ${m?.phase === "on" ? "safe" : ""}`;
  if (!m) return say("mic-msg");
  $("mic-get").classList.toggle("done", !!m.cable);
  $("mic-on").checked = s.on;
  $("mic-hear").checked = s.hear;
  if (here !== $("mic-level")) $("mic-level").value = s.level;
  if (here !== $("mic-input")) fill($("mic-input"), plugged(m.mics, s.input), s.input, "Windows' default");
  if (here !== $("mic-output")) fill($("mic-output"), plugged(m.cables, s.output), s.output, "VB-CABLE");
  $("mic-all").hidden = !m.allIn;
  if (m.phase === "on") say("mic-msg", `${m.mic} and your calls go into ${m.cable}.`, true);
  else say("mic-msg", m.error || (m.mics && !m.cable ? "No VB-CABLE on this PC yet." : ""));
}

const FX = ["clicks", "weak", "helmet", "background", "vents", "thrust", "beeps", "creaks", "crew", "alarm"];
const FX_KINDS = ["engine", "alarm_kind"];
const placeNow = (s) => s.places.on_foot ? s.places.foot : s.places.ship;
function keyButton(b, id, key, what) {
  b.textContent = waiting === id ? "Press a key" : key || "Set key";
  b.classList.toggle("wait", waiting === id);
  b.title = "Esc cancels, Backspace takes the key away";
  b.setAttribute("aria-label", `Key for ${what}: ${key || "none"}`);
}
function renderEffects() {
  const s = v.settings, e = placeNow(s), here = document.activeElement;
  $("fx-set").hidden = !s.effect;
  for (const b of $("place").children) { const on = (b.dataset.foot === "1") === s.places.on_foot; b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); }
  for (const k of FX) if (here !== $(`fx-${k}`)) $(`fx-${k}`).value = e[k] ?? 0;
  for (const k of FX_KINDS) if (here !== $(`fx-${k}`)) $(`fx-${k}`).value = e[k];
  $("fx-foot-background").value = e.background;
  $("fx-alarm_always").value = e.alarm_always ? "1" : "";
  $("fx-ship").hidden = s.places.on_foot;
  $("fx-wind").hidden = !s.places.on_foot;
  $("fx-moods").checked = s.places.moods;
  keyButton($("place-key"), "place", s.places.key, "in ship or on foot");
  keyButton($("talk-key"), "talk", s.talkKey, "your real voice");
  $("fx-hear").disabled = !v.voiceReady || !s.calls.length;
  const free = s.out === "app" ? !v.inApp.no : s.out !== "squad" || v.bot?.phase === "on" || (v.squad.role === "member" && !v.bot && v.squad.radio);
  $("talk-how").textContent = s.out === "mic" ? "On “Discord, as me” your friends hear you live already. To use this key, pick “My squad, in VerseLink” or “Discord, by my bot”."
    : s.out === "me" ? "Only you hear it now, to try it out. Pick “My squad, in VerseLink” or “Discord, by my bot” to send it."
      : s.out === "app" ? v.inApp.no && !v.inApp.station.no && v.squad.role !== "member" ? `${v.inApp.no} Until then only your station hears you, and it answers.` : v.inApp.no ?? "Your squad hears it in VerseLink as soon as you let go, and it is saved nowhere. One message can be up to 20 seconds long. In a call that Command connected, the other pilot hears you live instead."
      : !free ? route().replace("your calls go", "your voice goes").replace("calls go", "your voice goes")
        : "It goes out as soon as you let go, and is saved nowhere. One message can be up to 20 seconds long. Mute yourself in Discord while you use it, or your friends hear you twice.";
  $("talk-how").classList.toggle("ra-warn", !free || s.out === "mic");
  $("talk-how").classList.toggle("note", free && s.out !== "mic");
  $("talk-mic-box").hidden = !v.mic;
  if (v.mic && here !== $("talk-mic")) fill($("talk-mic"), plugged(v.mic.mics, s.mic.input), s.mic.input, "Windows' default");
  renderTalk(v.talking);
}
// What becomes of the player's own voice: listening, processing, sent, or why not.
let level = 0;
function renderTalk(t) {
  const s = v.settings, phase = t?.phase ?? "ready";
  if (phase === "level") { level = t.level; $("talk-level").style.width = `${level * 100}%`; return; }
  $("talk-now").hidden = !s.talkKey;
  $("talk-now").dataset.phase = phase;
  $("talk-text").textContent = { opening: "Opening your microphone…", open: `Listening on ${t?.mic}. Talk now.`, processing: "Processing…", sent: { me: "Done. Only you heard it.", bot: "Done. Your bot says it in the channel.", host: "Done. Your host's bot says it.", app: "Done. Your squad hears it in VerseLink.", station: "Nobody in a squad hears you yet, so only your station listens.", call: "Only the pilot in your call heard it." }[t?.to], error: t?.why }[phase]
    ?? (!v.desktop ? "The key works in the VerseLink program, not in a browser." : !v.keys ? "Keys can't be watched on this PC right now." : `Ready. Hold ${s.talkKey} and talk.`);
  if (phase !== "open") $("talk-level").style.width = "0";
  // What the station made of the player's own words. Only here, and gone with the next message.
  const name = v.inApp.station.name, said = t?.heard ? `I understood: “${t.heard}” ` : "";
  $("talk-heard").textContent = phase !== "sent" ? "" : { yes: `${said}${name} answers.`, no: `${said}To talk to the station, start with “${name}”.`, unclear: "The station understood no words. Speak a little louder or closer to the microphone.", deaf: v.inApp.station.no ?? "The speech recogniser didn't start, so the station can't answer.", host: `If it began with “${name}”, the station answers.` }[t?.station] ?? "";
}

const MOODS = { calm: "Calm", tactical: "Tactical", urgent: "Urgent", damaged: "Damaged" };
function renderEngine() {
  const e = v.settings.voicing, here = document.activeElement, own = e.engine !== "kokoro", now = v.engine;
  $("en-engine").value = e.engine;
  $("en-set").hidden = !own;
  if (here !== $("en-url")) $("en-url").value = e.url;
  $("en-auto").checked = e.auto;
  $("en-manual").hidden = e.auto;
  $("en-emotion").value = e.emotion;
  $("en-how").textContent = e.auto ? "Lines “Written by the AI” bring their emotion, best with Gemma. Other lines take the mood of their call: “Under attack” is urgent, “All clear” is calm. Nothing from the game decides it." : "";
  $("en-chip").hidden = !own || !now;
  $("en-chip").textContent = now?.phase === "on" ? "Works" : "Not working";
  $("en-chip").className = `chip ${now?.phase === "on" ? "safe" : ""}`;
  if (testing) return;
  if (refused) say("en-msg", refused);
  else if (now?.phase === "on") say("en-msg", `The last line took ${now.seconds} seconds.`, true);
  else say("en-msg", now ? `${now.error} Kokoro speaks instead.` : "");
}

// Calls for support: who asks, who comes.
const HAIL = { coming: "on the way", hold: "hold on", no: "can't come" };
function hailRow(h) {
  const b = (text, body, first) => { const e = make("button", { type: "button", className: `btn small${first ? " primary" : ""}`, textContent: text }); e.onclick = () => hail(body, e); return e; };
  const said = h.answers.filter((a) => !a.me || (h.test && h.mine)), who = `${h.test ? "Test: " : ""}${h.mine ? "Your call for support" : `${h.name} needs support`}`;
  const notes = h.done ? [{ over: h.mine ? "You ended it." : "They no longer need it.", nobody: "Nobody could come.", gone: "It's over." }[h.done]]
    : h.mine ? [...said.map((a) => `${a.name} ${a.what === "hold" ? "asks you to hold on" : a.what === "coming" ? "is on the way" : "can't come"}.`), ...(said.length ? [] : ["No answer yet."]),
      h.spot ? "Your position goes to those who come." : v.settings.hails.spot ? "Type /showlocation in the game chat, so that those who come can find you." : "Your position isn't sent."]
      : [h.my === "coming" ? (h.where ? "You're on the way. Their position is your waypoint." : "You're on the way. They haven't sent a position yet.") : h.my === "hold" ? "You asked them to hold on." : h.my === "no" ? "You can't come." : h.spot ? "You get their position when you come." : "",
        ...said.map((a) => `${a.name}: ${HAIL[a.what]}.`)];
  const li = make("li", { className: h.done ? "done" : h.mine ? "mine" : "" }, make("b", { textContent: who }), make("small", { textContent: new Date(h.atMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) }));
  if (h.words) li.append(make("p", { textContent: `“${h.words}”` }));
  for (const n of notes) if (n) li.append(make("p", { className: "sub", textContent: n }));
  if (!h.done) li.append(make("div", { className: "row" }, ...(h.mine ? [b("I'm fine now", { do: "over" })]
    : [["coming", "On my way"], ["hold", "Hold on"], ["no", "Can't come"]].filter(([k]) => k !== h.my).map(([k, t], i) => b(t, { do: "answer", id: h.id, answer: k }, i === 0 && !h.my))), ...(h.voice && !h.mine ? [b("That's me", { do: "me", id: h.id })] : [])));
  return li;
}
async function hail(body, button) {
  if (button) button.disabled = true;
  try { v = await api("hail", body); say("ha-msg"); if (body.do === "ask") $("ha-words").value = ""; } catch (e) { say("ha-msg", e.message); }
  if (button) button.disabled = false;
  render();
}
function renderHails() {
  const { hails } = v.hails, open = hails.filter((h) => !h.done), k = v.settings.hails;
  $("ha-chip").hidden = !open.length;
  $("ha-chip").textContent = `${open.length} open`;
  // A test is both: the player's own call, and one to answer.
  $("ha-list").replaceChildren(...hails.flatMap((h) => h.test ? [h, { ...h, mine: false }] : [h]).map(hailRow));
  if (document.activeElement !== $("ha-discord")) $("ha-discord").value = v.settings.discordName;
  $("ha-test").checked = v.hails.test;
  $("ha-ask").hidden = open.some((h) => h.mine);
  for (const [id, what] of [["coming", "On my way"], ["hold", "Hold on"], ["no", "Can't come"]]) keyButton($(`ha-${id}`), id, k[id], what);
  $("ha-spot").checked = k.spot;
  if (!$("ha-msg").textContent && !v.canHail) say("ha-msg", "Nobody would hear you yet. Join or host a squad session, or let your bot join a voice channel.");
  else if (v.canHail && $("ha-msg").textContent.startsWith("Nobody would hear")) say("ha-msg");
}

function renderInApp() {
  const a = v.settings.app, x = v.inApp, muted = (n) => a.muted.some((m) => m.toLowerCase() === n.toLowerCase());
  $("ia-hear").checked = a.hear;
  $("ia-bot").checked = x.bot;
  $("ia-bot").disabled = !a.hear;
  const st = x.station;
  $("ia-station").textContent = st.by === "host" ? `The station understands you: hold your talk key and start with its name, “${st.name}, radio check”. Your host's PC turns your voice into text for that, and saves nothing.`
    : st.no ? `Your station can't answer your voice yet. ${st.no}` : `The station understands you: hold your talk key and start with its name, “${st.name}, radio check”. This PC turns your voice into text for that, and saves nothing.`;
  $("ia-station").classList.toggle("ra-warn", !!st.no);
  $("ia-station").classList.toggle("note", !st.no);
  if (document.activeElement !== $("ia-volume")) $("ia-volume").value = a.volume;
  $("ia-chip").hidden = !!x.no;
  $("ia-chip").textContent = "Ready";
  $("ia-chip").className = "chip safe";
  $("ia-now").textContent = x.no ?? (v.settings.out === "app" ? "Your calls and your talk key go here now." : "To speak here, pick “My squad, in VerseLink” under “Who hears it”.");
  $("ia-mates-box").hidden = !x.mates.length;
  $("ia-mates").replaceChildren(...x.mates.map((n) => {
    const off = muted(n), b = make("button", { type: "button", className: "btn small", textContent: off ? "Unmute" : "Mute", ariaLabel: `${off ? "Unmute" : "Mute"} ${n}` });
    b.onclick = () => put((s) => { s.app.muted = off ? s.app.muted.filter((m) => m.toLowerCase() !== n.toLowerCase()) : [...s.app.muted, n]; }, "ia-msg");
    return make("li", { className: off ? "bad" : "" }, make("i"), make("span", { textContent: n }), make("small", { textContent: off ? "You don't hear their messages" : "" }), b);
  }));
}
for (const k of ["hear", "bot"]) $(`ia-${k}`).onchange = () => { const on = $(`ia-${k}`).checked; put((s) => { s.app[k] = on; }, "ia-msg"); };
$("ia-volume").onchange = () => { const n = +$("ia-volume").value; put((s) => { s.app.volume = n; }, "ia-msg"); };

let testing = false;
function render() {
  if (!v) return;
  const s = v.settings, here = document.activeElement;
  for (const id of ["callsign", "to", "own"]) if (here !== $(id)) $(id).value = s[id];
  if (here !== $("speed")) $("speed").value = s.speed;
  for (const id of ["sign", "effect", "squad"]) $(id).checked = s[id];
  fill($("voice"), v.voices, s.voice);
  fill($("character"), [...v.characters, { id: "own", name: "Describe my own" }], s.character);
  $("own-box").hidden = s.character !== "own";
  for (const b of $("out").children) { const on = b.dataset.out === s.out; b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); }
  $("route").textContent = route();
  $("st-route").textContent = stationRoute();
  $("st-on").checked = s.station.on;
  $("st-listen").checked = s.station.listen;
  $("st-set").hidden = !s.station.on && !s.station.listen;
  for (const e of document.querySelectorAll(".st-call")) e.textContent = s.station.name;
  $("st-ears").textContent = earsText();
  const hearing = s.station.listen && v.ears?.phase === "on" && phaseNow() === "on";
  renderHearing(s.station.listen && phaseNow() === "on" && !!v.ears?.phase && v.ears.phase !== "off");
  $("st-chip").hidden = !hearing;
  $("st-chip").textContent = "Listening";
  $("st-chip").className = "chip safe";
  if (here !== $("st-name")) $("st-name").value = s.station.name;
  $("st-role").value = s.station.role;
  $("st-all").textContent = `To everybody it opens with “${v.toAll ?? ""} …”`;
  fill($("st-voice"), v.voices, s.station.voice);
  renderPicture();
  renderMic();
  renderEngine();
  renderEffects();
  renderHails();
  renderInApp();
  $("no-voice").hidden = v.voiceReady || (s.out === "squad" && v.squad.role === "member" && !v.bot);
  $("no-keys").hidden = v.keys || !v.desktop;
  $("no-keys").textContent = "Keys can't be watched on this PC right now, so the calls only work with the Send buttons.";
  // Not while the player types in the list.
  if (!$("calls").contains(here) || !["INPUT", "TEXTAREA"].includes(here.tagName)) $("calls").replaceChildren(...s.calls.map(callRow));
  if (!$("add").options.length) fill($("add"), [{ id: "", name: "One of my own" }, ...v.kinds], "");
  $("seen").replaceChildren(...(v.seen.length ? v.seen.map((e) => make("li", {},
    make("span", { textContent: e.text || "Own voice" }), make("small", { textContent: new Date(e.atMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) }),
    make("small", { textContent: `${e.who ? `${e.who}, ` : ""}${{ me: "only you", mic: "through your microphone", squad: "on Discord", host: "through your host's bot", answer: "from the station", relay: "passed on", voice: "on Discord", app: "in VerseLink", "voice app": "in VerseLink", "voice me": "only you", "voice host": "through your host's bot", notice: "told the channel" }[e.how]}` })))
    : [make("li", { className: "empty", textContent: "No calls yet." })]));

  const phase = v.bot?.phase ?? "off";
  $("bot-chip").textContent = { off: v.hasKey ? "Not in a channel" : "Not set up", connecting: "Joining…", on: "In the channel" }[phase];
  $("bot-chip").className = `chip ${phase === "on" ? "safe" : phase === "connecting" ? "info" : ""}`;
  $("setup").hidden = v.hasKey;
  $("has-key").hidden = !v.hasKey;
  $("join").textContent = phase === "off" ? "Join the channel" : "Leave the channel";
  $("join").classList.toggle("primary", phase === "off");
  $("join").disabled = phase === "off" && !(s.guild && s.channel);
  if (v.bot?.error) say("bot-msg", v.bot.error); else if (phase === "on") say("bot-msg", "The bot is in the voice channel.", true);
  $("keeps").textContent = v.keeps ? "The key is saved encrypted on this PC and only sent to Discord. Anyone who has it controls the bot, so don't share it."
    : "The key can't be saved safely on this PC, so VerseLink forgets it when it closes. Anyone who has it controls the bot, so don't share it.";
  if (about) {
    $("bot-name").textContent = `Bot: ${about.name}`;
    $("invite").href = about.invite;
    $("invite").hidden = false;
    fill($("guild"), about.servers, s.guild, about.servers.length ? "Pick a server" : "Invite it first");
    fill($("channel"), channels ?? [], s.channel, "Pick a channel");
  }
}

async function loadBot() {
  if (!v.hasKey) { about = channels = null; return; }
  try {
    about ??= (await api("about", {})).about;
    channels = v.settings.guild ? (await api("channels", { guild: v.settings.guild })).channels : [];
    if (!v.bot?.error) say("bot-msg");
  } catch (e) { say("bot-msg", e.message); }
  render();
}

// The value is read right away: an earlier change still being saved may draw the page again.
const now = (id, value, box) => put((s) => { s[id] = value; }, box);
for (const id of ["callsign", "to", "own", "voice", "character"]) $(id).onchange = () => now(id, $(id).value);
$("speed").onchange = () => now("speed", +$("speed").value);
for (const id of ["sign", "effect"]) $(id).onchange = () => now(id, $(id).checked);
const part = (box, key, value, msg) => put((s) => { s[box][key] = value; }, msg);
for (const [id, k] of [["mic-on", "on"], ["mic-hear", "hear"]]) $(id).onchange = () => part("mic", k, $(id).checked);
for (const [id, k] of [["mic-input", "input"], ["mic-output", "output"]]) $(id).onchange = () => part("mic", k, $(id).value);
$("talk-mic").onchange = () => part("mic", "input", $("talk-mic").value);
$("mic-level").onchange = () => part("mic", "level", +$("mic-level").value);
$("st-on").onchange = () => part("station", "on", $("st-on").checked);
$("st-listen").onchange = async () => {
  const on = $("st-listen").checked;
  if (on && !(await ask("Let your station listen in the voice channel? Everybody there must know and agree. Your bot tells them when it joins and greets everyone who comes later, before it hears them. Anyone can say “" + v.settings.station.name + ", ignore me”.", { ok: "Everybody agrees" }))) { $("st-listen").checked = false; return; }
  part("station", "listen", on);
};
$("st-words").onchange = async () => {
  const on = $("st-words").checked;
  if (on && !(await ask("Show on this page what everybody in the channel says? The bot tells them first. The words stay on this page only, are never saved, and are gone when the bot leaves.", { ok: "Everybody agrees" }))) { $("st-words").checked = false; return; }
  try { v = await api("words", { on }); } catch (e) { say("msg", e.message); }
  render();
};
for (const k of ["name", "role", "voice"]) $(`st-${k}`).onchange = () => part("station", k, $(`st-${k}`).value);
for (const k of ["coming", "hold", "no"]) $(`ha-${k}`).onclick = () => setKey(k);
$("ha-spot").onchange = () => part("hails", "spot", $("ha-spot").checked, "ha-msg");
$("ha-discord").onchange = () => now("discordName", $("ha-discord").value, "ha-msg");
$("ha-test").onchange = () => hail({ do: "test", on: $("ha-test").checked });
$("ha-ask").onsubmit = (e) => { e.preventDefault(); hail({ do: "ask", words: $("ha-words").value }, e.submitter); };
$("talk-key").onclick = () => setKey("talk");
$("place-key").onclick = () => setKey("place");
for (const b of $("place").children) b.onclick = () => part("places", "on_foot", b.dataset.foot === "1");
const setFx = (k, x) => { const foot = v.settings.places.on_foot; return put((s) => { (foot ? s.places.foot : s.places.ship)[k] = x; }); };
for (const k of FX) $(`fx-${k}`).onchange = () => setFx(k, +$(`fx-${k}`).value);
for (const k of FX_KINDS) $(`fx-${k}`).onchange = () => setFx(k, $(`fx-${k}`).value);
$("fx-foot-background").onchange = () => setFx("background", +$("fx-foot-background").value);
$("fx-alarm_always").onchange = () => setFx("alarm_always", $("fx-alarm_always").value === "1");
$("fx-around").onclick = async () => {
  // What was changed a moment ago is in it.
  await queue;
  const e = placeNow(v.settings), any = v.settings.places.on_foot ? e.background > 0 : FX.slice(3).some((k) => e[k] > 0);
  if (!any) return say("fx-msg", "Every background sound is off. Move a slider to the right first.");
  await listen("around", {}, $("fx-around"), "fx-msg");
};
$("fx-moods").onchange = () => part("places", "moods", $("fx-moods").checked);
$("fx-hear").onclick = async () => { await queue; await listen("hear", { id: v.settings.calls[0].id }, $("fx-hear"), "fx-msg"); };
$("en-engine").onchange = () => part("voicing", "engine", $("en-engine").value, "en-msg");
$("en-url").onchange = () => part("voicing", "url", $("en-url").value, "en-msg");
$("en-auto").onchange = () => part("voicing", "auto", $("en-auto").checked);
$("en-emotion").onchange = () => part("voicing", "emotion", $("en-emotion").value);
$("en-try").onclick = async () => {
  testing = $("en-try").disabled = true;
  say("en-msg", "Asking the server for one line. The first one can take a minute…", true);
  let failed = "";
  try { v = await api("engine", {}); } catch (e) { failed = e.message; }
  testing = $("en-try").disabled = false;
  render();
  if (failed) say("en-msg", failed);
};
$("squad").onchange = () => now("squad", $("squad").checked, "bot-msg");
for (const b of $("out").children) b.onclick = () => put((s) => { s.out = b.dataset.out; });
$("add-go").onclick = () => {
  const kind = $("add").value;
  put((s) => { s.calls.push({ id: 0, kind, name: "", words: kind ? "ready" : "own" }); }).then(() => $("calls").lastElementChild?.querySelector(kind ? ".ra-key" : "textarea")?.focus());
};
$("guild").onchange = () => { const g = $("guild").value; channels = []; put((s) => { s.guild = g; s.channel = ""; }, "bot-msg").then(loadBot); };
$("channel").onchange = () => now("channel", $("channel").value, "bot-msg");
$("again").onclick = () => { about = null; loadBot(); };
$("key-form").onsubmit = async (e) => {
  e.preventDefault();
  say("bot-msg", "Asking Discord…", true);
  try {
    about = (await api("key", { key: $("key").value })).about;
    $("key").value = "";
    v = await api();
    say("bot-msg");
    await loadBot();
  } catch (err) { say("bot-msg", err.message); }
};
$("join").onclick = async () => {
  try { v = await api((v.bot?.phase ?? "off") === "off" ? "join" : "leave", {}); say("bot-msg"); } catch (e) { say("bot-msg", e.message); }
  render();
};
$("forget").onclick = async () => {
  if (!(await ask("Remove the bot's key from this PC? The bot leaves the channel. You can paste a key again later.", { ok: "Remove", danger: true }))) return;
  about = channels = null;
  try { v = await api("forget", {}); say("bot-msg"); } catch (e) { say("bot-msg", e.message); }
  render();
};

const load = () => queue = queue.then(async () => { try { v = await api(); render(); } catch { /* restarting */ } });
let soon = 0;
const es = new EventSource("/api/stream");
es.addEventListener("radio", () => { clearTimeout(soon); soon = setTimeout(load, 80); });
es.addEventListener("radio_talk", (e) => { if (v) { const t = JSON.parse(e.data); if (t.phase !== "level") v.talking = t; renderTalk(t); } });
// F11 would also switch the browser to full screen.
addEventListener("keydown", (e) => { if (v?.settings.talkKey && combo(e) === v.settings.talkKey) e.preventDefault(); });
load().then(loadBot);
setInterval(() => { if (!document.hidden && waiting === null) load(); }, 10_000);
