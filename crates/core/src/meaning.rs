//! Commands in the player's own words: "enable my lights" is "lights on", "could you open my
//! doors" is "open doors".
//!
//! This is a plain word table, not the AI. A sentence counts only when every word in it is
//! understood and it can mean just one thing, so "don't open the doors" or "should I open the
//! doors?" never becomes a command. Freer sentences go to the local AI, which may only suggest one
//! of the same commands: the player says yes before anything is pressed.

use crate::copilot::{normalize, parse, Command, NavCmd, Query, PHRASES};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// On and off, and the thing's name alone switches it.
    Switch,
    /// On and off, but the name alone isn't a command ("shields" may be a question).
    Asked,
    /// Only ever chosen, never switched off ("SCM mode").
    Mode,
    /// Done once ("ping").
    Once,
}

struct Thing {
    /// Also what the command is called when no phrase of the list fits.
    names: &'static [&'static str],
    action: &'static str,
    label: &'static str,
    kind: Kind,
    /// Its own words for on, off, and for doing it.
    on: &'static [&'static str],
    off: &'static [&'static str],
    /// The names mean the opposite state ("coupled").
    inverse: &'static [&'static str],
}

const NONE: &[&str] = &[];
const fn switch(names: &'static [&'static str], action: &'static str, label: &'static str) -> Thing {
    Thing { names, action, label, kind: Kind::Switch, on: NONE, off: NONE, inverse: NONE }
}

const THINGS: &[Thing] = &[
    Thing {
        on: &["down", "lower", "deploy", "extend", "drop", "put down", "get down", "bring down", "out", "put out", "open"],
        off: &["up", "raise", "retract", "put up", "pull up", "bring up", "get up", "stow", "lift", "in", "pull in", "put away", "close"],
        ..switch(&["landing gear", "landing gears", "gear", "gears", "landing legs"], "v_toggle_landing_system", "Landing gear")
    },
    Thing { off: &["turn out", "out"], ..switch(&["lights", "light", "headlights", "headlight", "head lights", "landing lights", "ship lights"], "v_lights", "Lights") },
    Thing { on: &["open", "open up"], off: &["close", "shut", "close up"], ..switch(&["doors", "door", "ship doors"], "v_toggle_all_doors", "Doors") },
    Thing { kind: Kind::Asked, on: &["lock", "lock up"], off: &["unlock"], ..switch(&["door locks", "doors", "door", "ship doors"], "v_toggle_all_doorlocks", "Door locks") },
    Thing { kind: Kind::Asked, on: &["up"], off: &["down"], ..switch(&["ship power", "power", "ship"], "v_power_toggle", "Ship power") },
    Thing { kind: Kind::Asked, ..switch(&["engine power", "engines", "engine", "thrusters", "power to engines", "thruster power"], "v_power_toggle_thrusters", "Engine power") },
    Thing { kind: Kind::Asked, on: &["raise", "up"], off: &["lower", "drop", "down"], ..switch(&["shield power", "shields", "shield", "power to shields", "shield generators"], "v_power_toggle_shields", "Shield power") },
    Thing { kind: Kind::Asked, on: &["arm"], off: &["disarm"], ..switch(&["weapon power", "weapons", "guns", "weapons power", "power to weapons"], "v_power_toggle_weapons", "Weapon power") },
    Thing { kind: Kind::Mode, ..switch(&["scm mode", "scm", "s c m mode", "s c m"], "v_master_mode_set_scm", "SCM mode") },
    Thing { kind: Kind::Mode, ..switch(&["stealth mode", "stealth"], "v_master_mode_set_stealth", "Stealth mode") },
    Thing { on: &["down", "deploy"], off: &["up", "retract"], ..switch(&["vtol", "vtol mode", "v t o l"], "v_vtol_toggle", "VTOL") },
    switch(&["night vision", "nightvision"], "v_light_amplification_toggle", "Night vision"),
    Thing { kind: Kind::Once, on: &["send", "send out", "do", "fire", "trigger", "make", "use", "again"], ..switch(&["ping", "radar ping", "ping radar", "ping with radar"], "v_invoke_ping", "Radar ping") },
    Thing { kind: Kind::Once, on: &["next", "change", "cycle", "switch"], ..switch(&["operator mode", "next operator mode"], "v_operator_mode_cycle_forward", "Operator mode") },
    Thing { on: &["go"], inverse: &["coupled mode", "coupled"], ..switch(&["decoupled mode", "decoupled", "decouple mode", "decouple"], "v_ifcs_vector_decoupling_toggle", "Decoupled mode") },
    Thing { off: &["stop"], ..switch(&["cruise control", "cruise mode", "cruise"], "v_ifcs_throttle_swap_mode", "Cruise control") },
    switch(&["speed limiter", "limiter", "speed limit"], "v_ifcs_speed_limiter_toggle", "Speed limiter"),
    switch(&["g safe", "g safety", "gsafe", "g safe mode", "g force safety"], "v_ifcs_toggle_gforce_safety", "G-Safe"),
    switch(&["gravity compensation", "gravity comp"], "v_ifcs_gravity_compensation_toggle", "Gravity compensation"),
    switch(&["proximity assist", "proximity assistance"], "v_ifcs_proximity_assist_toggle", "Proximity assist"),
    switch(&["stability assist", "stability assistance"], "v_ifcs_stability_toggle", "Stability assist"),
    switch(&["precision mode", "precision"], "v_ifcs_toggle_esp", "Precision mode"),
    // "On" for gimbals is what the game's own setting calls it: locked.
    Thing { on: &["lock"], off: &["unlock", "free", "release"], ..switch(&["gimbals", "gimbal"], "v_weapon_gimbals_state_toggle", "Gimbals") },
    switch(&["staggered fire", "stagger fire", "staggered"], "v_weapon_staggered_fire_toggle", "Staggered fire"),
];

const ON: &[&str] = &["on", "turn on", "switch on", "put on", "enable", "activate", "engage", "start", "power on", "power up", "start up"];
const OFF: &[&str] = &["off", "turn off", "switch off", "put off", "disable", "deactivate", "disengage", "shut off", "shut down", "kill", "cut", "power off", "power down"];
const TOGGLE: &[&str] = &["toggle", "flip", "hit", "press"];
const CHOOSE: &[&str] = &["go", "go to", "go into", "switch to", "change to", "set", "set to", "enter", "use"];

/// Polite or roundabout beginnings.
const OPENINGS: &[&str] = &[
    "can you", "could you", "would you", "will you", "can we", "could we", "i want you to", "i need you to", "i would like you to", "id like you to", "i want to", "i need to", "i would like to", "id like to", "i wanna", "lets", "let us",
    "go ahead and", "copilot", "computer", "please", "hey", "ok", "okay", "now", "and", "just", "quickly", "alright", "um", "uh",
];
/// "I need lights": asks for the thing to be on.
const WISHES: &[&str] = &["i want", "i need", "give me", "get me", "i would like", "id like"];
const ENDINGS: &[&str] = &["of my ship", "of ship", "on my ship", "on ship", "in my ship", "in ship", "for my ship", "for me", "right now", "for us", "please", "now", "copilot", "thanks", "thank you", "mate", "again"];
const FILLERS: &[&str] = &["my", "the", "a", "an", "our", "all", "please", "just", "me", "these", "those", "this", "that", "ships"];

/// Words that turn a sentence around. Nothing said with one of them is ever a command.
pub fn negated(said: &str) -> bool {
    words(said).split(' ').any(|w| matches!(w, "dont" | "not" | "never" | "no" | "cant" | "shouldnt" | "wont" | "without" | "didnt" | "doesnt" | "isnt" | "wouldnt"))
}

/// Tells the copilot not to do something. "I can't see a thing" says no too, but wants something.
pub fn forbids(said: &str) -> bool {
    let t = words(said);
    negated(said) && !["i dont ", "we dont ", "i cant ", "we cant "].iter().any(|o| t.starts_with(o))
}

/// Asked of the copilot ("can you ..."), though it may sound like a question.
pub fn is_request(said: &str) -> bool {
    let t = words(said);
    ["can you ", "could you ", "would you ", "will you ", "i want ", "i need ", "id like ", "i would like ", "lets ", "please "].iter().any(|o| t.starts_with(o)) || t.ends_with(" please")
}

fn words(said: &str) -> String {
    normalize(&said.replace(['\'', '\u{2019}'], ""))
}

fn cut<'a>(t: &'a str, start: &str) -> Option<&'a str> {
    t.strip_prefix(start).and_then(|r| r.strip_prefix(' '))
}

/// The sentence without its polite parts, and whether it wishes for something.
fn core(said: &str) -> (String, bool) {
    let all = words(said);
    let (mut t, mut wish) = (all.as_str(), false);
    'more: loop {
        for o in WISHES {
            // "I want to ..." is an opening, longer than the wish.
            if let Some(r) = cut(t, o).filter(|_| !OPENINGS.iter().any(|x| x.len() > o.len() && cut(t, x).is_some())) {
                (t, wish) = (r, true);
                continue 'more;
            }
        }
        if let Some(r) = OPENINGS.iter().filter_map(|o| cut(t, o)).min_by_key(|r| r.len()) {
            t = r;
            continue;
        }
        if let Some(r) = ENDINGS.iter().filter_map(|e| t.strip_suffix(e).and_then(|r| r.strip_suffix(' '))).min_by_key(|r| r.len()) {
            t = r;
            continue;
        }
        break;
    }
    (t.split(' ').filter(|w| !FILLERS.contains(w)).collect::<Vec<_>>().join(" "), wish)
}

/// What is left of `t` without `name`, wherever it stands.
fn without(t: &str, name: &str) -> Option<String> {
    let padded = format!(" {t} ");
    let at = padded.find(&format!(" {name} "))?;
    let rest = format!("{} {}", &padded[..at], &padded[at + name.len() + 1..]);
    Some(rest.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn meant(thing: &Thing, name: &str, rest: &str, wish: bool) -> Option<Command> {
    let act = |want| Some(Command::Action { action: thing.action, label: thing.label, want });
    let turn = |on: bool| act(Some(on != thing.inverse.contains(&name)));
    match thing.kind {
        Kind::Once => (rest.is_empty() || thing.on.contains(&rest)).then(|| act(None))?,
        Kind::Mode => (rest.is_empty() || ON.contains(&rest) || CHOOSE.contains(&rest)).then(|| act(Some(true)))?,
        _ if thing.on.contains(&rest) => turn(true),
        _ if thing.off.contains(&rest) => turn(false),
        // The words "on" and "off" say nothing clear about doors and gimbals.
        _ if matches!(thing.action, "v_toggle_all_doors" | "v_weapon_gimbals_state_toggle") => (TOGGLE.contains(&rest) || (rest.is_empty() && !wish)).then(|| act(None))?,
        _ if ON.contains(&rest) || (rest.is_empty() && wish) => turn(true),
        _ if OFF.contains(&rest) => turn(false),
        _ if TOGGLE.contains(&rest) => act(None),
        Kind::Switch if rest.is_empty() => if thing.inverse.contains(&name) { turn(true) } else { act(None) },
        _ => None,
    }
}

/// The one command this sentence asks for, if every word of it is clear.
fn command_of(said: &str) -> Option<Command> {
    let (t, wish) = core(said);
    if t.is_empty() {
        return None;
    }
    let mut found: Option<Command> = None;
    let mut note = |c: Command| match found {
        Some(f) if f != c => false,
        _ => {
            found = Some(c);
            true
        }
    };
    // The list itself, said politely ("could you give me a status report").
    if let Some(c) = parse(&t) {
        return Some(match c {
            Command::Action { action, label, want: None } if wish && THINGS.iter().any(|x| x.action == action && matches!(x.kind, Kind::Switch) && !matches!(action, "v_toggle_all_doors" | "v_weapon_gimbals_state_toggle")) => Command::Action { action, label, want: Some(true) },
            c => c,
        });
    }
    for thing in THINGS {
        for name in thing.names.iter().chain(thing.inverse) {
            if let Some(c) = without(&t, name).and_then(|rest| meant(thing, name, &rest, wish)) {
                if !note(c) {
                    return None;
                }
            }
        }
    }
    if found.is_none() {
        for (names, q) in READINGS {
            for name in *names {
                if without(&t, name).is_some_and(|rest| ["show", "tell", "check", "report", "read", "read out", "status", "check status", "level", "levels", "check level", "check levels", "tell about"].contains(&rest.as_str())) {
                    return Some(Command::Query(*q));
                }
            }
        }
    }
    found
}

const READINGS: &[(&[&str], Query)] = &[
    (&["shields", "shield", "shield status", "shield level", "shield levels"], Query::Shields),
    (&["fuel", "fuel status", "fuel level", "fuel levels"], Query::Fuel),
    (&["vitals", "health", "vital signs", "oxygen", "water", "food"], Query::Vitals),
    (&["ship status", "ship", "systems", "hull"], Query::Status),
    (&["location", "position"], Query::Location),
    (&["atmosphere", "air"], Query::Air),
    (&["objective", "mission", "contract"], Query::Objective),
    (&["eta", "arrival time", "time to arrival"], Query::Eta),
];

/// What a sentence means, as a phrase that [`resolve`] reads the same way.
pub fn understand(said: &str) -> Option<String> {
    (!negated(said)).then(|| command_of(said))?.map(|c| name_of(&c))
}

/// A phrase from the list, or the short form that `understand` gives.
pub fn resolve(text: &str) -> Option<Command> {
    parse(text).or_else(|| (!negated(text)).then(|| command_of(text))?)
}

/// The phrase from the list for a command, else a short one ("shields off").
fn name_of(c: &Command) -> String {
    if let Some((p, _)) = PHRASES.iter().find(|(_, x)| x == c) {
        return (*p).to_owned();
    }
    let Command::Action { action, want, .. } = c else { return String::new() };
    let Some(t) = THINGS.iter().find(|t| t.action == *action) else { return String::new() };
    let word = match (*action, want) {
        ("v_weapon_gimbals_state_toggle", Some(true)) => "lock",
        ("v_weapon_gimbals_state_toggle", Some(false)) => "unlock",
        (_, Some(true)) => "on",
        (_, Some(false)) => "off",
        (_, None) => return t.names[0].to_owned(),
    };
    if word.ends_with("lock") { format!("{word} {}", t.names[0]) } else { format!("{} {word}", t.names[0]) }
}

/// Every command there is, by one name each: what the local AI may choose from.
pub fn all() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<Command> = Vec::new();
    let states = THINGS.iter().filter(|t| matches!(t.kind, Kind::Switch | Kind::Asked)).flat_map(|t| [true, false].map(|on| Command::Action { action: t.action, label: t.label, want: Some(on) }));
    for c in PHRASES.iter().map(|(_, c)| *c).chain(states) {
        // Named by state where possible: "lights on" says more than "lights".
        let vague = matches!(c, Command::Action { action, want: None, .. } if THINGS.iter().any(|t| t.action == action && matches!(t.kind, Kind::Switch | Kind::Asked)));
        if !vague && !seen.contains(&c) {
            seen.push(c);
            out.push(name_of(&c));
        }
    }
    out
}

/// How many commands are offered when it isn't clear.
pub const OFFER: usize = 3;

/// Commands a sentence may have meant, going by the things it names. Only ever offered.
pub fn maybe(said: &str) -> Vec<String> {
    let t = words(said);
    if t.is_empty() || negated(said) {
        return Vec::new();
    }
    let any = |list: &[&str]| list.iter().any(|w| without(&t, w).is_some());
    let mut out: Vec<String> = Vec::new();
    for thing in THINGS {
        // By its first names only: "ship" or "power" alone says too little.
        if !thing.names.iter().any(|n| *n != "ship" && *n != "power" && without(&t, n).is_some()) {
            continue;
        }
        let act = |want| name_of(&Command::Action { action: thing.action, label: thing.label, want });
        let (on, off) = match thing.kind {
            Kind::Mode => (true, false),
            Kind::Once => {
                out.push(act(None));
                continue;
            }
            // "On" and "off" belong to something else when it is about doors.
            _ if thing.label.starts_with("Door") => (any(thing.on), any(thing.off)),
            Kind::Switch | Kind::Asked => (any(thing.on) || any(ON), any(thing.off) || any(OFF)),
        };
        if thing.action == "v_toggle_all_doorlocks" && !on && !off {
            continue;
        }
        if on || !off {
            out.push(act(Some(true)));
        }
        if off || (!on && !off) {
            out.push(act(Some(false)));
        }
    }
    for (names, q) in READINGS {
        if any(&names[..1]) {
            out.push(name_of(&Command::Query(*q)));
        }
    }
    let mut seen = Vec::new();
    out.retain(|p| !seen.contains(p) && { seen.push(p.clone()); true });
    out.truncate(OFFER);
    out
}

/// Two commands for the same thing, such as lights on and lights off.
pub fn opposite(a: &str, b: &str) -> bool {
    matches!((resolve(a), resolve(b)), (Some(Command::Action { action: x, .. }), Some(Command::Action { action: y, .. })) if x == y)
}

/// In a few words, what a command does (shown beside it when it is offered).
pub fn about(phrase: &str) -> String {
    match resolve(phrase) {
        Some(Command::Action { action, label, want: Some(on) }) => format!("{label}: one press, none if already {}", crate::copilot::state_word(action, on)),
        Some(Command::Action { label, .. }) => format!("{label}: one press"),
        Some(Command::Query(_)) => "Tells you, presses nothing".into(),
        Some(Command::Replay) => "Saves the last minute in the Gallery".into(),
        Some(Command::Nav(NavCmd::Water | NavCmd::FillStop | NavCmd::Land | NavCmd::Island | NavCmd::Beach | NavCmd::Terrain(_) | NavCmd::Marks | NavCmd::UndoMark | NavCmd::BaseHere)) => "Changes your own map of the planet, presses nothing".into(),
        Some(Command::Radio(_)) => "Roleplay card on the overlay, presses nothing".into(),
        Some(Command::Nav(NavCmd::Mapping)) => "Tells you your points and what you mapped".into(),
        Some(Command::Nav(_)) => "Saved places in VerseLink, presses nothing".into(),
        None => String::new(),
    }
}

/// The AI's task when a sentence isn't clear by itself: which commands could be meant.
pub fn ai_system() -> String {
    format!(
        "A pilot in the game Star Citizen talks to the ship's copilot. Find the command from the list that the pilot wants done now. \
         Usually that is one command. Only if the words fit several, give up to three, the most likely first. \
         Give an empty list if the pilot asks for information that no command gives, only talks, or wants something that isn't in the list.\n\
         Examples: \"it's too dark out there\": [\"lights on\"]. \"get the wheels out, we're landing\": [\"gear down\"]. \"I'm hungry\": []. \"fire a missile\": [].\n\nCommands: {}.",
        all().join(", ")
    )
}

pub fn ai_schema() -> serde_json::Value {
    serde_json::json!({ "type": "object", "properties": { "commands": { "type": "array", "maxItems": OFFER, "items": { "type": "string", "enum": all() } } }, "required": ["commands"] })
}

/// What the AI chose, as far as it is in the list.
pub fn ai_choice(answer: &str) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(answer.trim()).unwrap_or_default();
    let known = all();
    let mut out: Vec<String> = Vec::new();
    for p in v["commands"].as_array().into_iter().flatten().filter_map(|p| p.as_str()) {
        if known.iter().any(|k| k == p) && !out.iter().any(|o| o == p) {
            out.push(p.to_owned());
        }
    }
    out.truncate(OFFER);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_words_reach_the_right_command() {
        for (said, want) in [
            ("Enable my lights.", "lights on"), ("Open my doors.", "open doors"), ("Turn on the lights", "lights on"), ("Switch my lights off please", "lights off"), ("Can you turn the lights on?", "lights on"),
            ("Could you please open the doors for me?", "open doors"), ("Shut the door", "close doors"), ("Lock my ship's doors", "lock doors"), ("Unlock all doors", "unlock doors"), ("Lower the landing gear", "gear down"),
            ("Put my gear up", "gear up"), ("Retract landing gear.", "gear up"), ("I need lights", "lights on"), ("Give me the lights", "lights on"), ("I want to open the doors", "open doors"), ("Raise shields", "shield power on"),
            ("Turn off my shields", "shield power off"), ("Kill the engines", "engines off"), ("Cut the engines", "engines off"), ("Cut engines now", "engines off"), ("Power up the ship", "ship power on"), ("Turn off the ship", "ship power off"), ("Go to stealth mode", "stealth mode"), ("Switch to SCM", "scm mode"),
            ("Activate night vision", "night vision on"), ("Send a radar ping", "radar ping"), ("Please ping", "radar ping"), ("Turn on cruise control", "cruise control on"), ("Go decoupled", "decoupled mode on"), ("Turn on coupled mode", "decoupled mode off"),
            ("Unlock the gimbals", "unlock gimbals"), ("Reset my g meter", "reset g meter"), ("Check my fuel", "fuel"), ("Show me my shields", "shield status"), ("Give me a status report", "status report"), ("Enable my lights on my ship right now", "lights on"),
            ("Let's open the doors", "open doors"), ("Toggle the lights", "lights"), ("Disable the speed limiter", "speed limiter off"), ("Arm weapons", "weapon power on"),
        ] {
            assert_eq!(understand(said).as_deref(), Some(want), "{said}");
        }
    }

    #[test]
    fn unclear_words_are_no_command() {
        for said in [
            "Don't open my doors", "Do not turn on the lights", "Never lower the gear", "Should I open the doors?", "Are my doors open?", "Is the light on?", "Why did the lights go off?", "Can I open the doors?", "Did you open the doors?",
            "Open the doors and turn on the lights", "Turn the lights on later", "Can you turn the lights on for me later?", "Turn the lights on when we land", "Disable stealth mode", "Ping ten times", "Shields", "My shields are down", "The lights are on", "I opened the doors",
            "Open", "Turn it on", "Lights doors", "What does lights on do", "Close the lights", "Enable gimbals", "", "Should I put the gear down before I land?", "How are my shields?", "Turn on the oven",
        ] {
            assert_eq!(understand(said), None, "{said}");
        }
    }

    #[test]
    fn offers_what_may_be_meant() {
        assert_eq!(maybe("Open the doors and turn on the lights"), ["lights on", "open doors"]);
        assert_eq!(maybe("Something with the lights"), ["lights on", "lights off"]);
        assert_eq!(maybe("Turn the lights on when we land"), ["lights on"]);
        assert!(forbids("Don't open the doors") && !forbids("I can't see a thing out there"));
        assert!(maybe("Don't touch the lights").is_empty() && maybe("What a nice ship").is_empty());
        assert_eq!(ai_choice(r#"{"commands":["lights on","self destruct","lights on","gear down"]}"#), ["lights on", "gear down"]);
        assert!(ai_choice("lights on").is_empty());
        assert!(opposite("lights on", "lights off") && !opposite("close doors", "lock doors"));
        assert!(all().iter().all(|p| !about(p).is_empty()));
    }

    #[test]
    fn water_and_land() {
        use crate::listen::match_said;
        let none = Default::default();
        for (said, want) in [("No water.", NavCmd::Land), ("There's no water below.", NavCmd::Land), ("No water here", NavCmd::Land), ("This isn't water", NavCmd::Land), ("Island below", NavCmd::Island), ("Fill with water.", NavCmd::Water), ("Fill it with water", NavCmd::Water), ("This is water", NavCmd::Water), ("Stop filling", NavCmd::FillStop)] {
            assert_eq!(match_said(said, false, &none).and_then(|p| resolve(&p)), Some(Command::Nav(want)), "{said}");
        }
        for said in ["Is there water below?", "Don't fill with water", "I need water", "No water left in my bottle"] {
            assert!(!matches!(match_said(said, false, &none).or_else(|| understand(said)).and_then(|p| resolve(&p)), Some(Command::Nav(_))), "{said}");
        }
    }

    #[test]
    fn every_name_means_itself() {
        let all = all();
        for p in &all {
            let c = resolve(p).unwrap_or_else(|| panic!("{p}"));
            assert_eq!(&name_of(&c), p);
            assert!(!negated(p) && all.iter().filter(|x| *x == p).count() == 1, "{p}");
        }
        assert!(all.contains(&"lights on".to_owned()) && all.contains(&"shield power off".to_owned()) && !all.contains(&"lights".to_owned()));
        assert!(THINGS.iter().all(|t| PHRASES.iter().any(|(_, c)| matches!(c, Command::Action { action, label, .. } if *action == t.action && *label == t.label))));
    }
}
