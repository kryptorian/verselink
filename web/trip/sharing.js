// Sharing a saved spot: a link, a code and a QR code with only the /showlocation numbers, when they
// were taken, the type, and the name and planet typed here. The player passes it on themselves;
// opening one asks before it saves (nav/share.rs).
import { kindIcon, KIND_LABEL } from "../placekinds.js";
import { esc } from "../navview.js";
import { chips, pinUrl } from "./pictures.js";

const $ = (id) => document.getElementById(id);
const BODIES = ["Hurston", "Arial", "Aberdeen", "Magda", "Ita", "Crusader", "Cellin", "Daymar", "Yela", "ArcCorp", "Lyria", "Wala", "microTech", "Calliope", "Clio", "Euterpe", "Pyro I", "Monox", "Bloom", "Pyro IV", "Pyro V", "Terminus", "Ignis", "Vatra", "Adir", "Fairo", "Fuego", "Vuur", "Nyx I", "Nyx II", "Nyx III", "Delamar"];
const send = (path, body) => fetch(`/api/nav/${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).then((r) => r.json()).catch(() => ({ error: "No answer from the app." }));

const ME = "scdash.mapper"; // the name you share under, as you typed it last
/** Who mapped something, for the page: "mapped by Ann". */
const by = (names) => { const n = names.filter(Boolean); return n.length ? `mapped by <b>${n.map(esc).join(", ")}</b>` : ""; };
const plural = (n, what) => `${n} ${what}${n === 1 ? "" : "s"}`;

export function initSharing({ post, say, shown }) {
  const names = [...document.querySelectorAll(".by-me")], me = () => names[0].value.trim();
  for (const i of names) { i.value = localStorage.getItem(ME) ?? ""; i.addEventListener("input", () => { localStorage.setItem(ME, i.value); for (const o of names) if (o !== i) o.value = i.value; $("sh-out").hidden = $("ls-text").hidden = true; }); }
  $("sh-bodies").innerHTML = BODIES.map((b) => `<option value="${b}">`).join("");
  document.querySelectorAll("dialog [data-close]").forEach((b) => b.addEventListener("click", () => b.closest("dialog").close()));

  // ---- giving
  let spot = null;
  async function make() {
    const v = await send("share", { id: spot.id, name: $("sh-name").value, body: $("sh-body").value, by: me() });
    $("sh-out").hidden = !v.ok;
    $("sh-msg").textContent = v.error ?? "";
    if (!v.ok) return;
    $("sh-link").value = v.link; $("sh-code").value = v.code;
    $("sh-qr").src = `data:image/svg+xml,${encodeURIComponent(v.qr)}`;
  }
  $("sh-form").addEventListener("submit", (e) => { e.preventDefault(); make(); });
  for (const i of ["sh-name", "sh-body"]) $(i).addEventListener("input", () => { $("sh-out").hidden = true; });
  $("sh-out").addEventListener("click", async (e) => {
    const b = e.target.closest("[data-copy]");
    if (!b) return;
    const i = $(b.dataset.copy);
    i.select();
    try { await navigator.clipboard.writeText(i.value); } catch { document.execCommand("copy"); }
    b.textContent = "Copied"; setTimeout(() => { b.textContent = "Copy"; }, 1500);
  });
  $("sh-save-qr").addEventListener("click", async () => {
    // As a PNG with a white edge, ready to post in a chat.
    const img = new Image(), c = document.createElement("canvas");
    img.src = $("sh-qr").src;
    await img.decode();
    c.width = c.height = 640;
    const g = c.getContext("2d");
    g.imageSmoothingEnabled = false;
    g.fillStyle = "#fff"; g.fillRect(0, 0, 640, 640); g.drawImage(img, 20, 20, 600, 600);
    const a = document.createElement("a");
    a.href = c.toDataURL("image/png"); a.download = `spot-${$("sh-name").value.replace(/[^\w-]+/g, "-") || "qr"}.png`;
    a.click();
  });

  // ---- giving a whole list, as one file
  let listed = [];
  const picks = () => [...$("ls-groups").querySelectorAll("li")].filter((li) => li.querySelector("[type=checkbox]:not([data-pic])").checked);
  const count = () => { const n = picks().length; $("ls-count").textContent = plural(n, "spot"); $("ls-save").textContent = "Save as a file"; $("ls-save").disabled = $("ls-copy").disabled = !n; $("ls-msg").textContent = ""; $("ls-text").hidden = true; };
  function list(spots) {
    listed = spots;
    const groups = new Map(), nth = {};
    for (const b of spots) groups.set(bodyName(b), [...(groups.get(bodyName(b)) ?? []), b]);
    $("ls-groups").innerHTML = [...groups].map(([body, bs]) => `<fieldset class="ls-group" data-planet="${esc(body)}"><legend><label class="check"><input type="checkbox" data-group checked> <span>${esc(body || "No planet known")} (${bs.length})</span></label></legend>
      <label class="field-inline">${bs[0].space ? "Star system" : "Planet or moon"} your friends see <input class="ls-body" maxlength="40" list="${bs[0].space ? "sh-systems" : "sh-bodies"}" placeholder="Pick or type it"></label>
      <ul class="ls-rows">${bs.map((b) => { const k = b.kind || "place", l = (KIND_LABEL[k] ?? KIND_LABEL.other).split(" (")[0]; return `<li data-id="${b.id}"><input type="checkbox" checked aria-label="Share this spot">${kindIcon(k)}<input class="ls-name" maxlength="60" value="${esc(ownName(b) ? b.name : `${l} ${(nth[l] = (nth[l] ?? 0) + 1)}`)}" aria-label="Name">${b.shot || b.look?.icons?.length ? `<label class="ls-pic">${b.shot ? `<img src="${esc(pinUrl(b))}" alt="" loading="lazy">` : ""}<input type="checkbox" data-pic${b.look?.friend ? "" : " checked"}> <span>${b.shot ? "With this picture" : "With its icons"}${b.look?.icons?.length ? `<span class="pic-chips small">${chips({ look: { icons: b.look.icons } }, { press: false })}</span>` : ""}</span></label>` : ""}</li>`; }).join("")}</ul></fieldset>`).join("") || `<p class="sub">No saved spots shown.</p>`;
    count();
    $("ls-dialog").showModal();
  }
  $("sp-list").addEventListener("click", () => list(shown()));
  $("ls-form").addEventListener("change", (e) => {
    if (e.target.matches("[data-group]")) e.target.closest("fieldset").querySelectorAll("li [type=checkbox]:not([data-pic])").forEach((c) => { c.checked = e.target.checked; });
    count();
  });
  $("ls-groups").addEventListener("input", () => { $("ls-text").hidden = true; });
  const write = () => send("list_write", { by: me(), spots: picks().map((li) => ({ id: Number(li.dataset.id), name: li.querySelector(".ls-name").value, body: li.closest("fieldset").querySelector(".ls-body").value, picture: !!li.querySelector("[data-pic]:checked") })) });
  $("ls-copy").addEventListener("click", async () => {
    const v = await write();
    if (!v.ok) { $("ls-msg").textContent = v.error; return; }
    const out = $("ls-out");
    out.value = v.text; $("ls-text").hidden = false; out.select();
    let done = true;
    try { await navigator.clipboard.writeText(v.text); } catch { done = document.execCommand("copy"); }
    $("ls-text-note").textContent = `${done ? "Copied" : "Press Ctrl+C to copy it"}: ${v.text.length.toLocaleString()} characters.${v.text.length > 2000 ? " A Discord message holds 2,000, so send the file there instead, or let Discord make a text file of it: your friend can choose that file too." : " It fits in one Discord message."}${v.pictures ? " Pictures go only with the file." : ""}`;
    out.scrollIntoView({ block: "nearest" });
  });
  $("ls-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const v = await write();
    if (!v.ok) { $("ls-msg").textContent = v.error; return; }
    const a = document.createElement("a"), d = new Date();
    a.href = URL.createObjectURL(new Blob([v.file], { type: "application/json" }));
    a.download = `verselink-spots-${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 60000);
    $("ls-save").textContent = `Saved in Downloads: ${a.download}`;
  });

  // ---- getting
  let got = null, rows = [], pics = new Map();
  const show = (what) => { for (const i of ["im-find", "im-ask", "im-list"]) $(i).hidden = i !== what; };
  async function look(body) {
    $("im-msg").textContent = body.image ? "Looking for a QR code…" : "";
    const v = await send("shared", body);
    got = v.ok ? v : null;
    show(got ? "im-ask" : "im-find");
    $("im-msg").textContent = v.error ?? "";
    if (!$("im-dialog").open) $("im-dialog").showModal();
    if (!got) return;
    const s = v.spot;
    $("im-what").innerHTML = `${kindIcon(s.kind)}<div><b>${esc(s.name)}</b><span class="sub">${[KIND_LABEL[s.kind], s.ore && esc(s.ore), where(s), by([s.by, ...(s.also ?? []).map((a) => a[0])]), `taken ${new Date(s.saved_ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}`].filter(Boolean).join(" · ")}</span><span class="sub mono">x ${Math.round(s.pos.x)} · y ${Math.round(s.pos.y)} · z ${Math.round(s.pos.z)}</span></div>`;
    $("im-note").textContent = v.placed ? "" : s.body ? `To see it on your map, calibrate ${s.body} once (under the map).` : "It goes in your list; without a planet it may not show on the map.";
  }
  const start = () => { got = null; show("im-find"); $("im-msg").textContent = ""; $("im-code").value = ""; $("im-dialog").showModal(); };
  $("sp-import").addEventListener("click", start);
  $("im-form").addEventListener("submit", (e) => { e.preventDefault(); const t = $("im-code").value; if (/VL1-|\{/.test(t)) lookText(t); else look({ code: t.slice(0, 3000) }); });
  const picture = (f) => {
    if (!f?.type.startsWith("image/")) return;
    if (f.size > 20e6) { $("im-msg").textContent = "This picture is too big (20 MB at most)."; return; }
    const r = new FileReader();
    r.onload = () => look({ image: r.result });
    r.readAsDataURL(f);
  };
  $("im-file").addEventListener("change", (e) => { picture(e.target.files[0]); e.target.value = ""; });
  $("im-dialog").addEventListener("paste", (e) => { const f = [...e.clipboardData.files][0]; if (f && !got) { e.preventDefault(); picture(f); } });
  $("im-yes").addEventListener("click", async () => { const v = await post("import", { code: got.code }); if (v.ok) $("im-dialog").close(); else $("im-msg").textContent = v.message; });
  // A list: shows what's in it, the ones you have already not ticked; nothing is saved before the button.
  const got1 = (p) => (p ? `<span class="ls-pic">${p.jpg ? `<img src="data:image/jpeg;base64,${esc(p.jpg)}" alt="">` : ""}<span>${esc(p.about)}<span class="pic-chips small">${chips({ look: { icons: p.icons } }, { press: false })}</span></span></span>` : "");
  const ticked = () => rows.filter((_, i) => $("im-rows").querySelector(`[data-i="${i}"]`)?.checked);
  // Places you have too: only the names go on yours.
  const both = () => { const t = ticked(); return rows.filter((r) => r.have != null && !t.includes(r)); };
  const countIn = () => { const n = ticked().length, b = both().length; $("im-list-yes").textContent = !n && b ? "Add only the names" : `Save ${plural(n, "spot")}`; $("im-list-yes").disabled = !n && !b; };
  async function lookList(f) {
    if (!f) return;
    if (f.size > 24e6) { $("im-msg").textContent = "This file is too big for a map."; return; }
    lookText(await f.text());
  }
  async function lookText(text) {
    const v = await send("list_read", { text });
    $("im-msg").textContent = v.error ?? "";
    if (!v.ok) return;
    rows = v.spots; pics = new Map((v.pictures ?? []).map((p) => [p.spot, p]));
    const have = rows.filter((r) => r.have != null).length, blind = [...new Set(rows.filter((r) => !r.placed && r.spot.body).map((r) => r.spot.body))];
    $("im-list-sum").innerHTML = `<b>${rows.length} spot${rows.length === 1 ? "" : "s"}</b> in this list${have ? `, ${have} you already have or that are in it twice` : ""}.${v.bad ? ` ${v.bad} damaged one${v.bad === 1 ? " was" : "s were"} left out.` : ""}${v.more ? " The painted ground in it is left out: only spots are shared." : ""}`;
    $("im-rows").innerHTML = rows.map(({ spot: s, have }, i) => `<li${have != null ? ' class="had"' : ""}><input type="checkbox" data-i="${i}" id="im-r${i}"${have != null ? "" : " checked"}>${kindIcon(s.kind)}<label for="im-r${i}"><b>${esc(s.name)}</b><span class="sub">${[KIND_LABEL[s.kind], s.ore && esc(s.ore), where(s), by([s.by, ...(s.also ?? []).map((a) => a[0])])].filter(Boolean).join(" · ")}</span>${have != null ? `<span class="ls-had">Same as "${esc(have)}"${s.by ? ": the name goes on yours" : ""}</span>` : ""}${got1(pics.get(i))}</label></li>`).join("");
    $("im-list-note").textContent = blind.length ? `Not calibrated on your PC yet: ${blind.join(", ")}. Those spots go in your list, show on the map once you calibrate there, and only exact copies can be recognised.` : "";
    countIn(); show("im-list");
  }
  $("im-listfile").addEventListener("change", (e) => { lookList(e.target.files[0]); e.target.value = ""; });
  $("im-list").addEventListener("change", countIn);
  $("im-list").addEventListener("click", (e) => {
    const a = e.target.closest("[data-all]")?.dataset.all;
    if (a) { rows.forEach((r, i) => { $("im-rows").querySelector(`[data-i="${i}"]`).checked = a === "new" && r.have == null; }); countIn(); }
  });
  $("im-list-yes").addEventListener("click", async () => {
    const v = await send("list_import", { codes: ticked().map((r) => r.code), also: both().map((r) => r.code), me: me(), pictures: rows.flatMap((r, i) => (pics.has(i) && ticked().includes(r) ? [{ code: r.code, ...pics.get(i) }] : [])) });
    if (v.ok) { $("im-dialog").close(); say(v.message); } else $("im-msg").textContent = v.error;
  });
  // Opened from a friend's link: /trip/#spot=VD1-…, which the Trip page passes on here. Taken off the address, so a reload doesn't ask again.
  const fromLink = () => {
    if (!location.hash.startsWith("#spot=")) return;
    const code = location.hash.slice(6);
    history.replaceState(null, "", "#spots");
    look({ code });
  };
  addEventListener("hashchange", fromLink);
  fromLink();

  return { list, open(b) {
    spot = b;
    // Your own name for the spot is offered; one the app made from the game's place name isn't.
    const own = ownName(b);
    $("sh-body-l").textContent = b.space ? "Star system" : "Planet or moon"; $("sh-body").setAttribute("list", b.space ? "sh-systems" : "sh-bodies");
    $("sh-name").value = own ? b.name : ""; $("sh-body").value = "";
    $("sh-out").hidden = true; $("sh-msg").textContent = "";
    $("sh-dialog").showModal();
    $(own ? "sh-body" : "sh-name").focus();
  } };
}
// Not a name the app made from the game's place name.
export const ownName = (b) => ![b.place, bodyName(b), "Location"].some((p) => p && b.name.startsWith(p));
const where = (s) => (s.space ? `in space${s.body ? ` (${esc(s.body)})` : ""}` : s.body ? `on ${esc(s.body)}` : "no planet given");
const bodyName = (b) => b.body_key || b.body || "";
