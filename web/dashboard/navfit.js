// The Planet & waypoint panel: the globe goes below the compass or beside it, wherever it gets bigger.
const GAP = 16, LEAST = 180, MOST = 900, TEXT = 260;

/**
 * Where the picture fits best. Sizes in px: `w`, `h` the room for everything, `text` how high the
 * compass and its numbers are across the full width, `extra` the lines around the picture,
 * `ratio` its width / height, `was` the place it has now (it only moves for a clear gain).
 */
export function bestFit({ w, h, text, extra, ratio = 1, was = "" }) {
  const size = (pw, ph) => Math.floor(Math.min(pw, ph * ratio, MOST * Math.max(1, ratio)));
  const beside = size(w - GAP - Math.max(TEXT, w * 0.4), h - extra);
  const below = size(w, h - text - GAP - extra);
  // In a high panel below is the better use of the room, so beside has to be much bigger to win.
  const k = (h > w * 0.95 ? 0.6 : 0.76) * (was === "below" ? 0.92 : was === "beside" ? 1.08 : 1);
  const fits = w - GAP - TEXT >= LEAST; // else they can't stand side by side
  const at = !fits || below > beside * k ? "below" : "beside";
  return { at, size: Math.min(w, Math.max(LEAST, at === "below" ? below : beside)) };
}

/** Keeps the globe of `el` (made by mountNav) as big as its panel has room for. */
export function fitNav(el) {
  const body = el.closest(".panel-body"), cmp = el.querySelector(".navv-cmp"), globe = el.querySelector(".navv-globe");
  const gl = el.querySelector(".navv-gl"), disc = el.querySelector(".navv-disc"), cap = el.querySelector(".navv-gcap");
  const clear = () => { delete el.dataset.fit; el.style.removeProperty("--pic"); el.style.removeProperty("--pich"); };
  function fit() {
    // Stacked on a phone or opened from the strip, the panel is as high as what is in it.
    if (!el.closest(".dash-grid:not(.stacked) > .panel")) return clear();
    if (!body.clientHeight || !el.clientWidth) return; // minimised
    if (globe.hidden) return clear();
    const pic = disc.hidden ? gl : disc, box = disc.querySelector("svg")?.viewBox.baseVal;
    const ratio = disc.hidden || !box?.height ? 1 : box.width / box.height;
    const pad = getComputedStyle(body), w = el.clientWidth;
    let rest = parseFloat(pad.paddingTop) + parseFloat(pad.paddingBottom) + 2;
    for (const c of body.children) if (c !== el && c.offsetHeight && getComputedStyle(c).position !== "absolute") rest += c.offsetHeight + 4;
    const cal = el.querySelector(".navv-cal");
    if (!cal.hidden) rest += cal.offsetHeight + GAP + 6;
    const extra = globe.offsetHeight - pic.offsetHeight;
    globe.style.display = "none";
    const text = cmp.offsetHeight;
    globe.style.display = "";
    const r = bestFit({ w, h: body.clientHeight - rest, text, extra, ratio, was: el.dataset.fit });
    el.dataset.fit = r.at;
    el.style.setProperty("--pic", `${r.size}px`);
    el.style.setProperty("--pich", `${Math.floor(r.size / ratio)}px`);
  }
  const ro = new ResizeObserver(fit);
  for (const x of [body, cmp, globe, cap, disc]) ro.observe(x);
  return fit;
}
