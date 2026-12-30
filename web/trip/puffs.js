// Soft clouds of gas as small pictures, for the galaxy (galaxy.js) and the flight through a jump point (tunnel.js).
const random = (s) => () => (s = (s * 16807) % 2147483647) / 2147483647;
const made = new Map();

/** A soft cloud in this colour ("r, g, b"); a few different ones by `n`. */
export function puff(colour, n = 0) {
  const key = `${colour}/${n}`;
  if (!made.has(key)) {
    const rnd = random(11 + n * 977), img = Object.assign(document.createElement("canvas"), { width: 160, height: 160 }), c = img.getContext("2d");
    for (let i = 0; i < 26; i++) {
      const a = rnd() * Math.PI * 2, d = rnd() * 42, x = 80 + Math.cos(a) * d, y = 80 + Math.sin(a) * d, g = c.createRadialGradient(x, y, 0, x, y, 14 + rnd() * 24);
      g.addColorStop(0, `rgba(${colour}, .17)`); g.addColorStop(1, `rgba(${colour}, 0)`);
      c.fillStyle = g; c.fillRect(0, 0, 160, 160);
    }
    made.set(key, img);
  }
  return made.get(key);
}
/** "#rrggbb" as "r, g, b". */
export const rgbOf = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(", ");
