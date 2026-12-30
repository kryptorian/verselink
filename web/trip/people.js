// Whose spots they are: a colour for each friend whose spots are on your map. The colours are kept on this PC; the names are what your friends typed.
const KEY = "scdash.people", OWN = "#4fd1ff";
const COLOURS = ["#ff9d4d", "#c58bff", "#6fdc6f", "#ff6fa5", "#f2d84b", "#7f9bff", "#ff6b5e", "#3fd9b6", "#d9a679", "#e57cf0", "#a8d84f", "#b8c4d6"];

let kept = {};
try { kept = JSON.parse(localStorage.getItem(KEY)) ?? {}; } catch { /* the first time */ }

/** A person's colour, "" for the player's own: the same from the day they came on the map. */
export function colourOf(name) {
  if (/^#[0-9a-f]{6}$/i.test(kept[name] ?? "")) return kept[name];
  if (!name) return OWN;
  const used = Object.values(kept), free = COLOURS.find((c) => !used.includes(c)) ?? COLOURS[Object.keys(kept).length % COLOURS.length];
  setColour(name, free);
  return free;
}
export function setColour(name, colour) { kept[name] = colour; localStorage.setItem(KEY, JSON.stringify(kept)); }

/** Everyone who marked a spot, the first one first; "": the player. */
export const makers = (b) => [[b.by ?? "", b.saved_ms], ...(b.also ?? [])].sort((x, y) => x[1] - y[1]).map((m) => m[0]);
export const called = (name) => name || "You";

/** A ring around a spot, in the colours of those who marked it. */
export function ringSvg(names, r) {
  const n = names?.length ?? 0;
  return n ? names.map((name, i) => `<circle r="${(r + 2.5).toFixed(1)}" fill="none" stroke="${colourOf(name)}" stroke-width="2.5" pathLength="${n * 10}"${n > 1 ? ` stroke-dasharray="9 ${n * 10 - 9}" stroke-dashoffset="${-i * 10}"` : ""} pointer-events="none"/>`).join("") : "";
}
