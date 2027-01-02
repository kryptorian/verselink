// The Squad page: four parts in one page, so that nothing starts anew when the player switches.
import "./org.js";
import { $, v, onRender, es, say } from "./radio.js";
import { setupRoleplay } from "./roleplay.js";
import { setupKills } from "./kills.js";
import { showTalk } from "./talk.js";
import { showCalls } from "./calls.js";
import { showLanding } from "./landing.js";
import { showScenes } from "./scenes.js";
import "./orders.js";

const TABS = ["talk", "calls", "kills", "landing", "me", "scenes", "setup"], shown = { talk: showTalk, calls: showCalls, landing: showLanding, scenes: showScenes };
/** Old addresses, and the parts inside of these. */
const PARTS = { hails: "setup", inapp: "setup", station: "setup", bot: "setup", mic: "setup", picture: "me", effects: "me", engine: "me", roleplay: "me", orders: "scenes" };
function go() {
  const h = location.hash.slice(1), tab = TABS.includes(h) ? h : PARTS[h] ?? "talk";
  for (const t of TABS) $(`tab-${t}`).hidden = t !== tab;
  for (const a of document.querySelectorAll(".sq-tabs a")) { const on = a.hash === `#${tab}`; a.classList.toggle("on", on); if (on) a.setAttribute("aria-current", "page"); else a.removeAttribute("aria-current"); }
  for (const [t, f] of Object.entries(shown)) f(t === tab);
  say("msg");
  if (PARTS[h]) { const e = $(h); if (e?.tagName === "DETAILS") e.open = true; e?.scrollIntoView({ block: "start" }); } else scrollTo(0, 0);
}
addEventListener("hashchange", go);
go();

// ---------------------------------------------------------------- one name and one character for calls and cards
const post = async (path, body) => {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {}), d = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(d.error || `Error ${r.status}`);
  return d;
};
let hub = null, was = null, onCard = null, drawCards = null;
/** Only the cards change. The rest is as the Copilot page saved it last. */
const saveHub = async (patch) => { const next = { ...(await post("/api/copilot")).settings, ...patch }; await post("/api/copilot/settings", next); hub = next; };
const mine = () => ({ callsign: v.settings.callsign, character: v.settings.character, own: v.settings.own });
const same = (a, b) => ["callsign", "character", "own"].every((k) => (a[k] ?? "") === (b[k] ?? ""));
const other = () => { const r = hub.roleplay; return !same(r, mine()) && !!(r.callsign || r.character !== "soldier"); };
async function cards() {
  hub = (await post("/api/copilot")).settings;
  setupKills({ api: post, save: saveKills, settings: () => hub });
  drawCards = setupRoleplay({ api: post, save: async (p) => { await saveHub(p); $("rp-same").disabled = !other(); }, settings: () => hub, onCard: (f) => { onCard = f; } });
  es.addEventListener("roleplay", (e) => onCard?.(JSON.parse(e.data)));
  was = mine();
  $("rp-other").open = other();
  $("rp-same").disabled = !other();
  $("rp-same").onclick = async () => { try { await saveHub({ roleplay: { ...hub.roleplay, ...mine() } }); location.reload(); } catch (e) { $("rp-msg").textContent = e.message; } };
}
/** One alert is changed on its own: the others stay as they were saved last. */
const saveKills = async (patch) => { const now = (await post("/api/copilot")).settings; await saveHub(patch.alerts ? { ...patch, alerts: { ...now.alerts, ...patch.alerts } } : patch); };
let started = false;
onRender(() => {
  if (!started) { started = true; cards().catch((e) => { $("rp-msg").textContent = e.message; }); return; }
  if (!was || same(was, mine())) return;
  // Whoever had the same on both, or nothing on the cards yet, keeps it so.
  const follow = same(was, hub.roleplay) || !hub.roleplay.callsign;
  was = mine();
  if (follow) saveHub({ roleplay: { ...hub.roleplay, ...was } }).then(() => { drawCards(); $("rp-same").disabled = true; }).catch(() => {});
  else $("rp-same").disabled = !other();
});
