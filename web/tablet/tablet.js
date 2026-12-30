// Tablet page: turn tablet access on or off, show the address, QR code and pairing code, and
// manage paired devices. Everything here is only for the PC (tablets can't open it).
import { connectTelemetry } from "../common.js";
import { ask } from "/dialog.js";

const $ = (id) => document.getElementById(id);

async function api(path, body) {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(data.error || `Error ${r.status}`);
  return data;
}

let pick = 0;
let lastQr = "";

function ago(s) {
  if (!s) return "";
  const d = Math.max(0, Date.now() / 1000 - s);
  if (d < 90) return "just now";
  if (d < 3600) return `${Math.round(d / 60)} min ago`;
  if (d < 86400) return `${Math.round(d / 3600)} h ago`;
  return new Date(s * 1000).toLocaleDateString();
}

function render(t) {
  $("enabled").checked = t.enabled;
  const chip = $("state-chip");
  chip.textContent = t.running ? "On" : t.enabled ? "Problem" : "Off";
  chip.className = "chip " + (t.running ? "ok" : t.enabled ? "warn" : "");
  if (t.error) { $("msg").textContent = t.error; $("msg").dataset.ok = false; }
  $("connect-card").hidden = !t.running;
  $("qr-card").hidden = !t.running || !t.urls.length;
  if (document.activeElement !== $("port")) $("port").value = t.port;
  $("code").textContent = t.locked ? "paused" : t.code.replace(/(\d{3})(\d{3})/, "$1 $2");
  const urls = $("urls");
  urls.replaceChildren();
  if (!t.urls.length) urls.innerHTML = '<p class="reply" data-ok="false">This PC has no home-network address. Is it connected to your router?</p>';
  if (pick >= t.urls.length) pick = 0;
  t.urls.forEach((u, i) => {
    const row = document.createElement("label");
    row.className = "check";
    row.innerHTML = '<input type="radio" name="url"> <span class="tablet-url"></span> <span class="sub"></span>';
    row.querySelector("input").checked = i === pick;
    row.querySelector("input").addEventListener("change", () => { pick = i; load(); });
    row.querySelector(".tablet-url").textContent = u.url;
    row.querySelector(".sub").textContent = u.tailscale ? "Tailscale (your own devices on it)" : i === 0 ? "home network" : "";
    urls.appendChild(row);
  });
  const u = t.urls[pick];
  if (u && t.running && !t.locked) {
    if (lastQr !== u.pairUrl) {
      lastQr = u.pairUrl;
      fetch("/api/tablet/qr?i=" + pick).then((r) => r.text()).then((svg) => { $("qr").innerHTML = svg; }).catch(() => {});
    }
    $("qr-url").textContent = "Opens " + u.url + " and pairs with the code.";
  } else { $("qr").replaceChildren(); lastQr = ""; }
  const list = $("devices");
  list.replaceChildren();
  for (const d of t.devices) {
    const li = document.createElement("li");
    li.innerHTML = '<span class="chip"></span><span class="grow"><b></b><br><span class="sub"></span></span><button class="btn small ghost-plain" type="button">Remove</button>';
    li.querySelector(".chip").textContent = d.online ? "● connected" : "○ away";
    li.querySelector(".chip").className = "chip " + (d.online ? "ok" : "");
    li.querySelector("b").textContent = d.name;
    li.querySelector(".sub").textContent = `paired ${ago(d.added)}` + (d.lastSeen ? ` · last seen ${ago(d.lastSeen)}` : "");
    li.querySelector("button").addEventListener("click", () => act("remove", { id: d.id }));
    list.appendChild(li);
  }
  $("no-devices").hidden = t.devices.length > 0;
  $("remove-all").hidden = t.devices.length < 2;
}

async function load() {
  try { render(await api("/api/tablet")); } catch (e) { $("msg").textContent = e.message; }
}

async function act(action, body = {}) {
  try {
    const t = await api("/api/tablet/" + action, body);
    $("msg").textContent = t.message ?? "";
    $("msg").dataset.ok = true;
    render(t);
  } catch (e) { $("msg").textContent = e.message; $("msg").dataset.ok = false; load(); }
}

$("enabled").addEventListener("change", () => act($("enabled").checked ? "on" : "off"));
$("new-code").addEventListener("click", () => act("new-code"));
$("remove-all").addEventListener("click", async () => { if (await ask("Remove all paired devices? Each must be paired again.", { ok: "Remove all", danger: true })) act("remove", { id: "all" }); });
$("port-save").addEventListener("click", () => act("port", { port: Number($("port").value) }));

connectTelemetry({});
load();
// Codes change after each pairing, and devices come and go: keep the page fresh.
setInterval(load, 3000);
