//! At which station the player is, and what is said when they ask to land there or to leave.
//! The place comes from the game's own location names. It stays on this PC: the squad never gets it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The game's own action for "Request landing" and "Request takeoff". Apps may only send it if the game offers it.
pub const ACTION: &str = "v_atc_request";
/// The key the game has for it from the start.
pub const GAME_KEY: &str = "Alt+N";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Landing {
    /// At a station its control speaks to the player instead of their own station, until they leave.
    pub auto: bool,
    pub key: String,
    /// The game has the same key for its landing request. Then VerseLink only talks, and sends nothing.
    pub bound: bool,
}

impl Landing {
    /// A press of the player's key sends the request to the game. Never on the game's own key: that would be two requests.
    pub fn sends(&self) -> bool {
        !self.bound && !self.key.eq_ignore_ascii_case(GAME_KEY)
    }
}

/// Places with a landing control whose names don't say so.
const KNOWN: [&str; 13] = ["area18", "area 18", "lorville", "new babbage", "orison", "levski", "grimhex", "grim hex", "checkmate", "orbituary", "baijini point", "port tressler", "everus harbor"];

fn is_station(id: &str, name: &str) -> bool {
    let (i, n) = (id.to_lowercase(), name.to_lowercase());
    // An outpost has pads, but nobody to ask.
    if name.trim().is_empty() || i.contains("outpost") || i.contains("solarsystem") {
        return false;
    }
    let word = |w: &str| n.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    i.starts_with("lz_") || i.starts_with("station_") || i.starts_with("gateway_") || i.contains("reststop") || i.contains("landingzone") || i.contains("spacestation")
        || KNOWN.iter().any(|k| n.starts_with(k)) || ["station", "gateway", "spaceport", "starport", "harbor"].into_iter().any(word)
}

/// The station the player is at, by the game's location names: the innermost that is one.
pub fn at(frame: &Value) -> Option<String> {
    let s = |l: &Value, k: &str| l[k].as_str().unwrap_or("").to_owned();
    let h = frame.pointer("/actor/state/location/hierarchy")?.as_array()?;
    let found = h.iter().rev().map(|l| (s(l, "id"), s(l, "display_name"))).find(|(i, n)| is_station(i, n))?;
    Some(crate::radio::tidy(&found.1, 40)).filter(|n| !n.is_empty() && !n.contains(['@', '%', '~']))
}

/// What its control is called on the radio.
pub fn called(place: &str) -> String {
    if place.to_lowercase().split_whitespace().any(|w| ["station", "gateway", "control"].contains(&w)) { place.to_owned() } else { format!("{place} Control") }
}

/// In a ship; and whether it stands on its gear, so that they want to leave.
pub fn landed(frame: &Value) -> Option<bool> {
    let v = frame.pointer("/vehicle/state").filter(|v| v.is_object())?;
    Some(v.pointer("/flight/state/is_landed").and_then(Value::as_bool).unwrap_or(false))
}

/// What a request means now. The game has one key for all three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    Land,
    Takeoff,
    /// Held by a docking arm or tube: on no gear, and still about to leave.
    Undock,
}

/// A touch of the ground is no landing.
const STOOD_MS: i64 = 4_000;
/// This long after lifting off they still want to get out, not down again.
const LIFTED_MS: i64 = 3 * 60_000;
/// Away from the seat for less than this is no boarding.
const AWAY_MS: i64 = 60_000;
/// Faster than anybody flies in a hangar, in m/s.
const OUT: f64 = 100.0;

/// Whether the player's ship stood a moment ago, or hasn't moved since they got in.
#[derive(Default)]
pub struct Ground {
    stands_since: Option<i64>,
    stood: Option<i64>,
    /// Not moved since they got in.
    parked: bool,
    ship: Option<i64>,
    started: bool,
}

impl Ground {
    pub fn tick(&mut self, frame: &Value, now: i64) {
        let boarded = std::mem::replace(&mut self.started, true);
        let Some(down) = landed(frame) else { return self.stands_since = None };
        // In a ship already when VerseLink started: nobody knows where it came from.
        if self.ship.map_or(boarded, |t| now - t > AWAY_MS) {
            self.parked = true;
        }
        self.ship = Some(now);
        let speed = frame.pointer("/vehicle/state/flight/instruments/speed").and_then(Value::as_f64).unwrap_or(0.0).abs();
        if down {
            if now - *self.stands_since.get_or_insert(now) >= STOOD_MS {
                self.stood = Some(now);
            }
        } else {
            self.stands_since = None;
        }
        if speed > 3.0 {
            self.parked = false;
        }
        if speed > OUT {
            self.stood = None;
        }
    }

    /// They left the station: coming back is a landing.
    pub fn gone(&mut self) {
        self.stood = None;
    }

    /// What they ask for now, and how long ago they stood. None: not in a ship.
    pub fn ask(&self, frame: &Value, now: i64) -> Option<(Ask, Option<i64>)> {
        let ago = self.stood.map(|t| now - t).filter(|t| *t <= LIFTED_MS);
        Some(match landed(frame)? {
            true => (Ask::Takeoff, None),
            false if ago.is_some() => (Ask::Takeoff, ago),
            false if self.parked => (Ask::Undock, None),
            false => (Ask::Land, None),
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Move {
    Arrived(String),
    Left(String),
}

const SETTLE_MS: i64 = 3_000;
/// The names come and go close to a station.
const GONE_MS: i64 = 20_000;
/// After a jump to a station the game may name only the planet for a while.
const NEAR_MS: i64 = 10 * 60_000;

#[derive(Default)]
pub struct Watch {
    pub at: Option<String>,
    /// Another place, or none, since then.
    turning: Option<(Option<String>, i64)>,
    /// Where the last jump went, if that was a station: until when it counts.
    jumped: Option<(String, i64)>,
    seen: bool,
}

impl Watch {
    pub fn tick(&mut self, frame: &Value, now: i64) -> Option<Move> {
        let q = frame.pointer("/vehicle/state/quantum_travel");
        if q.is_some_and(|q| q["state"] == "QUANTUM_TRAVEL_STATE_TRAVELING") {
            let d = q.map(|q| &q["destination"]).filter(|d| is_station(d["id"].as_str().unwrap_or(""), d["display_name"].as_str().unwrap_or("")));
            self.jumped = d.map(|d| (crate::radio::tidy(d["display_name"].as_str().unwrap_or(""), 40), now + NEAR_MS)).or(self.jumped.take().filter(|_| q.is_some_and(|q| q["destination"].is_null())));
            self.turning = None;
            return self.at.take().map(Move::Left);
        }
        let place = at(frame).or_else(|| self.jumped.as_ref().filter(|j| now < j.1).map(|j| j.0.clone()));
        if !self.seen {
            // The app or the game just started: that is no arrival.
            self.seen = true;
            self.at = place;
            return None;
        }
        if place == self.at {
            self.turning = None;
            return None;
        }
        let since = match &self.turning {
            Some((p, t)) if *p == place => *t,
            _ => {
                self.turning = Some((place, now));
                return None;
            }
        };
        if now - since < if place.is_some() { SETTLE_MS } else { GONE_MS } {
            return None;
        }
        self.turning = None;
        let old = std::mem::replace(&mut self.at, place.clone());
        place.map(Move::Arrived).or(old.map(Move::Left))
    }
}

/// One side of the talk. Pauses come before a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub station: bool,
    pub text: String,
    pub pause_ms: u64,
}

type Three = [&'static str; 3];
/// The pilot asks, control checks, control has something, the pilot reads it back.
const LAND: [Three; 4] = [
    ["requesting control. We want to land.", "inbound. Requesting landing.", "on approach. Do you have a place for us?"],
    ["We are checking for a landing position. You will get access shortly, please hold on.", "I hear you. You will get access shortly, please hold on.", "Checking what is free. Please hold on, you will get access shortly."],
    ["Landing position found and granted. Follow the markers in, nice and slow.", "We have a place for you. Landing position granted. Watch your speed.", "Landing position granted. Gear down, and follow your markers."],
    ["Copy, landing position granted. Coming in.", "Understood. On our way in.", "Copy that. Following the markers."],
];
const LEAVE: [Three; 4] = [
    ["requesting control. We want to leave.", "ready to go. Requesting takeoff.", "all aboard. Requesting departure."],
    ["We are checking the traffic. You will get clearance shortly, please hold on.", "I hear you. You will get clearance shortly, please hold on.", "Checking the way out. Please hold on, you will get clearance shortly."],
    ["The way is free. You are cleared for takeoff. Wait for the doors.", "Takeoff granted. Watch the doors, and fly safe.", "You are cleared to leave. Clear skies."],
    ["Copy, cleared for takeoff.", "Understood. Lifting off.", "Copy that. Thanks for having us."],
];
const UNDOCK: [Three; 4] = [
    ["requesting control. We want to undock.", "ready to go. Requesting undocking.", "hatches closed. Requesting to undock."],
    LEAVE[1],
    ["You are cleared to undock. Back out slowly.", "Undocking granted. Mind the arm, and fly safe.", "The clamps are yours to release. Clear skies."],
    ["Copy, undocking.", "Understood. Letting go.", "Copy that. Thanks for having us."],
];
const WELCOME: Three = ["Touchdown confirmed. Welcome to {place}.", "You are down. Welcome to {place}.", "Good landing. {place} is yours, enjoy your stay."];
/// How long control checks. The game's own answer is on the screen by then.
const CHECK_MS: [u64; 3] = [4_500, 6_000, 5_200];

/// The talk around a request; `n` picks among the lines. It is roleplay: the game doesn't tell apps whether it has
/// a place, so its own message counts. `again`: the player asked a moment ago already.
/// `me`: who speaks for the place.
pub fn talk(me: &str, who: &str, ask: Ask, again: bool, n: usize) -> Vec<Line> {
    let them = if who.is_empty() { "Pilot" } else { who };
    let sign = if who.is_empty() { String::new() } else { format!("{who}, ") };
    let set = match ask {
        Ask::Land => &LAND,
        Ask::Takeoff => &LEAVE,
        Ask::Undock => &UNDOCK,
    };
    let check = if again { "We are checking again. Please hold on, you will get an answer shortly." } else { set[1][n % 3] };
    let line = |station, pause_ms, text| Line { station, text, pause_ms };
    vec![
        line(false, 0, format!("{me}, {sign}{}", set[0][n % 3])),
        line(true, 900, format!("{them}, {me}. {check}")),
        line(true, CHECK_MS[n % 3], format!("{them}, {me}. {}", set[2][n % 3])),
        line(false, 700, format!("{}{}", set[3][n % 3].trim_end_matches('.'), if who.is_empty() { ".".into() } else { format!(". {who} out.") })),
    ]
}

/// The same where the game names no station: only leaving needs no place.
pub fn nowhere(me: &str, who: &str, n: usize) -> Vec<Line> {
    let them = if who.is_empty() { "Pilot" } else { who };
    let mut l = talk(me, who, Ask::Land, false, n);
    l.truncate(1);
    l.push(Line { station: true, text: format!("{them}, {me}. I can't see which station you are near. Follow the answer on your screen."), pause_ms: 900 });
    l
}

/// The player told the station that they want to land or to leave: what a press of the key would ask for.
pub fn spoken(message: &str) -> Option<Ask> {
    let t = message.to_lowercase().replace('\'', "").replace('-', " ").replace("take off", "takeoff").replace("taking off", "takeoff").replace("lift off", "takeoff").replace("liftoff", "takeoff").replace("un dock", "undock");
    let w: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect();
    let any = |l: &[&str]| w.iter().any(|x| l.contains(x));
    if w.len() > 12 || any(&["dont", "not", "no", "never", "cant", "tell", "ask", "support", "help", "backup", "after", "before", "when", "if", "they", "he", "she", "hostiles", "enemy"]) {
        return None;
    }
    let ask = match () {
        _ if any(&["undock", "undocking"]) => Ask::Undock,
        _ if any(&["takeoff", "launch", "launching", "departure", "depart"]) => Ask::Takeoff,
        _ if any(&["leave", "leaving"]) && any(&["station", "hangar", "dock", "port", "pad", "permission"]) => Ask::Takeoff,
        _ if any(&["land", "landing", "docking"]) => Ask::Land,
        _ => return None,
    };
    // "We are landing" only says so.
    let asks = any(&["request", "requesting", "requests", "permission", "clearance", "clear", "cleared", "please", "can", "could", "may"])
        || w.len() <= 8 && any(&["want", "ready", "need", "like"])
        || w.len() <= 4 && ["launch", "takeoff", "undock", "land"].contains(&w[0]);
    asks.then_some(ask)
}

/// After they landed there.
pub fn welcome(place: &str, who: &str, n: usize) -> String {
    format!("{}, {}. {}", if who.is_empty() { "Pilot" } else { who }, called(place), WELCOME[n % 3].replace("{place}", place))
}

/// The game's answer to the request, if it isn't "done".
pub fn refused(status: &str, message: &str) -> Option<String> {
    Some(match status {
        "ok" => return None,
        "unknown_action" => "The game doesn't let apps send the landing request. Give the game the same key for it, and tick that on the Landing tab.".into(),
        "map_inactive" => "The game doesn't take a landing request right now. Take the pilot's seat first.".into(),
        "filtered" => "The game blocked it, for example because a menu is open.".into(),
        "rate_limited" => "One request at a time.".into(),
        _ if message.contains("PERMISSION") || message.contains("disabled") => "Switch on Game Telemetry Actions in the game's options first.".into(),
        _ if !message.is_empty() => message.to_owned(),
        _ => "The game didn't take the landing request.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn frame(h: &[(&str, &str)]) -> Value {
        json!({ "actor": { "state": { "location": { "hierarchy": h.iter().map(|(i, n)| json!({ "id": i, "display_name": n })).collect::<Vec<_>>() } } }, "vehicle": { "state": {} } })
    }

    #[test]
    fn knows_a_station_when_it_sees_one() {
        let sys = ("StantonSolarSystem", "Stanton");
        for (id, name, yes) in [("Stanton2_x", "Seraphim Station", true), ("a", "Area18", true), ("b", "Pyro Gateway", true), ("ab_reststop", "HUR-L1 Green Glade Station", true), ("c", "Everus Harbor", true), ("Outpost_1", "Shubin Station SAL-2", false), ("d", "Kudre Ore", false), ("Stanton2b", "Daymar", false), ("e", "", false)] {
            assert_eq!(at(&frame(&[sys, ("Stanton2", "Crusader"), (id, name)])).is_some(), yes, "{name}");
        }
        assert_eq!(at(&frame(&[sys, ("a", "Lorville"), ("b", "Hangar 3")])).unwrap(), "Lorville");
        assert_eq!(at(&json!({})), None);
        assert_eq!((called("Lorville"), called("Ruin Station")), ("Lorville Control".into(), "Ruin Station".into()));
    }

    #[test]
    fn arrives_once_and_leaves_once() {
        let (space, there) = (frame(&[("x", "Stanton")]), frame(&[("x", "Stanton"), ("y", "Seraphim Station")]));
        let mut w = Watch::default();
        assert_eq!(w.tick(&there, 0), None, "started there");
        assert_eq!(w.at.as_deref(), Some("Seraphim Station"));
        assert_eq!(w.tick(&space, 1_000), None);
        assert_eq!(w.tick(&there, 5_000), None, "names flicker");
        assert_eq!(w.tick(&space, 6_000), None);
        assert_eq!(w.tick(&space, 27_000), Some(Move::Left("Seraphim Station".into())));
        w.tick(&there, 30_000);
        assert_eq!(w.tick(&there, 34_000), Some(Move::Arrived("Seraphim Station".into())));
        // A jump leaves at once. After it the target counts, though the game names only the system.
        let jump = json!({ "vehicle": { "state": { "quantum_travel": { "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "destination": { "id": "z", "display_name": "Port Tressler" } } } } });
        assert_eq!(w.tick(&jump, 40_000), Some(Move::Left("Seraphim Station".into())));
        w.tick(&space, 50_000);
        assert_eq!(w.tick(&space, 54_000), Some(Move::Arrived("Port Tressler".into())));
        w.tick(&space, 700_000);
        assert_eq!(w.tick(&space, 730_000), Some(Move::Left("Port Tressler".into())), "not forever");
    }

    #[test]
    fn knows_who_wants_to_leave() {
        let f = |down: bool, speed: f64| json!({ "vehicle": { "state": { "flight": { "state": { "is_landed": down }, "instruments": { "speed": speed } } } } });
        let foot = json!({ "vehicle": { "state": null } });
        let min = 60_000;
        // VerseLink started in flight: coming in.
        let mut g = Ground::default();
        g.tick(&f(false, 0.0), 0);
        assert_eq!(g.ask(&f(false, 0.0), 0), Some((Ask::Land, None)));
        // Bounced: still landing. Then down, and up again a while later: out.
        g.tick(&f(true, 1.0), 1_000);
        g.tick(&f(false, 1.0), 2_500);
        assert_eq!(g.ask(&f(false, 1.0), 3_000).unwrap().0, Ask::Land);
        g.tick(&f(true, 0.0), 4_000);
        g.tick(&f(true, 0.0), 9_000);
        assert_eq!(g.ask(&f(true, 0.0), 9_000), Some((Ask::Takeoff, None)));
        g.tick(&f(false, 8.0), 10_000);
        assert_eq!(g.ask(&f(false, 8.0), 2 * min), Some((Ask::Takeoff, Some(2 * min - 9_000))));
        assert_eq!(g.ask(&f(false, 8.0), 4 * min).unwrap().0, Ask::Land, "too long ago");
        // Flew off, and turned back.
        g.tick(&f(false, 150.0), 11_000);
        assert_eq!(g.ask(&f(false, 8.0), 20_000).unwrap().0, Ask::Land);
        // Up from the seat for a moment, then really away: the ship they get into was docked.
        g.tick(&foot, 30_000);
        g.tick(&f(false, 0.0), 40_000);
        assert_eq!(g.ask(&f(false, 0.0), 40_000).unwrap().0, Ask::Land);
        g.tick(&foot, 50_000);
        assert_eq!(g.ask(&foot, 50_000), None);
        g.tick(&f(false, 0.0), 3 * min);
        assert_eq!(g.ask(&f(false, 0.0), 3 * min).unwrap().0, Ask::Undock);
        g.tick(&f(false, 9.0), 3 * min + 1_500);
        assert_eq!(g.ask(&f(false, 0.0), 3 * min + 2_000).unwrap().0, Ask::Land);
    }

    #[test]
    fn never_two_requests_for_one_press() {
        let l = |key: &str, bound| Landing { key: key.into(), bound, ..Default::default() }.sends();
        assert!(l("F10", false) && !l("F10", true) && !l("Alt+N", false));
    }

    #[test]
    fn hears_a_request_in_the_words() {
        for (said, want) in [
            ("request takeoff", Ask::Takeoff), ("Requesting take-off.", Ask::Takeoff), ("I want to launch from the station.", Ask::Takeoff), ("launch from station", Ask::Takeoff), ("ready to take off", Ask::Takeoff),
            ("permission to leave the hangar", Ask::Takeoff), ("request to undock", Ask::Undock), ("we'd like to undock", Ask::Undock), ("Request landing.", Ask::Land), ("Can I land at Area 18, please?", Ask::Land), ("requesting permission to land", Ask::Land),
        ] {
            assert_eq!(spoken(said), Some(want), "{said}");
        }
        for no in ["", "Landing at the outpost.", "I don't want to land", "tell Viper to land first", "I need support at the landing zone", "they are ready to launch", "hostiles at the launch pad, can you send somebody", "radio check", "missile launch on my left", "I need fuel at Yela"] {
            assert_eq!(spoken(no), None, "{no}");
        }
    }

    #[test]
    fn says_who_and_where() {
        for n in 0..3 {
            let t = talk("Area18 Control", "Viper", Ask::Land, false, n);
            assert_eq!(t.iter().map(|l| l.station).collect::<Vec<_>>(), [false, true, true, false]);
            assert!(t[0].text.starts_with("Area18 Control, Viper, ") && t[1].text.starts_with("Viper, Area18 Control. "), "{t:?}");
            assert!(t[1].text.contains("hold on") && t[2].text.contains("granted") && t[2].pause_ms > 4_000 && t[3].text.ends_with("Viper out."), "{t:?}");
            assert!(talk("Area18", "", Ask::Takeoff, false, n)[2].text.starts_with("Pilot, "));
            assert!(talk("Area18", "", Ask::Undock, false, n)[0].text.contains("undock"));
            assert!(welcome("Area18", "Viper", n).contains("Area18"));
        }
        assert!(talk("Area18", "Viper", Ask::Land, true, 1)[1].text.contains("again"));
    }
}
