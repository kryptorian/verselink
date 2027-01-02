// Orders on foot: the squad's commander sends one with a press, and it brings up a card at everybody else. Each of them
// decides whether their character does it. The host leads, or hands it to one squadmate.
import { $, v as radio, es, make, pretty, cap, say } from "./radio.js";
import { state, putSet, emote, go, onScenes } from "./scenes.js";
import { combo } from "/keys.js";
import { ask } from "/dialog.js";

let room = null, to = "", waiting = 0, picked = 0;
const get = async (what = "", body) => {
  const r = await fetch(`/api/command${what}`, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {}), d = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(d.error || `Error ${r.status}`);
  return d;
};
const inSquad = () => !!room && room.role !== "none" && room.ready && !!room.commander;
export const leads = () => inSquad() && room.leads === true;
const pilots = () => (room?.pilots ?? []).filter((p) => p.app);
const name = (id) => pilots().find((p) => p.id === id)?.name ?? "the host";
const orders = () => state()?.set.orders ?? [];
const edit = (id, change) => putSet((s) => { const o = s.orders.find((o) => o.id === id); if (o) change(o); });
/** The same choices again would close a list that the player has open. */
const options = (e, list, value) => { const k = JSON.stringify(list); if (e.dataset.is !== k) { e.dataset.is = k; e.replaceChildren(...list.map(([id, t]) => new Option(t, id))); } if (document.activeElement !== e) e.value = value; };

function buttons(box) {
  const k = JSON.stringify([orders(), leads(), to]);
  if (box.dataset.is === k) return;
  box.dataset.is = k;
  box.replaceChildren(...orders().map((o) => {
    const b = make("button", { type: "button", className: "tk-b or-b", disabled: !leads(), title: `“${o.line}”${o.emote ? ` Asks for the emote ${emote(o.emote)}.` : ""}` }, make("span", { textContent: o.name }));
    if (o.key) b.append(make("kbd", { textContent: cap(o.key), title: pretty(o.key) }));
    b.onclick = () => go({ do: "order", id: o.id, to }, b).then(() => { b.disabled = !leads(); });
    return b;
  }));
}

function done(box) {
  const list = leads() || room?.role === "host" ? room?.orders ?? [] : [];
  box.hidden = !inSquad() || !list.length;
  const k = JSON.stringify(list);
  if (box.dataset.is === k) return;
  box.dataset.is = k;
  box.replaceChildren(...list.slice(0, 4).map((o) => make("li", {}, make("b", { textContent: `“${o.text}”` }), make("span", { textContent: o.done.length ? `${o.done.join(", ")} did it` : "Nobody has done it yet" }), make("small", { textContent: `${o.to.length ? `to ${o.to.join(", ")}, ` : ""}${new Date(o.atMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}` }))));
}

function editor() {
  const list = $("or-list"), k = JSON.stringify([orders(), picked, state().emotes]);
  if (list.dataset.is === k || (list.contains(document.activeElement) && ["INPUT", "SELECT"].includes(document.activeElement.tagName) && list.dataset.p === String(picked) && list.dataset.n === String(orders().length))) return;
  Object.assign(list.dataset, { is: k, p: picked, n: orders().length });
  const field = (label, e) => make("label", {}, label, e);
  const choose = (o, f, none) => { const s = make("select"); s.append(new Option(none, ""), ...state().emotes.map((x) => new Option(x.name, x.id))); if (o[f] && !state().emotes.some((x) => x.id === o[f])) s.add(new Option(emote(o[f]), o[f])); s.value = o[f]; s.onchange = () => edit(o.id, (o) => { o[f] = s.value; }); return s; };
  list.replaceChildren(...orders().map((o) => {
    const open = make("button", { type: "button", className: `sc-row${o.id === picked ? " on" : ""}` }, make("b", { textContent: o.name }), make("span", { textContent: `“${o.line}”` }), make("i", { textContent: emote(o.emote) }), make("kbd", { textContent: o.key ? pretty(o.key) : "", hidden: !o.key }));
    open.setAttribute("aria-expanded", String(o.id === picked));
    open.onclick = () => { waiting = 0; picked = o.id === picked ? 0 : o.id; draw(); };
    const li = make("li", {}, open);
    if (o.id === picked) {
      const text = (f, max) => { const i = make("input", { value: o[f], maxLength: max, autocomplete: "off" }); i.onchange = () => edit(o.id, (o) => { o[f] = i.value; }); return i; };
      const key = make("button", { type: "button", className: "btn small ra-key", id: "or-key", textContent: o.key ? pretty(o.key) : "Set key", title: "Esc cancels, Backspace takes the key away" }), del = make("button", { type: "button", className: "btn small ghost", textContent: "Delete" });
      key.onclick = () => { waiting = waiting ? 0 : o.id; hold(!!waiting); key.textContent = waiting ? "Press a key" : o.key ? pretty(o.key) : "Set key"; };
      del.onclick = async () => { if (await ask(`Delete the order “${o.name}”?`, { ok: "Delete", danger: true })) { picked = 0; putSet((s) => { s.orders = s.orders.filter((x) => x.id !== o.id); }); } };
      li.append(make("div", { className: "org-form or-form" }, field("Name", text("name", 30)), field("What your character says", text("line", 160)), field("The emote you ask for", choose(o, "emote", "No emote")), field("Your own emote with it", choose(o, "own", "None")), make("div", { className: "row" }, key, del)));
    }
    return li;
  }));
}

function draw() {
  if (!state()) return;
  const sq = inSquad(), host = room?.role === "host", me = leads(), members = pilots();
  $("or-who-box").hidden = !(sq && host);
  if (sq && host) options($("or-who"), members.map((p) => [p.id, `${p.name}${p.id === room.me ? " (you)" : ""}`]), room.commander);
  if (to && !members.some((p) => p.id === to)) to = "";
  $("or-to-box").hidden = !me || members.length < 2;
  options($("or-to"), [["", "Everybody"], ...members.filter((p) => p.id !== room.me).map((p) => [p.id, p.name])], to);
  $("or-state").textContent = !room || room.role === "none" ? "Host or join a squad to give orders. Whoever hosts is the commander, and can hand it to somebody else."
    : !sq ? "Your host needs VerseLink 0.4.281 or newer for orders."
    : me ? `You are the commander. Press an order${radio?.settings?.talkKey ? "," : ""} or say “squad, attention” after push-to-talk. Everybody gets a card and decides themselves.` : `${name(room.commander)} is the commander. Their orders come up as a card, and your character only does it when you say yes.`;
  $("or-tk").hidden = !me;
  $("or-tk-who").hidden = !sq || me;
  $("or-tk-who").textContent = sq && !me ? `${name(room.commander)} gives the orders on foot.` : "";
  buttons($("or-all")); if (me) buttons($("or-tk-all"));
  done($("or-done")); done($("or-tk-done"));
  $("or-follow").checked = state().set.follow;
  editor();
}

// ---------------------------------------------------------------- a key for an order
const hold = (on) => fetch("/api/radio/hold", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ on }) }).catch(() => {});
addEventListener("keydown", (e) => {
  if (!waiting || ["Tab", "Enter", " "].includes(e.key)) return;
  e.preventDefault();
  const id = waiting, k = ["Backspace", "Delete"].includes(e.key) ? "" : e.key === "Escape" ? null : combo(e);
  if (e.key !== "Escape" && !k && k !== "") return;
  if (k === "" && !["Backspace", "Delete"].includes(e.key)) return;
  waiting = 0; hold(false); $("or-list").dataset.is = "";
  if (e.key === "Escape") draw(); else edit(id, (o) => { o.key = k; });
}, true);

$("or-who").onchange = async (e) => {
  const id = e.target.value, host = id === room.me;
  e.target.blur();
  try { room = await get("/commander", { id: host ? "" : id, yes: !host }); say("msg", host ? "You are the commander." : `${name(id)} is the commander now.`, true); } catch (x) { say("msg", x.message); }
  draw();
};
$("or-to").onchange = (e) => { to = e.target.value; e.target.blur(); draw(); };
$("or-follow").onchange = (e) => { const on = e.target.checked; putSet((s) => { s.follow = on; }); };
$("or-new").onclick = () => putSet((s) => { s.orders.push({ id: 0, name: "New order", line: "New order." }); }, () => { picked = Math.max(...orders().map((o) => o.id)); setTimeout(() => $("or-list").querySelector("input")?.select()); });
es.addEventListener("command", (e) => { room = JSON.parse(e.data); draw(); });
onScenes(draw);
get().then((r) => { room = r; draw(); }).catch(() => {});
