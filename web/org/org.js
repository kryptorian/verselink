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
  if (!r.ok) throw new Error(data.error || `Error ${r.status}`);
  return data;
}

function preview() {
  const name = $("name").value.trim() || "Your handle";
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

function renderSquad(v) {
  const wasOn = squad.role !== "none";
  squad = v;
  const on = v.role !== "none";
  if (on && !wasOn) $("to-squad").checked = true;
  $("squad-none").hidden = on;
  $("squad-on").hidden = !on;
  $("squad-role").textContent = v.role === "host" ? "Hosting" : v.role === "member" ? "Joined" : "Not connected";
  $("squad-role").className = `chip ${on ? "safe" : ""}`;
  $("squad-chip").textContent = on ? "" : "not in a session";
  $("to-squad").disabled = !on;
  if (!on) $("to-squad").checked = false;
  if (!on) return;
  $("squad-title").textContent = v.name ?? "";
  $("host-info").hidden = v.role !== "host";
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
  $("member-info").textContent = v.role === "member" ? `Connected to ${v.host}${v.error ? ` · ${v.error}` : ""}` : "";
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
  $("squad-msg").textContent = "";
  try { renderSquad(await api(`/api/squad/${action}`, body)); }
  catch (err) { $("squad-msg").textContent = err.message; throw err; }
}

async function main() {
  const cfg = await api("/api/org");
  setHookState(cfg.configured);
  renderSquad(await api("/api/squad"));
  setInterval(async () => { try { renderSquad(await api("/api/squad")); } catch { /* server restarting */ } }, 3000);
  $("host-form").addEventListener("submit", (e) => {
    e.preventDefault();
    if (!$("name").value.trim()) { $("squad-msg").textContent = "Enter your handle in the status form first."; return; }
    squadCall("host", { name: $("squad-name").value, handle: $("name").value }).catch(() => {});
  });
  $("join-form").addEventListener("submit", (e) => {
    e.preventDefault();
    if (!$("name").value.trim()) { $("squad-msg").textContent = "Enter your handle in the status form first."; return; }
    squadCall("join", { address: $("join-address").value, code: $("join-code").value, handle: $("name").value }).catch(() => {});
  });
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
  $("name").value = prefs.name ?? "";
  $("org").value = prefs.org ?? "";
  for (const id of ["name", "org", "note", "looking", "condition", "meet"]) $(id).addEventListener("input", preview);
  preview();
  renderHistory();

  $("status-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!activity) { $("post-msg").textContent = "Pick what you're doing first."; return; }
    const body = { name: $("name").value, org: $("org").value, activity, note: $("note").value, lookingFor: $("looking").value, condition: $("condition").value, meetAt: $("meet").value };
    localStorage.setItem(PREFS, JSON.stringify({ name: body.name, org: body.org }));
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
