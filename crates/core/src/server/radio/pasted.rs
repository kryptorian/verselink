//! Coordinates that people without VerseLink paste into the chat of the bot's voice channel. The same
//! rules as for squadmates who share theirs (command.rs): only a /showlocation line that the player
//! had the game write and pasted themselves, only after they said yes, for ten minutes, and gone when
//! they say so, leave the channel, or the host switches it off. Nothing else they write is kept.

use super::*;
use crate::{
    discord_voice::{Chat, Person},
    hail::SELF,
    nav::Pos,
};
use std::time::Instant;

/// The station waits this long for a yes. Then it forgets the numbers.
const WAIT: Duration = Duration::from_secs(120);
/// Somebody who pastes again and again isn't answered aloud each time.
const QUIET: Duration = Duration::from_secs(20);

/// Coordinates that aren't the squad's yet.
struct Ask {
    pos: Pos,
    at: Instant,
    yes: bool,
    system: String,
    on: String,
    /// They were asked for the planet or moon already, and may not know it.
    asked_on: bool,
}

/// One bot's visit to a channel.
pub(super) struct Pasted {
    chat: Chat,
    asks: HashMap<u64, Ask>,
    /// Those who said yes, with the star system and the planet or moon of the last time.
    agreed: HashMap<u64, (String, String)>,
    spoke: HashMap<u64, Instant>,
}

enum Said {
    Yes,
    No,
    /// They don't know.
    Skip,
}

fn words(t: &str) -> Vec<String> {
    t.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '\u{2019}')).map(|w| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>()).filter(|w| !w.is_empty()).collect()
}

fn answer_in(t: &str) -> Option<Said> {
    let w = words(t);
    let any = |l: &[&str]| w.iter().any(|x| l.contains(&x.as_str()));
    match () {
        _ if any(&["skip"]) || w.join(" ").contains("dont know") => Some(Said::Skip),
        _ if any(&["no", "nope", "negative", "dont", "not", "cancel", "stop", "forget", "never"]) => Some(Said::No),
        _ if any(&["yes", "yeah", "yep", "yup", "sure", "ok", "okay", "affirmative", "affirm", "share"]) => Some(Said::Yes),
        _ => None,
    }
}

/// They take their position back.
fn wants_back(t: &str) -> bool {
    let w = words(t);
    let any = |l: &[&str]| w.iter().any(|x| l.contains(&x.as_str()));
    any(&["forget", "remove", "delete", "hide", "stop"]) && any(&["position", "location", "coordinates", "sharing"])
}

impl Pasted {
    pub fn new(chat: Chat) -> Self {
        Self { chat, asks: HashMap::new(), agreed: HashMap::new(), spoke: HashMap::new() }
    }

    /// How the station tells people about it.
    pub fn hello(&self) -> String {
        let how = if self.chat.mentions.load(Ordering::SeqCst) { " with my name tagged" } else { "" };
        format!(" To show the squad where you are, paste your show location line into this channel's chat{how}.")
    }

    /// The people who are here. Whoever left has to be asked again next time.
    pub fn here(&mut self, people: &[Person]) {
        let is = |id: &u64| people.iter().any(|p| p.id == *id);
        self.asks.retain(|id, _| is(id));
        self.agreed.retain(|id, _| is(id));
        self.spoke.retain(|id, _| is(id));
        self.listen_for();
    }

    /// Short written words count only from these.
    fn listen_for(&mut self) {
        self.asks.retain(|_, a| a.at.elapsed() < WAIT);
        *self.chat.asked.lock().unwrap() = self.asks.keys().chain(self.agreed.keys()).copied().collect();
    }

    /// Something of theirs is waiting for a word.
    pub fn waits(&self, who: u64) -> bool {
        self.asks.get(&who).is_some_and(|a| a.at.elapsed() < WAIT)
    }

    /// What the station says to coordinates. None: nothing, they heard it a moment ago.
    pub async fn came(&mut self, app: &St, p: &Person, pos: Pos, said: &str) -> Option<String> {
        let me = app.radio.settings().station.name;
        let (key, name) = hails::who(app, p).await;
        let line = |t: &str| Some(format!("{name}, {me}. {t}"));
        // They have a place in VerseLink for this, with its own terms.
        if !key.starts_with("d:") {
            return line(if key == SELF { "You are in VerseLink. Share your position there, and type show location in the game." } else { "You are in VerseLink too. Share your position on its Command page, and the squad gets it from there." });
        }
        let call = {
            let b = app.radio.hails.board.lock().unwrap();
            b.calls().into_iter().find(|c| c["who"] == key.as_str() && c["done"].is_null())
        };
        if !matches!(&*app.squad.lock().await, Squad::Host(_)) && call.is_none() {
            return line("Nobody is in a VerseLink session now, so I can't show that to anyone.");
        }
        let text = |k: &str| call.as_ref().and_then(|c| c[k].as_str()).unwrap_or("").to_owned();
        let old = self.agreed.get(&p.id).cloned();
        let on = Some(hail_place::named(app, said)).filter(|o| !o.is_empty()).or_else(|| crate::nav::body_local(pos).then(|| text("on")).filter(|o| !o.is_empty())).unwrap_or_default();
        let before = |s: &(String, String)| s.0.clone();
        let system = [crate::hail::system_in(said).to_owned(), crate::nav::system_of_body(&on).to_owned(), text("system"), old.as_ref().map(before).unwrap_or_default()].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
        // On a planet the numbers say nothing without its name: the same one as last time, if they are still close to where they were.
        let on = if on.is_empty() && crate::nav::body_local(pos) { old.as_ref().filter(|o| o.0 == system).map(|o| o.1.clone()).unwrap_or_default() } else { on };
        self.asks.insert(p.id, Ask { pos, at: Instant::now(), yes: old.is_some(), system, on, asked_on: false });
        let l = self.next(app, p, &key, &name).await;
        // Again so soon: the map moves, and the station leaves it at that.
        let soon = old.is_some() && !self.asks.contains_key(&p.id) && self.spoke.get(&p.id).is_some_and(|t| t.elapsed() < QUIET);
        self.spoke.insert(p.id, Instant::now());
        if soon { None } else { Some(l) }
    }

    /// Their words, spoken to the station or written in the chat. None: they are about something else.
    pub async fn said(&mut self, app: &St, p: &Person, message: &str, written: bool) -> Option<String> {
        self.listen_for();
        let (key, name) = hails::who(app, p).await;
        let a = answer_in(message);
        let Some(ask) = self.asks.get_mut(&p.id) else {
            let back = wants_back(message) || written && matches!(a, Some(Said::No));
            if !back || self.agreed.remove(&p.id).is_none() {
                return None;
            }
            self.forget(app, &key);
            return Some(format!("Copy, {name}. Your position is gone."));
        };
        let on = hail_place::named(app, message);
        let system = Some(crate::hail::system_in(message)).filter(|s| !s.is_empty()).unwrap_or_else(|| crate::nav::system_of_body(&on)).to_owned();
        let named = !on.is_empty() || !system.is_empty();
        if wants_back(message) || matches!(a, Some(Said::No)) && !named {
            self.asks.remove(&p.id);
            self.agreed.remove(&p.id);
            self.forget(app, &key);
            return Some(format!("Copy, {name}. I forgot them."));
        }
        // A whole sentence with a place in it can be a message for the squad.
        if a.is_none() && (!named || message.split_whitespace().count() > 6) {
            return None;
        }
        if !on.is_empty() {
            ask.on = on;
        }
        if !system.is_empty() {
            ask.system = system;
        }
        match a {
            Some(Said::Yes) => ask.yes = true,
            Some(Said::Skip) => ask.asked_on = true,
            _ => {}
        }
        ask.at = Instant::now();
        let l = self.next(app, p, &key, &name).await;
        self.spoke.insert(p.id, Instant::now());
        Some(l)
    }

    /// The next question, or the position goes to the squad.
    async fn next(&mut self, app: &St, p: &Person, key: &str, name: &str) -> String {
        let station = app.radio.settings().station;
        let me = &station.name;
        let Some(ask) = self.asks.get_mut(&p.id) else { return format!("{name}, {me}. Say again?") };
        let systems = "Stanton, Pyro or Nyx";
        if !ask.yes {
            let system = if ask.system.is_empty() { format!(" and your star system: {systems}") } else { String::new() };
            self.listen_for();
            return format!("{name}, {me}. I have your coordinates. May the squad in VerseLink see them for ten minutes? Say \u{201c}{me}, yes\u{201d}{system}. Or write it in the chat.");
        }
        if ask.system.is_empty() {
            self.listen_for();
            return format!("{name}, {me}. In which star system are you: {systems}?");
        }
        if ask.on.is_empty() && crate::nav::body_local(ask.pos) && !ask.asked_on {
            ask.asked_on = true;
            self.listen_for();
            return format!("{name}, {me}. Which planet or moon is that? If you don't know, say \u{201c}skip\u{201d}.");
        }
        let (pos, system, on) = (ask.pos, ask.system.clone(), ask.on.clone());
        self.asks.remove(&p.id);
        let first = self.agreed.insert(p.id, (system.clone(), on.clone())).is_none();
        self.listen_for();
        let r = {
            let mut b = app.radio.hails.board.lock().unwrap();
            let r = b.room.share(key, &system, &on).and_then(|()| b.room.place(key, pos, Duration::ZERO));
            // Those who come to their support get it as their waypoint.
            let _ = b.spot(key, pos, Duration::ZERO);
            r
        };
        if let Err(e) = r {
            return format!("{name}, {me}. {e}");
        }
        hails::spread(app, true);
        let place = if on.is_empty() { format!("in {system}") } else { format!("at {on}") };
        let back = if first { format!(" {name}, say \u{201c}{me}, forget my position\u{201d} to take it back.") } else { String::new() };
        format!("{} {name} is {place}. Their position is on your map.{back}", station.to_all())
    }

    fn forget(&mut self, app: &St, key: &str) {
        self.listen_for();
        app.radio.hails.board.lock().unwrap().room.unshare(key);
        hails::spread(app, true);
    }

    /// They don't want the station to listen: nothing of theirs stays.
    pub fn out(&mut self, app: &St, who: u64) {
        self.asks.remove(&who);
        if self.agreed.remove(&who).is_some() {
            self.forget(app, &format!("d:{who}"));
        }
        self.listen_for();
    }
}

/// The ids of those whose position may be known: they are in the channel now and the station hears them.
pub(super) fn may(app: &App) -> Vec<String> {
    let s = app.radio.settings();
    if !s.station.chat || s.out != Out::Both {
        return vec![];
    }
    listening::heard_people(app).into_iter().map(|p| format!("d:{}", p.0)).collect()
}

/// For the page: does the bot read all of the chat, or what mentions it? Null: neither.
pub(super) fn view(app: &App) -> Value {
    let c = app.radio.chat.lock().unwrap();
    json!(c.as_ref().filter(|_| hails::hears(app)).map(|c| if c.mentions.load(Ordering::SeqCst) { "mention" } else { "all" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_yes_is_a_yes() {
        let is = |t: &str| match answer_in(t) { Some(Said::Yes) => "yes", Some(Said::No) => "no", Some(Said::Skip) => "skip", None => "" };
        assert_eq!(["Yes, Pyro.", "ok", "yes please share it"].map(is), ["yes"; 3]);
        assert_eq!(["no", "don't share it", "No, stop."].map(is), ["no"; 3]);
        assert_eq!(["skip", "I don't know"].map(is), ["skip"; 2]);
        assert_eq!(is("on my way to Daymar"), "");
        assert!(wants_back("forget my position") && wants_back("Stop sharing, please") && !wants_back("what is your position") && !wants_back("stop shooting"));
    }
}
