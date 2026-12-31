// Version and updates on the About page. Installing happens only when the player presses Update now.
const $ = (id) => document.getElementById(id);

async function api(path, body) {
  const r = await fetch(path, body ? { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) } : {});
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `Error ${r.status}`);
  return v;
}

const BUSY = { checking: "Checking…", downloading: "Downloading the new version…", installing: "Installing…", restarting: "Restarting the app…" };
let shown = null;
let restarting = false;
let appimage = false;

function render(v) {
  const s = v.state || {};
  $("upd-current").textContent = `v${v.current}`;
  if (document.activeElement !== $("upd-url")) $("upd-url").value = s.url || "";
  $("upd-dir").textContent = v.installDir || "the app's folder";
  let status = "";
  if (s.busy) status = BUSY[s.busy] || "Working…";
  else if (!s.url) status = "Paste the GitHub link to get update checks (at start and every 6 hours).";
  else if (s.error) status = s.error;
  else if (s.checkedMs) status = s.available ? "" : `Up to date. Last checked ${new Date(s.checkedMs).toLocaleTimeString()}.`;
  if (s.note && !s.busy && !s.error) status = `${s.note} ${s.available ? "The newest one you can install is below." : "You have the newest version that can be installed."}`;
  $("upd-status").textContent = status;
  $("upd-status").classList.toggle("warn", !!(s.error || s.note) && !s.busy);
  const m = s.available ? s.latest : null;
  $("upd-new").hidden = !m;
  $("upd-chip").textContent = m ? `v${m.version.replace(/^v/, "")} available` : s.checkedMs && !s.error && !s.note ? "Up to date" : "";
  if (m) {
    shown = m.version;
    $("upd-title").textContent = `Version ${m.version.replace(/^v/, "")} is available`;
    $("upd-notes").textContent = m.notes || "";
  }
  $("upd-install").disabled = !!s.busy;
  $("upd-install").hidden = $("local").hidden = !v.canInstall;
  $("upd-new").querySelector(".note").hidden = !v.canInstall;
  $("upd-package").hidden = v.canInstall;
  // The AppImage has its own file with the newest version.
  appimage = v.appimage;
  $("upd-file").textContent = appimage ? "latest-linux.json" : "latest.json";
}

async function refresh() {
  try {
    render(await api("/api/update"));
  } catch {
    /* app restarting */
  }
}

$("upd-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  $("upd-status").textContent = "Checking…";
  try {
    render(await api("/api/update/settings", { url: $("upd-url").value.trim() }));
  } catch (err) {
    $("upd-status").textContent = err.message;
  }
});

$("upd-check").addEventListener("click", async () => {
  $("upd-status").textContent = "Checking…";
  try {
    render(await api("/api/update/check", {}));
  } catch (err) {
    $("upd-status").textContent = err.message;
  }
});

$("upd-install").addEventListener("click", async () => {
  if (!shown) return;
  $("upd-install").disabled = true;
  $("upd-status").textContent = BUSY.downloading;
  const poll = setInterval(refresh, 700);
  try {
    await api("/api/update/install", { version: shown });
    clearInterval(poll);
    restarting = true;
    $("upd-status").textContent = BUSY.restarting;
    waitForRestart();
  } catch (err) {
    clearInterval(poll);
    $("upd-install").disabled = false;
    $("upd-status").textContent = err.message;
  }
});

// The new version comes back on the same address: reload once it answers with a new version.
async function waitForRestart() {
  const before = $("upd-current").textContent;
  for (let i = 0; i < 60; i++) {
    await new Promise((r) => setTimeout(r, 1000));
    try {
      const v = await api("/api/update");
      if (`v${v.current}` !== before) return location.reload();
    } catch {
      /* not back yet */
    }
  }
  $("upd-status").textContent = "The app didn't come back by itself. Start it again yourself.";
}

refresh();
setInterval(() => !restarting && refresh(), 5000);

// Donation reason: PayPal.me can't prefill a note, so offer it to copy.
$("donate-copy").addEventListener("click", async () => {
  const text = $("donate-reason").textContent;
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const t = document.createElement("textarea");
    t.value = text;
    document.body.append(t);
    t.select();
    document.execCommand("copy");
    t.remove();
  }
  $("donate-copy").textContent = "Copied";
  setTimeout(() => ($("donate-copy").textContent = "Copy reason"), 1500);
});

// Update from a zip (Linux: AppImage) the player downloaded (Downloads folder, or a folder they set).
let folderLoaded = false;
function fillFolder(v) {
  if (folderLoaded || document.activeElement === $("local-folder")) return;
  $("local-folder").value = v.folderSet ? v.folder || "" : "";
  $("local-folder").placeholder = v.folder ? `Downloads (${v.folder})` : "Downloads";
  folderLoaded = true;
}

async function look() {
  $("local-status").textContent = "Looking…";
  $("local-list").replaceChildren();
  try {
    const v = await api("/api/update/local", {});
    const list = v.packages || [];
    $("local-status").textContent = list.length ? `Found in ${v.folder}:` : `No ${appimage ? "VerseLink AppImage" : "app zips"} with a version in ${v.folder}.`;
    for (const p of list) {
      const li = document.createElement("li");
      const label = document.createElement("span");
      label.textContent = `${p.name}  ·  v${p.version.replace(/^v/, "")}${p.newer ? "  ·  newer" : "  ·  not newer"}`;
      li.append(label);
      if (p.newer) {
        const b = document.createElement("button");
        b.className = "btn primary small";
        b.type = "button";
        b.textContent = `Install v${p.version.replace(/^v/, "")}`;
        b.addEventListener("click", async () => {
          b.disabled = true;
          $("local-status").textContent = BUSY.installing;
          try {
            await api("/api/update/local", { name: p.name, version: p.version });
            restarting = true;
            $("local-status").textContent = BUSY.restarting;
            waitForRestart();
          } catch (err) {
            b.disabled = false;
            $("local-status").textContent = err.message;
          }
        });
        li.append(b);
      }
      $("local-list").append(li);
    }
  } catch (err) {
    $("local-status").textContent = err.message;
  }
}

$("local-look").addEventListener("click", look);
$("local-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  try {
    const v = await api("/api/update/folder", { folder: $("local-folder").value.trim() });
    folderLoaded = false;
    fillFolder(v);
    look();
  } catch (err) {
    $("local-status").textContent = err.message;
  }
});
api("/api/update").then(fillFolder).catch(() => {});

// Remembered passphrase: show whether one is saved, and forget it on request.
async function passInfo() {
  try {
    const v = await api("/api/passphrase");
    $("pass-saved").textContent = v.saved ? "A passphrase is saved now." : v.canRemember ? "None saved now." : "This system can't store it encrypted (that needs systemd 256 or newer), so it isn't saved.";
    $("pass-forget").hidden = !v.saved;
  } catch {
    /* ignore */
  }
}
$("pass-forget").addEventListener("click", async () => {
  try {
    await api("/api/passphrase/forget", {});
  } catch (err) {
    $("pass-saved").textContent = err.message;
  }
  passInfo();
});
passInfo();
