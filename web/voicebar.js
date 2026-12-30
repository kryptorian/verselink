// Voice bar (Dashboard Copilot panel and Copilot page): what push-to-talk is doing right now,
// big numbered tiles when it isn't sure ("did you mean"), and the phrases you can say.
// Nothing here presses a game action by itself: a tile click picks that one option (like saying
// its number), and a phrase click only puts the phrase in the box; you still press Send.

const STATE_TEXT = {
  pressed: "Key pressed…", listening: "Listening… say one phrase", thinking: "Working out what you said…",
  sorting: "Working out what you mean…", taught: "Got it", asking: "Asking the AI", answered: "Answer", heard: "Heard", suggest: "Not sure, pick a number", nothing: "Didn't catch a phrase", error: "Voice problem",
};

export function mountVoiceBar(root, { input } = {}) {
  root.classList.add("vbar");
  root.innerHTML = `
    <div class="vbar-live" data-state="idle"><i class="vbar-dot"></i><span class="vbar-state">Push-to-talk ready</span><b class="vbar-heard"></b></div>
    <div class="vbar-choices" hidden><div class="vbar-ask">Did you mean… <span class="vbar-timer"></span></div><div class="vbar-tiles"></div><div class="sub">Press push-to-talk and say the number (or yes, if there is only one), or click one. Say "cancel" to drop it.</div></div>
    <details class="vbar-phrases"><summary>Phrases you can say</summary><input class="vbar-search" type="search" placeholder="Search phrases…" aria-label="Search phrases"><div class="vbar-list"></div></details>`;
  const live = root.querySelector(".vbar-live");
  const stateEl = root.querySelector(".vbar-state");
  const heardEl = root.querySelector(".vbar-heard");
  const choices = root.querySelector(".vbar-choices");
  const tiles = root.querySelector(".vbar-tiles");
  const timer = root.querySelector(".vbar-timer");
  let pendingUntil = 0;

  // ---- live push-to-talk state
  let fade;
  addEventListener("scdash-ptt", (e) => {
    const p = e.detail ?? {};
    if (!p.state || p.state === "idle") return;
    live.dataset.state = p.state;
    stateEl.textContent = STATE_TEXT[p.state] ?? p.state;
    heardEl.textContent = p.state === "heard" && p.detail ? `“${p.detail}”` : p.state === "asking" && p.detail ? `“${p.detail}”` : ["error", "nothing", "answered"].includes(p.state) ? p.detail ?? "" : "";
    clearTimeout(fade);
    if (["heard", "taught", "nothing", "answered", "error"].includes(p.state)) fade = setTimeout(() => { live.dataset.state = "idle"; stateEl.textContent = "Push-to-talk ready"; }, 12000);
  });

  // ---- "did you mean" tiles
  const showChoices = (opts, untilMs, about) => {
    tiles.replaceChildren();
    pendingUntil = opts?.length ? untilMs : 0;
    choices.hidden = !opts?.length;
    (opts ?? []).forEach((o, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "vbar-tile";
      b.innerHTML = `<span class="vbar-num"></span><span class="vbar-opt"></span>`;
      if (about?.[i]) { const s = document.createElement("small"); s.textContent = about[i]; b.append(s); }
      b.firstChild.textContent = String(i + 1);
      b.querySelector(".vbar-opt").textContent = o;
      b.title = `Sends “${o}” once`;
      b.addEventListener("click", async () => {
        showChoices(null, 0);
        await fetch("/api/voice-log/pick", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ n: i + 1 }) }).catch(() => {});
      });
      tiles.appendChild(b);
    });
  };
  setInterval(() => {
    if (!pendingUntil) return;
    const left = Math.ceil((pendingUntil - Date.now()) / 1000);
    if (left <= 0) showChoices(null, 0);
    else timer.textContent = `(${left} s)`;
  }, 500);
  addEventListener("scdash-voice-log", (e) => {
    const d = e.detail ?? {};
    if (d.result === "suggested") showChoices(d.options, Date.now() + 30000, d.about);
    else showChoices(null, 0);
    if (d.result === "suggested") {
      live.dataset.state = "suggest";
      stateEl.textContent = STATE_TEXT.suggest;
      heardEl.textContent = d.said ? `“${d.said}”` : "";
    } else if (d.result === "picked" || d.result === "heard") {
      live.dataset.state = "heard";
      stateEl.textContent = d.result === "picked" ? "Picked" : "Heard";
      // What was said, what that matched, and what the game or the copilot answered.
      heardEl.textContent = [d.said && `you said “${d.said}”`, d.heard ?? d.pick, d.reply].filter(Boolean).join(" → ");
    }
  });
  fetch("/api/voice-log").then((r) => r.json()).then((r) => { if (r.pending?.length) showChoices(r.pending, Date.now() + 30000); }).catch(() => {});

  // ---- phrase list
  const list = root.querySelector(".vbar-list");
  const search = root.querySelector(".vbar-search");
  let phrases = [];
  const draw = () => {
    const q = search.value.trim().toLowerCase();
    list.replaceChildren();
    for (const [kind, title] of [["action", "Controls (one action each)"], ["question", "Questions (nothing is pressed)"], ["location", "Locations (after /showlocation)"]]) {
      const items = phrases.filter((p) => p.kind === kind && (!q || p.phrase.includes(q) || (p.label ?? "").toLowerCase().includes(q)));
      if (!items.length) continue;
      const h = document.createElement("div");
      h.className = "tag";
      h.textContent = title;
      const box = document.createElement("div");
      box.className = "vbar-chips";
      for (const p of items) {
        const b = document.createElement("button");
        b.type = "button";
        b.className = `vbar-chip ${kind}`;
        b.textContent = p.phrase;
        b.title = (p.label ? `${p.label}. ` : "") + "Click to put it in the box, then press Send.";
        b.addEventListener("click", () => { if (input) { input.value = p.phrase; input.focus(); } });
        box.appendChild(b);
      }
      list.append(h, box);
    }
  };
  search.addEventListener("input", draw);
  fetch("/api/copilot").then((r) => r.json()).then((info) => { phrases = info.phrases ?? []; draw(); }).catch(() => {});
}
