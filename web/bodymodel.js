// What the game reports about your body and the air around you, as twelve cards: the number, how it stands,
// what to do about it, and its last ten minutes. The pictures are in bodycards.js.
import { TrendEstimator } from "./vitals/trend.js";
import { isDead } from "./ecgtrace.js";
import { span } from "./when.js";

export const KEYS = ["health", "heart", "oxygen", "thirst", "hunger", "temp", "air", "out", "rad", "pressure", "gravity", "tox"];
export const NAMES = { health: "Health", heart: "Heart", oxygen: "Blood O₂", thirst: "Water", hunger: "Food", temp: "Body temp", air: "Air", out: "Outside", rad: "Radiation", pressure: "Pressure", gravity: "Gravity", tox: "Intoxication" };
export const BODY = KEYS.slice(0, 6);
// What the Dashboard always shows; anything else only while it needs you.
export const MAIN = ["health", "heart", "oxygen", "thirst", "hunger"];
// Both are 0 almost always, and the game may never fill them in: unless switched on they show only above 0.
const QUIET = ["rad", "tox"];
const OFF_KEY = "scdash.bodyOff", PAST_KEY = "scdash.bodyPast";

/** The cards switched off in Settings. */
export function cardsOff() {
  try { const v = JSON.parse(localStorage.getItem(OFF_KEY)); if (Array.isArray(v)) return v.filter((k) => KEYS.includes(k)); } catch { /* the usual ones */ }
  return QUIET;
}
export function setCardOff(k, off) {
  const v = cardsOff().filter((x) => x !== k);
  if (off) v.push(k);
  try { localStorage.setItem(OFF_KEY, JSON.stringify(v)); } catch { /* storage blocked */ }
}

const share = (g) => (g && g.max > 0 ? Math.max(0, Math.min(1, g.current / g.max)) : null);
const place = (v, a, b) => Math.max(0, Math.min(1, (v - a) / (b - a)));
const num = (n) => (Number.isFinite(n) ? n : null);
const SOON_S = 20 * 60, EVERY_S = 10, KEEP_S = 600, CALM_S = 5;
const TOX = ["Sober", "Mild", "High", "Overdose"];
const GAUGE = {
  health: { good: "Good", act: ["Heal up", "Heal now"], why: "Use a medpen or find a medic" },
  oxygen: { good: "Good", act: ["Check your air", "Get air now"], why: "Look at your suit and helmet" },
  thirst: { good: "Good", act: ["Drink soon", "Drink now"], why: "Your water is low" },
  hunger: { good: "Good", act: ["Eat soon", "Eat now"], why: "Your food is low" },
};

export class BodyModel {
  /** keep: the last ten minutes stay when you go to another page. */
  constructor({ keep = false } = {}) {
    this.trends = Object.fromEntries(Object.keys(GAUGE).map((k) => [k, new TrendEstimator()]));
    this.past = Object.fromEntries(KEYS.map((k) => [k, []])); // [seconds, 0..1]
    this.until = {}; // a card that needed you stays a moment, so a value on the edge doesn't make it blink
    this.keep = keep;
    if (keep) try {
      const old = JSON.parse(sessionStorage.getItem(PAST_KEY)), now = Date.now() / 1000;
      for (const k of KEYS) for (const [t, y] of old?.[k] ?? []) if (now - t < KEEP_S && t <= now && y >= 0 && y <= 1) { this.past[k].push([t, y]); this.trends[k]?.add(y, t); }
    } catch { /* nothing kept */ }
    this.read(null);
  }

  /**
   * All cards for this frame (null: no game). A card: k, n (name), v and u (number and unit), word (v is a word),
   * p (0..1, how full) or at (0..1 on a scale) with ok (the healthy part of it), cls ("", good, warn, bad, none),
   * s (a few words), act and why (what to do), past.
   */
  read(f, now = Date.now() / 1000) {
    const v = f?.actor?.vitals ?? null, env = f?.actor?.environment ?? null, out = {}, none = { v: "—", u: "", cls: "none", s: "" };
    for (const [k, g] of Object.entries(GAUGE)) {
      const p = share(v?.[k]);
      if (p == null) { out[k] = { ...none, p: 0 }; continue; }
      const e = this.trends[k].add(p, now), left = e.state === "falling" && e.secondsToEmpty < 7200 ? span(Math.max(60, e.secondsToEmpty)) : "";
      const cls = p < 0.25 ? "bad" : p < 0.5 || (left && e.secondsToEmpty < SOON_S) ? "warn" : "";
      out[k] = { v: `${Math.round(p * 100)}`, u: "%", p, cls, s: left ? `~${left} left` : cls === "bad" ? "Very low" : cls ? "Low" : g.good, act: g.act[+(cls === "bad")], why: left ? `Empty in about ${left}` : g.why };
    }
    const dead = isDead(v), bpm = dead ? 0 : Math.round(v?.heart_rate ?? 0);
    if (dead) Object.assign(out.health, { s: "Dead", act: "You are dead", why: "No health left" });
    out.heart = dead ? { v: "0", u: "bpm", at: 0, cls: "bad", s: "No heartbeat", act: "No heartbeat", why: "Flat line" }
      : !bpm ? { ...none, at: null }
        : { v: `${bpm}`, u: "bpm", at: place(bpm, 40, 180), cls: bpm > 140 ? "bad" : bpm > 110 ? "warn" : "", s: bpm > 110 ? "High" : "Normal", act: "Heart rate high", why: "Slow down and rest" };
    out.heart.ok = [0.14, 0.5]; out.heart.bpm = bpm; out.heart.dead = dead;
    const t = v?.body_temperature?.max > 0 ? num(v.body_temperature.current) : null, cold = t < 36;
    out.temp = t == null ? { ...none, at: null } : { v: t.toFixed(1), u: "°C", at: place(t, 32, 42), cls: t < 35 || t > 39.5 ? "bad" : cold || t > 38.3 ? "warn" : "", s: cold ? "Too cold" : t > 38.3 ? "Too hot" : "Normal", act: cold ? "Warm up" : "Cool down", why: cold ? "Get inside or near heat" : "Get inside or into shade" };
    out.temp.ok = [0.4, 0.63];
    const safe = !!env?.breathable_atmosphere;
    out.air = !env ? { ...none, word: true, p: 0 } : { v: safe ? "Safe" : "Helmet on", word: true, u: "", p: 1, past: +safe, cls: safe ? "good" : "warn", s: safe ? "Breathable" : "Can't breathe", act: "Keep your helmet on", why: "You can't breathe here" };
    const o = num(env?.external_temperature), chill = o < -20, hot = o > 50;
    out.out = o == null ? { ...none, at: null } : { v: `${Math.round(o)}`.replace("-", "−"), u: "°C", at: place(o, -120, 120), cls: chill || hot ? "warn" : "", s: chill ? "Cold" : hot ? "Hot" : "Fine", act: chill ? "Cold outside" : "Hot outside", why: t == null ? "Keep your suit on" : `Your body is at ${t.toFixed(1)} °C` };
    out.out.ok = [0.42, 0.71];
    const rad = num(env?.ambient_radiation_rate);
    out.rad = rad == null ? { ...none, p: 0 } : { v: rad >= 100 ? `${Math.round(rad)}` : rad.toFixed(rad > 0 ? 2 : 0), u: "", p: rad > 0 ? Math.max(0.03, place(Math.log10(1 + rad), 0, 3)) : 0, cls: rad > 0 ? "warn" : "", s: rad > 0 ? "Exposed" : "None", act: "Radiation here", why: "Move away from it" };
    const atm = v ? num(v.pressure) : null, g = v ? num(v.gravity) : null;
    out.pressure = atm == null ? { ...none, at: null } : { v: atm.toFixed(2), u: "atm", at: place(atm, 0, 2), cls: "", s: atm < 0.05 ? "Vacuum" : atm < 0.7 ? "Thin" : atm > 1.3 ? "Dense" : "Normal" };
    out.pressure.ok = [0.35, 0.65];
    out.gravity = g == null ? { ...none, at: null } : { v: g.toFixed(2), u: "g", at: place(g, 0, 2), cls: "", s: g < 0.05 ? "Weightless" : g < 0.8 ? "Light" : g > 1.2 ? "Heavy" : "Normal" };
    out.gravity.ok = [0.4, 0.6];
    const x = v ? Math.max(0, Math.min(3, v.intoxication_level ?? 0)) : null;
    out.tox = x == null ? { ...none, word: true, p: 0 } : { v: TOX[x], word: true, u: "", p: x / 3, cls: x > 2 ? "bad" : x ? "warn" : "", s: x ? "Intoxicated" : "Clear", act: x > 2 ? "Overdosed" : "Intoxicated", why: "It wears off with time" };
    for (const k of KEYS) {
      const c = out[k], h = this.past[k], y = c.past ?? c.p ?? c.at;
      c.k = k; c.n = NAMES[k];
      if (c.cls !== "none" && y != null) {
        if (!h.length || now - h.at(-1)[0] >= EVERY_S) h.push([now, y]);
        while (h.length && now - h[0][0] > KEEP_S) h.shift();
      }
      c.y = y ?? 0; c.past = h; c.now = now;
      c.needs = c.cls === "warn" || c.cls === "bad";
      if (c.needs) this.until[k] = now + CALM_S;
    }
    if (this.keep && v && now - (this.kept ?? 0) >= EVERY_S) {
      this.kept = now;
      try { sessionStorage.setItem(PAST_KEY, JSON.stringify(this.past, (k, n) => (typeof n === "number" ? +n.toFixed(4) : n))); } catch { /* this page only */ }
    }
    return (this.cards = out);
  }

  /** Which cards to show, in their fixed order. main: only the most important ones and what needs you. */
  pick({ main = false, off = QUIET } = {}) {
    const now = this.cards.health.now;
    return KEYS.filter((k) => {
      const c = this.cards[k], needs = c.needs || (this.until[k] ?? 0) > now;
      if (off.includes(k)) return QUIET.includes(k) && needs;
      return !main || MAIN.includes(k) || needs;
    });
  }
}

/** A made-up moment on foot, for previews without the game. */
export const SAMPLE = { actor: {
  vitals: { health: { current: 82, max: 100 }, oxygen: { current: 97, max: 100 }, hunger: { current: 61, max: 100 }, thirst: { current: 38, max: 100 }, body_temperature: { current: 37.2, max: 40 }, heart_rate: 88, gravity: 0.4, pressure: 0.12, intoxication_level: 0 },
  environment: { external_temperature: -38, ambient_radiation_rate: 0, breathable_atmosphere: false } } };
