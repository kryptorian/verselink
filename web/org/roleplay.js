// Roleplay cards: who the player is on the radio, their character, and when cards come up.
import { roleCard } from "/rolecard.js";
import { v as radio, onRender, keyButton, setKey } from "./radio.js";

export function setupRoleplay({ api, save, settings, onCard }) {
  const $ = (id) => document.getElementById(id);
  const TEXT = { callsign: "rp-callsign", reportsTo: "rp-lead", group: "rp-group", own: "rp-own" };
  const TICK = { on: "rp-on", lead: "rp-leads", chat: "rp-chat", ai: "rp-ai" };
  const NUM = { stay: "rp-stay", gap: "rp-gap" };
  let info = null, turn = 0, live = false;
  const note = (t = "") => { $("rp-msg").textContent = t; };
  const now = () => settings().roleplay;

  // One change after the other: each one starts from what the last one saved.
  let queue = Promise.resolve();
  const put = (patch) => {
    queue = queue.then(async () => {
      try { await save({ roleplay: { ...now(), ...patch } }); note(); live = false; await load(); } catch (e) { note(e.message); render(); }
    });
  };
  function draw(v) { $("rp-card").replaceChildren(roleCard(v, { others: false })); $("rp-card").firstChild.classList.add("rk-still"); }
  async function load() { info = await api("/api/roleplay"); render(); }

  function render() {
    const s = now();
    if (!s) return;
    for (const [k, id] of Object.entries(TICK)) $(id).checked = !!s[k];
    for (const [k, id] of Object.entries(TEXT)) if (document.activeElement !== $(id)) $(id).value = s[k];
    for (const [k, id] of Object.entries(NUM)) {
      const sel = $(id);
      if (![...sel.options].some((o) => +o.value === s[k])) sel.add(new Option(`${s[k]} seconds`, s[k]));
      sel.value = s[k];
    }
    $("rp-own-box").hidden = s.character !== "own";
    $("rp-lead-box").hidden = s.lead;
    for (const b of document.querySelectorAll(".rp-ask button")) b.disabled = !s.on;
    if (!info) return;
    $("rp-who").replaceChildren(...[...info.characters, { id: "own", name: "Describe my own" }].map((c) => {
      const b = Object.assign(document.createElement("button"), { type: "button", className: `btn small${c.id === s.character ? " on" : ""}`, textContent: c.name });
      b.setAttribute("aria-pressed", String(c.id === s.character));
      b.onclick = () => put({ character: c.id });
      return b;
    }));
    $("rp-no-ai").hidden = info.ai || !(s.ai || s.character === "own");
    $("rp-say-box").hidden = s.character !== "own" || !s.own || !info.ai;
    $("rp-writing").textContent = info.writing ? "The AI is thinking up things your character says…" : info.sayings.length ? "Things your character says, written by the AI. Take out what doesn't fit." : "Nothing written yet.";
    $("rp-write").disabled = info.writing;
    $("rp-says").replaceChildren(...info.sayings.map((t) => {
      const b = Object.assign(document.createElement("button"), { type: "button", className: "chip", textContent: `${t} ×`, title: "Take this out" });
      b.setAttribute("aria-label", `Take out “${t}”`);
      b.onclick = () => api("/api/roleplay", { show: "drop", text: t }).then(load).catch((e) => note(e.message));
      return b;
    }));
    $("rp-send").disabled = !s.on || !live;
    $("rp-send-no").textContent = !s.on ? "Switch on Roleplay mode first." : live ? "" : "You can send a card once one is up. Try “Report card” below.";
    if (!live) { $("rp-what").textContent = "Example"; draw(info.samples[turn % info.samples.length]); }
  }

  for (const [k, id] of Object.entries(TICK)) $(id).onchange = (e) => put({ [k]: e.target.checked });
  for (const [k, id] of Object.entries(TEXT)) $(id).onchange = (e) => put({ [k]: e.target.value });
  for (const [k, id] of Object.entries(NUM)) $(id).onchange = (e) => put({ [k]: +e.target.value });
  $("rp-next").onclick = () => { turn++; live = false; if (turn % 4 === 0) load().catch(() => {}); else render(); };
  for (const b of document.querySelectorAll(".rp-ask button")) b.onclick = () => api("/api/roleplay", { show: b.dataset.show }).then(() => note()).catch((e) => note(e.message));
  $("rp-write").onclick = () => api("/api/roleplay", { show: "write" }).then(load).catch((e) => note(e.message));
  // The AI is done with the sayings; if the description changed meanwhile, it starts again.
  onCard((v) => { if (v.call === "scene" || v.scene !== undefined) return; if (v.close) { live = false; render(); return; } if (v.own) { load().then(() => { if (now().character === "own" && now().own && info.ai && !info.sayings.length && !info.writing) api("/api/roleplay", { show: "write" }).then(load).catch(() => {}); }).catch(() => {}); return; } if (!v.line || v.demo) return; live = true; $("rp-what").textContent = "Last card"; draw(v); render(); });
  $("rp-send").onclick = () => api("/api/roleplay", { show: "send" }).then((x) => { note(`Said: ${x.said}`); }).catch((e) => note(e.message));
  $("rp-key").onclick = () => setKey("card");
  onRender(() => keyButton($("rp-key"), "card", radio.settings.cardKey, "sending the roleplay card"));

  // The desktop app can put the overlay over the game from here.
  async function over() {
    const w = await api("/api/window");
    if (!w.desktop) return;
    const v = await api("/api/ingame");
    $("rp-over").hidden = v.enabled && v.items.some((i) => i.w === "roleplay");
  }
  $("rp-over").onclick = async () => {
    try {
      const width = 600, height = 460;
      await api("/api/ingame/add", { w: "roleplay", query: "w=roleplay", width, height, x: Math.max(0, screen.width - width - 40), y: Math.max(0, screen.height - height - 60) });
      await api("/api/ingame/enable", { on: true });
      await over();
      note("The cards show over the game now, at the bottom right. Move them on the Overlays page.");
    } catch (e) { note(e.message); }
  };
  over().catch(() => {});
  render();
  load().catch((e) => note(e.message));
  return render;
}
