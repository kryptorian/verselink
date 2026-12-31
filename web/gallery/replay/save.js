// Saves a piece of a replay as a video with the stats burned in. The piece plays once, unheard, into a canvas that is
// recorded with its sound. The stats are drawn from the page itself, so the video looks exactly like the replay.
// Everything happens in this window, on this PC; the result goes into the player's own footage folder.

const KINDS = ["avc1.640028,mp4a.40.2", "avc1.42E028,mp4a.40.2", "avc1.42E01F,mp4a.40.2", "avc1.640028,opus", "avc1.42E01F,opus"].map((c) => `video/mp4;codecs=${c}`).concat("video/mp4", "video/webm;codecs=vp9,opus", "video/webm");

/** Resolves on `ok`, gives up on an error or after 15 s. */
const once = (v, ok) => new Promise((yes, no) => {
  const end = (f, x) => { clearTimeout(t); v.removeEventListener(ok, good); v.removeEventListener("error", bad); f(x); };
  const good = () => end(yes), bad = () => end(no, new Error("This video can't be played here.")), t = setTimeout(() => end(no, new Error("This video took too long to open.")), 15000);
  v.addEventListener(ok, good); v.addEventListener("error", bad);
});

/** Draws one element's own text where the page shows it. */
function words(g, el, box, k, clear) {
  const cs = getComputedStyle(el), r = document.createRange();
  r.selectNodeContents(el);
  const at = r.getBoundingClientRect();
  if (!at.width || !el.textContent) return;
  g.font = `${cs.fontWeight} ${parseFloat(cs.fontSize) * k}px ${cs.fontFamily}`;
  g.textBaseline = "alphabetic"; g.textAlign = "left";
  g.fillStyle = cs.color;
  if (clear) { g.shadowColor = "rgba(0,0,0,.8)"; g.shadowBlur = 3 * k; g.shadowOffsetY = k; }
  // The text's own box starts at its font's top, so this is the line it stands on.
  const m = g.measureText(el.textContent), room = at.height * k - m.fontBoundingBoxAscent - m.fontBoundingBoxDescent;
  g.fillText(el.textContent, (at.left - box.left) * k, (at.top - box.top) * k + m.fontBoundingBoxAscent + room / 2, at.width * k + 1);
  g.shadowColor = "transparent"; g.shadowBlur = g.shadowOffsetY = 0;
}
function plate(g, el, box, k) {
  const cs = getComputedStyle(el), at = el.getBoundingClientRect();
  if (cs.backgroundColor === "rgba(0, 0, 0, 0)" || !at.width) return;
  g.fillStyle = cs.backgroundColor;
  g.beginPath(); g.roundRect((at.left - box.left) * k, (at.top - box.top) * k, at.width * k, at.height * k, Math.min(at.height / 2, parseFloat(cs.borderTopLeftRadius) || 0) * k); g.fill();
}

/** The stats, warnings and event text as they are on the page now. */
export function drawHud(g, hud, W) {
  const place = hud.dataset.place;
  if (place === "off") return;
  const box = hud.getBoundingClientRect(), k = W / box.width, stats = hud.querySelector(".rp-stats");
  if (place === "bottom" || place === "top") {
    const at = stats.getBoundingClientRect(), y = (at.top - box.top) * k, h = at.height * k, l = g.createLinearGradient(0, y, 0, y + h), dark = "rgba(0,0,0,.78)", none = "rgba(0,0,0,0)";
    if (place === "bottom") { l.addColorStop(0, none); l.addColorStop(0.65, dark); l.addColorStop(1, dark); } else { l.addColorStop(0, dark); l.addColorStop(0.35, dark); l.addColorStop(1, none); }
    if ([...stats.children].some((d) => !d.hidden)) { g.fillStyle = l; g.fillRect(0, y, W, h + 1); }
  }
  for (const d of stats.children) {
    if (d.hidden) continue;
    plate(g, d, box, k);
    words(g, d.querySelector("span"), box, k, true); words(g, d.querySelector("em"), box, k, true); words(g, d.querySelector("small"), box, k, true);
    if (d.classList.contains("bare")) continue;
    const at = d.querySelector("i").getBoundingClientRect(), cs = getComputedStyle(d), x = (at.left - box.left) * k, y = (at.top - box.top) * k, w = at.width * k, h = at.height * k;
    g.save(); g.beginPath(); g.roundRect(x, y, w, h, h / 2); g.clip();
    g.fillStyle = "rgba(255,255,255,.25)"; g.fillRect(x, y, w, h);
    g.fillStyle = cs.getPropertyValue("--b").trim() || cs.getPropertyValue("--cyan").trim(); g.fillRect(x, y, w * (parseFloat(cs.getPropertyValue("--p")) || 0), h);
    g.restore();
  }
  for (const l of hud.querySelectorAll(".rp-lights span")) if (!l.hidden) { plate(g, l, box, k); words(g, l, box, k); }
  const cap = hud.querySelector(".rp-cap"), seen = parseFloat(getComputedStyle(cap).opacity);
  if (seen > 0.02) { g.globalAlpha = seen; plate(g, cap, box, k); words(g, cap, box, k); g.globalAlpha = 1; }
}

/** Plays `from`..`to` (seconds in the video) once and saves it. Answers {id, name, folder}. */
export async function record({ stage, hud, url, clip, from, to, height, fps, signal, show, progress }) {
  const type = typeof MediaRecorder !== "undefined" && KINDS.find((k) => MediaRecorder.isTypeSupported(k));
  if (!type) throw new Error("This window can't record video, so only “Without stats” works here.");
  const v = Object.assign(document.createElement("video"), { playsInline: true, preload: "auto" }), out = document.createElement("canvas");
  let sound = null, rec = null, hold = null;
  try {
    let r = once(v, "loadedmetadata"); v.src = url; await r;
    r = once(v, "seeked"); v.currentTime = from; await r;
    // Within 16:9 of the chosen height, never bigger than the video itself, and even numbers for the encoder.
    const s = Math.min(1, height / v.videoHeight, (height * 16) / 9 / v.videoWidth), even = (n) => Math.max(2, Math.round((n * s) / 2) * 2);
    const W = (out.width = even(v.videoWidth)), H = (out.height = even(v.videoHeight));
    out.className = "rp-made"; stage.append(out);
    const g = out.getContext("2d", { alpha: false });
    sound = new AudioContext();
    const to2 = sound.createMediaStreamDestination(), hush = sound.createConstantSource();
    // Silence all along, for videos without sound.
    hush.offset.value = 0; hush.connect(to2); hush.start();
    sound.createMediaElementSource(v).connect(to2);
    await sound.resume();
    const draw = () => { show(v.currentTime); g.drawImage(v, 0, 0, W, H); drawHud(g, hud, W); };
    draw();
    rec = new MediaRecorder(new MediaStream([...out.captureStream(fps).getVideoTracks(), ...to2.stream.getAudioTracks()]), { mimeType: type, videoBitsPerSecond: height > 720 ? (fps > 30 ? 24e6 : 16e6) : 8e6, audioBitsPerSecond: 192e3 });
    const bits = []; let failed = null;
    rec.ondataavailable = (e) => { if (e.data.size) bits.push(e.data); };
    rec.onerror = (e) => { failed = e.error ?? new Error("Recording failed."); };
    // A hidden window draws nothing, so it waits until this one is back.
    hold = () => {
      if (document.hidden) { v.pause(); if (rec.state === "recording") rec.pause(); progress((v.currentTime - from) / (to - from), "Waiting: open this window again to go on."); }
      else { v.play().catch(() => {}); if (rec.state === "paused") rec.resume(); }
    };
    await v.play();
    rec.start(1000);
    document.addEventListener("visibilitychange", hold);
    if (document.hidden) hold();
    await new Promise((yes, no) => {
      let was = -1, moved = performance.now();
      const step = (now) => {
        if (signal.aborted) return no(new Error("Stopped. Nothing was saved."));
        if (failed) return no(failed);
        const at = v.currentTime;
        if (at >= to || v.ended) return yes();
        if (at !== was || document.hidden) { was = at; moved = now; }
        if (now - moved > 8000) return no(new Error("The video stopped playing."));
        try { draw(); } catch (e) { return no(e); }
        progress((at - from) / (to - from));
        requestAnimationFrame(step);
      };
      requestAnimationFrame(step);
    });
    v.pause();
    const end = new Promise((yes) => { rec.onstop = yes; });
    rec.stop(); await end;
    if (failed) throw failed;
    progress(1, "Writing the file…");
    const a = await fetch(`/api/footage/save?clip=${encodeURIComponent(clip)}&ext=${type.includes("mp4") ? "mp4" : "webm"}`, { method: "POST", headers: { "content-type": "application/octet-stream" }, body: new Blob(bits) });
    const j = await a.json().catch(() => ({}));
    if (!a.ok) throw new Error(j.error ?? "It couldn't be saved.");
    return j;
  } finally {
    if (hold) document.removeEventListener("visibilitychange", hold);
    if (rec && rec.state !== "inactive") rec.stop();
    v.pause(); v.removeAttribute("src"); v.load();
    sound?.close(); out.remove();
  }
}
