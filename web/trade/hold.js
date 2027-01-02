// The cargo bay with one container for every part of the hold that is in use, in the colour of what is inside.
// bay.webp and box.webp are our own renders, seen from the same side, so containers can stand anywhere.
import { tint } from "./pictures.js";

const AT = [207.9, 448.1], X = [95.28, 47.32], Y = [94.43, -47.75], UP = -116.1, BOX = [540.6, 518.6];
const COLS = 6, ROWS = 3, HIGH = 2, ALL = COLS * ROWS * HIGH;
const load = (src) => new Promise((ok) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => ok(null); i.src = src; });
const parts = Promise.all([load("art/bay.webp"), load("art/box.webp")]);
const made = new Map();
/** The white container, tinted: its dark frame stays dark. */
function box(img, colour) {
  if (!made.has(colour)) {
    const c = Object.assign(document.createElement("canvas"), { width: img.width, height: img.height }), g = c.getContext("2d");
    g.drawImage(img, 0, 0); g.globalCompositeOperation = "multiply"; g.fillStyle = colour; g.fillRect(0, 0, c.width, c.height);
    g.globalCompositeOperation = "destination-in"; g.drawImage(img, 0, 0);
    made.set(colour, c);
  }
  return made.get(colour);
}
/** How many of the containers each item gets: at least one, and no more than fit. */
function shares(items, room) {
  const n = items.map((i) => Math.max(1, Math.round((i.scu / room) * ALL)));
  while (n.reduce((a, b) => a + b, 0) > ALL) { const big = n.indexOf(Math.max(...n)); if (n[big] <= 1) break; n[big]--; }
  return n;
}
export async function drawHold(canvas, items, room) {
  const turn = (canvas.turn = (canvas.turn ?? 0) + 1), [bay, white] = await parts;
  if (canvas.turn !== turn) return;
  const g = canvas.getContext("2d");
  g.clearRect(0, 0, canvas.width, canvas.height);
  if (!bay || !white) return;
  g.drawImage(bay, 0, 0);
  const n = shares(items, Math.max(room || 0, items.reduce((a, i) => a + i.scu, 0), 1)), fill = items.flatMap((i, k) => Array(n[k]).fill(tint(i.name)));
  // From the back wall to the front, each stack full before the next begins.
  fill.slice(0, ALL).forEach((colour, k) => {
    const z = k % HIGH, x = Math.floor(k / HIGH) % COLS, y = ROWS - 1 - Math.floor(k / HIGH / COLS);
    g.drawImage(box(white, colour), AT[0] + x * X[0] + y * Y[0] - BOX[0], AT[1] + x * X[1] + y * Y[1] + z * UP - BOX[1]);
  });
}
