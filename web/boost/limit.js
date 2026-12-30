// What is holding the frame rate back, from the game's own timings (averages over a few seconds).

const FRAME_NEEDS = 0.88; // share of the frame a part must fill to be the one everything waits for

/** d: { fps, frame, cpu, gpu (or null), vram: 0..1 or null, server (fps or null) }, times in ms. */
export function limitOf(d) {
  if (d.vram != null && d.vram >= 0.96) return { kind: "vram", chip: "Video memory", title: "Video memory is full", why: "The card has to swap pictures in and out, which makes FPS drop suddenly. Lower textures first, then resolution or upscaling quality." };
  const gpu = d.gpu ?? 0;
  if (gpu >= d.frame * FRAME_NEEDS && gpu >= d.cpu) return { kind: "gpu", chip: "Graphics card", title: "The graphics card is the limit", why: "Upscaling and clouds help most here." };
  if (d.cpu >= d.frame * FRAME_NEEDS) return { kind: "cpu", chip: "Processor", title: "The processor is the limit", why: "Lower graphics won't help much. Close heavy apps, use the High performance plan, and lower view distances. Big cities and busy places are always slower." };
  if (d.gpu == null) return { kind: "unknown", chip: "", title: "The processor isn't the limit", why: "The game doesn't report the graphics card's time, so it may be the card or an FPS limit." };
  return { kind: "cap", chip: "FPS limit", title: "Nothing in your PC is at its limit", why: "An FPS limit is probably holding it: VSync, a limit in the graphics driver, or the game being in the background. If FPS is fine, leave it." };
}

/** Averages of samples taken once a second. */
export function average(list) {
  const mean = (k) => { const v = list.map((s) => s[k]).filter((x) => x != null); return v.length ? v.reduce((a, b) => a + b, 0) / v.length : null; };
  return { fps: mean("fps"), frame: mean("frame"), cpu: mean("cpu"), gpu: mean("gpu"), vram: mean("vram"), server: mean("server"), low: Math.min(...list.map((s) => s.fps)) };
}

/** One second of the game's debug info, or null. */
export function sampleOf(frame) {
  const g = frame?.game?.debug;
  if (!g?.fps) return null;
  const v = g.vram;
  return { fps: g.fps, frame: g.frame_time_ms || 1000 / g.fps, cpu: Math.max(g.main_thread_ms || 0, g.render_thread_ms || 0), gpu: g.gpu_ms ?? null, vram: v?.budget_mb ? v.used_mb / v.budget_mb : null, server: g.server?.fps ?? null };
}
