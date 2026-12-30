// Multi-stop trip card: the stops in order, how far each is, and where you are in it. The app moves
// its own waypoint when you arrive (nav/trip.rs); nothing is pressed in the game.
import { kindIcon } from "../placekinds.js";
import { uiIcon } from "../icons.js";
import { esc, dist } from "../navview.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);
const RADII = [100, 250, 500, 1000, 2000, 5000];

export function initPlanner({ state, post }) {
  $("tp-order").addEventListener("click", () => post("trip_order"));
  $("tp-clear").addEventListener("click", async () => { if (await ask("Take all stops off the trip? Your saved spots stay.", { ok: "Clear stops" })) post("trip_clear"); });
  $("tp-loop").addEventListener("change", (e) => post("trip_set", { looping: e.target.checked }));
  $("tp-radius").innerHTML = RADII.map((r) => `<option value="${r}">${dist(r)}</option>`).join("");
  $("tp-radius").addEventListener("change", (e) => post("trip_set", { radius_m: +e.target.value }));
  $("tp-go").addEventListener("click", (e) => { const a = e.target.closest("[data-a]")?.dataset.a; if (a) post(a); });
  $("tp-list").addEventListener("click", (e) => {
    const b = e.target.closest("[data-a]"), id = Number(b?.closest("li").dataset.id);
    if (b?.dataset.a === "remove") post("trip_remove", { id });
    else if (b) post("trip_move", { id, by: b.dataset.a === "up" ? -1 : 1 });
  });
  return { render() {
    const s = state(), t = s.trip;
    if (!t) return;
    const n = t.stops.length;
    $("tp-chip").textContent = !n ? "No stops" : t.started ? `Stop ${t.at + 1} of ${n}${t.looping ? ` · round ${t.laps + 1}` : ""}` : `${n} stop${n > 1 ? "s" : ""}`;
    $("tp-empty").hidden = n > 0;
    $("tp-opts").hidden = !n;
    $("tp-loop").checked = t.looping;
    const rs = $("tp-radius");
    if (document.activeElement !== rs) {
      if (![...rs.options].some((o) => +o.value === t.radius_m)) rs.add(new Option(dist(t.radius_m), t.radius_m));
      rs.value = t.radius_m;
    }
    $("tp-order").hidden = t.auto || n < 3;
    const btn = (a, l, cls = "") => `<button class="btn ${cls}" type="button" data-a="${a}">${l}</button>`;
    $("tp-go").innerHTML = !t.started ? (n > 1 ? btn("trip_start", "Start trip", "primary") : "")
      : (t.on ? btn("stop_next", "Next stop ▸", "primary") + btn("stop_previous", "◂ Previous") : btn("trip_resume", "Back to the trip", "primary")) + btn("trip_end", "End trip", "ghost");
    $("tp-list").innerHTML = t.stops.map((id, i) => {
      const b = s.bookmarks.find((x) => x.id === id);
      if (!b) return "";
      const now = t.started && i === t.at, leg = t.legs[i];
      const far = leg != null ? `${dist(leg)} from ${i ? "the stop before" : "the last stop"}` : i ? "distance unknown (other planet, or not calibrated)" : "";
      return `<li data-id="${id}" class="${now ? "on" : ""}${t.started && i < t.at ? " done" : ""}"><b class="tp-n">${t.started && i < t.at ? "✓" : i + 1}</b>${kindIcon(b.kind || "place")}<div class="grow"><b class="nv-name">${esc(b.name)}</b><span class="sub">${[now ? "heading here" : "", b.ore ? esc(b.ore) : "", far].filter(Boolean).join(" · ")}</span></div>
        <button class="btn small" type="button" data-a="up" aria-label="Earlier" title="Earlier"${i ? "" : " disabled"}>▴</button><button class="btn small" type="button" data-a="down" aria-label="Later" title="Later"${i < n - 1 ? "" : " disabled"}>▾</button><button class="btn small ghost" type="button" data-a="remove" aria-label="Take off the trip" title="Take off the trip">✕</button></li>`;
    }).join("");
    $("tp-sum").innerHTML = !n ? "" : `${t.total_m != null && n > 1 ? `${t.looping ? "One round" : "All stops"}: <b>${dist(t.total_m)}</b> as the crow flies. ` : ""}${t.auto ? (n > 2 ? "Put in a short order by the app; move a stop to choose your own." : "") : "Your own order."}${t.started && !t.on ? ` <span class="nv-warn">${uiIcon("warning")}Your waypoint is another spot, so the trip waits.</span>` : ""}`;
  } };
}
