// Copilot page, "Local AI" card: the built-in models (download, use, remove), Ollama, asking a
// question and the live readout. The AI only answers: nothing here can press a game action.
import { mountAiMeter } from "../aimeter.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);
const size = (b) => (b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : `${Math.round(b / 1e6)} MB`);

export function setupAi({ api, save, settings }) {
  const meter = mountAiMeter($("ai-meter"));
  let st = null, timer = 0;
  const say = (t) => { $("ai-msg").textContent = t ?? ""; };
  const act = async (action, body = {}) => {
    say("");
    try { show(await api(`/api/ai/${action}`, body)); } catch (e) { say(e.message); refresh(); }
  };

  const rows = () => {
    const s = settings(), box = $("ai-models");
    box.replaceChildren(...st.models.map((m) => {
      const el = document.createElement("div");
      const getting = st.getting === m.id, used = m.installed && s.aiLocal === m.id;
      el.className = `ai-model${used ? " used" : ""}`;
      el.innerHTML = `<div class="ai-name"><b></b><span class="chip"></span><a target="_blank" rel="noopener noreferrer">details</a></div><p class="sub"></p><div class="inline-form"></div>`;
      el.querySelector("b").textContent = m.name;
      el.querySelector(".chip").textContent = used ? "in use" : m.installed ? "downloaded" : size(m.size + (st.engine.installed ? 0 : st.engine.size));
      el.querySelector(".chip").classList.toggle("safe", used);
      el.querySelector("a").href = m.page;
      el.querySelector("p").textContent = `${m.about} By ${m.maker}, ${m.license}.`;
      const bar = el.querySelector(".inline-form");
      const button = (text, go, cls = "") => {
        const b = document.createElement("button");
        b.type = "button"; b.className = `btn small ${cls}`; b.textContent = text; b.onclick = go;
        b.setAttribute("aria-label", `${text} ${m.name}`);
        bar.append(b);
        return b;
      };
      if (getting) {
        const p = document.createElement("progress");
        p.max = 1; p.value = st.progress;
        const t = document.createElement("span");
        t.className = "sub"; t.textContent = `${Math.floor(st.progress * 100)}%`;
        bar.append(p, t);
        button("Cancel", () => act("cancel"), "ghost");
      } else if (!m.installed) {
        // A fresh download is there to be used, also by voice; both can be switched off again below.
        button("Download", async () => {
          try { await save({ aiEngine: "builtin", aiLocal: m.id, aiTalk: true }); } catch (e) { return say(e.message); }
          act("download", { model: m.id });
        }).disabled = !!st.getting;
      } else {
        if (!used) button("Use this one", async () => { await save({ aiLocal: m.id }).catch((e) => say(e.message)); rows(); });
        button("Remove", async () => { if (await ask(`Delete ${m.name} from this PC?`, { ok: "Delete", danger: true })) act("remove", { model: m.id }); }, "ghost").disabled = !!st.getting;
      }
      if (m.id === st.eyes.model && !getting) {
        const eyes = document.createElement("div"), getEyes = st.getting === st.eyes.id;
        eyes.className = "inline-form";
        eyes.innerHTML = `<span class="sub"></span>`;
        eyes.firstChild.textContent = getEyes ? `Pictures: ${Math.floor(st.progress * 100)}%` : st.eyes.installed ? "It can also look at your pictures (Exploration page)." : `Can also look at your pictures of places on the Exploration page, with ${size(st.eyes.size)} more to download. Needs about 5 GB of memory while it looks.`;
        const b = document.createElement("button");
        b.type = "button"; b.className = "btn small ghost";
        b.textContent = getEyes ? "Cancel" : st.eyes.installed ? "Remove pictures" : "Download for pictures";
        b.disabled = !!st.getting && !getEyes;
        b.onclick = async () => { if (getEyes) act("cancel"); else if (!st.eyes.installed) act("download", { model: st.eyes.id }); else if (await ask("Delete the part that sees pictures from this PC? The model for questions stays.", { ok: "Delete", danger: true })) act("remove", { model: st.eyes.id }); };
        eyes.append(b); el.append(eyes);
      }
      return el;
    }));
  };

  const show = (v) => {
    st = v;
    const s = settings(), own = s.aiEngine === "builtin", ready = st.models.some((m) => m.installed && m.id === s.aiLocal);
    $("ai-engine").value = s.aiEngine;
    $("ai-device").value = s.aiDevice;
    $("ai-talk").checked = s.aiTalk;
    $("ai-builtin").hidden = !own;
    $("ai-form").hidden = own;
    $("ai-meter").hidden = !own || !ready;
    $("ai-load").hidden = $("ai-unload").hidden = !own || !ready;
    $("ai-load").disabled = st.live.phase !== "off";
    $("ai-unload").disabled = st.live.phase === "off";
    $("ai-chip").textContent = own ? st.models.find((m) => m.id === s.aiLocal)?.name ?? "" : s.aiModel;
    $("ask-form").querySelector("button").disabled = own && !ready;
    if (st.error) say(st.error);
    rows();
    meter.set(st);
    clearTimeout(timer);
    if (st.getting) timer = setTimeout(refresh, 700);
  };
  const refresh = () => api("/api/ai").then(show).catch((e) => say(e.message));
  const change = (patch) => save(patch, $("ai-msg")).catch(() => {}).then(refresh);

  $("ai-engine").onchange = (e) => change({ aiEngine: e.target.value });
  $("ai-device").onchange = (e) => change({ aiDevice: e.target.value });
  $("ai-talk").onchange = (e) => change({ aiTalk: e.target.checked });
  $("ai-load").onclick = () => act("load");
  $("ai-unload").onclick = () => act("unload");
  addEventListener("scdash-ai", (e) => {
    $("ai-load").disabled = e.detail.phase !== "off";
    $("ai-unload").disabled = e.detail.phase === "off";
  });
  // The answer appears as it is written.
  let asking = false;
  addEventListener("scdash-ai-text", (e) => { if (asking) $("ask-answer").textContent = e.detail.text; });
  $("ask-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const question = $("ask").value.trim();
    if (!question || asking) return;
    asking = true;
    $("ask-answer").textContent = "Thinking…";
    try { $("ask-answer").textContent = (await api("/api/copilot/ask", { question })).answer; }
    catch (err) { $("ask-answer").textContent = err.message; }
    asking = false;
  });
  refresh();
}
