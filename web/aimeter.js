// Live readout of the built-in local AI (Copilot page and the Dashboard's Copilot panel): how fast
// it writes and what its own program uses. Measured by the app, only for the AI engine.

const gb = (mb) => (mb >= 1000 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.round(mb)} MB`);
const PHASE = { off: "Not loaded", loading: "Loading the model…", ready: "Ready", writing: "Writing…" };

/** compact: hidden until the AI is in use. */
export function mountAiMeter(root, { compact = false } = {}) {
  root.classList.add("aim");
  root.classList.toggle("compact", compact);
  root.innerHTML = `
    <div class="aim-head"><i class="aim-dot"></i><b class="aim-phase"></b><span class="aim-what"></span></div>
    <div class="aim-tiles">${[["speed", "Tokens per second"], ["vram", "Video memory"], ["ram", "Memory"], ["gpu", "Graphics card"], ["cpu", "Processor"]]
      .map(([k, t]) => `<div class="aim-tile" data-k="${k}"><span class="tag">${t}</span><b>—</b><div class="bar"><i></i></div><small></small></div>`).join("")}</div>
    <p class="aim-last sub"></p>`;
  const $ = (s) => root.querySelector(s);
  let pc = {}, live = { phase: "off" }, top = 30;
  const tile = (k, text, share, small) => {
    const t = $(`[data-k="${k}"]`);
    t.querySelector("b").textContent = text;
    t.querySelector("i").style.width = `${Math.min(100, Math.max(0, (share || 0) * 100))}%`;
    t.querySelector("small").textContent = small ?? "";
    t.classList.toggle("high", share > 0.9 && k !== "speed");
  };
  const draw = () => {
    const l = live, on = l.phase !== "off", wrote = l.tokens > 0, p = l.peak ?? {};
    root.dataset.phase = l.phase;
    if (compact) root.hidden = !on;
    $(".aim-phase").textContent = PHASE[l.phase] ?? l.phase;
    $(".aim-what").textContent = on ? `${l.model} on ${l.phase === "loading" ? (l.device === "gpu" ? "the graphics card" : "the processor") : l.device === "gpu" ? l.card || "the graphics card" : "the processor"}` : "";
    top = Math.max(top, l.perSecond || 0);
    const peak = (v, f) => (wrote && v != null ? `highest ${f(v)}` : "");
    tile("speed", wrote ? l.perSecond.toFixed(1) : "—", wrote ? l.perSecond / top : 0, wrote ? `${l.tokens} tokens` : "");
    tile("ram", on ? gb(l.ramMb) : "—", pc.ramMb ? l.ramMb / pc.ramMb : 0, pc.ramMb && on ? `of ${gb(pc.ramMb)}` : "");
    tile("cpu", on ? `${l.cpu} %` : "—", l.cpu / 100, on ? peak(p.cpu, (v) => `${v} %`) : "");
    const told = l.vramMb != null;
    tile("vram", !on ? "—" : told ? gb(l.vramMb) : "not shown", told && pc.vramMb ? l.vramMb / pc.vramMb : 0, on && told && pc.vramMb ? `of ${gb(pc.vramMb)}` : "");
    tile("gpu", !on ? "—" : l.gpu != null ? `${l.gpu} %` : "not shown", (l.gpu ?? 0) / 100, on ? peak(p.gpu, (v) => `${v} %`) : "");
    $(".aim-last").textContent = l.totalMs && wrote ? `Last answer: first word after ${(l.firstMs / 1000).toFixed(1)} s, done in ${(l.totalMs / 1000).toFixed(1)} s${l.loadMs ? `. Loading the model took ${(l.loadMs / 1000).toFixed(1)} s` : ""}.` : "";
  };
  addEventListener("scdash-ai", (e) => { live = e.detail; draw(); });
  draw();
  return { set(s) { pc = s.pc ?? {}; live = s.live; draw(); } };
}
