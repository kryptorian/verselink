//! Small helpers that watch the player's own telemetry and only show or say something:
//! the pre-flight check, the G-force gauge, "is it the server or my PC?", and the helmet reminder.
//! They never press anything.

use serde_json::{json, Value};

use crate::{
    copilot::{about_time, AlertSettings},
    limits::Limits,
    messages::Wording,
};

fn n(f: &Value, p: &str) -> Option<f64> {
    f.pointer(p).and_then(Value::as_f64).filter(|v| v.is_finite())
}
fn s<'a>(f: &'a Value, p: &str) -> &'a str {
    f.pointer(p).and_then(Value::as_str).unwrap_or("")
}
fn pct(r: f64) -> i64 {
    (r * 100.0).round() as i64
}
fn gauge(f: &Value, g: &str) -> Option<f64> {
    let m = n(f, &format!("/actor/vitals/{g}/max")).filter(|m| *m > 0.0)?;
    Some(n(f, &format!("/actor/vitals/{g}/current"))? / m)
}

/// One line of the pre-flight check. `say` is how the copilot puts it when it isn't right.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Check {
    pub id: &'static str,
    pub label: &'static str,
    pub ok: bool,
    pub text: String,
    #[serde(skip)]
    pub say: String,
}

/// The pre-flight check for this ship. Things the ship doesn't have are left out.
pub fn preflight(f: &Value, lim: &Limits) -> Vec<Check> {
    let fuel = lim.share("fuel_low");
    let mut out = vec![];
    let Some(v) = f.pointer("/vehicle/state") else { return out };
    let mut add = |id, label, ok: bool, text: String, say: String| out.push(Check { id, label, ok, text, say });
    match s(v, "/doors/open_state") {
        "DOOR_OPEN_STATE_OPENED" => add("doors", "Doors", false, "Open".into(), "doors open".into()),
        "DOOR_OPEN_STATE_CLOSED" => add("doors", "Doors", true, "Closed".into(), String::new()),
        _ => {}
    }
    let power = |k: &str| v.pointer(&format!("/power/{k}")).and_then(Value::as_bool);
    if let (Some(_), Some(on)) = (v.get("shields"), power("shield_generators")) {
        add("shields", "Shields", on, if on { "On" } else { "Off" }.into(), "shields off".into());
    }
    if let Some(on) = power("engines") {
        let on = on && power("powerplants") != Some(false);
        add("engines", "Engines", on, if on { "On" } else { "Off" }.into(), "engines off".into());
    }
    if let Some(on) = power("life_support") {
        add("life", "Life support", on, if on { "On" } else { "Off" }.into(), "life support off".into());
    }
    if let Some(x) = n(v, "/flight/instruments/hydrogen_fuel") {
        add("hydrogen", "Hydrogen", x >= fuel, format!("{}%", pct(x)), format!("hydrogen at {} percent", pct(x)));
    }
    if let Some(x) = n(v, "/flight/instruments/quantum_fuel") {
        add("quantum", "Quantum fuel", x >= fuel, format!("{}%", pct(x)), format!("quantum fuel at {} percent", pct(x)));
    }
    if let Some(x) = n(v, "/health") {
        add("hull", "Hull", x >= lim.share("hull_takeoff"), format!("{}%", pct(x)), format!("hull at {} percent", pct(x)));
    }
    let bad: Vec<&str> = [("pwr", "power"), ("thr", "thrusters"), ("cool", "cooling"), ("qdrv", "quantum drive")]
        .into_iter()
        .filter(|(k, _)| {
            let a = s(v, &format!("/annunciators/{k}"));
            a.contains("MINOR") || a.contains("MAJOR")
        })
        .map(|(_, l)| l)
        .collect();
    if v.get("annunciators").is_some() {
        add("faults", "Warning lights", bad.is_empty(), if bad.is_empty() { "None".into() } else { bad.join(", ") }, format!("a warning on {}", bad.join(" and ")));
    }
    if let (Some(a), Some(b)) = (gauge(f, "hunger"), gauge(f, "thirst")) {
        let (low, what) = if a < b { (a, "food") } else { (b, "water") };
        add("supplies", "Food and water", low >= lim.share("supplies_low"), format!("{what} {}%", pct(low)), format!("{what} at {} percent", pct(low)));
    }
    out
}

/// What can run out on the ship: missiles, decoys, noise.
type Stock = [Option<u32>; 3];

/// What the game says about it now. There is no "missiles left" number: only the list of weapons,
/// so missiles are the entries that are missiles, torpedoes or their racks.
fn stock_now(f: &Value) -> Stock {
    let Some(w) = f.get("weapons").filter(|w| w.is_object()) else { return [None; 3] };
    let list = |k: &str| w.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let missiles = list("weapons").iter().filter(|x| {
        let name = s(x, "/name").to_lowercase();
        ["missile", "torpedo", "rack", "msd-"].iter().any(|k| name.contains(k))
    });
    let pods = |kind: &str| {
        let mut of = list("countermeasures").iter().filter(|p| s(p, "/type").ends_with(kind)).map(|p| p["amount"].as_u64().unwrap_or(0) as u32).peekable();
        of.peek().is_some().then(|| of.sum())
    };
    [Some(missiles.count() as u32), pods("DECOY"), pods("NOISE")]
}

/// One ship's stock since the app started.
#[derive(Default)]
struct Seen {
    now: Stock,
    most: Stock,
    /// A new reading, and since when: lists can be half filled while the ship powers up.
    new: Option<(Stock, i64)>,
}

impl Seen {
    fn note(&mut self, x: Stock, now: i64) {
        if x == [None; 3] || x == self.now {
            self.new = None;
            return;
        }
        match self.new {
            Some((y, since)) if y == x => {
                if now - since >= 1_500 {
                    self.new = None;
                    self.now = x;
                    for (m, x) in self.most.iter_mut().zip(x) {
                        *m = (*m).max(x);
                    }
                }
            }
            _ => self.new = Some((x, now)),
        }
    }

    /// Lines for the pre-flight check, and how the reminder after landing puts them.
    fn checks(&self, lim: &Limits) -> Vec<(Check, String)> {
        let mut out = vec![];
        for (i, id, label, what) in [(0, "missiles", "Missiles", "missiles"), (1, "decoys", "Decoys", "decoys"), (2, "noise", "Noise", "noise")] {
            let (Some(x), Some(most)) = (self.now[i], self.most[i]) else { continue };
            // A ship that never listed a missile may simply have none.
            if i == 0 && most == 0 {
                continue;
            }
            let ok = if i == 0 { x >= most } else { x > 0 && x as f64 >= most as f64 * lim.share("restock_under") };
            let left = if i == 0 { format!("{x} of {most}") } else if x == 0 { "none".into() } else { x.to_string() };
            out.push((
                Check { id, label, ok, text: if i == 0 { format!("{x} of {most} listed") } else { x.to_string() }, say: if x == 0 { format!("no {what} left") } else { format!("{left} {what} left") } },
                format!("restock {what}, {left} left"),
            ));
        }
        out
    }
}

/// "a", "a, and b", "a, b, and c".
fn listed(l: &[String]) -> String {
    match l {
        [] => String::new(),
        [a] => a.clone(),
        [a @ .., b] => format!("{}, and {b}", a.join(", ")),
    }
}

/// The air around the player: a short code that changes only when the advice does, and the words.
/// No words: the player silenced that one. Suits differ, so cold and heat are only a "careful".
pub fn air_words(f: &Value, w: &Wording, lim: &Limits) -> Option<(String, String)> {
    let (cold, hot) = (lim.get("air_cold"), lim.get("air_hot"));
    let e = f.pointer("/actor/environment")?;
    let ok = e.get("breathable_atmosphere").and_then(Value::as_bool)?;
    let t = n(e, "/external_temperature");
    let mut careful: Vec<String> = vec![];
    let mut code = if ok { "air" } else { "noair" }.to_owned();
    if let Some(t) = t.filter(|t| !(cold..=hot).contains(t)) {
        careful.push(format!("it's very {}, {} degrees", if t < cold { "cold" } else { "hot" }, t.round()));
        code.push_str(if t < cold { "-cold" } else { "-hot" });
    }
    if n(e, "/ambient_radiation_rate").is_some_and(|r| r > 0.0) {
        careful.push("there's radiation".into());
        code.push_str("-rad");
    }
    let extra = careful.join(" and ");
    let words = match (ok, careful.is_empty()) {
        (true, true) => w.line("air_safe", &[("temperature", &t.map(|t| format!("{} degrees", t.round())).unwrap_or_default())]),
        (true, false) => w.line("air_careful", &[("danger", &extra)]),
        (false, true) => w.line("air_none", &[]),
        (false, false) => w.line("air_none_careful", &[("danger", &extra)]),
    };
    Some((code, words.unwrap_or_default()))
}

/// Who is to blame for lag, from the game's own debug info.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Lag {
    /// Debug info is off.
    Unknown,
    Fine,
    Server,
    Network,
    Pc,
}

const PC_BAD: f64 = 30.0;

pub fn lag_now(f: &Value, before: Lag, set: &Limits) -> Lag {
    let Some(d) = f.pointer("/game/debug") else { return Lag::Unknown };
    // A little better than "bad" is needed to call it over, so it doesn't flip back and forth.
    let lim = |bad: f64, ok: f64, l: Lag| if before == l { ok } else { bad };
    // Servers aim for 30 updates a second. 0 = no figure (menus, loading).
    let (server, ping, loss) = (set.get("server_fps"), set.get("ping"), set.get("packet_loss"));
    if n(d, "/server/fps").is_some_and(|x| x > 0.0 && x < lim(server, server + (server * 0.5).min(5.0).min((30.0 - server) / 2.0), Lag::Server)) {
        return Lag::Server;
    }
    if n(d, "/network/packet_loss_percent").is_some_and(|x| x > lim(loss, loss / 2.0, Lag::Network)) || n(d, "/network/ping_ms").is_some_and(|x| x > lim(ping, ping * 0.8, Lag::Network)) {
        return Lag::Network;
    }
    if n(d, "/fps").is_some_and(|x| x > 0.0 && x < lim(PC_BAD, 35.0, Lag::Pc)) {
        return Lag::Pc;
    }
    Lag::Fine
}

fn lag_text(l: Lag, f: &Value) -> String {
    let v = |p: &str| n(f, &format!("/game/debug{p}")).unwrap_or(0.0).round() as i64;
    match l {
        Lag::Unknown => String::new(),
        Lag::Fine => "Server, connection and PC all look fine.".into(),
        Lag::Server => format!("It's the server, not your PC: the server runs at {} updates a second (30 is normal), your PC at {} FPS.", v("/server/fps"), v("/fps")),
        Lag::Network => format!("It's the connection, not your PC: ping {} ms, packet loss {}%.", v("/network/ping_ms"), v("/network/packet_loss_percent")),
        Lag::Pc => format!("It's your PC, not the server: {} FPS here, the server is fine at {} updates a second. The Boost page can help.", v("/fps"), v("/server/fps")),
    }
}

/// What the pages show ("flight" event), and what the copilot says.
#[derive(Default)]
pub struct Watch {
    // Pre-flight
    landed_since: Option<i64>,
    air_since: Option<i64>,
    ready: bool,
    said_takeoff: Option<i64>,
    // Repair and restock
    stock: std::collections::HashMap<String, Seen>,
    /// The ship flew, so the next landing is one.
    flew: bool,
    service_said: Option<i64>,
    gear_said: bool,
    // G-force
    /// Milliseconds at the limit; easing off takes them away again.
    g_held: i64,
    g_last: Option<i64>,
    g_said: Option<i64>,
    // Lag
    lag: Option<Lag>,
    lag_new: Option<(Lag, i64)>,
    /// When this slow spell began, when it was said last, and whether in this spell.
    lag_since: i64,
    lag_said: Option<i64>,
    lag_told: bool,
    // Helmet: the oxygen some seconds ago
    air: std::collections::VecDeque<(i64, f64)>,
    helmet_said: Option<i64>,
    // Air: what was said last, and what it might be changing to
    air_told: Option<String>,
    air_new: Option<(String, i64)>,
    last_view: Value,
}

const TAKEOFF_GAP: i64 = 60_000;

impl Watch {
    pub fn view(&self) -> Value {
        self.last_view.clone()
    }

    /// One frame. Returns the lines to say, and the new view when it changed.
    pub fn absorb(&mut self, f: &Value, cfg: &AlertSettings, now: i64) -> (Vec<String>, Option<Value>) {
        let mut out = vec![];
        let (w, lim) = (&cfg.wording, &cfg.limits);
        let (g_warn, g_hold) = (lim.get("g"), lim.get("g_hold"));
        let cooled = |t: Option<i64>, gap: i64| t.is_none_or(|t| now - t >= gap);

        // ---- pre-flight: said once, as the ship leaves the ground
        let v = f.pointer("/vehicle/state");
        let ship = v.is_some_and(|v| s(v, "/type") == "VEHICLE_TYPE_SPACESHIP");
        let pilot = matches!(s(f, "/actor/state/crew_role"), "ACTOR_CREW_ROLE_PILOT");
        let landed = v.and_then(|v| v.pointer("/flight/state/is_landed")).and_then(Value::as_bool);
        let mut checks = if ship { preflight(f, lim) } else { vec![] };
        // Only the pilot's list: a gunner sees the turret's weapons.
        let mut needs: Vec<String> = vec![];
        if ship && pilot {
            let seen = self.stock.entry(v.map(|v| s(v, "/class_name")).unwrap_or("").to_owned()).or_default();
            seen.note(stock_now(f), now);
            if let Some(h) = n(f, "/vehicle/state/health").filter(|h| *h < lim.share("repair_under")) {
                needs.push(format!("repair the hull, it's at {} percent", pct(h)));
            }
            for (c, need) in seen.checks(lim) {
                if !c.ok {
                    needs.push(need);
                }
                checks.push(c);
            }
            for (k, what) in [("hydrogen_fuel", "hydrogen"), ("quantum_fuel", "quantum fuel")] {
                if let Some(x) = n(f, &format!("/vehicle/state/flight/instruments/{k}")).filter(|x| *x < lim.share("fuel_low")) {
                    needs.push(format!("refuel, {what} is at {} percent", pct(x)));
                }
            }
        }
        match (ship && pilot, landed) {
            (true, Some(true)) => {
                let since = *self.landed_since.get_or_insert(now);
                self.air_since = None;
                self.gear_said = false;
                self.ready = now - since >= 3_000;
                if self.flew && now - since >= 2_000 {
                    self.flew = false;
                    if cfg.service && !needs.is_empty() && cooled(self.service_said, lim.ms("service_gap")) {
                        self.service_said = Some(now);
                        w.say(&mut out, "service", &[("needs", &listed(&needs))]);
                    }
                }
            }
            (true, Some(false)) => {
                self.landed_since = None;
                let since = *self.air_since.get_or_insert(now);
                self.flew |= now - since >= 5_000;
                if self.ready && now - since >= 700 {
                    self.ready = false;
                    let bad: Vec<&str> = checks.iter().filter(|c| !c.ok).map(|c| c.say.as_str()).collect();
                    if cfg.preflight && !bad.is_empty() && cooled(self.said_takeoff, TAKEOFF_GAP) {
                        self.said_takeoff = Some(now);
                        w.say(&mut out, "preflight", &[("problems", &bad.join(", "))]);
                    }
                }
                let gear = s(f, "/vehicle/state/flight/state/gear") == "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED";
                if cfg.preflight && gear && !self.gear_said && now - since >= 12_000 && n(f, "/vehicle/state/flight/instruments/speed").is_some_and(|x| x > lim.get("gear_speed")) {
                    self.gear_said = true;
                    w.say(&mut out, "gear", &[]);
                }
            }
            _ => {
                self.landed_since = None;
                self.air_since = None;
                self.ready = false;
                self.gear_said = false;
                self.flew = false;
            }
        }

        // ---- G-force: held at the limit long enough to black out. The game doesn't tell when that
        // is near (it also depends on the suit), so the standard is an estimate.
        let g = n(f, "/vehicle/state/flight/instruments/g_meter/current");
        let peak = n(f, "/vehicle/state/flight/instruments/g_meter/max");
        let level = match g.map(f64::abs) {
            Some(x) if x >= g_warn => 2,
            Some(x) if x >= g_warn * 0.75 => 1,
            _ => 0,
        };
        // A gap in the data counts for half a second at most.
        let step = self.g_last.replace(now).map_or(0, |t| (now - t).clamp(0, 500));
        let hold = (g_hold * 1000.0) as i64;
        self.g_held = match (g, level) {
            (None, _) => 0,
            (_, 2) => (self.g_held + step).min(hold),
            _ => (self.g_held - step).max(0),
        };
        // A gunner can't ease off.
        let gunner = s(f, "/actor/state/crew_role") == "ACTOR_CREW_ROLE_GUNNER" || s(f, "/actor/state/operator_mode") == "ACTOR_OPERATOR_MODE_TURRET";
        if cfg.gforce && !gunner && level == 2 && self.g_held >= hold && cooled(self.g_said, lim.ms("g_gap")) {
            self.g_said = Some(now);
            w.say(&mut out, "gforce", &[("g", &g.unwrap_or(0.0).abs().round().to_string())]);
        }

        // ---- lag: the same answer for 6 seconds
        let was = self.lag.unwrap_or(Lag::Unknown);
        let is = lag_now(f, was, lim);
        if is == was {
            self.lag_new = None;
        } else {
            let since = match self.lag_new {
                Some((l, t)) if l == is => t,
                _ => {
                    self.lag_new = Some((is, now));
                    now
                }
            };
            if matches!((was, is), (Lag::Unknown, Lag::Fine) | (_, Lag::Unknown)) || now - since >= 6_000 {
                self.lag = Some(is);
                self.lag_new = None;
                self.lag_since = since;
                self.lag_told = false;
            }
        }
        // Said once it has lasted, and again now and then while it goes on.
        let slow = self.lag.unwrap_or(Lag::Unknown);
        let again = lim.ms("lag_again");
        if cfg.lag && slow == is && matches!(slow, Lag::Server | Lag::Network) && now - self.lag_since >= lim.ms("lag_hold") {
            // A new spell right after the last one isn't news either.
            let due = if self.lag_told { again > 0 && cooled(self.lag_said, again) } else { cooled(self.lag_said, if again > 0 { again } else { 5 * 60_000 }) };
            if due {
                self.lag_said = Some(now);
                self.lag_told = true;
                let time = about_time((now - self.lag_since) as f64 / 1000.0);
                match slow {
                    Lag::Server => w.say(&mut out, "lag_server", &[("updates", &n(f, "/game/debug/server/fps").unwrap_or(0.0).round().to_string()), ("time", &time)]),
                    _ => w.say(&mut out, "lag_network", &[("time", &time)]),
                }
            }
        }

        // ---- helmet: nothing to breathe outside and oxygen going down. The game doesn't say
        // whether the helmet is on, so this is a reminder, not a fact.
        let no_air = f.pointer("/actor/environment/breathable_atmosphere").and_then(Value::as_bool) == Some(false);
        let o2 = gauge(f, "oxygen").filter(|_| no_air && gauge(f, "health").is_none_or(|h| h > 0.0));
        match o2 {
            Some(o) => {
                if self.air.back().is_none_or(|(t, _)| now - t >= 250) {
                    self.air.push_back((now, o));
                }
                while self.air.front().is_some_and(|(t, _)| now - t > 5_000) {
                    self.air.pop_front();
                }
                let top = self.air.iter().map(|x| x.1).fold(0.0, f64::max);
                if cfg.helmet && top - o >= 0.03 && cooled(self.helmet_said, lim.ms("helmet_gap")) {
                    self.helmet_said = Some(now);
                    w.say(&mut out, "helmet", &[]);
                }
            }
            None => self.air.clear(),
        }

        // ---- the air, on foot or floating, when the advice changes and stays for 3 seconds
        // (doors and airlocks flicker). In a seat it's the cockpit's air, which says nothing new.
        let air = air_words(f, w, lim);
        let out_there = matches!(s(f, "/actor/state/locomotion"), "ACTOR_LOCOMOTION_STATE_ON_FOOT" | "ACTOR_LOCOMOTION_STATE_EVA") && gauge(f, "health").is_none_or(|h| h > 0.0);
        match air.as_ref().filter(|(c, _)| out_there && self.air_told.as_ref() != Some(c)) {
            Some((code, words)) => {
                let since = match &self.air_new {
                    Some((c, t)) if c == code => *t,
                    _ => {
                        self.air_new = Some((code.clone(), now));
                        now
                    }
                };
                if now - since >= 3_000 {
                    self.air_told = Some(code.clone());
                    self.air_new = None;
                    if cfg.air && !words.is_empty() {
                        out.push(words.clone());
                    }
                }
            }
            None => self.air_new = None,
        }

        let lag = self.lag.unwrap_or(Lag::Unknown);
        let view = json!({
            "landed": landed, "ship": ship, "checks": checks,
            "g": g.map(|x| (x * 10.0).round() / 10.0), "gMax": peak.map(|x| (x * 10.0).round() / 10.0), "gWarn": g_warn, "gHold": g_hold, "gLevel": level,
            // The figures move every second: only the answer and its text when it is lag.
            "air": air.as_ref().map(|a| &a.0), "temp": n(f, "/actor/environment/external_temperature").map(f64::round),
            "lag": lag, "lagText": lag_text(lag, f),
        });
        let changed = view != self.last_view;
        if changed {
            self.last_view = view.clone();
        }
        (out, changed.then_some(view))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ship(landed: bool) -> Value {
        json!({ "actor": { "state": { "crew_role": "ACTOR_CREW_ROLE_PILOT" }, "vitals": {} },
            "vehicle": { "state": { "type": "VEHICLE_TYPE_SPACESHIP", "health": 1.0, "doors": { "open_state": "DOOR_OPEN_STATE_CLOSED" }, "shields": { "level": 1.0 },
                "power": { "shield_generators": true, "engines": true, "powerplants": true, "life_support": true },
                "flight": { "state": { "is_landed": landed, "gear": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED" }, "instruments": { "speed": 10.0, "hydrogen_fuel": 0.9, "g_meter": { "current": 1.0, "max": 2.0 } } } } } })
    }
    fn go(w: &mut Watch, from: i64, to: i64, f: &Value) -> Vec<String> {
        (from..to).step_by(50).flat_map(|t| w.absorb(f, &AlertSettings::default(), t).0).collect()
    }

    #[test]
    fn takeoff_with_doors_open_and_low_fuel_is_said_once() {
        let mut w = Watch::default();
        let mut bad = ship(true);
        bad["vehicle"]["state"]["doors"]["open_state"] = json!("DOOR_OPEN_STATE_OPENED");
        bad["vehicle"]["state"]["power"]["shield_generators"] = json!(false);
        bad["vehicle"]["state"]["flight"]["instruments"]["hydrogen_fuel"] = json!(0.18);
        assert!(go(&mut w, 0, 5_000, &bad).is_empty(), "nothing is said while still landed");
        assert_eq!(w.view()["checks"].as_array().unwrap().iter().filter(|c| c["ok"] == false).count(), 3);
        bad["vehicle"]["state"]["flight"]["state"]["is_landed"] = json!(false);
        assert_eq!(go(&mut w, 5_000, 15_000, &bad), ["Check before you go: doors open, shields off, hydrogen at 18 percent."]);
        // All fine: quiet. Getting into a ship that already flies: quiet.
        let mut w = Watch::default();
        go(&mut w, 0, 5_000, &ship(true));
        assert!(go(&mut w, 5_000, 9_000, &ship(false)).is_empty());
        assert!(go(&mut Watch::default(), 0, 9_000, &bad).is_empty());
    }

    #[test]
    fn landing_reminds_to_repair_and_restock() {
        let at = |landed: bool, hull: f64, racks: usize, decoys: u32, noise: u32| {
            let mut f = ship(landed);
            f["vehicle"]["state"]["class_name"] = json!("TEST");
            f["vehicle"]["state"]["health"] = json!(hull);
            let gun = json!({ "name": "CF-337 Panther Repeater" });
            f["weapons"] = json!({ "weapons": std::iter::once(gun).chain((0..racks).map(|_| json!({ "name": "MSD-423 Missile Rack" }))).collect::<Vec<_>>(),
                "countermeasures": [{ "type": "COUNTERMEASURE_TYPE_DECOY", "amount": decoys }, { "type": "COUNTERMEASURE_TYPE_NOISE", "amount": noise }] });
            f
        };
        let mut w = Watch::default();
        go(&mut w, 0, 10_000, &at(false, 1.0, 4, 24, 10));
        assert!(go(&mut w, 10_000, 20_000, &at(true, 0.99, 4, 20, 10)).is_empty(), "nothing needed");
        // A half filled list for a moment is no news.
        go(&mut w, 20_000, 30_000, &at(false, 0.9, 4, 20, 10));
        go(&mut w, 30_000, 31_000, &at(false, 0.9, 0, 0, 0));
        assert!(go(&mut w, 31_000, 40_000, &at(true, 0.9, 4, 20, 10)).is_empty());
        // After a fight.
        go(&mut w, 40_000, 60_000, &at(false, 0.71, 1, 3, 0));
        let hurt = at(true, 0.71, 1, 3, 0);
        assert_eq!(go(&mut w, 60_000, 90_000, &hurt), ["While you're down: repair the hull, it's at 71 percent, restock missiles, 1 of 4 left, restock decoys, 3 left, and restock noise, none left."]);
        let bad = |w: &Watch| w.view()["checks"].as_array().unwrap().iter().filter(|c| c["ok"] == false).map(|c| c["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(bad(&w), ["missiles", "decoys", "noise"]);
        // Leaving like that: part of the check before takeoff.
        assert_eq!(go(&mut w, 90_000, 100_000, &at(false, 0.71, 1, 3, 0)), ["Check before you go: 1 of 4 missiles left, 3 decoys left, no noise left."]);
        assert!(go(&mut w, 100_000, 110_000, &hurt).is_empty(), "said a moment ago");
        // Restocked and repaired.
        go(&mut w, 110_000, 120_000, &at(true, 1.0, 4, 24, 10));
        assert!(bad(&w).is_empty());
        // Another ship without missiles, and one only sat in: quiet.
        let mut w = Watch::default();
        go(&mut w, 0, 10_000, &at(false, 1.0, 0, 24, 10));
        assert!(go(&mut w, 10_000, 20_000, &at(true, 1.0, 0, 24, 10)).is_empty());
        assert!(go(&mut Watch::default(), 0, 20_000, &hurt).is_empty());
    }

    #[test]
    fn gear_left_down_is_said_once_per_flight() {
        let mut w = Watch::default();
        let mut f = ship(false);
        f["vehicle"]["state"]["flight"]["state"]["gear"] = json!("VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED");
        f["vehicle"]["state"]["flight"]["instruments"]["speed"] = json!(300.0);
        assert_eq!(go(&mut w, 0, 60_000, &f), ["Your landing gear is still down."]);
    }

    #[test]
    fn high_g_warns_only_when_a_blackout_is_near() {
        let mut w = Watch::default();
        let at = |g: f64| {
            let mut f = ship(false);
            f["vehicle"]["state"]["flight"]["instruments"]["g_meter"] = json!({ "current": g, "max": 12.0 });
            f
        };
        assert!(go(&mut w, 0, 60_000, &at(8.0)).is_empty(), "a hard turn, however long");
        assert_eq!(w.view()["gLevel"], 1);
        assert!(go(&mut w, 60_000, 62_000, &at(11.0)).is_empty(), "a short peak");
        assert!(go(&mut w, 62_000, 70_000, &at(3.0)).is_empty());
        assert!(go(&mut w, 70_000, 72_500, &at(-10.4)).is_empty(), "not held long enough yet");
        // A blink below the limit doesn't start it over.
        assert!(go(&mut w, 72_500, 72_700, &at(8.5)).is_empty());
        assert_eq!(go(&mut w, 72_700, 90_000, &at(-10.4)), ["Ease off, 10 G. You may black out."]);
        assert!(go(&mut w, 90_000, 180_000, &at(10.4)).is_empty(), "once per fight");
        let mut gunner = at(11.0);
        gunner["actor"]["state"]["crew_role"] = json!("ACTOR_CREW_ROLE_GUNNER");
        assert!(go(&mut Watch::default(), 0, 20_000, &gunner).is_empty(), "only the pilot can ease off");
        // Not for the same G when the player takes more.
        let mut w = Watch::default();
        let mut own = AlertSettings::default();
        own.limits.0.insert("g".into(), 13.0);
        assert!((0..400).all(|i| w.absorb(&at(11.0), &own, i * 50).0.is_empty()));
    }

    #[test]
    fn the_old_g_limit_is_raised_once() {
        let p = std::env::temp_dir().join(format!("scdash-g-{}.json", std::process::id()));
        let read = |t: &str| {
            std::fs::write(&p, t).unwrap();
            crate::org::read_config(&p).copilot.alerts.limits.get("g")
        };
        assert_eq!(read(r#"{"copilot":{"gWarn":6.0}}"#), 9.0);
        assert_eq!(read(r#"{"copilot":{"gWarn":7.5}}"#), 7.5, "the player's own");
        assert_eq!(read(r#"{"copilot":{"gWarn":6.0,"gHold":3.0}}"#), 6.0, "chosen since");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn lag_names_the_right_culprit() {
        let dbg = |fps: f64, server: f64, ping: f64| json!({ "game": { "debug": { "fps": fps, "server": { "fps": server }, "network": { "ping_ms": ping, "packet_loss_percent": 0.0 } } } });
        assert_eq!(lag_now(&json!({}), Lag::Fine, &Limits::default()), Lag::Unknown);
        assert_eq!(lag_now(&dbg(70.0, 28.0, 40.0), Lag::Fine, &Limits::default()), Lag::Fine);
        assert_eq!(lag_now(&dbg(20.0, 5.0, 40.0), Lag::Fine, &Limits::default()), Lag::Server);
        assert_eq!(lag_now(&dbg(20.0, 28.0, 40.0), Lag::Fine, &Limits::default()), Lag::Pc);
        assert_eq!(lag_now(&dbg(70.0, 28.0, 400.0), Lag::Fine, &Limits::default()), Lag::Network);
        assert_eq!(lag_now(&dbg(70.0, 12.0, 40.0), Lag::Server, &Limits::default()), Lag::Server, "not over yet");
        let mut w = Watch::default();
        go(&mut w, 0, 1_000, &dbg(70.0, 28.0, 40.0));
        assert!(go(&mut w, 1_000, 200_000, &dbg(70.0, 5.0, 40.0)).is_empty(), "not for a few minutes");
        assert_eq!(w.view()["lag"], "server", "shown at once");
        assert!(go(&mut w, 200_000, 203_000, &dbg(70.0, 28.0, 40.0)).is_empty(), "a blink doesn't end it");
        assert_eq!(go(&mut w, 203_000, 1_000_000, &dbg(70.0, 5.0, 40.0)), ["The lag is the server, not your PC. It has run at about 5 updates a second for 5 minutes."]);
        assert_eq!(go(&mut w, 1_000_000, 1_300_000, &dbg(70.0, 5.0, 40.0)).len(), 1, "again after 15 minutes");
        // The player's own: under 20 updates, after one minute, once.
        let mut own = AlertSettings::default();
        own.limits.0.extend([("server_fps".to_owned(), 20.0), ("lag_hold".to_owned(), 1.0), ("lag_again".to_owned(), 0.0)]);
        let mut w = Watch::default();
        let said: Vec<String> = (0..72_000).flat_map(|i| w.absorb(&dbg(70.0, if i < 100 { 28.0 } else { 18.0 }, 40.0), &own, i * 50).0).collect();
        assert_eq!(said, ["The lag is the server, not your PC. It has run at about 18 updates a second for 60 seconds."]);
    }

    #[test]
    fn air_is_told_when_it_changes() {
        let f = |air: bool, t: f64, seat: bool| json!({ "actor": { "state": { "locomotion": if seat { "ACTOR_LOCOMOTION_STATE_SEATED" } else { "ACTOR_LOCOMOTION_STATE_ON_FOOT" } }, "environment": { "breathable_atmosphere": air, "external_temperature": t, "ambient_radiation_rate": 0.0 } } });
        let mut w = Watch::default();
        assert_eq!(go(&mut w, 0, 30_000, &f(true, 21.0, false)), ["The air is breathable here, 21 degrees. It's safe without a helmet."]);
        assert!(go(&mut w, 30_000, 60_000, &f(false, 0.0, true)).is_empty(), "in a seat");
        assert!(go(&mut w, 60_000, 62_000, &f(false, 0.0, false)).is_empty(), "an airlock");
        assert!(go(&mut w, 62_000, 70_000, &f(true, 25.0, false)).is_empty(), "same advice, other temperature");
        assert_eq!(go(&mut w, 70_000, 90_000, &f(false, -80.0, false)), ["Be careful: you can't breathe here, and it's very cold, -80 degrees. Keep your helmet on."]);
        assert!(crate::copilot::answer(crate::copilot::Query::Air, Some(&f(true, 60.0, true))).contains("very hot, 60 degrees"));
    }

    #[test]
    fn helmet_only_without_air_and_with_oxygen_dropping() {
        let f = |air: bool, o2: f64| json!({ "actor": { "environment": { "breathable_atmosphere": air }, "vitals": { "oxygen": { "current": o2, "max": 100.0 }, "health": { "current": 100.0, "max": 100.0 } } } });
        let falling = |air: bool| {
            let mut w = Watch::default();
            (0..200).flat_map(|i| w.absorb(&f(air, 100.0 - i as f64 * 0.1), &AlertSettings::default(), i * 50).0).collect::<Vec<_>>()
        };
        assert_eq!(falling(false).len(), 1);
        assert!(falling(true).is_empty());
        assert!(go(&mut Watch::default(), 0, 20_000, &f(false, 60.0)).is_empty(), "steady oxygen: the helmet works");
    }
}
