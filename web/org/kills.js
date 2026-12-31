// The player's kills: what they say for one, whether the microphone is open for it, the keys that count one, and the count.
import { v as radio, es, make, onRender, putCall, countsKill, keyButton, setKey } from "./radio.js";

export function setupKills({ api, save, settings }) {
  const $ = (id) => document.getElementById(id);
  let now = null;
  const note = (t) => { $("ki-msg").textContent = t; };
  const put = (patch, was) => save(patch).then(() => { note(""); renderKills(); }).catch((e) => { note(e.message); was?.(); renderKills(); });
  const words = () => settings().killCalls ?? [];
  const MIC = { on: "Listening for your words", error: "The microphone doesn't work", off: "Not listening" };

  function show(v) {
    now = v;
    const on = settings().alerts.killWords;
    for (const id of ["ki-mic", "tk-ki-mic"]) $(id).dataset.mic = on ? v.mic : "off";
    $("tk-ki-mic").querySelector("span").textContent = !on ? "Not listening. A key counts too." : v.mic === "on" ? "Say “I got a kill”" : [MIC[v.mic], v.why].filter(Boolean).join(". ").replace(/\.\./g, ".");
    $("tk-ki-here").textContent = v.here;
    $("tk-ki-of").textContent = v.row > 1 ? `${v.row} in a row` : v.contract == null ? "" : "on this contract";
    $("tk-ki-undo").disabled = !v.here;
    $("ki-mic").querySelector("span").textContent = !on ? "Off: the microphone stays closed" : [MIC[v.mic] ?? "", v.why].filter(Boolean).join(". ").replace(/\.\./g, ".");
    $("ki-here").textContent = v.here;
    $("ki-here-of").textContent = v.contract ? `on “${v.contract}”` : v.contract === "" ? "on this contract" : "without a contract";
    $("ki-total").textContent = v.total;
    $("ki-best").textContent = v.best;
    $("ki-undo").disabled = !v.here;
    $("ki-said").hidden = !on || !v.said;
    if (v.said) {
      $("ki-said-text").textContent = `“${v.said.text}”`;
      $("ki-said-text").nextElementSibling.textContent = v.said.counted ? "counted" : "ignored";
      $("ki-learn").hidden = v.said.counted;
    }
  }
  function renderKills() {
    const s = settings();
    $("ki-on").checked = !!s.alerts.killWords;
    $("ki-always").checked = !!s.killAlways;
    $("ki-words").replaceChildren(...words().map((w) => {
      const b = document.createElement("button");
      b.type = "button"; b.className = "chip"; b.textContent = `${w} ×`; b.title = `Don't count “${w}” any more`;
      b.setAttribute("aria-label", b.title);
      b.onclick = () => put({ killCalls: words().filter((x) => x !== w) });
      return b;
    }));
    if (now) show(now);
  }
  const plain = (t) => t.toLowerCase().replace(/['’]/g, "").replace(/[^\p{L}\p{N}]+/gu, " ").trim();
  const add = (t) => { const w = plain(t); if (w && !words().includes(w)) return put({ killCalls: [...words(), w] }); };
  $("ki-on").onchange = (e) => put({ alerts: { killWords: e.target.checked } });
  $("ki-always").onchange = (e) => put({ killAlways: e.target.checked });
  $("ki-form").onsubmit = (e) => { e.preventDefault(); const t = $("ki-new").value; $("ki-new").value = ""; add(t); };
  $("ki-learn").onclick = () => { if (now?.said) add(now.said.text); };
  for (const what of ["add", "undo"]) for (const id of ["ki", "tk-ki"]) $(`${id}-${what}`).onclick = () => api(`/api/kills/${what}`, {}).then(show).catch((e) => note(e.message));
  es.addEventListener("kills", (e) => show(JSON.parse(e.data)));
  api("/api/kills").then(show).catch(() => {});
  renderKills();
  $("ki-key").onclick = () => setKey("kill");
  onRender(() => {
    keyButton($("ki-key"), "kill", radio.settings.killKey, "counting a kill");
    const kinds = new Map(radio.kinds.map((k) => [k.id, k.group])), l = radio.settings.calls.filter((c) => countsKill(c) || !kinds.has(c.kind) || kinds.get(c.kind) === "fight");
    const key = JSON.stringify(l.map((c) => [c.id, c.name, c.key, countsKill(c)]));
    if ($("ki-calls").dataset.is === key) return;
    $("ki-calls").dataset.is = key;
    $("ki-calls").replaceChildren(...l.map((c) => {
      const t = make("input", { type: "checkbox", checked: countsKill(c) });
      t.onchange = () => putCall(c.id, (x) => { x.kill = t.checked; });
      return make("label", { className: "check" }, t, ` ${c.name}`, make("small", { textContent: c.key || "no key" }));
    }), ...(l.some((c) => c.kind === "down") ? [] : [make("a", { href: "#calls", textContent: "Add “Target down” under Calls and keys" })]));
  });
}
