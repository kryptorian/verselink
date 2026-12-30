// The saved spots: search, filter by type, sort, and each spot's details (note, screenshot, type).
import { KIND_LABEL, kindIcon } from "../placekinds.js";
import { uiIcon } from "../icons.js";
import { esc, dist, bodyOf, whereNow, isSpace, straight, deedRows } from "../navview.js";
import { fmtLatLon, groundM } from "./globe.js";
import { colourOf, makers, called } from "./people.js";
import { ICONS, chips, iconsOf, pinUrl, shotUrl } from "./pictures.js";
import { bigPictures } from "../bigpic.js";
import { ask, askText } from "/dialog.js";

const $ = (id) => document.getElementById(id);
const when = (ms) => new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

export function initSpots({ state, theirs = () => true, post, share, picture, looking, onList, show }) {
  const SORT = "scdash.spotSort";
  let kind = "all", words = "", sort = localStorage.getItem(SORT) || "new", late = false, listed = [];
  const open = new Set();
  $("sp-sort").value = sort;
  if ($("sp-sort").selectedIndex < 0) $("sp-sort").value = sort = "new";

  /** How far a spot is from you, or null when the app can't tell (another planet, not calibrated). */
  function away(b, here) {
    const { fix } = state();
    if (here && b.local && b.frame === here.frame) return isSpace(b.frame) ? straight(here.pos, b.local) : groundM(here.pos, b.local);
    if (fix && !fix.local && !b.local && bodyOf(fix) === bodyOf(b)) return Math.hypot(fix.pos.x - b.pos.x, fix.pos.y - b.pos.y, fix.pos.z - b.pos.z);
    return null;
  }

  function render() {
    // Typing in a note or picking a type: not now, or it would be lost.
    if ($("nv-list").contains(document.activeElement) && document.activeElement.matches("textarea, select")) { late = true; return; }
    late = false;
    const { target, trip, people } = state(), bookmarks = state().bookmarks.filter(theirs), here = whereNow(state());
    $("nv-count").textContent = `${bookmarks.length}`;
    $("sp-tools").hidden = !bookmarks.length;
    const kinds = ["all", ...Object.keys(KIND_LABEL).filter((k) => bookmarks.some((b) => (b.kind || "place") === k))];
    if (!kinds.includes(kind)) kind = "all";
    $("nv-filter").innerHTML = kinds.length > 2 ? kinds.map((k) => `<button class="chip-btn${k === kind ? " on" : ""}" data-k="${k}" aria-pressed="${k === kind}">${k === "all" ? "All" : kindIcon(k) + KIND_LABEL[k]}</button>`).join("") : "";
    const find = words.toLowerCase().split(/\s+/).filter(Boolean);
    const rows = bookmarks.filter((b) => {
      const text = [b.name, b.note, b.look?.about, ...iconsOf(b).map((k) => ICONS[k][0]), b.ore, b.place, bodyOf(b), ...(people?.length ? makers(b).map(called) : []), KIND_LABEL[b.kind || "place"]].join(" ").toLowerCase();
      return (kind === "all" || (b.kind || "place") === kind) && find.every((w) => text.includes(w));
    }).map((b) => ({ b, d: away(b, here) }));
    rows.sort({ new: (x, y) => y.b.saved_ms - x.b.saved_ms || y.b.id - x.b.id, near: (x, y) => (x.d ?? Infinity) - (y.d ?? Infinity) || y.b.id - x.b.id, name: (x, y) => x.b.name.localeCompare(y.b.name, undefined, { numeric: true }), body: (x, y) => bodyOf(x.b).localeCompare(bodyOf(y.b)) || x.b.name.localeCompare(y.b.name) }[sort]);
    listed = rows.map((r) => r.b);
    onList();
    $("sp-near").textContent = sort === "near" && !here ? "Type /showlocation in space or on a calibrated planet to sort by distance." : "";
    const ul = $("nv-list");
    if (!rows.length) { ul.innerHTML = `<li class="sub">${bookmarks.length ? "No spot fits." : "Nothing saved yet."}</li>`; return; }
    ul.innerHTML = rows.map(({ b, d }) => {
      const k = b.kind || "place", stop = trip?.stops.includes(b.id), on = b.id === target;
      const where = [bodyOf(b) && bodyOf(b) !== b.place ? [bodyOf(b), b.place].filter(Boolean).join(" · ") : b.place || "Unknown place", b.local && !b.space ? fmtLatLon(b.local) : null, when(b.saved_ms)].filter(Boolean).map(esc).join(" · ");
      return `<li class="sp${on ? " on" : ""}" data-id="${b.id}"><div class="sp-row">${kindIcon(k)}
        ${b.shot ? `<button type="button" class="sp-thumb big-of" title="Click to open it big" aria-label="Open the picture of ${esc(b.name)}"><img src="${esc(pinUrl(b))}" alt="" loading="lazy"></button>` : ""}
        <div class="grow"><button type="button" class="nv-name" data-act="show" title="Show it on the map">${esc(b.name)}</button>
          <span class="sub">${KIND_LABEL[k] ?? KIND_LABEL.other}${b.ore ? `: <b>${esc(b.ore)}</b> <a href="/mining/">ore info ›</a>` : ""}${b.jump ? " · quantum destination" : ""}${b.found ? " · discovered" : ""}${b.near ? " · <b>about here</b>" : ""} · ${where}</span>
          ${people?.length ? `<span class="sub">Marked by ${makers(b).map((n) => `<i class="who-dot" style="background:${colourOf(n)}"></i>${esc(called(n))}`).join(", ")}</span>` : ""}
          ${b.look?.about ? `<span class="sp-note">${esc(b.look.about)}</span>` : ""}${b.note ? `<span class="sp-note">${esc(b.note)}</span>` : ""}${iconsOf(b).length ? `<span class="pic-chips small">${chips({ ...b, look: { icons: b.look.icons } }, { press: false })}</span>` : ""}</div>
        ${d != null ? `<span class="sp-far">${dist(d)}</span>` : ""}
        <button class="btn small ${on ? "primary" : ""}" data-act="target">${on ? "◎ Waypoint" : "Set waypoint"}</button>
        <button class="btn small${stop ? " on" : ""}" data-act="trip" aria-pressed="${!!stop}">${stop ? "✓ In trip" : "＋ Trip"}</button>
        <button class="btn small" data-act="more" aria-expanded="${open.has(b.id)}">Details</button></div>
        ${open.has(b.id) ? `<div class="sp-more">${b.deeds ? `<div class="sp-deeds"><b>What happened here</b>${deedRows(b.deeds).map(([k, t]) => `<div><span class="sub">${k}</span> ${t}</div>`).join("")}<button class="btn small ghost" data-act="forget">Forget it</button></div>` : ""}
          <label class="sp-notebox">Note <textarea maxlength="500" rows="3" placeholder="Why you saved it, what to bring, how to land…">${esc(b.note)}</textarea></label>
          <div class="sp-shot">${b.shot ? `<button type="button" class="big-of" title="Click to open it big"><img src="${esc(pinUrl(b))}" alt="Picture of ${esc(b.name)}"></button>` : ""}<div><button class="btn small pc-only" data-act="shot">${b.shot ? "Another from the Gallery" : "Picture from the Gallery"}</button>${b.shot ? `<button class="btn small ghost" data-act="noshot">Take it off</button>` : ""}</div>${b.shot ? `<div class="pc-only"><button class="btn small" data-act="describe">Describe with AI</button><button class="btn small" data-act="cut">Cut</button><button class="btn small" data-act="discord">Post on Discord</button></div><p class="pic-busy">${looking()?.id === b.id ? esc(looking().text) : ""}</p>` : ""}</div>
          <div class="sp-acts"><span class="sub">What is here:</span><span class="pic-chips">${chips(b, { all: true })}</span></div>
          <div class="sp-acts"><label class="field-inline">Type <select class="nv-kind-pick">${Object.entries(KIND_LABEL).map(([v, l]) => `<option value="${v}"${v === k ? " selected" : ""}>${l}</option>`).join("")}</select></label>
          <button class="btn small nv-jump${b.jump ? " on" : ""}" data-act="jump" aria-pressed="${!!b.jump}" title="Can you quantum travel here in the game? Marked spots are used to suggest a faster way.">${b.jump ? `${uiIcon("quantum")}Quantum destination` : "Not a quantum destination"}</button>
          <button class="btn small${b.space ? " on" : ""}" data-act="space" aria-pressed="${!!b.space}" title="A marker in space stays at one point of the star system. A spot on a planet or moon turns with it.">${b.space ? "Marker in space" : "Not in space"}</button>
          ${b.near ? `<button class="btn small" data-act="here" title="Uses your last /showlocation as its position">I'm there now</button>` : ""}${b.space ? "" : `<button class="btn small" data-act="layout" title="Put grey blocks where the buildings are">▦ ${b.blocks?.length ? "Layout" : "Draw layout"}</button>`}<button class="btn small" data-act="share">Share</button><button class="btn small" data-act="rename">Rename</button><button class="btn small ghost" data-act="delete">Delete</button></div></div>` : ""}</li>`;
    }).join("");
    // A picture that was deleted, or on a tablet (it never gets your screenshots).
    ul.querySelectorAll("img").forEach((i) => i.addEventListener("error", () => { (i.closest(".big-of") ?? i).hidden = true; }));
  }

  const spotOf = (e) => state().bookmarks.find((b) => b.id === Number(e.target.closest("li[data-id]")?.dataset.id));
  const ul = $("nv-list");
  bigPictures(ul, ".big-of", (i) => { const b = spotOf({ target: i }); return { b, name: b?.name }; });
  ul.addEventListener("click", async (e) => {
    const act = e.target.closest("button")?.dataset.act, k = e.target.closest("[data-icon]")?.dataset.icon, b = (act || k) && spotOf(e);
    if (!b) return;
    if (k) picture("icon", b.id, k);
    if (["describe", "cut", "discord", "layout"].includes(act)) picture(act, b.id);
    if (act === "show") show?.(b.id);
    if (act === "target") post("target", { id: b.id === state().target ? null : b.id });
    if (act === "trip") post(state().trip.stops.includes(b.id) ? "trip_remove" : "trip_add", { id: b.id });
    if (act === "more") { if (!open.delete(b.id)) open.add(b.id); render(); }
    if (act === "jump") post("jump", { id: b.id, on: !b.jump });
    if (act === "space") post("space", { id: b.id, on: !b.space });
    if (act === "here") post("move_here", { id: b.id });
    if (act === "forget" && await ask(`Forget what happened at "${b.name}"? The spot stays.`, { ok: "Forget", danger: true })) post("forget_deeds", { id: b.id });
    if (act === "share") share(b);
    if (act === "shot") pickShot(b);
    if (act === "noshot") post("details", { id: b.id, shot: "" });
    if (act === "rename") { const n = await askText("New name", b.name, { ok: "Rename" }); if (n != null) post("rename", { id: b.id, name: n }); }
    if (act === "delete" && await ask(b.found ? `Delete "${b.name}"? It won't come back by itself.` : `Delete "${b.name}"?`, { ok: "Delete", danger: true })) { open.delete(b.id); post("delete", { id: b.id }); }
  });
  ul.addEventListener("change", async (e) => {
    const b = spotOf(e);
    if (e.target.matches("textarea")) post("details", { id: b.id, note: e.target.value });
    if (e.target.matches(".nv-kind-pick")) {
      const k = e.target.value;
      e.target.blur();
      post("kind", { id: b.id, kind: k, ore: k === "mining" ? (await askText("Ore (optional)", b.ore || "")) ?? "" : "" });
    }
  });
  ul.addEventListener("focusout", () => setTimeout(() => { if (late) render(); }, 200));
  $("nv-filter").addEventListener("click", (e) => { const b = e.target.closest("[data-k]"); if (b) { kind = b.dataset.k; render(); } });
  $("sp-find").addEventListener("input", (e) => { words = e.target.value; render(); });
  $("sp-sort").addEventListener("change", (e) => { sort = e.target.value; localStorage.setItem(SORT, sort); render(); });

  // ---- one of your own screenshots, from the Gallery; the ones from when you saved the spot first
  async function pickShot(b) {
    const box = $("ps-list"), dlg = $("ps-dialog");
    box.innerHTML = `<p class="sub">Loading…</p>`;
    dlg.showModal();
    const v = await fetch("/api/gallery").then((r) => (r.ok ? r.json() : null)).catch(() => null);
    const items = v?.items ?? [];
    if (!items.length) { box.innerHTML = `<p class="sub">No screenshots found. ${v ? `Pick the game's ScreenShots folder on the <a href="/gallery/">Gallery page</a>.` : "They're only available on the PC."}</p>`; return; }
    const near = (i) => Math.abs(i.modifiedMs - b.saved_ms) < 30 * 60000;
    const list = [...items.filter(near).sort((x, y) => Math.abs(x.modifiedMs - b.saved_ms) - Math.abs(y.modifiedMs - b.saved_ms)), ...items.filter((i) => !near(i))].slice(0, 120);
    box.innerHTML = list.map((i) => `<button type="button" data-s="${esc(`${i.src}/${i.name}`)}"><img src="${esc(shotUrl("thumb", `${i.src}/${i.name}`))}" alt="${esc(i.name)}" loading="lazy"><span>${near(i) ? "Around when you saved it" : when(i.modifiedMs)}</span></button>`).join("");
    box.onclick = (e) => { const s = e.target.closest("[data-s]")?.dataset.s; if (s) { dlg.close(); post("details", { id: b.id, shot: s }); } };
  }

  return {
    render, listed: () => listed, pickShot,
    /** Opens a spot's details in the list, whatever was searched for. */
    edit(id) {
      kind = "all"; words = $("sp-find").value = ""; open.add(id); render();
      const li = ul.querySelector(`li[data-id="${id}"]`);
      li?.scrollIntoView({ block: "nearest" }); li?.querySelector("textarea")?.focus({ preventScroll: true });
    },
  };
}
