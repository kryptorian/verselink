// The panel beside the Exploration map: your spots, quick marks, the map's own settings, the mapping game and your
// position, one tab at a time, so nothing has to be scrolled to under the map.
const TAB = "scdash.mapTab", SIDE = "scdash.mapSide";
const $ = (id) => document.getElementById(id);
const tabs = () => [...document.querySelectorAll(".side-tabs [data-tab]")];

function open(on) {
  $("ex-side").hidden = !on;
  $("side-open").setAttribute("aria-expanded", String(on));
  $("side-open").classList.toggle("on", on);
}
/** Shows this tab, and the panel when it was closed. */
export function showTab(name, keep = true) {
  if (!tabs().some((b) => b.dataset.tab === name)) name = "spots";
  for (const b of tabs()) { const on = b.dataset.tab === name; b.setAttribute("aria-selected", String(on)); b.tabIndex = on ? 0 : -1; $(b.dataset.tab).hidden = !on; }
  if (keep) { open(true); localStorage.setItem(TAB, name); }
}
/** The map as high as what is left of the window, with the page's own edge under it. */
function fit() {
  const wrap = document.querySelector(".gl-wrap"), z = +document.documentElement.style.zoom || 1, top = (wrap.getBoundingClientRect().top + scrollY) / z;
  // Under it: the zoom buttons and the frame of the card and of the page.
  const under = (document.querySelector("main").getBoundingClientRect().bottom - (document.querySelector(".gl-wrap.surveying") ? $("sv-view") : $("gl")).getBoundingClientRect().bottom) / z;
  wrap.style.setProperty("--map-round", `${Math.ceil(top + Math.min(120, Math.max(40, under)))}px`);
}
export function initSide() {
  showTab(localStorage.getItem(TAB) ?? "spots", false);
  open(localStorage.getItem(SIDE) !== "0");
  const fromLink = () => { const n = location.hash.slice(1); if (tabs().some((b) => b.dataset.tab === n)) showTab(n); };
  fromLink(); addEventListener("hashchange", fromLink);
  $("side-open").addEventListener("click", () => { const on = $("ex-side").hidden; open(on); localStorage.setItem(SIDE, on ? "1" : "0"); });
  const bar = document.querySelector(".side-tabs");
  bar.addEventListener("click", (e) => { const t = e.target.closest("[data-tab]")?.dataset.tab; if (t) showTab(t); });
  bar.addEventListener("keydown", (e) => {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[e.key], all = tabs(), i = all.indexOf(document.activeElement);
    if (!by || i < 0) return;
    e.preventDefault(); e.stopPropagation();
    const b = all[(i + by + all.length) % all.length]; showTab(b.dataset.tab); b.focus();
  });
  // Rows above the map come and go (whose spots, icons to find), and the page's head folds.
  const watch = new ResizeObserver(() => requestAnimationFrame(fit));
  for (const el of document.querySelectorAll("header.top, .nv-globe-card > :not(.gl-wrap)")) watch.observe(el);
  addEventListener("resize", () => setTimeout(fit, 200));
  fit();
}
