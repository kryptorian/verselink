// The Trade page: what is on board and where to sell it, runs, prices, and the copilot who keeps count.
// All sums come from the app (crates/core/src/trade.rs); this page only shows them.
import { connectTelemetry } from "../common.js";
import { ask } from "../dialog.js";
import { drawHold } from "./hold.js";
import { goodArt, tint, worldArt } from "./pictures.js";

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const num = (n) => Math.round(n ?? 0).toLocaleString();
const scu = (n) => (Math.round(n * 100) / 100).toLocaleString();
const keep = (k, v) => { try { localStorage.setItem(`scdash.trade.${k}`, JSON.stringify(v)); } catch { /* not kept */ } };
const kept = (k, d) => { try { return JSON.parse(localStorage.getItem(`scdash.trade.${k}`)) ?? d; } catch { return d; } };
const where = (p) => [p.moon, p.planet].filter((x) => x && x !== p.name).join(", ") || p.system;
function ago(at) {
  const h = (Date.now() / 1000 - at) / 3600;
  return h < 1 ? "just now" : h < 24 ? `${Math.round(h)} h ago` : h < 48 ? "yesterday" : `${Math.round(h / 24)} days ago`;
}
const seen = (a, b) => (ago(a) === ago(b) ? ago(a) : `${ago(b)} to ${ago(a)}`);

let state = { hold: [], used: 0, talk: [] }, goods = [], places = [], tab = "sell";
const room = () => state.scu || 0;

async function get(what, q = {}) {
  const r = await fetch(`/api/trade${what ? `/${what}` : ""}?${new URLSearchParams(Object.entries(q).filter(([, v]) => v !== "" && v != null))}`), v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `Error ${r.status}`);
  return v;
}
async function post(what, body = {}) {
  const r = await fetch(`/api/trade/${what}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }), v = await r.json().catch(() => ({}));
  if (!r.ok) { fault(v.error || "That didn't work."); return false; }
  fault(""); show(v);
  return true;
}
function fault(text) { $("fault").textContent = text; $("fault").hidden = !text; }

// ---- the hold
const pencil = '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16z"/></svg>';
function showHold() {
  const h = state.hold, all = Math.max(room(), state.used, 1);
  $("ship").textContent = state.ship ?? "";
  drawHold($("bay"), h, room());
  $("bay").setAttribute("aria-label", h.length ? `Your cargo drawn as containers: ${h.map((i) => `${scu(i.scu)} SCU ${i.name}`).join(", ")}` : "An empty cargo bay");
  $("fill").innerHTML = h.map((i) => `<i style="width:${(i.scu / all) * 100}%;background:${tint(i.name)}"></i>`).join("");
  $("used").innerHTML = room() ? `<span><span class="n">${scu(state.used)}</span> of <span class="n">${scu(room())}</span> SCU used</span><span class="sp ${state.used > room() ? "am" : "mu"}">${state.used > room() ? "more than fits" : `<span class="n">${scu(room() - state.used)}</span> free`}</span>` : `<span><span class="n">${scu(state.used)}</span> SCU on board</span>`;
  $("items").innerHTML = h.map((i, n) => `<div class="td-item"><img src="${goodArt(i.name)}" alt=""><div><b>${esc(i.name)}</b><span class="${i.paid == null ? "gr" : "mu"}">${i.paid == null ? "found" : i.paid ? `bought for ${num(i.paid)}` : "bought"}</span></div><span class="n">${scu(i.scu)} SCU</span><button type="button" class="btn" data-edit="${n}" aria-label="Change ${esc(i.name)}">${pencil}</button></div>`).join("");
  $("empty").hidden = !h.length;
}

// ---- where to sell it
let sells = null, sellSystem = kept("sellSystem", null), sellFor = "";
const inSystem = () => sellSystem ?? state.system ?? "";
const systemOptions = (now) => `<option value="">All star systems</option>${(state.systems ?? []).map((s) => `<option${s === now ? " selected" : ""}>${esc(s)}</option>`).join("")}`;
async function loadSell() {
  const key = JSON.stringify([state.hold, inSystem(), state.at]);
  if (key === sellFor) return;
  sellFor = key;
  if (!state.hold.length) { sells = null; showSell(); return; }
  try { const v = await get("sell", { system: inSystem() }); if (sellFor === key) { sells = v; showSell(); } } catch (e) { sellFor = ""; fault(e.message); }
}
function takes(s) {
  const short = s.items.filter((i) => i.short), none = state.hold.filter((h) => !s.items.some((i) => i.id === h.id)).map((h) => h.name);
  if (!short.length && !none.length) return ["gr", "everything"];
  return ["am", [...short.map((i) => `only ${scu(i.scu)} SCU of ${i.name.toLowerCase()}`), none.length ? `no ${[...new Set(none)].join(", ").toLowerCase()}` : ""].filter(Boolean).join("; ")];
}
function showSell() {
  const box = $("sell"), pick = `<label class="td-row mu sp">In <select id="s-system">${systemOptions(inSystem())}</select></label>`;
  if (!state.hold.length) {
    box.innerHTML = `<section class="td-pan deep td-best"><div class="td-row wrap"><img src="art/sell.webp" alt="" style="width:170px;height:160px;object-fit:contain"><div style="flex:1 1 260px"><h3 class="td-big">What's on board?</h3><p class="mu">Add your cargo, or just tell the copilot: “I found 32 medical supplies and 24 gold.” Then you see here where it sells best.</p></div></div></section>`;
    return;
  }
  const s = sells?.stops ?? [];
  if (!s.length) {
    box.innerHTML = `<section class="td-pan deep"><div class="td-row wrap"><h2>Nobody ${inSystem() ? `in ${esc(inSystem())} ` : ""}is known to buy this.</h2>${pick}</div>${inSystem() ? '<p class="mu">Try all star systems.</p>' : ""}</section>`;
    return;
  }
  const [b, ...rest] = s, paid = state.hold.every((h) => h.paid == null || h.paid > 0) ? b.items.reduce((a, i) => a + state.hold.filter((h) => h.id === i.id).reduce((x, h) => x + (h.paid ?? 0), 0), 0) : 0, [cls, what] = takes(b);
  const split = sells.split ?? [], more = split.reduce((a, x) => a + x.get, 0) - b.get;
  box.innerHTML = `<section class="td-pan deep td-best">${worldArt(b, "td-world")}
    <div class="td-head"><div><span class="gr"><b>Best single stop</b></span><h3 class="td-big">${esc(b.name)}</h3><p class="mu">${esc(where(b) === b.system ? b.system : `${where(b)}, ${b.system}`)}</p><p class="${cls}">${cls === "gr" ? "✓ Buys all you carry" : `Takes ${esc(what)}`}</p></div>
    <div><span class="mu">You get about</span><div class="n gr sum">${num(b.get)}</div><p class="mu">aUEC${paid ? `, <span class="n ${b.get > paid ? "gr" : "am"}">${num(b.get - paid)}</span> of it profit` : ""}</p></div></div>
    <div class="td-takes">${b.items.map((i) => `<div class="cell"><img src="${goodArt(i.name)}" alt=""><b>${esc(i.name)}</b>${i.short ? `<span class="am small">${scu(i.scu)} SCU</span>` : ""}<div class="n gr">${num(i.get)}</div></div>`).join("")}</div>
    <div class="td-row wrap"><button type="button" class="btn go" data-trip="${b.i}">Show the trip</button><button type="button" class="btn" data-sold>I sold it here</button><span class="mu sp">Seen ${seen(Math.min(...b.items.map((i) => i.at)), Math.max(...b.items.map((i) => i.at)))}</span></div></section>
    <section class="td-pan"><div class="td-row wrap"><h2>${rest.length ? "Other places" : "No other place known"}</h2>${pick}</div>
    ${rest.length ? `<div class="td-scroll"><table class="td-t"><thead><tr><th scope="col">Place</th><th scope="col">Buys</th><th scope="col">Seen</th><th scope="col" class="r">You get</th><th></th></tr></thead><tbody>${rest.slice(0, 6).map((x) => { const [c, t] = takes(x); return `<tr><th scope="row"><div class="who">${worldArt(x)}<span><b>${esc(x.name)}</b><span class="mu">${esc(where(x))}</span></span></div></th><td class="${c}">${esc(t)}</td><td><span class="mu">${ago(Math.min(...x.items.map((i) => i.at)))}</span></td><td class="r n gr">${num(x.get)}</td><td class="r"><button type="button" class="btn small" data-trip="${x.i}">Go<span class="wide"> here</span></button></td></tr>`; }).join("")}</tbody></table></div>` : ""}
    ${split.length > 1 && more > 0 ? `<div class="td-row wrap cell"><span style="flex:1 1 280px"><b>Sell each at its best place</b><br><span class="mu">${split.length} stops: ${esc(split.map((x) => x.name).join(", "))}</span></span><span class="n gr">+${num(more)}</span><button type="button" class="btn" data-split>Show the trip</button></div>` : ""}</section>`;
}
$("sell").addEventListener("change", (e) => { if (e.target.id === "s-system") { sellSystem = e.target.value; keep("sellSystem", sellSystem); loadSell(); } });
$("sell").addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  const up = (ok) => ok && scrollTo({ top: 0, behavior: "smooth" });
  if (b.dataset.trip) post("trip", { to: Number(b.dataset.trip), system: inSystem() }).then(up);
  else if ("split" in b.dataset) post("trip", { split: true, system: inSystem() }).then(up);
  else if ("sold" in b.dataset) post("sold", { items: sells.stops[0].items.map((i) => ({ id: i.id, scu: i.scu })) });
});

// ---- the trip
function showTrip() {
  const t = state.trip, box = $("trip");
  box.hidden = !t;
  if (!t) return;
  const now = t.steps[t.at], here = state.here && state.here.name === now.place.name && state.here.system === now.place.system;
  box.innerHTML = `<div><h2>Your trip</h2><span class="${here ? "gr" : "mu"}">${here ? "You are here" : `Next: fly to ${esc(now.place.name)}`}</span></div><div class="td-steps">${t.steps.map((s, i) => `<div class="td-step${i === t.at ? " on" : ""}"><img src="${goodArt(s.items[0]?.name ?? "")}" alt=""><span><b>${i < t.at ? "✓ " : ""}<span class="${s.act === "buy" ? "am" : "gr"}">${s.act === "buy" ? "Buy at" : "Sell at"} ${esc(s.place.name)}</span></b><span class="mu">${esc(where(s.place))} · ${s.items.map((x) => `${scu(x.scu)} ${esc(x.name.toLowerCase())}`).join(", ")} · <span class="n">${num(s.sum)}</span></span></span></div>`).join("")}</div><div class="td-row wrap"><button type="button" class="btn go" data-do="step">${now.act === "buy" ? "I bought it" : "I sold it"}</button><button type="button" class="btn" data-do="stop">End the trip</button></div>`;
}
$("trip").addEventListener("click", (e) => { const d = e.target.closest("button")?.dataset.do; if (d) post(d); });

// ---- runs
let runs = [], picked = 0, timer = 0, runsFor = "", money = kept("money", null);
const wish = { one: kept("one", true), legal: kept("legal", true), start: kept("start", null) };
$("w-one").checked = wish.one; $("w-legal").checked = wish.legal;
function showWish() {
  if (document.activeElement !== $("w-scu")) $("w-scu").value = room() || kept("scu", "") || "";
  $("w-ship").textContent = state.own ? "typed by you" : room() ? `from your ${state.ship}` : "type how much your ship carries";
  if (document.activeElement !== $("w-money")) $("w-money").value = money ?? (state.wallet ? Math.floor(state.wallet) : "");
  $("w-wallet").textContent = money == null ? (state.wallet ? "from your wallet" : "") : "typed by you";
  const now = wish.start ?? (state.system ? `s:${state.system}` : "s:"), sel = $("w-start");
  const key = JSON.stringify([places.length, state.systems, state.here?.i, now]);
  if (sel.dataset.key !== key) {
    sel.dataset.key = key;
    sel.innerHTML = `<option value="s:">Anywhere</option>${state.here ? '<option value="here">Where I am now</option>' : ""}${(state.systems ?? []).map((s) => `<option value="s:${esc(s)}">Anywhere in ${esc(s)}</option>`).join("")}${(state.systems ?? []).map((s) => `<optgroup label="${esc(s)}">${places.filter((p) => p.system === s).sort((a, b) => a.name.localeCompare(b.name)).map((p) => `<option value="p:${esc(`${p.system}/${p.name}`)}">${esc(p.name)}</option>`).join("")}</optgroup>`).join("")}`;
    sel.value = now; if (sel.selectedIndex < 0) sel.value = "s:";
  }
  $("w-here").textContent = state.here ? `you are at ${state.here.name}` : "";
}
function start() {
  const v = $("w-start").value;
  if (v === "here") return { from: state.here?.i, system: "" };
  if (v.startsWith("p:")) return { from: places.find((p) => `p:${p.system}/${p.name}` === v)?.i, system: "" };
  return { system: v.slice(2) };
}
async function loadRuns() {
  if (tab !== "runs") return;
  const q = { scu: $("w-scu").value, money: $("w-money").value, one: $("w-one").checked ? 1 : 0, legal: $("w-legal").checked ? 1 : 0, ...start() }, key = JSON.stringify([q, state.at]);
  if (key === runsFor) return;
  runsFor = key;
  try { const v = await get("runs", q); if (runsFor === key) { runs = v.runs; picked = 0; showRuns(); } } catch (e) { runsFor = ""; fault(e.message); }
}
const LIMIT = { stock: "all they had", wants: "all they usually take", money: "all your money buys" };
function showRuns() {
  const r = runs[picked], box = $("runs");
  if (!r) { box.innerHTML = '<section class="td-pan deep"><h2>No run with a profit here right now</h2><p class="mu">Try another start, more money, or turn off “Stay in one star system”.</p></section>'; return; }
  const top = Math.max(...runs.map((x) => x.profit), 1), far = (x) => (x.far == null ? "" : x.far < 0.5 ? "close by" : `<span class="n">${num(x.far)}</span> Gm`);
  const end = (p, cls, word, price, shop) => `<div><div class="orb">${worldArt(p)}</div><b class="${cls}">${word} ${esc(p.name)}</b><span class="mu">${esc(where(p))}</span><br><span class="n">${num(price)}</span> <span class="mu">per SCU</span></div>`;
  box.innerHTML = `<section class="td-pan deep"><div class="td-row wrap"><span class="tag am">${picked ? `Number ${picked + 1}` : "Most profit"}</span><h3 class="td-big">${esc(r.name)}</h3><span class="mu">${scu(r.scu)} SCU${r.limit ? `, ${LIMIT[r.limit]}` : ", a full hold"}</span><span class="mu sp">Prices seen ${seen(r.at, r.at_new)}</span></div>
    <div class="td-way">${end(r.from, "am", "Buy at", r.buy)}<div class="mid"><svg class="path" viewBox="0 0 320 30" aria-hidden="true" fill="none" stroke="var(--cyan)" stroke-width="2.5"><path d="M4 26C90 -4 230 -4 312 24" stroke-dasharray="2 8" stroke-linecap="round"/><path d="M300 12l14 13-18 3"/></svg><img class="what" src="${goodArt(r.name)}" alt="">${r.from.system !== r.to.system ? '<span class="am">through a jump point</span>' : far(r) ? `<span class="mu">${far(r)}${r.far >= 0.5 ? " apart" : ""}</span>` : ""}</div>${end(r.to, "gr", "Sell at", r.sell)}</div>
    <div class="td-sums"><div class="cell"><span class="mu">You pay</span><span class="n am">${num(r.cost)}</span></div><div class="cell"><span class="mu">You get</span><span class="n">${num(r.get)}</span></div><div class="cell win"><span class="mu">Profit</span><span class="n gr">${num(r.profit)}</span></div><button type="button" class="btn go" data-go>Start this run</button></div></section>
    ${runs.length > 1 ? `<section class="td-pan"><h2>More runs for your ship</h2><div class="td-scroll"><table class="td-t"><thead><tr><th scope="col">Cargo</th><th scope="col">Buy at</th><th scope="col">Sell at</th><th scope="col">Trip</th><th scope="col" class="r">You pay</th><th scope="col" class="r">Profit</th></tr></thead><tbody>${runs.slice(0, 15).map((x, i) => `<tr data-i="${i}"${i === picked ? ' class="on"' : ""}><th scope="row"><div class="who"><img class="good" src="${goodArt(x.name)}" alt="" loading="lazy"><button type="button"><b>${esc(x.name)}</b><span class="mu">${scu(x.scu)} SCU</span></button></div></th><td><span class="am">${esc(x.from.name)}</span><span class="mu">${esc(where(x.from))}</span></td><td><span class="gr">${esc(x.to.name)}</span><span class="mu">${esc(where(x.to))}</span></td><td>${x.from.system !== x.to.system ? esc(`to ${x.to.system}`) : far(x)}${x.limit ? `<span class="mu">${LIMIT[x.limit]}</span>` : ""}</td><td class="r n am">${num(x.cost)}</td><td class="r"><span class="n gr">${num(x.profit)}</span><span class="td-bar"><i style="width:${(x.profit / top) * 100}%;background:var(--green)"></i></span></td></tr>`).join("")}</tbody></table></div></section>` : ""}`;
}
$("runs").addEventListener("click", (e) => {
  const row = e.target.closest("tr[data-i]"), r = runs[picked];
  if (row) { picked = Number(row.dataset.i); showRuns(); $("runs").scrollIntoView({ block: "start", behavior: "smooth" }); } else if (e.target.closest("[data-go]")) post("trip", { kind: "run", id: r.id, from: r.from.i, to: r.to.i, scu: r.scu }).then((ok) => ok && scrollTo({ top: 0, behavior: "smooth" }));
});
$("wish").addEventListener("focusout", () => setTimeout(showWish, 900));
$("wish").addEventListener("submit", (e) => e.preventDefault());
$("wish").addEventListener("input", (e) => {
  const t = e.target;
  if (t.id === "w-scu") { keep("scu", t.value); clearTimeout(timer); timer = setTimeout(() => post("ship", { scu: Number(t.value) || null }), 700); }
  if (t.id === "w-money") { money = t.value === "" ? null : t.value; keep("money", money); }
  if (t.id === "w-one") keep("one", t.checked);
  if (t.id === "w-legal") keep("legal", t.checked);
  if (t.id === "w-start") { wish.start = t.value; keep("start", t.value); }
  clearTimeout(loadRuns.wait); loadRuns.wait = setTimeout(loadRuns, 250);
});

// ---- prices
const KINDS = { Metals: ["metal", "alloy"], Crystals: ["mineral", "minteral", "raw materials"], Gas: ["gas", "halogen", "fuel", "liquid"], Medical: ["medical", "drug", "vice"], Food: ["food", "agricultural", "natural", "organics", "seed", "animal", "commodity"], Goods: ["man-made", "scrap", "waste", "explosive", "ammunition", "crafting", "temporary"] };
let kind = "", good = Number(location.hash.match(/good=(\d+)/)?.[1]) || kept("good", 0), priceSystem = kept("priceSystem", "");
const fits = (g, q) => g.name.toLowerCase().includes(q.trim().toLowerCase());
const tile = (g, on, prices) => `<button type="button" class="td-tile" data-good="${g.id}"${on == null ? "" : ` aria-pressed="${on}"`}><img src="${goodArt(g.name)}" alt="" loading="lazy"><b>${esc(g.name)}</b>${prices ? `<span class="n ${g.buy ? "am" : "mu"}">${g.buy ? num(g.buy) : "not sold"}</span><span class="n ${g.sell ? "gr" : "mu"}">${g.sell ? num(g.sell) : "no buyer"}</span>` : ""}</button>`;
async function loadGoods() {
  try { goods = (await get("goods", { system: priceSystem })).goods; if (!goods.some((g) => g.id === good)) good = goods.find((g) => g.name === "Gold")?.id ?? goods[0]?.id; showGoods(); } catch (e) { fault(e.message); }
}
function showGoods() {
  const q = $("p-find").value, list = goods.filter((g) => fits(g, q) && (!kind || KINDS[kind].includes(g.kind.toLowerCase()))).sort((a, b) => !(a.buy || a.sell) - !(b.buy || b.sell));
  $("p-kinds").innerHTML = ["", ...Object.keys(KINDS)].map((k) => `<button type="button" class="btn small" data-kind="${k}" aria-pressed="${k === kind}">${k || `All ${goods.length}`}</button>`).join("");
  $("p-goods").innerHTML = list.map((g) => tile(g, g.id === good, true)).join("") || '<p class="mu">Nothing by that name.</p>';
  if (!$("p-system").options.length || $("p-system").dataset.n !== String(state.systems?.length)) { $("p-system").innerHTML = systemOptions(priceSystem); $("p-system").dataset.n = state.systems?.length; }
}
async function showGood() {
  const id = good, box = $("p-good");
  if (!id) return;
  let v;
  try { v = await get("prices", { id, system: priceSystem }); } catch (e) { fault(e.message); return; }
  if (id !== good) return;
  const have = state.hold.filter((h) => h.id === id).reduce((a, h) => a + h.scu, 0), gain = v.buy[0] && v.sell[0] ? v.sell[0].price - v.buy[0].price : null;
  const rows = (l, buy) => l.slice(0, 12).map((o) => `<tr><th scope="row"><div class="who">${worldArt(o)}<span><b>${esc(o.name)}</b><span class="mu">${esc(where(o) === o.system ? o.system : `${where(o)}, ${o.system}`)}</span></span></div></th><td>${buy ? (o.stock ? `<span class="n">${num(o.stock)}</span>` : '<span class="am">sold out</span>') : o.wants ? `<span class="n">${num(o.wants)}</span>` : o.usual ? `<span class="mu">usually ${num(o.usual)}</span>` : '<span class="mu">not known</span>'}</td><td><span class="mu">${ago(o.at)}</span></td><td class="r n ${buy ? "am" : "gr"}">${num(o.price)}</td></tr>`).join("");
  const table = (l, buy) => (l.length ? `<div class="td-scroll"><table class="td-t"><thead><tr><th scope="col">Place</th><th scope="col">${buy ? "In stock, SCU" : "Takes, SCU"}</th><th scope="col">Seen</th><th scope="col" class="r">Price</th></tr></thead><tbody>${rows(l, buy)}</tbody></table></div>` : `<p class="mu">${buy ? "No shop is known to sell it." : "Nobody is known to buy it."}</p>`);
  box.innerHTML = `<div class="td-look"><img src="${goodArt(v.name)}" alt=""><div><h3 class="td-big">${esc(v.name)}</h3><p class="mu">${esc(v.kind)}, ${v.illegal ? '<span class="am">illegal to carry</span>' : "legal to carry"}</p>${have ? `<p>You have <span class="n">${scu(have)}</span> SCU in your hold</p>` : ""}<button type="button" class="btn small" data-add="${id}" style="margin-top:8px">+ Add to my hold</button></div><div>${gain == null ? "" : `<span class="mu">Profit per SCU</span><div class="n ${gain > 0 ? "gr" : "am"} sum">${gain < 0 ? "−" : ""}${num(Math.abs(gain))}</div>`}</div></div><div><h2 class="am">Buy here</h2>${table(v.buy, true)}</div><div><h2 class="gr">Sell here</h2>${table(v.sell, false)}</div>`;
}
$("p-find").addEventListener("input", showGoods);
$("p-system").addEventListener("change", (e) => { priceSystem = e.target.value; keep("priceSystem", priceSystem); loadGoods().then(showGood); });
$("p-kinds").addEventListener("click", (e) => { const b = e.target.closest("button"); if (b) { kind = b.dataset.kind; showGoods(); } });
$("p-goods").addEventListener("click", (e) => {
  const b = e.target.closest("[data-good]");
  if (!b) return;
  good = Number(b.dataset.good); keep("good", good);
  for (const t of $("p-goods").children) t.setAttribute("aria-pressed", String(t === b));
  showGood().then(() => { const r = $("p-good").getBoundingClientRect(); if (r.top > innerHeight * 0.6 || r.top < 0) $("p-good").scrollIntoView({ block: "start", behavior: "smooth" }); });
});
$("p-good").addEventListener("click", (e) => { const b = e.target.closest("[data-add]"); if (b) edit(null, Number(b.dataset.add)); });

// ---- adding and changing cargo
let item = null, chosen = null;
function choose(id) {
  const g = goods.find((x) => x.id === id);
  chosen = g ?? null;
  $("e-pick").hidden = !!g; $("e-more").hidden = !g; $("e-fault").hidden = true;
  if (g) { $("e-art").src = goodArt(g.name); $("e-name").textContent = g.name; $("e-scu").focus(); } else $("e-find").focus();
}
const showPick = () => { $("e-goods").innerHTML = goods.filter((g) => fits(g, $("e-find").value)).map((g) => tile(g)).join("") || '<p class="mu">Nothing by that name.</p>'; };
function edit(i, id) {
  item = i;
  $("e-title").textContent = i ? "Change cargo" : "Add cargo"; $("e-find").value = ""; $("e-other").hidden = !!i; $("e-gone").hidden = !i;
  $("e-scu").value = i?.scu ?? ""; $("e-found").checked = !i || i.paid == null; $("e-bought").checked = !!i && i.paid != null; $("e-paid").value = i?.paid ? Math.round(i.paid) : ""; $("e-paid-row").hidden = !$("e-bought").checked;
  showPick(); $("edit").showModal(); choose(i?.id ?? id);
}
$("add").addEventListener("click", () => edit());
$("items").addEventListener("click", (e) => { const b = e.target.closest("[data-edit]"); if (b) edit(state.hold[b.dataset.edit]); });
$("e-find").addEventListener("input", showPick);
$("e-goods").addEventListener("click", (e) => { const b = e.target.closest("[data-good]"); if (b) choose(Number(b.dataset.good)); });
$("e-other").addEventListener("click", () => choose());
for (const r of ["e-found", "e-bought"]) $(r).addEventListener("change", () => { $("e-paid-row").hidden = !$("e-bought").checked; });
async function save(n) {
  if (n !== 0 && !(n > 0)) { $("e-fault").textContent = "How many SCU is it?"; $("e-fault").hidden = false; return; }
  const was = item ? item.paid == null : undefined;
  if (await post("set", { id: chosen.id, scu: n, found: $("e-found").checked, was, ...($("e-paid").value !== "" ? { paid: Number($("e-paid").value) } : {}) })) $("edit").close();
  else { $("e-fault").textContent = $("fault").textContent; $("e-fault").hidden = false; }
}
$("e-save").addEventListener("click", () => save(Number($("e-scu").value) || NaN));
$("e-gone").addEventListener("click", () => save(0));
$("edit").addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.tagName === "INPUT") { e.preventDefault(); if (chosen) $("e-save").click(); else $("e-goods").querySelector("button")?.click(); } });
$("empty").addEventListener("click", async () => { if (await ask("Empty the hold? This only clears the list in the app.", { ok: "Empty it" })) post("clear"); });

// ---- the copilot
let said = "";
function showTalk() {
  const t = state.talk ?? [], key = JSON.stringify(t);
  if (key !== said) {
    said = key;
    $("talk").innerHTML = t.length ? t.map((m) => `<p class="${m.who === "you" ? "you" : "copilot"}">${esc(m.text)}</p>`).join("") : '<p class="copilot">Tell me what you find or buy, and I keep count. For example: “I found 32 medical supplies and 24 gold.” Then ask: “Where can I sell it?” or “What is a good run?”</p>';
    setTimeout(() => { $("talk").scrollTop = $("talk").scrollHeight; });
  }
  const a = state.ask;
  $("picks").innerHTML = a ? `${a.options.map((o, n) => `<button type="button" class="btn" data-n="${n}">${esc(a.options.length === 1 && !o.startsWith("Yes") ? `Yes, ${o}` : o)}</button>`).join("")}${a.options.length ? '<button type="button" class="btn ghost" data-n="">No</button>' : ""}` : ["Where can I sell my cargo?", "What is a good run?"].map((q) => `<button type="button" class="btn small" data-q="${q}">${q}</button>`).join("");
  $("watch").checked = state.watch !== false;
}
$("picks").addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  if (b.dataset.q) tell(b.dataset.q); else post("answer", { ask: state.ask?.id, n: b.dataset.n === "" ? null : Number(b.dataset.n) });
});
async function tell(text) {
  const b = $("say").querySelector("button");
  b.disabled = true;
  await post("say", { text });
  b.disabled = false;
}
$("say").addEventListener("submit", (e) => { e.preventDefault(); const t = $("say-text").value.trim(); if (t) { $("say-text").value = ""; tell(t); } });
$("watch").addEventListener("change", (e) => post("watch", { on: e.target.checked }));

// ---- all of it
function show(v) {
  state = v;
  if (v.fault) fault(v.at ? `${v.fault} Showing the prices from ${ago(v.at)}.` : v.fault);
  showHold(); showTrip(); showWish(); showTalk(); loadSell(); loadRuns();
}
function open(t, push = true) {
  tab = ["sell", "runs", "prices"].includes(t) ? t : "sell";
  for (const b of document.querySelectorAll(".td-tabs [data-tab]")) { const on = b.dataset.tab === tab; b.setAttribute("aria-selected", String(on)); b.tabIndex = on ? 0 : -1; $(`view-${b.dataset.tab}`).hidden = !on; }
  if (push) { keep("tab", tab); history.replaceState(null, "", `#${tab}`); }
  if (tab === "runs") { showWish(); loadRuns(); }
  if (tab === "prices") { showGoods(); showGood(); }
}
document.querySelector(".td-tabs").addEventListener("click", (e) => { const b = e.target.closest("[data-tab]"); if (b) open(b.dataset.tab); });
document.querySelector(".td-tabs").addEventListener("keydown", (e) => {
  const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key], all = ["sell", "runs", "prices"];
  if (d) { open(all[(all.indexOf(tab) + d + 3) % 3]); $(`tab-${tab}`).focus(); }
});

connectTelemetry({}).addEventListener("trade", (e) => show(JSON.parse(e.data)));
open(location.hash.slice(1).split("&")[0] || kept("tab", "sell"), false);
(async () => {
  try {
    show(await get(""));
    await loadGoods();
    places = (await get("places")).places;
    // What the old page kept in this browser moves to the app, once.
    const old = JSON.parse(localStorage.getItem("scdash.cargo") || "[]");
    if (old.length) {
      localStorage.removeItem("scdash.cargo");
      if (!state.hold.length) for (const c of old) { const g = goods.find((x) => x.name.toLowerCase() === String(c.name).trim().toLowerCase()); if (g && Number(c.scu) > 0) await post("set", { id: g.id, scu: Number(c.scu), found: true }); }
    }
    show(await get(""));
    open(tab, false);
  } catch (e) { fault(e.message); }
})();
