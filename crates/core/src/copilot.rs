//! The copilot: spoken alerts, voice commands and the local AI.
//!
//! Licence rules this module follows (Star Citizen Developer Terms):
//! * §4: alerts only speak, they never press anything. A voice command is a deliberate input by the
//!   player: one phrase sends at most one documented action, and the reply says what the game
//!   answered. The AI never sends actions and its answers are never parsed for commands.
//! * §5: telemetry stays on the player's own devices. The AI address must be this PC or a private
//!   address on the player's own network; anything that leads to the internet is refused.

use std::{
    collections::HashMap,
    net::IpAddr,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::roleplay::{Ask, Call};

// ---------------------------------------------------------------- settings

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AlertSettings {
    pub combat: bool,
    /// Hull alerts.
    pub ship: bool,
    /// Spoken shield warnings. Under a new name in the file since 0.4.119, when they became
    /// standard: the old "shields" was saved as off for everyone who never touched it.
    #[serde(rename = "shieldAlerts")]
    pub shields: bool,
    pub quantum: bool,
    pub vitals: bool,
    pub contracts: bool,
    /// Cheers when a "kill/eliminate x/y" objective counts up, objectives complete, or money comes in.
    pub cheers: bool,
    /// Pre-flight check on takeoff, and gear left down (flightcheck.rs).
    pub preflight: bool,
    /// After landing: repair, restock and refuel, when the ship needs it (flightcheck.rs).
    pub service: bool,
    pub gforce: bool,
    /// When lag is the server or the connection, not the PC.
    pub lag: bool,
    /// Nothing to breathe outside and oxygen dropping.
    pub helmet: bool,
    /// On foot: whether the air here is safe, when that changes.
    pub air: bool,
    /// The countdown to "cut engines now" at a marker in space (approach.rs).
    pub approach: bool,
    /// High enough over a planet or moon for the quantum drive (jumpheight.rs).
    pub jump_height: bool,
    /// Counts the kills the player calls out while a contract is tracked (kills.rs). Keeps the microphone open,
    /// so it is off until the player wants it.
    pub kill_words: bool,
    /// The player's own wording (messages.rs).
    pub wording: crate::messages::Wording,
    /// The values each alert reacts to (limits.rs).
    pub limits: crate::limits::Limits,
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self { combat: true, ship: true, shields: true, quantum: true, vitals: true, contracts: false, cheers: true, preflight: true, service: true, gforce: true, lag: true, helmet: true, air: true, approach: true, jump_height: true, kill_words: false, wording: Default::default(), limits: Default::default() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CopilotSettings {
    pub alerts: AlertSettings,
    /// Who answers questions: "builtin" (a downloaded model on llama.cpp, see ai.rs) or "ollama".
    pub ai_engine: String,
    /// Built-in: the model, and "cpu" or "gpu".
    pub ai_local: String,
    pub ai_device: String,
    /// Push-to-talk may be a question for the AI, not only a command.
    pub ai_talk: bool,
    /// Ollama's address: this PC or a private address on the player's network.
    pub ai_url: String,
    pub ai_model: String,
    /// Show what was said, word for word, in the voice log and the push-to-talk badge.
    pub voice_show: bool,
    /// What the player says for a kill (kills.rs), and whether that also counts without a tracked contract.
    pub kill_calls: Vec<String>,
    pub kill_always: bool,
    /// Push-to-talk key for voice commands in the desktop app.
    pub voice_key: String,
    /// "neural" (Kokoro, once downloaded) or "windows".
    pub voice_engine: String,
    /// Kokoro voice id, like af_heart or bm_george.
    pub neural_voice: String,
    /// 0.5 to 2.0.
    pub voice_speed: f64,
    /// Voice command recogniser: "builtin" (once downloaded) or "windows".
    pub listen_engine: String,
    /// Which built-in one: an id from listen.rs.
    pub listen_model: String,
    /// Roleplay cards on the overlay (roleplay.rs).
    pub roleplay: crate::roleplay::Settings,
}

impl Default for CopilotSettings {
    fn default() -> Self {
        Self { roleplay: Default::default(), alerts: AlertSettings::default(), ai_engine: "ollama".into(), ai_local: crate::ai::MODELS[0].id.into(), ai_device: "cpu".into(), ai_talk: false, voice_show: true, kill_calls: crate::kills::STANDARD.iter().map(|s| (*s).to_owned()).collect(), kill_always: false, ai_url: "http://127.0.0.1:11434".into(), ai_model: "llama3.2".into(), voice_key: "F9".into(), voice_engine: "neural".into(), neural_voice: "af_heart".into(), voice_speed: 1.0, listen_engine: "builtin".into(), listen_model: crate::listen::MODELS[0].id.into() }
    }
}

// ---------------------------------------------------------------- frame helpers

fn s<'a>(f: &'a Value, p: &str) -> &'a str {
    f.pointer(p).and_then(Value::as_str).unwrap_or("")
}
fn n(f: &Value, p: &str) -> Option<f64> {
    f.pointer(p).and_then(Value::as_f64)
}
fn ratio(f: &Value, gauge: &str) -> Option<f64> {
    let c = n(f, &format!("{gauge}/current"))?;
    let m = n(f, &format!("{gauge}/max")).filter(|m| *m > 0.0)?;
    Some(c / m)
}
fn pct(r: f64) -> String {
    format!("{} percent", (r * 100.0).round())
}
/// "24 decoys and 16 noise left.", over all pods. Empty when the game lists none for this seat.
fn countermeasures(f: &Value) -> String {
    let pods = f.pointer("/weapons/countermeasures").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let left = |kind: &str| -> Option<u64> {
        let mut of = pods.iter().filter(|p| s(p, "/type").ends_with(kind)).map(|p| p["amount"].as_u64().unwrap_or(0)).peekable();
        of.peek()?;
        Some(of.sum())
    };
    let say = |n: u64, one: &str, many: &str| match n {
        0 => format!("no {many}"),
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    };
    let all = [left("DECOY").map(|n| (n, say(n, "decoy", "decoys"))), left("NOISE").map(|n| (n, say(n, "noise", "noise")))];
    let all: Vec<(u64, String)> = all.into_iter().flatten().collect();
    if all.is_empty() {
        return String::new();
    }
    if all.len() > 1 && all.iter().all(|(n, _)| *n == 0) {
        return "No countermeasures left.".into();
    }
    let t = format!("{} left.", all.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join(" and "));
    // A sentence of its own: "no decoys ..." starts with a capital.
    t.strip_prefix("no ").map(|r| format!("No {r}")).unwrap_or(t)
}
fn face_names(count: usize) -> &'static [&'static str] {
    match count {
        4 => &["Front", "Back", "Left", "Right"],
        2 => &["Front", "Back"],
        _ => &["Shield"],
    }
}
/// The most specific named place: the last entry of the location hierarchy.
pub fn place(f: &Value) -> String {
    f.pointer("/actor/state/location/hierarchy").and_then(Value::as_array).and_then(|h| h.last()).map(|l| s(l, "/display_name").to_owned()).unwrap_or_default()
}
pub fn duration_words(secs: f64) -> String {
    if secs >= 3600.0 {
        return crate::nav::time_words(secs);
    }
    let secs = secs.max(0.0).round() as u64;
    let (m, s) = (secs / 60, secs % 60);
    match (m, s) {
        (0, s) => format!("{s} seconds"),
        (m, 0) => format!("{m} minute{}", if m == 1 { "" } else { "s" }),
        (m, s) => format!("{m} minute{} {s} seconds", if m == 1 { "" } else { "s" }),
    }
}
fn warn(state: &str) -> bool {
    state.contains("MINOR") || state.contains("MAJOR")
}

// ---------------------------------------------------------------- alerts

const SHIELD_KEYS: &[&str] = &["shields_down", "shields_low", "face0", "face1", "face2", "face3", "shield_gone0", "shield_gone1", "shield_gone2", "shield_gone3"];

/// Spoken alerts from what the frames show. Each alert fires when its condition starts, and
/// again only after it has cleared (with some margin) or after its cooldown.
#[derive(Default)]
pub struct Alerts {
    on: HashMap<String, bool>,
    last_said: HashMap<String, Instant>,
    qt_dest: String,
    qt_30s_said: bool,
    objective: String,
    primed: bool,
    /// Kill-like objective seen last: (text without its counter, done, of).
    tally: Option<(String, u32, u32)>,
    kills: u32,
    objectives_done: Option<(String, u32)>,
    /// Since the last word about objectives, and since the last one about contracts.
    objectives: Tally,
    contracts: Tally,
    balance: Option<i64>,
    /// Health on foot over the last second, and shield faces over the last two: who is being hit where.
    hp: Vec<(Instant, f64)>,
    faces: Vec<(Instant, Vec<f64>)>,
    last_hit: Option<Instant>,
    /// Lowest health of this fight, and when it was last falling.
    lowest: Option<(f64, Instant)>,
    heal_due: bool,
    /// When the player called out a kill, and when the game's own count was cheered: one kill, one cheer.
    called: Option<Instant>,
    cheered: Option<Instant>,
    /// A shield warning was spoken and the shields aren't back up yet.
    shields_hurt: bool,
}

/// Finished objectives (or contracts) that weren't reported yet, and since when they are counted.
#[derive(Default)]
struct Tally {
    objectives: u32,
    contracts: u32,
    since: Option<Instant>,
}

impl Tally {
    /// Reads "3 objectives", "2 contracts" and "12 minutes", and starts over.
    fn take(&mut self, now: Instant) -> [String; 3] {
        let many = |n: u32, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let t = std::mem::replace(self, Tally { since: Some(now), ..Default::default() });
        [many(t.objectives, "objective"), many(t.contracts, "contract"), about_time(t.since.map_or(0.0, |s| now.duration_since(s).as_secs_f64()))]
    }
}

/// "40 seconds", "12 minutes", "1 hour 5 minutes".
pub fn about_time(secs: f64) -> String {
    let m = (secs / 60.0).round() as u64;
    let many = |n: u64, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    match (m / 60, m % 60) {
        _ if secs < 90.0 => many(secs.max(1.0).round() as u64, "second"),
        (0, m) => many(m, "minute"),
        (h, 0) => many(h, "hour"),
        (h, m) => format!("{} {}", many(h, "hour"), many(m, "minute")),
    }
}

/// The game's count and the player's call for the same kill come this close together.
const SAME_KILL: Duration = Duration::from_secs(8);

const KILL_WORDS: &[&str] = &["kill", "eliminat", "defeat", "destroy", "neutraliz", "neutralis", "take down", "hostile", "enem", "target", "pirate", "outlaw", "bounty"];

/// "Eliminate 3/5 hostiles" -> ("eliminate # hostiles", 3, 5), for objectives that count kills.
pub fn kill_counter(text: &str) -> Option<(String, u32, u32)> {
    let low = text.to_lowercase();
    if !KILL_WORDS.iter().any(|w| low.contains(w)) {
        return None;
    }
    let b = low.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let a0 = i;
            while i < b.len() && b[i].is_ascii_digit() { i += 1; }
            let a1 = i;
            let mut j = i;
            while j < b.len() && b[j] == b' ' { j += 1; }
            if j < b.len() && b[j] == b'/' {
                j += 1;
                while j < b.len() && b[j] == b' ' { j += 1; }
                let c0 = j;
                while j < b.len() && b[j].is_ascii_digit() { j += 1; }
                if j > c0 {
                    let done = low[a0..a1].parse().ok()?;
                    let of = low[c0..j].parse().ok()?;
                    return Some((format!("{}#{}", &low[..a0], &low[j..]), done, of));
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

impl Alerts {
    /// Shields: a side low or down, all of them low or down, and back up. One line at a time: what
    /// has to wait is said later if it is still true.
    fn shields(&mut self, v: &Value, cfg: &AlertSettings, w: &crate::messages::Wording, out: &mut Vec<String>, first: bool, now: Instant) {
        const DOWN: f64 = 0.02;
        let lim = &cfg.limits;
        let vals: Vec<f64> = v.pointer("/shields/faces").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
        // Switched off on purpose (generators off, or NAV mode) is not news, and neither is charging
        // back up after that: everything counts as said until it has recovered.
        let off = v.pointer("/power/shield_generators").and_then(Value::as_bool) == Some(false)
            || s(v, "/master_mode/mode") == "VEHICLE_MASTER_MODE_NAVIGATION";
        if vals.is_empty() || off || first {
            self.shields_known();
        }
        if off && !vals.is_empty() && vals.iter().all(|x| *x > 0.8) {
            // Charged anyway: a hit right after counts.
            for key in SHIELD_KEYS {
                self.on.insert((*key).to_owned(), false);
            }
        }
        if vals.is_empty() || off {
            return;
        }
        let (low, all_low) = (lim.share("shield_low"), lim.share("shields_low"));
        // Good again a bit above the limit, so that it doesn't flip back and forth.
        let clear = |low: f64, more: f64| (low + more).min(0.99);
        let back = lim.share("shield_back").max(low + 0.05).max(all_low + 0.05).min(0.99);
        let level = vals.iter().sum::<f64>() / vals.len() as f64;
        let names = face_names(vals.len());
        let name = |i: usize| names.get(i).copied().filter(|n| *n != "Shield").unwrap_or("Your");
        let before = out.len();
        let all_down = vals.iter().all(|x| *x < DOWN);
        if self.edge("shields_down", all_down, vals.iter().any(|x| *x > 0.15)) {
            w.say(out, "shields_down", &[]);
        }
        if all_down {
            // Said in one line: the sides aren't news on top of it.
            for key in SHIELD_KEYS {
                self.on.insert((*key).to_owned(), true);
            }
        }
        for (i, x) in vals.iter().enumerate() {
            if self.edge(&format!("shield_gone{i}"), *x < DOWN, *x > 0.15) {
                self.on.insert(format!("face{i}"), true);
                w.say(out, "shield_down", &[("side", name(i))]);
            }
        }
        // The rest waits a little after any other shield line. Weakest side first.
        let ready = |a: &Self, out: &Vec<String>| out.len() == before && a.last_said.get("shields").is_none_or(|t| now.duration_since(*t) >= lim.time("shield_gap"));
        let mut order: Vec<usize> = (0..vals.len()).collect();
        order.sort_by(|a, b| vals[*a].total_cmp(&vals[*b]));
        for i in order {
            let x = vals[i];
            let may = ready(self, out);
            if self.edge(&format!("face{i}"), x < low && may, x > clear(low, 0.15)) {
                w.say(out, "shield_low", &[("side", name(i)), ("shield", &pct(x))]);
            }
        }
        let may = ready(self, out);
        if vals.len() > 1 && self.edge("shields_low", level < all_low && may, level > clear(all_low, 0.15)) {
            w.say(out, "shields_low", &[("shield", &pct(level))]);
        }
        if out.len() > before {
            self.shields_hurt = true;
            self.last_said.insert("shields".into(), now);
        } else if self.shields_hurt && vals.iter().all(|x| *x >= back) {
            self.shields_hurt = false;
            w.say(out, "shields_back", &[]);
        }
    }

    /// Nothing about the shields is news until they have charged up.
    fn shields_known(&mut self) {
        self.shields_hurt = false;
        for key in SHIELD_KEYS {
            self.on.insert((*key).to_owned(), true);
        }
    }

    /// Hysteresis: `bad` turns the alert on, `good` clears it. Returns true when it just turned on.
    fn edge(&mut self, key: &str, bad: bool, good: bool) -> bool {
        let was = self.on.get(key).copied().unwrap_or(false);
        let now = if bad { true } else if good { false } else { was };
        self.on.insert(key.to_owned(), now);
        now && !was
    }

    /// The player called out a kill. False: the game's count of it was cheered just now.
    pub fn kill_called(&mut self, now: Instant) -> bool {
        self.called = Some(now);
        self.cheered.is_none_or(|t| now.duration_since(t) >= SAME_KILL)
    }

    /// Notes a hit. True only for the first one after a calm: in the middle of a fight it stays quiet.
    fn hit_after_calm(&mut self, calm: Duration, now: Instant) -> bool {
        let calm = self.last_hit.is_none_or(|t| now.duration_since(t) >= calm);
        self.last_hit = Some(now);
        self.heal_due = true;
        calm
    }

    fn cooled(&mut self, key: &str, gap: Duration, now: Instant) -> bool {
        match self.last_said.get(key) {
            Some(t) if now.duration_since(*t) < gap => false,
            _ => {
                self.last_said.insert(key.to_owned(), now);
                true
            }
        }
    }

    pub fn absorb(&mut self, f: &Value, cfg: &AlertSettings, now: Instant) -> Vec<String> {
        let mut out = Vec::new();
        let (w, lim) = (&cfg.wording, &cfg.limits);
        let calm = lim.time("hit_calm");
        // Good again a bit above the limit, so that it doesn't flip back and forth.
        let clear = |low: f64, more: f64| (low + more).min(0.99);
        let first = !self.primed;
        self.primed = true;

        // Events: downed, death
        for e in f.pointer("/events/events").and_then(Value::as_array).into_iter().flatten() {
            match s(e, "/type") {
                "GAME_EVENT_TYPE_ACTOR_DOWNED" if cfg.vitals => w.say(&mut out, "downed", &[]),
                "GAME_EVENT_TYPE_ACTOR_RESPAWN" if cfg.vitals => w.say(&mut out, "respawn", &[]),
                _ => {}
            }
        }

        let v = f.pointer("/vehicle/state");
        // On foot the game has no "hit" light: health lost at once (not slow bleeding) is a hit.
        // It never says who or what did it.
        let hp = ratio(f, "/actor/vitals/health").filter(|h| *h > 0.0 && v.is_none());
        if let Some(h) = hp {
            self.hp.retain(|(t, _)| now.duration_since(*t) <= Duration::from_secs(1));
            let top = self.hp.iter().map(|x| x.1).fold(h, f64::max);
            self.hp.push((now, h));
            if top - h >= 0.04 && self.hit_after_calm(calm, now) && cfg.combat {
                w.say(&mut out, "hit_foot", &[("health", &pct(h))]);
            }
        } else {
            self.hp.clear();
        }
        // When it's over (health steady and no hits for a while) and nothing is healing yet: say so, once.
        match ratio(f, "/actor/vitals/health").filter(|h| *h > 0.0) {
            Some(h) => {
                let low = self.lowest.map_or(h, |(l, _)| l);
                if self.lowest.is_none() || h < low - 0.004 {
                    self.lowest = Some((h, now));
                }
                let (low, since) = self.lowest.unwrap();
                let quiet = |t: Instant| now.duration_since(t) >= lim.time("heal_after");
                if self.heal_due && quiet(since) && self.last_hit.is_none_or(quiet) {
                    self.heal_due = false;
                    if cfg.vitals && h < lim.share("heal_under") && h <= low + 0.02 {
                        w.say(&mut out, "heal", &[("health", &pct(h))]);
                    }
                }
                // Healed: the next wound counts from here.
                if h > low + 0.05 {
                    self.lowest = Some((h, now));
                }
            }
            None => {
                self.lowest = None;
                self.heal_due = false;
            }
        }
        if v.is_none() {
            self.shields_known();
        }
        if let Some(v) = v {
            {
                // Which side: the shield face that lost most in the last two seconds.
                let faces: Vec<f64> = v.pointer("/shields/faces").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
                self.faces.retain(|(t, l)| now.duration_since(*t) <= Duration::from_secs(2) && l.len() == faces.len());
                let hit = s(v, "/annunciators/hit");
                if warn(hit) && self.hit_after_calm(calm, now) && cfg.combat {
                    let side = self.faces.first().and_then(|(_, old)| {
                        let (i, lost) = old.iter().zip(&faces).map(|(a, b)| a - b).enumerate().max_by(|a, b| a.1.total_cmp(&b.1))?;
                        (faces.len() > 1 && lost >= 0.03).then(|| face_names(faces.len())[i])
                    });
                    match side {
                        Some("Back") => w.say(&mut out, "fire_side", &[("side", "behind")]),
                        Some(x) => w.say(&mut out, "fire_side", &[("side", &format!("the {}", x.to_lowercase()))]),
                        None => w.say(&mut out, "fire", &[]),
                    }
                }
                self.faces.push((now, faces));
            }
            if cfg.combat {
                let misl = s(v, "/annunciators/misl");
                if self.edge("misl", warn(misl), !warn(misl)) && self.cooled("misl", lim.time("missile_gap"), now) {
                    w.say(&mut out, "missile", &[("countermeasures", &countermeasures(f))]);
                }
            }
            if !cfg.shields {
                self.shields_known();
            } else {
                self.shields(v, cfg, w, &mut out, first, now);
            }
            if cfg.ship {
                if let Some(h) = n(v, "/health") {
                    let (low, crit) = (lim.share("hull_low"), lim.share("hull_critical"));
                    if self.edge("hull_crit", h < crit, h > clear(crit, 0.1)) {
                        w.say(&mut out, "hull_critical", &[("hull", &pct(h))]);
                    } else if self.edge("hull_low", h < low, h > clear(low, 0.1)) {
                        w.say(&mut out, "hull_low", &[("hull", &pct(h))]);
                    }
                }
            }
            if cfg.quantum {
                let qt = s(v, "/quantum_travel/state");
                let dest = s(v, "/quantum_travel/destination/display_name").to_owned();
                if qt == "QUANTUM_TRAVEL_STATE_TRAVELING" {
                    if self.qt_dest.is_empty() {
                        self.qt_dest = if dest.is_empty() { "destination".into() } else { dest };
                        self.qt_30s_said = false;
                        match n(v, "/quantum_travel/eta_seconds") {
                            Some(eta) => w.say(&mut out, "quantum_start", &[("place", &self.qt_dest), ("time", &duration_words(eta))]),
                            None => w.say(&mut out, "quantum_start_no_time", &[("place", &self.qt_dest)]),
                        }
                    } else if let Some(eta) = n(v, "/quantum_travel/eta_seconds").filter(|e| !self.qt_30s_said && *e <= lim.get("quantum_soon") && *e > 5.0) {
                        self.qt_30s_said = true;
                        w.say(&mut out, "quantum_soon", &[("time", &duration_words(eta))]);
                    }
                } else if !self.qt_dest.is_empty() {
                    w.say(&mut out, "quantum_end", &[("place", &std::mem::take(&mut self.qt_dest))]);
                }
            }
        } else {
            self.qt_dest.clear();
        }

        if cfg.vitals {
            for (key, gauge, more, id) in [
                ("oxygen", "/actor/vitals/oxygen", 0.2, "oxygen_low"),
                ("health", "/actor/vitals/health", 0.2, "health_low"),
                ("food", "/actor/vitals/hunger", 0.15, "food_low"),
                ("water", "/actor/vitals/thirst", 0.15, "water_low"),
            ] {
                if let Some(r) = ratio(f, gauge) {
                    let low = lim.share(id);
                    if self.edge(key, r < low, r > clear(low, more)) {
                        w.say(&mut out, id, &[]);
                    }
                }
            }
        }

        if cfg.cheers {
            // Objective details come once per contract revision; other frames leave them out.
            if let Some(d) = f.pointer("/actor/state/tracked_contract/details") {
                let id = format!("{}|{}", s(d, "/contract_id"), s(d, "/title"));
                let obj = s(d, "/current_objective/text");
                if let Some((stem, done, of)) = kill_counter(obj) {
                    if let Some((ls, ld, _)) = &self.tally {
                        if *ls == stem && done > *ld && !first {
                            self.kills += done - ld;
                            let all = done == of;
                            if all || self.kills >= lim.count("kills") {
                                self.kills = 0;
                                let praised = self.called.is_some_and(|t| now.duration_since(t) < SAME_KILL);
                                self.cheered = Some(now);
                                if all || !praised {
                                w.say(&mut out, if all { "kill_all" } else { "kill" }, &[("done", &done.to_string()), ("total", &of.to_string())]);
                                }
                            }
                        }
                    }
                    self.tally = Some((stem, done, of));
                }
                let completed = d.pointer("/objectives_completed").and_then(Value::as_u64).unwrap_or(0) as u32;
                let before = self.objectives_done.take().filter(|(old, _)| *old == id).map(|(_, n)| n);
                if before.is_none() {
                    // A new contract. With nothing waiting to be told, the time counts from here.
                    for t in [&mut self.objectives, &mut self.contracts] {
                        if t.objectives == 0 {
                            t.since = Some(now);
                        }
                    }
                }
                if let Some(n) = before.map(|b| completed.saturating_sub(b)).filter(|n| *n > 0 && !first) {
                    self.objectives.objectives += n;
                    self.contracts.objectives += n;
                    let total = d.pointer("/objectives_total").and_then(Value::as_u64).unwrap_or(0) as u32;
                    let done = total > 0 && completed >= total;
                    self.contracts.contracts += done as u32;
                    if done && self.contracts.contracts >= lim.count("contracts") {
                        let one = self.contracts.contracts == 1;
                        let [objectives, contracts, time] = self.contracts.take(now);
                        // That told of these objectives too.
                        self.objectives.take(now);
                        w.say(&mut out, if one { "contract_done" } else { "contracts_done" }, &[("contracts", &contracts), ("objectives", &objectives), ("time", &time)]);
                    } else if self.objectives.objectives >= lim.count("objectives") {
                        let [objectives, _, time] = self.objectives.take(now);
                        w.say(&mut out, "objective_done", &[("objectives", &objectives), ("time", &time), ("done", &completed.to_string()), ("total", &total.to_string())]);
                    }
                }
                self.objectives_done = Some((id, completed));
            }
            let wait = lim.time("objectives_time");
            if !wait.is_zero() && self.objectives.objectives > 0 && self.objectives.since.is_some_and(|t| now.duration_since(t) >= wait) {
                let (done, total) = (self.objectives_done.as_ref().map_or(0, |o| o.1).to_string(), String::new());
                let [objectives, _, time] = self.objectives.take(now);
                w.say(&mut out, "objective_done", &[("objectives", &objectives), ("time", &time), ("done", &done), ("total", &total)]);
            }
            if let Some(b) = f.pointer("/actor/state/uec_balance").and_then(Value::as_i64) {
                if let Some(old) = self.balance {
                    // Payouts only (contract rewards, sales); spending is not mentioned.
                    if (b - old) as f64 >= lim.get("payment") && !first {
                        w.say(&mut out, "payment", &[("amount", &(b - old).to_string())]);
                    }
                }
                self.balance = Some(b);
            }
        }

        if cfg.contracts {
            let obj = s(f, "/actor/state/tracked_contract/details/current_objective/text").to_owned();
            if !obj.is_empty() && obj != self.objective {
                if !self.objective.is_empty() {
                    w.say(&mut out, "objective_new", &[("objective", &obj)]);
                }
                self.objective = obj;
            }
        }
        out
    }
}

// ---------------------------------------------------------------- voice commands

/// What a phrase does. `want` is the state the phrase asks for, when it names one ("gear down").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Action { action: &'static str, label: &'static str, want: Option<bool> },
    Query(Query),
    /// Location bookmarks (nav.rs): reads the clipboard after /showlocation; never a game action.
    Nav(NavCmd),
    /// Saves the black box's last minute.
    Replay,
    /// A roleplay card on the overlay (roleplay.rs): only shows words.
    Radio(crate::roleplay::Ask),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavCmd {
    /// Save a bookmark of this kind (see nav::KINDS).
    Save(&'static str),
    Update,
    /// Work out how the planet you're on turns (three fixes standing still).
    Calibrate,
    Next,
    Previous,
    /// The multi-stop trip (nav/trip.rs): only moves the app's own waypoint.
    /// The ground where the player is, is water (nav/heights.rs); in flight more of it until the ground rises.
    Water,
    FillStop,
    /// It isn't water: land for some way, or a small island.
    Land,
    Island,
    /// The water's edge, with the water ahead of the ship.
    Beach,
    /// What the ground is like at a mission's objective (nav/objective.rs).
    Terrain(&'static str),
    /// The base the player is at is here, not where its spot is.
    BaseHere,
    /// A waypoint for a marker of the game, by flying straight at it.
    Marker,
    /// The list of marks over the game (nav/quick.rs).
    Marks,
    UndoMark,
    /// Points and numbers of the mapper game (mapper.rs).
    Mapping,
    TripStart,
    TripEnd,
    StopNext,
    /// Learn again which way the ship points in space (nav/aim.rs).
    Aim,
    StopPrevious,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query {
    Status,
    Shields,
    Eta,
    Vitals,
    Fuel,
    Location,
    Objective,
    /// Can I breathe here?
    Air,
}

const fn act(action: &'static str, label: &'static str, want: Option<bool>) -> Command {
    Command::Action { action, label, want }
}

/// Every phrase the copilot understands. Kept to a fixed list so speech recognition can match it
/// exactly; one phrase is one documented action at most.
pub const PHRASES: &[(&str, Command)] = &[
    ("save the last minute", Command::Replay),
    ("landing gear", act("v_toggle_landing_system", "Landing gear", None)),
    ("gear down", act("v_toggle_landing_system", "Landing gear", Some(true))),
    ("gear up", act("v_toggle_landing_system", "Landing gear", Some(false))),
    ("lights", act("v_lights", "Lights", None)),
    ("lights on", act("v_lights", "Lights", Some(true))),
    ("lights off", act("v_lights", "Lights", Some(false))),
    ("doors", act("v_toggle_all_doors", "Doors", None)),
    ("open doors", act("v_toggle_all_doors", "Doors", Some(true))),
    ("close doors", act("v_toggle_all_doors", "Doors", Some(false))),
    ("lock doors", act("v_toggle_all_doorlocks", "Door locks", Some(true))),
    ("unlock doors", act("v_toggle_all_doorlocks", "Door locks", Some(false))),
    ("toggle power", act("v_power_toggle", "Ship power", None)),
    ("engine power", act("v_power_toggle_thrusters", "Engine power", None)),
    ("engines on", act("v_power_toggle_thrusters", "Engine power", Some(true))),
    ("engines off", act("v_power_toggle_thrusters", "Engine power", Some(false))),
    ("shield power", act("v_power_toggle_shields", "Shield power", None)),
    ("weapon power", act("v_power_toggle_weapons", "Weapon power", None)),
    ("scm mode", act("v_master_mode_set_scm", "SCM mode", Some(true))),
    ("stealth mode", act("v_master_mode_set_stealth", "Stealth mode", Some(true))),
    ("vtol", act("v_vtol_toggle", "VTOL", None)),
    ("night vision", act("v_light_amplification_toggle", "Night vision", None)),
    ("radar ping", act("v_invoke_ping", "Radar ping", None)),
    ("ping", act("v_invoke_ping", "Radar ping", None)),
    ("next operator mode", act("v_operator_mode_cycle_forward", "Operator mode", None)),
    ("decoupled mode", act("v_ifcs_vector_decoupling_toggle", "Decoupled mode", None)),
    ("cruise control", act("v_ifcs_throttle_swap_mode", "Cruise control", None)),
    ("speed limiter", act("v_ifcs_speed_limiter_toggle", "Speed limiter", None)),
    ("g safe", act("v_ifcs_toggle_gforce_safety", "G-Safe", None)),
    ("gravity compensation", act("v_ifcs_gravity_compensation_toggle", "Gravity compensation", None)),
    ("proximity assist", act("v_ifcs_proximity_assist_toggle", "Proximity assist", None)),
    ("stability assist", act("v_ifcs_stability_toggle", "Stability assist", None)),
    ("precision mode", act("v_ifcs_toggle_esp", "Precision mode", None)),
    ("reset g meter", act("v_ifcs_reset_gmeter_max", "G-meter reset", None)),
    ("gimbals", act("v_weapon_gimbals_state_toggle", "Gimbals", None)),
    ("staggered fire", act("v_weapon_staggered_fire_toggle", "Staggered fire", None)),
    ("status report", Command::Query(Query::Status)),
    ("ship status", Command::Query(Query::Status)),
    ("shield status", Command::Query(Query::Shields)),
    ("time to arrival", Command::Query(Query::Eta)),
    ("eta", Command::Query(Query::Eta)),
    ("vitals", Command::Query(Query::Vitals)),
    ("how am i", Command::Query(Query::Vitals)),
    ("fuel", Command::Query(Query::Fuel)),
    ("fuel status", Command::Query(Query::Fuel)),
    ("where am i", Command::Query(Query::Location)),
    ("atmosphere", Command::Query(Query::Air)),
    ("can i breathe", Command::Query(Query::Air)),
    ("save location", Command::Nav(NavCmd::Save("place"))),
    ("bookmark location", Command::Nav(NavCmd::Save("place"))),
    ("save quantum destination", Command::Nav(NavCmd::Save("jump"))),
    ("save jump point", Command::Nav(NavCmd::Save("jump"))),
    ("save cave", Command::Nav(NavCmd::Save("cave"))),
    ("save mining spot", Command::Nav(NavCmd::Save("mining"))),
    ("save station", Command::Nav(NavCmd::Save("station"))),
    ("save asteroid station", Command::Nav(NavCmd::Save("rockstation"))),
    ("save asteroid area", Command::Nav(NavCmd::Save("asteroids"))),
    ("save asteroids", Command::Nav(NavCmd::Save("asteroids"))),
    ("save nebula", Command::Nav(NavCmd::Save("nebula"))),
    ("save planet", Command::Nav(NavCmd::Save("planet"))),
    ("save moon", Command::Nav(NavCmd::Save("moon"))),
    ("save city", Command::Nav(NavCmd::Save("city"))),
    ("save wreck", Command::Nav(NavCmd::Save("wreck"))),
    ("save ore", Command::Nav(NavCmd::Save("mining"))),
    ("save base", Command::Nav(NavCmd::Save("base"))),
    ("save camp", Command::Nav(NavCmd::Save("camp"))),
    ("save secret location", Command::Nav(NavCmd::Save("secret"))),
    ("save secret", Command::Nav(NavCmd::Save("secret"))),
    ("save favourite", Command::Nav(NavCmd::Save("favourite"))),
    ("save favorite", Command::Nav(NavCmd::Save("favourite"))),
    ("save enemy location", Command::Nav(NavCmd::Save("enemy"))),
    ("save enemy", Command::Nav(NavCmd::Save("enemy"))),
    ("save mission objective", Command::Nav(NavCmd::Save("mission"))),
    ("save space marker", Command::Nav(NavCmd::Save("space"))),
    ("save marker in space", Command::Nav(NavCmd::Save("space"))),
    ("location update", Command::Nav(NavCmd::Update)),
    ("update position", Command::Nav(NavCmd::Update)),
    ("where is my waypoint", Command::Nav(NavCmd::Update)),
    ("next waypoint", Command::Nav(NavCmd::Next)),
    ("terrain water", Command::Nav(NavCmd::Terrain("water"))),
    ("terrain beach", Command::Nav(NavCmd::Terrain("beach"))),
    ("terrain sand", Command::Nav(NavCmd::Terrain("sand"))),
    ("terrain rock", Command::Nav(NavCmd::Terrain("rock"))),
    ("terrain grass", Command::Nav(NavCmd::Terrain("grass"))),
    ("terrain forest", Command::Nav(NavCmd::Terrain("forest"))),
    ("terrain snow", Command::Nav(NavCmd::Terrain("snow"))),
    ("terrain cave", Command::Nav(NavCmd::Terrain("cave"))),
    ("this is water", Command::Nav(NavCmd::Water)),
    ("water here", Command::Nav(NavCmd::Water)),
    ("water below", Command::Nav(NavCmd::Water)),
    ("fill with water", Command::Nav(NavCmd::Water)),
    ("stop filling", Command::Nav(NavCmd::FillStop)),
    ("land below", Command::Nav(NavCmd::Land)),
    ("solid ground", Command::Nav(NavCmd::Land)),
    ("no water", Command::Nav(NavCmd::Land)),
    ("no water below", Command::Nav(NavCmd::Land)),
    ("no water here", Command::Nav(NavCmd::Land)),
    ("this is not water", Command::Nav(NavCmd::Land)),
    ("this is a beach", Command::Nav(NavCmd::Beach)),
    ("map terrain", Command::Nav(NavCmd::Marks)),
    ("map the terrain", Command::Nav(NavCmd::Marks)),
    ("map space", Command::Nav(NavCmd::Marks)),
    ("mapping status", Command::Nav(NavCmd::Mapping)),
    ("mapping score", Command::Nav(NavCmd::Mapping)),
    ("how much have i mapped", Command::Nav(NavCmd::Mapping)),
    ("undo mark", Command::Nav(NavCmd::UndoMark)),
    ("find the marker", Command::Nav(NavCmd::Marker)),
    ("find my objective", Command::Nav(NavCmd::Marker)),
    ("base is here", Command::Nav(NavCmd::BaseHere)),
    ("move base here", Command::Nav(NavCmd::BaseHere)),
    ("undo last mark", Command::Nav(NavCmd::UndoMark)),
    ("island below", Command::Nav(NavCmd::Island)),
    ("this is an island", Command::Nav(NavCmd::Island)),
    ("calibrate planet", Command::Nav(NavCmd::Calibrate)),
    ("previous waypoint", Command::Nav(NavCmd::Previous)),
    ("start trip", Command::Nav(NavCmd::TripStart)),
    ("end trip", Command::Nav(NavCmd::TripEnd)),
    ("find my direction", Command::Nav(NavCmd::Aim)),
    ("calibrate direction", Command::Nav(NavCmd::Aim)),
    ("next stop", Command::Nav(NavCmd::StopNext)),
    ("previous stop", Command::Nav(NavCmd::StopPrevious)),
    ("report card", Command::Radio(Ask::Card(Call::Report))),
    ("support card", Command::Radio(Ask::Card(Call::Support))),
    ("order card", Command::Radio(Ask::Card(Call::Order))),
    ("small talk card", Command::Radio(Ask::Card(Call::Chat))),
    ("another line", Command::Radio(Ask::Another)),
    ("close card", Command::Radio(Ask::Close)),
    ("send card", Command::Radio(Ask::Send)),
    ("objective", Command::Query(Query::Objective)),
    ("current objective", Command::Query(Query::Objective)),
];

/// Lower case, letters and digits only, without a leading wake word or "please".
pub fn normalize(text: &str) -> String {
    let cleaned: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let mut words: Vec<&str> = cleaned.split_whitespace().collect();
    while let Some(w) = words.first() {
        if matches!(*w, "copilot" | "computer" | "please" | "ok" | "okay" | "hey") {
            words.remove(0);
        } else {
            break;
        }
    }
    while words.last() == Some(&"please") {
        words.pop();
    }
    words.join(" ").replace("g-safe", "g safe").replace("e t a", "eta")
}

pub fn parse(text: &str) -> Option<Command> {
    let t = normalize(text);
    PHRASES.iter().find(|(p, _)| *p == t).map(|(_, c)| *c)
}

/// The current on/off state an action controls, when the frame shows it.
pub fn current_state(action: &str, f: &Value) -> Option<bool> {
    let v = f.pointer("/vehicle/state")?;
    let dep = |p: &str| match s(v, p) {
        x if x.ends_with("DEPLOYED") => Some(true),
        x if x.ends_with("RETRACTED") => Some(false),
        _ => None,
    };
    // A flight setting is a plain yes or no, or tells which it is and whether it is available.
    let set = |k: &str| {
        let x = v.pointer("/flight/settings")?.get(k)?;
        x.as_bool().or_else(|| if x.get("available").and_then(Value::as_bool) == Some(false) { None } else { x.get("active")?.as_bool() })
    };
    match action {
        "v_toggle_landing_system" => dep("/flight/state/gear"),
        "v_vtol_toggle" => dep("/flight/state/vtol"),
        "v_lights" => v.get("lights_enabled").and_then(Value::as_bool),
        "v_toggle_all_doors" => match s(v, "/doors/open_state") {
            "DOOR_OPEN_STATE_OPENED" => Some(true),
            "DOOR_OPEN_STATE_CLOSED" => Some(false),
            _ => None,
        },
        "v_toggle_all_doorlocks" => match s(v, "/doors/lock_state") {
            "DOOR_LOCK_STATE_LOCKED" => Some(true),
            "DOOR_LOCK_STATE_UNLOCKED" => Some(false),
            _ => None,
        },
        "v_master_mode_set_scm" => Some(s(v, "/master_mode/mode") == "VEHICLE_MASTER_MODE_SCM"),
        "v_master_mode_set_stealth" => Some(s(v, "/master_mode/mode") == "VEHICLE_MASTER_MODE_STEALTH"),
        // All parts on or all off; anything between isn't a clear state.
        "v_power_toggle" => {
            let parts: Vec<bool> = v.get("power")?.as_object()?.values().filter_map(Value::as_bool).collect();
            let first = *parts.first()?;
            parts.iter().all(|p| *p == first).then_some(first)
        }
        "v_light_amplification_toggle" => v.pointer("/flight/settings/flight_light_amplification").and_then(Value::as_bool),
        "v_ifcs_vector_decoupling_toggle" => set("ifcs_coupled").map(|on| !on),
        "v_ifcs_throttle_swap_mode" => set("ifcs_cruise_mode"),
        "v_ifcs_speed_limiter_toggle" => set("ifcs_speed_limiter"),
        "v_ifcs_toggle_gforce_safety" => set("ifcs_g_safe"),
        "v_ifcs_gravity_compensation_toggle" => set("ifcs_gravity_compensation"),
        "v_ifcs_proximity_assist_toggle" => set("ifcs_proximity_assist"),
        "v_ifcs_stability_toggle" => set("ifcs_stability"),
        "v_ifcs_toggle_esp" => set("ifcs_esp"),
        "v_weapon_gimbals_state_toggle" => f.pointer("/weapons/settings/gimbals_locked").and_then(Value::as_bool),
        "v_weapon_staggered_fire_toggle" => f.pointer("/weapons/settings/staggered_fire").and_then(Value::as_bool),
        "v_power_toggle_thrusters" => v.pointer("/power/engines").and_then(Value::as_bool),
        "v_power_toggle_shields" => v.pointer("/power/shield_generators").and_then(Value::as_bool),
        "v_power_toggle_weapons" => v.pointer("/power/weapons").and_then(Value::as_bool),
        _ => None,
    }
}

pub fn state_word(action: &str, on: bool) -> &'static str {
    match (action, on) {
        ("v_toggle_landing_system" | "v_vtol_toggle", true) => "down",
        ("v_toggle_landing_system", false) => "up",
        ("v_vtol_toggle", false) => "off",
        ("v_toggle_all_doors", true) => "open",
        ("v_toggle_all_doors", false) => "closed",
        ("v_toggle_all_doorlocks" | "v_weapon_gimbals_state_toggle", true) => "locked",
        ("v_toggle_all_doorlocks" | "v_weapon_gimbals_state_toggle", false) => "unlocked",
        ("v_master_mode_set_scm" | "v_master_mode_set_stealth", true) => "active",
        (_, true) => "on",
        (_, false) => "off",
    }
}

/// Before pressing: a phrase that names a state that is already there needs no press.
pub fn already(action: &str, label: &str, want: Option<bool>, f: Option<&Value>) -> Option<String> {
    let want = want?;
    let now = current_state(action, f?)?;
    (now == want).then(|| format!("{label} already {}.", state_word(action, want)))
}

/// After the game accepted the press: say the new state if the frame shows it.
pub fn confirmation(action: &str, label: &str, before: Option<bool>, after: Option<&Value>) -> String {
    match after.and_then(|f| current_state(action, f)) {
        Some(now) if before != Some(now) || before.is_none() => format!("{label} {}.", state_word(action, now)),
        _ => format!("{label}, done."),
    }
}

pub fn refusal(status: &str, label: &str, message: &str) -> String {
    match status {
        "filtered" => format!("{label} isn't available in this seat."),
        "map_inactive" => format!("Can't use {} right now.", label.to_lowercase()),
        "rate_limited" => "Too fast. Say it again in a moment.".to_owned(),
        "unknown_action" => format!("The game doesn't offer {} right now.", label.to_lowercase()),
        _ if message.contains("Not connected") => "Not connected to the game.".to_owned(),
        _ => format!("{label} failed."),
    }
}

/// Spoken answer to an information phrase. Uses only this player's own frame.
pub fn answer(q: Query, f: Option<&Value>) -> String {
    let Some(f) = f else { return "No telemetry yet.".to_owned() };
    let v = f.pointer("/vehicle/state");
    match q {
        Query::Status => {
            let Some(v) = v else { return "You're not in a ship.".to_owned() };
            let mut parts = vec![];
            if let Some(h) = n(v, "/health") {
                parts.push(format!("hull {}", pct(h)));
            }
            if let Some(sh) = n(v, "/shields/level") {
                parts.push(format!("shields {}", pct(sh)));
            }
            let warnings: Vec<&str> = ["pwr", "thr", "shld", "cool", "qdrv", "wpn", "radr"]
                .iter()
                .filter(|k| warn(s(v, &format!("/annunciators/{k}"))))
                .map(|k| match *k {
                    "pwr" => "power",
                    "thr" => "thrusters",
                    "shld" => "shields",
                    "cool" => "cooling",
                    "qdrv" => "quantum drive",
                    "wpn" => "weapons",
                    _ => "radar",
                })
                .collect();
            let mut out = format!("{}.", capitalise(&parts.join(", ")));
            out.push_str(&if warnings.is_empty() { " All systems nominal.".to_owned() } else { format!(" Warnings: {}.", warnings.join(", ")) });
            out
        }
        Query::Air => crate::flightcheck::air_words(f, &Default::default(), &Default::default()).map(|a| a.1).unwrap_or_else(|| "The game doesn't say anything about the air here.".to_owned()),
        Query::Shields => {
            let Some(faces) = v.and_then(|v| v.pointer("/shields/faces")).and_then(Value::as_array) else { return "No shield data.".to_owned() };
            let names = face_names(faces.len());
            let parts: Vec<String> = faces.iter().enumerate().filter_map(|(i, x)| Some(format!("{} {}", names.get(i).unwrap_or(&"shield"), pct(x.as_f64()?)))).collect();
            format!("{}.", capitalise(&parts.join(", ").to_lowercase()))
        }
        Query::Eta => match v {
            Some(v) if s(v, "/quantum_travel/state") == "QUANTUM_TRAVEL_STATE_TRAVELING" => {
                let dest = s(v, "/quantum_travel/destination/display_name");
                match n(v, "/quantum_travel/eta_seconds") {
                    Some(eta) => format!("Arriving at {} in {}.", if dest.is_empty() { "destination" } else { dest }, duration_words(eta)),
                    None => "In quantum travel, no arrival time yet.".to_owned(),
                }
            }
            _ => "Not in quantum travel.".to_owned(),
        },
        Query::Vitals => {
            let parts: Vec<String> = [("health", "/actor/vitals/health"), ("food", "/actor/vitals/hunger"), ("water", "/actor/vitals/thirst"), ("oxygen", "/actor/vitals/oxygen")]
                .iter()
                .filter_map(|(name, p)| ratio(f, p).map(|r| format!("{name} {}", pct(r))))
                .collect();
            if parts.is_empty() { "No vitals data.".to_owned() } else { format!("{}.", capitalise(&parts.join(", "))) }
        }
        Query::Fuel => {
            let Some(v) = v else { return "You're not in a ship.".to_owned() };
            let h = n(v, "/flight/instruments/hydrogen_fuel");
            let q = n(v, "/flight/instruments/quantum_fuel");
            match (h, q) {
                (None, None) => "No fuel data.".to_owned(),
                _ => {
                    let parts: Vec<String> = [("Hydrogen", h), ("quantum fuel", q)].iter().filter_map(|(k, x)| x.map(|x| format!("{k} {}", pct(x)))).collect();
                    format!("{}.", parts.join(", "))
                }
            }
        }
        Query::Location => {
            let names: Vec<String> = f
                .pointer("/actor/state/location/hierarchy")
                .and_then(Value::as_array)
                .map(|h| h.iter().map(|l| s(l, "/display_name").to_owned()).filter(|x| !x.is_empty()).collect())
                .unwrap_or_default();
            if names.is_empty() { "Location unknown.".to_owned() } else { format!("{}.", names.iter().rev().cloned().collect::<Vec<_>>().join(", ")) }
        }
        Query::Objective => {
            let obj = s(f, "/actor/state/tracked_contract/details/current_objective/text");
            if obj.is_empty() { "No tracked objective.".to_owned() } else { obj.to_owned() }
        }
    }
}

fn capitalise(x: &str) -> String {
    let mut c = x.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------- local AI

/// True for this PC and private addresses on the player's own network (RFC 1918, Tailscale
/// 100.64/10, IPv6 unique-local and link-local). Never true for a public internet address.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback() || v4.is_private() || v4.is_link_local() || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        IpAddr::V6(v6) => {
            let seg = v6.segments()[0];
            v6.is_loopback() || (seg & 0xfe00) == 0xfc00 || (seg & 0xffc0) == 0xfe80 || v6.to_ipv4_mapped().is_some_and(|v4| is_private(IpAddr::V4(v4)))
        }
    }
}

/// Checks the AI address and returns the base URL. Names are resolved and every address they
/// resolve to must be private, so a name can't lead to the internet.
pub async fn check_ai_url(url: &str) -> Result<reqwest::Url, String> {
    let u = reqwest::Url::parse(url.trim()).map_err(|_| "That AI address doesn't look right. Example: http://127.0.0.1:11434".to_owned())?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return Err("The AI address must start with http://".into());
    }
    let host = u.host_str().ok_or("The AI address needs a host.")?.trim_matches(['[', ']']).to_owned();
    let port = u.port_or_known_default().unwrap_or(11434);
    let addrs: Vec<IpAddr> = match host.parse::<IpAddr>() {
        Ok(ip) => vec![ip],
        Err(_) => tokio::net::lookup_host((host.as_str(), port)).await.map_err(|_| format!("Can't find {host} on your network."))?.map(|a| a.ip()).collect(),
    };
    if addrs.is_empty() || !addrs.iter().all(|ip| is_private(*ip)) {
        return Err("The AI must run on this PC or another PC on your own network. Internet addresses aren't allowed: the game's licence keeps telemetry on your devices.".into());
    }
    Ok(u)
}

/// One prompt to Ollama's /api/generate. The answer is text to show and speak, nothing more.
pub async fn ask_ai(settings: &CopilotSettings, prompt: &str, schema: Option<Value>) -> Result<String, String> {
    let base = check_ai_url(&settings.ai_url).await?;
    let url = base.join("/api/generate").map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder().timeout(Duration::from_secs(120)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e| e.to_string())?;
    let res = client
        .post(url)
        .json(&match schema {
            Some(s) => json!({ "model": settings.ai_model, "prompt": prompt, "stream": false, "format": s, "options": { "temperature": 0.0 } }),
            None => json!({ "model": settings.ai_model, "prompt": prompt, "stream": false, "options": { "temperature": 0.4 } }),
        })
        .send()
        .await
        .map_err(|_| format!("Can't reach the AI at {}. Is Ollama running?", settings.ai_url))?;
    let status = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let msg = body.get("error").and_then(Value::as_str).unwrap_or("");
        return Err(if msg.contains("not found") { format!("The model {} isn't installed. Run: ollama pull {}", settings.ai_model, settings.ai_model) } else { format!("The AI answered {status}: {msg}") });
    }
    Ok(body.get("response").and_then(Value::as_str).unwrap_or("").trim().to_owned())
}

/// A short plain-text picture of the player's own current state, for the AI.
pub fn briefing(f: Option<&Value>) -> String {
    let Some(f) = f else { return "No telemetry yet.".into() };
    let mut lines = vec![format!("Location: {}", answer(Query::Location, Some(f)))];
    if f.pointer("/vehicle/state").is_some() {
        lines.push(format!("Ship: {} by {}", s(f, "/vehicle/state/name"), s(f, "/vehicle/state/manufacturer")));
        lines.push(format!("Condition: {}", answer(Query::Status, Some(f))));
        lines.push(format!("Shield strength by side: {}", answer(Query::Shields, Some(f))));
        lines.push(format!("Fuel left: {}", answer(Query::Fuel, Some(f))));
        lines.push(format!("Quantum travel: {}", answer(Query::Eta, Some(f))));
        if let Some(down) = current_state("v_toggle_landing_system", f) {
            lines.push(format!("Landing gear: {}", if down { "down" } else { "up" }));
        }
    } else {
        lines.push("The pilot is on foot, not in a ship, so there is no ship, shield or fuel data.".into());
    }
    lines.push(format!("Pilot's vitals: {}", answer(Query::Vitals, Some(f))));
    lines.push(format!("Air outside: {}", answer(Query::Air, Some(f))));
    let obj = s(f, "/actor/state/tracked_contract/details/title");
    if !obj.is_empty() {
        lines.push(format!("Contract: {obj}. Objective: {}", answer(Query::Objective, Some(f))));
    }
    lines.join("\n")
}

/// What the AI is told before the question: its part, and the player's own current state.
pub fn ask_system(f: Option<&Value>) -> String {
    format!(
        "You are a ship's copilot in the game Star Citizen. Answer the pilot out loud in one or two short sentences, no lists or markdown. \
         You only watch and talk: you can't control the ship or press anything. Only if the pilot asks you to do something with the ship, say you can't and which voice command does it, if one in the list fits. \
         Use the data below, and say so if it doesn't answer the question instead of guessing.\n\nVoice commands that change something on the ship: {}.\n\nCurrent data:\n{}",
        crate::meaning::all().into_iter().filter(|p| matches!(crate::meaning::resolve(p), Some(Command::Action { .. }))).collect::<Vec<_>>().join(", "),
        briefing(f)
    )
}

pub fn ask_question(question: &str) -> String {
    question.chars().take(300).collect()
}

/// Put as a question.
pub fn asks(said: &str) -> bool {
    const ASKING: &[&str] = &[
        "what", "whats", "how", "hows", "why", "when", "where", "wheres", "who", "which", "is", "are", "am", "does", "did", "can", "could", "should", "would", "will", "have", "has", "tell", "explain",
    ];
    let t = normalize(&said.replace(['\'', '’'], ""));
    said.trim_end().ends_with('?') || ASKING.contains(&t.split(' ').next().unwrap_or("")) || ["do i ", "do we ", "do you ", "do they "].iter().any(|o| t.starts_with(o))
}

/// Whether push-to-talk speech is a question for the AI rather than a command. A command is short
/// and close to its phrase. When speech merely contains or resembles a phrase, the AI gets it, so
/// that a question never presses something.
pub fn is_question(said: &str, heard: Option<&str>) -> bool {
    let t = normalize(&said.replace(['\'', '’'], ""));
    if t.is_empty() || crate::meaning::understand(said).is_some() || crate::listen::match_said(said, true, &Default::default()).is_some() {
        return false;
    }
    let words = t.split(' ').count();
    let asking = asks(said);
    match heard {
        Some(h) => words >= h.split(' ').count() + if asking { 2 } else { 3 },
        None => words >= if asking { 3 } else { 4 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{Journey, MockShip};

    #[test]
    fn phrases_parse_with_wake_words_and_punctuation() {
        assert_eq!(parse("Copilot, gear down please."), Some(act("v_toggle_landing_system", "Landing gear", Some(true))));
        assert_eq!(parse("ETA?"), Some(Command::Query(Query::Eta)));
        assert_eq!(parse("open the pod bay doors"), None);
        // Every phrase is unique and every action is a documented one.
        let mut seen = std::collections::HashSet::new();
        for (p, c) in PHRASES {
            assert!(seen.insert(*p), "duplicate phrase {p}");
            assert_eq!(normalize(p), *p);
            if let Command::Action { action, .. } = c {
                assert!(action.starts_with("v_"));
            }
        }
    }

    #[test]
    fn questions_go_to_the_ai_and_commands_dont() {
        for (said, heard) in [("Gear down.", Some("gear down")), ("Copilot, gear down please.", Some("gear down")), ("Where am I?", Some("where am i")), ("Gear dawn now.", Some("gear down")), ("One.", Some("one")), ("Uh, lights.", None), ("", None), ("Ping ping ping ping ping.", Some("ping")), ("Send a ping.", Some("ping"))] {
            assert!(!is_question(said, heard), "{said}");
        }
        for (said, heard) in [
            ("How long can I hold my breath in here?", None),
            ("Should I put the gear down before I land?", Some("gear down")),
            ("What's my fuel?", None),
            ("I think we should turn the lights on later", Some("lights on")),
        ] {
            assert!(is_question(said, heard), "{said}");
        }
    }

    #[test]
    fn state_aware_commands_skip_needless_presses() {
        let j = Journey::new();
        let f = j.frame_at(25_000.0, 0, &MockShip::default());
        let gear_now = current_state("v_toggle_landing_system", &f).unwrap();
        assert!(already("v_toggle_landing_system", "Landing gear", Some(gear_now), Some(&f)).is_some());
        assert!(already("v_toggle_landing_system", "Landing gear", Some(!gear_now), Some(&f)).is_none());
        assert!(already("v_lights", "Lights", None, Some(&f)).is_none());
    }

    #[test]
    fn kill_objectives_get_cheers() {
        assert_eq!(kill_counter("Eliminate 3/5 hostile ships"), Some(("eliminate # hostile ships".to_owned(), 3, 5)));
        assert_eq!(kill_counter("Deliver 12/32 SCU of Medical Supplies"), None);
        let cfg = AlertSettings::default();
        let mut a = Alerts::default();
        let t0 = Instant::now();
        let f = |n: u32, bal: i64| json!({ "actor": { "state": { "uec_balance": bal, "tracked_contract": { "details": {
            "contract_id": "b1", "title": "Bounty", "current_objective": { "text": format!("Eliminate {n}/3 targets") }, "objectives_completed": 0, "objectives_total": 2 } } } } });
        assert!(a.absorb(&f(0, 1000), &cfg, t0).is_empty());
        let said = a.absorb(&f(1, 1000), &cfg, t0);
        assert!(said[0].contains("1 of 3"), "{said:?}");
        let said = a.absorb(&f(3, 21000), &cfg, t0);
        assert!(said.iter().any(|l| l.contains("all 3")), "{said:?}");
        assert!(said.iter().any(|l| l.contains("plus 20000")), "{said:?}");
        let off = AlertSettings { cheers: false, ..AlertSettings::default() };
        assert!(Alerts::default().absorb(&f(2, 1000), &off, t0).is_empty());
    }

    #[test]
    fn objectives_are_summed_up() {
        let f = |id: &str, done: u32, total: u32| json!({ "actor": { "state": { "tracked_contract": { "details": { "contract_id": id, "title": "Haul", "objectives_completed": done, "objectives_total": total } } } } });
        let t0 = Instant::now();
        let at = |min: u64| t0 + Duration::from_secs(min * 60);
        let set = |v: &[(&str, f64)]| AlertSettings { limits: crate::limits::Limits(v.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()), ..Default::default() };
        // Standard: every third one, and the end of a contract with everything since the last end.
        let (mut a, cfg) = (Alerts::default(), AlertSettings::default());
        assert!(a.absorb(&f("a", 0, 5), &cfg, at(0)).is_empty());
        assert!(a.absorb(&f("a", 1, 5), &cfg, at(4)).is_empty(), "not for the first one");
        assert!(a.absorb(&f("a", 2, 5), &cfg, at(8)).is_empty());
        assert_eq!(a.absorb(&f("a", 3, 5), &cfg, at(12)), ["3 objectives completed in 12 minutes."]);
        assert!(a.absorb(&f("a", 4, 5), &cfg, at(14)).is_empty());
        assert_eq!(a.absorb(&f("a", 5, 5), &cfg, at(18)), ["Contract complete: 5 objectives in 18 minutes. Good work!"]);
        // Idle for hours: the next contract counts from its own start.
        assert!(a.absorb(&f("b", 0, 1), &cfg, at(300)).is_empty());
        assert_eq!(a.absorb(&f("b", 1, 1), &cfg, at(301)), ["Contract complete: 1 objective in 60 seconds. Good work!"]);
        // Several contracts in one go, and objectives across them.
        let (mut a, cfg) = (Alerts::default(), set(&[("contracts", 2.0), ("objectives", 50.0)]));
        let said: Vec<String> = [("a", 0, 0), ("a", 2, 10), ("b", 0, 12), ("b", 2, 70)].iter().flat_map(|(id, n, t)| a.absorb(&f(id, *n, 2), &cfg, at(*t))).collect();
        assert_eq!(said, ["2 contracts complete, 4 objectives in 1 hour 10 minutes. Good work!"]);
        // Each one, as before; and by time.
        let (mut a, cfg) = (Alerts::default(), set(&[("objectives", 1.0)]));
        a.absorb(&f("a", 0, 5), &cfg, at(0));
        assert_eq!(a.absorb(&f("a", 1, 5), &cfg, at(1)), ["1 objective completed in 60 seconds."]);
        let (mut a, cfg) = (Alerts::default(), set(&[("objectives", 50.0), ("objectives_time", 20.0)]));
        let said: Vec<String> = (0..60).flat_map(|m| a.absorb(&f("a", if m < 3 { 0 } else { 2 }, 5), &cfg, at(m))).collect();
        assert_eq!(said, ["2 objectives completed in 20 minutes."]);
    }

    #[test]
    fn the_players_own_limits_count() {
        let hull = |h: f64| json!({ "vehicle": { "state": { "health": h } } });
        let t0 = Instant::now();
        let mut cfg = AlertSettings::default();
        cfg.limits.0.extend([("hull_low".to_owned(), 80.0), ("hull_critical".to_owned(), 10.0)]);
        let mut a = Alerts::default();
        let said: Vec<String> = [1.0, 0.85, 0.78, 0.5, 0.2, 0.09].iter().flat_map(|h| a.absorb(&hull(*h), &cfg, t0)).collect();
        assert_eq!(said, ["Hull at 78 percent.", "Hull critical, 9 percent."]);
    }

    #[test]
    fn alerts_fire_once_per_episode() {
        let j = Journey::new();
        let ship = MockShip::default();
        let mut a = Alerts::default();
        let cfg = AlertSettings { contracts: true, shields: true, ..Default::default() };
        let t0 = Instant::now();
        let mut said = Vec::new();
        let mut ms = 0.0;
        while ms < j.trip_ms() {
            said.extend(a.absorb(&j.frame_at(ms, 0, &ship), &cfg, t0 + Duration::from_millis(ms as u64)));
            ms += 250.0;
        }
        let count = |needle: &str| said.iter().filter(|s| s.contains(needle)).count();
        assert_eq!(count("Taking fire"), 1, "{said:?}");
        assert!(count("Quantum travel to Daymar") == 1, "{said:?}");
        assert!(count("Arrived at") >= 1, "{said:?}");
        assert!(count("Left shield") == 1, "{said:?}");
        assert!(said.iter().all(|s| !s.is_empty()));
    }

    #[test]
    fn missile_warning_counts_countermeasures() {
        let warned = |pods: Value| {
            let f = json!({ "vehicle": { "state": { "annunciators": { "misl": "ANNUNCIATOR_STATE_MAJOR_FLASHING" } } }, "weapons": { "countermeasures": pods } });
            Alerts::default().absorb(&f, &AlertSettings::default(), Instant::now()).join(" / ")
        };
        let pod = |kind: &str, n: u32| json!({ "type": format!("COUNTERMEASURE_TYPE_{kind}"), "amount": n });
        assert_eq!(warned(json!([pod("DECOY", 24), pod("NOISE", 16)])), "Missile incoming. 24 decoys and 16 noise left.");
        assert_eq!(warned(json!([pod("DECOY", 5), pod("DECOY", 6), pod("NOISE", 0)])), "Missile incoming. 11 decoys and no noise left.");
        assert_eq!(warned(json!([pod("DECOY", 0), pod("NOISE", 1)])), "Missile incoming. No decoys and 1 noise left.");
        assert_eq!(warned(json!([pod("DECOY", 0), pod("NOISE", 0)])), "Missile incoming. No countermeasures left.");
        assert_eq!(warned(json!([pod("DECOY", 1)])), "Missile incoming. 1 decoy left.");
        assert_eq!(warned(json!([])), "Missile incoming.");
    }

    #[test]
    fn shield_warnings() {
        let mut f = Journey::new().frame_at(25_000.0, 0, &MockShip::default());
        let t0 = Instant::now();
        let scm = "VEHICLE_MASTER_MODE_SCM";
        let nav = "VEHICLE_MASTER_MODE_NAVIGATION";
        let mut a = Alerts::default();
        // What is said about the shields at this second.
        let mut at = |a: &mut Alerts, cfg: &AlertSettings, sec: u64, faces: &[f64], gens: bool, mode: &str| -> Vec<String> {
            let v = f.pointer_mut("/vehicle/state").unwrap();
            v["shields"]["faces"] = json!(faces);
            v["power"]["shield_generators"] = json!(gens);
            v["master_mode"]["mode"] = json!(mode);
            a.absorb(&f, cfg, t0 + Duration::from_secs(sec)).into_iter().filter(|l| l.contains("hield")).collect()
        };
        let none: [&str; 0] = [];
        // On without the player doing anything.
        let cfg = AlertSettings::default();
        assert_eq!(at(&mut a, &cfg, 0, &[1.0; 4], true, scm), none);
        assert_eq!(at(&mut a, &cfg, 1, &[1.0, 1.0, 0.2, 1.0], true, scm), ["Left shield at 20 percent."]);
        assert_eq!(at(&mut a, &cfg, 2, &[1.0, 1.0, 0.0, 1.0], true, scm), ["Left shield down."]);
        // Another side low right after: it waits 8 seconds, and is still true then.
        assert_eq!(at(&mut a, &cfg, 4, &[1.0, 1.0, 0.0, 0.2], true, scm), none);
        assert_eq!(at(&mut a, &cfg, 11, &[1.0, 1.0, 0.0, 0.15], true, scm), ["Right shield at 15 percent."]);
        assert_eq!(at(&mut a, &cfg, 30, &[0.5, 0.5, 0.0, 0.1], true, scm), ["Shields at 28 percent."]);
        // All gone: one line, at once, and nothing more until they are back.
        assert_eq!(at(&mut a, &cfg, 31, &[0.0; 4], true, scm), ["Shields down."]);
        assert_eq!(at(&mut a, &cfg, 60, &[0.0; 4], true, scm), none);
        assert_eq!(at(&mut a, &cfg, 70, &[0.5; 4], true, scm), none);
        assert_eq!(at(&mut a, &cfg, 80, &[0.8; 4], true, scm), ["Shields back up."]);
        assert_eq!(at(&mut a, &cfg, 90, &[1.0; 4], true, scm), none);
        // NAV mode and generators off say nothing, nor does charging back up.
        for (i, (x, gens, mode)) in [(0.0, true, nav), (0.0, false, scm), (0.0, true, scm), (0.1, true, scm), (0.5, true, scm), (1.0, true, scm)].into_iter().enumerate() {
            assert_eq!(at(&mut a, &cfg, 100 + 20 * i as u64, &[x; 4], gens, mode), none, "{x} {mode}");
        }
        // One shield around the ship.
        assert_eq!(at(&mut a, &cfg, 300, &[1.0], true, scm), none);
        assert_eq!(at(&mut a, &cfg, 301, &[0.2], true, scm), ["Your shield at 20 percent."]);
        assert_eq!(at(&mut a, &cfg, 302, &[0.0], true, scm), ["Shields down."]);
        // The player's own limits, and switched off.
        let mut own = AlertSettings::default();
        own.limits.0.insert("shield_low".into(), 60.0);
        let mut a = Alerts::default();
        at(&mut a, &own, 400, &[1.0; 4], true, scm);
        assert_eq!(at(&mut a, &own, 401, &[0.55, 1.0, 1.0, 1.0], true, scm), ["Front shield at 55 percent."]);
        let off = AlertSettings { shields: false, ..Default::default() };
        assert_eq!(at(&mut a, &off, 500, &[0.0; 4], true, scm), none);
        // Settings saved before 0.4.119 said "shields": false for everyone: the warnings are on now.
        assert!(serde_json::from_value::<AlertSettings>(json!({ "shields": false })).unwrap().shields);
        assert!(!serde_json::from_value::<AlertSettings>(serde_json::to_value(&off).unwrap()).unwrap().shields);
    }

    #[test]
    fn answers_read_the_frame() {
        let j = Journey::new();
        let f = j.frame_at(25_000.0, 0, &MockShip::default());
        assert!(answer(Query::Status, Some(&f)).starts_with("Hull"));
        assert!(answer(Query::Shields, Some(&f)).starts_with("Front"));
        assert!(answer(Query::Location, Some(&f)).contains("Stanton"));
        assert_eq!(answer(Query::Eta, None), "No telemetry yet.");
        assert!(ask_system(Some(&f)).contains("can't control the ship"));
    }

    #[test]
    fn hits_on_foot_and_from_a_side() {
        let foot = |hp: f64| json!({ "actor": { "vitals": { "health": { "current": hp, "max": 100.0 } } } });
        let t0 = Instant::now();
        let mut a = Alerts::default();
        let cfg = AlertSettings::default();
        // Bleeding slowly: no hit.
        let slow: Vec<String> = (0..200).flat_map(|i| a.absorb(&foot(100.0 - i as f64 * 0.05), &cfg, t0 + Duration::from_millis(i * 50))).collect();
        assert!(slow.is_empty(), "{slow:?}");
        assert_eq!(a.absorb(&foot(74.0), &cfg, t0 + Duration::from_secs(11)), Vec::<String>::new(), "a second without frames: unknown");
        assert_eq!(a.absorb(&foot(62.0), &cfg, t0 + Duration::from_millis(11_100)), ["You're taking damage. Health at 62 percent."]);
        // The fight goes on for a minute: quiet. Then calm: heal yourself, once.
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut said = vec![];
        for i in 0..1200u64 {
            said.extend(a.absorb(&foot(60.0 - (i / 200) as f64 * 5.0), &cfg, at(11_300 + i * 50)));
        }
        assert!(said.is_empty(), "{said:?}");
        for i in 0..1200u64 {
            said.extend(a.absorb(&foot(35.0), &cfg, at(71_300 + i * 50)));
        }
        assert_eq!(said, ["It's calm now. Your health is at 35 percent. Heal yourself."]);
        // Calm for a while, then a sudden hit: news again. Healing by then: no advice.
        assert_eq!(a.absorb(&foot(30.0), &cfg, at(131_400)), ["You're taking damage. Health at 30 percent."]);
        let healing: Vec<String> = (0..600u64).flat_map(|i| a.absorb(&foot(30.0 + (i / 10) as f64), &cfg, at(131_450 + i * 50))).collect();
        assert!(!healing.iter().any(|s| s.contains("Heal")), "{healing:?}");
        let ship = |left: f64, hit: &str| json!({ "vehicle": { "state": { "shields": { "faces": [1.0, 1.0, left, 1.0] }, "annunciators": { "hit": hit } } } });
        a.absorb(&ship(1.0, "ANNUNCIATOR_STATE_OFF"), &cfg, t0 + Duration::from_secs(300));
        assert_eq!(a.absorb(&ship(0.8, "ANNUNCIATOR_STATE_MAJOR_FLASHING"), &cfg, t0 + Duration::from_millis(300_500)), ["Taking fire from the left."]);
    }

    #[tokio::test]
    async fn ai_must_stay_on_the_players_network() {
        for ok in ["http://127.0.0.1:11434", "http://192.168.1.50:11434", "http://10.0.0.2:11434", "http://100.101.102.103:11434", "http://localhost:11434", "http://[::1]:11434"] {
            assert!(check_ai_url(ok).await.is_ok(), "{ok}");
        }
        for bad in ["http://8.8.8.8:11434", "https://api.openai.com/v1", "http://100.1.2.3:11434", "ftp://127.0.0.1", "nonsense"] {
            assert!(check_ai_url(bad).await.is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn ask_ai_talks_to_ollama() {
        use axum::{routing::post, Json, Router};
        let app = Router::new().route(
            "/api/generate",
            post(|Json(b): Json<Value>| async move {
                assert_eq!(b["stream"], false);
                assert!(b["prompt"].as_str().unwrap().contains("hello"));
                Json(json!({ "model": b["model"], "response": "  Shields holding, pilot.  ", "done": true }))
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let settings = CopilotSettings { ai_url: format!("http://{addr}"), ..Default::default() };
        assert_eq!(ask_ai(&settings, "hello", None).await.unwrap(), "Shields holding, pilot.");
        let off = CopilotSettings { ai_url: "http://127.0.0.1:1".into(), ..Default::default() };
        assert!(ask_ai(&off, "x", None).await.unwrap_err().contains("Is Ollama running"));
    }
}
