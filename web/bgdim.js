// Dashboard background brightness. Auto dim measures the picture and darkens a bright one until
// text over it is readable; a dark picture stays as it is. Moving a dim slider turns Auto off.
const AUTO_PEAK = 0.4; // how bright the light parts of the picture may be (0 to 1) with Auto dim
const measured = new Map();

/** How bright the light parts of a picture are, 0 to 1 (95 % of it is darker than this). */
export function measure(url) {
  if (!measured.has(url)) {
    measured.set(url, (async () => {
      const img = new Image();
      img.src = url;
      await img.decode();
      const c = document.createElement("canvas");
      c.width = 64; c.height = 36;
      const g = c.getContext("2d", { willReadFrequently: true });
      g.drawImage(img, 0, 0, 64, 36);
      const px = g.getImageData(0, 0, 64, 36).data, lum = [];
      for (let i = 0; i < px.length; i += 4) lum.push((0.2126 * px[i] + 0.7152 * px[i + 1] + 0.0722 * px[i + 2]) / 255);
      lum.sort((a, b) => a - b);
      return lum[Math.floor(lum.length * 0.95)];
    })());
  }
  return measured.get(url);
}

/** The picture's brightness to use, and how dark a see-through panel over it must be (0 to 1). */
export function backgroundLook(bg, peak) {
  const own = 1 - bg.dim;
  const bright = bg.autoDim ? Math.min(own, Math.max(0.1, AUTO_PEAK / Math.max(0.01, peak))) : own;
  return { bright, veil: Math.min(0.78, Math.max(0.12, (peak * bright - 0.12) * 1.5)) };
}
