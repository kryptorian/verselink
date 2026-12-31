// Squad & org status page: the player types a status and shares it with a squad session and/or Discord.
// No telemetry is read on this page: only what the player types or picks is ever shared.
const $ = (id) => document.getElementById(id);
const PREFS = "scdash.org.v1";
const HISTORY = "scdash.org.history.v1";
const COLORS = { "Available / LFG": "#5be49b", AFK: "#7f8ea3", Offline: "#4b5869" };

let activity = "";
const prefs = JSON.parse(localStorage.getItem(PREFS) ?? "{}");
let history = JSON.parse(localStorage.getItem(HISTORY) ?? "[]");

async function api(path, body) {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw Object.assign(new Error(data.error || `Error ${r.status}`), { status: r.status });
  return data;
}

function preview() {
  const name = myName();
  $("pv-user").textContent = $("org").value.trim() || "Org status";
  $("pv-title").textContent = `${name} · ${activity || "…"}`;
  $("pv-note").textContent = $("note").value.trim();
  $("pv-embed").style.borderLeftColor = COLORS[activity] ?? "#4fd1ff";
  const f = $("pv-fields");
  f.replaceChildren();
  const add = (k, v) => { const d = document.createElement("div"); d.innerHTML = "<b></b><span></span>"; d.children[0].textContent = k; d.children[1].textContent = v; f.appendChild(d); };
  if (activity) add("Activity", activity);
  if ($("condition").value) add("Condition", $("condition").value);
  if ($("looking").value) add("Looking for", $("looking").value);
  if ($("meet").value.trim()) add("Meet at", $("meet").value.trim());
}

function renderHistory() {
  const ol = $("history");
  ol.replaceChildren();
  if (!history.length) { const li = document.createElement("li"); li.className = "empty"; li.textContent = "Nothing posted yet."; ol.appendChild(li); return; }
  for (const h of history.slice(0, 10)) {
    const li = document.createElement("li");
    li.innerHTML = "<span></span><span></span>";
    li.children[0].textContent = h.activity + (h.note ? ` · ${h.note}` : "");
    li.children[1].textContent = new Date(h.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    ol.appendChild(li);
  }
}

let hookConfigured = false;
let squad = { role: "none" };

function setHookState(configured) {
  hookConfigured = configured;
  $("hook-chip").textContent = configured ? "webhook set" : "no webhook";
  $("hook-chip").className = `chip ${configured ? "safe" : "warn"}`;
  if (!configured) $("to-discord").checked = false;
  $("to-discord").disabled = !configured;
}

const ago = (t) => { const s = Math.round((Date.now() - t) / 1000); return s < 60 ? "now" : s < 3600 ? `${Math.floor(s / 60)}m ago` : `${Math.floor(s / 3600)}h ago`; };

const NETS = "scdash.squad.nets.v1";
const NET_NAMES = { tailscale: ["Tailscale", "encrypted, also over the internet"], home: ["Home network", "not encrypted, only people on your own network"], internet: ["Open internet", "not offered, because anyone could try to connect"] };
let netsShown = null;
const VIA = "scdash.squad.relay.v1";

/** Copies text, and says so on the button for a moment. */
async function copy(text, button) {
  try { await navigator.clipboard.writeText(text); }
  catch {
    const t = Object.assign(document.createElement("textarea"), { value: text });
    (button.closest("dialog") ?? document.body).append(t);
    t.select();
    document.execCommand("copy");
    t.remove();
  }
  button.dataset.says ??= button.textContent;
  button.textContent = "Copied";
  clearTimeout(button.back);
  button.back = setTimeout(() => { button.textContent = button.dataset.says; }, 1500);
}

function renderInvite(v) {
  $("invite").hidden = !v.invite;
  if (!v.invite) return;
  $("invite-copy").onclick = () => copy(v.invite, $("invite-copy"));
  $("invite-state").textContent = v.line.connected ? "The relay is connected." : v.line.error;
}

/** The networks to host on. Only Tailscale is ticked until the player picks others. */
function renderNets(nets = [], relay = "") {
  const key = JSON.stringify([nets, relay]);
  if (key === netsShown) return;
  netsShown = key;
  $("via-relay").disabled = !relay;
  $("via-relay").checked = !!relay && localStorage.getItem(VIA) !== "no";
  $("via-relay-note").textContent = relay ? "encrypted, nobody connects to your PC" : "set it up below first";
  $("relay-state").textContent = relay ? `(${new URL(relay).host})` : "(not set up)";
  if (document.activeElement !== $("relay-url")) $("relay-url").value = relay;
  const saved = JSON.parse(localStorage.getItem(NETS) ?? "null");
  $("nets").replaceChildren(...nets.map((n) => {
    const l = document.createElement("label");
    l.className = "check";
    const c = Object.assign(document.createElement("input"), { type: "checkbox", value: n.ip, disabled: n.kind === "internet" });
    c.checked = !c.disabled && (saved ? saved.includes(n.ip) : n.kind === "tailscale" && !relay);
    const [name, about] = NET_NAMES[n.kind];
    const small = Object.assign(document.createElement("small"), { textContent: `${n.ip}, ${about}` });
    l.append(c, ` ${name} `, small);
    return l;
  }));
  if (!relay && !nets.some((n) => n.kind === "tailscale")) {
    const p = document.createElement("p");
    p.className = "sub";
    p.textContent = "To play with friends over the internet, start Tailscale on this PC first.";
    $("nets").append(p);
  }
}

function renderDoor(d) {
  $("host-door").hidden = !d;
  renderKnocks(d?.waiting ?? []);
  if (!d) return;
  $("door-ask").checked = d.ask;
  $("door-lock").checked = d.locked;
  $("door-note").textContent = d.guessers ? `Blocked for 10 minutes after wrong codes: ${d.guessers} address${d.guessers > 1 ? "es" : ""}.` : "";
}

/** Who wants to join, above every tab of the Squad page. */
function renderKnocks(waiting) {
  const key = waiting.map((w) => w.id).join();
  if ($("knocks").dataset.key === key) return;
  $("knocks").dataset.key = key;
  $("knocks").replaceChildren(...waiting.map((w) => {
    const li = document.createElement("li");
    li.innerHTML = `<div class="m-name"></div><div class="m-side"></div><div class="m-act"></div>`;
    li.querySelector(".m-name").textContent = w.handle;
    li.querySelector(".m-act").textContent = `wants to join, from ${w.from}`;
    for (const [text, yes] of [["Let in", true], ["No", false]]) {
      const b = Object.assign(document.createElement("button"), { type: "button", className: `btn small${yes ? " primary" : ""}`, textContent: text });
      b.onclick = () => squadCall("admit", { id: w.id, yes }).catch(() => {});
      li.querySelector(".m-side").append(b);
    }
    return li;
  }));
}

/** The name others see: what the player typed, or else their callsign, or else a made-up one. Joining never waits for it. */
let callsign = "";
const myName = () => $("name").value.trim() || callsign || (prefs.guest ??= `Pilot ${100 + Math.floor(Math.random() * 900)}`);
const keep = () => localStorage.setItem(PREFS, JSON.stringify({ name: prefs.name, guest: prefs.guest, org: $("org").value }));
function setName(name) {
  for (const id of ["sq-me", "name"]) { if ($(id).value !== name) $(id).value = name; $(id).placeholder = name.trim() ? "" : myName(); }
  prefs.name = name.trim();
  keep();
  preview();
}
async function readCallsign() { try { callsign = (await api("/api/radio")).settings.callsign.trim(); setName(prefs.name ?? ""); } catch { /* server restarting */ } }
/** The name for a session. Without a callsign it becomes that too, so that the squad and the radio call the player the same. */
async function sessionName() {
  await readCallsign();
  const name = myName();
  if (!callsign) await api("/api/radio").then(({ settings }) => api("/api/radio/save", { settings: { ...settings, callsign: name } })).then(readCallsign).catch(() => {});
  return name;
}

let joining = false;
/** Asks again until the host has said yes or no. */
async function join(body) {
  joining = true;
  $("join-go").disabled = true;
  try {
    for (let i = 0; joining && i < 300; i++) {
      try { return renderSquad(await api("/api/squad/join", body)); }
      catch (err) {
        $("join-msg").textContent = err.status === 425 ? "Waiting for the host to let you in…" : err.message;
        if (err.status !== 425) return;
      }
      $("join-stop").hidden = false;
      await new Promise((r) => setTimeout(r, 2000));
    }
    $("join-msg").textContent = joining ? "The host didn't answer. Try again later." : "";
  } finally {
    joining = false;
    $("join-go").disabled = false;
    $("join-stop").hidden = true;
  }
}

function renderSquad(v) {
  const wasOn = squad.role !== "none";
  squad = v;
  const on = v.role !== "none";
  if (on && !wasOn) $("to-squad").checked = true;
  $("squad-none").hidden = on;
  $("squad-on").hidden = !on;
  if (!on) renderNets(v.networks, v.relay);
  renderInvite(v);
  renderDoor(v.role === "host" ? v.door : null);
  if (on && !joining) $("join-msg").textContent = "";
  $("squad-role").textContent = v.role === "host" ? "Hosting" : v.role === "member" ? "Joined" : "Not connected";
  $("squad-role").className = `chip ${on ? "safe" : ""}`;
  $("squad-chip").textContent = on ? "" : "not in a session";
  $("to-squad").disabled = !on;
  if (!on) $("to-squad").checked = false;
  if (!on) return;
  $("squad-title").textContent = v.name ?? "";
  $("host-info").hidden = v.role !== "host" || !v.port;
  if (v.role === "host") {
    $("squad-code").textContent = v.code;
    const ul = $("squad-addrs");
    ul.replaceChildren();
    for (const a of v.addresses ?? []) {
      const li = document.createElement("li");
      li.textContent = a.address + (a.tailscale ? "  (Tailscale)" : "");
      if (a.tailscale) li.className = "ts";
      ul.appendChild(li);
    }
    if (!v.addresses?.length) { const li = document.createElement("li"); li.textContent = `port ${v.port}`; ul.appendChild(li); }
  }
  $("member-info").textContent = v.role === "member" ? `Connected to ${v.relayed ? "the host through the relay" : v.host}${v.error ? ` · ${v.error}` : ""}` : "";
  $("squad-leave").textContent = v.role === "host" ? "Stop hosting" : "Leave";
  const ul = $("members");
  ul.replaceChildren();
  for (const m of v.members ?? []) {
    const li = document.createElement("li");
    if (m.away) li.className = "away";
    li.innerHTML = `<div class="m-name"></div><div class="m-side"><span></span></div><div class="m-act"></div><div class="m-note"></div>`;
    li.querySelector(".m-name").textContent = m.handle;
    const tag = document.createElement("small");
    tag.textContent = [m.isHost && "host", m.id === v.selfId && "you", m.away && "away"].filter(Boolean).join(" · ");
    li.querySelector(".m-name").appendChild(tag);
    li.querySelector(".m-act").textContent = [m.activity, m.condition, m.lookingFor && `looking for ${m.lookingFor.toLowerCase()}`].filter(Boolean).join(" · ");
    li.querySelector(".m-note").textContent = [m.meetAt && `Meet at: ${m.meetAt}`, m.note].filter(Boolean).join("  ·  ");
    if (m.condition && m.condition !== "OK") li.classList.add("needs-help");
    li.querySelector(".m-side span").textContent = ago(m.updatedAt);
    if (v.role === "host" && !m.isHost) {
      const k = document.createElement("button");
      k.className = "kick";
      k.textContent = "Remove";
      k.onclick = () => squadCall("kick", { id: m.id });
      li.querySelector(".m-side").appendChild(k);
    }
    ul.appendChild(li);
  }
}

async function squadCall(action, body = {}) {
  const msg = $(squad.role === "none" ? "host-msg" : "squad-msg");
  $("host-msg").textContent = $("squad-msg").textContent = "";
  try { renderSquad(await api(`/api/squad/${action}`, body)); }
  catch (err) { msg.textContent = err.message; throw err; }
}

async function main() {
  const cfg = await api("/api/org");
  setHookState(cfg.configured);
  renderSquad(await api("/api/squad"));
  setInterval(async () => { try { renderSquad(await api("/api/squad")); } catch { /* server restarting */ } }, 3000);
  $("host-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const listen = [...$("nets").querySelectorAll("input:checked")].map((c) => c.value);
    localStorage.setItem(NETS, JSON.stringify(listen));
    if (!$("via-relay").disabled) localStorage.setItem(VIA, $("via-relay").checked ? "yes" : "no");
    squadCall("host", { name: $("squad-name").value, handle: await sessionName(), listen, relay: $("via-relay").checked }).catch(() => {});
  });
  $("join-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    $("join-msg").textContent = "Joining…";
    join({ address: $("join-address").value, code: $("join-code").value, handle: await sessionName() });
  });
  $("join-address").addEventListener("input", (e) => { $("join-code-row").hidden = e.target.value.includes("#vl1."); });
  const setRelay = async (body, done, at = "relay") => {
    const msg = $(`${at}-msg`);
    msg.textContent = body.url ? "Testing…" : "";
    try { renderSquad(await api("/api/squad/relay", body)); msg.textContent = done; $(`${at}-key`).value = ""; }
    catch (err) { msg.textContent = err.message; }
  };
  // The step-by-step guide.
  const help = $("relay-help");
  $("relay-guide").onclick = () => { $("rh-url").value = $("relay-url").value; $("rh-msg").textContent = ""; help.showModal(); help.scrollTop = 0; };
  $("rh-close").onclick = () => help.close();
  for (const b of help.querySelectorAll("[data-copy]")) b.onclick = () => copy(b.dataset.copy, b);
  $("rh-make").onclick = (e) => {
    const key = Array.from(crypto.getRandomValues(new Uint8Array(24)), (n) => n.toString(16).padStart(2, "0")).join("");
    $("rh-key").value = key;
    copy(key, e.currentTarget);
  };
  $("rh-form").addEventListener("submit", (e) => {
    e.preventDefault();
    if (!$("rh-url").value.trim()) { $("rh-msg").textContent = "Paste the address first."; return; }
    setRelay({ url: $("rh-url").value, key: $("rh-key").value }, "It works. Saved.", "rh");
  });
  $("relay-form").addEventListener("submit", (e) => { e.preventDefault(); setRelay({ url: $("relay-url").value, key: $("relay-key").value }, "It works. Saved."); });
  $("relay-clear").onclick = () => { $("relay-url").value = ""; setRelay({ url: "" }, "Removed."); };
  $("join-stop").onclick = () => { joining = false; };
  $("door-ask").onchange = (e) => squadCall("door", { ask: e.target.checked }).catch(() => {});
  $("door-lock").onchange = (e) => squadCall("door", { locked: e.target.checked }).catch(() => {});
  $("door-code").onclick = () => squadCall("code").catch(() => {});
  $("squad-leave").onclick = () => squadCall("leave").catch(() => {});
  const pills = $("activities");
  for (const a of cfg.activities) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = a;
    b.onclick = () => { activity = a; for (const x of pills.children) x.classList.toggle("on", x === b); preview(); };
    pills.appendChild(b);
  }
  for (const c of cfg.conditions) {
    const o = document.createElement("option");
    o.value = c;
    o.textContent = c || "Don't say";
    $("condition").appendChild(o);
  }
  for (const l of cfg.lookingFor) {
    const o = document.createElement("option");
    o.value = l;
    o.textContent = l || "Nobody";
    $("looking").appendChild(o);
  }
  $("org").value = prefs.org ?? "";
  setName(prefs.name ?? "");
  readCallsign();
  for (const id of ["sq-me", "name"]) $(id).addEventListener("input", (e) => setName(e.target.value));
  for (const id of ["name", "org", "note", "looking", "condition", "meet"]) $(id).addEventListener("input", preview);
  preview();
  renderHistory();

  $("status-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!activity) { $("post-msg").textContent = "Pick what you're doing first."; return; }
    const body = { name: myName(), org: $("org").value, activity, note: $("note").value, lookingFor: $("looking").value, condition: $("condition").value, meetAt: $("meet").value };
    keep();
    const toSquad = $("to-squad").checked && squad.role !== "none";
    const toDiscord = $("to-discord").checked && hookConfigured;
    if (!toSquad && !toDiscord) { $("post-msg").textContent = "Choose where to share it: join or host a session, or add a Discord webhook."; return; }
    $("post").disabled = true;
    $("post-msg").textContent = "Sharing…";
    const done = [];
    const failed = [];
    if (toSquad) await squadCall("status", body).then(() => done.push("squad"), (err) => failed.push(`squad: ${err.message}`));
    if (toDiscord) await api("/api/org/post", body).then(() => done.push("Discord"), (err) => failed.push(`Discord: ${err.message}`));
    $("post-msg").textContent = [done.length && `Shared to ${done.join(" and ")}.`, ...failed].filter(Boolean).join(" ");
    if (done.length) {
      history.unshift({ activity, note: body.note.trim(), at: Date.now() });
      history = history.slice(0, 30);
      localStorage.setItem(HISTORY, JSON.stringify(history));
      renderHistory();
    }
    setTimeout(() => { $("post").disabled = false; }, 1500);
  });

  $("hook-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    try {
      await api("/api/org/webhook", { url: $("hook").value });
      $("hook").value = "";
      $("hook-msg").textContent = "Saved.";
      setHookState(true);
    } catch (err) {
      $("hook-msg").textContent = err.message;
    }
  });
  $("hook-clear").onclick = async () => {
    await api("/api/org/webhook", { url: "" });
    $("hook-msg").textContent = "Removed.";
    setHookState(false);
  };
}
main();
