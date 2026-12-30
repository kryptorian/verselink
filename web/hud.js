// HUD motion for every page: panels boot up one after another, and numbers count to new values.
// Off when the system asks for reduced motion.
(() => {
  // Page icons (our own simple line drawings), shown before each tab name and alone on the
  // folded strip.
  const PAGE_ICONS = {
    "/dashboard/": '<rect x="3" y="3" width="8" height="8"/><rect x="13" y="3" width="8" height="5"/><rect x="13" y="10" width="8" height="11"/><rect x="3" y="13" width="8" height="8"/>',
    "/trip/": '<circle cx="5" cy="18" r="2"/><circle cx="19" cy="6" r="2"/><path d="M6.5 16.5C9 9 13 7 17 6.5"/><path d="M14 4.5l3 2-2 3"/>',
    "/explore/": '<circle cx="11" cy="12" r="7"/><path d="M4.5 9.5c4 2 9 2 13 0M4.5 14.5c4-2 9-2 13 0M11 5c-3 4-3 10 0 14"/><path d="M19 3v5M16.5 5.5h5"/>',
    "/engineering/": '<path d="M14.5 5.5a4 4 0 0 0-5 5L4 16l4 4 5.5-5.5a4 4 0 0 0 5-5l-2.5 2.5-3-1-1-3z"/>',
    "/vitals/": '<path d="M12 20s-7-4.5-7-10a4 4 0 0 1 7-2.5A4 4 0 0 1 19 10c0 5.5-7 10-7 10z"/><path d="M6 12h3l1.5-2.5 2 5 1.5-2.5h4"/>',
    "/org/": '<circle cx="12" cy="8" r="3"/><circle cx="5" cy="10" r="2"/><circle cx="19" cy="10" r="2"/><path d="M6.5 20a5.5 5.5 0 0 1 11 0M1.5 18a3.5 3.5 0 0 1 4-3M22.5 18a3.5 3.5 0 0 0-4-3"/>',
    "/copilot/": '<path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="3" y="13" width="4" height="6" rx="1"/><rect x="17" y="13" width="4" height="6" rx="1"/><path d="M19 19c0 2-2 3-5 3"/>',
    "/recap/": '<path d="M4 12a8 8 0 1 0 2.5-5.8"/><path d="M4 4v4h4"/><path d="M12 8v4l3 2"/>',
    "/trade/": '<path d="M4 8h14l-3-3M20 16H6l3 3"/>',
    "/mining/": '<path d="M5 9c4-5 10-5 14 0"/><path d="M12 7l-7 14"/><path d="M12 7l2-3"/>',
    "/stats/": '<path d="M4 20h16"/><rect x="6" y="11" width="3" height="7"/><rect x="11" y="6" width="3" height="12"/><rect x="16" y="13" width="3" height="5"/>',
    "/gallery/": '<rect x="3" y="5" width="18" height="14"/><circle cx="9" cy="10" r="1.6"/><path d="M4 18l5-5 3 3 3-4 5 6"/>',
    "/overlay/": '<path d="M12 3l9 5-9 5-9-5z"/><path d="M3 12l9 5 9-5"/><path d="M3 16l9 5 9-5"/>',
    "/boost/": '<path d="M13 2L5 13h6l-1 9 8-11h-6z"/>',
    "/tablet/": '<rect x="5" y="2.5" width="14" height="19" rx="2"/><path d="M10.5 18.5h3"/>',
    "/dashboard/#settings": '<path d="M4 7h9M19 7h1M4 17h1M11 17h9"/><circle cx="16" cy="7" r="2.6"/><circle cx="8" cy="17" r="2.6"/>',
    "/about/": '<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.5v.5"/>',
  };
  const pageIcon = (href) => PAGE_ICONS[href] ? `<svg class="pg-ico" viewBox="0 0 24 24" aria-hidden="true">${PAGE_ICONS[href]}</svg>` : "";
  // Shown inside a Dashboard panel ("Full" view): no header, no passphrase box, no speech.
  if (window.top !== window.self) document.documentElement.classList.add("embedded");

  // Text size for every page: Auto scales with the window (1920 px wide = 100 %), or a fixed size.
  const applyTextSize = () => {
    if (document.documentElement.classList.contains("embedded")) return; // the Dashboard scales it
    const v = localStorage.getItem("scdash.textSize") || "auto";
    // Auto follows the smaller of width and height, so an ultrawide monitor doesn't blow text up
    // and a small window shrinks everything (down to 65 %) so it still fits.
    // Phones (short side under 600 px) already use big CSS pixels: auto keeps them at 100 %.
    const phone = Math.min(innerWidth, innerHeight) < 600 || document.documentElement.classList.contains("touch-l");
    const z = v === "auto" ? (phone ? 1 : Math.min(1.6, Math.max(0.65, Math.min(innerWidth / 1920, innerHeight / 1000)))) : Math.min(2, Math.max(0.8, Number(v) / 100 || 1));
    document.documentElement.style.zoom = String(Math.round(z * 100) / 100);
    // The window's height in the page's own pixels: vh doesn't count the zoom, so 86vh at 140 % is taller than the window.
    document.documentElement.style.setProperty("--win-h", `${Math.floor(innerHeight / (Math.round(z * 100) / 100))}px`);
  };
  // Page width: Auto (full width on wide monitors), Normal (centred) or Full width.
  const applyPageWidth = () => {
    const v = localStorage.getItem("scdash.pageWidth") || "auto";
    const full = v === "full" || (v === "auto" && (innerWidth >= 2200 || !!document.querySelector("main.dash")));
    document.documentElement.classList.toggle("width-full", full);
  };
  // Button and icon size: Auto (large on touch screens, normal with a mouse), Small, Normal, Large.
  const applyTouchSize = () => {
    const v = localStorage.getItem("scdash.touchSize") || "auto";
    const touch = matchMedia("(pointer: coarse)").matches;
    const size = v === "auto" ? (touch ? "large" : "normal") : v;
    const h = document.documentElement;
    h.classList.toggle("touch-l", size === "large");
    h.classList.toggle("touch-s", size === "small");
  };
  applyTouchSize();
  window.scdashApplyTouchSize = applyTouchSize;
  window.scdashApplyTextSize = () => { applyTextSize(); applyPageWidth(); };
  applyPageWidth();
  addEventListener("resize", applyPageWidth);
  applyTextSize();
  let rt = 0;
  addEventListener("resize", () => { clearTimeout(rt); rt = setTimeout(applyTextSize, 150); });

  // Animations: "auto" follows the system's reduce-motion setting (Windows: Settings ›
  // Accessibility › Visual effects › Animation effects); "on" or "off" overrides it.
  const mode = document.documentElement.classList.contains("perf") ? "off" : localStorage.getItem("scdash.motion") || "auto"; // Performance Mode (theme.js): off
  const still = mode === "off" || (mode === "auto" && matchMedia("(prefers-reduced-motion: reduce)").matches);
  document.documentElement.classList.toggle("hud-still", still);
  // Live readouts (the heartbeat) keep moving unless animations are switched Off.
  document.documentElement.classList.toggle("hud-off", mode === "off");
  // The app's system, for the few texts and pages that differ (.win-only / .linux-only).
  fetch("/api/window").then((r) => r.json()).then((w) => document.documentElement.classList.toggle("os-linux", w.os === "linux")).catch(() => {});
  // The top bar and its extras run always; only the animations below stop when "still". (Before
  // 0.4.48 the early return skipped them too, so with Windows' reduced motion on there was no
  // menu folding, version, Spectrum link, update or tablet chips.)
  const ui = () => { headFold(); sideRail(); tabletMode(); updateChip(); spectrumLink(); onTopButton(); };
  if (still) {
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", ui); else ui();
    return;
  }

  // ---- boot-up: number the panels in page order so CSS can stagger them
  let n = 0;
  const tag = (card) => { if (!card.style.getPropertyValue("--i")) card.style.setProperty("--i", Math.min(n++, 14)); };
  const scan = (root) => root.querySelectorAll?.(".card").forEach(tag);

  // ---- number ticker
  const SEL = ".big, .tile b, .stat b, .holo-readouts b, .eta-row dd, .bpm, .gauge text.val, .env b";
  const NUM = /^([^\d+\-]*?)([+\-]?[\d,]*\.?\d+)(.*)$/s;
  const parse = (t) => { const m = NUM.exec(t.trim()); if (!m) return null; const raw = m[2]; return { pre: m[1], v: Number(raw.replace(/,/g, "")), dec: (raw.split(".")[1] ?? "").length, commas: raw.includes(","), post: m[3] }; };
  const fmt = (p, v) => p.pre + (p.commas ? v.toLocaleString(undefined, { minimumFractionDigits: p.dec, maximumFractionDigits: p.dec }) : v.toFixed(p.dec)) + p.post;
  const state = new WeakMap(); // el -> { shown, target, from, start, lastChange, raf }

  function onText(el) {
    const s = state.get(el) ?? { shown: "", lastChange: 0 };
    state.set(el, s);
    const text = el.textContent;
    if (text === s.shown) return; // our own write
    const now = performance.now();
    const to = parse(text);
    const from = parse(s.target ?? s.shown ?? "");
    const quiet = now - s.lastChange > 1500;
    s.lastChange = now;
    if (s.raf && to) { s.target = text; s.toP = to; return; } // already ticking: just aim at the new value
    // Tick when a value appears or changes after being still; fast-changing values (speed) just update.
    const first = !from && to;
    if (!to || (!first && !quiet) || (from && (from.pre !== to.pre || from.post !== to.post)) || (from && from.v === to.v)) { s.shown = text; s.target = text; return; }
    s.target = text; s.toP = to;
    const start = from ? from.v : 0;
    const t0 = now;
    const dur = first ? 700 : 450;
    const step = (t) => {
      const k = Math.min(1, (t - t0) / dur);
      const e = 1 - Math.pow(1 - k, 3);
      const out = k >= 1 ? s.target : fmt(s.toP, start + (s.toP.v - start) * e);
      s.shown = out;
      el.textContent = out;
      s.raf = k < 1 ? requestAnimationFrame(step) : 0;
    };
    s.raf = requestAnimationFrame(step);
  }

  const watch = (root) => root.querySelectorAll?.(SEL).forEach((el) => { if (!state.has(el)) { state.set(el, { shown: "", lastChange: 0 }); onText(el); } });
  const mo = new MutationObserver((muts) => {
    for (const m of muts) {
      const el = m.target.nodeType === 3 ? m.target.parentElement : m.target;
      if (el?.matches?.(SEL)) onText(el);
      for (const node of m.addedNodes) if (node.nodeType === 1) { scan(node); if (node.classList.contains("card")) tag(node); watch(node); }
    }
  });
  const go = () => {
    scan(document);
    watch(document);
    mo.observe(document.body, { subtree: true, childList: true, characterData: true });
    document.documentElement.classList.add("hud-ready");
    ui();
  };
  // Opened on a paired tablet (Tablet access): touch-friendly, and only the pages a tablet may use.
  // On the PC: a small "Tablet" chip while tablet access is on, with how many tablets are connected.
  function tabletMode() {
    fetch("/api/client").then((r) => r.json()).then((c) => {
      if (c.tablet) { document.documentElement.classList.add("tablet"); return; }
      if (!c.tabletOn || location.pathname.startsWith("/tablet") || location.pathname.startsWith("/overlay")) return;
      const top = document.querySelector("header.top");
      if (!top || top.querySelector(".tablet-chip")) return;
      const a = document.createElement("a");
      a.className = "chip info tablet-chip";
      a.href = "/tablet/";
      a.innerHTML = pageIcon("/tablet/");
      a.append(c.tabletsOnline ? `${c.tabletsOnline} tablet${c.tabletsOnline > 1 ? "s" : ""} connected` : "Tablet access on");
      a.title = "Tablet access is on: paired devices on your home network can open the Dashboard";
      const nav = top.querySelector(".nav");
      nav ? nav.after(a) : top.append(a);
    }).catch(() => {});
  };
  // A small "Update available" link in the header when a newer version was found.
  function updateChip() {
    fetch("/api/update").then((r) => r.json()).then((v) => {
      // The running version under the logo, so it's easy to see which build is open.
      const brand = document.querySelector("header.top .brand");
      if (brand && v.current && !brand.querySelector(".ver")) {
        const t = document.createElement("span");
        t.className = "ver";
        t.textContent = `v${v.current}`;
        const row = brand.querySelector(".brand-row");
        row ? row.prepend(t) : brand.append(t);
      }
      const m = v.state && v.state.available && v.state.latest;
      const top = document.querySelector("header.top");
      if (location.pathname.startsWith("/about") || !m || !top || top.querySelector(".update-chip")) return;
      const a = document.createElement("a");
      a.className = "chip info update-chip";
      a.href = "/about/#update";
      a.textContent = "Update v" + String(m.version).replace(/^v/, "") + " available";
      const nav = top.querySelector("nav");
      nav ? nav.after(a) : top.append(a);
    }).catch(() => {});
  };
  // Desktop app only: keep the window above the game and other windows ("always on top").
  function onTopButton() {
    const top = document.querySelector("header.top");
    if (!top || top.querySelector(".ontop-btn")) return;
    fetch("/api/window").then((r) => r.json()).then((w) => {
      if (!w.desktop) return;
      const b = document.createElement("button");
      b.type = "button";
      b.className = "icon-btn ontop-btn";
      const show = (on) => {
        b.classList.toggle("on", on);
        b.setAttribute("aria-pressed", String(on));
        b.textContent = "⧉";
        b.title = on ? "This window stays above other windows. Click to stop." : "Keep this window above other windows (also in the tray menu)";
      };
      show(!!w.alwaysOnTop);
      b.addEventListener("click", () => {
        const want = !b.classList.contains("on");
        fetch("/api/window", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ alwaysOnTop: want }) })
          .then((r) => r.json()).then((v) => show(!!v.alwaysOnTop)).catch(() => {});
      });
      // The tray menu can change it too.
      addEventListener("focus", () => fetch("/api/window").then((r) => r.json()).then((v) => show(!!v.alwaysOnTop)).catch(() => {}));
      const tools = document.querySelector(".head-tools"), st = top.querySelector("#status");
      const pin = tools?.querySelector(".head-pin");
      pin ? pin.after(b) : tools ? tools.append(b) : st ? st.before(b) : top.append(b);
    }).catch(() => {});
  };

  // The whole top bar (logo and page tabs, unchanged) can fold away to a thin strip to save room:
  // ▴ in the bar hides it, "▾ Menu" on the strip shows it again. Clicks only, no hover.
  // Remembered in localStorage scdash.headPin ("1" = shown, the default).


  function headFold() {
    const top = document.querySelector("header.top");
    if (!top || document.documentElement.classList.contains("embedded") || document.querySelector(".head-strip")) return;
    const strip = document.createElement("div");
    strip.className = "head-strip";
    strip.setAttribute("role", "button");
    strip.tabIndex = 0;
    strip.title = "Show the menu";
    const page = top.querySelector("nav a.on")?.textContent?.trim() || "";
    strip.innerHTML = `<span class="hs-name"><span class="hs-open">▾ Menu</span> VerseLink${page ? ` · ${page}` : ""}</span><span class="hs-right"><span class="hs-tools"></span><span class="hs-status"><i></i><b></b></span></span>`;
    top.before(strip);
    // Icons before each tab name, and icon-only page buttons on the strip.
    const nav = top.querySelector("nav.nav");
    const pages = document.createElement("nav");
    pages.className = "hs-pages";
    pages.setAttribute("aria-label", "Pages");
    for (const a of nav ? nav.querySelectorAll("a[href]") : []) {
      const href = a.getAttribute("href");
      const ico = pageIcon(href);
      if (!ico) continue;
      if (!a.querySelector(".pg-ico")) a.insertAdjacentHTML("afterbegin", ico);
      const b = document.createElement("a");
      b.href = href;
      b.className = a.classList.contains("on") ? "on" : "";
      b.title = a.textContent.trim();
      b.setAttribute("aria-label", a.textContent.trim());
      b.innerHTML = ico;
      pages.append(b);
    }
    strip.querySelector(".hs-name").after(pages);
    // Small icon buttons beside the status: hide the menu, and (desktop app) keep the window on top.
    const tools = document.createElement("div");
    tools.className = "head-tools";
    const fold = document.createElement("button");
    fold.type = "button";
    fold.className = "icon-btn head-pin";
    fold.textContent = "▴";
    tools.append(fold);
    // Button and icon size (handy on a phone or tablet).
    const sz = document.createElement("select");
    sz.className = "touch-size";
    sz.title = "Button and icon size";
    sz.setAttribute("aria-label", "Button and icon size");
    sz.innerHTML = '<option value="auto">⤢ Auto</option><option value="small">⤢ Small</option><option value="normal">⤢ Normal</option><option value="large">⤢ Large</option>';
    sz.value = localStorage.getItem("scdash.touchSize") || "auto";
    sz.addEventListener("change", () => { localStorage.setItem("scdash.touchSize", sz.value); applyTouchSize(); applyTextSize(); window.dispatchEvent(new Event("resize")); });
    tools.append(sz);
    // Status (small) above the logo text, and the icon buttons in a row under it, so the page
    // tabs get the width.
    const st = top.querySelector("#status");
    const brand = top.querySelector(".brand");
    const row = document.createElement("div");
    row.className = "brand-row";
    if (brand) {
      if (st) brand.prepend(st);
      const ver = brand.querySelector(".ver");
      if (ver) row.append(ver);
      row.append(tools);
      brand.append(row);
    } else if (st) st.before(tools); else top.append(tools);
    // The strip shows the connection status too.
    const copyStatus = () => {
      if (!st) return;
      strip.querySelector(".hs-status").dataset.state = st.dataset.state || "";
      strip.querySelector(".hs-status b").textContent = st.textContent.trim();
    };
    if (st) new MutationObserver(copyStatus).observe(st, { attributes: true, childList: true, subtree: true, characterData: true });
    copyStatus();
    const html = document.documentElement;
    const apply = () => {
      const shown = localStorage.getItem("scdash.headPin") !== "0";
      html.classList.toggle("head-fold", !shown);
      html.classList.remove("head-show");
      fold.title = "Hide the menu (click ▾ Menu at the top to show it again)";
      fold.textContent = "▴";
      // Folded, the icon buttons (window on top) stay usable on the strip.
      (shown ? row : strip.querySelector(".hs-tools")).append(tools);
      dispatchEvent(new Event("resize")); // the Dashboard re-fits to the new space
    };
    const setShown = (on) => { localStorage.setItem("scdash.headPin", on ? "1" : "0"); apply(); };
    apply();
    // Optional (scdash.headAuto = "1"): when the page scrolls, the menu folds to the strip once it
    // has scrolled out of sight, and comes back at the top. The strip itself stays at the top.
    // Clicking the strip while auto-folded scrolls back up to the menu.
    strip.addEventListener("click", (e) => { if (autoFolded && !e.target.closest(".hs-tools, .hs-pages")) { e.stopImmediatePropagation(); scrollTo({ top: 0 }); } }, true);
    const auto = document.createElement("label");
    auto.className = "head-auto";
    auto.title = "When the page scrolls down, fold the menu to the thin strip at the top; it comes back when you scroll to the top";
    auto.innerHTML = `<input type="checkbox"> Fold on scroll`;
    const autoBox = auto.querySelector("input");
    autoBox.checked = localStorage.getItem("scdash.headAuto") === "1";
    autoBox.addEventListener("change", () => { localStorage.setItem("scdash.headAuto", autoBox.checked ? "1" : "0"); onScroll(); });
    tools.append(auto);
    let autoFolded = false;
    const onScroll = () => {
      if (localStorage.getItem("scdash.headAuto") !== "1") {
        if (autoFolded) { autoFolded = false; html.classList.remove("head-autofold"); dispatchEvent(new Event("resize")); }
        return;
      }
      if (localStorage.getItem("scdash.headPin") === "0") return; // already folded by hand
      const y = scrollY;
      const h = top.offsetHeight || 120;
      const want = y > h - 10;
      if (want === autoFolded) return;
      autoFolded = want;
      html.classList.toggle("head-autofold", want);
      (want ? strip.querySelector(".hs-tools") : row).append(tools);
    };
    addEventListener("scroll", onScroll, { passive: true });
    fold.addEventListener("click", () => setShown(false));
    strip.addEventListener("click", (e) => { if (!e.target.closest(".hs-tools, .hs-pages")) setShown(true); });
    strip.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); setShown(true); } });
  }

  // Page tabs as a vertical rail on the right side (icons + short names). Default on wide screens
  // with a mouse; "Tabs" in the header switches between right and top (localStorage scdash.navSide).
  function sideRail() {
    const top = document.querySelector("header.top");
    const nav = top?.querySelector("nav.nav");
    const html = document.documentElement;
    if (!nav || html.classList.contains("embedded") || document.querySelector(".side-rail")) return;
    const rail = document.createElement("nav");
    rail.className = "side-rail";
    rail.setAttribute("aria-label", "Pages");
    for (const a of nav.querySelectorAll("a[href]")) {
      const href = a.getAttribute("href");
      const r = document.createElement("a");
      r.href = href;
      if (a.classList.contains("on")) r.className = "on";
      const name = a.textContent.trim();
      r.title = name;
      r.innerHTML = `${pageIcon(href)}<span></span>`;
      r.querySelector("span").textContent = name;
      rail.append(r);
    }
    document.body.append(rail);
    const want = () => {
      const v = localStorage.getItem("scdash.navSide") || "auto";
      if (innerWidth < 760 || html.classList.contains("tablet")) return false;
      if (v === "auto") return innerWidth >= 1000 && !matchMedia("(pointer: coarse)").matches;
      return v === "right" || v === "left";
    };
    const sel = document.createElement("select");
    sel.className = "nav-side";
    sel.title = "Where the page tabs go";
    sel.setAttribute("aria-label", "Where the page tabs go");
    sel.innerHTML = '<option value="auto">Tabs: Auto</option><option value="right">Tabs: right</option><option value="left">Tabs: left</option><option value="top">Tabs: top</option>';
    sel.value = localStorage.getItem("scdash.navSide") || "auto";
    const tools = document.querySelector(".head-tools");
    const ts = tools?.querySelector(".touch-size");
    if (ts) ts.after(sel); else (tools ?? top).append(sel);
    let last = null;
    const apply = () => {
      const on = want();
      const left = on && localStorage.getItem("scdash.navSide") === "left";
      const key = `${on}|${left}`;
      if (key === last) return;
      last = key;
      html.classList.toggle("nav-right", on);
      html.classList.toggle("nav-left", left);
      dispatchEvent(new Event("resize"));
    };
    sel.addEventListener("change", () => { localStorage.setItem("scdash.navSide", sel.value); last = null; apply(); });
    addEventListener("resize", apply);
    apply();
  }

  // RSI Spectrum (chat and forums): opens on RSI's own site in your browser, never inside
  // this app, so you sign in on the real page and the app never sees your RSI password.
  function spectrumLink() {
    const nav = document.querySelector("header.top nav");
    if (!nav || document.querySelector("header.top .nav-ext")) return;
    const a = document.createElement("a");
    a.className = "nav-ext icon-btn spectrum-btn";
    a.href = "https://robertsspaceindustries.com/spectrum/community/SC";
    a.target = "_blank";
    a.rel = "noopener noreferrer";
    a.textContent = "Spectrum ↗";
    a.title = "Open RSI Spectrum in your browser (you sign in on RSI's site)";
    // A small separate button under the logo, not a page tab.
    const tools = document.querySelector(".head-tools");
    tools ? tools.append(a) : nav.appendChild(a);
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", go); else go();
})();
