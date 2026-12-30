// The way to a waypoint on the same planet or moon: climb, cruise, come down; or climb to where
// the quantum drive can engage, quantum to a saved quantum destination near the waypoint, and fly
// the rest. Advice only: the player does all of it in the game.
//
// What each number rests on:
//  * quantum height: the game's own obstruction height per body (nav.rs JUMP_ALT_M), or, where
//    that isn't known, the lowest height one of the player's own trips started from;
//  * thin air: worked out from the air density telemetry showed while the player climbed;
//  * where you are: the last /showlocation, moved on by heading and speed (an estimate).

const MIN_ROUTE = 20_000; // shorter hops aren't worth a climb
const MIN_SAVED = 50_000; // a jump must save at least this much flying
const GLIDE = 4; // start down at 4 km out per km of height
const CLIMB_SHARE = 10; // never climb higher than a tenth of the way still to go
const NEAR_MAX = 0.5; // and leave at most this share of the flying

const half = (m) => Math.ceil(m / 500 - 1e-9) * 500; // up to the next 500 m
const kmh = (m) => (m < 9950 ? `${(m / 1000).toFixed(1)} km` : `${Math.round(m / 1000)} km`);

/**
 * { distance, alt (null when not flying), heights ({jump_m, jump_from, thin_m, airless}), body,
 *   target {id, name, jump}, jumps [{id, name, distance (to the target)}] }
 * -> null (nothing useful to say) or { phase: "plan"|"climb"|"cruise"|"descend"|"jump", cruise_m, via, text, why }
 */
export function routePlan({ distance, alt = null, heights = null, body = "", target, jumps = [] }) {
  if (distance == null || !(distance >= 0)) return null;
  const h = heights || {};
  const flying = alt != null;
  const jumpAt = h.jump_m != null ? half(h.jump_m) : null;

  // Quantum: straight to the waypoint if it's a destination itself, else to the nearest one to it.
  let via = null;
  if (target.jump && distance > MIN_SAVED) via = { id: target.id, name: target.name, distance: 0, itself: true };
  else {
    const near = jumps.filter((j) => j.id !== target.id).sort((a, b) => a.distance - b.distance)[0];
    if (near && distance - near.distance > MIN_SAVED && near.distance < distance * NEAR_MAX) via = near;
  }
  if (via) {
    const go = via.itself ? `quantum straight to ${via.name}` : `quantum to ${via.name}, then fly the last ${kmh(via.distance)}`;
    const why = jumpAt == null
      ? `The height the quantum drive needs on ${body || "this planet"} isn't known yet: climb until the game lets you engage. The app remembers it for next time.`
      : h.jump_from === "seen" ? `Your own quantum trips here started from ${kmh(h.jump_m)} up.`
      : `The quantum drive can engage from ${kmh(h.jump_m)} up on ${body}.`;
    const saves = `Saves about ${kmh(distance - via.distance)} of flying.`;
    if (flying && jumpAt != null && alt >= h.jump_m) return { phase: "jump", cruise_m: jumpAt, via, text: `High enough: ${go}`, why: `Pick it in the game's star map. ${saves}` };
    const to = jumpAt == null ? "Climb until quantum can engage" : `Climb to ${kmh(jumpAt)}`;
    return { phase: flying ? "climb" : "plan", cruise_m: jumpAt, via, text: `${flying ? to : `Take off and ${to[0].toLowerCase()}${to.slice(1)}`}, ${go}`, why: `${why} ${saves}` };
  }

  if (distance < MIN_ROUTE) {
    if (flying && alt > distance / GLIDE && alt > 1000) return { phase: "descend", cruise_m: null, via: null, text: `Start down: ${kmh(distance)} to go`, why: "" };
    return null;
  }
  if (h.airless) return null; // no air: height doesn't slow you down or speed you up
  const measured = h.thin_m != null;
  const base = measured ? h.thin_m : h.jump_m;
  if (base == null) {
    if (flying && alt > distance / GLIDE) return { phase: "descend", cruise_m: null, via: null, text: `Start down: ${kmh(distance)} to go`, why: "" };
    return { phase: flying ? "climb" : "plan", cruise_m: null, via: null, text: "Climb to thinner air to go faster", why: `The best height on ${body || "this planet"} isn't known yet: the app measures the air while you climb.` };
  }
  const cruise = half(Math.min(base, distance / CLIMB_SHARE));
  const why = measured
    ? (cruise >= base ? `The air is thin from about ${kmh(base)} here (measured on your own flights).` : `The way is too short to climb to the thin air at ${kmh(base)}.`)
    : "Thinner air up there. An estimate until you have climbed here once and the app has measured the air.";
  if (!flying) return { phase: "plan", cruise_m: cruise, via: null, text: `Take off and climb to about ${kmh(cruise)} to go faster`, why };
  if (alt > distance / GLIDE) return { phase: "descend", cruise_m: cruise, via: null, text: `Start down: ${kmh(distance)} to go`, why: "" };
  if (alt < cruise * 0.85) return { phase: "climb", cruise_m: cruise, via: null, text: `Climb to about ${kmh(cruise)} to go faster`, why };
  return { phase: "cruise", cruise_m: cruise, via: null, text: "Good height: keep it", why: `Start down about ${kmh(alt * GLIDE)} before the waypoint.` };
}

export const PHASE_COLOR = { climb: "#3fe0ff", cruise: "#ffffff", descend: "#ffc45a", quantum: "#c792ff" };

/** Side view of the route: you, the climb, the cruise (or quantum) and the way down. Not to scale. */
export function profileSvg(p, { distance, alt }) {
  if (!p) return "";
  const W = 400, X0 = 26, X1 = 374, G = 74, T = 26, C = PHASE_COLOR;
  // Where on the strip you are now: on the ground line, on the way up, or already up.
  const up = p.cruise_m && alt != null ? Math.max(0, Math.min(1, alt / p.cruise_m)) : alt ? 0.4 : 0;
  const y0 = p.phase === "descend" ? T : G - (G - T) * up;
  const line = (d, c, dash = "") => `<path d="${d}" stroke="${c}"${dash ? ` stroke-dasharray="${dash}"` : ""}/>`;
  let body = "", label = "";
  if (p.phase === "descend") body = line(`M${X0} ${T} C 150 ${T} 250 ${G - 20} ${X1} ${G}`, C.descend);
  else if (p.via) {
    const xj = p.phase === "jump" ? X0 : 120, xv = p.via.itself ? X1 : 292;
    if (xj > X0) body += line(`M${X0} ${y0.toFixed(1)} C 60 ${T} 80 ${T} ${xj} ${T}`, C.climb);
    body += line(`M${xj} ${T} C ${xj + 60} ${T - 16} ${xv - 40} ${T - 16} ${xv} ${p.via.itself ? G : G - 18}`, C.quantum, "3 5");
    if (!p.via.itself) body += line(`M${xv} ${G - 18} C 320 ${G - 34} 350 ${G - 24} ${X1} ${G}`, C.cruise) + `<path d="M${xv} ${G - 25} l6 7 -6 7 -6 -7z" fill="${C.quantum}" stroke="none"/>`;
    label = `<text x="${((xj + xv) / 2).toFixed(0)}" y="${T + 16}" fill="${C.quantum}">quantum</text>`;
  } else {
    body = line(`M${X0} ${y0.toFixed(1)} C 60 ${T} 80 ${T} 120 ${T}`, C.climb) + line(`M120 ${T} H280`, C.cruise) + line(`M280 ${T} C 320 ${T} 340 ${T + 10} ${X1} ${G}`, C.descend);
    label = `<text x="200" y="${T - 8}">${p.cruise_m ? kmh(p.cruise_m) : "thinner air"}</text>`;
  }
  if (p.via && p.cruise_m && p.phase !== "jump") label += `<text x="120" y="${T - 10}">${kmh(p.cruise_m)}</text>`;
  return `<svg class="route-svg" viewBox="0 0 ${W} 92" role="img" aria-label="Side view of the route, not to scale">
    <line x1="10" y1="${G}" x2="390" y2="${G}" class="route-ground"/>
    <g fill="none" stroke-width="2.5" stroke-linecap="round">${body}</g>
    <circle cx="${X0}" cy="${y0.toFixed(1)}" r="4.5" fill="#fff"/>
    <path d="M${X1} ${G} V${G - 18} l12 4.500 -12 4.500" fill="#5ff0a0" stroke="#5ff0a0" stroke-width="1.5"/>
    ${label}<text x="${X0}" y="89">you</text><text x="${X1 - 8}" y="89">${kmh(distance)}</text>
  </svg>`;
}
