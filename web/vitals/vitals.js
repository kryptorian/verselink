// Vitals page: your own biomonitor, with time-to-empty estimates from recent trends. Local only.
import { span } from "../when.js";
import { connectTelemetry } from "../common.js";
import { isDead, mountEcg } from "../ecgtrace.js";
import { MiniBeat } from "../minibeat.js";
import { TrendEstimator } from "./trend.js";
import { BodyCards, DESIGNS, isDesign } from "../bodycards.js";
import { BodyModel } from "../bodymodel.js";

const $ = (id) => document.getElementById(id);
const GAUGES = [
  { key: "health", name: "Health", path: (v) => v.health },
  { key: "oxygen", name: "Blood oxygen", path: (v) => v.oxygen },
  { key: "hunger", name: "Food", path: (v) => v.hunger },
  { key: "thirst", name: "Water", path: (v) => v.thirst },
  { key: "temp", name: "Body temp", path: (v) => v.body_temperature, temp: true },
];
const R = 62;
const CIRC = 2 * Math.PI * R;
const trends = Object.fromEntries(GAUGES.filter((g) => !g.temp).map((g) => [g.key, new TrendEstimator()]));
let bpm = 0, dead = false;
let mini = null; // Performance Mode: a small line with one moving dot instead of the long trace

// All cards in the picked design; "classic" is the older look with rings and lists.
const page = document.querySelector("main"), pick = $("design");
let cards = null;
function showDesign(v) {
  if (v !== "classic" && !isDesign(v)) v = "first";
  pick.value = v;
  page.classList.toggle("cards", v !== "classic");
  page.classList.toggle("first", v === "first");
  page.classList.toggle("tubes", v === "tubes");
  if (v === "classic") return;
  // The heart rate has its own big line below, so only the capsules, which have one built in, move here.
  const live = v === "tubes" && (document.documentElement.classList.contains("perf") || localStorage.getItem("scdash.motion") !== "off");
  if (cards) cards.set({ design: v, live }); else cards = new BodyCards($("cards"), { design: v, live, flow: true, model: new BodyModel({ keep: true }) });
}
pick.append(...DESIGNS.map(([v, name]) => new Option(name, v)), new Option("Rings and lists (as before)", "classic"));
pick.addEventListener("change", () => { try { localStorage.setItem("scdash.bodyPage", pick.value); } catch { /* this visit only */ } showDesign(pick.value); });

function buildGauges() {
  const box = $("gauges");
  for (const g of GAUGES) {
    const el = document.createElement("section");
    el.className = "card gauge ok";
    el.innerHTML = `
      <svg viewBox="0 0 150 150" aria-hidden="true">
        <circle class="ticks" cx="75" cy="75" r="72"/>
        <circle class="track" cx="75" cy="75" r="${R}"/>
        <circle class="fill" cx="75" cy="75" r="${R}" stroke="currentColor" stroke-dasharray="${CIRC}" stroke-dashoffset="${CIRC}"/>
        <text class="val" x="75" y="80" text-anchor="middle">—</text>
        <text class="unit" x="75" y="100" text-anchor="middle"></text>
      </svg>
      <div class="g-name"></div>
      <div class="g-trend steady"></div>`;
    el.querySelector(".g-name").textContent = g.name;
    box.appendChild(el);
    g.el = el;
  }
}

const fmtMin = (s) => (s >= 86400 ? span(s) : s >= 3600 ? `${Math.floor(s / 3600)}h ${Math.round((s % 3600) / 60)}m` : `${Math.max(1, Math.round(s / 60))} min`);

function renderGauge(g, gauge) {
  const el = g.el;
  const fill = el.querySelector(".fill");
  const val = el.querySelector(".val");
  const unit = el.querySelector(".unit");
  const trend = el.querySelector(".g-trend");
  if (!gauge) { val.textContent = "—"; unit.textContent = ""; trend.textContent = ""; fill.setAttribute("stroke-dashoffset", CIRC); return null; }
  if (g.temp) {
    const c = gauge.current;
    const cls = c < 35 || c > 39.5 ? "bad" : c < 36 || c > 38.3 ? "warn" : "good";
    el.className = `card gauge ${cls}`;
    val.textContent = c.toFixed(1);
    unit.textContent = "°C";
    // Ring shows the temperature within 30–42 °C.
    fill.setAttribute("stroke-dashoffset", CIRC * (1 - Math.min(1, Math.max(0, (c - 30) / 12))));
    trend.className = "g-trend steady";
    trend.textContent = cls === "good" ? "Normal" : c < 36 ? "Too cold" : "Too hot";
    return cls === "good" ? null : { sev: cls === "bad" ? "major" : "minor", text: `Body temperature ${c.toFixed(1)} °C: ${c < 36 ? "warm up or get inside" : "cool down"}` };
  }
  const pct = gauge.max > 0 ? Math.max(0, Math.min(1, gauge.current / gauge.max)) : 0;
  const cls = pct < 0.25 ? "bad" : pct < 0.5 ? "warn" : "ok";
  el.className = `card gauge ${cls}`;
  val.textContent = Math.round(pct * 100);
  unit.textContent = "%";
  fill.setAttribute("stroke-dashoffset", CIRC * (1 - pct));
  const est = trends[g.key].add(pct, performance.now() / 1000);
  if (est.state === "falling") {
    trend.className = "g-trend falling";
    trend.textContent = `−${(est.ratePerMin * 100).toFixed(1)}%/min\nempty in ~${fmtMin(est.secondsToEmpty)}`;
  } else if (est.state === "rising") {
    trend.className = "g-trend rising";
    trend.textContent = "Recovering";
  } else {
    trend.className = "g-trend steady";
    trend.textContent = est.state === "learning" ? "Measuring trend…" : "Steady";
  }
  trend.style.whiteSpace = "pre-line";
  const advice = { health: "heal up or find a medic", oxygen: "check your suit and air supply", hunger: "eat something", thirst: "drink something" }[g.key];
  if (pct < 0.25) return { sev: "major", text: `${g.name} at ${Math.round(pct * 100)}%: ${advice}` };
  if (est.state === "falling" && est.secondsToEmpty < 20 * 60) return { sev: "minor", text: `${g.name} empty in ~${fmtMin(est.secondsToEmpty)}: ${advice} soon` };
  if (pct < 0.5) return { sev: "minor", text: `${g.name} at ${Math.round(pct * 100)}%` };
  return null;
}

function onFrame(f) {
  const v = f.actor?.vitals;
  const st = f.actor?.state;
  $("who").textContent = st?.player_name || "";
  cards?.update(f);
  page.classList.toggle("live", !!v);
  const alerts = [];
  for (const g of GAUGES) {
    const a = renderGauge(g, v ? g.path(v) : null);
    if (a) alerts.push(a);
  }
  dead = isDead(v);
  bpm = dead ? 0 : v?.heart_rate ?? 0;
  mini?.set(bpm, dead);
  $("bpm").textContent = v ? `${Math.round(bpm)} bpm` : "—";
  if (bpm > 140) alerts.push({ sev: "major", text: `Heart rate ${Math.round(bpm)} bpm` });
  const intox = v?.intoxication_level ?? 0;
  if (intox >= 2) alerts.push({ sev: intox >= 3 ? "major" : "minor", text: intox >= 3 ? "Overdosed" : "Intoxicated" });

  const env = f.actor?.environment;
  const items = [
    ["Outside temp", env ? `${env.external_temperature.toFixed(0)} °C` : "—", env && (env.external_temperature < -20 || env.external_temperature > 50) ? "warn" : ""],
    ["Air", env ? (env.breathable_atmosphere ? "Breathable" : "Not breathable") : "—", env ? (env.breathable_atmosphere ? "good" : "bad") : ""],
    ["Radiation", env ? `${env.ambient_radiation_rate.toFixed(2)}` : "—", env?.ambient_radiation_rate > 0 ? "warn" : ""],
    ["Gravity", v ? `${v.gravity.toFixed(2)} g` : "—", ""],
    ["Pressure", v ? `${v.pressure.toFixed(2)} atm` : "—", ""],
    ["Intoxication", v ? ["Sober", "Mild", "Intoxicated", "Overdosed"][intox] ?? intox : "—", intox >= 2 ? "bad" : intox === 1 ? "warn" : ""],
  ];
  if (env && !env.breathable_atmosphere) alerts.push({ sev: "minor", text: "Air not breathable: keep your helmet on" });
  const dl = $("env");
  dl.replaceChildren();
  for (const [k, val, cls] of items) {
    const d = document.createElement("div");
    d.innerHTML = "<dt></dt><dd></dd>";
    d.children[0].textContent = k;
    d.children[1].textContent = val;
    if (cls) d.children[1].className = cls;
    dl.appendChild(d);
  }

  const ul = $("alerts");
  ul.replaceChildren();
  if (!v) { const li = document.createElement("li"); li.textContent = f.game?.state === "GAME_STATE_IN_GAME" ? "No character" : "Not in game"; ul.appendChild(li); return; }
  if (!alerts.length) { const li = document.createElement("li"); li.className = "ok"; li.textContent = "All vitals fine"; ul.appendChild(li); }
  alerts.sort((a, b) => (a.sev === "major" ? -1 : 0) - (b.sev === "major" ? -1 : 0));
  for (const a of alerts) {
    const li = document.createElement("li");
    li.className = a.sev;
    li.innerHTML = "<b></b><span></span>";
    li.children[0].textContent = a.sev === "major" ? "ALERT" : "WATCH";
    li.children[1].textContent = a.text;
    ul.appendChild(li);
  }
}

buildGauges();
{ let v = null; try { v = localStorage.getItem("scdash.bodyPage"); } catch { /* the usual one */ } showDesign(v); }
if (document.documentElement.classList.contains("perf")) {
  const el = document.createElement("span");
  $("ecg").replaceWith(el);
  el.after($("bpm"));
  el.parentElement.classList.add("mini");
  mini = new MiniBeat(el, { framed: true });
} else mountEcg($("ecg"), () => bpm, { dead: () => dead });
connectTelemetry({ onFrame });
