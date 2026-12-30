//! What the command screen shows: who said what to whom about each call for support, whether it got
//! there, and the positions that pilots chose to share. The PC that keeps the calls (hail.rs) keeps
//! this too, in memory only.
//!
//! A position is here only after its player agreed on their own PC and typed /showlocation. It is
//! gone after ten minutes, when they stop sharing, and when they leave. Nothing here can see the game.

use crate::{nav::Pos, radio::tidy};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

/// A typed position is shown for this long.
pub const FRESH: Duration = Duration::from_secs(600);
/// A pilot sees what Command told them for this long.
const NOTE: Duration = Duration::from_secs(300);
const STEPS: usize = 60;
/// Between two lines of Command, so that nobody can flood the channel.
const GAP: Duration = Duration::from_secs(2);
pub const SYSTEMS: [&str; 3] = ["Stanton", "Pyro", "Nyx"];

/// What became of a line in the voice channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Voice {
    /// It isn't meant for the channel, or no bot is there.
    None,
    Waiting,
    Said,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    Pilot,
    /// The station by itself.
    Station,
    /// A person at the command screen.
    Command,
}

struct Step {
    n: u64,
    at: Instant,
    at_ms: i64,
    call: u32,
    by: By,
    /// The pilot who said it.
    from: String,
    /// Ids and names; empty: everybody.
    to: Vec<(String, String)>,
    text: String,
    voice: Voice,
}

struct Place {
    pos: Pos,
    /// The game wrote it then.
    at: Instant,
    n: u64,
}

#[derive(Default)]
struct Share {
    system: String,
    /// The planet or moon they picked, "" for space.
    on: String,
    place: Option<Place>,
}

#[derive(Default)]
pub struct Room {
    shares: HashMap<String, Share>,
    /// The squadmate at the station, besides the host.
    pub control: Option<String>,
    steps: VecDeque<Step>,
    n: u64,
    places: u64,
    /// Up to which step each PC has fetched the list.
    seen: HashMap<String, u64>,
    sent: Option<Instant>,
}

fn sane(p: &Pos) -> bool {
    [p.x, p.y, p.z].iter().all(|v| v.is_finite() && v.abs() < 1e14)
}

impl Room {
    pub fn pilot(&mut self, call: u32, from: &str, text: &str, now_ms: i64) {
        self.step(call, By::Pilot, from, vec![], text, now_ms);
    }

    /// The station's line about a call. Its way through the channel is set by `voiced`.
    pub fn station(&mut self, call: u32, to: Vec<(String, String)>, text: &str, now_ms: i64) -> u64 {
        self.step(call, By::Station, "", to, text, now_ms)
    }

    /// A person at the command screen says this.
    pub fn command(&mut self, call: u32, to: Vec<(String, String)>, text: &str, now_ms: i64) -> Result<u64, String> {
        let text = tidy(text, 160);
        if text.is_empty() {
            return Err("Type what Command should say.".into());
        }
        if self.sent.is_some_and(|t| t.elapsed() < GAP) {
            return Err("One line at a time. Wait a moment.".into());
        }
        self.sent = Some(Instant::now());
        Ok(self.step(call, By::Command, "", to, &text, now_ms))
    }

    fn step(&mut self, call: u32, by: By, from: &str, to: Vec<(String, String)>, text: &str, at_ms: i64) -> u64 {
        self.n += 1;
        self.steps.push_back(Step { n: self.n, at: Instant::now(), at_ms, call, by, from: from.into(), to, text: tidy(text, 200), voice: Voice::None });
        while self.steps.len() > STEPS {
            self.steps.pop_front();
        }
        self.n
    }

    /// The newest step's number.
    pub fn last(&self) -> u64 {
        self.n
    }

    /// The station's lines after step `after` that go to the channel, or have been there.
    pub fn voiced(&mut self, after: u64, until: u64, v: Voice) {
        for s in self.steps.iter_mut().filter(|s| s.n > after && s.n <= until && s.by != By::Pilot) {
            s.voice = v;
        }
    }

    /// This PC has everything now. True: it hadn't before.
    pub fn got(&mut self, who: &str) -> bool {
        let new = self.steps.iter().rev().find(|s| s.by != By::Pilot).is_some_and(|s| s.n > self.seen.get(who).copied().unwrap_or(0));
        self.seen.insert(who.into(), self.n);
        new
    }

    /// The player agreed to share the positions they type.
    pub fn share(&mut self, who: &str, system: &str, on: &str) -> Result<(), String> {
        let system = SYSTEMS.iter().find(|s| s.eq_ignore_ascii_case(system.trim())).ok_or("Pick your star system first.")?;
        let s = self.shares.entry(who.into()).or_default();
        // Somewhere else: the old numbers mean nothing there.
        if s.system != *system {
            s.place = None;
        }
        (s.system, s.on) = ((*system).into(), tidy(on, 40));
        Ok(())
    }

    /// They stop: everything of theirs is gone at once.
    pub fn unshare(&mut self, who: &str) {
        self.shares.remove(who);
    }

    pub fn place(&mut self, who: &str, pos: Pos, age: Duration) -> Result<(), String> {
        if !sane(&pos) {
            return Err("That isn't a position.".into());
        }
        let s = self.shares.get_mut(who).ok_or("You haven't agreed to share positions.")?;
        let now = Instant::now();
        self.places += 1;
        s.place = Some(Place { pos, at: now.checked_sub(age.min(FRESH)).unwrap_or(now), n: self.places });
        Ok(())
    }

    /// Forgets old positions, and everybody who isn't here. True: something changed.
    pub fn tick(&mut self, here: &[String]) -> bool {
        let n = self.shares.len();
        // People who are only in the voice channel: `voices` looks after them.
        self.shares.retain(|w, _| w.starts_with("d:") || here.contains(w));
        self.seen.retain(|w, _| here.contains(w));
        let mut changed = n != self.shares.len();
        if self.control.as_ref().is_some_and(|c| !here.contains(c)) {
            self.control = None;
            changed = true;
        }
        for s in self.shares.values_mut().filter(|s| s.place.as_ref().is_some_and(|p| p.at.elapsed() >= FRESH)) {
            s.place = None;
            changed = true;
        }
        changed
    }

    /// Those who are only in the voice channel and may be known here. Whoever left it shares nothing any more. True: something changed.
    pub fn voices(&mut self, here: &[String]) -> bool {
        let n = self.shares.len();
        self.shares.retain(|w, _| !w.starts_with("d:") || here.contains(w));
        n != self.shares.len()
    }

    pub fn empty(&self) -> bool {
        self.shares.is_empty() && self.steps.is_empty() && self.control.is_none()
    }

    /// What this player shares, for everybody in the session. Null: nothing.
    pub fn shared(&self, who: &str) -> Value {
        let Some(s) = self.shares.get(who) else { return Value::Null };
        let mut v = json!({ "system": s.system, "on": s.on });
        if let Some(p) = s.place.as_ref().filter(|p| p.at.elapsed() < FRESH) {
            v["pos"] = json!(p.pos);
            v["age"] = json!(p.at.elapsed().as_millis() as u64);
            v["n"] = json!(p.n);
        }
        v
    }

    /// Who said what to whom, for Command. `app`: everybody with VerseLink, their id and name.
    pub fn log(&self, app: &[(String, String)]) -> Value {
        json!(self.steps.iter().map(|s| {
            let mut v = json!({ "n": s.n, "call": s.call, "atMs": s.at_ms, "by": s.by, "from": s.from, "to": s.to.iter().map(|t| &t.1).collect::<Vec<_>>(), "text": s.text, "voice": s.voice });
            if s.by != By::Pilot {
                let (got, not): (Vec<_>, Vec<_>) = app.iter().filter(|a| s.to.is_empty() || s.to.iter().any(|t| t.0 == a.0)).partition(|a| self.seen.get(&a.0).is_some_and(|n| *n >= s.n));
                v["got"] = json!(got.iter().map(|a| &a.1).collect::<Vec<_>>());
                v["not"] = json!(not.iter().map(|a| &a.1).collect::<Vec<_>>());
            }
            v
        }).collect::<Vec<_>>())
    }

    /// What Command told this pilot lately.
    pub fn notes(&self, who: &str) -> Value {
        json!(self.steps.iter().filter(|s| s.by == By::Command && s.at.elapsed() < NOTE && (s.to.is_empty() || s.to.iter().any(|t| t.0 == who))).map(|s| json!({ "n": s.n, "text": s.text, "all": s.to.is_empty(), "atMs": s.at_ms })).collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Pos = Pos { x: -18_930_439_540.0, y: -2_610_058_765.0, z: 3_210.0 };

    #[test]
    fn a_position_needs_a_yes_and_goes_when_they_stop() {
        let mut r = Room::default();
        assert!(r.place("a", AT, Duration::ZERO).is_err());
        assert!(r.share("a", "Earth", "").is_err() && r.shared("a").is_null());
        r.share("a", "stanton", "Daymar").unwrap();
        assert!(r.shared("a")["pos"].is_null() && r.shared("a")["system"] == "Stanton");
        r.place("a", AT, Duration::from_secs(5)).unwrap();
        assert!(r.shared("a")["pos"]["x"] == AT.x && r.shared("a")["age"].as_u64().unwrap() >= 5_000);
        assert!(r.place("a", Pos { x: f64::NAN, ..AT }, Duration::ZERO).is_err());
        // Another star system: the numbers don't come along. The same one: they stay.
        r.share("a", "Stanton", "").unwrap();
        assert!(r.shared("a")["pos"].is_object());
        r.share("a", "Pyro", "").unwrap();
        assert!(r.shared("a")["pos"].is_null());
        r.place("a", AT, Duration::ZERO).unwrap();
        r.unshare("a");
        assert!(r.shared("a").is_null() && r.place("a", AT, Duration::ZERO).is_err());
    }

    #[test]
    fn positions_get_old_and_people_leave() {
        let mut r = Room::default();
        for w in ["a", "b"] {
            r.share(w, "Stanton", "").unwrap();
        }
        r.place("a", AT, FRESH).unwrap();
        assert!(r.shared("a")["pos"].is_null());
        assert!(r.tick(&["a".into(), "b".into()]) && !r.tick(&["a".into(), "b".into()]));
        r.control = Some("b".into());
        assert!(r.tick(&["a".into()]) && r.control.is_none() && r.shared("b").is_null() && !r.shared("a").is_null());
    }

    #[test]
    fn a_position_from_discord_goes_with_its_owner() {
        let mut r = Room::default();
        r.share("d:7", "Stanton", "").unwrap();
        r.place("d:7", AT, Duration::ZERO).unwrap();
        assert!(!r.tick(&["a".into()]) && !r.voices(&["d:7".into()]) && r.shared("d:7")["pos"].is_object());
        assert!(r.voices(&[]) && r.shared("d:7").is_null());
    }

    #[test]
    fn command_knows_who_got_it() {
        let mut r = Room::default();
        let app: Vec<(String, String)> = [("a", "Viper"), ("b", "Raven")].map(|(i, n)| (i.into(), n.into())).into();
        r.pilot(1, "Viper", "Needs support.", 1);
        r.station(1, vec![], "Viper needs support.", 2);
        assert!(r.got("a") && !r.got("a"));
        let v = r.log(&app);
        assert!(v[1]["got"] == json!(["Viper"]) && v[1]["not"] == json!(["Raven"]) && v[0]["got"].is_null(), "{v}");
        let n = r.command(1, vec![("b".into(), "Raven".into())], "  You are nearest.  Can you go? ", 3).unwrap();
        assert!(r.command(1, vec![], "Again", 3).is_err());
        r.voiced(n - 1, n, Voice::Said);
        let v = r.log(&app);
        assert!(v[2]["not"] == json!(["Raven"]) && v[2]["voice"] == "said" && v[1]["voice"] == "none", "{v}");
        // Only the one it is for gets the note.
        assert!(r.notes("a") == json!([]) && r.notes("b")[0]["text"] == "You are nearest. Can you go?");
    }
}
