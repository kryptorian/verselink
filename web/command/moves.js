// What moves on the round squad table, picked by each player for themselves on this device: everything, only the
// voices, or nothing, and with everything each part on its own. A pick counts also in Performance Mode. Without one
// the table follows the other settings, as before.
const KEY = "scdash.table.moves.v1", OLD = "scdash.command.waves.v1";
export const PARTS = [["sweep", "Radar beam", "Goes around the table and lights each pilot"], ["globe", "Station globe", "Turns and glows"], ["rings", "Sound rings", "A calm swell while nobody talks"], ["lines", "Sparks on the lines", "From pilot to Command, and to whoever needs help"], ["alarm", "Support call", "Orange rings from whoever asks"], ["voice", "Voice waves", "Run to whoever hears them"]];
const MODES = [["all", "On"], ["voice", "Only voices"], ["off", "Off"]];
const told = [];
export const onPick = (f) => told.push(f);
let now = null;
function read() {
  if (now) return now;
  try { now = JSON.parse(localStorage.getItem(KEY)); } catch { /* storage blocked */ }
  return now = { mode: MODES.some(([m]) => m === now?.mode) ? now.mode : "", off: Array.isArray(now?.off) ? now.off : [] };
}
function save(x) {
  now = x;
  try { x.mode || x.off.length ? localStorage.setItem(KEY, JSON.stringify(x)) : localStorage.removeItem(KEY); } catch { /* storage blocked */ }
  for (const f of told) f();
}
addEventListener("storage", (e) => { if (e.key === KEY || e.key === null) { now = null; for (const f of told) f(); } });
export const picked = () => read().mode !== "";
/** "all", "voice" or "off". */
export function mode() {
  const m = read().mode, c = document.documentElement.classList;
  if (m) return m;
  if (c.contains("perf")) return "voice";
  if (c.contains("hud-off")) { try { return localStorage.getItem(OLD) === "on" ? "voice" : "off"; } catch { return "off"; } }
  return c.contains("hud-still") ? "voice" : "all";
}
export const part = (k) => { const m = mode(); return m === "all" ? !read().off.includes(k) : m === "voice" && k === "voice"; };

const h = (tag, a = {}, ...kids) => { const e = Object.assign(document.createElement(tag), a); e.append(...kids); return e; };
let box = null;
/** The settings of these animations in a window of their own, the same one on every page. */
export function openMoves() {
  if (!box) {
    const modes = h("div", { className: "mv-modes" }), note = h("p", { className: "mv-note" }), parts = h("fieldset", { className: "mv-parts" }), auto = h("button", { type: "button", className: "mv-b", textContent: "Follow my other settings" }), done = h("button", { type: "button", className: "mv-b go", textContent: "Done" });
    modes.setAttribute("role", "group"); modes.setAttribute("aria-label", "Animations of the squad table");
    const set = (x) => { save({ ...read(), ...x }); show(); };
    for (const [m, t] of MODES) { const b = h("button", { type: "button", textContent: t, onclick: () => set({ mode: m }) }); b.dataset.m = m; modes.append(b); }
    parts.append(h("legend", { textContent: "What moves" }), ...PARTS.map(([k, t, d]) => { const i = h("input", { type: "checkbox", onchange: () => { const off = new Set(read().off); i.checked ? off.delete(k) : off.add(k); set({ mode: "all", off: [...off] }); } }); i.dataset.k = k; return h("label", {}, i, h("span", {}, h("b", { textContent: t }), h("small", { textContent: d }))); }));
    auto.onclick = () => set({ mode: "" });
    done.onclick = () => box.close();
    box = h("dialog", { className: "mv" }, h("h2", { textContent: "Squad table animations", id: "mv-h" }), modes, note, parts, h("div", { className: "mv-row" }, auto, done));
    box.setAttribute("aria-labelledby", "mv-h");
    box.addEventListener("click", (e) => { if (e.target === box) box.close(); });
    document.body.append(box);
    onPick(() => { if (box.open) show(); });
  }
  const show = box.show_ ??= () => {
    const m = mode();
    for (const b of box.querySelectorAll(".mv-modes button")) b.setAttribute("aria-pressed", String(b.dataset.m === m));
    for (const i of box.querySelectorAll("input")) i.checked = m === "all" ? !read().off.includes(i.dataset.k) : m === "voice" && i.dataset.k === "voice";
    box.querySelector("fieldset").disabled = m !== "all";
    const say = { all: "Pick below what you want to see.", voice: "The table stands still until somebody speaks. The least work for your PC next to Off.", off: "Nothing moves. Whoever speaks still gets a white frame." }[m];
    box.querySelector(".mv-note").textContent = `${say} ${picked() ? "Your choice counts also in Performance Mode, on this device." : "This follows Performance Mode and your Animations setting until you pick something."}`;
    box.querySelector(".mv-row .mv-b").hidden = !picked();
  };
  show();
  box.showModal();
}
/** What is set now, in a word, for a button or a row of settings. */
export const inWords = () => ({ all: "On", voice: "Only voices", off: "Off" })[mode()];
