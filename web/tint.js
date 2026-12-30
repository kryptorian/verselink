// The original look in another colour, for "Match my ship" (Engineering page) with "My own colour".
// Every blue in the stylesheets is a variable named after itself (--k3fe0ff: 63, 224, 255), so a new
// set of values recolours a whole page or overlay. Warning, good and bad colours stay as they are.
(() => {
  const BLUES = "010509,020408,02050a,02060b,02060c,02070c,02080e,020810,021018,04090d,040a10,040a12,040c14,040e18,050b12,060e18,06121a,06141f,070a10,070d14,07101a,07101b,07111b,081219,0a1018,0a1019,0a121b,0a1a24,0a1a2a,0a2a38,0b1320,0b1724,0b1c26,0b2733,0c1626,0c1a23,0d131d,0d1a22,0d3a48,101f29,121a26,121a27,134152,141c29,14466e,15252e,162133,18202c,1a2332,233044,23b8e0,288cdc,2aa7d6,3a4b63,3fe0ff,4fd1ff,4fe3ff,50b4ff,59677a,5a6b7d,5fe3ff,6ae9ff,6d8290,6d86a0,6fd6ff,78dcff,79cfe8,7d98a5,7fdcff,7fe3ff,96aabe,9fb2c6,9fdcf0,9fe9ff,9ff2ff,a0dcff,a9dcee,aef0ff,b9e4f2,c4cfdc,c8ebff,cfe9f5,d3f1fb,d8f5ff,dff6fd,dff8ff,e6f1ff,e6f6ff,e6fbff,e9fdff,f2f3f5,f2fdff";
  const hsl = (r, g, b) => {
    r /= 255; g /= 255; b /= 255;
    const x = Math.max(r, g, b), n = Math.min(r, g, b), l = (x + n) / 2, d = x - n;
    if (!d) return [0, 0, l];
    const h = x === r ? ((g - b) / d + 6) % 6 : x === g ? (b - r) / d + 2 : (r - g) / d + 4;
    return [h / 6, d / (1 - Math.abs(2 * l - 1)), l];
  };
  const clamp = (v) => Math.min(1, Math.max(0, v));
  const rgb = (h, s, l) => {
    s = clamp(s); l = clamp(l);
    const f = (n) => { const k = (n + h * 12) % 12; return Math.round(255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1)))); };
    return [f(0), f(8), f(4)];
  };
  const parse = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  const BASE_L = hsl(63, 224, 255)[2];
  /** The CSS variables for a colour "#rrggbb". A very dark or pale pick is brought to where text stays readable. */
  const shades = (hex) => {
    const [h, s, l0] = hsl(...parse(hex));
    const l = Math.min(0.72, Math.max(0.56, l0));
    const accent = rgb(h, s, l);
    const out = BLUES.split(",").map((k) => {
      const [, bs, bl] = hsl(...parse(`#${k}`));
      const c = bl < 0.3 ? rgb(h, Math.min(s, 0.55) * Math.min(1, bs * 1.2), bl) : bl > 0.8 || bs < 0.4 ? rgb(h, s * bs * 0.8, bl) : rgb(h, s * (0.5 + bs / 2), l + (bl - BASE_L) * 0.8);
      return `--k${k}:${c.join(", ")}`;
    });
    const a = `rgb(${accent.join(", ")})`;
    out.push(`--cyan:${a}`, `--hull-ok:${a}`, `--accent:${a}`);
    return out.join(";");
  };
  /** Colours the page, or puts the original colours back (no colour). */
  window.scdashTint = (hex) => {
    const ok = /^#[0-9a-f]{6}$/i.test(hex ?? "");
    let el = document.getElementById("ship-tint");
    if (!ok) { el?.remove(); return; }
    const css = `html:root:root{${shades(hex)}}`;
    if (!el) { el = document.createElement("style"); el.id = "ship-tint"; document.head.append(el); }
    if (el.textContent !== css) el.textContent = css;
  };
})();
