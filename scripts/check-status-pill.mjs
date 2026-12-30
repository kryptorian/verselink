// Check: the connection pill must not move anything around it when its text changes
// (Live / Connecting / Reconnecting / Passphrase needed ...). Regressed twice, so it is tested.
// Run with the app (or `scdash --mock`) on 127.0.0.1:8642:
//   node scripts/check-status-pill.mjs   (needs the playwright package)
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
let pw;
try { pw = require("playwright"); } catch { pw = require("/opt/node22/lib/node_modules/playwright"); }
const BASE = process.env.SCDASH_URL || "http://127.0.0.1:8642";
const PAGES = ["/dashboard/", "/trip/", "/engineering/", "/vitals/", "/copilot/", "/recap/", "/trade/", "/mining/", "/stats/", "/overlay/", "/boost/", "/tablet/"];
const WORDS = [["live", "Live"], ["connecting", "Connecting"], ["retrying", "Reconnecting"], ["need_passphrase", "Passphrase needed"], ["offline", "Server offline"], ["mock", "Mock data"]];
const b = await pw.chromium.launch();
let bad = 0;
for (const folded of [false, true]) for (const [w, h] of [[1920, 1080], [1280, 800]]) {
  const ctx = await b.newContext({ viewport: { width: w, height: h }, reducedMotion: "reduce" });
  await ctx.addInitScript((f) => { localStorage.setItem("scdash.headPin", f ? "0" : "1"); }, folded);
  const p = await ctx.newPage();
  for (const path of PAGES) {
    await p.goto(BASE + path);
    await p.waitForTimeout(700);
    const res = await p.evaluate(async (words) => {
      const st = document.getElementById("status");
      if (!st) return null;
      // Everything clickable in the header and the folded strip, by position.
      const spots = () => [...document.querySelectorAll("header.top button, header.top select, header.top a, .head-strip button, .head-strip select, .head-strip a, .head-strip label, header.top label")]
        .filter((e) => e.offsetParent !== null).map((e) => { const r = e.getBoundingClientRect(); return `${Math.round(r.left)},${Math.round(r.top)}`; }).join(" ");
      const seen = new Set();
      for (const [state, word] of words) {
        st.dataset.state = state;
        st.querySelector("span").textContent = word;
        await new Promise((r) => setTimeout(r, 60));
        seen.add(spots());
      }
      return seen.size;
    }, WORDS);
    if (res !== null && res !== 1) { bad++; console.log(`MOVES: ${path} ${w}x${h}${folded ? " (menu folded)" : ""}`); }
  }
  await ctx.close();
}
await b.close();
console.log(bad ? `${bad} page(s) move when the status changes` : "OK: the status pill never moves the buttons");
process.exit(bad ? 1 : 0);
