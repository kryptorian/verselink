// A roleplay card: what happened, what to say on the radio about it, and how to act it.
// Used by the overlay and by the example on the Squad page. rolecard.css is its look.
const ICONS = {
  report: '<circle cx="12" cy="10" r="2.2"/><path d="M12 13v8M8 21h8M7.500 14.500a6.400 6.400 0 0 1 0-9M16.500 5.500a6.400 6.400 0 0 1 0 9M4.500 17.500a10.600 10.600 0 0 1 0-15M19.500 2.500a10.600 10.600 0 0 1 0 15"/>',
  support: '<path d="M12 3l9 5v5c0 4-4 7-9 8-5-1-9-4-9-8V8z"/><path d="M12 8v7M8.500 11.500h7"/>',
  order: '<path d="M5 21V4h11l-2 4 2 4H5"/>',
  chat: '<path d="M4 5h16v11H11l-5 4v-4H4z"/><path d="M8 10.500h8"/>',
  scene: '<circle cx="12" cy="5" r="2.500"/><path d="M12 8v7M12 15l-3.500 6M12 15l3.500 6M5 6l7 4 7-5"/>',
  tip: '<path d="M4 5c5 2 11 2 16 0v7c0 5-4 8-8 9-4-1-8-4-8-9z"/><path d="M8 10h2.500M13.500 10H16M9 15c2 1.500 4 1.500 6 0"/>',
};
const make = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
const icon = (id) => { const s = make("span", "rk-icon"); s.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${ICONS[id] ?? ICONS.report}</svg>`; return s; };

/** The line with its facts in the card's colour. */
function marked(line, marks) {
  const out = make("p", "rk-say");
  const words = [...new Set(marks ?? [])].filter(Boolean).sort((a, b) => b.length - a.length);
  let rest = `“${line}”`;
  while (rest) {
    let at = -1, hit = "";
    for (const w of words) { const i = rest.indexOf(w); if (i >= 0 && (at < 0 || i < at)) { at = i; hit = w; } }
    if (at < 0) { out.append(rest); break; }
    if (at) out.append(rest.slice(0, at));
    out.append(make("b", null, hit));
    rest = rest.slice(at + hit.length);
  }
  return out;
}

/** What the player's chosen voice would say to the others, and how to send it. */
function send(v) {
  const p = make("p", "rk-send");
  const say = make("span", null, `“${v.say}”`);
  say.prepend(make("em", null, v.key ? `This goes out when you press ${v.key}` : "This goes out when you say “send card”"));
  p.append(icon("report"), say);
  return p;
}

/** A scene: what the character says, the emote, and how to say yes. */
function scene(v) {
  const out = [], does = make("p", "rk-send"), t = make("span", null, v.emote ? `Emote: ${v.emote}` : "No emote");
  if (v.line) out.push(marked(v.line, v.marks));
  t.prepend(make("em", null, v.key ? `Press ${v.key} or say “do it”` : "Say “do it”"));
  does.append(icon("scene"), t);
  out.push(does);
  return out;
}

/** `others`: also name the cards the player can ask for instead. */
export function roleCard(v, { others = true } = {}) {
  const box = make("div", `rk rk-${v.call}`);
  if (others) for (const o of v.others ?? []) {
    const p = make("div", `rk-peek rk-${o.call}`);
    p.append(icon(o.call), make("span", null, o.name), make("em", null, o.say ? `“${o.say}”` : ""));
    box.append(p);
  }
  const card = make("div", "rk-card"), inner = make("div", "rk-in"), top = make("div", "rk-top"), tip = make("p", "rk-tip");
  top.append(icon(v.call), make("span", null, v.name), make("em", null, v.who));
  tip.append(icon("tip"), make("span", null, v.tip));
  if (v.call === "scene") inner.append(top, make("p", "rk-why", v.why), ...scene(v));
  else inner.append(top, make("p", "rk-why", v.why), ...(v.say ? [make("p", "rk-you", "For you to say yourself")] : []), marked(v.line, v.marks), ...(v.say ? [send(v)] : []), tip);
  const time = make("div", "rk-time");
  time.append(make("i"));
  inner.append(time);
  card.append(inner);
  box.append(card);
  return box;
}
