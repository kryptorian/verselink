// The map of space between two /showlocation: where you are by now and where you're heading. The
// app counts (crates/core/src/nav/sky.rs) from the last fix along the way you flew into it; here it
// is only carried on between two of its messages and put into words. All of it is an estimate.
import { span } from "./when.js";

let sky = null, got = 0;
export function noteSky(v) { sky = v ?? null; got = performance.now(); }

const add = (p, w, m) => ({ x: p.x + w.x * m, y: p.y + w.y * m, z: p.z + w.z * m });

/** You in `space` ("Space (Pyro)") now: { pos, way (unit vector or null), speed, radius (metres you
 *  may be off), why (the direction no longer holds), ... } or null. */
export function skyNow(space) {
  if (!sky || sky.space !== space) return null;
  const on = sky.speed * Math.min(2.5, (performance.now() - got) / 1000);
  const m = sky.m + (sky.bent ? 0 : on), after = sky.after_m + (sky.bent ? on : 0);
  return {
    pos: sky.way ? add(sky.pos, sky.way, m) : sky.pos, fix: sky.pos, way: sky.bent ? null : sky.way, m, speed: sky.speed,
    radius: sky.way ? sky.side_m + after : m + after, why: sky.bent, first: !sky.way, rough: sky.rough, g: sky.g,
    came: sky.bent === "jump" ? null : sky.way ?? sky.came ?? null, // the last direction known, also after it no longer holds
    path: sky.path,
  };
}
export const skySpace = () => sky?.space ?? "";

/** What lies ahead, nearest to your line first: { name, off (degrees), miss, s (seconds until then) }. */
export function ahead(now, things) {
  if (!now?.way) return [];
  return things.map(({ name, pos, r = 0 }) => {
    const d = { x: pos.x - now.pos.x, y: pos.y - now.pos.y, z: pos.z - now.pos.z }, l = Math.hypot(d.x, d.y, d.z);
    const along = d.x * now.way.x + d.y * now.way.y + d.z * now.way.z, miss = Math.sqrt(Math.max(0, l * l - along * along));
    const hit = miss < r, way = hit ? along - Math.sqrt(r * r - miss * miss) : along;
    return { name, off: (Math.atan2(miss, along) * 180) / Math.PI, miss: hit ? 0 : miss - r, hit, s: now.speed > 5 ? way / now.speed : null };
  }).filter((t) => t.off < 20).sort((a, b) => a.off - b.off).slice(0, 3);
}

const AGAIN = "Fly straight and type /showlocation twice, about 10 seconds apart.";
const WHY = {
  turn: "You turned since your last /showlocation, so you're somewhere in the circle.",
  stop: "You stopped and set off again, so you're somewhere in the circle.",
  seat: "You left the pilot's seat while flying, so the app can't tell where the ship went.",
  gap: "The game sent nothing for a while, so your position is out of date.",
  jump: "You made a quantum jump since your last /showlocation, so this is where you were before it.",
};
/** One or two sentences for the page. */
export function skyText(now, list, dist) {
  if (!now) return "";
  if (now.why === "jump") return `${WHY.jump} ${AGAIN}`;
  if (now.first) return "Where you're heading: fly straight for about 10 seconds, then type /showlocation again. Two positions show the app your direction.";
  if (now.why) return `${WHY[now.why] ?? ""} ${AGAIN}`;
  const go = now.speed > 5 ? `Moving at ${Math.round(now.speed).toLocaleString()} m/s.` : "Standing still.";
  const near = list.map((t) => `${t.name} ${t.hit || t.miss < 500 ? "straight ahead" : `${dist(t.miss)} beside your line`}${t.s == null ? "" : `, in about ${span(t.s)}`}`);
  return `${go} ${near.length ? `Ahead: ${near.join("; ")}.` : "None of your spots is close to your line."}${now.rough ? " Rough direction: you turned between your last two positions. Type /showlocation once more while flying straight." : ""}${now.g ? "" : " This ship doesn't report G, so the app can't notice when you turn."}`;
}
/** A few words for the small maps. */
export function skyShort(now, list) {
  if (!now) return "";
  if (now.why === "jump") return "quantum jump since: type /showlocation";
  if (now.first) return "fly straight 10 s, then /showlocation again";
  if (now.why) return `${now.why === "turn" ? "you turned" : "direction lost"}: type /showlocation twice`;
  return `${Math.round(now.speed).toLocaleString()} m/s${list[0] ? ` · ${list[0].name}${list[0].s == null ? " ahead" : ` in ${span(list[0].s)}`}` : ""}`;
}
