// Round pins with the player's picture of a place, over the planet map, and the card next to one while the
// pointer is on it. They lie in their own layer: the map under them is drawn anew all the time.
import { chips, icon, iconsOf, pinUrl } from "./pictures.js";

const n1 = (v) => v.toFixed(1);

export function makePins(el) {
  el.innerHTML = '<div class="pp-pins"></div><div class="pp-card" hidden></div>';
  const layer = el.firstElementChild, card = el.lastElementChild, pins = new Map(), gone = new Set();
  let at = [], size = { W: 0, H: 0 }, shown = "";
  const url = (p) => pinUrl(p);

  function put(p) {
    const b = document.createElement("div"), img = document.createElement("img"), row = document.createElement("span");
    b.className = "pp-pin"; b.append(img, row); img.alt = "";
    // Deleted, or on a tablet, which never gets the screenshots: the usual sign under it shows.
    img.onerror = () => { gone.add(url(p)); b.remove(); };
    img.src = url(p); layer.append(b);
    const o = { b, row, url: url(p), icons: null };
    pins.set(p.id, o);
    return o;
  }
  function place() {
    if (card.hidden) return;
    const o = at.find((x) => x.p.id === +card.dataset.id);
    if (!o) { card.hidden = true; return; }
    const w = card.offsetWidth, h = card.offsetHeight, right = o.s.x + o.r + 14;
    const x = right + w < size.W - 8 ? right : o.s.x - o.r - 14 - w, y = Math.max(8, Math.min(size.H - h - 34, o.s.y - h / 2));
    card.style.transform = `translate(${n1(Math.max(8, x))}px,${n1(y)}px)`;
  }
  return {
    has: (p) => !!p.shot && !gone.has(url(p)),
    /** How many icons fit under a pin of this radius. */
    icons: (p, r) => (r > 19 ? Math.min(3, iconsOf(p).length) : 0),
    /** `spots`: [{ p, s: { x, y }, r }], the most important first. */
    draw(spots, { W, H, target, find }) {
      // The maps count in pixels of the screen, this layer in those of the page, which may be scaled.
      const q = el.offsetHeight / (el.getBoundingClientRect().height || 1) || 1;
      size = { W: W * q, H: H * q }; at = spots.filter((o) => this.has(o.p)).map((o) => ({ ...o, s: { x: o.s.x * q, y: o.s.y * q }, r: o.r * q }));
      const now = new Set();
      at.forEach(({ p, s, r }, i) => {
        let o = pins.get(p.id);
        if (o && o.url !== url(p)) { o.b.remove(); o = null; }
        o ??= put(p); now.add(p.id);
        o.b.style.cssText = `transform:translate(${n1(s.x - r)}px,${n1(s.y - r)}px);width:${n1(r * 2)}px;height:${n1(r * 2)}px;z-index:${at.length - i}`;
        o.b.className = `pp-pin${p.look?.friend ? " friend" : ""}${p.id === target ? " on" : ""}${find && !iconsOf(p).includes(find) ? " off" : ""}`;
        const icons = iconsOf(p).slice(0, this.icons(p, r / q)).map(icon).join("");
        if (o.icons !== icons) { o.icons = icons; o.row.innerHTML = icons; o.row.hidden = !icons; }
      });
      for (const [id, o] of pins) if (!now.has(id)) { o.b.remove(); pins.delete(id); }
      place();
    },
    /** Only the picture, beside the pin of a place that is open already. */
    peek(p) {
      if (!p || !this.has(p)) { card.hidden = true; return; }
      const html = `<img src="${pinUrl(p).replace(/"/g, "&quot;")}" alt=""><div><small>Right-click for the whole picture</small></div>`;
      card.dataset.id = p.id;
      if (shown !== html) card.innerHTML = shown = html;
      card.hidden = false;
      place();
    },
    /** The card of a place beside its pin; null: none. `busy`: what the AI does with it right now. */
    card(p, rows, busy = "") {
      if (!p) { card.hidden = true; return; }
      const html = `<img src="${pinUrl(p).replace(/"/g, "&quot;")}" alt=""><div><h4>${p.full}</h4><dl>${rows.filter(([, b]) => b !== "" && b != null).map(([a, b]) => `<dt>${a}</dt><dd>${b}</dd>`).join("")}</dl><div class="pic-chips">${chips(p, { press: false })}</div>${p.look?.about ? "<p data-about></p>" : ""}${p.note ? "<p data-note></p>" : ""}<small>${busy || `${p.look?.friend ? "From a friend. " : ""}Click for more, right-click for the whole picture`}</small></div>`;
      card.dataset.id = p.id;
      if (shown !== html) {
        shown = html; card.innerHTML = html;
        const a = card.querySelector("[data-about]"), n = card.querySelector("[data-note]");
        if (a) a.textContent = p.look.about;
        if (n) n.innerHTML = p.note; // escaped in mapSpot
      }
      card.hidden = false;
      place();
    },
  };
}
