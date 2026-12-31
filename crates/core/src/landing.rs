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

const ASK: [&str; 3] = ["requesting landing.", "inbound. Requesting a place to land.", "on approach. Request landing."];
const LEAVE: [&str; 3] = ["requesting takeoff.", "ready to leave. Requesting takeoff.", "all aboard. Request departure."];
/// The game doesn't tell whether there is a place, so these don't either.
const COPY: [&str; 3] = ["Copy your request. Follow the markers in, nice and slow.", "Request received. Watch your display for the way in.", "I have you. Check your display, and mind your speed."];
const GO: [&str; 3] = ["Copy your request. Watch the doors, and fly safe.", "Request received. Wait for the doors, then lift off.", "I have you. Clear skies, and come back in one piece."];

/// What the pilot says and what control answers; `n` picks among the lines.
pub fn lines(place: &str, who: &str, leaving: bool, n: usize) -> (String, String) {
    let (me, them) = (called(place), if who.is_empty() { "Pilot" } else { who });
    let (ask, copy) = if leaving { (LEAVE, GO) } else { (ASK, COPY) };
    let sign = if who.is_empty() { String::new() } else { format!("{who}, ") };
    (format!("{me}, {sign}{}", ask[n % ask.len()]), format!("{them}, {me}. {}", copy[n % copy.len()]))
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
    fn never_two_requests_for_one_press() {
        let l = |key: &str, bound| Landing { key: key.into(), bound, ..Default::default() }.sends();
        assert!(l("F10", false) && !l("F10", true) && !l("Alt+N", false));
    }

    #[test]
    fn says_who_and_where() {
        for n in 0..3 {
            let (a, b) = lines("Area18", "Viper", false, n);
            assert!(a.starts_with("Area18 Control, Viper, ") && b.starts_with("Viper, Area18 Control. "), "{a} {b}");
            assert!(lines("Area18", "", true, n).1.starts_with("Pilot, "));
        }
    }
}
