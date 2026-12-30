// Game control buttons, shared by the Engineering page and the Dashboard's Controls panel.
// Each button presses ONE documented game action per click (SDK licence §4): there are no
// presets, sequences or repeats, and the custom layout only decides where buttons sit.

const avail = (a, invert = false) => (!a ? null : !a.enabled ? "N/A" : a.active !== invert ? "ON" : "OFF");
const onOff = (b) => (b == null ? null : b ? "ON" : "OFF");
const dep = (x) => x?.replace("VEHICLE_COMPONENT_DEPLOYMENT_STATE_", "");
const ifcs = (k, invert) => (v) => avail(v?.flight?.settings?.[k], invert);
const wset = (k, invert) => (_v, f) => (f?.weapons?.settings ? onOff(f.weapons.settings[k] !== invert) : null);

// Original line icons (24×24, stroke).
const I = {
  emp: '<circle cx="12" cy="12" r="2.5"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1"/><circle cx="12" cy="12" r="6.5" stroke-dasharray="2 2.5"/>',
  qed: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="5"/><path d="M12 3v4M12 17v4M3 12h4M17 12h4"/><circle cx="12" cy="12" r="1.2"/>',
  door: '<rect x="6" y="3" width="12" height="18" rx="1"/><path d="M14 12h.01M3 21h18"/>',
  lock: '<rect x="5" y="11" width="14" height="10" rx="1"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
  light: '<path d="M9 18h6M10 21h4M12 3a6 6 0 0 0-3.5 10.9c.6.5 1 1.2 1 2.1h5c0-.9.4-1.6 1-2.1A6 6 0 0 0 12 3z"/>',
  gear: '<circle cx="12" cy="15" r="5"/><circle cx="12" cy="15" r="1.5"/><path d="M12 3v7M8 6h8"/>',
  vtol: '<path d="M12 21V5M7 10l5-5 5 5M4 21h16"/>',
  deploy: '<path d="M4 12h16M8 8l-4 4 4 4M16 8l4 4-4 4"/>',
  retract: '<path d="M4 12h6M14 12h6M7 8l4 4-4 4M17 8l-4 4 4 4"/>',
  eye: '<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
  eyeoff: '<path d="M3 3l18 18M10.6 6.1A9.8 9.8 0 0 1 12 6c6 0 10 6 10 6a17 17 0 0 1-3.3 3.9M6.3 7.6A17 17 0 0 0 2 12s4 6 10 6a9.6 9.6 0 0 0 4.3-1"/>',
  ping: '<circle cx="12" cy="12" r="2"/><path d="M7.8 7.8a6 6 0 0 0 0 8.4M16.2 7.8a6 6 0 0 1 0 8.4M4.9 4.9a10 10 0 0 0 0 14.2M19.1 4.9a10 10 0 0 1 0 14.2"/>',
  cycle: '<path d="M20 8a8 8 0 0 0-14.5-2M4 4v4h4M4 16a8 8 0 0 0 14.5 2M20 20v-4h-4"/>',
  power: '<path d="M12 3v9M6.3 6.3a8 8 0 1 0 11.4 0"/>',
  engine: '<path d="M12 3c3 4 5 6.5 5 10a5 5 0 0 1-10 0c0-2 1-3.5 2-5 .5 1.5 1.5 2.5 3 3-1-3 0-6 0-8z"/>',
  shield: '<path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/>',
  weapon: '<circle cx="12" cy="12" r="7"/><path d="M12 2v5M12 17v5M2 12h5M17 12h5"/>',
  scm: '<path d="M4 16a8 8 0 1 1 16 0"/><path d="M12 16l4-5"/><circle cx="12" cy="16" r="1"/>',
  decouple: '<path d="M5 19L19 5M14 5h5v5M5 12v7h7"/>',
  cruise: '<path d="M4 16a8 8 0 1 1 16 0"/><path d="M12 16V9"/><path d="M8 20h8"/>',
  limiter: '<path d="M4 16a8 8 0 1 1 16 0"/><path d="M12 16l-3-4"/><path d="M15 8l2-2"/>',
  gsafe: '<path d="M16 8a5 5 0 1 0 1 6h-4"/><path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z" opacity=".5"/>',
  gravity: '<path d="M12 3v12M7 10l5 5 5-5M4 21h16"/>',
  proximity: '<path d="M3 12h4M17 12h4"/><rect x="8" y="8" width="8" height="8" rx="1"/><path d="M5 9l-2 3 2 3M19 9l2 3-2 3"/>',
  stability: '<path d="M12 4v16M4 9h16"/><path d="M6 9l-2 5h4zM18 9l-2 5h4z"/>',
  precision: '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3"/>',
  wind: '<path d="M3 8h11a3 3 0 1 0-3-3M3 12h15a3 3 0 1 1-3 3M3 16h7"/>',
  sliders: '<path d="M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0"/><circle cx="16" cy="6" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="18" cy="18" r="2"/>',
  chip: '<rect x="7" y="7" width="10" height="10" rx="1"/><path d="M10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4"/>',
  reset: '<path d="M4 4v5h5"/><path d="M5.5 15a7.5 7.5 0 1 0 1.3-8.3L4 9"/>',
  hud: '<rect x="3" y="4" width="18" height="12" rx="1"/><path d="M8 20h8M12 16v4M8 10h2M14 10h2"/>',
  gimbal: '<circle cx="12" cy="12" r="3"/><path d="M12 2v4M12 18v4M2 12h4M18 12h4M8 4l4-2 4 2M8 20l4 2 4-2"/>',
  stagger: '<circle cx="6" cy="8" r="1.5"/><circle cx="12" cy="12" r="1.5"/><circle cx="18" cy="16" r="1.5"/><path d="M3 20h18"/>',
  pip: '<circle cx="12" cy="12" r="3"/><path d="M12 4v3M12 17v3M4 12h3M17 12h3"/>',
  fade: '<circle cx="8" cy="12" r="3"/><circle cx="16" cy="12" r="3" opacity=".4"/>',
  zoom: '<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5M11 8v6M8 11h6"/>',
  generic: '<rect x="4" y="4" width="16" height="16" rx="2"/><circle cx="12" cy="12" r="2.5"/>',
};
export const icon = (k) => `<svg class="ctl-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${I[k] ?? I.generic}</svg>`;

export const DEFAULT_GROUPS = [
  { title: "Ship", items: [
    { action: "v_toggle_all_doors", name: "Doors", icon: "door", state: (v) => v?.doors?.open_state?.replace("DOOR_OPEN_STATE_", "") },
    { action: "v_toggle_all_doorlocks", name: "Door locks", icon: "lock", state: (v) => v?.doors?.lock_state?.replace("DOOR_LOCK_STATE_", "") },
    { action: "v_lights", name: "Lights", icon: "light", state: (v) => onOff(v?.lights_enabled) },
    { action: "v_toggle_landing_system", name: "Landing gear", icon: "gear", state: (v) => dep(v?.flight?.state?.gear) },
    { action: "v_vtol_toggle", name: "VTOL", icon: "vtol", state: (v) => dep(v?.flight?.state?.vtol) },
    { action: "v_transform_deploy", name: "Transform: deploy", icon: "deploy", state: (v) => dep(v?.flight?.state?.transformation) },
    { action: "v_transform_retract", name: "Transform: retract", icon: "retract", state: (v) => dep(v?.flight?.state?.transformation) },
    { action: "v_light_amplification_toggle", name: "Night vision", icon: "eye", state: (v) => onOff(v?.flight?.settings?.flight_light_amplification) },
    { action: "v_invoke_ping", name: "Radar ping", icon: "ping", state: () => "" },
    { action: "v_operator_mode_cycle_forward", name: "Next operator mode", icon: "cycle", state: () => "" },
  ] },
  { title: "Power & modes", items: [
    { action: "v_power_toggle", name: "All power", icon: "power", state: (v) => (v?.power ? (Object.values(v.power).every(Boolean) ? "ON" : Object.values(v.power).some(Boolean) ? "PARTIAL" : "OFF") : null) },
    { action: "v_power_toggle_thrusters", name: "Engines", icon: "engine", state: (v) => onOff(v?.power?.engines) },
    { action: "v_power_toggle_shields", name: "Shields", icon: "shield", state: (v) => onOff(v?.power?.shield_generators) },
    { action: "v_power_toggle_weapons", name: "Weapons", icon: "weapon", state: (v) => onOff(v?.power?.weapons) },
    { action: "v_master_mode_set_scm", name: "SCM mode", icon: "scm", state: (v) => (v?.master_mode?.mode === "VEHICLE_MASTER_MODE_SCM" ? "ACTIVE" : "") },
    { action: "v_master_mode_set_stealth", name: "Stealth mode", icon: "eyeoff", state: (v) => (v?.master_mode?.mode === "VEHICLE_MASTER_MODE_STEALTH" ? "ACTIVE" : "") },
  ] },
  { title: "Flight assists", items: [
    { action: "v_ifcs_vector_decoupling_toggle", name: "Decoupled", icon: "decouple", state: ifcs("ifcs_coupled", true) },
    { action: "v_ifcs_throttle_swap_mode", name: "Cruise control", icon: "cruise", state: ifcs("ifcs_cruise_mode") },
    { action: "v_ifcs_speed_limiter_toggle", name: "Speed limiter", icon: "limiter", state: ifcs("ifcs_speed_limiter") },
    { action: "v_ifcs_toggle_gforce_safety", name: "G-Safe", icon: "gsafe", state: ifcs("ifcs_g_safe") },
    { action: "v_ifcs_gravity_compensation_toggle", name: "Gravity comp.", icon: "gravity", state: ifcs("ifcs_gravity_compensation") },
    { action: "v_ifcs_proximity_assist_toggle", name: "Proximity assist", icon: "proximity", state: ifcs("ifcs_proximity_assist") },
    { action: "v_ifcs_stability_toggle", name: "Stability assist", icon: "stability", state: ifcs("ifcs_stability") },
    { action: "v_ifcs_toggle_esp", name: "Precision (ESP)", icon: "precision", state: ifcs("ifcs_esp") },
    { action: "v_ifcs_wind_compensation_toggle", name: "Wind comp.", icon: "wind", state: ifcs("ifcs_wind_compensation") },
    { action: "v_ifcs_command_toggle", name: "Command behaviour", icon: "sliders", state: ifcs("ifcs_command_behaviour") },
    { action: "v_ifcs_core_toggle", name: "IFCS core", icon: "chip", state: ifcs("ifcs_core") },
    { action: "v_ifcs_reset_gmeter_max", name: "Reset G-meter", icon: "reset", state: () => "" },
    { action: "v_flight_advanced_hud_toggle", name: "Advanced HUD", icon: "hud", state: (v) => onOff(v?.flight?.settings?.advanced_hud_enabled_scm) },
  ] },
  { title: "Weapons", items: [
    { action: "v_weapon_gimbals_state_toggle", name: "Gimbals", icon: "gimbal", state: (_v, f) => (f?.weapons?.settings ? (f.weapons.settings.gimbals_locked ? "LOCKED" : "FREE") : null) },
    { action: "v_weapon_staggered_fire_toggle", name: "Staggered fire", icon: "stagger", state: wset("staggered_fire") },
    { action: "v_weapon_pip_prec_line_toggle", name: "Precision lines", icon: "precision", state: wset("precision_lines") },
    { action: "v_weapon_pip_combination_type_toggle", name: "Single pip", icon: "pip", state: wset("use_single_pips") },
    { action: "v_weapon_pip_toggle_lead_lag", name: "Lag pips", icon: "pip", state: wset("use_lag_pips") },
    { action: "v_weapon_pip_fade_toggle", name: "Fading pips", icon: "fade", state: wset("use_fading_pips") },
    { action: "v_weapon_ui_scale_toggle", name: "Magnified UI", icon: "zoom", state: wset("magnified_ui") },
  ] },
];
const KNOWN = Object.fromEntries(DEFAULT_GROUPS.flatMap((g) => g.items).map((c) => [c.action, c]));
const ON_WORDS = new Set(["OPENED", "LOCKED", "ON", "DEPLOYED", "ACTIVE"]);

/** A readable name for any action id, for actions without a hand-made button. */
export function prettyAction(a) {
  return a.replace(/^v_|^pc_|^ui_/, "").replace(/_/g, " ").replace(/\bifcs\b/g, "IFCS").replace(/^./, (c) => c.toUpperCase());
}
function iconFor(a) {
  if (KNOWN[a]) return KNOWN[a].icon;
  const rules = [[COMBAT_EMP, "emp"], [COMBAT_QED, "qed"], [/door/, "door"], [/lock/, "lock"], [/light/, "light"], [/landing|gear/, "gear"], [/power/, "power"], [/shield/, "shield"], [/weapon|missile|fire/, "weapon"], [/ping|radar|scan/, "ping"], [/quantum|qdrive|qt/, "engine"], [/thrust|engine/, "engine"], [/mode|cycle/, "cycle"], [/ifcs|flight/, "sliders"], [/hud|ui/, "hud"], [/reset/, "reset"], [/eject|exit/, "deploy"], [/target/, "precision"]];
  return rules.find(([r]) => r.test(a))?.[1] ?? "generic";
}
// Ship combat systems the game may offer (EMP, quantum dampener / interdiction). The list of
// actions comes from the game itself; these are only shown when the game lists them.
const COMBAT_EMP = /(^|_)emp(_|$)|distortion_?pulse/;
const COMBAT_QED = /qed|quantum_?(interdict|damp|enforce|snare|jam)|interdict|snare|q_?damp/;
const SERVICE = /beacon|refuel|service|rescue|distress/;
const EXTRA_GROUPS = [["Combat systems (offered by the game)", (a) => COMBAT_EMP.test(a) || COMBAT_QED.test(a)], ["Service and refuel (offered by the game)", (a) => SERVICE.test(a)]];
const control = (a) => KNOWN[a] ?? { action: a, name: prettyAction(a), icon: iconFor(a), state: () => "" };

export const defaultLayout = () => DEFAULT_GROUPS.map((g) => ({ title: g.title, items: g.items.map((c) => c.action) }));
const validAction = (a) => typeof a === "string" && /^[a-z0-9_]{1,64}$/.test(a);
export function cleanLayout(l) {
  if (!Array.isArray(l) || !l.length) return defaultLayout();
  return l.slice(0, 20).map((g) => ({ title: String(g?.title ?? "").slice(0, 40), items: (Array.isArray(g?.items) ? g.items : []).filter(validAction).slice(0, 60) }));
}

/**
 * Buttons for the player's control layout, with an edit mode: drag buttons between spots and
 * groups, rename or add groups, remove buttons, add any action the game offers.
 * onChange(layout) is called after each edit (the page saves it).
 */
export class ControlBoard {
  constructor(box, { onChange, compact = false } = {}) {
    this.box = box;
    this.onChange = onChange;
    this.compact = compact;
    this.layout = defaultLayout();
    this.available = new Set();
    this.allActions = [];
    this.vehicle = null;
    this.frame = null;
    this.editing = false;
    box.classList.add("ctl-board");
    box.addEventListener("pointerdown", (e) => this.dragStart(e));
  }

  setLayout(l) { this.layout = cleanLayout(l); this.build(); }
  setActions(list) {
    this.allActions = list.map((a) => a.action_name).filter(validAction).sort();
    this.available = new Set(this.allActions);
    const extras = this.combatExtras().join(",");
    if (extras !== this.shownExtras) { this.shownExtras = extras; this.build(); return; }
    this.render();
  }
  /** EMP, quantum dampener, beacon and refuel actions the game offers that no group holds yet. */
  combatExtras() {
    const placed = new Set(this.layout.flatMap((g) => g.items));
    return this.allActions.filter((a) => EXTRA_GROUPS.some(([, t]) => t(a)) && !placed.has(a));
  }
  setState(vehicle, frame) { this.vehicle = vehicle; this.frame = frame; this.render(); }
  setEditing(on) { this.editing = on; this.build(); }
  changed() { this.onChange?.(this.layout); }

  build() {
    const box = this.box;
    box.replaceChildren();
    box.classList.toggle("editing", this.editing);
    this.layout.forEach((g, gi) => {
      const h = document.createElement("div");
      h.className = "ctl-group tag";
      if (this.editing) {
        h.innerHTML = `<input class="ctl-title" maxlength="40" aria-label="Group name"><button type="button" class="ptool" title="Remove group (its buttons are removed too)">✕</button>`;
        const inp = h.querySelector("input");
        inp.value = g.title;
        inp.addEventListener("change", () => { g.title = inp.value.trim().slice(0, 40); this.changed(); });
        h.querySelector("button").addEventListener("click", () => { this.layout.splice(gi, 1); this.build(); this.changed(); });
      } else {
        h.textContent = g.title;
        if (!g.title) h.classList.add("untitled");
      }
      box.appendChild(h);
      g.items.forEach((a, ii) => box.appendChild(this.button(a, gi, ii)));
      if (this.editing) {
        const add = document.createElement("div");
        add.className = "ctl-add";
        add.dataset.group = gi;
        add.dataset.index = g.items.length;
        add.innerHTML = `<select aria-label="Add a button"><option value="">+ Add a button…</option></select>`;
        const sel = add.querySelector("select");
        const names = [...new Set([...Object.keys(KNOWN), ...this.allActions])].sort((x, y) => control(x).name.localeCompare(control(y).name));
        for (const a of names) sel.appendChild(new Option(`${control(a).name}${this.available.has(a) ? "" : " (not offered now)"}`, a));
        sel.addEventListener("change", () => { if (sel.value) { g.items.push(sel.value); this.build(); this.changed(); } });
        box.appendChild(add);
      }
    });
    // Offered by the game but not placed yet: shown in their own group (add them with Customise).
    const extras = this.editing ? [] : this.combatExtras();
    for (const [title, test] of EXTRA_GROUPS) {
      const list = extras.filter(test);
      if (!list.length) continue;
      const h = document.createElement("div");
      h.className = "ctl-group tag";
      h.textContent = title;
      box.appendChild(h);
      list.forEach((a, ii) => box.appendChild(this.button(a, -1, ii)));
    }
    if (this.editing) {
      const bar = document.createElement("div");
      bar.className = "ctl-editbar";
      bar.innerHTML = `<button type="button" class="btn small" data-do="group">+ New group</button><button type="button" class="btn small" data-do="reset">Reset to standard</button><span class="sub">Drag buttons to move them. Each button still sends one action per press.</span>`;
      bar.addEventListener("click", (e) => {
        const d = e.target.closest("button")?.dataset.do;
        if (d === "group") this.layout.push({ title: "My controls", items: [] });
        else if (d === "reset") this.layout = defaultLayout();
        else return;
        this.build();
        this.changed();
      });
      box.appendChild(bar);
    }
    this.render();
  }

  button(a, gi, ii) {
    const c = control(a);
    const b = document.createElement("button");
    b.className = "ctl";
    b.type = "button";
    b.dataset.action = a;
    b.dataset.group = gi;
    b.dataset.index = ii;
    b.innerHTML = `${icon(c.icon)}<span class="ctl-text"><span class="ctl-name"></span><span class="ctl-state"></span></span>${this.editing ? '<span class="ctl-x" title="Remove this button">✕</span>' : ""}`;
    b.querySelector(".ctl-name").textContent = c.name;
    b.addEventListener("click", (e) => {
      if (this.editing) {
        if (e.target.closest(".ctl-x")) { this.layout[gi].items.splice(ii, 1); this.build(); this.changed(); }
        return;
      }
      this.press(c, b); // a press is the only thing that ever sends an action
    });
    return b;
  }

  async press(c, btn) {
    btn.disabled = true;
    let result;
    try {
      const r = await fetch("/api/action", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ action: c.action }) });
      result = await r.json();
    } catch {
      result = { status: "error", message: "Server not reachable" };
    }
    const words = { ok: "Sent", rate_limited: "Too fast", filtered: "Blocked", map_inactive: "Unavailable", unknown_action: "Not allowed", failed: "Failed", error: "Error" };
    btn.classList.add(result.status === "ok" ? "res-ok" : "res-bad");
    btn.querySelector(".ctl-state").textContent = words[result.status] ?? result.status;
    btn.title = result.message || (result.status === "map_inactive" ? "The game does not offer this right now" : "");
    setTimeout(() => { btn.classList.remove("res-ok", "res-bad"); this.render(); }, 900);
  }

  render() {
    for (const b of this.box.querySelectorAll(".ctl")) {
      if (b.classList.contains("res-ok") || b.classList.contains("res-bad")) continue;
      const c = control(b.dataset.action);
      const has = this.available.has(c.action);
      const st = c.state(this.vehicle, this.frame) ?? "";
      b.querySelector(".ctl-state").textContent = has ? st || "—" : "Unavailable";
      b.classList.toggle("on", ON_WORDS.has(st));
      b.classList.toggle("off", !has);
      b.disabled = !this.editing && !has;
      b.title = this.editing ? "Drag to move" : has ? `Presses ${c.action} once` : "The game doesn't offer this action right now";
    }
  }

  // Edit mode: drag a button onto another button (goes before it) or onto a group's add box (goes last).
  dragStart(e) {
    if (!this.editing || e.button !== 0) return;
    const b = e.target.closest(".ctl");
    if (!b || e.target.closest(".ctl-x")) return;
    e.preventDefault();
    const from = { g: +b.dataset.group, i: +b.dataset.index };
    const r = b.getBoundingClientRect();
    const ghost = b.cloneNode(true);
    ghost.classList.add("ctl-ghost");
    Object.assign(ghost.style, { position: "fixed", left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px`, zIndex: 50, pointerEvents: "none" });
    document.body.appendChild(ghost);
    b.classList.add("ctl-lifted");
    const off = { x: e.clientX - r.left, y: e.clientY - r.top };
    let target = null;
    const move = (ev) => {
      ghost.style.left = `${ev.clientX - off.x}px`;
      ghost.style.top = `${ev.clientY - off.y}px`;
      this.box.querySelectorAll(".drop-before").forEach((n) => n.classList.remove("drop-before"));
      const over = document.elementsFromPoint(ev.clientX, ev.clientY).find((n) => (n.classList?.contains("ctl") && n !== b && !n.classList.contains("ctl-ghost")) || n.classList?.contains("ctl-add"));
      target = over && this.box.contains(over) ? { g: +over.dataset.group, i: +over.dataset.index, el: over } : null;
      target?.el.classList.add("drop-before");
    };
    const up = () => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      ghost.remove();
      b.classList.remove("ctl-lifted");
      if (!target) return this.build();
      const [a] = this.layout[from.g].items.splice(from.i, 1);
      let at = target.i;
      if (target.g === from.g && from.i < at) at -= 1;
      this.layout[target.g].items.splice(at, 0, a);
      this.build();
      this.changed();
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
  }
}
