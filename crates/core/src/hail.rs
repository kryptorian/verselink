//! Support hails: somebody asks for support, the station passes it on, the others say whether they
//! come, and the station tells the one who asked. This is the list of open hails, kept by the PC that
//! hosts the squad session or runs the bot, and the understanding of what people say about them.
//!
//! In a hail are only things people did for it: what they typed, picked or said, and the position
//! that they had the game write with /showlocation, for those who said they come and nobody else.
//! Nothing here can see the game. All of it is in memory only.

use crate::{command::Room, nav::Pos, radio::tidy};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// The PC that keeps the list.
pub const SELF: &str = "self";
const OPEN: usize = 8;
/// Nobody has answered: the station asks once more, and then says so.
const AGAIN: Duration = Duration::from_secs(60);
const NOBODY: Duration = Duration::from_secs(180);
/// Somebody comes, or asked to wait: open until the one who asked ends it, or nothing happens for this long.
const OLD: Duration = Duration::from_secs(30 * 60);
/// A finished hail stays visible for a moment.
const DONE: Duration = Duration::from_secs(20);
/// Between two hails of one player, so that nobody can flood the channel.
const GAP: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reply {
    /// On the way. Only they get the position.
    Coming,
    /// "Hold on": maybe later.
    Hold,
    No,
}

/// What the station has to say.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// `test`: the player tries it alone.
    Asked { by: String, words: String, test: bool },
    Still { by: String, test: bool },
    Coming { to: String, who: String },
    Hold { to: String, who: String },
    /// Somebody who was coming isn't any more.
    Off { to: String, who: String },
    Nobody { to: String },
    /// The star system of a call became known.
    Where { by: String, system: String },
    /// `helped`: somebody was coming, or waiting to.
    Over { by: String, helped: bool, test: bool },
}

impl News {
    /// In the station's words. `ears`: it hears the channel, so people can answer by voice.
    pub fn line(&self, station: &crate::radio::Station, ears: bool) -> String {
        let (me, all) = (&station.name, station.to_all());
        match self {
            Self::Over { by, test: true, .. } => format!("{by}, {me}. The test is over."),
            Self::Still { by, test: true } => format!("{by}, {me}. Your test call is still open. Answer it with your key, or on the page."),
            Self::Asked { by, words, test } => {
                let all = if *test { format!("This is a test, for nobody else. {me}.") } else { all };
                let words = if words.is_empty() { String::new() } else if words.ends_with(['.', '!', '?']) { format!(" {words}") } else { format!(" {words}.") };
                let how = if ears { format!(" Say \u{201c}{me}, on my way\u{201d}, or \u{201c}{me}, hold on\u{201d}.") } else { String::new() };
                format!("{all} {by} requests support.{words} Who can respond?{how}")
            }
            Self::Still { by, .. } => format!("{all} {by} still needs support. Who can respond?"),
            Self::Coming { to, who } => format!("{to}, {me}. Your call was answered. {who} is on the way."),
            Self::Hold { to, who } => format!("{to}, {me}. {who} heard you and asks you to hold on."),
            Self::Off { to, who } => format!("{to}, {me}. {who} can't come after all."),
            Self::Nobody { to } => format!("{to}, {me}. I'm sorry, nobody can come right now."),
            Self::Where { by, system } => format!("{all} {by} is in {system}."),
            Self::Over { by, helped, .. } => format!("{all} {by} no longer needs support.{}", if *helped { " Thank you." } else { "" }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Done {
    /// The one who asked ended it.
    Over,
    Nobody,
    /// They left the session, or nothing happened for a long time.
    Gone,
}

struct Spot {
    pos: Pos,
    /// The game wrote it then.
    at: Instant,
    /// Goes up with each new one.
    n: u32,
}

struct Hail {
    id: u32,
    from: String,
    name: String,
    words: String,
    /// The planet or moon they typed or said, if any.
    on: String,
    /// The star system: named in their words, by that planet, or picked afterwards. "" for not known.
    system: String,
    at: Instant,
    at_ms: i64,
    touched: Instant,
    again: bool,
    /// The station asked everybody then.
    asked: Instant,
    /// Who, their name, and what they said.
    answers: Vec<(String, String, Reply)>,
    spot: Option<Spot>,
    done: Option<(Done, Instant)>,
    /// Only the one who asked sees it, and answers it too.
    test: bool,
}

impl Hail {
    /// This player may answer it.
    fn asks(&self, who: &str) -> bool {
        self.done.is_none() && (self.from == who) == self.test
    }

    fn helped(&self) -> bool {
        self.answers.iter().any(|a| a.2 != Reply::No)
    }
}

/// What somebody asks with.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ask {
    /// Their callsign.
    pub name: String,
    /// What they need, if they typed or picked words.
    pub words: String,
    pub on: String,
    /// The star system they named or picked, if any.
    pub system: String,
    /// They said it aloud already, so the station doesn't repeat the words.
    pub said: bool,
    /// The player tries it alone: it is offered to them and to nobody else.
    pub test: bool,
}

/// The star system that somebody names in their words, "" for none.
pub fn system_in(words: &str) -> &'static str {
    let said = plain(words);
    crate::command::SYSTEMS.into_iter().find(|s| said.split_whitespace().any(|w| w.eq_ignore_ascii_case(s))).unwrap_or("")
}

#[derive(Default)]
pub struct Board {
    hails: Vec<Hail>,
    next: u32,
    /// What the command screen shows. Tests aren't in it.
    pub room: Room,
}

impl Board {
    pub fn ask(&mut self, from: &str, a: Ask, now_ms: i64) -> Result<News, String> {
        let now = Instant::now();
        if self.hails.iter().any(|h| h.from == from && h.done.is_none()) {
            return Err("Your call for support is still open.".into());
        }
        if self.hails.iter().any(|h| h.from == from && h.at.elapsed() < GAP) {
            return Err("Wait a moment before you call for support again.".into());
        }
        if self.hails.iter().filter(|h| h.done.is_none()).count() >= OPEN {
            return Err("Too many calls for support are open already.".into());
        }
        let name = Some(tidy(&a.name, 24)).filter(|n| !n.is_empty()).unwrap_or_else(|| "A pilot".into());
        let words = tidy(&a.words, 160);
        let system = [system_in(&a.system), system_in(&words), crate::nav::system_of_body(&a.on)].into_iter().find(|s| !s.is_empty()).unwrap_or("");
        self.next += 1;
        if !a.test {
            self.room.pilot(self.next, &name, if words.is_empty() { "Needs support." } else { &words }, now_ms);
            self.room.station(self.next, vec![], &format!("{name} needs support. Who can go?"), now_ms);
        }
        self.hails.push(Hail { id: self.next, from: from.into(), name: name.clone(), words: words.clone(), on: tidy(&a.on, 40), system: system.into(), at: now, at_ms: now_ms, touched: now, again: false, asked: now, answers: Vec::new(), spot: None, done: None, test: a.test });
        Ok(News::Asked { by: name, words: if a.said { String::new() } else { words }, test: a.test })
    }

    /// The hail that somebody means who only says "on my way": the one with that number or name in it, else
    /// the newest they haven't answered, else the newest.
    fn meant(&self, who: &str, id: u32, said: &str) -> Option<usize> {
        let open = |h: &&(usize, &Hail)| h.1.asks(who);
        let all: Vec<(usize, &Hail)> = self.hails.iter().enumerate().collect();
        if id != 0 {
            return all.iter().filter(open).find(|h| h.1.id == id).map(|h| h.0);
        }
        let said = plain(said);
        let named = all.iter().rev().filter(open).find(|h| said.contains(&plain(&h.1.name)));
        named.or_else(|| all.iter().rev().filter(open).find(|h| !h.1.answers.iter().any(|a| a.0 == who))).or_else(|| all.iter().rev().find(open)).map(|h| h.0)
    }

    pub fn anything_for(&self, who: &str) -> bool {
        self.meant(who, 0, "").is_some()
    }

    /// None: nothing new to say.
    pub fn answer(&mut self, who: &str, name: &str, id: u32, said: &str, r: Reply, now_ms: i64) -> Result<Option<News>, String> {
        let i = self.meant(who, id, said).ok_or("Nobody is asking for support right now.")?;
        let h = &mut self.hails[i];
        let was = h.answers.iter().position(|a| a.0 == who).map(|i| h.answers.remove(i).2);
        let name = Some(tidy(name, 24)).filter(|n| !n.is_empty()).unwrap_or_else(|| "A pilot".into());
        h.answers.push((who.into(), name.clone(), r));
        h.touched = Instant::now();
        let to = h.name.clone();
        if was != Some(r) && !h.test {
            let (own, tell) = match r {
                Reply::Coming => ("On the way.", Some(format!("{name} is on the way."))),
                Reply::Hold => ("Hold on.", Some(format!("{name} asks you to hold on."))),
                Reply::No => ("Can't come.", was.map(|_| format!("{name} can't come after all."))),
            };
            self.room.pilot(h.id, &name, own, now_ms);
            if let Some(t) = tell {
                self.room.station(h.id, vec![(h.from.clone(), to.clone())], &t, now_ms);
            }
        }
        Ok(match r {
            _ if was == Some(r) => None,
            Reply::Coming => Some(News::Coming { to, who: name }),
            Reply::Hold => Some(News::Hold { to, who: name }),
            Reply::No => was.map(|_| News::Off { to, who: name }),
        })
    }

    /// The position that the one who asked had the game write, this long ago.
    pub fn spot(&mut self, from: &str, pos: Pos, age: Duration) -> Result<(), String> {
        if ![pos.x, pos.y, pos.z].iter().all(|v| v.is_finite() && v.abs() < 1e14) {
            return Err("That isn't a position.".into());
        }
        let h = self.hails.iter_mut().find(|h| h.from == from && h.done.is_none()).ok_or("You have no open call for support.")?;
        let now = Instant::now();
        let at = now.checked_sub(age.min(Duration::from_secs(600))).unwrap_or(now);
        h.spot = Some(Spot { pos, at, n: h.spot.as_ref().map_or(1, |s| s.n + 1) });
        h.touched = now;
        Ok(())
    }

    /// They take their position back. The call stays.
    pub fn unspot(&mut self, from: &str) {
        for h in self.hails.iter_mut().filter(|h| h.from == from) {
            h.spot = None;
        }
    }

    /// The one who asked doesn't need it any more.
    pub fn over(&mut self, from: &str, now_ms: i64) -> Result<News, String> {
        let i = self.hails.iter().position(|h| h.from == from && h.done.is_none()).ok_or("You have no open call for support.")?;
        if !self.hails[i].test {
            self.room.pilot(self.hails[i].id, &self.hails[i].name, "No longer needs support.", now_ms);
        }
        Ok(self.end(i, now_ms))
    }

    /// Command ends it for them.
    pub fn close(&mut self, id: u32, now_ms: i64) -> Result<News, String> {
        let i = self.hails.iter().position(|h| h.id == id && h.done.is_none() && !h.test).ok_or("That call is over already.")?;
        Ok(self.end(i, now_ms))
    }

    fn end(&mut self, i: usize, now_ms: i64) -> News {
        let h = &mut self.hails[i];
        h.done = Some((Done::Over, Instant::now()));
        h.spot = None;
        if !h.test {
            self.room.station(h.id, vec![], &format!("{} no longer needs support.", h.name), now_ms);
        }
        News::Over { by: h.name.clone(), helped: h.helped(), test: h.test }
    }

    /// The one who asked, or Command (`any`), says which star system the call is in.
    pub fn whereabouts(&mut self, id: u32, who: &str, any: bool, system: &str, now_ms: i64) -> Result<Option<News>, String> {
        let h = self.hails.iter_mut().find(|h| h.id == id && h.done.is_none() && !h.test).ok_or("That call is over already.")?;
        if !any && h.from != who {
            return Err("Only the one who asked, the host and the station controller can say that.".into());
        }
        let system = Some(system_in(system)).filter(|s| !s.is_empty()).ok_or("Pick the star system first.")?;
        if h.system == system {
            return Ok(None);
        }
        (h.system, h.touched) = (system.into(), Instant::now());
        let name = h.name.clone();
        self.room.station(id, vec![], &format!("{name} is in {system}."), now_ms);
        Ok(Some(News::Where { by: name, system: system.into() }))
    }

    /// Command asks everybody once more.
    pub fn again(&mut self, id: u32, now_ms: i64) -> Result<News, String> {
        let h = self.hails.iter_mut().find(|h| h.id == id && h.done.is_none() && !h.test).ok_or("That call is over already.")?;
        if h.asked.elapsed() < GAP {
            return Err("The station has just asked. Wait a moment.".into());
        }
        (h.asked, h.touched) = (Instant::now(), Instant::now());
        self.room.station(h.id, vec![], &format!("{} still needs support. Who can go?", h.name), now_ms);
        Ok(News::Still { by: h.name.clone(), test: false })
    }

    /// The open calls and those just over, for the command screen: who asked, and who answered what, by their ids.
    pub fn calls(&self) -> Vec<Value> {
        self.hails.iter().filter(|h| !h.test).map(|h| json!({
            "id": h.id, "who": h.from, "name": h.name, "words": h.words, "on": h.on, "system": h.system, "atMs": h.at_ms,
            "answers": h.answers.iter().map(|a| json!({ "who": a.0, "name": a.1, "what": a.2 })).collect::<Vec<_>>(),
            "spot": h.spot.is_some(), "done": h.done.map(|d| match d.0 { Done::Over => "over", Done::Nobody => "nobody", Done::Gone => "gone" }),
        })).collect()
    }

    pub fn open(&self, id: u32) -> bool {
        self.hails.iter().any(|h| h.id == id && h.done.is_none() && !h.test)
    }

    /// A call that came by voice was this player's own: from now on it is theirs, and not offered to them.
    pub fn claim(&mut self, id: u32, who: &str, name: &str) -> Result<(), String> {
        if self.hails.iter().any(|h| h.from == who && h.done.is_none()) {
            return Err("You already have an open call for support.".into());
        }
        let h = self.hails.iter_mut().find(|h| h.id == id && h.done.is_none() && h.from.starts_with("d:")).ok_or("That call is gone.")?;
        h.from = who.into();
        h.answers.retain(|a| a.0 != who);
        if !name.is_empty() {
            h.name = tidy(name, 24);
        }
        Ok(())
    }

    pub fn testing(&self) -> bool {
        self.hails.iter().any(|h| h.test && h.done.is_none())
    }

    /// Call every second or so. `here`: everybody who can answer or ask, and whether others may be listening too.
    pub fn tick(&mut self, here: &[String], others: bool, now_ms: i64) -> (Vec<News>, bool) {
        let n = self.hails.len();
        let (mut news, mut changed) = (Vec::new(), self.room.tick(here));
        self.hails.retain(|h| h.done.is_none_or(|d| d.1.elapsed() < DONE));
        for h in self.hails.iter_mut().filter(|h| h.done.is_none()) {
            let (old, gone) = (h.touched.elapsed() >= OLD, !h.from.starts_with("d:") && !here.contains(&h.from));
            // Whoever left can't come any more.
            let was = h.answers.len();
            h.answers.retain(|a| a.0.starts_with("d:") || here.contains(&a.0));
            changed |= h.answers.len() != was;
            let could: Vec<&String> = here.iter().filter(|w| (**w == h.from) == h.test).collect();
            let all_no = (!others || h.test) && !could.is_empty() && could.iter().all(|w| h.answers.iter().any(|a| a.0 == **w && a.2 == Reply::No));
            if gone || old {
                h.done = Some((Done::Gone, Instant::now()));
            } else if all_no || (!h.helped() && h.at.elapsed() >= NOBODY) {
                h.done = Some((Done::Nobody, Instant::now()));
                news.push(News::Nobody { to: h.name.clone() });
                if !h.test {
                    self.room.station(h.id, vec![(h.from.clone(), h.name.clone())], "Nobody can come right now.", now_ms);
                }
            } else if !h.again && !h.helped() && h.at.elapsed() >= AGAIN {
                h.again = true;
                h.asked = Instant::now();
                if !h.test {
                    self.room.station(h.id, vec![], &format!("{} still needs support. Who can go?", h.name), now_ms);
                }
                news.push(News::Still { by: h.name.clone(), test: h.test });
            }
            if h.done.is_some() {
                h.spot = None;
                changed = true;
            }
        }
        (news, changed || self.hails.len() != n)
    }

    pub fn empty(&self) -> bool {
        self.hails.is_empty() && self.room.empty()
    }

    /// The hails as this player may see them: the position only if they said that they come.
    pub fn view(&self, who: &str) -> Value {
        let rows: Vec<Value> = self.hails.iter().filter(|h| !h.test || h.from == who).map(|h| {
            let my = h.answers.iter().find(|a| a.0 == who).map(|a| a.2);
            let mut v = json!({
                "id": h.id, "name": h.name, "words": h.words, "on": h.on, "system": h.system, "atMs": h.at_ms, "mine": h.from == who, "test": h.test, "voice": h.from.starts_with("d:"), "my": my, "spot": h.spot.is_some(),
                "answers": h.answers.iter().map(|a| json!({ "name": a.1, "what": a.2, "me": a.0 == who })).collect::<Vec<_>>(),
                "done": h.done.map(|d| match d.0 { Done::Over => "over", Done::Nobody => "nobody", Done::Gone => "gone" }),
            });
            if let (Some(s), Some(Reply::Coming), None) = (&h.spot, my, h.done) {
                v["where"] = json!({ "pos": s.pos, "age": s.at.elapsed().as_millis() as u64, "n": s.n });
            }
            v
        }).collect();
        json!(rows)
    }
}

// ---------------------------------------------------------------- what people say

/// Lower case, only letters and figures, a space around each word.
fn plain(t: &str) -> String {
    let w: Vec<String> = t.split(|c: char| c.is_whitespace() || c == '-').map(|w| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>()).filter(|w| !w.is_empty()).collect();
    format!(" {} ", w.join(" "))
}

fn any(t: &str, l: &[&str]) -> bool {
    l.iter().any(|p| t.contains(&format!(" {p} ")))
}

const HELP: &[&str] = &["support", "help", "backup", "back up", "assistance", "medic", "rescue", "reinforcements", "a hand"];

/// "I need support": the player asks for themselves, now. Not "do you need help", or somebody else's call.
pub fn wants_support(said: &str) -> bool {
    let t = plain(said);
    if any(&t, &["mayday", "sos"]) {
        return true;
    }
    if done(said) || any(&t, &["dont need", "do not need", "no need", "you need", "they need", "if i need", "tell"]) {
        return false;
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    let asks = |i: usize| match words[i] {
        "need" | "requesting" | "request" => true,
        "send" => i < 2 || words[i - 1] == "please",
        _ => false,
    };
    (0..words.len()).filter(|i| asks(*i)).any(|i| {
        let after = format!(" {} ", words[i + 1..words.len().min(i + 6)].join(" "));
        any(&after, HELP)
    }) || any(&t, &["help me", "support me", "come help", "come and help", "can someone help", "can anybody help", "can anyone help", "can somebody help"])
}

/// The one who asked doesn't need it any more.
pub fn done(said: &str) -> bool {
    let t = plain(said);
    (any(&t, &["no longer need", "dont need", "do not need", "no longer needed", "not needed"]) && any(&t, &["support", "help", "backup", "assistance", "medic", "rescue", "it", "you", "anymore", "any more"]))
        || any(&t, &["cancel my call", "cancel my request", "cancel support", "cancel the support", "cancel the call", "call it off", "support cancelled"])
}

/// What somebody says to a call for support, if it is an answer at all.
pub fn answer_in(said: &str) -> Option<Reply> {
    let t = plain(said);
    if any(&t, &["cant come", "cannot come", "cant help", "cannot help", "cant make it", "cannot make it", "not on my way", "not coming", "not available", "unable", "negative", "decline", "im busy", "i am busy", "cant respond", "cannot respond"]) {
        return Some(Reply::No);
    }
    // The recognisers write "on route" in several ways.
    if any(&t, &["on my way", "on our way", "on route", "on root", "en route", "enroute", "im coming", "i am coming", "were coming", "we are coming", "coming to you", "coming to help", "i can come", "i can help", "ill come", "i will come", "ill help", "i will help", "i can respond", "responding", "heading to you", "heading there", "heading over", "ill be there", "i will be there", "i accept"]) {
        return Some(Reply::Coming);
    }
    any(&t, &["hold on", "hang on", "hold tight", "stand by", "standby", "give me a minute", "give me a moment", "give me a second", "one moment", "wait for me", "in a minute", "in a few minutes"]).then_some(Reply::Hold)
}

/// More than the bare answer: worth passing on.
pub fn says_more(said: &str) -> bool {
    plain(said).split_whitespace().count() > 6
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Pos = Pos { x: -18_930_439_540.0, y: -2_610_058_765.0, z: 3_210.0 };

    fn ask(name: &str, words: &str) -> Ask {
        Ask { name: name.into(), words: words.into(), ..Default::default() }
    }

    fn here(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_position_goes_only_to_those_who_come() {
        let mut b = Board::default();
        assert!(b.spot("a", AT, Duration::ZERO).is_err());
        let n = b.ask("a", ask("Viper", "Two fighters on me"), 1).unwrap();
        assert_eq!(n.line(&Default::default(), false), "All wings, this is Command: Viper requests support. Two fighters on me. Who can respond?");
        assert!(b.ask("a", ask("Viper", ""), 2).is_err());
        b.spot("a", AT, Duration::from_secs(3)).unwrap();
        assert!(b.spot("b", AT, Duration::ZERO).is_err() && b.spot("a", Pos { x: f64::NAN, ..AT }, Duration::ZERO).is_err());
        let sees = |b: &Board, who: &str| b.view(who)[0]["where"]["pos"]["x"].as_f64() == Some(AT.x);
        assert!(b.view("b")[0]["spot"] == true && !sees(&b, "a") && !sees(&b, "b") && !sees(&b, "c") && !sees(&b, SELF));
        assert_eq!(b.answer("b", "Raven", 0, "", Reply::Coming, 0).unwrap(), Some(News::Coming { to: "Viper".into(), who: "Raven".into() }));
        assert_eq!(b.answer("b", "Raven", 0, "", Reply::Coming, 0).unwrap(), None);
        b.answer("c", "Odin", 0, "", Reply::Hold, 0).unwrap();
        assert!(sees(&b, "b") && !sees(&b, "c"));
        assert!(b.view("b")[0]["where"]["age"].as_u64().unwrap() >= 3000);
        // They change their mind: gone again.
        assert_eq!(b.answer("b", "Raven", 0, "", Reply::No, 0).unwrap(), Some(News::Off { to: "Viper".into(), who: "Raven".into() }));
        assert!(!sees(&b, "b"));
        b.answer("b", "Raven", 0, "", Reply::Coming, 0).unwrap();
        // Nobody answers their own call.
        assert!(b.answer("a", "Viper", 0, "", Reply::Coming, 0).is_err());
        assert_eq!(b.over("a", 0).unwrap(), News::Over { by: "Viper".into(), helped: true, test: false });
        assert!(!sees(&b, "b") && b.view("b")[0]["done"] == "over" && b.answer("b", "Raven", 1, "", Reply::Coming, 0).is_err());
    }

    #[test]
    fn the_one_who_asked_hears_when_nobody_comes() {
        let mut b = Board::default();
        let all = here(&[SELF, "a", "b"]);
        b.ask("a", ask("Viper", ""), 1).unwrap();
        b.answer("b", "Raven", 0, "", Reply::No, 0).unwrap();
        assert!(b.tick(&all, false, 0).0.is_empty());
        b.answer(SELF, "Boss", 0, "", Reply::No, 0).unwrap();
        // Somebody in the voice channel may still come.
        assert!(b.tick(&all, true, 0).0.is_empty());
        assert_eq!(b.tick(&all, false, 0).0, [News::Nobody { to: "Viper".into() }]);
        assert!(b.tick(&all, false, 0).0.is_empty());
        // No answer at all: asked once more, then told.
        let mut b = Board::default();
        b.ask("a", ask("Viper", ""), 1).unwrap();
        let back = |b: &mut Board, s: u64| b.hails[0].at = Instant::now().checked_sub(Duration::from_secs(s)).unwrap();
        back(&mut b, 61);
        assert_eq!(b.tick(&all, true, 0).0, [News::Still { by: "Viper".into(), test: false }]);
        assert!(b.tick(&all, true, 0).0.is_empty());
        back(&mut b, 181);
        assert_eq!(b.tick(&all, true, 0).0, [News::Nobody { to: "Viper".into() }]);
        // Somebody comes: it stays open. They leave the session: it is as if they had never said it.
        let mut b = Board::default();
        b.ask("a", ask("Viper", ""), 1).unwrap();
        b.answer("b", "Raven", 0, "", Reply::Coming, 0).unwrap();
        back(&mut b, 500);
        assert!(b.tick(&all, false, 0).0.is_empty());
        assert_eq!(b.tick(&here(&[SELF, "a"]), false, 0).0.len(), 1);
        // The one who asked left.
        let mut b = Board::default();
        b.ask("a", ask("Viper", ""), 1).unwrap();
        b.spot("a", AT, Duration::ZERO).unwrap();
        assert!(b.tick(&here(&[SELF, "b"]), false, 0).1);
        assert_eq!((b.view("b")[0]["done"].as_str(), b.view("b")[0]["spot"].as_bool()), (Some("gone"), Some(false)));
    }

    #[test]
    fn a_test_is_offered_only_to_the_one_who_asked() {
        let mut b = Board::default();
        b.ask("a", Ask { test: true, ..ask("Eagle One", "") }, 1).unwrap();
        assert!(b.anything_for("a") && !b.anything_for("b") && b.view("b") == json!([]) && b.view("a")[0]["test"] == true);
        assert!(b.answer("b", "Raven", 0, "", Reply::Coming, 0).is_err());
        b.spot("a", AT, Duration::ZERO).unwrap();
        assert_eq!(b.answer("a", "Eagle One", 0, "", Reply::Coming, 0).unwrap(), Some(News::Coming { to: "Eagle One".into(), who: "Eagle One".into() }));
        assert!(b.view("a")[0]["where"].is_object());
        b.answer("a", "Eagle One", 0, "", Reply::No, 0).unwrap();
        assert_eq!(b.tick(&here(&["a", "b"]), true, 0).0.len(), 1);
        // A real call that the player made by voice, before the app knew who that was.
        let mut b = Board::default();
        b.ask("d:7", ask("Rookie", ""), 1).unwrap();
        assert!(b.anything_for(SELF));
        b.claim(1, SELF, "Eagle One").unwrap();
        assert!(!b.anything_for(SELF) && b.view(SELF)[0]["mine"] == true && b.view(SELF)[0]["name"] == "Eagle One");
        assert!(b.claim(1, "b", "").is_err());
    }

    #[test]
    fn an_answer_finds_its_call() {
        let mut b = Board::default();
        b.ask("a", ask("Viper", ""), 1).unwrap();
        b.ask("d:7", ask("Falcon Two", ""), 2).unwrap();
        let coming = |b: &mut Board, id, said: &str| match b.answer("b", "Raven", id, said, Reply::Coming, 0) { Ok(Some(News::Coming { to, .. })) => to, x => format!("{x:?}") };
        assert_eq!(coming(&mut b, 0, "on my way"), "Falcon Two");
        assert_eq!(coming(&mut b, 0, "on my way"), "Viper");
        b.answer("b", "Raven", 1, "", Reply::No, 0).unwrap();
        b.answer("b", "Raven", 2, "", Reply::No, 0).unwrap();
        assert_eq!(coming(&mut b, 0, "I'm on my way, viper"), "Viper");
        assert_eq!(coming(&mut b, 2, ""), "Falcon Two");
        assert!(b.anything_for("a") && !Board::default().anything_for("a"));
    }

    #[test]
    fn understands_what_people_say() {
        for t in ["I need support.", "Requesting backup at the jump point!", "we need some help over here", "Mayday, mayday!", "I'm at Daymar and I need a medic.", "send support please", "Can someone help me?", "request immediate support"] {
            assert!(wants_support(t), "{t}");
        }
        for t in ["Do you need help?", "I don't need support any more.", "tell Viper to help Jen", "Viper needs support", "the medic is here", "tell everyone we need backup plans", "good support yesterday", "hold position until I get there"] {
            assert!(!wants_support(t), "{t}");
        }
        for (t, r) in [
            ("On my way.", Reply::Coming), ("I'm on route", Reply::Coming), ("En-route, five minutes.", Reply::Coming), ("Hold on, I'm on my way", Reply::Coming),
            ("Hold on.", Reply::Hold), ("Stand by, Viper", Reply::Hold), ("Sorry, I can't come.", Reply::No), ("Negative", Reply::No), ("I can\u{2019}t help right now", Reply::No),
        ] {
            assert_eq!(answer_in(t), Some(r), "{t}");
        }
        for t in ["tell Viper one to hold position", "we have three hostiles at the jump point", "the way is clear"] {
            assert_eq!(answer_in(t), None, "{t}");
        }
        assert!(done("I don't need support anymore") && done("cancel my call") && !done("I need support") && !done("we have no fuel"));
        assert!(says_more("on my way, I'll be there in five minutes") && !says_more("I'm on my way"));
    }

    #[test]
    fn a_call_knows_its_star_system() {
        let mut b = Board::default();
        b.ask("a", ask("Viper", "Engine is dead in Pyro"), 0).unwrap();
        b.ask("b", Ask { on: "Daymar".into(), ..ask("Doc", "Help") }, 0).unwrap();
        b.ask("c", ask("Echo", "Need fuel"), 0).unwrap();
        let of = |b: &Board| b.calls().iter().map(|c| c["system"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(of(&b), ["Pyro", "Stanton", ""]);
        assert!(b.whereabouts(3, "a", false, "Nyx", 0).is_err() && b.whereabouts(3, "c", false, "Terra", 0).is_err());
        let n = b.whereabouts(3, "c", false, "nyx", 0).unwrap().unwrap();
        assert_eq!(n.line(&Default::default(), false), "All wings, this is Command: Echo is in Nyx.");
        assert!(b.whereabouts(3, "a", true, "Nyx", 0).unwrap().is_none());
        assert_eq!(of(&b)[2], "Nyx");
    }
}
