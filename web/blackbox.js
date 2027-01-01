// Black box, on every page: the card offered right after a recording is saved, and the replay
// opened over the page. The replay itself is /gallery/replay/. Display only, nothing in the game.
export const KINDS = {
  dead: { title: "You died", offer: "You died" }, downed: { title: "You went down", offer: "You went down" },
  destroyed: { title: "Ship destroyed", offer: "Your ship was destroyed" }, crash: { title: "Crash", offer: "You crashed" },
  damage: { title: "Heavy hull damage", offer: "Heavy hull damage" }, injury: { title: "Heavy injury", offer: "You were badly hurt" },
  manual: { title: "Saved by you", offer: "Saved" },
};
export const RECORDERS = {
  nvidia: { name: "NVIDIA Instant Replay", keys: "Alt+F10 (Alt+Shift+F10 in some versions)", setup: "Press Alt+Z and switch Instant Replay on before you play." },
  amd: { name: "AMD Instant Replay", keys: "your Instant Replay key (AMD Software › Hotkeys, usually Ctrl+Shift+S)", setup: "Press Alt+R, open Record & Stream, and switch Instant Replay on before you play." },
  gamebar: { name: "Xbox Game Bar", keys: "Win+Alt+G", setup: "In Windows Settings › Gaming › Captures, switch on “Record what happened”." },
};
const quietHere = () => document.documentElement.classList.contains("embedded") || window.top !== window.self || location.pathname.startsWith("/overlay");

let back = null;
export function closeReplay() {
  document.getElementById("bb-modal")?.remove();
  document.documentElement.classList.remove("bb-open");
  back?.focus?.();
  back = null;
}
/** Opens the replay over this page. `id` is a recording, or "example". */
export function openReplay(id) {
  if (!document.getElementById("bb-modal")) back = document.activeElement;
  document.getElementById("bb-modal")?.remove();
  document.getElementById("bb-ask")?.remove();
  const el = document.createElement("div");
  el.id = "bb-modal";
  el.setAttribute("role", "dialog");
  el.setAttribute("aria-modal", "true");
  el.setAttribute("aria-label", "Black box replay");
  const f = document.createElement("iframe");
  f.title = "Black box replay";
  f.allow = "autoplay; fullscreen";
  f.src = `/gallery/replay/?id=${encodeURIComponent(id)}`;
  f.addEventListener("load", () => f.contentWindow?.focus());
  el.append(f);
  document.body.append(el);
  document.documentElement.classList.add("bb-open");
}
window.addEventListener("message", (e) => { if (e.origin === location.origin && e.data === "bb-close") closeReplay(); });
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && document.getElementById("bb-modal")) closeReplay(); });

let timer = 0;
/** A recording was just saved. */
export function onBlackbox(v) {
  window.dispatchEvent(new CustomEvent("scdash-blackbox", { detail: v }));
  if (quietHere() || v.after === "off" || v.kind === "manual") return;
  if (v.after === "open" && v.kind === "dead" && !document.getElementById("bb-modal")) { openReplay(v.id); return; }
  document.getElementById("bb-ask")?.remove();
  clearTimeout(timer);
  const el = document.createElement("div");
  el.id = "bb-ask";
  el.setAttribute("role", "status");
  el.innerHTML = `<div class="na-head"><b></b><button type="button" class="na-x" title="Close" aria-label="Close">✕</button></div><p class="bb-cause"></p><p class="bb-key" hidden></p><div class="bb-foot"><button type="button" class="btn small primary">▶ Watch the last minute</button><span class="sub">Also in the Gallery</span></div>`;
  if (v.unsaved) {
    el.querySelector(".bb-foot").innerHTML = '<button type="button" class="btn small primary">Save it</button><button type="button" class="btn small" data-watch>▶ Watch</button><button type="button" class="btn small" data-drop>Don\'t save</button>';
  }
  el.querySelector("b").textContent = KINDS[v.kind]?.offer ?? "Black box saved";
  el.querySelector(".bb-cause").textContent = v.cause || [v.ship, v.place].filter(Boolean).join(" · ") || (v.unsaved ? "Save the last minute?" : "The last minute is saved.");
  const rec = RECORDERS[v.recorder];
  if (rec) { const k = el.querySelector(".bb-key"); k.hidden = false; k.textContent = `To keep the video too, press ${rec.keys} now.`; }
  const close = () => { clearTimeout(timer); el.remove(); };
  el.querySelector(".na-x").addEventListener("click", close);
  if (v.unsaved) {
    const answer = async (what) => {
      const r = await fetch(`/api/blackbox/${what}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ id: v.id }) }).catch(() => null);
      if (!r?.ok && r?.status !== 404) { el.querySelector(".bb-cause").textContent = "That didn't work. Try it in the Gallery."; return; }
      close(); window.dispatchEvent(new CustomEvent("scdash-blackbox", { detail: v }));
    };
    el.querySelector(".primary").addEventListener("click", () => answer("savethis"));
    el.querySelector("[data-drop]").addEventListener("click", () => answer("delete"));
    el.querySelector("[data-watch]").addEventListener("click", () => openReplay(v.id));
  } else el.querySelector(".primary").addEventListener("click", () => openReplay(v.id));
  document.body.append(el);
  timer = setTimeout(close, 90000);
}
