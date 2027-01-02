//! Roleplay cards: when something happens to the player's ship or suit, a card suggests what to say
//! on the radio about it, in the voice of the character they picked, and how to act it.
//!
//! The player reads the line out themselves, or lets their chosen voice say it with a press. What goes
//! out then (`say`) is a line of its own without anything from the game: telemetry isn't for others
//! (SDK licence §5). Nothing is sent by itself, and other pilots are never listened to. The lines are written by us (roleplay_lines.txt); the local AI may only reword the
//! part after the callsigns, and `faithful` throws away what lost or added a fact. For a character
//! the player made up, the AI writes sayings once (`Own`), which go between our lines.

use std::collections::HashMap;

use rand::seq::IndexedRandom;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const LINES: &str = include_str!("roleplay_lines.txt");

/// Id, name, and how the AI is told to sound.
pub const CHARACTERS: &[(&str, &str, &str)] = &[
    ("soldier", "Soldier", "a disciplined military pilot: short, exact, no jokes"),
    ("smuggler", "Smuggler", "a cheeky smuggler: relaxed, dry humour, never official"),
    ("rescue", "Rescue pilot", "a rescue pilot: warm, steady, looks after everyone"),
    ("hauler", "Hauler", "a tired cargo hauler: plain words, grumbles, thinks of the load and the pay"),
    ("explorer", "Explorer", "a curious explorer: thoughtful, notices things, a little dreamy"),
];
/// The player's own description: the soldier's lines, with sayings that the AI wrote for it.
const OWN: &str = "own";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub on: bool,
    pub callsign: String,
    pub reports_to: String,
    pub group: String,
    pub character: String,
    /// In the player's words, for the character "own".
    pub own: String,
    /// The player leads the group: calls go to everyone, and orders come first.
    pub lead: bool,
    /// Small talk after ten quiet minutes in flight.
    pub chat: bool,
    pub ai: bool,
    /// Seconds a card stays, and at least between two cards.
    pub stay: u32,
    pub gap: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { on: false, callsign: String::new(), reports_to: String::new(), group: String::new(), character: "soldier".into(), own: String::new(), lead: false, chat: true, ai: false, stay: 20, gap: 120 }
    }
}

impl Settings {
    pub fn cleaned(mut self) -> Result<Self, String> {
        for (what, t, max) in [("callsign", &mut self.callsign, 24), ("name you report to", &mut self.reports_to, 24), ("group name", &mut self.group, 24), ("description", &mut self.own, 200)] {
            *t = t.split_whitespace().collect::<Vec<_>>().join(" ");
            if t.chars().count() > max {
                return Err(format!("Your {what} can have up to {max} characters."));
            }
            if t.chars().any(|c| c.is_control() || matches!(c, '{' | '}' | '*' | '<' | '>')) {
                return Err(format!("Your {what} can't have {{ }} * < > in it."));
            }
        }
        if self.character != OWN && letter(&self.character).is_none() {
            return Err("Pick a character from the list.".into());
        }
        self.stay = self.stay.clamp(5, 120);
        self.gap = self.gap.clamp(15, 3600);
        Ok(self)
    }

    fn style(&self) -> &str {
        CHARACTERS.iter().find(|c| c.0 == self.character).map_or(CHARACTERS[0].2, |c| c.2)
    }

    fn name(&self) -> &str {
        if self.character == OWN { "My own" } else { CHARACTERS.iter().find(|c| c.0 == self.character).map_or("", |c| c.1) }
    }

    /// The AI rewords the lines. Not for a made-up character: its sayings are written already.
    pub fn wants_ai(&self) -> bool {
        self.ai && self.character != OWN
    }

    /// The description of the made-up character, if it is the one being played.
    pub fn made_up(&self) -> Option<&str> {
        (self.character == OWN && !self.own.is_empty()).then_some(self.own.as_str())
    }
}

fn letter(character: &str) -> Option<char> {
    CHARACTERS.iter().find(|c| c.0 == character).and_then(|c| c.1.chars().next()).map(|c| if character == "smuggler" { 'M' } else { c })
}

// ---------------------------------------------------------------- calls and situations

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Call {
    Report,
    Support,
    Order,
    Chat,
}

impl Call {
    pub fn parse(t: &str) -> Option<Self> {
        Some(match t {
            "report" => Self::Report,
            "support" => Self::Support,
            "order" => Self::Order,
            "chat" => Self::Chat,
            _ => return None,
        })
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Report => "report",
            Self::Support => "support",
            Self::Order => "order",
            Self::Chat => "chat",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Report => "Report",
            Self::Support => "Ask for support",
            Self::Order => "Give an order",
            Self::Chat => "Small talk",
        }
    }
}

/// What the player can ask for by voice or on the Squad page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Card(Call),
    Another,
    Close,
    /// Says the card's line to the squad in the player's chosen voice.
    Send,
}

/// What a situation is about: how serious (a more serious one may come before the pause is over),
/// the mood, what to ask for, what to order, which card comes first, and words that must survive
/// the AI's rewording.
struct Kind {
    id: &'static str,
    weight: u8,
    mood: &'static str,
    ask: &'static str,
    order: &'static str,
    first: Call,
    keep: &'static [&'static str],
}

const fn kind(id: &'static str, weight: u8, mood: &'static str, ask: &'static str, order: &'static str, first: Call, keep: &'static [&'static str]) -> Kind {
    Kind { id, weight, mood, ask, order, first, keep }
}

const KINDS: &[Kind] = &[
    kind("down", 4, "hurt", "medic", "tome", Call::Support, &["down", "floor", "hurt", "get up", "fallen", "move"]),
    kind("hull_critical", 3, "fight", "cover", "breakoff", Call::Support, &["hull", "losing her", "holes"]),
    kind("shields_down", 3, "fight", "cover", "breakoff", Call::Support, &["shield"]),
    kind("missile", 3, "fight", "cover", "spread", Call::Report, &["missile"]),
    kind("shield_gone", 3, "fight", "cover", "fight", Call::Support, &["shield"]),
    kind("hull_low", 3, "fight", "cover", "breakoff", Call::Support, &["hull"]),
    kind("hurt", 3, "hurt", "medic", "tome", Call::Support, &["health", "hurt", "injured", "wounded", "hit", "treatment", "bleeding", "leaking"]),
    kind("oxygen_low", 3, "trouble", "air", "tome", Call::Support, &["oxygen", "air"]),
    kind("fire", 2, "fight", "cover", "fight", Call::Report, &["fire", "shot", "shoot"]),
    kind("fuel_low", 2, "trouble", "fuel", "hold", Call::Support, &["hydrogen", "fuel"]),
    kind("qfuel_low", 2, "trouble", "fuel", "hold", Call::Support, &["quantum"]),
    kind("shields_back", 1, "calm", "company", "onme", Call::Report, &["shield"]),
    kind("done", 2, "win", "company", "onme", Call::Report, &["done", "complete", "finished", "closed", "job", "contract"]),
    kind("back", 1, "calm", "company", "onme", Call::Report, &["back"]),
    kind("arrived", 1, "calm", "company", "onme", Call::Report, &["out of quantum", "arrived", "made it", "here", "i m at", "reached"]),
    kind("jump", 1, "calm", "company", "onme", Call::Report, &[]),
    kind("landed", 1, "calm", "company", "hold", Call::Report, &[]),
    kind("takeoff", 1, "calm", "company", "onme", Call::Report, &[]),
    kind("quiet", 0, "chat", "company", "onme", Call::Chat, &[]),
    // Asked for by the player, with nothing special going on.
    kind("status", 0, "calm", "company", "onme", Call::Report, &[]),
];

fn kind_of(id: &str) -> &'static Kind {
    KINDS.iter().find(|k| k.id == id).unwrap_or(&KINDS[KINDS.len() - 1])
}

/// Words for {brackets}. One that isn't there leaves out the lines that need it.
type Vars = HashMap<&'static str, String>;

#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    pub id: &'static str,
    pub vars: Vars,
}

impl Moment {
    /// What happened, for the top of the card.
    pub fn why(&self) -> String {
        let v = |k: &str| self.vars.get(k).cloned().unwrap_or_default();
        let at = |t: &str, k: &str| if v(k).is_empty() { t.to_owned() } else { format!("{t} at {}", v(k)) };
        let pc = |t: &str, k: &str| if v(k).is_empty() { t.to_owned() } else { format!("{t} at {}%", v(k)) };
        match self.id {
            "shield_gone" => pc(&if v("Side").is_empty() { "One shield is gone, hull".to_owned() } else { format!("{} shield is gone, hull", v("Side")) }, "hull#"),
            "shields_down" => pc("All shields are down, hull", "hull#"),
            "hull_low" | "hull_critical" => pc("Hull", "hull#"),
            "missile" => "Missile warning".into(),
            "fire" => "You are under fire".into(),
            "shields_back" => "Shields are back up".into(),
            "fuel_low" => pc("Hydrogen fuel", "fuel#"),
            "qfuel_low" => pc("Quantum fuel", "qfuel#"),
            "jump" => if v("dest").is_empty() { "Going to quantum travel".into() } else { format!("Quantum travel to {}", v("dest")) },
            "arrived" => at("Out of quantum travel", "dest"),
            "landed" => at("Landed", "place"),
            "takeoff" => "You took off".into(),
            "done" => if v("done").is_empty() { "Contract complete".into() } else { format!("Contract complete, {0} of {0} objectives", v("done")) },
            "down" => if v("place").is_empty() { "You are down".into() } else { format!("You are down near {}", v("place")) },
            "hurt" => pc("You are hurt, health", "health#"),
            "oxygen_low" => pc("Your oxygen", "oxygen#"),
            "back" => "You are back".into(),
            "quiet" => "Ten quiet minutes in flight".into(),
            _ => if v("place").is_empty() { "How you are doing now".into() } else { format!("How you are doing now, near {}", v("place")) },
        }
    }
}

// ---------------------------------------------------------------- reading the frames

fn s<'a>(f: &'a Value, p: &str) -> &'a str {
    f.pointer(p).and_then(Value::as_str).unwrap_or("")
}
fn n(f: &Value, p: &str) -> Option<f64> {
    f.pointer(p).and_then(Value::as_f64)
}
fn share(f: &Value, gauge: &str) -> Option<f64> {
    Some(n(f, &format!("{gauge}/current"))? / n(f, &format!("{gauge}/max")).filter(|m| *m > 0.0)?)
}

/// The numbers and names of right now.
fn vars(f: &Value) -> Vars {
    let mut out = Vars::new();
    let v = f.pointer("/vehicle/state");
    let mut put = |k: &'static str, bare: &'static str, x: Option<f64>| {
        if let Some(x) = x.filter(|x| x.is_finite()) {
            let p = (x.clamp(0.0, 1.0) * 100.0).round();
            out.insert(k, format!("{p} percent"));
            out.insert(bare, p.to_string());
        }
    };
    if let Some(v) = v {
        put("hull", "hull#", n(v, "/health"));
        put("shield", "shield#", n(v, "/shields/level").filter(|_| !shields_off(v)));
        put("fuel", "fuel#", n(v, "/flight/instruments/hydrogen_fuel"));
        put("qfuel", "qfuel#", n(v, "/flight/instruments/quantum_fuel"));
    } else {
        // In a ship its state matters, not the pilot's.
        put("health", "health#", share(f, "/actor/vitals/health"));
        put("oxygen", "oxygen#", share(f, "/actor/vitals/oxygen"));
    }
    if v.is_some_and(|v| n(v, "/health").is_some_and(|h| h > 0.9) && !["pwr", "thr", "cool", "qdrv"].iter().any(|k| { let a = s(v, &format!("/annunciators/{k}")); a.contains("MINOR") || a.contains("MAJOR") })) {
        out.insert("good", "all systems good".into());
    }
    let place = crate::copilot::place(f);
    if sayable(&place) {
        out.insert("place", place);
    }
    if let Some(name) = v.map(|v| s(v, "/name")).filter(|n| !n.is_empty()) {
        out.insert("ship", name.to_owned());
    }
    out
}

/// Some places have only a record name (or %ls) in the telemetry: nobody would say that.
fn sayable(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 40 && !name.contains(['_', '%', '@', '{', '}', '*', '<', '>'])
}

fn shields_off(v: &Value) -> bool {
    v.pointer("/power/shield_generators").and_then(Value::as_bool) == Some(false) || s(v, "/master_mode/mode") == "VEHICLE_MASTER_MODE_NAVIGATION"
}

const QUIET_MS: i64 = 10 * 60_000;
/// The same thing again within a minute is not news.
const SAME_MS: i64 = 60_000;

/// Watches the frames for moments worth a radio call. It has its own limits: the spoken alerts can
/// be off or set differently.
#[derive(Default)]
pub struct Watch {
    on: HashMap<&'static str, bool>,
    seen: HashMap<&'static str, i64>,
    ship: Option<String>,
    traveling: Option<String>,
    landed: Option<bool>,
    turning: Option<(bool, i64)>,
    contract: Option<(String, u64, bool)>,
    hit_ms: Option<i64>,
    shields_hurt: bool,
    /// Down, until the respawn or the health is back.
    down: bool,
    calm_since: Option<i64>,
}

impl Watch {
    fn edge(&mut self, key: &'static str, bad: bool, good: bool, known: bool) -> bool {
        let was = self.on.get(key).copied();
        let now = bad || (!good && was == Some(true));
        self.on.insert(key, now);
        now && was != Some(true) && !known
    }

    /// The most serious new moment in this frame.
    pub fn step(&mut self, f: &Value, now: i64) -> Option<Moment> {
        let mut found: Vec<(&'static str, Vars)> = Vec::new();
        let base = vars(f);
        let v = f.pointer("/vehicle/state");
        let ship = v.map(|v| format!("{}|{}", s(v, "/class_name"), s(v, "/name")));
        // A ship just boarded: how it is, is how it was found.
        let known = ship != self.ship;
        if known {
            self.landed = None;
            self.turning = None;
            self.traveling = None;
            self.shields_hurt = false;
            self.on.retain(|k, _| matches!(*k, "hurt" | "oxygen_low"));
            self.calm_since = Some(now);
        }
        self.ship = ship;

        for e in f.pointer("/events/events").and_then(Value::as_array).into_iter().flatten() {
            match s(e, "/type") {
                "GAME_EVENT_TYPE_ACTOR_DOWNED" => {
                    self.down = true;
                    found.push(("down", Vars::new()));
                }
                "GAME_EVENT_TYPE_ACTOR_RESPAWN" => {
                    self.down = false;
                    found.push(("back", Vars::new()));
                }
                "GAME_EVENT_TYPE_ACTOR_DEAD" => self.down = true,
                _ => {}
            }
        }

        if let Some(v) = v {
            self.ship_moments(v, now, known, &mut found);
        } else if let Some(h) = share(f, "/actor/vitals/health").filter(|h| *h > 0.0) {
            self.down &= h < 0.5;
            if self.edge("hurt", h < 0.35, h > 0.55, false) && !self.down {
                found.push(("hurt", Vars::new()));
            }
        }
        if let Some(o) = share(f, "/actor/vitals/oxygen").filter(|_| v.is_none() && !self.down) {
            if self.edge("oxygen_low", o < 0.25, o > 0.45, false) {
                found.push(("oxygen_low", Vars::new()));
            }
        }

        if let Some(d) = f.pointer("/actor/state/tracked_contract/details") {
            let id = format!("{}|{}", s(d, "/contract_id"), s(d, "/title"));
            let (done, of) = (d["objectives_completed"].as_u64().unwrap_or(0), d["objectives_total"].as_u64().unwrap_or(0));
            let complete = of > 0 && done >= of;
            if complete && self.contract.as_ref().is_some_and(|(i, _, was)| *i == id && !was) {
                found.push(("done", if of > 1 { Vars::from([("done", of.to_string())]) } else { Vars::new() }));
            }
            self.contract = Some((id, done, complete));
        }

        let flying = v.is_some() && self.landed != Some(true);
        if !found.is_empty() || !flying {
            self.calm_since = Some(now);
        } else if self.calm_since.is_none_or(|t| now - t >= QUIET_MS) {
            if self.calm_since.is_some() {
                found.push(("quiet", Vars::new()));
            }
            self.calm_since = Some(now);
        }

        found.retain(|(id, _)| self.seen.get(id).is_none_or(|t| now - t >= SAME_MS));
        let (id, more) = found.into_iter().max_by_key(|(id, _)| kind_of(id).weight)?;
        self.seen.insert(id, now);
        let mut vars = base;
        vars.extend(more);
        Some(Moment { id, vars })
    }

    fn ship_moments(&mut self, v: &Value, now: i64, known: bool, found: &mut Vec<(&'static str, Vars)>) {
        let light = |k: &str| { let a = s(v, k); a.contains("MINOR") || a.contains("MAJOR") };
        // Under fire: the first hit after two calm minutes.
        if light("/annunciators/hit") {
            if self.hit_ms.is_none_or(|t| now - t >= 120_000) {
                found.push(("fire", Vars::new()));
            }
            self.hit_ms = Some(now);
        }
        let misl = light("/annunciators/misl");
        if self.edge("missile", misl, !misl, known) {
            found.push(("missile", Vars::new()));
        }

        let faces: Vec<f64> = v.pointer("/shields/faces").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
        const SIDES: [(&str, &str, &str); 4] = [("front", "Front", "in front of me"), ("rear", "Rear", "on my tail"), ("left", "Left", "on my left"), ("right", "Right", "on my right")];
        const KEYS: [&str; 4] = ["face0", "face1", "face2", "face3"];
        if faces.is_empty() || known || shields_off(v) {
            // Off on purpose, and charging after that, is no news.
            let charged = !faces.is_empty() && faces.iter().all(|x| *x > 0.8);
            for k in KEYS.into_iter().chain(["shields_down"]) {
                self.on.insert(k, !charged);
            }
            self.shields_hurt = false;
        } else {
            let all = faces.iter().all(|x| *x < 0.02);
            if self.edge("shields_down", all, faces.iter().any(|x| *x > 0.15), false) {
                self.shields_hurt = true;
                found.push(("shields_down", Vars::new()));
            }
            for (i, x) in faces.iter().enumerate().take(4) {
                if self.edge(KEYS[i], *x < 0.02, *x > 0.15, false) && !all {
                    self.shields_hurt = true;
                    let (side, cap, tail) = SIDES[i];
                    found.push(("shield_gone", if faces.len() > 1 { Vars::from([("side", side.into()), ("Side", cap.into()), ("tail", tail.into())]) } else { Vars::new() }));
                }
            }
            if self.shields_hurt && faces.iter().all(|x| *x >= 0.9) {
                self.shields_hurt = false;
                found.push(("shields_back", Vars::new()));
            }
        }
        if let Some(h) = n(v, "/health") {
            if self.edge("hull_critical", h < 0.25, h > 0.35, known) {
                self.on.insert("hull_low", true);
                found.push(("hull_critical", Vars::new()));
            }
            if self.edge("hull_low", h < 0.5, h > 0.6, known) {
                found.push(("hull_low", Vars::new()));
            }
        }
        for (key, p) in [("fuel_low", "/flight/instruments/hydrogen_fuel"), ("qfuel_low", "/flight/instruments/quantum_fuel")] {
            if let Some(x) = n(v, p) {
                if self.edge(key, x < 0.2, x > 0.3, known) {
                    found.push((key, Vars::new()));
                }
            }
        }

        let dest = s(v, "/quantum_travel/destination/display_name").to_owned();
        let to = |d: &str| if sayable(d) { Vars::from([("dest", d.to_owned())]) } else { Vars::new() };
        if s(v, "/quantum_travel/state") == "QUANTUM_TRAVEL_STATE_TRAVELING" {
            if self.traveling.is_none() && !known {
                found.push(("jump", to(&dest)));
            }
            if self.traveling.as_deref().is_none_or(str::is_empty) {
                self.traveling = Some(dest);
            }
        } else if let Some(d) = self.traveling.take() {
            found.push(("arrived", to(&d)));
        }

        if let Some(down) = v.pointer("/flight/state/is_landed").and_then(Value::as_bool) {
            match self.landed {
                None => self.landed = Some(down),
                Some(was) if was == down => self.turning = None,
                // A hop or a bounce doesn't count: it has to stay that way for three seconds.
                Some(_) => match self.turning {
                    Some((d, t)) if d == down => {
                        if now - t >= 3000 {
                            self.landed = Some(down);
                            self.turning = None;
                            found.push((if down { "landed" } else { "takeoff" }, Vars::new()));
                        }
                    }
                    _ => self.turning = Some((down, now)),
                },
            }
        }
    }
}

// ---------------------------------------------------------------- the lines

type Section = Vec<(char, &'static str)>;

fn sections() -> &'static HashMap<&'static str, Section> {
    static ALL: std::sync::OnceLock<HashMap<&'static str, Section>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut out: HashMap<&str, Section> = HashMap::new();
        let mut at = "";
        for l in LINES.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if let Some(name) = l.strip_prefix('@') {
                at = name;
                out.entry(at).or_default();
            } else if let Some((who, text)) = l.split_once(' ') {
                out.get_mut(at).unwrap().push((who.chars().next().unwrap(), text));
            }
        }
        out
    })
}

/// Fills in the {brackets}. None when a value isn't known.
fn fill(t: &str, vars: &Vars) -> Option<String> {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        let end = i + rest[i..].find('}')?;
        out.push_str(&rest[..i]);
        out.push_str(vars.get(&rest[i + 1..end]).filter(|v| !v.is_empty())?);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// One card, ready to show.
#[derive(Debug, Clone)]
pub struct Card {
    moment: Moment,
    call: Call,
    open: String,
    body: String,
    marks: Vec<String>,
    tip: String,
    /// What the player's chosen voice says to the others, without anything from the game.
    say: Say,
}

/// The words that may go out: whom it is for, and the line itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Say {
    pub open: String,
    pub body: String,
}

impl Say {
    pub fn text(&self) -> String {
        format!("{} {}", self.open, self.body).trim().to_owned()
    }
}

const MOODS: &[(&str, &str)] = &[
    ("fight", "is being shot at"),
    ("trouble", "is low on fuel or in some other trouble"),
    ("calm", "has arrived somewhere and all is well"),
    ("win", "has finished a job"),
    ("hurt", "is hurt and lying on the ground"),
];

/// What a character that the player made up says in each mood, written by the local AI once. No facts
/// in it, so nothing can be wrong; the player sees it and can take lines out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub about: String,
    pub sayings: std::collections::BTreeMap<String, Vec<String>>,
}

impl Own {
    pub fn load(path: &std::path::Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// One question to the AI for each mood.
    pub fn prompts(about: &str) -> Vec<(&'static str, crate::ai::Prompt)> {
        MOODS
            .iter()
            .map(|(mood, now)| {
                (*mood, crate::ai::Prompt {
                    system: "You write for an actor in a space game. Write four different things the character says out loud, one on each line, 3 to 8 words each, each ending with a full stop or an exclamation mark. Short exclamations, clearly from this one character, in their own way of talking. No names, no numbers, no questions, no list marks. Only the four lines.".into(),
                    user: format!("The character: {about}. Right now the character {now}."),
                    max_tokens: 80,
                    schema: None,
                    loose: true,
                })
            })
            .collect()
    }

    /// The usable lines of an answer. It arrives without its line breaks, so sentences are what counts.
    pub fn lines(answer: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for l in answer.lines().flat_map(|l| l.split_inclusive(['.', '!', '?'])) {
            let l = l.trim().trim_start_matches(['-', '•', ' ']).trim_matches(['"', '“', '”']).trim();
            let words = l.split_whitespace().count();
            if !(2..=10).contains(&words) || l.chars().count() > 70 || l.contains(|c: char| c.is_ascii_digit() || c.is_control() || "{}*<>:?()#_".contains(c)) {
                continue;
            }
            // Sounds like a report of damage that may not be there.
            if ["fail", "fuel", "empty", "sinking", "explod", "breach", "engine", "shield", "hull"].iter().any(|w| l.to_lowercase().contains(w)) {
                continue;
            }
            let l = if l.ends_with(['.', '!']) { l.to_owned() } else { format!("{l}.") };
            if !out.contains(&l) && out.len() < 4 {
                out.push(l);
            }
        }
        out
    }
}

/// Shows the cards one at a time and remembers what was used, so that lines don't repeat.
#[derive(Default)]
pub struct Desk {
    pub watch: Watch,
    /// How often each line was used.
    used: HashMap<&'static str, u32>,
    last: Option<(i64, u8)>,
    now: Option<(Card, i64)>,
    seq: u64,
    pub own: Own,
    /// How many sayings were used, to take turns.
    said: usize,
}

/// What a card can be about when the player asks for one: the last moment, for three minutes.
const RECENT_MS: i64 = 180_000;

impl Desk {
    pub fn with(own: Own) -> Self {
        Self { own, ..Default::default() }
    }

    fn pick(&mut self, section: &str, c: &Settings, vars: &Vars) -> (&'static str, String) {
        let who = if c.character == OWN && section.starts_with("tip ") { 'O' } else { letter(&c.character).unwrap_or('S') };
        let lines: Vec<(&'static str, String)> = sections().get(section).into_iter().flatten().filter(|(w, _)| *w == who).filter_map(|(_, t)| Some((*t, fill(t, vars)?))).collect();
        // Those with a ~ are for when nothing else fits.
        let better = lines.iter().any(|(t, _)| !t.starts_with('~'));
        let lines: Vec<(&'static str, String)> = lines.into_iter().filter(|(t, _)| !(better && t.starts_with('~'))).map(|(t, l)| (t, l.trim_start_matches('~').to_owned())).collect();
        let least = lines.iter().map(|(t, _)| self.used.get(t).copied().unwrap_or(0)).min().unwrap_or(0);
        let fresh: Vec<&(&'static str, String)> = lines.iter().filter(|(t, _)| self.used.get(t).copied().unwrap_or(0) == least).collect();
        // The first line of a section says the most: that one before the shorter ones.
        let first = fresh.first().filter(|_| section.starts_with("fact")).or_else(|| fresh.choose(&mut rand::rng())).copied().cloned().unwrap_or_default();
        *self.used.entry(first.0).or_default() += 1;
        first
    }

    fn saying(&mut self, mood: &str, c: &Settings) -> Option<String> {
        let about = c.made_up()?;
        let list = self.own.sayings.get(mood).filter(|l| self.own.about == about && !l.is_empty())?;
        self.said += 1;
        Some(list[self.said % list.len()].clone())
    }

    pub fn write(&mut self, m: &Moment, call: Call, c: &Settings) -> Card {
        let k = kind_of(m.id);
        let mut vars = m.vars.clone();
        for (key, v) in names(c, &m.vars) {
            vars.insert(key, v);
        }
        // Only names that the player typed. No ship, no place, no number.
        let ours: Vars = names(&Settings { callsign: if c.callsign.is_empty() { "your wingman".into() } else { c.callsign.clone() }, ..c.clone() }, &Vars::new()).into_iter().collect();
        let mut marks = Vec::new();
        let mut words = |t: &'static str, text: &str| {
            for part in t.split('{').skip(1).filter_map(|p| p.split('}').next()) {
                if !matches!(part, "me" | "two" | "lead" | "led" | "all" | "side" | "Side" | "tail" | "good") {
                    marks.extend(vars.get(part).cloned());
                }
            }
            marks.extend(text.split('*').skip(1).step_by(2).map(str::to_owned));
            text.replace('*', "")
        };
        if call == Call::Chat {
            let (t, text) = self.pick("chat any", c, &vars);
            let body = words(t, &text);
            let tip = self.pick("tip chat", c, &vars).1;
            let say = Say { open: String::new(), body: fill(t.trim_start_matches('~'), &ours).unwrap_or_default().replace('*', "") };
            return Card { moment: m.clone(), call, open: String::new(), body, marks: Vec::new(), tip, say };
        }
        let (o, open) = self.pick(if call == Call::Order || c.lead { "open all" } else { "open lead" }, c, &vars);
        let (t, fact) = self.pick(&format!("fact {}", m.id), c, &vars);
        let fact = words(t, &fact);
        let section = match call {
            Call::Support => format!("ask {}", k.ask),
            Call::Order => format!("order {}", k.order),
            _ => format!("close {}", match k.mood { "hurt" => "trouble", "chat" => "calm", m => m }),
        };
        let (e, end) = self.pick(&section, c, &vars);
        // The same request where it has nothing of the game in it, else another one.
        let request = fill(e, &ours).unwrap_or_else(|| self.pick(&section, c, &ours).1);
        // With nothing wrong, a request needs no story in front.
        let how = if call == Call::Order || call == Call::Support && matches!(k.mood, "calm" | "win" | "chat") { String::new() } else { self.pick(&format!("send {}", if k.mood == "chat" { "calm" } else { k.mood }), c, &ours).1 };
        let tip = self.pick(&format!("tip {}", k.mood), c, &vars).1;
        let saying = self.saying(k.mood, c);
        let say = Say { open: fill(o, &ours).unwrap_or_default(), body: [saying.as_deref().filter(|_| call != Call::Order).unwrap_or(&how), &request].iter().filter(|t| !t.is_empty()).map(|t| t.trim_start_matches('~').replace('*', "")).collect::<Vec<_>>().join(" ") };
        // A report ends with the character's own words; before a request or an order they come first.
        let body = match saying {
            Some(s) if call == Call::Report => format!("{fact} {s}"),
            Some(s) => format!("{s} {fact} {end}"),
            None => format!("{fact} {end}"),
        };
        Card { moment: m.clone(), call, open, body, marks, tip, say }
    }

    /// A card for what just happened, unless one was shown a moment ago. A more serious one may come sooner.
    pub fn happened(&mut self, m: Moment, c: &Settings, now: i64) -> Option<Card> {
        let k = kind_of(m.id);
        if k.id == "quiet" && !c.chat {
            return None;
        }
        if let Some((t, weight)) = self.last {
            if now - t < c.gap as i64 * 1000 && (k.weight <= weight || now - t < 4000) {
                return None;
            }
        }
        let call = if c.lead && matches!(k.mood, "fight") { Call::Order } else { k.first };
        self.last = Some((now, k.weight));
        Some(self.write(&m, call, c))
    }

    /// The player asked for one: about the last moment if that was just now, else how things stand.
    pub fn asked(&mut self, call: Option<Call>, c: &Settings, f: Option<&Value>, now: i64) -> Result<Card, String> {
        let recent = self.now.as_ref().filter(|(_, t)| now - t < RECENT_MS).map(|(c, _)| (c.moment.clone(), c.call));
        let Some(call) = call.or(recent.as_ref().map(|r| r.1)) else { return Err("There is no card to change yet. Say report card.".into()) };
        let fresh = || f.map(|f| Moment { id: "status", vars: vars(f) });
        let m = match recent.map(|r| r.0) {
            // Small talk is about nothing, and a report after it isn't either.
            Some(m) if (m.id == "quiet") == (call == Call::Chat) => m,
            _ if call == Call::Chat => Moment { id: "quiet", vars: f.map(vars).unwrap_or_default() },
            _ => fresh().ok_or("No telemetry yet.")?,
        };
        // Asked for by hand: nothing pushes it away right after.
        self.last = Some((now, kind_of(m.id).weight.max(2)));
        Ok(self.write(&m, call, c))
    }

    /// The card as the overlay shows it. It is the current one from now on.
    pub fn show(&mut self, card: Card, c: &Settings, now: i64) -> Value {
        self.seq += 1;
        let v = card.view(c, self.seq);
        self.now = Some((card, now));
        v
    }

    /// The card that the player wants to send, once: what it is, and the words that may go out.
    pub fn send(&mut self, now: i64) -> Result<Card, String> {
        let (c, t) = self.now.as_ref().ok_or("There is no card to send. Say report card first.")?;
        if now - t > RECENT_MS {
            return Err("That card is too old to send. Say report card for a new one.".into());
        }
        let out = c.clone();
        self.close();
        Ok(out)
    }

    /// Changes with every card shown or closed.
    pub fn turn(&self) -> u64 {
        self.seq
    }

    pub fn close(&mut self) {
        self.seq += 1;
        self.now = None;
    }
}

fn names(c: &Settings, vars: &Vars) -> Vec<(&'static str, String)> {
    let short = |t: &str, or: &[&str]| t.split_whitespace().last().filter(|w| t.contains(' ') && (or.contains(&w.to_lowercase().as_str()) || w.chars().all(|c| c.is_ascii_digit()))).map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).unwrap_or_else(|| t.to_owned());
    // Without names: the ship says who is calling, and the call goes to anyone.
    let me = if !c.callsign.is_empty() { c.callsign.clone() } else { vars.get("ship").cloned().unwrap_or_else(|| "one on foot".into()) };
    let lead = if c.reports_to.is_empty() { "Anyone on this channel".to_owned() } else { c.reports_to.clone() };
    let all = if c.group.is_empty() { "All ships".to_owned() } else { format!("All {}", c.group) };
    const COUNT: &[&str] = &["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "lead", "leader", "actual"];
    let (two, led) = (short(&me, COUNT), short(&lead, COUNT));
    // Small talk by the leader goes to everyone too.
    let (lead, led) = if c.lead { (all.clone(), all.clone()) } else { (lead, led) };
    vec![("me", me), ("two", two), ("lead", lead), ("led", led), ("all", all)]
}

impl Card {
    pub fn view(&self, c: &Settings, id: u64) -> Value {
        let others: Vec<Value> = [Call::Report, Call::Support, Call::Order]
            .into_iter()
            .filter(|x| *x != self.call && self.call != Call::Chat)
            .map(|x| json!({ "call": x.id(), "name": x.name(), "say": format!("{} card", x.id()) }))
            .collect();
        json!({ "id": id, "call": self.call.id(), "name": self.call.name(), "who": c.name(), "why": self.moment.why(), "line": self.line(), "marks": self.marks, "tip": self.tip, "say": self.say.text(), "others": others, "ms": c.stay * 1000 })
    }

    /// What it is, what it asks for, and the words that may go out.
    pub fn goes_out(&self) -> (Call, &'static str, Say) {
        (self.call, kind_of(self.moment.id).ask, self.say.clone())
    }

    pub fn line(&self) -> String {
        format!("{} {}", self.open, self.body).trim().to_owned()
    }

    /// Whether the card can wait a moment for the AI. In a fight it comes at once.
    pub fn can_wait(&self) -> bool {
        kind_of(self.moment.id).weight < 3
    }

    pub fn same(&self, other: &Card) -> bool {
        self.line() == other.line()
    }

    // ------------------------------------------------------------ the AI's part

    /// What the local AI is asked. It never sees or writes the callsigns: it mixed those up.
    pub fn prompt(&self, c: &Settings) -> crate::ai::Prompt {
        let example = match c.character.as_str() {
            "soldier" => "Shields down, hull at 62 percent. Need a wingman on my left, now.",
            "smuggler" => "So, funny story: no shields, and the hull's at 62 percent. Be a darling and cover my left?",
            "rescue" => "Don't worry about me, but my shields are out and the hull is at 62 percent. Could someone cover my left, please?",
            "explorer" => "Hm, the shields have faded, and the hull says 62 percent. Would someone cover my left while I find a way out?",
            _ => "Great, no shields, hull's at 62 percent, and I'm not paid for this. Somebody get on my left, will you?",
        };
        crate::ai::Prompt {
            system: format!(
                "You are an actor who plays {}, in a space game. You get your own line for the radio. Say it in your own words, so that everyone hears who you are. \
                 It is about you and your ship: you are the one who reports, asks or orders. Keep every fact, every name, all numbers as digits, and what you ask for or order. \
                 Add no other facts, enemies, places or numbers. No greeting, no names of pilots. At most 26 words. Answer with the spoken words only.\n\n\
                 Example. Your line: My shields are down, hull 62 percent. I need cover on my left.\nYou say: {example}",
                c.style()
            ),
            user: format!("Your line: {}", self.body),
            max_tokens: 70,
            schema: None,
            loose: true,
        }
    }

    /// The card with the AI's words, if they still say the same.
    pub fn reworded(&self, answer: &str) -> Option<Card> {
        let t = answer.trim().trim_matches(['"', '“', '”']).trim();
        faithful(self, t).then(|| Card { body: t.to_owned(), marks: self.marks.iter().filter(|m| t.contains(m.as_str())).cloned().collect(), ..self.clone() })
    }
}

fn plain(t: &str) -> String {
    t.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Same numbers, same names, same matter and request, and nothing new that looks like a name.
fn faithful(card: &Card, t: &str) -> bool {
    let (old, new) = (plain(&card.body), plain(t));
    if t.is_empty() || t.contains(['\n', '*', '"', '“', '(', '#', '<']) || new.starts_with("here ")  || new.split(' ').count() > 32 || new == old {
        return false;
    }
    let numbers = |t: &str| { let mut n: Vec<String> = t.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(str::to_owned).collect(); n.sort(); n };
    if numbers(&card.body) != numbers(t) {
        return false;
    }
    // Numbers written out can't be checked.
    const WORDS: &[&str] = &["ten", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety", "hundred", "half", "quarter", "third"];
    if new.split(' ').any(|w| WORDS.contains(&w) && !old.split(' ').any(|o| o == w)) {
        return false;
    }
    let has = |words: &[&str]| words.iter().any(|w| format!(" {new}").contains(&format!(" {w}")));
    let k = kind_of(card.moment.id);
    // Answering the line instead of saying it, or left over from the example.
    const REPLY: &[&str] = &["i ll send", "i ll get", "i ll bring", "i m coming", "sending", "received", "acknowledged", "copy that", "on you", "follow you", "for you", "to you", "tell me what", "no orders", "you say", "i ll be", "i ll do"];
    if REPLY.iter().any(|r| format!(" {new} ").contains(&format!(" {r} ")) && !old.contains(r)) || (new.contains("62") && !old.contains("62")) {
        return false;
    }
    // What it likes to make up.
    const ADDED: &[&str] = &["enemy", "enemies", "hostile", "hostiles", "pirate", "pirates", "bandit", "bandits", "impact", "port", "starboard", "flank", "engine", "engines", "explosion", "explosions", "dead", "dying", "killed", "crew", "confirmed", "vector", "integrity", "weapons", "torpedo", "ejecting"];
    if ADDED.iter().any(|a| new.split(' ').any(|w| w == *a) && !old.split(' ').any(|w| w == *a)) {
        return false;
    }
    // Another side of the ship than the one that was hit.
    if ["front", "rear", "left", "right"].iter().any(|s| k.id == "shield_gone" && new.split(' ').any(|w| w == *s) && !old.split(' ').any(|w| w == *s)) {
        return false;
    }
    if card.call != Call::Chat && !k.keep.is_empty() && !has(k.keep) {
        return false;
    }
    for name in ["place", "dest", "side"] {
        if let Some(v) = card.moment.vars.get(name).map(|v| plain(v)).filter(|v| format!(" {old} ").contains(&format!(" {v} "))) {
            if !format!(" {new} ").contains(&format!(" {v} ")) && !(v == "rear" && has(&["back", "behind", "tail"])) {
                return false;
            }
        }
    }
    let wanted: &[&str] = match (card.call, k.ask, k.order) {
        (Call::Support, "cover", _) => &["cover", "back", "tail", "help", "escort", "friend", "close", "support"],
        (Call::Support, "fuel", _) => &["fuel", "refuel", "tanker", "tank", "gas", "fill"],
        (Call::Support, "medic", _) => &["medic", "doctor", "help"],
        (Call::Support, "air", _) => &["pick", "ride", "get me", "lift", "collect", "come"],
        (Call::Support, ..) => &["wingman", "ship", "company", "join", "fly with", "escort", "come", "eyes"],
        (Call::Order, _, "breakoff") => &["break", "disengage", "out", "leave", "follow", "back", "run", "regroup", "turn"],
        (Call::Order, _, "spread") => &["spread", "scatter", "room", "distance", "clear", "formation", "apart"],
        (Call::Order, _, "hold") => &["hold", "wait", "stop", "stay", "wander"],
        (Call::Order, ..) => &["form", "on me", "follow", "stay", "close", "cover", "come", "behind", "line up", "position", "to me", "between", "together"],
        _ => &[],
    };
    if !wanted.is_empty() && !has(wanted) {
        return false;
    }
    // A capital in the middle of a sentence is a name: only ones that were there.
    let mut start = true;
    for w in t.split_whitespace() {
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
        if !start && bare.chars().next().is_some_and(char::is_uppercase) && !matches!(bare.split(['\'', '’']).next(), Some("I")) && !old.split(' ').any(|o| plain(bare).split(' ').next() == Some(o)) {
            return false;
        }
        start = w.ends_with(['.', '!', '?']);
    }
    true
}

// ---------------------------------------------------------------- examples

/// Made-up moments for the Squad page and the overlay's preview, in the player's settings.
pub fn samples(c: &Settings, own: &Own) -> Vec<Value> {
    let v = |pairs: &[(&'static str, &str)]| -> Vars { pairs.iter().map(|(k, v)| (*k, (*v).to_owned())).collect() };
    let mut desk = Desk::with(own.clone());
    [
        ("shield_gone", v(&[("side", "rear"), ("Side", "Rear"), ("tail", "on my tail"), ("hull", "71 percent"), ("hull#", "71"), ("ship", "Cutlass Black")])),
        ("arrived", v(&[("dest", "Crusader"), ("good", "all systems good"), ("ship", "Cutlass Black")])),
        ("fuel_low", v(&[("fuel", "9 percent"), ("fuel#", "9"), ("place", "Yela"), ("ship", "Cutlass Black")])),
        ("quiet", v(&[("ship", "Cutlass Black")])),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (id, vars))| {
        let m = Moment { id, vars };
        let call = if c.lead && i == 0 { Call::Order } else { kind_of(id).first };
        let mut card = desk.write(&m, call, c).view(c, i as u64 + 1);
        card["demo"] = json!(true);
        card
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{Journey, MockShip};

    fn talon(character: &str) -> Settings {
        Settings { on: true, callsign: "Talon two".into(), reports_to: "Talon lead".into(), group: "Talon".into(), character: character.into(), ..Default::default() }
    }

    #[test]
    fn what_goes_out_has_nothing_of_the_game_in_it() {
        let vars = || -> Vars { [("hull", "71 percent"), ("hull#", "71"), ("shield", "8 percent"), ("shield#", "8"), ("fuel", "9 percent"), ("fuel#", "9"), ("qfuel", "9 percent"), ("qfuel#", "9"), ("health", "22 percent"), ("health#", "22"), ("oxygen", "7 percent"), ("oxygen#", "7"), ("place", "Yela"), ("dest", "Crusader"), ("ship", "Cutlass Black"), ("side", "rear"), ("Side", "Rear"), ("tail", "on my tail"), ("good", "all systems good"), ("done", "3")].into_iter().map(|(k, v)| (k, v.to_owned())).collect() };
        for who in CHARACTERS.iter().map(|c| c.0).chain([OWN]) {
            for name in ["Talon two", ""] {
                let c = Settings { callsign: name.into(), ..talon(who) };
                let mut d = Desk::default();
                for k in KINDS {
                    for call in [Call::Report, Call::Support, Call::Order, Call::Chat] {
                        for _ in 0..3 {
                            let card = d.write(&Moment { id: k.id, vars: vars() }, call, &c);
                            let t = card.say.text();
                            assert!(t.split(' ').count() > 3 && !t.contains(['{', '*', '~']) && !t.contains("  "), "{} {t}", k.id);
                            assert!(!t.contains(|x: char| x.is_ascii_digit()) && !["percent", "Yela", "Crusader", "Cutlass", "rear", "tail", "hull", "shield", "all systems"].iter().any(|w| t.contains(w)), "{} {t}", k.id);
                        }
                    }
                }
            }
        }
        // Card after card about nothing special: what goes out isn't heard again for a long while.
        for who in CHARACTERS.iter().map(|c| c.0) {
            let (c, mut d) = (talon(who), Desk::default());
            let said: std::collections::HashSet<String> = (0..8).map(|_| d.write(&Moment { id: "status", vars: vars() }, Call::Report, &c).say.body).collect();
            assert_eq!(said.len(), 8, "{who}");
            for m in MOODS {
                assert!(sections()[format!("send {}", m.0).as_str()].iter().filter(|l| Some(l.0) == letter(who)).count() >= 8, "{who} {}", m.0);
            }
        }
        // A card goes out once, and not when it is old.
        let (c, mut d) = (talon("soldier"), Desk::default());
        assert!(d.send(0).is_err());
        let card = d.write(&Moment { id: "shield_gone", vars: vars() }, Call::Support, &c);
        d.show(card.clone(), &c, 0);
        assert_eq!(d.send(5_000).unwrap().goes_out(), (Call::Support, "cover", card.say.clone()));
        assert!(d.send(6_000).is_err());
        d.show(card, &c, 0);
        assert!(d.send(RECENT_MS + 1).is_err());
    }

    #[test]
    fn every_character_has_a_line_for_everything() {
        let all = sections();
        // Only what every situation has for certain.
        let sure = |id: &str| -> Vars {
            let keys: &[&str] = match id {
                "hull_low" | "hull_critical" => &["hull", "hull#"],
                "fuel_low" => &["fuel", "fuel#"],
                "qfuel_low" => &["qfuel", "qfuel#"],
                "hurt" => &["health", "health#"],
                _ => &[],
            };
            keys.iter().map(|k| (*k, "44".to_owned())).collect()
        };
        let c0 = Settings::default();
        for k in KINDS {
            for (id, _, _) in CHARACTERS {
                let c = Settings { character: (*id).into(), ..c0.clone() };
                let mut desk = Desk::default();
                for call in [Call::Report, Call::Support, Call::Order] {
                    if k.id == "quiet" {
                        continue;
                    }
                    let card = desk.write(&Moment { id: k.id, vars: sure(k.id) }, call, &c);
                    assert!(!card.open.is_empty() && !card.tip.is_empty() && card.body.split_whitespace().count() >= 4 && !card.body.starts_with(' ') && !card.body.ends_with(' '), "{} {id} {call:?}: {card:?}", k.id);
                    assert!(!card.line().contains(['{', '}', '*']), "{card:?}");
                    assert!(card.line().split_whitespace().count() <= 34, "long: {}", card.line());
                }
                assert!(desk.write(&Moment { id: "quiet", vars: Vars::new() }, Call::Chat, &c).body.len() > 10);
            }
        }
        // Nothing misspelt: every name in brackets is one that exists, every line belongs to someone.
        let known = ["me", "two", "lead", "led", "all", "side", "Side", "tail", "hull", "hull#", "shield", "shield#", "fuel", "fuel#", "qfuel", "qfuel#", "place", "dest", "good", "health", "health#", "oxygen", "oxygen#", "done"];
        for (name, lines) in all {
            for (who, t) in lines {
                assert!("SMRHEO".contains(*who), "{name}: {t}");
                assert_eq!(t.matches('*').count() % 2, 0, "{t}");
                for part in t.split('{').skip(1) {
                    assert!(known.contains(&part.split('}').next().unwrap()), "{t}");
                }
            }
        }
    }

    #[test]
    fn a_demo_flight_brings_cards_that_fit() {
        let (j, ship, c) = (Journey::new(), MockShip::default(), talon("soldier"));
        let (mut desk, mut ids, mut shown) = (Desk::default(), vec![], vec![]);
        let mut t = 0;
        while (t as f64) < j.trip_ms() + 72_000.0 {
            let f = j.frame_at(t as f64, 0, &ship);
            if let Some(m) = desk.watch.step(&f, t) {
                ids.push(m.id);
                if let Some(card) = desk.happened(m, &c, t) {
                    shown.push((t, card.moment.id, card.line()));
                }
            }
            t += 100;
        }
        println!("{ids:?}\n{shown:#?}");
        for id in ["jump", "arrived", "fire", "shield_gone", "shields_down", "hull_low"] {
            assert!(ids.contains(&id), "{id} in {ids:?}");
        }
        assert!(!shown.is_empty() && shown.len() < ids.len());
        for w in shown.windows(2) {
            assert!(w[1].0 - w[0].0 >= 120_000 || kind_of(w[1].1).weight > kind_of(w[0].1).weight, "{w:?}");
        }
        assert!(shown.iter().all(|s| s.2.contains("Talon")), "{shown:?}");
    }

    fn ship(hull: f64, faces: [f64; 4]) -> Value {
        json!({ "vehicle": { "state": { "name": "Titan", "class_name": "T", "health": hull, "shields": { "level": 0.5, "faces": faces }, "flight": { "instruments": { "hydrogen_fuel": 0.6 }, "state": { "is_landed": false } } } } })
    }

    #[test]
    fn moments_come_once_and_a_boarded_wreck_is_no_news() {
        let mut w = Watch::default();
        assert_eq!(w.step(&ship(0.3, [0.0; 4]), 0), None, "as it was found");
        let mut w = Watch::default();
        let mut now = 0;
        let mut go = |w: &mut Watch, f: &Value| { now += 1000; w.step(f, now).map(|m| (m.id, m.vars.get("side").cloned())) };
        assert_eq!(go(&mut w, &ship(1.0, [1.0; 4])), None);
        assert_eq!(go(&mut w, &ship(0.8, [1.0, 0.0, 1.0, 1.0])), Some(("shield_gone", Some("rear".into()))));
        assert_eq!(go(&mut w, &ship(0.8, [1.0, 0.0, 1.0, 1.0])), None);
        assert_eq!(go(&mut w, &ship(0.2, [1.0, 0.0, 1.0, 1.0])).map(|m| m.0), Some("hull_critical"), "not low as well");
        assert_eq!(go(&mut w, &ship(0.2, [1.0; 4])).map(|m| m.0), Some("shields_back"));
        let down = json!({ "actor": { "vitals": { "health": { "current": 9.0, "max": 100.0 } } }, "events": { "events": [{ "type": "GAME_EVENT_TYPE_ACTOR_DOWNED" }] } });
        assert_eq!(go(&mut w, &down).map(|m| m.0), Some("down"), "not hurt as well");
        assert_eq!(go(&mut w, &down), None);
        // Shields switched off for NAV mode, then charging.
        let mut w = Watch::default();
        let mut nav = ship(1.0, [0.0; 4]);
        nav["vehicle"]["state"]["master_mode"] = json!({ "mode": "VEHICLE_MASTER_MODE_NAVIGATION" });
        for f in [&ship(1.0, [1.0; 4]), &nav, &ship(1.0, [0.0; 4]), &ship(1.0, [0.5; 4]), &ship(1.0, [1.0; 4])] {
            assert_eq!(go(&mut w, f), None);
        }
    }

    #[test]
    fn leaders_order_and_nameless_pilots_still_make_sense() {
        let m = |id: &'static str| Moment { id, vars: vars(&ship(0.4, [1.0; 4])) };
        let mut c = Settings { lead: true, ..talon("soldier") };
        let card = Desk::default().happened(m("hull_low"), &c, 0).unwrap();
        assert_eq!(card.call, Call::Order);
        assert!(card.line().starts_with("All Talon, this is Talon two. Hull is at 40 percent"), "{}", card.line());
        c = Settings { on: true, ..Default::default() };
        assert!(Desk::default().happened(m("hull_low"), &c, 0).unwrap().line().starts_with("Anyone on this channel, Titan. Hull"));
        c.character = "smuggler".into();
        assert!(Desk::default().happened(m("hull_low"), &c, 0).unwrap().line().starts_with("Anyone on this channel, it's Titan."));
        let v = Desk::default().happened(m("hull_low"), &talon("smuggler"), 0).unwrap().view(&talon("smuggler"), 1);
        assert!(v["line"].as_str().unwrap().starts_with("Lead, it's Two. Hull's at 40."), "{v}");
        assert_eq!((v["why"].as_str(), v["others"].as_array().unwrap().len()), (Some("Hull at 40%"), 2));
        assert_eq!(v["marks"], json!(["40"]));
    }

    #[test]
    fn asking_for_a_card() {
        let (mut desk, c, f) = (Desk::default(), talon("rescue"), ship(0.9, [1.0; 4]));
        assert!(desk.asked(None, &c, Some(&f), 0).is_err(), "nothing to change yet");
        assert!(desk.asked(Some(Call::Report), &c, None, 0).is_err());
        let a = desk.asked(Some(Call::Report), &c, Some(&f), 0).unwrap();
        assert!(a.line().contains("Hull 90 percent"), "{}", a.line());
        desk.show(a.clone(), &c, 0);
        let b = desk.asked(None, &c, Some(&f), 1000).unwrap();
        assert!(b.call == Call::Report && !b.same(&a), "another line is another one: {}", b.line());
        // About what just happened, and about now when that is long ago.
        let hit = desk.write(&Moment { id: "missile", vars: Vars::new() }, Call::Report, &c);
        desk.show(hit, &c, 2000);
        assert_eq!(desk.asked(Some(Call::Order), &c, Some(&f), 60_000).unwrap().moment.id, "missile");
        assert_eq!(desk.asked(Some(Call::Order), &c, Some(&f), 400_000).unwrap().moment.id, "status");
    }

    #[test]
    fn the_ai_may_only_reword() {
        let vars = Vars::from([("side", "rear".into()), ("Side", "Rear".into()), ("tail", "on my tail".into()), ("hull", "71 percent".into()), ("hull#", "71".into()), ("place", "Yela".into()), ("fuel", "9 percent".into()), ("fuel#", "9".into())]);
        let mut desk = Desk::default();
        let card = desk.write(&Moment { id: "shield_gone", vars: vars.clone() }, Call::Support, &talon("smuggler"));
        let ok = |t: &str| card.reworded(t).is_some();
        assert!(ok("My rear shield just walked out on me. Hull's at 71. Be a friend and watch my back?"), "{}", card.body);
        assert!(ok("\"Rear shield's gone, hull 71. I could use some cover.\""));
        for bad in [
            "My rear shield is gone. Hull's at 17. Watch my back?",
            "My rear shield is gone. Hull's seventy-one. Watch my back?",
            "My rear shield is gone. Watch my back?",
            "My left shield is gone. Hull's at 71. Watch my back?",
            "My rear shield is gone, hull's at 71.",
            "Everything is great, 71 friends watch my back.",
            "My rear shield is gone near Daymar. Hull's at 71. Watch my back?",
            "I'll send a friend. Your rear shield is gone, hull 71, watch your back.",
            "Here you go: my rear shield is gone, hull 71, cover me.",
            "",
        ] {
            assert!(!ok(bad), "{bad}");
        }
        let new = card.reworded("Rear shield's gone, hull 71. Cover me, will you?").unwrap();
        assert!(new.line().starts_with("Lead, it's Two. Rear shield"), "the callsigns stay ours: {}", new.line());
    }

    #[test]
    fn settings_are_checked() {
        assert!(Settings { character: "pirate".into(), ..Default::default() }.cleaned().is_err());
        assert!(Settings { callsign: "x".repeat(25), ..Default::default() }.cleaned().is_err());
        assert!(Settings { callsign: "{me}".into(), ..Default::default() }.cleaned().is_err());
        let c = Settings { callsign: "  Talon   two ".into(), stay: 1, gap: 0, character: OWN.into(), ..Default::default() }.cleaned().unwrap();
        assert_eq!((c.callsign.as_str(), c.stay, c.gap), ("Talon two", 5, 15));
        assert!(!c.wants_ai() && c.made_up().is_none());
        assert_eq!(samples(&talon("explorer"), &Own::default()).len(), 4);
    }

    #[test]
    fn a_made_up_character_gets_its_sayings() {
        let lines = Own::lines("- Blast and barnacles!\n\"Faith guides my blade\"\nWhat now?\nHull at 40 percent. Blast and barnacles! No.\n");
        assert_eq!(lines, ["Blast and barnacles!", "Faith guides my blade."]);
        assert_eq!(Own::prompts("a pirate").len(), 5);
        let own = Own { about: "a pirate".into(), sayings: [("fight".to_owned(), lines)].into() };
        let mut c = Settings { own: "a pirate".into(), ..talon(OWN) };
        let mut desk = Desk::with(own);
        let m = Moment { id: "hull_low", vars: Vars::from([("hull", "40 percent".into())]) };
        let a = desk.write(&m, Call::Support, &c).line();
        assert!(a.starts_with("Talon lead, Talon two. Faith guides my blade. Hull is at 40 percent and falling. "), "{a}");
        assert!(desk.write(&m, Call::Report, &c).line().ends_with("40 percent left. Blast and barnacles!"));
        // Described anew: the old sayings don't fit any more.
        c.own = "a nun".into();
        assert!(!desk.write(&m, Call::Support, &c).line().contains("blade"));
    }
}
