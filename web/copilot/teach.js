// "Teach it your voice" on the Copilot page: the player reads commands out loud, one at a time, and
// the app remembers how its recogniser writes them down in that voice. While teaching, a recording
// is never treated as a command, so nothing is pressed in the game.

import { ask } from "/dialog.js";
const $ = (id) => document.getElementById(id);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function setupTeach({ api, recordMic, isDesktop, phrases }) {
  let running = 0;
  const post = (path) => api(path, {});
  const say = (t) => { $("teach-msg").textContent = t ?? ""; };

  /** One reading: through the push-to-talk microphone in the desktop app, else the browser's. */
  async function take(phrase) {
    if (!isDesktop()) {
      const audio = await recordMic(2.5);
      const r = await fetch(`/api/listen/hear?teach=${encodeURIComponent(phrase)}`, { method: "POST", headers: { "content-type": "application/octet-stream" }, body: audio.buffer });
      const d = await r.json().catch(() => ({}));
      if (!r.ok) throw new Error(d.error || `Error ${r.status}`);
      return d;
    }
    await post(`/api/listen/teach?phrase=${encodeURIComponent(phrase)}`);
    const got = new Promise((done, fail) => {
      const on = (e) => { if (e.detail.phrase === phrase) { stop(); done(e.detail); } };
      const t = setTimeout(() => { stop(); fail(new Error("The microphone didn't answer. Look at the push-to-talk check above.")); }, 15000);
      const stop = () => { clearTimeout(t); removeEventListener("scdash-taught", on); };
      addEventListener("scdash-taught", on);
    });
    await post("/api/ptt/press");
    return got;
  }

  function drawLearned(all) {
    const list = Object.entries(all ?? {}).filter(([, v]) => v.length);
    $("teach-count").hidden = !list.length;
    $("teach-count").textContent = `${list.length} learned`;
    $("teach-forget").hidden = !list.length;
    $("teach-list").replaceChildren(...list.map(([p, v]) => {
      const li = document.createElement("li"), b = document.createElement("button");
      li.append(`“${v.join("”, “")}” means ${p} `);
      b.type = "button"; b.className = "btn small ghost"; b.textContent = "Forget"; b.setAttribute("aria-label", `Forget ${p}`);
      b.onclick = () => post(`/api/listen/forget?phrase=${encodeURIComponent(p)}`).then((s) => drawLearned(s.learned)).catch((e) => say(e.message));
      li.append(b);
      return li;
    }));
  }
  const refresh = () => api("/api/listen").then((s) => { drawLearned(s.learned); return s; });

  async function start() {
    const me = ++running;
    const on = () => me === running;
    const list = phrases().map((p) => [Math.random(), p]).sort((a, b) => a[0] - b[0]).map((x) => x[1]);
    const count = { knew: 0, learned: 0, refused: 0 };
    $("teach-start").hidden = true; $("teach-now").hidden = false;
    say("");
    try {
      for (const [i, phrase] of list.entries()) {
        for (let tries = 0; tries < 2 && on(); tries++) {
          $("teach-step").textContent = `${i + 1} of ${list.length}`;
          $("teach-phrase").textContent = phrase;
          const d = await take(phrase);
          if (!on()) break;
          if (d.result === "error") throw new Error(d.why);
          if (tries || d.result !== "refused") count[d.result]++;
          say(d.result === "knew" ? `Understood “${phrase}”.` : d.result === "learned" ? `Learned: when you say “${phrase}” I hear “${d.said}”.` : d.why);
          await sleep(d.result === "refused" ? 1800 : 700);
          if (d.result !== "refused") break;
        }
        if (!on()) break;
      }
    } catch (e) { say(e.message); }
    if (on()) stop();
    const n = count.knew + count.learned + count.refused;
    if (n) say(`Read ${n}: ${count.knew} understood already, ${count.learned} learned, ${count.refused} not clear enough.`);
    refresh().catch(() => {});
  }
  function stop() {
    running++;
    $("teach-start").hidden = false; $("teach-now").hidden = true;
    post("/api/listen/teach").catch(() => {});
  }
  $("teach-start").onclick = start;
  $("teach-stop").onclick = stop;
  $("teach-forget").onclick = async () => { if (await ask("Forget everything learned about your voice?", { ok: "Forget", danger: true })) post("/api/listen/forget").then((s) => drawLearned(s.learned)).catch((e) => say(e.message)); };
  refresh().catch(() => {});
}
