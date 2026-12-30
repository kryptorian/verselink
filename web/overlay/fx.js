// How the compass and waypoint overlays come and go, and the scan at each /showlocation.
// "full": they open like a hologram and scan; "light": a short fade; "off": nothing moves.
// Between scans nothing runs, so an overlay that just stands there costs no drawing.
const SCAN_MS = 1700, FRESH_MS = 4000;

export function overlayFx(panel, mode = "full", { iris = false, shown = !panel.hidden, slow = 0 } = {}) {
  const full = mode !== "light" && mode !== "off";
  let on = shown, run = [], at = null, off = 0;
  panel.classList.add("fx");
  panel.classList.toggle("fx-full", full);
  const stop = () => { for (const a of run) a.cancel(); run = []; panel.querySelector(":scope > .fx-lines")?.remove(); };
  /** Opens (or closes) from a bright line in the middle; `iris`: from a point, for the see-through one. */
  function play(open) {
    stop();
    const time = { duration: open ? 700 : 480, easing: "cubic-bezier(.3, .7, .2, 1)", fill: open ? "backwards" : "both" }, turn = (k) => (open ? k : [...k].reverse());
    const go = (e, k, more = {}) => { const a = e.animate(turn(k), { ...time, ...more }); run.push(a); return a; };
    if (!full) return go(panel, [{ opacity: 0 }, { opacity: 1 }], { duration: open ? 250 : slow || 350 });
    const last = iris
      ? go(panel, [{ clipPath: "circle(0px at 50% 50%)" }, { clipPath: "circle(72% at 50% 50%)" }])
      : go(panel, [{ clipPath: "inset(49.6% 50% 49.6% 50%)" }, { clipPath: "inset(49.6% 0% 49.6% 0%)", offset: 0.35 }, { clipPath: "inset(0% 0% 0% 0%)" }]);
    if (open) go(panel, [{ opacity: 0.4 }, { opacity: 1, offset: 0.4 }, { opacity: 0.55, offset: 0.5 }, { opacity: 1, offset: 0.62 }, { opacity: 0.75, offset: 0.72 }, { opacity: 1 }], { easing: "linear" });
    if (!iris) {
      const lines = document.createElement("div"), half = panel.offsetHeight / 2;
      lines.className = "fx-lines";
      lines.innerHTML = "<i></i><i></i>";
      panel.appendChild(lines);
      [...lines.children].forEach((l, i) => go(l, [{ transform: "translateY(0)", opacity: 1 }, { transform: "translateY(0)", opacity: 1, offset: 0.35 }, { transform: `translateY(${(i ? 1 : -1) * half}px)`, opacity: open ? 0 : 0.6 }]));
      if (open) last.finished.then(() => lines.remove(), () => {});
    }
    return last;
  }
  function scan() {
    if (!full) return;
    clearTimeout(off);
    panel.classList.remove("fx-ping");
    void panel.offsetWidth; // so it starts from the beginning
    panel.classList.add("fx-ping");
    off = setTimeout(() => panel.classList.remove("fx-ping"), SCAN_MS);
  }
  const api = {
    get on() { return on; },
    /** Shows or hides the overlay. */
    set(v) {
      if (v === on) return;
      on = v;
      if (v) { panel.hidden = false; if (mode === "off") stop(); else play(true); return; }
      panel.classList.remove("fx-ping", "fx-learn");
      if (panel.hidden || (mode === "off" && !slow)) { stop(); panel.hidden = true; return; }
      const a = play(false);
      a.finished.then(() => { if (!on) { panel.hidden = true; stop(); } }, () => {});
    },
    scan, play,
    /** Call as often as you like with the location state: scans at a new /showlocation, and again and again while the app finds your direction. */
    see(state, learning = false) {
      const t = state?.fix?.at_ms ?? 0;
      if (on && t !== at) { if (at != null || Date.now() - t < FRESH_MS) scan(); at = t; }
      // Only for the first minute after a /showlocation: it may stand there for hours.
      const l = full && on && learning && Date.now() - t < 60000 && !panel.classList.contains("fx-ping");
      if (panel.classList.contains("fx-learn") !== l) panel.classList.toggle("fx-learn", l);
    },
    /** For the previews: comes, scans, goes and comes again. */
    demo() {
      play(true);
      setTimeout(scan, 900);
      setInterval(() => { on = true; api.set(false); setTimeout(() => api.set(true), 1300); setTimeout(scan, 2200); }, 14000);
      setInterval(scan, 5000);
    },
  };
  return api;
}
