// Stats page: aUEC per hour by ship and contract, and the ship logbook. Added up on this PC.
import { ask } from "/dialog.js";
const $ = (id) => document.getElementById(id);
const DAY = 86400000;
const n = (x) => Math.round(x).toLocaleString();
const signed = (x) => `${x > 0 ? "+" : x < 0 ? "−" : ""}${n(Math.abs(x))}`;
const km = (k) => (k >= 1e6 ? `${(k / 1e6).toFixed(1)}M` : k >= 1e4 ? `${n(k / 1000)}k` : n(k));
const time = (s) => { const m = Math.round(s / 60), h = Math.floor(m / 60); return h ? `${h}h ${String(m % 60).padStart(2, "0")}m` : `${m}m`; };
const FOOT = "On foot";
/** Too little time makes a silly number. */
const perHour = (earned, seconds) => (seconds >= 300 ? (earned * 3600) / seconds : null);

let book = { blocks: [], recent: [] };

function since() {
  const p = $("earn-range").value;
  if (p === "last") return book.blocks.at(-1)?.startedMs ?? 0;
  if (p === "today") return new Date().setHours(0, 0, 0, 0);
  return Number(p) ? Date.now() - Number(p) * DAY : 0;
}
/** Adds the sessions up: totals, and one line per ship and contract. */
function sum(blocks) {
  const t = { seconds: 0, earned: 0, spent: 0, ships: new Map(), contracts: new Map() };
  const add = (map, src) => {
    for (const [name, l] of Object.entries(src ?? {})) {
      const o = map.get(name) ?? {};
      for (const [k, v] of Object.entries(l)) o[k] = k === "topSpeed" ? Math.max(o[k] ?? 0, v) : (o[k] ?? 0) + v;
      map.set(name, o);
    }
  };
  for (const b of blocks) { t.seconds += b.seconds; t.earned += b.earned; t.spent += b.spent; add(t.ships, b.ships); add(t.contracts, b.contracts); }
  return t;
}
function tile(label, value, sub) {
  const d = document.createElement("div");
  d.className = "st-tile";
  d.innerHTML = "<span></span><b></b><small></small>";
  [label, value, sub].forEach((x, i) => { d.children[i].textContent = x; });
  return d;
}
function table(el, head, rows, empty) {
  if (!rows.length) { el.innerHTML = `<tbody><tr><td class="sub">${empty}</td></tr></tbody>`; return; }
  el.innerHTML = `<thead><tr>${head.map((h) => `<th scope="col">${h}</th>`).join("")}</tr></thead><tbody></tbody>`;
  for (const r of rows) {
    const tr = document.createElement("tr");
    r.forEach((c, i) => { const td = document.createElement(i ? "td" : "th"); if (!i) td.scope = "row"; td.textContent = c ?? "—"; tr.append(td); });
    el.lastChild.append(tr);
  }
}

function render() {
  const from = since(), t = sum(book.blocks.filter((b) => b.endedMs >= from));
  const rate = perHour(t.earned, t.seconds);
  $("earn-tiles").replaceChildren(
    tile("aUEC per hour", rate == null ? "—" : n(rate), t.seconds ? `over ${time(t.seconds)}` : "nothing played"),
    tile("Earned", n(t.earned), "contracts, sales and the rest"),
    tile("Spent", n(t.spent), "shops, fuel, repairs"),
    tile("Net", signed(t.earned - t.spent), "aUEC"),
  );
  const byRate = (a, b) => (b[1].r ?? -1) - (a[1].r ?? -1) || b[1].earned - a[1].earned;
  const ships = [...t.ships].filter(([, l]) => l.earned || l.credited >= 300).map(([k, l]) => [k, { ...l, r: perHour(l.earned, l.credited) }]).sort(byRate);
  const max = Math.max(1, ...ships.map(([, l]) => l.r ?? 0));
  $("earn-ships").replaceChildren(...ships.slice(0, 8).map(([name, l]) => {
    const row = document.createElement("div");
    row.className = "st-bar";
    row.innerHTML = '<span class="st-bar-l"></span><span class="st-bar-t"><i></i></span><b></b>';
    row.querySelector(".st-bar-l").textContent = row.title = name;
    row.querySelector("i").style.width = `${((l.r ?? 0) / max) * 100}%`;
    row.querySelector("b").textContent = `${l.r == null ? "too short" : `${n(l.r)} / h`} · ${n(l.earned)}`;
    return row;
  }));
  if (!ships.length) $("earn-ships").innerHTML = '<p class="sub">Nothing yet.</p>';
  const cons = [...t.contracts].filter(([, c]) => c.earned || c.seconds >= 60).sort((a, b) => b[1].earned - a[1].earned);
  const other = t.earned - cons.reduce((a, [, c]) => a + c.earned, 0);
  const rows = cons.map(([name, c]) => [name, n(c.earned), String(c.paid), time(c.seconds), c.earned && perHour(c.earned, c.seconds) != null ? n(perHour(c.earned, c.seconds)) : null]);
  if (other > 0) rows.push(["Other income (sales, trade, players)", n(other), null, null, null]);
  table($("earn-contracts"), ["Contract", "Earned", "Times paid", "Tracked", "aUEC / h"], rows, "No contract paid yet.");
  table($("earn-recent"), ["When", "aUEC", "Ship", "Contract"], book.recent.filter((e) => e.atMs >= from).slice(-25).reverse().map((e) => [new Date(e.atMs).toLocaleString([], { dateStyle: "short", timeStyle: "short" }), signed(e.amount), e.ship, e.contract || (e.amount > 0 ? "Other income" : "Spent")]), "Nothing earned or spent yet.");

  // The logbook is always all time.
  const all = [...sum(book.blocks).ships].sort((a, b) => b[1].seconds - a[1].seconds);
  const foot = all.find(([k]) => k === FOOT);
  table($("ship-log"), ["Ship", "Hours", "Jumps", "Quantum km", "Flown km", "Top speed", "Deaths", "Downed", "Earned", "aUEC / h"],
    [...all.filter(([k]) => k !== FOOT), ...(foot ? [foot] : [])].map(([k, l]) => { const r = perHour(l.earned, l.credited); return [k, time(l.seconds), n(l.jumps), km(l.quantumKm), km(l.flightKm), l.topSpeed ? `${n(l.topSpeed)} m/s` : null, n(l.deaths), n(l.downed), n(l.earned), r == null ? null : n(r)]; }),
    "No ships yet. Fly with the app running and each ship gets its own line.");
}

async function load() {
  try { book = await (await fetch("/api/shiplog")).json(); book.blocks ??= []; book.recent ??= []; render(); } catch { /* offline */ }
}
$("earn-range").value = localStorage.getItem("scdash.earnRange") ?? "last";
$("earn-range").addEventListener("change", () => { localStorage.setItem("scdash.earnRange", $("earn-range").value); render(); });
$("log-reset").addEventListener("click", async () => {
  if (!(await ask("Clear the earnings and the ship logbook? This can't be undone.", { ok: "Clear both", danger: true }))) return;
  const r = await fetch("/api/shiplog/reset", { method: "POST", headers: { "content-type": "application/json" }, body: "{}" });
  $("log-msg").textContent = r.ok ? "Cleared." : "Couldn't clear them.";
  load();
});
if (document.documentElement.classList.contains("tablet")) $("log-reset").hidden = true;
await load();
if (location.hash === "#earnings") $("earnings").scrollIntoView();
setInterval(load, 30000);
