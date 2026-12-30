// A spot's picture bigger: a preview beside it while the pointer is on it, and the whole screenshot over the
// page on a click, where the wheel brings it closer and dragging moves it.
import { part, pinUrl, shotUrl } from "./trip/pictures.js";

const zoomOf = () => +document.documentElement.style.zoom || 1;
const MOST = 12; // times its fitted size

let box = null, show = null;
/** Opens the whole screenshot of a spot `b` ({ id, shot, look }) with this name. */
export function openBig(b, name) {
  hidePeek();
  box ??= build();
  show(b, name);
}

function build() {
  const d = document.createElement("dialog");
  d.className = "big-pic"; d.setAttribute("aria-labelledby", "big-name");
  d.innerHTML = `<div class="big-top"><b id="big-name"></b><span class="sub">Wheel: closer. Drag: move. Double-click: closer or whole.</span>
    <div class="big-acts" role="group" aria-label="Zoom"><button class="btn small" type="button" data-by="-1" aria-label="Further away">−</button><output>100%</output><button class="btn small" type="button" data-by="1" aria-label="Closer">+</button><button class="btn small" type="button" data-by="0">Fit</button><button class="btn small" type="button" data-shut>Close</button></div></div>
    <div class="big-view"><img alt="" draggable="false"><p class="sub" hidden>That picture is gone.</p></div>`;
  document.body.append(d);
  const view = d.querySelector(".big-view"), img = view.querySelector("img"), gone = view.querySelector("p"), out = d.querySelector("output");
  let k = 1, x = 0, y = 0, held = null, moved = false;
  // All in the page's own pixels, from the middle of the view; the image itself always lies there fitted.
  const point = (e) => { const r = view.getBoundingClientRect(), z = r.width / view.offsetWidth || 1; return { x: (e.clientX - r.left - r.width / 2) / z, y: (e.clientY - r.top - r.height / 2) / z }; };
  function place() {
    const W = view.clientWidth, H = view.clientHeight, w = img.naturalWidth || 16, h = img.naturalHeight || 9, fit = Math.min(W / w, H / h);
    // Its edge never comes further in than the edge of the view.
    const mx = Math.max(0, (w * fit * k - W) / 2), my = Math.max(0, (h * fit * k - H) / 2);
    x = Math.max(-mx, Math.min(mx, x)); y = Math.max(-my, Math.min(my, y));
    img.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px) scale(${k.toFixed(4)})`;
    out.textContent = `${Math.round(k * 100)}%`;
    view.classList.toggle("near", k > 1.001);
  }
  /** Brings it closer by `f`; what lies at `p` stays there. */
  function closer(f, p = { x: 0, y: 0 }) {
    const to = Math.max(1, Math.min(MOST, k * f)), q = to / k;
    x = p.x - (p.x - x) * q; y = p.y - (p.y - y) * q; k = to; place();
  }
  const whole = () => { k = 1; x = y = 0; place(); };
  view.addEventListener("wheel", (e) => { e.preventDefault(); closer(Math.exp(-e.deltaY * 0.0015), point(e)); }, { passive: false });
  view.addEventListener("pointerdown", (e) => { moved = false; if (e.button) return; view.setPointerCapture(e.pointerId); held = { p: point(e), x, y }; });
  view.addEventListener("pointermove", (e) => { if (!held) return; const p = point(e); if (Math.hypot(p.x - held.p.x, p.y - held.p.y) > 4) moved = true; x = held.x + p.x - held.p.x; y = held.y + p.y - held.p.y; place(); });
  for (const n of ["pointerup", "pointercancel"]) view.addEventListener(n, () => { held = null; });
  view.addEventListener("dblclick", (e) => { if (moved) return; if (k > 1.001) whole(); else closer(3, point(e)); });
  d.addEventListener("click", (e) => {
    const by = e.target.closest("[data-by]")?.dataset.by;
    if (by === "0") whole(); else if (by) closer(+by > 0 ? 1.5 : 1 / 1.5);
    if (e.target.closest("[data-shut]")) d.close();
  });
  d.addEventListener("keydown", (e) => {
    e.stopPropagation(); // not the page's shortcuts
    const way = { ArrowLeft: [60, 0], ArrowRight: [-60, 0], ArrowUp: [0, 60], ArrowDown: [0, -60] }[e.key];
    if (way) { x += way[0]; y += way[1]; place(); } else if (e.key === "+" || e.key === "=") closer(1.5); else if (e.key === "-") closer(1 / 1.5); else if (e.key === "0") whole(); else return;
    e.preventDefault();
  });
  addEventListener("resize", () => { if (d.open) place(); });
  img.addEventListener("load", whole);
  img.addEventListener("error", () => { if (!img.getAttribute("src")) return; img.hidden = true; gone.hidden = false; });
  d.addEventListener("close", () => img.removeAttribute("src"));
  show = (b, name) => {
    img.hidden = false; gone.hidden = true; img.alt = `Picture of ${name}`;
    d.querySelector("#big-name").textContent = name;
    if (!d.open) d.showModal();
    whole(); img.src = shotUrl("file", b.shot); d.querySelector("[data-shut]").focus();
  };
  return d;
}

let peek = null, wait = 0, on = null, turn = 0;
export function hidePeek() { clearTimeout(wait); on = null; turn++; if (peek) peek.hidden = true; }
/** Shows the picture of `b` big beside the element `at`, first the small one, then sharp from the screenshot. */
async function peekAt(at, b) {
  if (!peek) { peek = document.createElement("canvas"); peek.className = "pic-peek"; peek.setAttribute("aria-hidden", "true"); document.body.append(peek); }
  const mine = ++turn, z = zoomOf(), W = innerWidth / z, H = innerHeight / z, r = at.getBoundingClientRect();
  const left = r.left / z, right = r.right / z, room = Math.max(left, W - right) - 26, w = Math.round(Math.min(760, room, ((H - 24) * 16) / 9)), h = Math.round((w * 9) / 16);
  if (w < 1.2 * (right - left)) return;
  const sharp = Math.min(2, z * (devicePixelRatio || 1));
  peek.width = w * sharp; peek.height = h * sharp;
  Object.assign(peek.style, { width: `${w}px`, height: `${h}px`, left: `${W - right > left ? right + 13 : left - 13 - w}px`, top: `${Math.max(12, Math.min(H - h - 12, (r.top + r.bottom) / 2 / z - h / 2))}px` });
  const g = peek.getContext("2d"), load = async (url) => { const i = new Image(); i.src = url; await i.decode(); return i; };
  try {
    const small = await load(pinUrl(b));
    if (mine !== turn) return;
    g.drawImage(small, 0, 0, peek.width, peek.height); peek.hidden = false;
    const full = await load(shotUrl("file", b.shot));
    if (mine !== turn) return;
    g.drawImage(full, ...part(b.look?.cut ?? [0.5, 0.47, 1.4], full.naturalWidth, full.naturalHeight), 0, 0, peek.width, peek.height);
  } catch { /* deleted: what there is stays */ }
}
/** Makes the pictures `sel` inside `root` show big under the pointer and open on a click. `of(img)`: { b, name }. */
export function bigPictures(root, sel, of) {
  let last = null, mine = false; // where the pointer is; whether the preview is of a picture in here
  root.addEventListener("pointermove", (e) => { last = e; });
  root.addEventListener("pointerover", (e) => {
    last = e;
    const i = e.pointerType === "mouse" && e.target.closest(sel);
    if (!i || i === on) return;
    hidePeek(); on = i; mine = true;
    wait = setTimeout(() => { const v = i.isConnected && of(i); if (v?.b?.shot) peekAt(i, v.b); }, 180);
  });
  root.addEventListener("pointerout", (e) => { if (on && e.target.closest(sel) === on && !on.contains(e.relatedTarget)) { mine = false; hidePeek(); } });
  root.addEventListener("click", (e) => {
    const i = e.target.closest(sel), v = i && of(i);
    if (!v?.b?.shot) return;
    e.preventDefault(); e.stopPropagation(); openBig(v.b, v.name);
  });
  // The list is drawn anew under the pointer, or scrolls away from it.
  root.addEventListener("scroll", hidePeek, true); addEventListener("wheel", hidePeek, { passive: true });
  const src = (i) => i?.querySelector("img")?.getAttribute("src");
  new MutationObserver(() => {
    if (!on || on.isConnected || !mine) return;
    const now = last && document.elementFromPoint(last.clientX, last.clientY)?.closest(sel);
    if (now && src(now) === src(on)) on = now; else hidePeek();
  }).observe(root, { childList: true, subtree: true });
}
