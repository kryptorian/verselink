// The map: the globe from afar, the close-up map near a spot, one thing to the pages that show it
// (Trip, the Dashboard's planet panel, the globe overlay).
import { makeGlobe, groundM } from "./globe.js";
import { makeClose } from "./closemap.js";
import { makeChart } from "./chart.js";
import { makePlanet } from "./planet.js";
import { makeGalaxy } from "./galaxy.js";
import { flyThrough } from "./tunnel.js";
import { coloursOf } from "./systems.js";

/** The close-up takes over this near the waypoint, or without one this near any spot (metres). */
const NEAR_WAYPOINT = 10000, NEAR_SPOT = 3000;
/** Higher than this above the planet the globe says more. */
const HIGH = 20000;

export const VIEWS = { auto: "Auto", globe: "Globe", close: "Close-up" };

/**
 * `view`: "auto" | "globe" | "close"; `zoom`: how much bigger the globe is drawn (null: fits by itself);
 * `controls`: buttons on the map; `key`: remembers the view on this PC.
 * `onOut(how)`: zoomed out further than the whole planet; `onBody(name, how)`: a planet on the map of
 * space was clicked or zoomed in on; `how`: as big and where it stood, to go on from there.
 * With `explore` in what is drawn (the Exploration page) a planet and the map of space are the wide maps
 * planet.js and chart.js; elsewhere the globe and the flat close-up.
 * draw() takes what the globe takes, plus { path, crumbs, legs: positions; fit: positions to show
 * whole instead of following you; lit, ways: what you uncovered (globe.js, and in space the journeys); turn: bearing -> the game's number; alt; follow; mid }.
 */
export function makeMap(el, { onPick, onOut, onBody, onKind, onSize, onPaint, onSay, onPin, onCorner, onMove, onBeach, onPicture, onSystem, onGalaxy, onLine, onRemove, onJump, view = "auto", zoom = null, controls = false, key = "" } = {}) {
  const store = key && `scdash.map.${key}`;
  if (store && VIEWS[localStorage.getItem(store)]) view = localStorage.getItem(store);
  el.classList.add("mp");
  el.innerHTML = `${controls ? `<div class="mp-bar"><span class="mp-views" role="group" aria-label="Map">${Object.entries(VIEWS).map(([k, l]) => `<button type="button" data-v="${k}"${k === "auto" ? ' title="Globe from afar, close-up near your waypoint or a spot"' : ""}>${l}</button>`).join("")}</span><span class="mp-zoom"><button type="button" data-d3="1" title="From the side, to see what is above or below you. Drag with the right button to turn it" hidden>3D</button><button type="button" data-z="-1" title="Zoom out" aria-label="Zoom out">−</button><button type="button" data-z="1" title="Zoom in (or use the mouse wheel on the map)" aria-label="Zoom in">+</button><button type="button" data-z="0" title="Zoom that fits by itself, with you in the middle">Fit</button></span></div>` : ""}<div class="mp-globe"></div><div class="mp-close" hidden><div class="mp-plain"></div><div class="ch" hidden></div></div><div class="ch mp-planet" hidden></div><div class="ch mp-galaxy" hidden></div>`;
  const gEl = el.querySelector(".mp-globe"), cEl = el.querySelector(".mp-close"), pEl = el.querySelector(".mp-planet"), xEl = el.querySelector(".mp-galaxy");
  const globe = makeGlobe(gEl, { onPick, zoom }), plain = makeClose(cEl.firstElementChild);
  // On the Exploration page the map of space is a chart of its own; both answer to the same calls.
  let chart = null, close = plain, planet = null, onPlanet = false;
  // `far`: zoomed out of the close-up by hand, so the globe stays although a spot is near.
  let galaxy = null, inGalaxy = false, mixing = 0; // mixing: the galaxy and a star system are both on the screen, one fading over the other
  let near = false, last = null, far = false, switched = 0;
  const FAR_M = 100000;
  close.setActive(false);

  function pick(v) {
    if (v.space) return true; // no planet, no globe
    if (view !== "auto") return view === "close";
    if (far) return false;
    if (v.jump) return (near = false);
    if (v.fit?.length) return Math.max(...v.fit.map((p) => groundM(v.fit[0], p, true))) < NEAR_WAYPOINT * 2;
    if (!v.you || v.alt > HIGH) return (near = false);
    const tgt = v.points.find((p) => p.id === v.target), k = near ? 1.4 : 1; // no flipping at the edge
    return (near = tgt ? groundM(v.you, tgt.pos, true) < NEAR_WAYPOINT * k : v.points.some((p) => groundM(v.you, p.pos, true) < NEAR_SPOT * k));
  }
  function draw(v = last) {
    if (!v) return;
    if (v.space !== last?.space) far = false;
    if (v.mini && !v.solid0) v = { ...v, solid0: true, solid: v.solid !== false && !(store && localStorage.getItem("scdash.map3d") === "off") };
    const b3 = el.querySelector("[data-d3]");
    if (b3) { b3.hidden = !(v.space && v.mini); b3.setAttribute("aria-pressed", String(!!v.solid)); }
    last = v;
    inGalaxy = !!v.galaxyOn;
    if (inGalaxy) galaxy ??= makeGalaxy(xEl, { onEnter: (s, how) => change(onSystem, s, how), onLine, onRemove, facing: () => chart?.facing() ?? [0, 0] });
    xEl.hidden = !inGalaxy && !mixing; galaxy?.setActive(inGalaxy || !!mixing);
    onPlanet = !!(v.explore && !v.space && !inGalaxy);
    if (onPlanet) planet ??= makePlanet(pEl, { onPick, onKind, onPaint, onSay, onPin, onCorner, onMove, onBeach, onPicture, onLeave: (how) => change(onOut, how) });
    pEl.hidden = !onPlanet; planet?.setActive(onPlanet);
    el.classList.toggle("chart", !!v.explore); el.classList.toggle("mini", !!(v.space && v.mini));
    const c = !onPlanet && !inGalaxy && pick(v), was = !cEl.hidden;
    gEl.hidden = c || onPlanet || inGalaxy; cEl.hidden = !c && !mixing;
    const wants = !!((v.space && (v.explore || v.mini) && !inGalaxy) || mixing);
    if (wants) chart ??= makeChart(cEl.lastElementChild, { onPick, onKind, onSize, onPaint, onPicture, onJump, onGalaxy: onGalaxy && (() => change(onGalaxy)), onEnter: onBody && ((name, how) => change(onBody, name, how)) });
    close = wants ? chart : plain;
    cEl.firstElementChild.hidden = wants; cEl.lastElementChild.hidden = !wants;
    globe.setActive(!c && !onPlanet && !inGalaxy); plain.setActive(c && !wants); chart?.setActive((c || !!mixing) && wants);
    if (inGalaxy) galaxy.draw(v.galaxy); else if (onPlanet) planet.draw(v); else if (c) close.draw(v); else globe.draw(v);
    el.dataset.space = v.space ? "1" : "";
    el.dataset.now = inGalaxy ? "galaxy" : onPlanet ? "planet" : c ? "close" : "globe";
    const vs = el.querySelector(".mp-views");
    if (vs) vs.style.visibility = v.space || onPlanet || inGalaxy ? "hidden" : "";
    if (was !== c || !el.dataset.view) buttons();
  }
  /** One fades into the other while both stand still. `into`: the galaxy comes, else it goes. */
  function mix(into) {
    if (document.documentElement.classList.contains("hud-off") || !chart) return;
    clearTimeout(mixing);
    mixing = setTimeout(() => { mixing = 0; el.classList.remove("mixing", "in"); draw(); }, 480);
    el.classList.toggle("in", into); el.classList.add("mixing");
  }
  function buttons() {
    el.dataset.view = view;
    el.querySelectorAll("[data-v]").forEach((b) => b.setAttribute("aria-pressed", b.dataset.v === view));
  }
  /** Out of the planet to the star system, or from there into a planet. */
  function change(f, ...a) { switched = performance.now(); f(...a); return true; }
  /** Zooming in on a planet of the star system (the wide map goes in by itself). */
  const into = (e) => (onBody && close !== chart ? close.planetAt(e) : "");
  /** The close-up gives way to the globe, and the globe to the map of space. */
  function outOf() {
    if (!last || last.space) return false;
    if (!cEl.hidden && view === "auto" && close.range() >= FAR_M) return change(() => { far = true; close.zoom(0); globe.zoom(0); draw(); });
    if (!cEl.hidden && close.range() < 1e6) return false;
    return !!onOut && change(onOut);
  }
  function zoomBy(by) {
    if (inGalaxy) { galaxy.zoom(by); return; }
    if (onPlanet) { planet.zoom(by); return; }
    if (!by) { far = false; globe.zoom(0); close.zoom(0); draw(); return; }
    if (cEl.hidden) {
      if (globe.zoom(by) !== false) return;
      if (by < 0) outOf(); else if (far) { far = false; draw(); }
      return;
    }
    if (by < 0 && outOf()) return;
    const p = by > 0 ? into() : "";
    if (p) change(onBody, p); else close.zoom(by);
  }
  el.querySelector(".mp-bar")?.addEventListener("click", (e) => {
    const b = e.target.closest("button");
    if (b?.dataset.v) { view = b.dataset.v; if (store) localStorage.setItem(store, view); far = false; buttons(); globe.zoom(0); close.zoom(0); draw(); }
    if (b?.dataset.d3 && last) { localStorage.setItem("scdash.map3d", last.solid ? "off" : "on"); close.zoom(0); draw({ ...last, solid0: false, solid: true }); }
    if (b?.dataset.z) zoomBy(+b.dataset.z);
  });
  if (controls) {
    // The wheel zooms, except while scrolling the page past the map: a scroll that began outside
    // goes on until it rests for a moment.
    let scrolled = 0;
    addEventListener("wheel", (e) => { if (!el.contains(e.target)) scrolled = e.timeStamp; }, { passive: true, capture: true });
    el.addEventListener("wheel", (e) => {
      if (e.timeStamp - scrolled < 300) { scrolled = e.timeStamp; return; }
      e.preventDefault();
      const times = Math.exp(Math.max(-1, Math.min(1, (e.deltaMode ? e.deltaY * 33 : e.deltaY) * 0.0025)));
      if (onPlanet) { planet.zoomTo(times, e); return; }
      if (performance.now() - switched < 700) return; // the rest of the turn that changed the map
      if (inGalaxy) { galaxy.zoomTo(times, e); return; }
      const p = e.deltaY < 0 && !cEl.hidden ? into(e) : "";
      if (p) { change(onBody, p); return; }
      if (e.deltaY > 0 && !cEl.hidden && outOf()) return;
      if (cEl.hidden) zoomBy(e.deltaY < 0 ? 1 : -1);
      else close.zoomTo(times, e);
    }, { passive: false });
  }
  // Drag the map of space; a press without a drag picks the spot under it. (By hand, because the map
  // is drawn anew while the button is down.)
  let held = null;
  cEl.addEventListener("pointerdown", (e) => {
    if ((e.button && !(e.button === 2 && close === chart)) || e.target.closest(".ch-info, .ch-bar, .pt, .pl-wheel")) return;
    held = { x: e.clientX, y: e.clientY, id: e.target.closest(".gl-mark")?.dataset.id, body: e.target.closest(".cm-planet")?.dataset.body, moved: false, right: e.button === 2 };
    if (controls) cEl.setPointerCapture(e.pointerId);
  });
  cEl.addEventListener("pointermove", (e) => {
    if (!held) return;
    const dx = e.clientX - held.x, dy = e.clientY - held.y;
    if (!held.moved && Math.hypot(dx, dy) < 5) return;
    held.moved = true;
    if (controls && close.pan(dx, dy)) { [held.x, held.y] = [e.clientX, e.clientY]; el.classList.add("dragging"); }
  });
  cEl.addEventListener("pointerup", () => { const h = held; held = null; if (h && !h.moved && !h.right) { if (last?.mini) { if (h.id > 0) onPick?.(Number(h.id)); } else if (close === chart) { if (h.id) chart.press(Number(h.id)); else if (h.body && onBody) chart.openBody(h.body); else chart.open(null); } else if (h.id) onPick?.(Number(h.id)); else if (h.body && onBody) change(onBody, h.body); } el.classList.remove("dragging"); });
  cEl.addEventListener("pointercancel", () => { held = null; el.classList.remove("dragging"); });
  buttons();
  return {
    draw,
    /** The ship's heading: as our own numbers for the globe, as the game's for the close-up. */
    setNose(own, game = own) { globe.setNose(own); close.setNose(game); planet?.setNose(own); },
    faceWay(a, b) { if (last?.explore) planet?.face(a); else globe.faceWay(a, b); }, face(pos) { if (last?.explore) planet?.face(pos); else globe.face(pos); }, turnTo: globe.turnTo, moveJump: globe.moveJump,
    moveYou(p, pos) { if (cEl.hidden) globe.moveYou(p); else close.moveYou(pos); },
    /** Back to the zoom that fits by itself. */
    fit() { far = false; globe.zoom(0); close.zoom(0); planet?.zoom(0); },
    /** Goes on from the map of space into the planet that is drawn next, and back out again. */
    arrive(how) { planet ??= makePlanet(pEl, { onPick, onKind, onPaint, onSay, onPin, onCorner, onMove, onBeach, onPicture, onLeave: (h) => change(onOut, h) }); planet.arrive(how); },
    leave: (how, then) => chart?.leave(how, then),
    /** From a planet out to the map of space, by itself; from there in to a planet (false: it isn't on it). */
    out: () => planet?.out(),
    enter: (name) => !!chart?.hasBody(name) && (chart.openBody(name), true),
    /** Out of a star system to the galaxy: `show()` puts that on the map. `most`: metres from the star to its edge there. */
    outOf(system, most, show) {
      const how = system && !cEl.hidden && close === chart ? chart.standing(most) : null;
      if (how) mix(true);
      show();
      if (system) galaxy?.from(system, how);
    },
    /** From the galaxy into a star system; `how` as it stood there. */
    into(how, most, show) { if (how) mix(false); show(); if (how) chart?.from(how, most); else chart?.whole(); },
    /** Flies there on the galaxy map; false: it isn't shown or on it. */
    go: (system) => inGalaxy && !!galaxy?.go(system),
    /** Through a jump point, out of one star system into another; `middle()` puts that one on the map. */
    through(from, to, middle) { flyThrough(el, coloursOf(from).gate, coloursOf(to).gate, () => { middle(); chart?.come(from); }); },
    /** The whole star system on the map of space. */
    whole: () => chart?.whole(),
    /** Flies in to a spot on the space map. */
    open: (id) => (onPlanet ? planet : chart)?.open(id),
    /** Flies in to an area of the planet, `wide` metres across. */
    look: (at, wide) => planet?.look(at, wide),
    /** All of these places on the map of space. */
    show: (ps) => chart?.show(ps),
    /** The smallest move worth drawing, in radians on the planet. */
    seen: () => (cEl.hidden ? 0.15 / globe.pxPerRad() : 0.08 / close.pxPerRad()),
    /** Flies in to you; false: the map shown doesn't know where you are. */
    follow: () => (onPlanet ? planet : close).follow(),
    close: () => !cEl.hidden,
  };
}
