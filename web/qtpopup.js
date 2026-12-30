// Quantum travel pop-up (Dashboard): a full-window travel view while the ship is in quantum,
// then "Arrived" and back to the Dashboard. Display only.

const KEY = "scdash.qtPopup";
// "warp" (star streaks), "plain" (trip rail, no stars) or "off".
export const qtPopupStyle = () => { const v = localStorage.getItem(KEY); if (v !== "off" && document.documentElement.classList.contains("perf")) return "plain"; return v === "off" || v === "plain" ? v : "warp"; };
export const qtPopupOn = () => qtPopupStyle() !== "off";
export const setQtPopup = (v) => localStorage.setItem(KEY, v);
// How much of the Dashboard shows through (0 = solid, 0.8 = mostly see-through).
export const qtSeeThrough = () => { const v = parseFloat(localStorage.getItem("scdash.qtSeeThrough") ?? "0.3"); return Number.isFinite(v) ? Math.min(0.8, Math.max(0, v)) : 0.3; };
export const setQtSeeThrough = (v) => { localStorage.setItem("scdash.qtSeeThrough", String(v)); el?.style.setProperty("--qt-bg-a", String(1 - qtSeeThrough())); };

let jumpDest = "";
let el = null, canvas = null, ctx = null, stars = [], raf = 0, shown = false, dismissed = false, wasTraveling = false, hideT = 0;

function build() {
  el = document.createElement("div");
  el.className = "qt-pop";
  el.hidden = true;
  el.setAttribute("role", "dialog");
  el.setAttribute("aria-label", "Quantum travel");
  el.innerHTML = `<canvas></canvas><div class="qt-pop-card">
    <div class="eyebrow">Quantum travel</div><div class="qt-pop-dest"></div>
    <div class="qt-pop-rail"><span class="qt-pop-from"></span><b class="qt-pop-ship"></b><span class="qt-pop-to"></span></div>
    <div class="qt-pop-bar"><i></i></div>
    <dl><dt>ETA</dt><dd class="qt-pop-eta">—</dd><dt>Remaining</dt><dd class="qt-pop-rem">—</dd><dt>Quantum fuel</dt><dd class="qt-pop-fuel">—</dd></dl>
    <div class="sub">Back to the Dashboard when you arrive · click or Esc to close now</div></div>`;
  document.body.appendChild(el);
  canvas = el.querySelector("canvas");
  ctx = canvas.getContext("2d");
  el.addEventListener("click", () => { dismissed = true; hide(); });
  addEventListener("keydown", (e) => { if (e.key === "Escape" && shown) { dismissed = true; hide(); } });
}

function resize() {
  canvas.width = innerWidth;
  canvas.height = innerHeight;
}

// Stars fly out from the centre and stretch into streaks: a warp tunnel (our own drawing).
function frame() {
  if (!shown) return;
  if (el.classList.contains("plain")) { raf = 0; return; } // nothing to draw
  const w = canvas.width, h = canvas.height, cx = w / 2, cy = h / 2;
  const still = document.documentElement.classList.contains("hud-off");
  // Cleared every frame so the Dashboard can show through; streak length gives the motion.
  ctx.clearRect(0, 0, w, h);
  for (const s of stars) {
    const pz = s.z;
    if (!still) s.z -= 0.018 + s.v;
    if (s.z <= 0.02) { s.x = Math.random() * 2 - 1; s.y = Math.random() * 2 - 1; s.z = 1; continue; }
    const k = Math.max(w, h) * 0.5;
    const tail = Math.min(1, pz + 0.12);
    const x1 = cx + (s.x / tail) * k * 0.25, y1 = cy + (s.y / tail) * k * 0.25;
    const x2 = cx + (s.x / s.z) * k * 0.25, y2 = cy + (s.y / s.z) * k * 0.25;
    const a = Math.min(1, (1 - s.z) * 1.6);
    ctx.strokeStyle = s.warm ? `rgba(255, 200, 120, ${a})` : `rgba(120, 230, 255, ${a})`;
    ctx.lineWidth = (1 - s.z) * 2.6 + 0.3;
    ctx.beginPath(); ctx.moveTo(x1, y1); ctx.lineTo(x2, y2); ctx.stroke();
  }
  raf = requestAnimationFrame(frame);
}

function show() {
  if (!el) build();
  el.classList.toggle("plain", qtPopupStyle() === "plain");
  clearTimeout(hideT);
  el.classList.remove("arrived", "leaving");
  if (shown) { if (!raf && !el.classList.contains("plain")) raf = requestAnimationFrame(frame); return; }
  shown = true;
  el.hidden = false;
  resize();
  addEventListener("resize", resize);
  stars = Array.from({ length: 260 }, () => ({ x: Math.random() * 2 - 1, y: Math.random() * 2 - 1, z: Math.random(), v: Math.random() * 0.01, warm: Math.random() < 0.12 }));
  el.style.setProperty("--qt-bg-a", String(1 - qtSeeThrough()));
  raf = requestAnimationFrame(frame);
}

function hide() {
  if (!el || !shown) return;
  el.classList.add("leaving");
  hideT = setTimeout(() => {
    shown = false;
    el.hidden = true;
    el.classList.remove("leaving", "arrived");
    cancelAnimationFrame(raf);
    removeEventListener("resize", resize);
  }, 600);
}

/** Called with every frame's quantum state. progress 0..1 or null when the game gives no distance. */
export function updateQtPopup({ traveling, dest, eta, rem, progress, fuel, fuelLow }) {
  if (traveling && !wasTraveling) { dismissed = false; jumpDest = ""; } // a new jump
  if (traveling && dest) jumpDest = dest;
  dest = dest || jumpDest;
  if (traveling && qtPopupOn() && !dismissed) show();
  if (el && shown) {
    el.querySelector(".qt-pop-dest").textContent = dest ? `to ${dest}` : "Quantum jump";
    if (traveling) {
      el.querySelector(".qt-pop-eta").textContent = eta;
      el.querySelector(".qt-pop-rem").textContent = rem;
      const bar = el.querySelector(".qt-pop-bar");
      bar.classList.toggle("sweep", progress == null);
      bar.firstElementChild.style.width = progress == null ? "" : `${Math.round(progress * 100)}%`;
      const ship = el.querySelector(".qt-pop-ship");
      ship.style.left = progress == null ? "" : `${Math.round(progress * 100)}%`;
      el.querySelector(".qt-pop-rail").classList.toggle("sweep", progress == null);
      const fu = el.querySelector(".qt-pop-fuel");
      fu.textContent = fuel ?? "—";
      fu.classList.toggle("low", !!fuelLow);
    }
  }
  if (!traveling && wasTraveling && shown) {
    // Arrived: say so for a moment, then back to the Dashboard.
    el.classList.add("arrived");
    el.querySelector(".qt-pop-dest").textContent = dest ? `Arrived at ${dest}` : "Arrived";
    el.querySelector(".qt-pop-bar").firstElementChild.style.width = "100%";
    el.querySelector(".qt-pop-eta").textContent = "0:00";
    hideT = setTimeout(hide, 2500);
  }
  wasTraveling = traveling;
}
