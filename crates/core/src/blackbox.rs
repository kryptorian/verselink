//! Black box: the last minute of the player's own telemetry, kept in memory and saved on this PC
//! when they die, go down, or their ship or body takes heavy damage. The Gallery plays it back.
//! It only listens: nothing is sent anywhere and nothing is ever pressed in the game.
//! The game says neither who did it nor what hit, so the likely cause is always given as a guess.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Shown before and after the moment itself.
pub const BEFORE_MS: i64 = 60_000;
pub const AFTER_MS: i64 = 8_000;
const STEP_MS: i64 = 100;
/// The minute kept in memory reaches this far back, so it can be saved for a video the player's
/// recorder saved a few minutes ago.
const KEEP_FAST_MS: i64 = crate::clips::JUST_SAVED_MS + BEFORE_MS + AFTER_MS + 5_000;
/// Food, water, health and oxygen are also kept at one reading per 10 s for half an hour.
const SLOW_STEP_MS: i64 = 10_000;
const SLOW_MS: i64 = 30 * 60_000;
/// After heavy damage, the same kind of trouble isn't saved again for this long.
const DAMAGE_GAP_MS: i64 = 45_000;
/// The game can report one death twice (an event and a counter).
const SAME_DEATH_MS: i64 = 12_000;
/// Saved recordings kept; older ones go first. The ones the player marked "keep" don't count.
pub const KEEP: usize = 40;

/// Warning lights, two bits each in `Sample::w`: 0 fine, 1 minor, 2 major.
pub const LIGHTS: [(&str, &str); 10] = [
    ("pwr", "Power"), ("wpn", "Weapons"), ("thr", "Thrusters"), ("shld", "Shields"), ("cool", "Cooling"),
    ("qdrv", "Quantum drive"), ("radr", "Radar"), ("prox", "Proximity"), ("hit", "Taking hits"), ("misl", "Missile"),
];
const PROX: usize = 7;
const HIT: usize = 8;
const MISL: usize = 9;

fn light(w: u32, i: usize) -> u32 {
    (w >> (i * 2)) & 3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The player pressed "Save the last minute".
    Manual,
    /// Lost a lot of health at once.
    Injury,
    /// The ship lost a lot of hull at once.
    Damage,
    /// Hull lost together with a sudden stop.
    Crash,
    Destroyed,
    Downed,
    Dead,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sample {
    /// Milliseconds from the moment itself (negative = before).
    pub t: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ground: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub climb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hdg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub air: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub g: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hull: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shield: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuel: Option<f64>,
    /// Warning lights, see LIGHTS.
    #[serde(skip_serializing_if = "is0")]
    pub w: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub o2: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub food: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub water: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heart: Option<f64>,
    /// Index into `BlackBox::ships`; none = on foot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ship: Option<usize>,
    #[serde(skip_serializing_if = "is_false")]
    pub quantum: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub landed: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub gear: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub shields_off: bool,
}

fn is0(v: &u32) -> bool {
    *v == 0
}
fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slow {
    pub t: i64,
    pub hp: Option<f64>,
    pub o2: Option<f64>,
    pub food: Option<f64>,
    pub water: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ship {
    pub name: String,
    pub class_name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

/// One line in the list of what happened. `sev`: 0 note, 1 minor, 2 major, 3 the moment itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub t: i64,
    pub text: String,
    pub sev: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlackBox {
    pub v: u8,
    pub id: String,
    pub kind: Kind,
    /// Wall clock of the moment.
    pub at_ms: i64,
    /// Made by the demo journey or the example, not by the game.
    #[serde(default)]
    pub demo: bool,
    #[serde(default)]
    pub keep: bool,
    #[serde(default)]
    pub place: String,
    /// What it looked like, as a guess. Empty = not clear from the telemetry.
    #[serde(default)]
    pub cause: String,
    /// A video the player linked by hand ("" = find it by time, "none" = no video).
    #[serde(default)]
    pub clip: String,
    #[serde(default)]
    pub ships: Vec<Ship>,
    pub samples: Vec<Sample>,
    #[serde(default)]
    pub slow: Vec<Slow>,
    #[serde(default)]
    pub marks: Vec<Mark>,
    /// Only in memory: the player hasn't said yet that they want it.
    #[serde(skip_deserializing, skip_serializing_if = "is_false")]
    pub unsaved: bool,
}

impl BlackBox {
    /// Name of the ship the player was in at the moment (or last before it).
    pub fn ship(&self) -> String {
        let i = self.samples.iter().rev().filter(|s| s.t <= 0 && s.t > -15_000).find_map(|s| s.ship);
        i.and_then(|i| self.ships.get(i)).map(|s| s.name.clone()).unwrap_or_default()
    }

    /// What the Gallery's list shows: no samples, only small curves.
    pub fn summary(&self) -> Value {
        const N: usize = 48;
        let curve = |get: fn(&Sample) -> Option<f64>| -> Vec<Option<f64>> {
            let (Some(a), Some(b)) = (self.samples.first(), self.samples.last()) else { return vec![] };
            let span = (b.t - a.t).max(1);
            let mut out = vec![None; N];
            for s in &self.samples {
                let i = (((s.t - a.t) * N as i64) / (span + 1)) as usize;
                if let Some(v) = get(s) {
                    out[i.min(N - 1)] = Some(v);
                }
            }
            out
        };
        json!({
            "id": self.id, "kind": self.kind, "atMs": self.at_ms, "demo": self.demo, "keep": self.keep, "unsaved": self.unsaved,
            "place": self.place, "cause": self.cause, "ship": self.ship(),
            "from": self.samples.first().map(|s| s.t), "to": self.samples.last().map(|s| s.t),
            "speed": curve(|s| s.speed), "hull": curve(|s| s.hull), "hp": curve(|s| s.hp),
        })
    }
}

// ---------------------------------------------------------------- recording

struct Pending {
    kind: Kind,
    at: i64,
    wall: i64,
    until: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Auto {
    #[default]
    Save,
    Ask,
    Off,
}

impl Auto {
    pub fn named(s: &str) -> Self {
        match s {
            "ask" => Auto::Ask,
            "off" => Auto::Off,
            _ => Auto::Save,
        }
    }
}

/// This many recordings wait for an answer at most; the oldest goes first.
const WAITING: usize = 10;

/// `now` is any steadily rising millisecond clock; `wall` is the time of day.
#[derive(Default)]
pub struct Recorder {
    dir: Option<PathBuf>,
    pub demo: bool,
    pub on: bool,
    /// Also save heavy damage and injuries (not only deaths and going down).
    pub damage: bool,
    /// Deaths, crashes and the like: saved by themselves, asked about first, or left alone.
    pub auto: Auto,
    /// What the player hasn't saved yet, newest first. Never written to disk.
    waiting: VecDeque<BlackBox>,
    fast: VecDeque<Sample>,
    slow: VecDeque<Slow>,
    ships: Vec<Ship>,
    place: String,
    /// Warnings seen since the last kept sample, so a short flash isn't missed.
    w: u32,
    pending: Option<Pending>,
    last: Option<(Kind, i64)>,
    /// When the player last saved by hand, so one press never saves twice.
    pub by_hand: Option<i64>,
    /// Kills the player called out: when, and how many in a row.
    kills: VecDeque<(i64, u32)>,
}

fn n(f: &Value, p: &str) -> Option<f64> {
    f.pointer(p).and_then(Value::as_f64).filter(|v| v.is_finite())
}
fn round(v: f64, k: f64) -> f64 {
    (v * k).round() / k
}
fn gauge(f: &Value, g: &str) -> Option<f64> {
    let m = n(f, &format!("/actor/vitals/{g}/max")).filter(|m| *m > 0.0)?;
    Some(round((n(f, &format!("/actor/vitals/{g}/current"))? / m).clamp(0.0, 1.0), 1000.0))
}

impl Recorder {
    /// `dir`: where recordings are saved; `None` keeps nothing.
    pub fn new(dir: Option<PathBuf>, demo: bool) -> Self {
        Self { dir, demo, on: true, damage: true, ..Default::default() }
    }

    pub fn recording(&self) -> bool {
        self.fast.len() > 10
    }

    /// The player called out a kill.
    pub fn kill(&mut self, now: i64, row: u32) {
        self.kills.push_back((now, row));
        self.kills.retain(|k| now - k.0 <= KEEP_FAST_MS);
    }

    /// The last one wasn't one.
    pub fn no_kill(&mut self) {
        self.kills.pop_back();
    }

    pub fn waiting(&self) -> impl Iterator<Item = &BlackBox> {
        self.waiting.iter()
    }

    pub fn waiting_mut(&mut self, id: &str) -> Option<&mut BlackBox> {
        self.waiting.iter_mut().find(|b| b.id == id)
    }

    /// The player doesn't want it.
    pub fn forget(&mut self, id: &str) -> bool {
        let n = self.waiting.len();
        self.waiting.retain(|b| b.id != id);
        self.waiting.len() < n
    }

    /// The player wants it: now it is written to disk.
    pub fn save_waiting(&mut self, id: &str) -> Result<bool, String> {
        let Some(b) = self.waiting.iter().find(|b| b.id == id) else { return Ok(false) };
        if let Some(dir) = &self.dir {
            save(dir, &BlackBox { unsaved: false, ..b.clone() })?;
            prune(dir);
        }
        Ok(self.forget(id))
    }

    /// Changes what is recorded. Switching it off also forgets the minute in memory.
    pub fn set(&mut self, on: bool, damage: bool) {
        self.on = on;
        self.damage = damage;
        if !on {
            self.fast.clear();
            self.slow.clear();
            self.pending = None;
        }
    }

    fn sample(&mut self, f: &Value) -> Sample {
        let mut s = Sample { hp: gauge(f, "health"), o2: gauge(f, "oxygen"), food: gauge(f, "hunger"), water: gauge(f, "thirst"), heart: n(f, "/actor/vitals/heart_rate").map(f64::round), ..Default::default() };
        let Some(v) = f.pointer("/vehicle/state") else { return s };
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let ship = Ship { name: text("name"), class_name: text("class_name"), kind: text("type") };
        let i = self.ships.iter().position(|x| *x == ship).unwrap_or_else(|| {
            self.ships.push(ship);
            self.ships.len() - 1
        });
        s.ship = Some(i);
        let ins = |k: &str| n(v, &format!("/flight/instruments/{k}"));
        s.speed = ins("speed").map(|x| round(x, 10.0));
        s.alt = ins("altitude").map(f64::round);
        // Only near a planet or moon: the game gives an altitude just there.
        if s.alt.is_some() {
            s.ground = ins("radar_altitude").map(|x| round(x, 10.0));
            s.climb = ins("vertical_speed_indicator").map(|x| round(x, 10.0));
        }
        s.hdg = ins("heading").map(f64::round);
        s.air = ins("atmospheric_density").map(|x| round(x, 100.0));
        s.g = ins("g_meter/current").map(|x| round(x, 100.0));
        s.boost = ins("boost/reserves").map(|x| round(x, 100.0));
        s.fuel = ins("hydrogen_fuel").map(|x| round(x, 100.0));
        s.hull = n(v, "/health").map(|x| round(x, 1000.0));
        s.shield = n(v, "/shields/level").map(|x| round(x, 100.0));
        s.faces = v.pointer("/shields/faces").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).map(|x| round(x, 100.0)).collect()).unwrap_or_default();
        s.quantum = v.pointer("/quantum_travel/state").and_then(Value::as_str) == Some("QUANTUM_TRAVEL_STATE_TRAVELING");
        s.landed = v.pointer("/flight/state/is_landed").and_then(Value::as_bool).unwrap_or(false);
        s.gear = v.pointer("/flight/state/gear").and_then(Value::as_str) == Some("VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED");
        s.shields_off = v.pointer("/power/shield_generators").and_then(Value::as_bool) == Some(false) || v.pointer("/master_mode/mode").and_then(Value::as_str) == Some("VEHICLE_MASTER_MODE_NAVIGATION");
        for (i, (k, _)) in LIGHTS.iter().enumerate() {
            let st = v.pointer(&format!("/annunciators/{k}")).and_then(Value::as_str).unwrap_or("");
            let sev = if st.contains("MAJOR") { 2 } else { st.contains("MINOR") as u32 };
            s.w |= sev << (i * 2);
        }
        s
    }

    pub fn absorb(&mut self, f: &Value, now: i64, wall: i64) {
        if !self.on {
            return;
        }
        let mut s = self.sample(f);
        s.t = now;
        for i in 0..LIGHTS.len() {
            let m = light(self.w, i).max(light(s.w, i));
            self.w = (self.w & !(3 << (i * 2))) | (m << (i * 2));
        }
        let place = crate::copilot::place(f);
        if !place.is_empty() {
            self.place = place;
        }
        let mut respawned = false;
        for e in f.pointer("/events/events").and_then(Value::as_array).into_iter().flatten() {
            match e.get("type").and_then(Value::as_str).unwrap_or("") {
                "GAME_EVENT_TYPE_ACTOR_DEAD" => self.trigger(Kind::Dead, now, wall),
                "GAME_EVENT_TYPE_ACTOR_DOWNED" => self.trigger(Kind::Downed, now, wall),
                "GAME_EVENT_TYPE_ACTOR_RESPAWN" => respawned = true,
                _ => {}
            }
        }
        if let Some(k) = self.damage_now(&s, now) {
            self.trigger(k, now, wall);
        }
        // Back alive: the story is over, the seconds after it belong to the next one.
        if respawned {
            if let Some(p) = self.pending.as_mut().filter(|p| p.kind == Kind::Dead) {
                p.until = now;
                return;
            }
        }
        if self.fast.back().is_none_or(|l| now - l.t >= STEP_MS - 5) {
            s.w = std::mem::take(&mut self.w);
            if self.slow.back().is_none_or(|l| now - l.t >= SLOW_STEP_MS) {
                self.slow.push_back(Slow { t: now, hp: s.hp, o2: s.o2, food: s.food, water: s.water });
            }
            self.fast.push_back(s);
        }
        while self.fast.front().is_some_and(|x| now - x.t > KEEP_FAST_MS) {
            self.fast.pop_front();
        }
        while self.slow.front().is_some_and(|x| now - x.t > SLOW_MS) {
            self.slow.pop_front();
        }
    }

    /// Heavy damage in the last three seconds, in the same ship (changing ships is no damage).
    fn damage_now(&self, s: &Sample, now: i64) -> Option<Kind> {
        if !self.damage {
            return None;
        }
        let recent = |ms: i64| self.fast.iter().rev().take_while(move |x| now - x.t <= ms);
        if let (Some(ship), Some(h)) = (s.ship, s.hull) {
            let same = || recent(3000).take_while(|x| x.ship == Some(ship));
            let top = same().filter_map(|x| x.hull).fold(h, f64::max);
            if h <= 0.02 && top > 0.05 {
                return Some(Kind::Destroyed);
            }
            let fast = same().filter(|x| now - x.t <= 1500 && !x.quantum).filter_map(|x| x.speed).fold(0.0, f64::max);
            if top - h >= 0.08 && fast >= 50.0 && s.speed.is_some_and(|v| v < fast * 0.4) {
                return Some(Kind::Crash);
            }
            if top - h >= 0.25 {
                return Some(Kind::Damage);
            }
        }
        let hp = s.hp?;
        let top = recent(3000).filter_map(|x| x.hp).fold(hp, f64::max);
        (top - hp >= 0.35).then_some(Kind::Injury)
    }

    /// "Save the last minute" for a moment `ago` ms back (0 = now). False: that isn't in memory.
    pub fn save_last(&mut self, now: i64, wall: i64, ago: i64) -> bool {
        let at = now - ago;
        if ago > 0 {
            if self.pending.is_some() || self.fast.iter().filter(|s| s.t <= at && s.t > at - BEFORE_MS).count() < 10 {
                return false;
            }
            self.pending = Some(Pending { kind: Kind::Manual, at, wall: wall - ago, until: now.min(at + AFTER_MS) });
        } else {
            self.trigger(Kind::Manual, now, wall);
        }
        true
    }

    pub fn trigger(&mut self, kind: Kind, now: i64, wall: i64) {
        if !self.on || self.fast.is_empty() || (self.auto == Auto::Off && kind != Kind::Manual) {
            return;
        }
        if let Some(p) = &mut self.pending {
            // Worse than what is being saved already: the recording becomes about that.
            if kind > p.kind {
                *p = Pending { kind, at: now, wall, until: now + AFTER_MS };
            }
            return;
        }
        if let Some((k, at)) = self.last {
            let gap = if kind >= Kind::Downed { SAME_DEATH_MS } else { DAMAGE_GAP_MS };
            if kind != Kind::Manual && k != Kind::Manual && kind <= k && now - at < gap {
                return;
            }
        }
        self.pending = Some(Pending { kind, at: now, wall, until: if kind == Kind::Manual { now } else { now + AFTER_MS } });
    }

    /// Saves the recording once its last seconds are in (also when the game stopped sending).
    /// `flush` saves right away: the app is closing.
    pub fn tick(&mut self, now: i64, flush: bool) -> Option<BlackBox> {
        if self.pending.as_ref().is_none_or(|p| now < p.until && !flush) {
            return None;
        }
        let p = self.pending.take()?;
        self.last = Some((p.kind, p.at));
        let mut b = self.build(&p);
        if self.auto == Auto::Ask && b.kind != Kind::Manual {
            b.unsaved = true;
            self.waiting.push_front(b.clone());
            self.waiting.truncate(WAITING);
            return Some(b);
        }
        if let Some(dir) = &self.dir {
            if let Err(e) = save(dir, &b) {
                println!("[blackbox] not saved: {e}");
                return None;
            }
            prune(dir);
        }
        Some(b)
    }

    fn build(&self, p: &Pending) -> BlackBox {
        let mut samples: Vec<Sample> = self.fast.iter().filter(|s| s.t >= p.at - BEFORE_MS && s.t <= p.until).cloned().collect();
        for s in &mut samples {
            s.t -= p.at;
        }
        let slow = self.slow.iter().map(|s| Slow { t: s.t - p.at, ..s.clone() }).collect();
        let mut marks = marks(&samples, p.kind);
        let kills = self.kills.iter().filter(|k| k.0 >= p.at - BEFORE_MS && k.0 <= p.until);
        marks.extend(kills.map(|(t, row)| Mark { t: t - p.at, text: if *row > 1 { format!("Kill, {row} in a row") } else { "Kill".into() }, sev: 0 }));
        marks.sort_by_key(|m| m.t);
        BlackBox {
            v: 1,
            id: format!("{}", p.wall),
            kind: p.kind,
            at_ms: p.wall,
            demo: self.demo,
            keep: false,
            place: self.place.clone(),
            cause: cause(&samples, p.kind),
            clip: String::new(),
            ships: self.ships.clone(),
            samples,
            slow,
            marks,
            unsaved: false,
        }
    }
}

// ---------------------------------------------------------------- what happened

fn moment(kind: Kind) -> &'static str {
    match kind {
        Kind::Dead => "You died",
        Kind::Downed => "You went down",
        Kind::Destroyed => "Ship destroyed",
        Kind::Crash => "Crash",
        Kind::Damage => "Heavy hull damage",
        Kind::Injury => "Heavy injury",
        Kind::Manual => "Saved by you",
    }
}

fn marks(samples: &[Sample], kind: Kind) -> Vec<Mark> {
    let mut out: Vec<Mark> = vec![];
    let mut last_light = [i64::MIN / 2; 10];
    let mut g_said = i64::MIN / 2;
    for (i, pair) in samples.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        let mut say = |text: String, sev: u8| out.push(Mark { t: b.t, text, sev });
        let same = a.ship.is_some() && a.ship == b.ship;
        match (a.ship, b.ship) {
            (None, Some(_)) => say("Took a seat".into(), 0),
            (Some(_), None) => say("Left the seat, or lost the ship".into(), 0),
            _ => {}
        }
        for l in 0..LIGHTS.len() {
            let (x, y) = (light(a.w, l), light(b.w, l));
            // A flashing light goes on and off: one line until it has been quiet for 4 s.
            if y > x && b.t - last_light[l] > 4_000 {
                let name = LIGHTS[l].1;
                say(match l {
                    HIT => "Taking hits".into(),
                    MISL => "Missile warning".into(),
                    PROX => "Proximity warning".into(),
                    _ => format!("{name}: {} warning", if y == 2 { "major" } else { "minor" }),
                }, y as u8);
            }
            if y > 0 {
                last_light[l] = b.t;
            }
        }
        if same {
            if let (Some(x), Some(y)) = (a.shield, b.shield) {
                if x > 0.03 && y <= 0.03 && !b.shields_off {
                    say("Shields down".into(), 2);
                }
            }
            if a.faces.len() == b.faces.len() && b.faces.len() > 1 && !b.shields_off {
                for (k, name) in ["Front", "Back", "Left", "Right"].iter().enumerate().take(b.faces.len()) {
                    if a.faces[k] > 0.03 && b.faces[k] <= 0.03 && b.faces.iter().any(|x| *x > 0.03) {
                        say(format!("{name} shield down"), 1);
                    }
                }
            }
            if let (Some(x), Some(y)) = (a.hull, b.hull) {
                if let Some(l) = [0.1, 0.25, 0.5, 0.75].into_iter().find(|l| x > *l && y <= *l) {
                    say(format!("Hull under {:.0}%", l * 100.0), if l <= 0.25 { 2 } else { 1 });
                }
            }
            // Speed lost within about half a second.
            if let (Some(before), Some(y)) = (samples[i.saturating_sub(4)].speed, b.speed) {
                let from = a.speed.unwrap_or(0.0);
                if before >= 50.0 && y < before * 0.4 && from >= before * 0.4 && !a.quantum && !b.quantum {
                    say(format!("Sudden stop: {before:.0} to {y:.0} m/s"), 2);
                }
            }
            if b.g.is_some_and(|g| g.abs() >= 6.0) && b.t - g_said > 5_000 {
                g_said = b.t;
                say(format!("{:.1} G", b.g.unwrap()), 1);
            }
        }
        if let (Some(x), Some(y)) = (a.hp, b.hp) {
            if let Some(l) = [0.25, 0.5].into_iter().find(|l| x > *l && y <= *l) {
                say(format!("Health under {:.0}%", l * 100.0), 2);
            }
        }
        if let (Some(x), Some(y)) = (a.o2, b.o2) {
            if x > 0.25 && y <= 0.25 {
                say("Oxygen under 25%".into(), 2);
            }
        }
        if a.quantum != b.quantum {
            say(if b.quantum { "Quantum travel started".into() } else { "Left quantum travel".into() }, 0);
        }
    }
    out.push(Mark { t: 0, text: moment(kind).into(), sev: 3 });
    out.sort_by_key(|m| m.t);
    out
}

/// What it looked like. Only from the player's own readings, so it is a guess, and says so in the app.
fn cause(samples: &[Sample], kind: Kind) -> String {
    let near = |ms: i64| samples.iter().filter(move |s| s.t <= 300 && s.t >= -ms);
    let hits = near(12_000).filter(|s| light(s.w, HIT) > 0).count();
    let missile = near(8_000).any(|s| light(s.w, MISL) > 0);
    let in_ship = near(6_000).any(|s| s.ship.is_some());
    let top = near(8_000).filter(|s| !s.quantum).filter_map(|s| s.speed).fold(0.0, f64::max);
    let end = samples.iter().rev().find(|s| s.t <= 300 && s.speed.is_some()).and_then(|s| s.speed);
    let stopped = top >= 50.0 && (kind == Kind::Crash || end.is_some_and(|e| e < top * 0.4));
    let ground = near(8_000).filter_map(|s| s.ground).fold(f64::MAX, f64::min);
    let low = |get: fn(&Sample) -> Option<f64>, lim: f64| near(5_000).filter_map(get).next_back().is_some_and(|v| v <= lim);
    if kind == Kind::Manual {
        return String::new();
    }
    if in_ship {
        let crash = stopped.then(|| if ground < 150.0 { format!("hit the ground at about {top:.0} m/s") } else { format!("hit something at about {top:.0} m/s") });
        return match (crash, missile, hits > 0) {
            (Some(c), false, false) => format!("Probably {c}."),
            (Some(c), true, _) => format!("Probably shot at (with a missile warning), then {c}."),
            (Some(c), false, true) => format!("Probably shot at, then {c}."),
            (None, true, _) => "Probably a missile: the missile warning was on just before.".into(),
            (None, false, true) => "Probably ship weapons: you were taking hits just before.".into(),
            _ => String::new(),
        };
    }
    if low(|s| s.o2, 0.1) {
        return "Probably out of oxygen.".into();
    }
    if low(|s| s.water, 0.01) {
        return "Probably thirst: your water was empty.".into();
    }
    if low(|s| s.food, 0.01) {
        return "Probably hunger: your food was empty.".into();
    }
    let hp = |t: i64| samples.iter().rev().find(|s| s.t <= t && s.hp.is_some_and(|h| h > 0.0)).and_then(|s| s.hp);
    match (hp(-3_000), hp(-200)) {
        (Some(a), _) if a >= 0.7 => "Very fast: you were healthy three seconds before. Often a gunshot, an explosion or a fall.".into(),
        (Some(a), Some(b)) if a - b >= 0.2 => "Health dropped quickly in the last seconds. Often gunfire or a fall.".into(),
        (Some(_), _) => "Health was going down slowly. Often bleeding or an untreated injury.".into(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------- files

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

fn path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

pub fn save(dir: &Path, b: &BlackBox) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(b).map_err(|e| e.to_string())?;
    // Written aside first, so a crash in the middle never leaves half a file.
    let tmp = dir.join(format!("{}.tmp", b.id));
    std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path(dir, &b.id))).map_err(|e| e.to_string())
}

pub fn load(dir: &Path, id: &str) -> Option<BlackBox> {
    if !valid_id(id) {
        return None;
    }
    serde_json::from_slice(&std::fs::read(path(dir, id)).ok()?).ok()
}

pub fn delete(dir: &Path, id: &str) -> bool {
    valid_id(id) && std::fs::remove_file(path(dir, id)).is_ok()
}

/// Every saved recording, newest first.
pub fn list(dir: &Path) -> Vec<BlackBox> {
    let mut v: Vec<BlackBox> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .collect();
    v.sort_by_key(|b| -b.at_ms);
    v
}

fn prune(dir: &Path) {
    for b in list(dir).into_iter().filter(|b| !b.keep).skip(KEEP) {
        delete(dir, &b.id);
    }
}

/// An example from the demo journey's last fight, so the player can see a replay before they need one.
pub fn example() -> Option<BlackBox> {
    let j = crate::mock::Journey::new();
    let ship = crate::mock::MockShip::default();
    let mut r = Recorder::new(None, true);
    let end = j.death_ms as i64 + AFTER_MS + 1_000;
    let mut t = end - BEFORE_MS - 2 * AFTER_MS;
    while t <= end {
        r.absorb(&j.frame_at(t as f64, 0, &ship), t, t);
        if let Some(mut b) = r.tick(t, false) {
            if b.kind == Kind::Dead {
                b.id = "example".into();
                b.at_ms = 0;
                return Some(b);
            }
        }
        t += 50;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(speed: f64, hull: f64, hp: f64) -> Value {
        json!({ "actor": { "vitals": { "health": { "current": hp * 100.0, "max": 100.0 } } },
            "vehicle": { "state": { "name": "Test", "class_name": "T", "health": hull, "flight": { "instruments": { "speed": speed, "altitude": 900.0, "radar_altitude": 20.0 } } } } })
    }
    fn on_foot(hp: f64, event: Option<&str>) -> Value {
        json!({ "actor": { "vitals": { "health": { "current": hp * 100.0, "max": 100.0 }, "oxygen": { "current": 90, "max": 100 } } },
            "events": { "events": event.map(|e| vec![json!({ "type": e })]).unwrap_or_default() } })
    }
    /// Runs `f(second)` at 20 frames a second and returns what gets saved.
    fn run(r: &mut Recorder, from: i64, to: i64, f: impl Fn(f64) -> Value) -> Vec<BlackBox> {
        let mut out = vec![];
        let mut t = from;
        while t < to {
            r.absorb(&f(t as f64 / 1000.0), t, 1_000_000 + t);
            out.extend(r.tick(t, false));
            t += 50;
        }
        out
    }

    #[test]
    fn example_is_a_full_minute_with_a_story() {
        let b = example().expect("the demo journey ends in a death");
        assert_eq!(b.kind, Kind::Dead);
        assert!(b.samples.first().unwrap().t <= -59_000 && b.samples.last().unwrap().t >= 5_000, "{:?}", (b.samples.first().unwrap().t, b.samples.last().unwrap().t));
        let texts: Vec<&str> = b.marks.iter().map(|m| m.text.as_str()).collect();
        for want in ["Taking hits", "Missile warning", "Shields down", "You died"] {
            assert!(texts.contains(&want), "{want} missing in {texts:?}");
        }
        assert!(b.cause.starts_with("Probably"), "{}", b.cause);
        assert!(!b.ship().is_empty());
        assert!(serde_json::to_vec(&b).unwrap().len() < 400_000);
    }

    #[test]
    fn a_minute_that_ended_a_while_ago_can_still_be_saved() {
        let mut r = Recorder::new(None, false);
        run(&mut r, 0, 300_000, |s| frame(s, 1.0, 1.0));
        assert!(r.save_last(300_000, 1_300_000, 120_000));
        let b = r.tick(300_000, false).unwrap();
        assert_eq!((b.kind, b.at_ms), (Kind::Manual, 1_180_000));
        assert!(b.samples.first().unwrap().t <= -59_000 && b.samples.last().unwrap().t <= AFTER_MS);
        // The speed was the clock: 180 at the moment the video ended.
        assert_eq!(b.samples.iter().find(|s| s.t >= 0).unwrap().speed.map(f64::round), Some(180.0));
        // Before the game was sending: not in memory.
        assert!(!r.save_last(300_000, 1_300_000, 299_900));
    }

    #[test]
    fn crash_then_death_is_one_recording_about_the_death() {
        let mut r = Recorder::new(None, false);
        let mut got = run(&mut r, 0, 70_000, |s| if s < 66.0 { frame(200.0, 1.0, 1.0) } else { frame(5.0, 0.5, 0.6) });
        got.extend(run(&mut r, 70_000, 90_000, |s| on_foot(0.0, (s == 70.0).then_some("GAME_EVENT_TYPE_ACTOR_DEAD"))));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].kind, Kind::Dead);
        assert_eq!(got[0].at_ms, 1_070_000);
        assert!(got[0].cause.contains("200 m/s"), "{}", got[0].cause);
        assert!(got[0].marks.iter().any(|m| m.text == "Sudden stop: 200 to 5 m/s" && m.t == -4_000), "{:?}", got[0].marks);
    }

    #[test]
    fn asks_first_or_stays_quiet_when_the_player_wants_that() {
        let dir = std::env::temp_dir().join(format!("scdash-ask-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let die = |r: &mut Recorder, from: i64| run(r, from, from + 90_000, |s| on_foot(1.0, (s * 1000.0 == from as f64 + 65_000.0).then_some("GAME_EVENT_TYPE_ACTOR_DEAD")));
        let mut r = Recorder::new(Some(dir.clone()), false);
        r.auto = Auto::Ask;
        let (a, b) = (die(&mut r, 0), die(&mut r, 100_000));
        assert!(a.len() == 1 && b.len() == 1 && a[0].unsaved && b[0].unsaved);
        assert!(list(&dir).is_empty() && r.waiting().count() == 2, "nothing on disk yet");
        assert!(r.forget(&a[0].id) && !r.forget(&a[0].id));
        assert_eq!((r.save_waiting(&a[0].id), r.save_waiting(&b[0].id)), (Ok(false), Ok(true)));
        assert_eq!((list(&dir).iter().map(|b| (b.id.clone(), b.unsaved)).collect::<Vec<_>>(), r.waiting().count()), (vec![(b[0].id.clone(), false)], 0));
        // Saved by hand: no question. Switched off: a death leaves nothing, by hand still works.
        r.auto = Auto::Off;
        assert!(die(&mut r, 200_000).is_empty() && r.waiting().count() == 0);
        r.trigger(Kind::Manual, 290_000, 1_290_000);
        assert!(r.tick(290_000, false).is_some_and(|b| !b.unsaved) && list(&dir).len() == 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quiet_play_and_changing_ships_save_nothing() {
        let mut r = Recorder::new(None, false);
        // A worn ship after a good one, slow wear, landing gently, healing.
        let got = run(&mut r, 0, 120_000, |s| {
            let mut f = frame((100.0 - s).max(0.0), if s < 60.0 { 1.0 - s / 400.0 } else { 0.3 }, 0.5 + s / 400.0);
            if s >= 60.0 {
                f["vehicle"]["state"]["name"] = json!("Other");
            }
            f
        });
        assert!(got.is_empty(), "{:?}", got.iter().map(|b| b.kind).collect::<Vec<_>>());
    }

    #[test]
    fn damage_can_be_switched_off_and_deaths_still_count_once() {
        let mut r = Recorder::new(None, false);
        r.set(true, false);
        assert!(run(&mut r, 0, 20_000, |s| frame(50.0, if s < 5.0 { 1.0 } else { 0.4 }, 1.0)).is_empty());
        // The event and the counter both report it.
        r.trigger(Kind::Dead, 20_000, 1);
        let mut got = run(&mut r, 20_000, 30_000, |_| on_foot(0.0, None));
        r.trigger(Kind::Dead, 30_100, 2);
        got.extend(run(&mut r, 30_100, 45_000, |_| on_foot(0.0, None)));
        assert_eq!(got.len(), 1);
        r.set(false, true);
        assert!(!r.recording());
        r.trigger(Kind::Dead, 60_000, 3);
        assert!(r.tick(99_000, true).is_none());
    }

    #[test]
    fn saved_kept_and_pruned() {
        let dir = std::env::temp_dir().join(format!("scdash-bb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut b = example().unwrap();
        for i in 0..KEEP as i64 + 3 {
            b.id = format!("{i}");
            b.at_ms = i;
            b.keep = i == 0;
            save(&dir, &b).unwrap();
        }
        prune(&dir);
        let l = list(&dir);
        assert_eq!(l.len(), KEEP + 1);
        assert!(l.last().unwrap().keep && l[0].id == format!("{}", KEEP + 2));
        assert!(load(&dir, "../config").is_none() && load(&dir, "0").is_some());
        assert!(delete(&dir, "0") && !delete(&dir, "0"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
