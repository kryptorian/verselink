// Takes the still picture of the Body scan's pilot: web/suit-still.webp, from web/suit.bin and web/suit3d.js.
//   node tools/make_suit_still.mjs [path to playwright]
// Three parts side by side, so the app can colour it itself (colourStill in bodyscan.js):
//   suit: red = in the theme's colour, green = white shine
//   inside: red = heart (below the belt line: water), green = lungs, blue = stomach
//   cover: red = where the pilot is, green = how much the organs cover
import { createRequire } from "node:module";
import { readFile, writeFile } from "node:fs/promises";
const { chromium } = createRequire(import.meta.url)(process.argv[2] ?? "/opt/node22/lib/node_modules/playwright");
const web = new URL("../web/", import.meta.url), W = 498, H = 890;
const b = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const p = await b.newPage();
await p.route("http://suit.test/**", async (r) => {
  const f = new URL(r.request().url()).pathname.slice(1);
  await r.fulfill(f ? { body: await readFile(new URL(f, web)), contentType: f.endsWith(".js") ? "text/javascript" : "application/octet-stream" } : { body: "<p>", contentType: "text/html" });
});
await p.goto("http://suit.test/");
const url = await p.evaluate(async ([W, H]) => {
  const { Suit3d } = await import("/suit3d.js");
  const big = document.createElement("canvas"), out = document.createElement("canvas"), x = out.getContext("2d");
  big.width = W * 2; big.height = H * 2; out.width = W * 3; out.height = H;
  const s = await Suit3d.on(big, { soft: true }), on = [[1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 0, 0]], v = { yaw: 0.32, colour: [1, 1, 1], organs: on, breath: 0.4 };
  const take = (o) => { s.draw({ ...v, ...o }); const c = document.createElement("canvas"); c.width = W; c.height = H; const y = c.getContext("2d"); y.imageSmoothingQuality = "high"; y.drawImage(big, 0, 0, W, H); return y.getImageData(0, 0, W, H); };
  const suit = take({ only: "suit", split: true }), inside = take({ only: "inside" }), put = (n, f) => { const d = new ImageData(W, H); for (let i = 0; i < d.data.length; i += 4) { f(d.data, i); d.data[i + 3] = 255; } x.putImageData(d, n * W, 0); };
  put(0, (d, i) => { d[i] = suit.data[i]; d[i + 1] = suit.data[i + 1]; });
  put(1, (d, i) => { for (let k = 0; k < 3; k++) d[i + k] = (inside.data[i + k] * inside.data[i + 3]) / 255; });
  put(2, (d, i) => { d[i] = suit.data[i + 3]; d[i + 1] = inside.data[i + 3]; });
  return out.toDataURL("image/webp", 0.93);
}, [W, H]);
const bytes = Buffer.from(url.split(",")[1], "base64");
await writeFile(new URL("suit-still.webp", web), bytes);
console.log(`suit-still.webp: ${Math.round(bytes.length / 1024)} KB`);
await b.close();
