// "Your music" on the Copilot page: playlists of the player's own files, and when each one plays.
// /music.js plays them, on every page.
import { ask, askText } from "/dialog.js";
import { onMusic, playList, skip, pause, how, setMusic } from "/music.js";

const $ = (id) => document.getElementById(id);
const el = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
// The first that fits wins: the same order as WHEN in crates/core/src/music.rs.
const WHEN = [
  ["streak", "in a low flying streak"], ["fight", "in a fight"], ["quantum", "in quantum travel"], ["low", "when I fly low"], ["work", "when I mine or salvage"],
  ["foot", "when I'm on foot"], ["ground", "in a ground vehicle"], ["ship", "in my ship"], ["always", "always in the game"], ["never", "only when I press Play"],
];

export function setupMusic({ api, linux }) {
  let view = null, playing = null;
  const open = new Set();
  const say = (t) => { $("mu-msg").textContent = t ?? ""; };
  async function send(action, body) {
    try { const v = await api(`/api/music/${action}`, body); say(""); await setMusic(v); draw(v); return v; } catch (e) { say(e.message); draw(view); return null; }
  }
  async function add(id, action) {
    let path;
    if (linux()) {
      path = await askText("Which folder or music file? Type where it is on this PC.", "");
      if (!path) return;
      action = "path";
    }
    say("Looking for music…");
    const v = await send(action, { id, path });
    if (v?.added != null) say(v.added ? `Added ${v.added} ${v.added === 1 ? "track" : "tracks"}.` : "Those are on the playlist already.");
  }

  function card(l) {
    const name = el("input", { value: l.name, maxLength: 40 }), when = el("select"), mix = el("input", { type: "checkbox", checked: l.shuffle });
    when.append(...WHEN.map(([v, t]) => el("option", { value: v, textContent: t, selected: v === l.when })));
    name.onchange = () => send("edit", { id: l.id, name: name.value });
    when.onchange = () => send("edit", { id: l.id, when: when.value });
    mix.onchange = () => send("edit", { id: l.id, shuffle: mix.checked });
    const btn = (t, f, more = "") => el("button", { type: "button", className: `btn small ${more}`, textContent: t, onclick: f });
    const files = el("details", { className: "phrases", open: open.has(l.id) }, el("summary", { textContent: l.files.length === 1 ? "1 track" : `${l.files.length} tracks` }));
    const fill = () => {
      if (!files.open || files.children.length > 1) return;
      files.append(el("ul", { className: "mu-files" }, ...l.files.map((f, i) => el("li", {}, el("span", { textContent: f, title: f }),
        el("button", { type: "button", className: "link", textContent: "Take off", ariaLabel: `Take ${f} off the playlist`, onclick: () => send("drop", { id: l.id, file: i }) })))));
    };
    files.ontoggle = () => { if (files.open) open.add(l.id); else open.delete(l.id); fill(); };
    fill();
    const play = btn("Play", () => { playList(l.id); draw(view); });
    play.disabled = !l.files.length || !how().mine;
    const adds = linux() ? [btn("Add folder or file", () => add(l.id))] : [btn("Add files", () => add(l.id, "files")), btn("Add folder", () => add(l.id, "folder"))];
    return el("div", { className: "voice-box mu-list" },
      el("div", { className: "inline-form" }, el("label", {}, "Playlist", name), el("label", {}, "Plays", when)),
      el("div", { className: "inline-form" }, play, ...adds,
        btn("Remove", async () => { if (await ask(`Remove the playlist ${l.name}? Your music files stay where they are.`, { ok: "Remove", danger: true })) send("remove", { id: l.id }); }, "ghost"),
        el("span", { className: "check" }, el("label", { className: "check" }, mix, " Mixed order"))),
      files);
  }
  function drawNow() {
    const h = how(), list = view?.lists.find((l) => l.id === (playing?.list ?? h.manual));
    $("mu-now").hidden = !list || !h.mine;
    $("mu-name").textContent = h.broken ? "These files won't play here." : playing ? `${h.paused ? "Paused: " : ""}${playing.name} · ${list?.name ?? ""}` : `Paused · ${list?.name ?? ""}`;
    $("mu-pause").textContent = h.paused ? "Play on" : "Pause";
    $("mu-stop").hidden = h.manual == null;
  }
  function draw(v) {
    if (!v) return;
    view = v;
    $("mu-on").checked = v.on;
    if (document.activeElement !== $("mu-vol")) $("mu-vol").value = v.volume;
    // While a name is being typed, the boxes stay.
    if (!$("mu-lists").contains(document.activeElement) || !["INPUT", "SELECT"].includes(document.activeElement.tagName)) $("mu-lists").replaceChildren(...v.lists.map(card));
    if (v.lists.length && !how().mine && !$("mu-msg").textContent) say("The music plays in the VerseLink window, not here.");
    drawNow();
  }
  $("mu-on").onchange = (e) => send("settings", { on: e.target.checked });
  $("mu-vol").onchange = (e) => send("settings", { volume: +e.target.value });
  $("mu-new").onclick = async () => { document.activeElement.blur(); await send("new", {}); $("mu-lists").lastElementChild?.querySelector("input")?.select(); };
  $("mu-pause").onclick = () => { pause(); drawNow(); };
  $("mu-next").onclick = () => skip();
  $("mu-stop").onclick = () => { playList(null); drawNow(); };
  let ready = false;
  onMusic((n) => { playing = n; if (how().mine !== ready) { ready = how().mine; if (ready && $("mu-msg").textContent.startsWith("The music plays")) say(""); draw(view); } else drawNow(); });
  addEventListener("scdash-music", (e) => draw(e.detail));
  fetch("/api/music").then((r) => r.json()).then(async (v) => { await setMusic(v); draw(v); }).catch(() => {});
}
