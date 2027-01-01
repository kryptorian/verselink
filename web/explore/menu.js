// The menu of the right button on the Exploration map and in the list of spots.
import { openBig } from "../bigpic.js";
import { bodyOf, esc } from "../navview.js";
import { kindIcon } from "../placekinds.js";
import { ask, askText } from "/dialog.js";

let shown = null;
const close = () => { shown?.remove(); shown = null; };

/** `what`: { id } a spot, { id, block } a building of one, { body } a planet, or { at } a place on the ground. */
export function openMenu({ x, y }, what, c) {
  close();
  const s = c.state(), b = what.id != null ? s.bookmarks.find((o) => o.id === what.id) : null, items = [];
  if (what.id != null && !b) return;
  const add = (text, run, cls = "") => items.push({ text, run, cls });
  let head = "", under = "";
  if (b) {
    const n = b.blocks?.length ?? 0, one = what.block != null && b.blocks?.[what.block];
    head = kindIcon(b.kind || "place") + esc(b.name); under = one ? "A building of this place" : esc(b.place || bodyOf(b) || "");
    const save = (blocks) => c.post("blocks", { id: b.id, blocks });
    if (one) {
      add("Edit the buildings", () => c.picture("layout", b.id));
      add("Remove this building", async () => { if (await ask(`Remove this building from ${b.name}?`, { ok: "Remove", danger: true })) save(b.blocks.filter((_, i) => i !== what.block)); }, "bad");
      if (n > 1) add(`Remove all ${n} buildings`, all, "bad");
      add("", null);
    }
    async function all() { if (await ask(`Remove all buildings of ${b.name}? The spot itself stays.`, { ok: "Remove", danger: true })) save([]); }
    add(b.id === c.target() ? "Clear waypoint" : "Set as waypoint", () => c.post("target", { id: b.id === c.target() ? null : b.id }));
    const stop = s.trip?.stops.includes(b.id);
    add(stop ? "Take it off the trip" : "Add to the trip", () => c.post(stop ? "trip_remove" : "trip_add", { id: b.id }));
    add("Show it on the map", () => c.show(b.id));
    add("", null);
    if (!b.space && !one && b.local) {
      add("Move it to where I am", () => c.post("move_here", { id: b.id }));
      add("Move it on the map", () => c.move(b));
      add("", null);
    }
    add("Rename", async () => { const t = await askText("New name", b.name, { ok: "Rename" }); if (t != null) c.post("rename", { id: b.id, name: t }); });
    add("Edit type, note and icons", () => c.edit(b.id));
    if (b.shot) add("Open the picture big", () => openBig(b, b.name));
    add(b.shot ? "Another picture from the Gallery" : "Picture from the Gallery", () => c.pickShot(b));
    if (b.shot) add("Take the picture off", () => c.post("details", { id: b.id, shot: "" }));
    if (!b.space && !one) { add(n ? "Edit the buildings" : "Draw buildings", () => c.picture("layout", b.id)); if (n) add("Remove the buildings", all, "bad"); }
    add("Share", () => c.share(b));
    add("", null);
    add("Delete", async () => { if (await ask(b.found ? `Delete "${b.name}"? It won't come back by itself.` : `Delete "${b.name}"?`, { ok: "Delete", danger: true })) c.post("delete", { id: b.id }); }, "bad");
  } else if (what.body) {
    head = esc(what.body);
    add("Open its map", () => c.openBody(what.body));
    add("Set as waypoint", () => c.aim(what.body));
  } else {
    head = "This place"; under = esc(c.body() ?? "");
    add("Set waypoint here", () => c.pin(what.at, true));
    add("Save a spot here", () => c.pin(what.at, false));
    if (s.spins?.[c.body()]) add("Map the area around here", () => c.survey(what.at));
  }
  const m = shown = document.createElement("div");
  m.className = "ex-menu"; m.setAttribute("role", "menu");
  m.innerHTML = `<div class="ex-menu-head"><b>${head}</b>${under ? `<span>${under}</span>` : ""}</div>${items.map((i, k) => (i.run ? `<button type="button" role="menuitem" data-k="${k}" class="${i.cls}">${esc(i.text)}</button>` : "<hr>")).join("")}`;
  document.body.append(m);
  // At the pointer, but never over the edge of the window; the page may be scaled.
  const z = +document.documentElement.style.zoom || 1, r = m.getBoundingClientRect();
  m.style.left = `${Math.max(4, Math.min(x, innerWidth - r.width - 6)) / z}px`;
  m.style.top = `${Math.max(4, Math.min(y, innerHeight - r.height - 6)) / z}px`;
  const all = [...m.querySelectorAll("button")];
  all[0]?.focus({ preventScroll: true });
  m.addEventListener("contextmenu", (e) => e.preventDefault());
  m.addEventListener("click", (e) => { const i = items[e.target.closest("[data-k]")?.dataset.k]; if (i) { close(); i.run(); } });
  m.addEventListener("keydown", (e) => {
    e.stopPropagation();
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (by) { e.preventDefault(); all[(all.indexOf(document.activeElement) + by + all.length) % all.length].focus(); }
    if (e.key === "Escape" || e.key === "Tab") { e.preventDefault(); close(); }
  });
}
addEventListener("pointerdown", (e) => { if (shown && !shown.contains(e.target)) close(); }, true);
for (const k of ["blur", "resize"]) addEventListener(k, close);
addEventListener("wheel", (e) => { if (shown && !shown.contains(e.target)) close(); }, { passive: true, capture: true });
