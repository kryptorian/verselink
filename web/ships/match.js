// Finds the ship the game says you're in ("Drake Cutlass Black" / "DRAK_Cutlass_Black") in list.js.
import { SHIPS } from "./list.js";

export const ships = SHIPS.map(([name, group, l, w, h, concept]) => ({ name, group, size: [l, w, h], concept: !!concept }));

const MAKERS = "aegs aegis anvl anvil aopoa xian argo banu cnou co consolidated outland crus crusader drak drake espr esperia gama gatac glsn grey greys market grin greycat krig kruger misc intergalactic mrai mirai orig origin rsi roberts space industries tmbl tumbril vncl vanduul".split(" ");
const words = (s) => String(s ?? "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/['’.]/g, "")
  .replace(/_/g, " ").replace(/\bmk ?([ivx]+|\d)\b/g, (_, n) => `mk${{ i: 1, ii: 2, iii: 3, iv: 4, v: 5 }[n] ?? n}`)
  .split(/[^a-z0-9]+/).filter((w) => w && !MAKERS.includes(w));
const index = ships.map((s) => ({ s, w: words(s.name) }));

function best(text) {
  const have = words(text);
  if (!have.length) return null;
  let top = null;
  for (const { s, w } of index) {
    const hit = w.filter((x) => have.includes(x)).length;
    if (!hit || !have.includes(w[0]) && !have.some((x) => w.includes(x) && x.length > 3 && !/^mk/.test(x))) continue;
    const score = hit / new Set([...w, ...have]).size;
    if (!top || score > top.score) top = { s, score };
  }
  return top;
}

export function findShip(name, className) {
  const a = best(name), b = best(className);
  const top = !a || (b && b.score > a.score) ? b : a;
  return top && top.score >= 0.34 ? top.s : null;
}

// For a ship that isn't in the list: the right kind of design, with no size claimed.
export const fallbackGroup = (type) => (/GROUND/.test(type ?? "") ? "rover" : /GRAVLEV/.test(type ?? "") ? "bike" : "shuttle");
