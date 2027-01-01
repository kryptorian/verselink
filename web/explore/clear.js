// Clears the bases and places that never got a name of their own: off the map, or only their grey buildings.
import { bodyOf, esc } from "../navview.js";
import { kindIcon, KIND_LABEL } from "../placekinds.js";

const KINDS = ["base", "camp", "place", "city", "other"];
/** Named by the app: after its planet or place, with a number. */
export const unnamed = (b) => { const m = /^(.*) \d+$/.exec(b.name); return !!m && [b.place, bodyOf(b), "Location", "Pin"].includes(m[1]); };

export function openClear({ bookmarks, body, post }) {
  const all = bookmarks.filter((b) => !b.by && KINDS.includes(b.kind || "place") && unnamed(b));
  const d = document.createElement("dialog");
  d.className = "card arrange ask sp-clear"; d.setAttribute("aria-labelledby", "sc-head");
  // With a note or a picture somebody cared about it: not ticked by itself.
  const kept = (b) => !!(b.note || b.shot), here = all.filter((b) => bodyOf(b) === body), rest = all.filter((b) => bodyOf(b) !== body);
  const row = (b, on) => `<label class="check"><input type="checkbox" value="${b.id}"${on && !kept(b) ? " checked" : ""}>${kindIcon(b.kind || "place")}<span><b>${esc(b.name)}</b><small>${[KIND_LABEL[b.kind || "place"], bodyOf(b), b.blocks?.length ? `${b.blocks.length} building${b.blocks.length > 1 ? "s" : ""}` : "", b.shot ? "has a picture" : "", b.note ? "has a note" : ""].filter(Boolean).map(esc).join(" · ")}</small></span></label>`;
  d.innerHTML = `<form method="dialog"><h2 id="sc-head">Clear unnamed bases</h2><p>${all.length ? "These never got a name of their own. Spots you named stay. “Undo last mark” brings them back." : "Every base and place on your map has a name of its own, so there is nothing to clear."}</p>
    <div class="sc-list">${here.map((b) => row(b, true)).join("")}${rest.length && here.length ? '<span class="sub">On other planets and moons</span>' : ""}${rest.map((b) => row(b, !here.length)).join("")}</div>
    <div class="row"><button class="btn" type="submit">${all.length ? "Cancel" : "Close"}</button>${all.length ? '<button class="btn" type="button" data-do="blocks">Only remove their buildings</button><button class="btn danger" type="button" data-do="spots"></button>' : ""}</div></form>`;
  const boxes = [...d.querySelectorAll("input")], ids = () => boxes.filter((i) => i.checked).map((i) => +i.value);
  const count = () => {
    const n = ids(), b = d.querySelector("[data-do=spots]"), g = d.querySelector("[data-do=blocks]");
    if (!b) return;
    b.textContent = n.length === 1 ? "Take 1 off the map" : `Take ${n.length} off the map`; b.disabled = !n.length;
    g.disabled = !all.some((x) => n.includes(x.id) && x.blocks?.length);
  };
  d.addEventListener("change", count);
  d.addEventListener("keydown", (e) => e.stopPropagation());
  d.addEventListener("click", (e) => { const what = e.target.closest("[data-do]")?.dataset.do; if (what) { const n = ids(); d.close(); post("clear_spots", { ids: n, blocks: what === "blocks" }); } });
  d.addEventListener("close", () => d.remove(), { once: true });
  document.body.append(d); count(); d.showModal();
}
