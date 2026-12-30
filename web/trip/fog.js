// The uncovered part of the map, drawn as soft light under it: a canvas behind the map's SVG, because
// a well-explored planet has thousands of pieces.
const DETAIL = 2; // canvas pixels per map unit

let dab = null;
/** One soft round dab of light, reused for every piece. */
function sprite() {
  if (dab) return dab;
  dab = document.createElement("canvas");
  dab.width = dab.height = 128;
  const c = dab.getContext("2d"), g = c.createRadialGradient(64, 64, 0, 64, 64, 64);
  g.addColorStop(0, "rgba(255,255,255,.85)"); g.addColorStop(0.55, "rgba(255,255,255,.7)"); g.addColorStop(1, "rgba(255,255,255,0)");
  c.fillStyle = g;
  c.fillRect(0, 0, 128, 128);
  return dab;
}

/** Light for a map of `size` units (and `high`, if it isn't square), `detail` canvas pixels each. */
export function makeFog(el, size, high = size, detail = size > 500 ? 1 : DETAIL) {
  const canvas = document.createElement("canvas"), c = canvas.getContext("2d");
  canvas.className = "mp-fog";
  canvas.width = Math.ceil(size * detail); canvas.height = Math.ceil(high * detail);
  return {
    /** `pieces`: { x, y, rx, ry, turn } in map units (turn in radians), `a`: how far it has cleared, 0 to 1; `r`: the
     *  round window in the middle it is seen through (null: all of it). Call after the map's SVG was put in `el`. */
    paint(pieces, r, light = 0.4) {
      const colour = getComputedStyle(el).getPropertyValue("--k3fe0ff").trim() || "63, 224, 255", mid = size / 2;
      canvas.style.transform = "";
      c.setTransform(1, 0, 0, 1, 0, 0);
      c.globalCompositeOperation = "source-over";
      c.clearRect(0, 0, canvas.width, canvas.height);
      c.save();
      c.scale(detail, detail);
      if (r) { c.beginPath(); c.arc(mid, mid, r, 0, 7); c.clip(); }
      for (const p of pieces) {
        const d = Math.hypot(p.x - mid, p.y - mid), big = Math.max(p.rx, p.ry, 0.8);
        if (r ? d - big > r : p.x < -big || p.y < -big || p.x > size + big || p.y > high + big) continue;
        // Right inside a big piece: all of the window is clear.
        if (r && p.rx === p.ry && big * 0.5 > d + r) { c.fillStyle = "#fff"; c.fillRect(0, 0, size, high); break; }
        c.save();
        c.translate(p.x, p.y); c.rotate(p.turn ?? 0); if (p.a != null) c.globalAlpha = p.a;
        c.drawImage(sprite(), -Math.max(p.rx, 0.8), -Math.max(p.ry, 0.8), 2 * Math.max(p.rx, 0.8), 2 * Math.max(p.ry, 0.8));
        c.restore();
      }
      c.globalCompositeOperation = "source-in";
      c.fillStyle = `rgba(${colour}, ${light})`;
      c.fillRect(0, 0, size, high);
      c.restore();
      el.append(canvas);
    },
    /** Slides along with the map between two draws. */
    shift(x, y) { canvas.style.transform = `translate(${((x / size) * 100).toFixed(3)}%, ${((y / size) * 100).toFixed(3)}%)`; },
  };
}

const ALL = 2600, NEW = 5200; // ms: a planet you open, and ground you have just uncovered
/** How far the uncovered pieces have cleared: all of them as the planet opens, later ones each on their own. */
export function makeNews() {
  let t0 = 0, old = 0, list = null, since = 0, now = 0;
  const way = (t) => { const x = Math.max(0, Math.min(1, t)); return x * x * (3 - 2 * x); };
  return {
    start() { t0 = old = since = 0; list = null; },
    /** For the pieces as they are now: 0 to 1, 1 when all is clear. */
    at(lit) {
      now = performance.now();
      if (!lit?.length) return 0;
      if (!t0) t0 = now;
      if (lit !== list) {
        if (list && lit.length > list.length) { old = now - since < NEW ? Math.min(old, list.length) : list.length; since = now; }
        list = lit;
      }
      return Math.min(1, (now - t0) / ALL + 0.02, since ? (now - since) / NEW + 0.02 : 1);
    },
    of: (i) => way((now - t0) / ALL + 0.02) * (since && i >= old ? way((now - since) / NEW + 0.02) : 1),
  };
}
