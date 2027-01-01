// The one source for OBS: every overlay of a scene in its place. Each one is the normal overlay page in a frame; this
// page only puts them where the player placed them (scene-edit.js) and follows when something is moved.
const ID = window.scdashScene?.id ?? 1;
const world = document.getElementById("world"), frames = new Map();
let version = window.scdashScene?.version, size = [1920, 1080], shown, gliding = 0;

function fit() {
  // The same picture, also when the source in OBS has another size than the scene.
  const k = Math.min(innerWidth / size[0], innerHeight / size[1]) || 1;
  world.style.transform = Math.abs(k - 1) > 0.001 ? `scale(${k})` : "";
}
function show(v) {
  version ??= v.version;
  if (v.version !== version) { location.reload(); return; }
  const scene = v.scenes?.find((s) => s.id === ID), places = scene?.ships?.find((s) => s.ship === scene.shown) ?? scene, items = (places?.items ?? []).filter((i) => !i.off);
  // Into another ship: the modules glide to their places there.
  if (shown !== undefined && scene && scene.shown !== shown) { world.classList.add("glide"); clearTimeout(gliding); gliding = setTimeout(() => world.classList.remove("glide"), 900); }
  shown = scene?.shown;
  if (scene) size = [scene.width, scene.height];
  Object.assign(world.style, { width: `${size[0]}px`, height: `${size[1]}px` });
  for (const [w, f] of frames) if (!items.some((i) => i.w === w)) { f.remove(); frames.delete(w); }
  for (const it of items) {
    let f = frames.get(it.w);
    if (!f) { f = document.createElement("iframe"); f.title = it.w; frames.set(it.w, f); world.append(f); }
    Object.assign(f.style, { left: `${it.x}px`, top: `${it.y}px`, width: `${it.width}px`, height: `${it.height}px`, opacity: String(1 - (it.clear || 0) / 100) });
    f.dataset.scale = it.scale || 0;
    if (f.dataset.query !== it.query) {
      f.dataset.query = it.query;
      const src = `/overlay/view.html?${it.query}&scene=1&scale=${it.scale || 0}`;
      if (f.getAttribute("src")) f.contentWindow.location.replace(src); else f.src = src;
    } else f.contentWindow?.postMessage({ scdash: "scale", data: it.scale || 0 }, location.origin);
  }
  fit();
}
// A frame that just loaded may have missed a change of size.
addEventListener("message", (e) => {
  if (e.origin !== location.origin || e.data?.scdash !== "ready") return;
  for (const f of frames.values()) if (f.contentWindow === e.source) e.source.postMessage({ scdash: "scale", data: Number(f.dataset.scale) }, location.origin);
});
addEventListener("resize", fit);
// The overlays pass on what the app says (view.js, stream), so this page needs no connection of its own. It also asks now
// and then: with no overlay on the scene nobody passes anything on.
if (window.BroadcastChannel) new BroadcastChannel("scdash-overlays").onmessage = (e) => { if (e.data.kind === "obs") show(JSON.parse(e.data.data)); };
const ask = () => fetch("/api/obs").then((r) => r.json()).then(show).catch(() => { /* app restarting */ });
ask();
setInterval(ask, 3000);
