// How high you are over the planet on the map, and whether that is high enough for the quantum drive. The game sends the
// height over sea level while you're in a ship near a planet; the height the drive needs is the planet's own
// (nav.rs, JUMP_ALT_M) or the lowest one your own jumps started from. Whether another planet or moon stands in the way
// of a jump, the game doesn't say.
import { liveBody, isSpace } from "../navview.js";

const num = (v) => typeof v === "number" && Number.isFinite(v);
export const m = (v) => (Math.abs(v) < 9950 ? `${(Math.round(v / 10) * 10).toLocaleString("en-US")} m` : `${(v / 1000).toFixed(1)} km`);
export const least = (v) => (v % 1000 ? `${(v / 1000).toFixed(1)} km` : `${v / 1000} km`);
const clock = (s) => (s < 90 ? `${Math.max(1, Math.round(s))} s` : `${Math.round(s / 60)} min`);

/** Your height and what the drive needs, or null when you aren't in a ship over this planet. */
export function jumpNow(state, frame, body) {
  const ship = frame?.vehicle?.state, ins = ship?.flight?.instruments, q = ship?.quantum_travel;
  if (!body || isSpace(body) || !num(ins?.altitude) || Math.abs(ins.altitude) > 2e7 || liveBody(frame).toLowerCase() !== body.toLowerCase()) return null;
  const state1 = String(q?.state ?? "").replace("QUANTUM_TRAVEL_STATE_", "");
  if (state1 === "TRAVELING") return null;
  const h = state.heights?.[body] ?? Object.entries(state.heights ?? {}).find(([n]) => n.toLowerCase() === body.toLowerCase())?.[1], need = num(h?.jump_m) ? h.jump_m : null, alt = ins.altitude, vs = ins.vertical_speed_indicator ?? 0;
  const left = need == null ? null : Math.max(0, need - alt);
  return {
    alt, need, left, vs, seen: h?.jump_from === "seen", ground: num(ins.radar_altitude) && ins.radar_altitude >= 0 && ins.radar_altitude < 2e7 ? ins.radar_altitude : null,
    landed: !!ship.flight?.state?.is_landed, drive: !!q, state: state1, ready: need != null && alt >= need, part: need ? Math.max(0, Math.min(1, alt / need)) : 0,
    eta: left && vs > 5 ? left / vs : null, spool: q?.spool_ratio ?? 0, aimed: q?.calibration_ratio ?? 0, to: q?.destination?.display_name ?? "",
  };
}

/** What to say about it: { tone: "ready" | "climb" | "none", head, sub }. */
export function jumpWords(j) {
  if (!j.drive) return { tone: "none", head: "No quantum drive", sub: "This vehicle can't jump." };
  if (j.need == null) return { tone: "none", head: "Jump height not known here", sub: "Climb until the game lets you jump. The app remembers it." };
  if (!j.ready) return { tone: "climb", head: `${m(Math.max(10, j.left))} higher to jump`, sub: j.landed ? "Take off and climb." : j.eta != null && j.eta < 3600 ? `About ${clock(j.eta)} at this climb.` : j.vs < -5 ? "You're going down." : "Climb." };
  if (j.state === "OFF") return { tone: "ready", head: "High enough to jump", sub: "The quantum drive is off: switch it on." };
  if (j.state === "COOLDOWN") return { tone: "ready", head: "High enough to jump", sub: "The quantum drive is cooling down." };
  if (j.state === "ALIGNING") return { tone: "ready", head: "High enough to jump", sub: `${j.to ? `To ${j.to}: ` : ""}spool ${Math.round(j.spool * 100)} %, calibration ${Math.round(j.aimed * 100)} %` };
  return { tone: "ready", head: "High enough to jump", sub: "Pick where to in the game's star map." };
}

/** The panel on the map: a bar from the ground up past the jump height, with you on it. `update(j | null)`. */
export function makeJumpPanel(el) {
  el.innerHTML = `<div class="jh-bar" aria-hidden="true"><i class="jh-zone"></i><i class="jh-fill"></i><i class="jh-line"></i><b class="jh-me"></b></div>
    <div class="jh-text"><span class="jh-k">Altitude</span><strong data-j="alt"></strong><span class="jh-s" data-j="ground"></span><span class="jh-k" data-j="needk">Quantum from</span><span class="jh-n" data-j="need"></span><b class="jh-head" data-j="head"></b><span class="jh-s" data-j="sub"></span></div>`;
  const put = (k, t) => { const x = el.querySelector(`[data-j="${k}"]`); if (x.textContent !== t) x.textContent = t; };
  const TOP = 0.7; // where the jump height is on the bar
  return {
    update(j) {
      el.hidden = !j;
      if (!j) return;
      const w = jumpWords(j), at = j.need ? (j.alt <= j.need ? Math.max(0, j.alt / j.need) * TOP : TOP + (1 - TOP) * (1 - j.need / j.alt)) : Math.min(0.95, Math.max(0, j.alt) / 20000);
      el.dataset.tone = w.tone; el.style.setProperty("--at", `${(at * 100).toFixed(1)}%`); el.style.setProperty("--need", `${TOP * 100}%`);
      el.classList.toggle("unknown", j.need == null || !j.drive);
      put("alt", m(j.alt)); put("ground", j.ground == null ? "" : j.landed ? "landed" : `${m(j.ground)} above the ground`);
      const known = j.drive && j.need != null; for (const k of ["needk", "need"]) el.querySelector(`[data-j="${k}"]`).hidden = !known;
      if (known) put("need", `${j.seen ? "≈ " : ""}${least(j.need)} up`);
      put("head", w.head); put("sub", w.sub);
    },
  };
}

const LINE = "scdash.compassJump"; // "off": not in the compass on this PC (an overlay has its own setting)
/** One line for the compass: how much higher to climb, and for a while in big when you get there. `choice`: with a tick
 *  box to switch it off. `update(j, told)`: `told` = the line below already says that you're high enough. */
export function makeJumpLine(el, { choice = false, redraw } = {}) {
  el.innerHTML = `<div class="jl"><i aria-hidden="true"></i><b></b><small></small></div>${choice ? `<label><input type="checkbox"> Show the quantum jump height</label>` : ""}`;
  const line = el.firstChild, head = line.querySelector("b"), sub = line.querySelector("small"), box = el.querySelector("input");
  const on = () => { try { return !choice || localStorage.getItem(LINE) !== "off"; } catch { return true; } };
  box?.addEventListener("change", () => { try { localStorage.setItem(LINE, box.checked ? "on" : "off"); } catch { /* storage blocked */ } redraw?.(); });
  let low = false, since = 0;
  return {
    update(j, told = false) {
      const known = !!j?.drive && j.need != null && !j.landed;
      el.hidden = !known;
      if (!known) { low = false; since = 0; return; }
      const now = Date.now();
      if (!j.ready) { low ||= j.alt < j.need * 0.98; since = 0; } else if (low) { low = false; since = now; }
      const fresh = j.ready && now - since < 8000, w = jumpWords(j), yes = on();
      if (box) box.checked = yes;
      line.hidden = !yes || (told && !fresh);
      line.dataset.tone = w.tone; line.classList.toggle("now", fresh);
      line.style.setProperty("--part", `${(j.part * 100).toFixed(1)}%`);
      if (head.textContent !== w.head) head.textContent = w.head;
      const more = j.ready ? w.sub : j.eta != null && j.eta < 3600 ? `about ${clock(j.eta)}` : "";
      if (sub.textContent !== more) sub.textContent = more;
    },
  };
}
