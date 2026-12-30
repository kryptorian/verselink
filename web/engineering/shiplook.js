// "Match my ship" card: the player links a look to a ship, or to every ship of a maker. The app
// (and the overlays that follow it) wears it while the player is in that ship. The game doesn't
// tell which colour a cockpit has, so the player picks it here.
import { ships, findShip } from "../ships/match.js";

const LOOKS = [["own", "My own colour"], ["default", "Star Citizen style"], ["glass", "Holo Glass"], ["amber", "Amber Cockpit"], ["carbon", "Tactical Carbon"], ["nebula", "Deep Nebula"]];
const LOOK_COLOUR = { default: "#3fe0ff", glass: "#7fe9ff", amber: "#ffb347", carbon: "#9cc7ff", nebula: "#3ff2d8" };
const SWATCHES = [["#3fe0ff", "Cyan"], ["#4d8dff", "Blue"], ["#9a7bff", "Violet"], ["#ff5fa8", "Pink"], ["#ff5a4d", "Red"], ["#ff8a2b", "Orange"], ["#ffc23d", "Amber"], ["#a8e63d", "Lime"], ["#3dea8a", "Green"], ["#e8eef5", "White"]];
const makerOf = (name) => (/^(Consolidated Outland|Crusader|[^ ]+)/.exec(name) ?? [""])[0];
const makers = [...new Set(ships.map((s) => makerOf(s.name)))].sort();
const every = (m) => `All ${m} ships`;
const plain = (s) => String(s ?? "").toLowerCase().trim();

export class ShipLook {
  constructor(box) {
    this.box = box;
    this.data = { on: true, links: [] };
    this.ship = ""; // the ship you're in, as the list names it
    this.touched = false; // the player is filling in the form: don't change it under them
    box.innerHTML = `
      <label class="check"><input type="checkbox" class="sl-on"> Change the app's look with my ship</label>
      <p class="sub sl-now"></p>
      <div class="sl-form">
        <label>Ship<input class="sl-ship" list="sl-ships" placeholder="Pick or type a ship" autocomplete="off"></label>
        <datalist id="sl-ships"></datalist>
        <label>Look<select class="sl-look"></select></label>
        <div class="sl-colours" role="group" aria-label="Colour"></div>
        <div class="sl-actions"><button type="button" class="btn small primary sl-save">Link to this ship</button><button type="button" class="btn small sl-all"></button></div>
        <p class="sl-msg" role="status"></p>
      </div>
      <ul class="sl-list"></ul>`;
    this.$ = (c) => box.querySelector(`.${c}`);
    const dl = box.querySelector("datalist");
    for (const v of [...makers.map(every), ...ships.map((s) => s.name)]) { const o = document.createElement("option"); o.value = v; dl.append(o); }
    for (const [v, n] of LOOKS) this.$("sl-look").append(new Option(n, v));
    const cs = this.$("sl-colours");
    for (const [c, n] of SWATCHES) {
      const b = document.createElement("button");
      b.type = "button"; b.className = "sl-sw"; b.dataset.c = c; b.title = n; b.setAttribute("aria-label", n); b.style.setProperty("--c", c);
      b.addEventListener("click", () => { this.touched = true; this.setColour(c); });
      cs.append(b);
    }
    const pick = document.createElement("label");
    pick.className = "sl-any";
    pick.innerHTML = 'Other<input type="color" value="#3fe0ff">';
    this.colour = pick.querySelector("input");
    this.colour.addEventListener("input", () => { this.touched = true; this.setColour(this.colour.value); });
    cs.append(pick);
    this.setColour("#ff8a2b");
    this.$("sl-on").addEventListener("change", (e) => this.save({ on: e.target.checked }));
    this.$("sl-ship").addEventListener("input", () => { this.touched = true; this.form(); });
    this.$("sl-look").addEventListener("change", () => { this.touched = true; this.form(); });
    this.$("sl-save").addEventListener("click", () => this.link(false));
    this.$("sl-all").addEventListener("click", () => this.link(true));
    window.addEventListener("scdash-shiplook", (e) => { this.worn = e.detail; this.now(); });
    this.form();
    this.load();
  }

  async load() {
    try {
      this.data = await (await fetch("/api/ship-looks")).json();
      this.worn = await (await fetch("/api/ship-look")).json();
    } catch { /* app restarting */ }
    this.render();
  }

  async save(next) {
    const r = await fetch("/api/ship-looks", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(next) }).catch(() => null);
    const v = await r?.json().catch(() => null);
    if (!r?.ok) { this.say(v?.error ?? "Couldn't save. Is the app running?"); this.render(); return false; }
    this.data = v;
    this.render();
    return true;
  }

  say(t) { this.$("sl-msg").textContent = t; }

  /** The ship you're in; the form follows it until the player types something. */
  setShip(name, className) {
    const known = name ? findShip(name, className)?.name ?? name : "";
    if (known === this.ship) return;
    this.ship = known;
    if (!this.touched && known) this.fill(this.data.links.find((l) => !l.maker && plain(l.name) === plain(known)) ?? { name: known });
    this.now();
  }

  setColour(c) {
    this.colour.value = c;
    for (const b of this.box.querySelectorAll(".sl-sw")) b.setAttribute("aria-pressed", String(b.dataset.c === c));
  }

  fill(l) {
    this.$("sl-ship").value = l.maker ? every(l.name) : l.name;
    if (l.theme) this.$("sl-look").value = l.theme;
    if (l.colour) this.setColour(l.colour);
    this.form();
  }

  /** What the Ship box means: {name, maker} or null. */
  target() {
    const t = this.$("sl-ship").value.trim();
    if (!t) return null;
    const m = makers.find((x) => plain(every(x)) === plain(t));
    if (m) return { name: m, maker: true };
    return { name: ships.find((s) => plain(s.name) === plain(t))?.name ?? (plain(t) === plain(this.ship) ? this.ship : findShip(t)?.name ?? t), maker: false };
  }

  form() {
    const t = this.target(), all = this.$("sl-all");
    this.$("sl-colours").hidden = this.$("sl-look").value !== "own";
    this.$("sl-save").disabled = !t;
    this.$("sl-save").textContent = t?.maker ? "Link to all of them" : "Link to this ship";
    const m = t && !t.maker ? makers.find((x) => plain(t.name).startsWith(`${plain(x)} `)) : null;
    all.hidden = !m;
    all.textContent = m ? `Link to all ${m} ships` : "";
    all.dataset.maker = m ?? "";
    this.say("");
  }

  async link(all) {
    const t = all ? { name: this.$("sl-all").dataset.maker, maker: true } : this.target();
    if (!t?.name) return;
    const theme = this.$("sl-look").value;
    const l = { ...t, theme, colour: theme === "own" ? this.colour.value : null };
    const rest = this.data.links.filter((x) => !(x.maker === l.maker && plain(x.name) === plain(l.name)));
    if (await this.save({ on: true, links: [l, ...rest] })) { this.touched = false; this.say(`Linked to ${l.maker ? every(l.name).toLowerCase().replace(l.name.toLowerCase(), l.name) : l.name}.`); }
  }

  now() {
    const w = this.worn;
    this.$("sl-now").textContent = w?.foot ? `You're on foot, so the app has the theme you picked for that (${LOOKS.find(([v]) => v === w.theme)?.[1] ?? w.theme}). You can change it in Settings, On foot.`
      : !this.data.on ? "Off: the app keeps your usual theme."
      : w?.theme ? `On now for ${w.ship}. Your usual theme comes back when you get out.`
      : this.ship ? `You're in ${this.ship}. It has no look yet, so you see your usual theme.`
      : "Your usual theme shows in ships without a look.";
  }

  render() {
    this.$("sl-on").checked = this.data.on;
    this.now();
    const ul = this.$("sl-list");
    ul.replaceChildren();
    for (const l of [...this.data.links].sort((a, b) => a.name.localeCompare(b.name))) {
      const li = document.createElement("li");
      li.innerHTML = '<i></i><button type="button" class="sl-edit"><b></b><span></span></button><button type="button" class="sl-del">✕</button>';
      li.querySelector("i").style.background = l.colour ?? LOOK_COLOUR[l.theme];
      const name = l.maker ? every(l.name) : l.name;
      li.querySelector("b").textContent = name;
      li.querySelector("span").textContent = LOOKS.find(([v]) => v === l.theme)?.[1] ?? l.theme;
      li.querySelector(".sl-edit").title = "Change this link";
      li.querySelector(".sl-edit").addEventListener("click", () => { this.touched = true; this.fill(l); });
      const del = li.querySelector(".sl-del");
      del.title = "Remove this link"; del.setAttribute("aria-label", `Remove the look for ${name}`);
      del.addEventListener("click", () => this.save({ links: this.data.links.filter((x) => x !== l) }));
      ul.append(li);
    }
  }
}
