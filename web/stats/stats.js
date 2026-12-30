// Stats page: lifetime totals, records and per-day charts from the sessions saved on this PC.
import { connectTelemetry } from "../common.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);
const DAY = 86400000;

const num = (n) => Math.round(n).toLocaleString();
const km = (k) => (k >= 1e6 ? `${(k / 1e6).toFixed(1)}M km` : k >= 1e4 ? `${num(k / 1000)}k km` : `${num(k)} km`);
const hours = (s) => { const h = Math.floor(s / 3600), m = Math.round((s % 3600) / 60); return h ? `${h}h ${String(m).padStart(2, "0")}m` : `${m}m`; };
const uec = (n) => `${n > 0 ? "+" : ""}${num(n)} aUEC`;
const speed = (ms) => `${num(ms)} m/s`;
const dayKey = (ms) => { const d = new Date(ms); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`; };
const dayLabel = (key, opts = { day: "numeric", month: "short" }) => new Date(key + "T12:00:00").toLocaleDateString(undefined, opts);

const played = (s) => (s.endedMs - s.startedMs) / 1000;
const earned = (s) => (s.uecEnd != null && s.uecStart != null ? s.uecEnd - s.uecStart : 0);

// What a day adds up to, and how to show it. All are sums, so the chart is a plain bar per day.
const METRICS = [
  { id: "time", label: "Play time", get: played, fmt: hours, axis: (v) => `${Math.round(v / 3600)}h` },
  { id: "uec", label: "aUEC earned", get: earned, fmt: uec, axis: (v) => (Math.abs(v) >= 1e6 ? `${(v / 1e6).toFixed(1)}M` : Math.abs(v) >= 1e3 ? `${Math.round(v / 1e3)}k` : num(v)) },
  { id: "flight", label: "Distance flown", get: (s) => s.flightKm, fmt: km, axis: (v) => (v >= 1e3 ? `${Math.round(v / 1e3)}k` : num(v)) },
  { id: "qdist", label: "Quantum distance", get: (s) => s.quantumKm, fmt: km, axis: (v) => (v >= 1e6 ? `${Math.round(v / 1e6)}M` : v >= 1e3 ? `${Math.round(v / 1e3)}k` : num(v)) },
  { id: "jumps", label: "Quantum jumps", get: (s) => s.jumps, fmt: num, axis: num },
  { id: "kills", label: "Contract kills", get: (s) => s.contractKills, fmt: num, axis: num },
  { id: "called", label: "Kills you called", get: (s) => s.calledKills, fmt: num, axis: num },
  { id: "objectives", label: "Objectives done", get: (s) => s.objectivesDone, fmt: num, axis: num },
  { id: "deaths", label: "Deaths", get: (s) => s.deaths, fmt: num, axis: num },
  { id: "hits", label: "Times under fire", get: (s) => s.hitEpisodes, fmt: num, axis: num },
];

let sessions = [];
let days = new Map(); // key -> {key, sessions:[...]}

function byDay() {
  days = new Map();
  for (const s of sessions) {
    const k = dayKey(s.startedMs);
    if (!days.has(k)) days.set(k, { key: k, sessions: [] });
    days.get(k).sessions.push(s);
  }
}
const daySum = (d, m) => d.sessions.reduce((a, s) => a + (m.get(s) || 0), 0);
const total = (get) => sessions.reduce((a, s) => a + (get(s) || 0), 0);

function tile(label, value, sub = "") {
  const t = document.createElement("div");
  t.className = "st-tile";
  t.innerHTML = "<span></span><b></b><small></small>";
  t.querySelector("span").textContent = label;
  t.querySelector("b").textContent = value;
  t.querySelector("small").textContent = sub;
  return t;
}

function renderTotals() {
  const box = $("totals");
  box.replaceChildren();
  if (!sessions.length) {
    box.innerHTML = '<p class="sub">No sessions yet. Play with the app running and your stats build up here.</p>';
    $("since").textContent = "";
    return;
  }
  $("since").textContent = `since ${new Date(sessions[0].startedMs).toLocaleDateString()}`;
  const topSpeed = Math.max(0, ...sessions.map((s) => s.topSpeedMs || 0));
  box.append(
    tile("Play time", hours(total(played)), `${num(sessions.length)} sessions · ${days.size} days`),
    tile("aUEC earned", uec(total(earned)), "net, all sessions"),
    tile("Distance flown", km(total((s) => s.flightKm)), "outside quantum"),
    tile("Quantum", km(total((s) => s.quantumKm)), `${num(total((s) => s.jumps))} jumps`),
    tile("Contract kills", num(total((s) => s.contractKills)), `${num(total((s) => s.calledKills))} called out · ${num(total((s) => s.objectivesDone))} objectives done`),
    tile("Deaths", num(total((s) => s.deaths)), `${num(total((s) => s.downed))} times downed`),
    tile("Under fire", num(total((s) => s.hitEpisodes)), `${num(total((s) => s.missileWarnings))} missile warnings`),
    tile("Top speed", topSpeed ? speed(topSpeed) : "—", "fastest outside quantum"),
  );
}

function renderRecords() {
  const list = $("records");
  list.replaceChildren();
  if (!sessions.length) return;
  const dayList = [...days.values()];
  const best = (arr, f) => arr.reduce((b, x) => (f(x) > f(b) ? x : b), arr[0]);
  const m = (id) => METRICS.find((x) => x.id === id);
  const rows = [];
  const bd = best(dayList, (d) => daySum(d, m("uec")));
  if (daySum(bd, m("uec")) > 0) rows.push(["Best earning day", uec(daySum(bd, m("uec"))), dayLabel(bd.key, { weekday: "short", day: "numeric", month: "short", year: "numeric" })]);
  const ld = best(dayList, (d) => daySum(d, m("time")));
  rows.push(["Longest day", hours(daySum(ld, m("time"))), dayLabel(ld.key, { weekday: "short", day: "numeric", month: "short", year: "numeric" })]);
  const ls = best(sessions, played);
  rows.push(["Longest session", hours(played(ls)), new Date(ls.startedMs).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })]);
  const ts = best(sessions, (s) => s.topSpeedMs || 0);
  if (ts.topSpeedMs) rows.push(["Top speed", speed(ts.topSpeedMs), (ts.ships || []).join(", ") || new Date(ts.startedMs).toLocaleDateString()]);
  const lj = best(sessions, (s) => s.longestJumpKm || 0);
  if (lj.longestJumpKm) rows.push(["Longest quantum jump", km(lj.longestJumpKm), new Date(lj.startedMs).toLocaleDateString()]);
  const jd = best(dayList, (d) => daySum(d, m("jumps")));
  if (daySum(jd, m("jumps"))) rows.push(["Most jumps in a day", num(daySum(jd, m("jumps"))), dayLabel(jd.key)]);
  const kd = best(dayList, (d) => daySum(d, m("kills")));
  if (daySum(kd, m("kills"))) rows.push(["Most contract kills in a day", num(daySum(kd, m("kills"))), dayLabel(kd.key)]);
  const fs = best(sessions, (s) => s.flightKm || 0);
  if (fs.flightKm) rows.push(["Most flown in a session", km(fs.flightKm), new Date(fs.startedMs).toLocaleDateString()]);
  // Days in a row with a session, ending at the most recent one.
  let streak = 0, run = 0, prev = null;
  for (const k of [...days.keys()].sort()) {
    const t = new Date(k + "T12:00:00").getTime();
    run = prev != null && Math.round((t - prev) / DAY) === 1 ? run + 1 : 1;
    streak = Math.max(streak, run);
    prev = t;
  }
  rows.push(["Longest streak", `${streak} day${streak === 1 ? "" : "s"} in a row`, ""]);
  for (const [label, value, when] of rows) {
    const li = document.createElement("li");
    li.innerHTML = "<span></span><b></b><small></small>";
    li.querySelector("span").textContent = label;
    li.querySelector("b").textContent = value;
    li.querySelector("small").textContent = when;
    list.appendChild(li);
  }
}

/** A labelled bar list (no colour coding: the label names each bar). */
function barList(box, rows, fmt) {
  box.replaceChildren();
  const max = Math.max(1, ...rows.map((r) => r[1]));
  for (const [label, v, sub] of rows) {
    const row = document.createElement("div");
    row.className = "st-bar";
    row.innerHTML = '<span class="st-bar-l"></span><span class="st-bar-t"><i></i></span><b></b>';
    row.querySelector(".st-bar-l").textContent = label;
    row.querySelector("i").style.width = `${(v / max) * 100}%`;
    row.querySelector("b").textContent = fmt(v) + (sub ? ` · ${sub}` : "");
    box.appendChild(row);
  }
}

function renderSplit() {
  const seated = total((s) => s.secondsSeated), foot = total((s) => s.secondsOnFoot), qt = total((s) => s.secondsQuantum);
  const all = seated + foot + qt || 1;
  barList($("split"), [["Seated / flying", seated, `${Math.round((seated / all) * 100)}%`], ["On foot", foot, `${Math.round((foot / all) * 100)}%`], ["In quantum", qt, `${Math.round((qt / all) * 100)}%`]], hours);
  const count = new Map();
  for (const s of sessions) for (const sh of s.ships || []) count.set(sh, (count.get(sh) || 0) + 1);
  const top = [...count.entries()].sort((a, b) => b[1] - a[1]).slice(0, 6);
  if (!top.length) { $("ships").innerHTML = '<p class="sub">No ships yet.</p>'; return; }
  barList($("ships"), top.map(([n, c]) => [n, c]), (c) => `${c} session${c === 1 ? "" : "s"}`);
}

// ---------------------------------------------------------------- chart
function niceMax(v) {
  if (v <= 0) return 1;
  const p = 10 ** Math.floor(Math.log10(v));
  return [1, 2, 2.5, 5, 10].map((k) => k * p).find((x) => x >= v) ?? v;
}

function renderChart() {
  const m = METRICS.find((x) => x.id === $("metric").value) ?? METRICS[0];
  const range = Number($("range").value);
  const box = $("chart");
  // Every calendar day in the range, empty days included, so gaps show as gaps.
  const keys = [...days.keys()].sort();
  const end = new Date(); end.setHours(12, 0, 0, 0);
  let start = range ? new Date(end.getTime() - (range - 1) * DAY) : keys.length ? new Date(keys[0] + "T12:00:00") : end;
  const span = Math.round((end - start) / DAY) + 1;
  // Long ranges: one bar per week, so bars stay readable.
  const week = span > 120;
  const buckets = [];
  for (let t = start.getTime(); t <= end.getTime(); t += DAY) {
    const k = dayKey(t);
    const d = days.get(k);
    const v = d ? daySum(d, m) : 0;
    if (week && buckets.length && Math.round((t - buckets[buckets.length - 1].t) / DAY) < 7) { buckets[buckets.length - 1].v += v; buckets[buckets.length - 1].n += d ? d.sessions.length : 0; continue; }
    buckets.push({ k, t, v, n: d ? d.sessions.length : 0 });
  }
  const W = Math.max(320, box.clientWidth || 900), H = 260, L = 56, R = 12, T = 14, B = 30;
  // Round axis steps (1, 2, 2.5, 5 × 10ⁿ), with zero always on a gridline.
  const hi = Math.max(0, ...buckets.map((b) => b.v)), lo = Math.min(0, ...buckets.map((b) => b.v));
  const step = niceMax((hi - lo) / 4 || 1);
  const max = Math.max(step, Math.ceil(hi / step) * step), min = Math.floor(lo / step) * step;
  const y = (v) => T + (H - T - B) * (1 - (v - min) / (max - min || 1));
  const slot = (W - L - R) / buckets.length;
  const bw = Math.max(2, Math.min(28, slot - 2));
  let svg = `<svg viewBox="0 0 ${W} ${H}" width="100%" height="${H}" aria-label="${m.label} per ${week ? "week" : "day"}">`;
  for (let v = min; v <= max + step / 2; v += step) {
    svg += `<line x1="${L}" x2="${W - R}" y1="${y(v)}" y2="${y(v)}" class="st-grid"/><text x="${L - 8}" y="${y(v) + 4}" class="st-ax" text-anchor="end">${m.axis(v)}</text>`;
  }
  const every = Math.ceil(buckets.length / Math.max(2, Math.floor((W - L - R) / 70)));
  buckets.forEach((b, i) => {
    const x = L + i * slot + (slot - bw) / 2;
    const y0 = y(0), y1 = y(b.v);
    const top = Math.min(y0, y1), h = Math.max(b.v ? 2 : 0, Math.abs(y1 - y0));
    const r = Math.min(4, bw / 2, h);
    // Rounded at the data end only, square on the baseline.
    const path = b.v >= 0
      ? `M${x},${y0}V${top + r}Q${x},${top} ${x + r},${top}H${x + bw - r}Q${x + bw},${top} ${x + bw},${top + r}V${y0}Z`
      : `M${x},${y0}V${top + h - r}Q${x},${top + h} ${x + r},${top + h}H${x + bw - r}Q${x + bw},${top + h} ${x + bw},${top + h - r}V${y0}Z`;
    if (b.v) svg += `<path d="${path}" class="st-barmark${b.v < 0 ? " neg" : ""}"/>`;
    svg += `<rect x="${L + i * slot}" y="${T}" width="${slot}" height="${H - T - B}" class="st-hit" data-i="${i}"/>`;
    if (i % every === 0) svg += `<text x="${x + bw / 2}" y="${H - 10}" class="st-ax" text-anchor="middle">${dayLabel(b.k)}</text>`;
  });
  svg += `<line x1="${L}" x2="${W - R}" y1="${y(0)}" y2="${y(0)}" class="st-base"/></svg>`;
  box.innerHTML = svg;
  const tip = $("tip");
  box.querySelectorAll(".st-hit").forEach((el) => {
    const show = () => {
      const b = buckets[Number(el.dataset.i)];
      box.querySelectorAll(".st-hit.on").forEach((h) => h.classList.remove("on"));
      el.classList.add("on");
      tip.hidden = false;
      tip.innerHTML = "<small></small><b></b><span></span>";
      tip.querySelector("small").textContent = week ? `Week of ${dayLabel(b.k, { day: "numeric", month: "short", year: "numeric" })}` : dayLabel(b.k, { weekday: "short", day: "numeric", month: "short", year: "numeric" });
      tip.querySelector("b").textContent = m.fmt(b.v);
      tip.querySelector("span").textContent = b.n ? `${b.n} session${b.n === 1 ? "" : "s"}` : "didn't play";
      // Placed in the card's coordinates (the tooltip's positioned parent), beside the bar's top.
      const r = el.getBoundingClientRect(), pr = (tip.offsetParent ?? box).getBoundingClientRect(), br = box.getBoundingClientRect();
      tip.style.left = `${Math.min(pr.width - 180, Math.max(0, r.left - pr.left + r.width / 2 - 80))}px`;
      tip.style.top = `${Math.max(0, br.top - pr.top + y(Math.max(0, b.v)) - 78)}px`;
    };
    el.addEventListener("pointerenter", show);
    el.addEventListener("click", show);
  });
  box.onpointerleave = () => { tip.hidden = true; box.querySelectorAll(".st-hit.on").forEach((h) => h.classList.remove("on")); };
  const sum = buckets.reduce((a, b) => a + b.v, 0);
  const played_ = buckets.filter((b) => b.n).length;
  $("chart-sum").textContent = `${m.label}: ${m.fmt(sum)} in this range` + (played_ ? ` · ${m.fmt(sum / played_)} per ${week ? "week" : "day"} played` : "");
}

function renderTable() {
  const rows = [...days.values()].sort((a, b) => (a.key < b.key ? 1 : -1));
  const t = $("table");
  const head = "<thead><tr><th>Day</th><th>Sessions</th>" + METRICS.map((m) => `<th>${m.label}</th>`).join("") + "</tr></thead>";
  t.innerHTML = head + "<tbody></tbody>";
  const body = t.querySelector("tbody");
  for (const d of rows) {
    const tr = document.createElement("tr");
    const cells = [dayLabel(d.key, { weekday: "short", day: "numeric", month: "short", year: "numeric" }), String(d.sessions.length), ...METRICS.map((m) => m.fmt(daySum(d, m)))];
    for (const c of cells) { const td = document.createElement("td"); td.textContent = c; tr.appendChild(td); }
    body.appendChild(tr);
  }
}

async function load() {
  try {
    const v = await (await fetch("/api/stats")).json();
    sessions = (v.sessions || []).filter((s) => s.endedMs > s.startedMs);
  } catch { return; }
  byDay();
  renderTotals();
  renderRecords();
  renderSplit();
  renderChart();
  renderTable();
}

for (const m of METRICS) $("metric").add(new Option(m.label, m.id));
$("metric").value = localStorage.getItem("scdash.statsMetric") ?? "time";
$("range").value = localStorage.getItem("scdash.statsRange") ?? "30";
$("metric").addEventListener("change", () => { localStorage.setItem("scdash.statsMetric", $("metric").value); renderChart(); });
$("range").addEventListener("change", () => { localStorage.setItem("scdash.statsRange", $("range").value); renderChart(); });
addEventListener("resize", () => renderChart());
$("reset").addEventListener("click", async () => {
  if (!(await ask("Clear all lifetime stats? Saved session recaps stay. This can't be undone.", { ok: "Clear stats", danger: true }))) return;
  const r = await fetch("/api/stats/reset", { method: "POST", headers: { "content-type": "application/json" }, body: "{}" });
  $("reset-msg").textContent = r.ok ? "Lifetime stats cleared." : "Couldn't clear them.";
  load();
});
if (document.documentElement.classList.contains("tablet")) $("reset").hidden = true;

connectTelemetry({});
load();
// The current session keeps adding up.
setInterval(load, 60000);
