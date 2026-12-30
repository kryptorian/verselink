// Trade page: commodity prices and trade routes from UEX, asked for only with what the player
// picks here. Nothing from the game is sent (no location, ship or cargo).
import { connectTelemetry } from "../common.js";

const $ = (id) => document.getElementById(id);
const num = (n) => (n == null || Number.isNaN(n) ? "—" : Math.round(n).toLocaleString());
const money = (n) => (n == null ? "—" : `${num(n)} aUEC`);

async function uex(resource, params = {}) {
  const q = new URLSearchParams(Object.entries(params).filter(([, v]) => v !== "" && v != null));
  const r = await fetch(`/api/uex/${resource}${q.size ? "?" + q : ""}`);
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `Error ${r.status}`);
  return Array.isArray(v.data) ? v.data : [];
}

let commodities = [];
let terminals = [];
const byName = (list, name) => {
  const n = name.trim().toLowerCase();
  return list.find((x) => (x.label || x.name || "").toLowerCase() === n) ?? list.find((x) => (x.name || "").toLowerCase() === n);
};
const place = (r, pre = "") => [r[`${pre}star_system_name`], r[`${pre}planet_name`] || r[`${pre}orbit_name`], r[`${pre}moon_name`]].filter(Boolean).join(" › ");

function table(el, head, rows) {
  el.replaceChildren();
  const thead = el.createTHead().insertRow();
  for (const h of head) { const th = document.createElement("th"); th.textContent = h; thead.appendChild(th); }
  const body = el.createTBody();
  for (const r of rows) {
    const tr = body.insertRow();
    for (const c of r) { const td = tr.insertCell(); td.textContent = c; }
  }
}

async function loadLists() {
  try {
    commodities = (await uex("commodities")).filter((c) => c.is_buyable || c.is_sellable).sort((a, b) => a.name.localeCompare(b.name));
    const dl = $("commodity-list");
    dl.replaceChildren(...commodities.map((c) => new Option(c.name)));
  } catch (e) { $("price-sum").textContent = e.message; }
  try {
    const systems = await uex("star_systems");
    for (const s of systems.filter((s) => s.is_available || s.is_available_live)) { $("system").add(new Option(s.name, s.name)); $("cargo-system").add(new Option(s.name, s.name)); }
  } catch { /* the filter just stays at All systems */ }
  try {
    terminals = (await uex("terminals", { type: "commodity" })).filter((t) => t.is_available !== 0);
    for (const t of terminals) t.label = t.displayname || t.name;
    $("terminal-list").replaceChildren(...terminals.map((t) => {
      const o = document.createElement("option");
      o.value = t.label;
      o.textContent = [t.star_system_name, t.planet_name].filter(Boolean).join(" · ");
      return o;
    }));
  } catch { /* routes by commodity still work */ }
}

async function showPrices() {
  const c = byName(commodities, $("commodity").value);
  if (!c) { $("price-sum").textContent = commodities.length ? "Pick a commodity from the list." : "The commodity list didn't load. Is the internet reachable?"; return; }
  localStorage.setItem("scdash.tradeCommodity", c.name);
  $("price-sum").textContent = "Asking UEX…";
  try {
    const sys = $("system").value;
    const rows = (await uex("commodities_prices", { id_commodity: c.id })).filter((r) => !sys || r.star_system_name === sys);
    const buy = rows.filter((r) => r.price_buy > 0).sort((a, b) => a.price_buy - b.price_buy);
    const sell = rows.filter((r) => r.price_sell > 0).sort((a, b) => b.price_sell - a.price_sell);
    table($("buy"), ["Terminal", "Where", "Price / SCU", "Stock (SCU)"], buy.map((r) => [r.terminal_name, place(r), num(r.price_buy), num(r.scu_sell_stock)]));
    table($("sell"), ["Terminal", "Where", "Price / SCU", "Demand (SCU)"], sell.map((r) => [r.terminal_name, place(r), num(r.price_sell), num(r.scu_sell)]));
    const parts = [];
    if (buy[0]) parts.push(`Cheapest: ${num(buy[0].price_buy)} at ${buy[0].terminal_name}`);
    if (sell[0]) parts.push(`best sale: ${num(sell[0].price_sell)} at ${sell[0].terminal_name}`);
    if (buy[0] && sell[0]) parts.push(`margin ${num(sell[0].price_sell - buy[0].price_buy)} per SCU`);
    $("price-sum").textContent = parts.length ? parts.join(" · ") + "." : `No prices reported for ${c.name}${sys ? ` in ${sys}` : ""}.`;
    $("price-chip").textContent = c.name;
  } catch (e) { $("price-sum").textContent = e.message; }
}

async function findRoutes() {
  const scu = Math.max(1, Number($("scu").value) || 0);
  const budget = Number($("budget").value) || 0;
  localStorage.setItem("scdash.tradeScu", String(scu));
  const origin = $("origin").value.trim() ? byName(terminals, $("origin").value) : null;
  const com = $("route-commodity").value.trim() ? byName(commodities, $("route-commodity").value) : null;
  if (!origin && !com) { $("route-sum").textContent = "Pick a start terminal or a commodity from the lists."; return; }
  $("route-sum").textContent = "Asking UEX…";
  try {
    const params = {};
    if (origin) params.id_terminal_origin = origin.id;
    if (com) params.id_commodity = com.id;
    if (budget) params.investment = budget;
    const rows = await uex("commodities_routes", params);
    const out = rows.map((r) => {
      const margin = (r.price_destination || 0) - (r.price_origin || 0);
      let load = scu;
      if (r.scu_origin > 0) load = Math.min(load, r.scu_origin);
      if (r.scu_destination > 0) load = Math.min(load, r.scu_destination);
      if (budget && r.price_origin > 0) load = Math.min(load, Math.floor(budget / r.price_origin));
      return { r, margin, load, profit: load * margin, cost: load * (r.price_origin || 0) };
    }).filter((x) => x.margin > 0 && x.load > 0 && (!$("same-system").checked || x.r.origin_star_system_name === x.r.destination_star_system_name)).sort((a, b) => b.profit - a.profit).slice(0, 40);
    table($("routes"), ["Commodity", "Buy at", "Sell at", "Buy / SCU", "Sell / SCU", "Margin / SCU", "Your load", "Cost", "Profit"],
      out.map(({ r, margin, load, profit, cost }) => [r.commodity_name, `${r.origin_terminal_name} (${place(r, "origin_")})`, `${r.destination_terminal_name} (${place(r, "destination_")})`, num(r.price_origin), num(r.price_destination), num(margin), `${num(load)} SCU`, money(cost), money(profit)]));
    $("route-sum").textContent = out.length ? `${out.length} routes with a profit for ${num(scu)} SCU${budget ? ` and ${money(budget)}` : ""}. Load is limited by reported stock and demand.` : "No profitable routes reported for that choice.";
  } catch (e) { $("route-sum").textContent = e.message; }
}

// ---------------------------------------------------------------- sell my cargo
// Typed by the player (the game doesn't report cargo); kept in this browser.
const CARGO_KEY = "scdash.cargo";
let cargo = JSON.parse(localStorage.getItem(CARGO_KEY) || "[]");
if (!cargo.length) cargo = [{ name: "", scu: "" }];
const saveCargo = () => localStorage.setItem(CARGO_KEY, JSON.stringify(cargo));
function drawCargo() {
  const box = $("cargo-lines");
  box.replaceChildren();
  cargo.forEach((c, i) => {
    const row = document.createElement("div");
    row.className = "inline-form tr-form";
    row.innerHTML = '<label class="field-inline">Commodity <input list="commodity-list" autocomplete="off" placeholder="e.g. Laranite"></label><label class="field-inline">SCU <input type="number" min="0" step="1" style="width:100px"></label><button class="btn small ghost-plain" type="button" title="Remove this line">✕</button>';
    const [name, scu] = row.querySelectorAll("input");
    name.value = c.name; scu.value = c.scu;
    name.addEventListener("input", () => { c.name = name.value; saveCargo(); });
    scu.addEventListener("input", () => { c.scu = scu.value; saveCargo(); });
    row.querySelector("button").addEventListener("click", () => { cargo.splice(i, 1); if (!cargo.length) cargo.push({ name: "", scu: "" }); saveCargo(); drawCargo(); });
    box.appendChild(row);
  });
}
$("cargo-add").addEventListener("click", () => { cargo.push({ name: "", scu: "" }); saveCargo(); drawCargo(); });
$("cargo-clear").addEventListener("click", () => { cargo = [{ name: "", scu: "" }]; saveCargo(); drawCargo(); for (const t of ["cargo-stops", "cargo-each"]) $(t).replaceChildren(); $("cargo-sum").textContent = ""; $("cargo-total").textContent = ""; });

async function sellCargo() {
  const lines = cargo.map((c) => ({ c: byName(commodities, c.name || ""), scu: Number(c.scu) || 0, typed: c.name })).filter((l) => l.typed && l.scu > 0);
  const unknown = lines.filter((l) => !l.c).map((l) => l.typed);
  const good = lines.filter((l) => l.c);
  if (!good.length) { $("cargo-sum").textContent = unknown.length ? `Not in the commodity list: ${unknown.join(", ")}. Pick names from the list.` : "Add at least one commodity with an amount."; return; }
  $("cargo-sum").textContent = "Asking UEX…";
  const sys = $("cargo-system").value;
  try {
    const prices = await Promise.all(good.map((l) => uex("commodities_prices", { id_commodity: l.c.id })));
    const stops = new Map();
    const each = [];
    good.forEach((l, i) => {
      const sells = prices[i].filter((r) => r.price_sell > 0 && (!sys || r.star_system_name === sys)).sort((a, b) => b.price_sell - a.price_sell);
      const best = sells[0];
      each.push([l.c.name, `${num(l.scu)} SCU`, best ? `${best.terminal_name} (${place(best)})` : "nowhere reported", best ? num(best.price_sell) : "—", best ? money(best.price_sell * l.scu) : "—", best && best.scu_sell > 0 && best.scu_sell < l.scu ? `wants only ${num(best.scu_sell)} SCU` : ""]);
      for (const r of sells) {
        const k = r.id_terminal ?? r.terminal_name;
        if (!stops.has(k)) stops.set(k, { r, value: 0, items: [] });
        const st = stops.get(k);
        st.value += r.price_sell * l.scu;
        st.items.push(l.c.name);
      }
    });
    const ranked = [...stops.values()].sort((a, b) => b.items.length - a.items.length || b.value - a.value).slice(0, 15);
    table($("cargo-stops"), ["Terminal", "Where", "Takes", "Value there", "Not bought there"], ranked.map((st) => [st.r.terminal_name, place(st.r), `${st.items.length} of ${good.length}`, money(st.value), good.map((l) => l.c.name).filter((n) => !st.items.includes(n)).join(", ") || "—"]));
    table($("cargo-each"), ["Cargo", "Amount", "Best place", "Price / SCU", "Value", "Note"], each);
    const bestTotal = good.reduce((a, l, i) => {
      const top = prices[i].filter((r) => r.price_sell > 0 && (!sys || r.star_system_name === sys)).reduce((m, r) => Math.max(m, r.price_sell), 0);
      return a + top * l.scu;
    }, 0);
    $("cargo-total").textContent = bestTotal ? `up to ${money(bestTotal)}` : "";
    $("cargo-sum").textContent = `Selling each line at its best place is worth up to ${money(bestTotal)}.` + (unknown.length ? ` Skipped (not in the list): ${unknown.join(", ")}.` : "") + " Demand is what players last reported; a terminal may take less.";
  } catch (e) { $("cargo-sum").textContent = e.message; }
}
$("cargo-go").addEventListener("click", sellCargo);
drawCargo();

$("price-go").addEventListener("click", showPrices);
$("commodity").addEventListener("change", showPrices);
$("system").addEventListener("change", () => { if ($("commodity").value) showPrices(); });
$("route-go").addEventListener("click", findRoutes);
$("scu").value = localStorage.getItem("scdash.tradeScu") ?? "";
$("commodity").value = localStorage.getItem("scdash.tradeCommodity") ?? "";

connectTelemetry({});
loadLists().then(() => { if ($("commodity").value) showPrices(); });
