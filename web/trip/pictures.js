// Pictures of places: what can be in one (our own icons), a new screenshot offered for the map, cutting a
// picture, letting the AI on this PC look at it, and posting it on Discord. The player makes the picture
// with the game's own screenshot key; its position is their last /showlocation (nav/pictures.rs).
import { esc } from "../navview.js";
import { ask, askText } from "/dialog.js";

/** Id: name and drawing. The app knows the same ids (nav/pictures.rs, ICONS). */
export const ICONS = {
  leafy: ["Leafy trees", '<path d="M12 21v-7M12 17l3-2.5"/><path d="M12 3a5 5 0 0 0-4.6 3.2A4.2 4.2 0 0 0 8.5 14h7a4.2 4.2 0 0 0 1.1-7.8A5 5 0 0 0 12 3z"/>'],
  pines: ["Pines", '<path d="M12 2.5l4 5.5h-2.2l3.7 5h-2.6l3.6 5H5.500l3.600-5H6.500l3.700-5H8z M12 18v3.500"/>'],
  palms: ["Palms", '<path d="M12.500 21c-1-4-.8-8 .5-12"/><path d="M13 9c-2-3.500-5-4-8-2 M13 9C10 8 7 10 6.500 13.500 M13 9c1-3.500 4-5 7-3.500 M13 9c3-.5 5.500 1.200 6 4.500"/>'],
  grass: ["Grass", '<path d="M4 20c0-4-.5-6-2-8M7 20c0-6 .5-9 2-12M11.500 20c0-5 1-8 3.500-10M16 20c0-4 1-6 3-8M2 20.500h20"/>'],
  swamp: ["Swamp", '<path d="M8 15V5M8 9l3-3M8 11L5 8.500M16 15V8M16 11l2.500-2"/><path d="M3 18c2-1.500 4-1.500 6 0s4 1.500 6 0 4-1.500 6 0"/>'],
  water: ["Water", '<path d="M3 8c2-1.700 4-1.700 6 0s4 1.700 6 0 4-1.700 6 0M3 13c2-1.700 4-1.700 6 0s4 1.700 6 0 4-1.700 6 0M3 18c2-1.700 4-1.700 6 0s4 1.700 6 0 4-1.700 6 0"/>'],
  peak: ["Mountain with snow", '<path d="M2 20L11 4l9 16z"/><path d="M7.700 10l2 1.800 1.500-1.800 1.600 1.800L14.400 10 11 4z" fill="currentColor"/>'],
  bare: ["Mountain, no snow", '<path d="M2 20l7-13 4.500 8L16 11l6 9z"/>'],
  snow: ["Snow on the ground", '<path d="M12 3v18M4.200 7.500l15.600 9M19.800 7.500l-15.600 9M9.500 4.500L12 7l2.500-2.500M9.500 19.500L12 17l2.500 2.500"/>'],
  sand: ["Sand", '<path d="M2 17c4-7 8-7 11-1 2-3 5-4 9 1M2 20.500h20"/><path d="M17 7h.01M20 9h.01M14 6h.01"/>'],
  rock: ["Rock", '<path d="M4 19l2-8 5-4 6 2 4 7-1 3zM11 7l1 6 7 1M12 13l-6 3"/>'],
  cave: ["Cave", '<path d="M3 20c1-7 4-12 9-12s8 5 9 12"/><path d="M8.500 20c.5-4 1.800-6.500 3.500-6.500s3 2.500 3.500 6.500"/>'],
  // In space.
  asteroids: ["Asteroids", '<path d="M3 9l3-4 5 1 1 4-3 4-5-1zM14 15l3-2 4 2-1 5-4 1-3-3zM17 4l3 1 0 3-3 1-2-2zM5 18l2-1 2 2-2 2z"/>'],
  gas: ["Gas clouds", '<path d="M4 15a4 4 0 0 1 2-7.500 6 6 0 0 1 11-1 4.500 4.500 0 0 1 2 8.500M7 14c2-2 4-2 5 0s4 2 5 0M8 19c2-2 4-2 5 0s2 1.500 3.500.5"/>'],
  station: ["Station", '<ellipse cx="12" cy="12" rx="9.500" ry="3.600"/><path d="M12 2.500v19M9.500 6h5M9.500 18h5M10 12h4"/>'],
  wreck: ["Wreck", '<path d="M3 14l6-8 3 4-2 3 3 2M14 19l-2-3 3-3 6 1-3 5zM15 5h.01M19 8h.01M6 19h.01"/>'],
  planet: ["Planet in view", '<circle cx="12" cy="12" r="6"/><path d="M6.800 9C3.500 10.500 1.500 13 2.500 14.500c1.500 2.200 8 .5 13-2.500s7.500-6 6-7.500c-.9-1-3.300-.7-6 .5"/>'],
};
const SPACE = ["asteroids", "gas", "station", "wreck", "planet"];
/** The icons that can be at a place: on the ground, or in space. */
const fits = (b) => Object.keys(ICONS).filter((k) => SPACE.includes(k) === !!b.space);
export const icon = (k) => `<svg class="pic-i" viewBox="0 0 24 24" aria-hidden="true">${ICONS[k][1]}</svg>`;
const known = (l) => (l ?? []).filter((k) => ICONS[k]);
export const iconsOf = (b) => known(b.look?.icons);

/** A spot's picture as it is cut now, for the map. */
export const pinUrl = (b) => (b.shot ? `/api/pins/picture/${b.id}?v=${encodeURIComponent(`${b.shot}|${b.look?.cut ?? ""}`)}` : "");
export const shotUrl = (kind, s) => `/api/gallery/${kind}/${s.split("/").map(encodeURIComponent).join("/")}`;

/** The icons of a place: said and sure ones, and dashed the ones the AI asks about. With `all` every icon, to
 *  press on and off. */
export function chips(b, { all = false, press = true } = {}) {
  const on = iconsOf(b), maybe = known(b.look?.maybe), list = all ? fits(b) : [...on, ...maybe];
  return list.map((k) => {
    const is = on.includes(k), q = maybe.includes(k), text = `${icon(k)}${ICONS[k][0]}${q ? "?" : ""}`;
    return press && (all || q) ? `<button type="button" class="${q ? "maybe" : ""}" data-icon="${k}" aria-pressed="${is}" title="${q ? "The AI isn't sure. Press if it's right." : is ? "Press to take it off" : "Press if this is there"}">${text}</button>` : `<span class="${q ? "maybe" : ""}">${text}</span>`;
  }).join("");
}
/** What `look` to save when an icon is pressed. */
export function pressed(b, k) {
  const on = iconsOf(b), is = on.includes(k);
  return { id: b.id, icons: is ? on.filter((x) => x !== k) : [...on, k], maybe: known(b.look?.maybe).filter((x) => x !== k) };
}

export async function pins(action, body) {
  return fetch(`/api/pins${action ? `/${action}` : ""}`, action ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {}).then((r) => r.json()).catch(() => ({ error: "No answer from the app." }));
}

const gb = (b) => `${(b / 1e9).toFixed(1)} GB`;
/** Has the AI look at these spots' pictures; offers the download it needs for that first. */
export async function describe(ids, say) {
  const ai = await fetch("/api/ai").then((r) => (r.ok ? r.json() : null)).catch(() => null);
  if (!ai) { say("The AI only runs on the PC.", false); return; }
  if (!ai.eyes.installed) {
    if (ai.getting) { say(`Still downloading: ${Math.floor(ai.progress * 100)} %. You can watch it on the Copilot page.`); return; }
    if (!await ask(`Download what Gemma 4 needs to see pictures? ${gb(ai.eyes.size)}, once. It then looks at your pictures on this PC, nothing is sent, and it needs about 5 GB of memory while it does. You can remove it on the Copilot page.`, { ok: "Download" })) return;
    const r = await fetch("/api/ai/download", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ model: "eyes" }) }).then((r) => r.json()).catch(() => ({ error: "No answer from the app." }));
    if (r.error) { say(r.error, false); return; }
    say("Downloading. The AI looks at your picture as soon as it's here.");
    const t = setInterval(async () => {
      const s = await fetch("/api/ai").then((r) => r.json()).catch(() => null);
      if (s?.getting) { say(`Downloading what Gemma 4 needs to see: ${Math.floor(s.progress * 100)} %`); return; }
      clearInterval(t);
      if (s?.eyes.installed) describe(ids, say); else say(s?.error ?? "The download was stopped.", false);
    }, 3000);
    return;
  }
  const v = await pins("describe", { ids });
  if (v.error) say(v.error, false); else say("Gemma 4 is looking at the picture.");
}

// ---- cutting: which part of a screenshot shows, so chat and names stay out
/** The usual cut, as in the app (nav/pictures.rs). */
const USUAL = [0.5, 0.47, 1.4];
/** Left, top, width and height of the part in a picture of w x h. */
export function part([x, y, z], w, h) {
  const cw = Math.min(w, (h * 16) / 9) / z, ch = (cw * 9) / 16, at = (m, all, p) => Math.max(0, Math.min(all - p, m * all - p / 2));
  return [at(x, w, cw), at(y, h, ch), cw, ch];
}
/** A canvas that shows the cut: drag moves it, the slider and the wheel bring it closer. */
function cutter(canvas, slider, onChange) {
  let img = null, cut = USUAL, held = null;
  const g = canvas.getContext("2d");
  const draw = () => { if (img) { g.drawImage(img, ...part(cut, img.naturalWidth, img.naturalHeight), 0, 0, canvas.width, (canvas.width * 9) / 16); onChange?.(); } };
  const settle = () => { const [l, t, w, h] = part(cut, img.naturalWidth, img.naturalHeight); cut = [(l + w / 2) / img.naturalWidth, (t + h / 2) / img.naturalHeight, cut[2]]; };
  slider.oninput = () => { cut = [cut[0], cut[1], +slider.value]; draw(); };
  canvas.onpointerdown = (e) => { if (!img) return; canvas.setPointerCapture(e.pointerId); settle(); held = { x: e.clientX, y: e.clientY, cut }; };
  canvas.onpointermove = (e) => {
    if (!held) return;
    const k = part(cut, img.naturalWidth, img.naturalHeight)[2] / canvas.getBoundingClientRect().width;
    cut = [held.cut[0] - ((e.clientX - held.x) * k) / img.naturalWidth, held.cut[1] - ((e.clientY - held.y) * k) / img.naturalHeight, cut[2]].map((v, i) => (i < 2 ? Math.max(0, Math.min(1, v)) : v));
    draw();
  };
  canvas.onpointerup = canvas.onpointercancel = () => { if (held) settle(); held = null; };
  canvas.onwheel = (e) => { e.preventDefault(); slider.value = +slider.value * Math.exp(-e.deltaY * 0.0012); slider.oninput(); };
  return {
    async load(url, c) { img = null; const i = new Image(); i.src = url; await i.decode(); img = i; cut = c ?? USUAL; slider.value = cut[2]; draw(); },
    draw, cut: () => cut.map((v) => +v.toFixed(4)),
  };
}

const dialog = (id, html) => {
  const d = document.createElement("dialog");
  d.className = "card arrange pic-dlg"; d.id = id; d.innerHTML = html;
  document.body.append(d);
  d.addEventListener("click", (e) => { if (e.target.closest("[data-close]")) d.close(); });
  // Keys typed here aren't the page's shortcuts.
  d.addEventListener("keydown", (e) => e.stopPropagation());
  return d;
};
const zoom = '<label class="pic-zoom">Closer <input type="range" min="1" max="6" step="0.01" data-zoom></label>';

let cutDlg = null, postDlg = null;
/** Lets the player choose the part of a spot's screenshot that shows. */
export async function openCut(b, say) {
  cutDlg ??= dialog("cut-dialog", `<div class="card-head"><span class="eyebrow">Cut the picture</span><button class="btn small" type="button" data-close>Close</button></div>
    <p class="sub">This part shows on the map, in files for friends and on Discord. Drag it so that chat and names stay out. Your screenshot itself isn't changed.</p>
    <canvas width="960" height="540" class="pic-cut"></canvas>${zoom}<button class="btn primary" type="button" data-save>Use this part</button>`);
  const c = cutter(cutDlg.querySelector("canvas"), cutDlg.querySelector("[data-zoom]"));
  try { await c.load(shotUrl("file", b.shot), b.look?.cut); } catch { say("That picture is gone.", false); return; }
  cutDlg.querySelector("[data-save]").onclick = async () => { const v = await pins("look", { id: b.id, cut: c.cut() }); if (v.error) say(v.error, false); else cutDlg.close(); };
  cutDlg.showModal();
}

/** The picture of a post: the cut with the names of its icons under it. */
function compose(canvas, icons) {
  const g = canvas.getContext("2d"), W = canvas.width, top = (W * 9) / 16;
  g.fillStyle = "#05101a"; g.fillRect(0, top, W, canvas.height - top);
  g.font = '600 25px "Segoe UI", system-ui, sans-serif'; g.fillStyle = g.strokeStyle = "#e2f1ff"; g.textBaseline = "middle"; g.lineCap = g.lineJoin = "round";
  let x = 22, y = top + 33;
  const paths = document.createElement("div");
  for (const k of icons) {
    const w = 44 + g.measureText(ICONS[k][0]).width;
    if (x + w > W - 10) { x = 22; y += 46; }
    g.save(); g.translate(x, y - 17); g.scale(34 / 24, 34 / 24); g.lineWidth = 1.7;
    paths.innerHTML = ICONS[k][1];
    for (const p of paths.children) { const d = new Path2D(p.getAttribute("d")); if (p.getAttribute("fill")) g.fill(d); g.stroke(d); }
    g.restore();
    g.fillText(ICONS[k][0], x + 42, y + 1);
    x += w + 26;
  }
}
const rowsFor = (icons) => {
  const g = document.createElement("canvas").getContext("2d");
  g.font = '600 25px "Segoe UI", system-ui, sans-serif';
  let x = 22, n = icons.length ? 1 : 0;
  for (const k of icons) { const w = 44 + g.measureText(ICONS[k][0]).width; if (x + w > 950) { x = 22; n++; } x += w + 26; }
  return n;
};

/** Shows a place as it will look on Discord; sends it only on Post. `own`: whether its name is the player's own. */
export async function openPost(b, say, { own, bodies }) {
  const set = await pins("");
  postDlg ??= dialog("post-dialog", `<div class="card-head"><span class="eyebrow">Post on Discord</span><button class="btn small" type="button" data-close>Close</button></div>
    <p class="sub">This is what the channel will see. Nothing is sent until you press Post.</p>
    <form class="pic-post"><label>Name <input name="name" maxlength="60" required placeholder="What the others will see"></label><label><span data-where></span> <input name="body" maxlength="40" placeholder="Optional: pick or type it"></label>
      <label class="wide">Description <textarea name="about" maxlength="400" rows="2" placeholder="Optional"></textarea></label></form>
    <div class="pic-embed"><b data-title></b><p data-about></p><dl></dl><canvas width="960" class="pic-cut"></canvas></div>${zoom}
    <p class="sub"><b>Look for chat and player names in the picture</b> and drag or cut them away. Heights and everything else from the game's telemetry are never in the post.</p>
    <label class="field-inline">Channel <select data-channel><option value="status">The channel for your status posts</option><option value="places">A channel of its own for places</option></select></label>
    <form class="inline-form" data-hook hidden><input type="password" autocomplete="off" placeholder="https://discord.com/api/webhooks/…" aria-label="Webhook of that channel"><button class="btn small" type="submit">Save</button></form>
    <p class="nv-msg" role="status"></p><button class="btn primary" type="button" data-post>Post</button>`);
  const q = (s) => postDlg.querySelector(s), form = q(".pic-post"), canvas = q("canvas"), icons = iconsOf(b), msg = q(".nv-msg"), hook = q("[data-hook]"), channel = q("[data-channel]");
  const tell = (t, ok = false) => { msg.textContent = t; msg.className = `nv-msg ${ok ? "ok" : "bad"}`; };
  canvas.height = 540 + rowsFor(icons) * 46 + (icons.length ? 20 : 0);
  q("[data-where]").textContent = b.space ? "Star system" : "Planet or moon";
  form.elements.body.setAttribute("list", bodies);
  form.elements.name.value = own ? b.name : ""; form.elements.body.value = ""; form.elements.about.value = b.look?.about ?? "";
  tell("");
  const has = { status: set.discord, places: set.places };
  channel.value = localStorage.getItem("scdash.pins.channel") === "places" || (!set.discord && set.places) ? "places" : "status";
  // The position exactly as the post will give it: from the code friends get.
  const shared = await fetch("/api/nav/share", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ id: b.id, name: b.name || "Place", body: "" }) }).then((r) => r.json()).catch(() => ({}));
  let p = b.pos;
  try { const [x, y, z] = JSON.parse(atob(shared.link.split("VD1-")[1].replace(/-/g, "+").replace(/_/g, "/")).replace(/[^\x20-\x7e]/g, "?")); p = { x, y, z }; } catch { say(shared.message ?? "This place can't be shared.", false); return; }
  const show = () => {
    const w = form.elements.body.value.trim();
    q("[data-title]").textContent = form.elements.name.value.trim() || "Name";
    q("[data-about]").textContent = form.elements.about.value.trim();
    q("dl").innerHTML = `${w ? `<dt>${b.space ? "Star system" : "Planet or moon"}</dt><dd>${esc(w)}</dd>` : ""}<dt>Position (/showlocation)</dt><dd>x ${Math.round(p.x)} &nbsp;y ${Math.round(p.y)} &nbsp;z ${Math.round(p.z)}</dd><dt>Code for VerseLink</dt><dd>VD1-… (friends paste it under Add shared spots)</dd>`;
    hook.hidden = !!has[channel.value];
    q("[data-post]").disabled = !has[channel.value];
    hook.firstElementChild.placeholder = channel.value === "places" ? "Webhook of the channel for places: https://discord.com/api/webhooks/…" : "https://discord.com/api/webhooks/…";
  };
  form.oninput = show; form.onsubmit = (e) => e.preventDefault();
  channel.onchange = () => { localStorage.setItem("scdash.pins.channel", channel.value); show(); };
  hook.onsubmit = async (e) => {
    e.preventDefault();
    const url = hook.firstElementChild.value, own1 = channel.value === "places";
    const v = own1 ? await pins("webhook", { url }) : await fetch("/api/org/webhook", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ url }) }).then((r) => r.json()).catch(() => ({ error: "No answer from the app." }));
    if (v.error || !url.trim()) { tell(v.error ?? "Paste the webhook first."); return; }
    hook.firstElementChild.value = ""; has[channel.value] = true; tell(""); show();
  };
  const c = cutter(canvas, q("[data-zoom]"), () => compose(canvas, icons));
  try { await c.load(shotUrl("file", b.shot), b.look?.cut); } catch { say("That picture is gone.", false); return; }
  const post = q("[data-post]");
  post.textContent = "Post";
  post.onclick = async () => {
    if (!form.reportValidity()) return;
    post.disabled = true; tell("Posting…", true);
    const v = await pins("discord", { id: b.id, name: form.elements.name.value, body: form.elements.body.value, about: form.elements.about.value, image: canvas.toDataURL("image/jpeg", 0.88), places: channel.value === "places" });
    post.disabled = false;
    if (v.error) { tell(v.error); return; }
    await pins("look", { id: b.id, cut: c.cut() });
    postDlg.close(); say("Posted on Discord.");
  };
  show();
  postDlg.showModal();
}

export { askText };
