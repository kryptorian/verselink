// Colour theme (Settings). Runs before the page is drawn, so a page never
// flashes in another theme. No theme set = the original look. Saved on this device only.
(() => {
  const THEMES = ["glass", "amber", "carbon", "nebula"];
  const apply = () => {
    let t = null;
    try { t = localStorage.getItem("scdash.theme"); } catch { /* storage blocked: original look */ }
    // In a ship with its own look (Engineering page): that one, until you get out.
    if (ship?.theme) t = ship.theme;
    if (THEMES.includes(t)) document.documentElement.dataset.theme = t;
    else delete document.documentElement.dataset.theme;
    window.scdashTint?.(ship?.theme === "own" ? ship.colour : null);
  };
  // The look linked to the ship you're in {ship, theme, colour}. The app says when it changes
  // (common.js); the last one is remembered so the next page starts in it.
  let ship = null;
  try { ship = JSON.parse(localStorage.getItem("scdash.shipLook")); } catch { /* none */ }
  window.scdashShipLook = (v) => {
    ship = v?.theme ? v : null;
    try { if (ship) localStorage.setItem("scdash.shipLook", JSON.stringify(ship)); else localStorage.removeItem("scdash.shipLook"); } catch { /* storage blocked */ }
    apply();
  };
  // The overlays (over the game and in OBS) follow this theme but can't read this storage, so the
  // app on this PC is told: when the theme changes, and once for a theme picked before 0.4.88.
  const share = async () => {
    if (!["127.0.0.1", "localhost"].includes(location.hostname)) return; // a tablet keeps its own theme
    try {
      const t = localStorage.getItem("scdash.theme") ?? "";
      if (t === (localStorage.getItem("scdash.themeShared") ?? "")) return;
      const r = await fetch("/api/overlay-theme", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ app: t || "default" }) });
      if (r.ok) localStorage.setItem("scdash.themeShared", t);
    } catch { /* storage blocked or app restarting: tried again on the next page */ }
  };
  // Performance Mode, for PCs with little to spare beside the game: no animations, simple vitals, fewer
  // updates, light overlays. The player's own choices stay saved and come back when it is switched off.
  // The app on this PC keeps it for the overlays; a tablet has its own.
  const local = ["127.0.0.1", "localhost"].includes(location.hostname);
  const keepPerf = (on) => { try { if (on) localStorage.setItem("scdash.perf", "1"); else localStorage.removeItem("scdash.perf"); } catch { /* storage blocked */ } };
  try { document.documentElement.classList.toggle("perf", localStorage.getItem("scdash.perf") === "1"); } catch { /* storage blocked: off */ }
  window.scdashPerfNow = (v) => { if (local && typeof v?.light === "boolean") keepPerf(v.light); }; // switched on another page: counts from the next page on
  window.scdashSetPerf = async (on) => {
    if (local) {
      const r = await fetch("/api/overlay-theme", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ light: on }) });
      if (!r.ok) throw new Error("The app didn't save it.");
    }
    keepPerf(on);
    location.reload();
  };
  apply();
  share();
  fetch("/api/ship-look").then((r) => (r.ok ? r.json() : null)).then((v) => v && window.scdashShipLook(v)).catch(() => {});
  window.addEventListener("storage", (e) => { if (e.key === "scdash.theme" || e.key === null) apply(); if (e.key === "scdash.shipLook") { try { ship = JSON.parse(e.newValue); } catch { ship = null; } apply(); } });
  window.scdashApplyTheme = () => { apply(); share(); };
})();
