// Where the player is, and their landing request: whose key it is, and who sends it to the game.
// A press or a click sends one request. Arriving somewhere never does.
import { $, v, api, put, say, onRender, keyButton, setKey, pretty } from "./radio.js";

const GAME = "Alt+N";
/** Whether the game lets apps send it. Only the running game knows. */
let offered = null;
const WHAT = { land: "landing", takeoff: "takeoff", undock: "undocking" };
const look = () => fetch("/api/actions").then((r) => r.json()).then((x) => { offered = x.error || !x.actions.length ? null : x.actions.some((a) => a.action_name === "v_atc_request"); draw(); }).catch(() => {});

function draw() {
  if (!v) return;
  const l = v.settings.landing, p = v.place, own = l.key.toLowerCase() === GAME.toLowerCase(), ship = p.ask !== null, inSquad = v.squad.role !== "none";
  $("la-at").textContent = p.at ?? "Not at a station";
  $("la-who").textContent = !p.at ? `${p.speaks} is on your radio.` : p.control ? p.speaks === p.control || !inSquad ? `${p.speaks} is on your radio until you leave.` : `${p.control} answers your landing request. ${v.settings.station.name} stays the voice of your squad, because the others don't get to know where you are.` : `${p.speaks} is on your radio. Tick the box below to hear the station instead.`;
  $("la-auto").checked = l.auto;
  $("la-now").textContent = $("tk-la-now").textContent = `Request ${WHAT[p.ask ?? "land"]}`;
  $("la-other").textContent = p.ask === "land" ? "I want to leave instead" : "I want to land instead";
  $("la-other").hidden = !ship;
  $("la-why").textContent = !ship ? "" : p.ask === "undock" ? "Your ship hasn't moved since you got in, so it looks docked. You want to leave."
    : p.ask === "land" ? "You are flying, so you want to land." : p.stoodMs === null ? "You stand on your gear, so you want to leave." : "You stood on your gear less than 3 minutes ago, so you want to leave.";
  $("la-now").disabled = $("tk-la-now").disabled = $("la-other").disabled = !ship || offered === false;
  $("la-no").textContent = !ship ? "Sit down in your ship first." : offered === false ? "The game doesn't let apps send this request, so this button can't. Use the game's own key." : "";
  keyButton($("la-key"), "landing", l.key, "the landing request");
  $("la-bound").checked = l.bound || own;
  $("la-bound").disabled = own || !l.key;
  $("la-how").textContent = !l.key ? `The game's own key is ${pretty(GAME)}. Set it here too, and the station answers you when you press it.`
    : own ? `${pretty(GAME)} is the game's own key. The game sends the request, and VerseLink only lets the station answer.`
      : l.bound ? "The game sends the request, and VerseLink only lets the station answer." : offered === false ? "The game doesn't let apps send this request. Set the same key in the game, and tick the box."
        : "VerseLink sends the request to the game: one press, one request.";
  $("la-how").classList.toggle("ra-warn", !!l.key && !own && !l.bound && offered === false);
  $("tk-land").hidden = !p.at;
  $("tk-la-at").textContent = p.at ?? "";
  $("tk-la-key").textContent = l.key ? pretty(l.key) : "";
}
export const showLanding = (on) => { if (on) look(); };
const ask = async (e, what = "") => {
  e.target.disabled = true;
  try { const r = await api("landing", { what }), w = WHAT[r.ask]; say("msg", `${w[0].toUpperCase()}${w.slice(1)} requested. The game shows its answer.`, true); } catch (x) { say("msg", x.message); }
  draw();
};
$("la-now").onclick = $("tk-la-now").onclick = (e) => ask(e);
$("la-other").onclick = (e) => ask(e, v.place.ask === "land" ? "leave" : "land");
$("la-key").onclick = () => setKey("landing");
$("la-game").onclick = () => put((s) => { s.landing.key = GAME; });
$("la-auto").onchange = () => put((s) => { s.landing.auto = $("la-auto").checked; });
$("la-bound").onchange = () => put((s) => { s.landing.bound = $("la-bound").checked; });
onRender(draw);
