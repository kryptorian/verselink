// The mapper game on the Exploration page: points, title, numbers, how far each section of a planet is mapped, and
// the switch for the call-outs. All of it is counted and kept on this PC (mapper.rs).

const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const n = (v) => Math.round(v ?? 0).toLocaleString("en-US");
const few = (v) => (v >= 100 ? n(v) : (v ?? 0).toFixed(1));

export function initMapper(es) {
  const $ = (id) => document.getElementById(id), put = (id, html) => { if ($(id).innerHTML !== html) $(id).innerHTML = html; };
  function show(v) {
    const s = v.session, a = v.all, next = v.next;
    $("mg-chip").textContent = `${n(v.points)} points`;
    put("mg-rank", `<b>${esc(v.rank)}</b><span class="sub">${next ? `${n(next.at - v.points)} points to ${esc(next.name)}` : "The highest title"}</span>`);
    $("mg-bar").firstElementChild.style.width = `${next ? ((v.points - v.from) / (next.at - v.from)) * 100 : 100}%`;
    const rows = [["Points", n(s.points), `best ${n(a.best)}`], ["Area mapped", `${few(s.area_km2)} km²`, `${n(a.area_km2)} km²`], ["Flown low", `${few(s.low_km)} km`, `${n(a.low_km)} km`], ["Driven", `${few(s.drive_km)} km`, `${n(a.drive_km)} km`], ["Near misses", n(s.passes), n(a.passes)], ["Best streak", n(s.streak), n(a.streak)]];
    put("mg-rows", `<tr><th></th><th>Since the app started</th><th>All time</th></tr>${rows.map((r) => `<tr><th>${r[0]}</th><td>${r[1]}</td><td>${r[2]}</td></tr>`).join("")}`);
    put("mg-more", `${n(a.heights)} heights measured, ${n(a.places)} own places, ${n(a.bodies)} planets and moons.${a.lowest_m != null ? ` Lowest pass ${n(a.lowest_m)} m, fastest ${n(a.fastest)} m/s.` : ""}`);
    put("mg-sections", v.sections.length ? v.sections.map((x) => `<li><span>${esc(x.body)} · ${esc(x.name)}</span><span class="bar"><i style="width:${Math.max(1, x.share * 100).toFixed(1)}%"></i></span><b>${x.share < 0.1 ? (x.share * 100).toFixed(1) : Math.round(x.share * 100)}%</b><em>${x.state ?? ""}</em></li>`).join("") : `<li class="sub">Calibrate a planet and fly over it: each planet has 26 sections, and each one gives points as you map it.</li>`);
    $("mg-calls").checked = v.settings.calls;
  }
  const set = async (b) => show(await (await fetch("/api/mapper", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(b) })).json());
  $("mg-calls").addEventListener("change", (e) => set({ calls: e.target.checked }));
  $("mg-restart").addEventListener("click", () => set({ restart: true }));
  es?.addEventListener("mapper", (e) => show(JSON.parse(e.data)));
  fetch("/api/mapper").then((r) => r.json()).then(show).catch(() => {});
}
