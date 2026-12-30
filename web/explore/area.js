// Ground nobody has flown over yet: the player marks three or more corners around an area, and the app works out
// its heights from them (nav/areas.rs) until someone flies there. Nothing of it leaves this PC.
import { latLon } from "../trip/globe.js";
import { metres } from "../trip/heights.js";
import { ask } from "/dialog.js";

const KEEP = "scdash.map.corners", MOST = 12;
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const km = (m) => (m >= 1000 ? `${Math.round(m / 1000)} km` : `${Math.round(m)} m`);

/** `ctx`: { state(), post(action, body), say(text, ok), draw() the map, reload() the heights }. */
export function initArea(ctx) {
  const $ = (id) => document.getElementById(id), box = $("gl-area"), done = $("gl-areas");
  // What is being marked: { body, list: [{ id } a spot, or { lat, lon }, h: the height typed] }. Kept while you fly to the corners.
  let mark = null, heights = [], can = false, now = "", shown = "", tick = 0;
  try { mark = JSON.parse(localStorage.getItem(KEEP)); } catch { /* none */ }
  const spot = (c) => ctx.state().bookmarks.find((b) => b.id === c.id);
  const ask4 = () => mark.list.map(({ id, lat, lon, h }) => ({ ...(id != null ? { id } : { lat, lon }), ...(h != null ? { h } : {}) }));

  async function changed() {
    if (mark) localStorage.setItem(KEEP, JSON.stringify(mark)); else localStorage.removeItem(KEEP);
    ctx.draw(); show();
    if (!mark?.list.length) { heights = []; return; }
    const n = ++tick, r = await fetch("/api/nav/corners", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ body: mark.body, corners: ask4() }) }).then((x) => x.json()).catch(() => null);
    if (n === tick && r?.ok) { heights = r.heights; show(); }
  }
  function show() {
    const on = can && mark?.body === now;
    box.hidden = !on;
    $("gl-fill").hidden = !can || on;
    if (!on) { shown = ""; return; }
    const list = mark.list, blind = list.filter((c, i) => heights[i] == null).length;
    const html = `<p><b>Estimate terrain.</b> ${list.length < 3 ? "Click three or more corners around the area, on the map or on spots you saved." : `${list.length} corners.`} A corner is as high as you measured there. Where you haven't been, type a height, leave it open, or fly there.</p>
      ${list.length ? `<ol>${list.map((c, i) => `<li><b>${i + 1}</b><span>${c.id != null ? esc(spot(c)?.name ?? "Spot is gone") : "Place on the map"}</span>${heights[i] != null && c.h == null ? `<span>${metres(heights[i])}</span>` : `<input type="number" step="10" data-h="${i}" value="${c.h ?? ""}" placeholder="height, m" aria-label="Height of corner ${i + 1} in metres">`}<button class="btn small ghost" type="button" data-off="${i}" aria-label="Take corner ${i + 1} off">✕</button></li>`).join("")}</ol>` : ""}
      <div><button class="btn small primary" type="button" data-do="fill"${list.length < 3 || blind === list.length ? " disabled" : ""}>Fill the area</button>${list.length ? `<button class="btn small" type="button" data-do="fly" title="Makes a trip of the corners, so the compass and the Live terrain overlay lead you from one to the next">Fly to the corners</button>` : ""}<button class="btn small ghost" type="button" data-do="cancel">Cancel</button></div>`;
    // Not while a height is being typed.
    if (html !== shown && !box.contains(document.activeElement?.closest?.("input"))) { shown = html; box.innerHTML = html; }
  }
  /** The corners become the stops of a trip; places on the map are saved as pins for it. */
  async function fly() {
    const trip = ctx.state().trip;
    if (trip?.stops.length && !(await ask("Replace the trip you planned with these corners?", { ok: "Replace it" }))) return;
    for (const [i, c] of mark.list.entries()) {
      if (c.id != null) continue;
      const v = await ctx.post("pin", { body: mark.body, lat: c.lat, lon: c.lon });
      if (!v.ok) return;
      mark.list[i] = { id: v.target, ...(c.h != null ? { h: c.h } : {}) };
    }
    changed();
    if (trip?.stops.length) await ctx.post("trip_clear");
    const v = await ctx.post("trip_add", { ids: mark.list.map((c) => c.id) });
    if (v.ok && (await ctx.post("trip_start")).ok) ctx.say("Off to the corners: the next one shows on your compass and in the Live terrain overlay. Fly low over each, then come back here and press “Fill the area”.");
  }
  $("gl-fill").addEventListener("click", () => { mark = { body: now, list: [] }; heights = []; changed(); });
  box.addEventListener("click", async (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    if (b.dataset.off != null) { mark.list.splice(Number(b.dataset.off), 1); heights = []; changed(); return; }
    if (b.dataset.do === "cancel") { mark = null; changed(); }
    if (b.dataset.do === "fly") fly();
    if (b.dataset.do === "fill") { const v = await ctx.post("estimate", { body: mark.body, corners: ask4() }); if (v.ok) { mark = null; changed(); ctx.reload(); } }
  });
  box.addEventListener("change", (e) => {
    const c = mark?.list[e.target.dataset.h], h = e.target.value.trim();
    if (!c) return;
    if (h === "" || !Number.isFinite(Number(h))) delete c.h; else c.h = Number(h);
    e.target.blur(); shown = ""; changed();
  });
  done.addEventListener("click", async (e) => { const id = Number(e.target.closest("button")?.dataset.area); if (id && (await ctx.post("drop_estimate", { body: now, id })).ok) ctx.reload(); });

  let had = "";
  return {
    /** The map takes clicks as corners now. */
    on: (body) => can && mark?.body === body,
    corners: () => mark.list.map((c) => { const b = c.id != null ? spot(c) : null; return b?.local ? latLon(b.local) : c.lat != null ? c : null; }).filter(Boolean),
    corner(c) {
      if (c.id != null && mark.list.some((x) => x.id === c.id)) return;
      if (mark.list.length >= MOST) { ctx.say(`${MOST} corners at most.`, false); return; }
      mark.list.push(c); changed();
    },
    /** `may`: a calibrated planet with your own map; `areas`: what is estimated there. */
    render(body, may, areas) {
      const other = body !== now || may !== can;
      now = body; can = may;
      done.hidden = !may || !areas.length;
      const html = areas.map((a) => `<span><i></i>Estimated, ${km(a.size)} across, ${Math.round(a.done * 100)}% measured<button class="btn small ghost" type="button" data-area="${a.id}" aria-label="Take this estimate off">✕</button></span>`).join("");
      if (html !== had) { had = html; done.innerHTML = html; }
      if (other && mark?.body === body) changed(); else show();
    },
  };
}
