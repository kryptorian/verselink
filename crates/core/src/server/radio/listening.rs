//! The station that listens (ears.rs): it tells the people in the channel, hears those it has told,
//! and passes on what is said to it. What people say is never logged or saved. The player can have
//! it shown on the Squad page while the bot is there, and the bot tells the people that first.

use super::{pasted::Pasted, *};
use crate::{
    discord_voice::{Chat, Ears, Noticed, Person, Sound},
    ears,
};
use songbird::events::context_data::Unopened;
use std::{collections::HashSet, time::Instant};
use tokio::sync::mpsc;

/// People often arrive together: one notice for all of them.
const GATHER: Duration = Duration::from_millis(2_500);
/// After "Command?" and "Go ahead", this long a message counts without the name.
const OPEN: Duration = Duration::from_secs(12);
const AI_WAIT: Duration = Duration::from_secs(15);
const LONGEST_S: usize = 20;
/// Messages waiting to be understood. Older ones than these would come out of nowhere.
const BEHIND: usize = 5;

/// So many of the last messages are on the page.
const LOG: usize = 12;

/// What the page shows of the listening.
#[derive(Default)]
pub(super) struct Hearing {
    people: Vec<Person>,
    told: HashSet<u64>,
    sounds: HashMap<Option<u64>, Sound>,
    /// Who, what became of it, when, and the words once `shown`.
    log: VecDeque<Value>,
    /// Being understood right now.
    busy: Option<u64>,
    /// The player wants to see the words, and the people have been told so.
    want: bool,
    shown: bool,
    /// They asked not to be heard, and may be heard again now: the bot tells them so first.
    again: Vec<u64>,
}

/// In plain words for the page, without Discord's numbers.
pub(super) fn hearing(app: &App) -> Value {
    let h = app.radio.hearing.lock().unwrap();
    let out = app.radio.unheard.lock().unwrap();
    let word = |s: Option<&Sound>| match s {
        None | Some(Sound::Quiet) => "quiet",
        Some(Sound::Coming) => "coming",
        Some(Sound::Faint) => "faint",
        Some(Sound::Speaking) => "speaking",
        Some(Sound::Shut(Unopened::Transport)) => "transport",
        Some(Sound::Shut(Unopened::Nobody)) => "nobody",
        Some(Sound::Shut(Unopened::NoKeysYet)) => "nokeys",
        Some(Sound::Shut(Unopened::WrongKey)) => "wrongkey",
    };
    // The number is there only for "listen again".
    let people: Vec<Value> = h.people.iter().map(|p| json!({
        "key": out.contains(&p.id).then(|| p.id.to_string()),
        "name": p.name, "muted": p.muted, "told": h.told.contains(&p.id), "out": out.contains(&p.id), "busy": h.busy == Some(p.id), "sound": word(h.sounds.get(&Some(p.id))),
    })).collect();
    json!({ "people": people, "stranger": word(h.sounds.get(&None)), "log": h.log, "want": h.want, "shown": h.shown })
}

pub(super) fn show_words(app: &App, on: bool) {
    let mut h = app.radio.hearing.lock().unwrap();
    h.want = on;
    if !on {
        h.shown = false;
        for l in h.log.iter_mut() {
            l.as_object_mut().map(|l| l.remove("words"));
        }
    }
    drop(h);
    app.radio.words.notify_one();
    changed(app);
}

/// Somebody who said "ignore me" wants to be heard again. The desk tells them before it hears them.
pub(super) fn listen_again(app: &App, key: &str) -> Result<(), String> {
    let id: u64 = key.parse().map_err(|_| "Bad request")?;
    // Before they are off the list: from here on they count as not told yet.
    app.radio.hearing.lock().unwrap().again.push(id);
    if !app.radio.unheard.lock().unwrap().remove(&id) {
        return Err("They aren't on the ignore list any more.".into());
    }
    app.radio.words.notify_one();
    Ok(())
}

/// What this PC still needs before a station can listen.
pub(super) fn missing(app: &App) -> Option<&'static str> {
    if !voices(app) {
        return Some("The station needs the neural voices. Download them on the Copilot page.");
    }
    if !app.listen.ready() {
        return Some("To listen, VerseLink needs a speech recogniser. Download one on the Copilot page, best Parakeet or Nemotron.");
    }
    None
}

fn status(app: &App, phase: &str, error: &str, hears: usize) {
    let v = json!({ "phase": phase, "error": error, "hears": hears, "out": app.radio.unheard.lock().unwrap().len() });
    let mut e = app.radio.ears.lock().unwrap();
    if *e != v {
        *e = v;
        drop(e);
        changed(app);
    }
}

/// How many are in the bot's channel, without bots.
pub(super) fn people(app: &App) -> usize {
    app.radio.hearing.lock().unwrap().people.len()
}

/// The people the station hears now, with Discord's number.
pub(super) fn heard_people(app: &App) -> Vec<(u64, String)> {
    let (h, out) = (app.radio.hearing.lock().unwrap(), app.radio.unheard.lock().unwrap());
    h.people.iter().filter(|p| h.told.contains(&p.id) && !out.contains(&p.id)).map(|p| (p.id, p.name.clone())).collect()
}

/// As if the station heard these people, for tests without a voice.
#[cfg(test)]
pub(super) fn pretend(app: &App, people: &[(u64, &str)]) {
    let mut h = app.radio.hearing.lock().unwrap();
    h.people = people.iter().map(|p| Person { id: p.0, name: p.1.into(), muted: false }).collect();
    h.told = people.iter().map(|p| p.0).collect();
    *app.radio.ears.lock().unwrap() = json!({ "phase": "on" });
}

/// The people the station hears now, by name.
pub(super) fn heard_names(app: &App) -> Vec<String> {
    let (h, out) = (app.radio.hearing.lock().unwrap(), app.radio.unheard.lock().unwrap());
    h.people.iter().filter(|p| h.told.contains(&p.id) && !out.contains(&p.id)).map(|p| p.name.clone()).collect()
}

/// For a bot that is about to join: what it hears with, if the player wants that and it can.
pub(super) fn begin(app: &St, s: &Settings) -> Option<Ears> {
    if !s.station.listen {
        status(app, "off", "", 0);
        return None;
    }
    if let Some(why) = missing(app) {
        status(app, "error", why, 0);
        return None;
    }
    let (tell, notices) = mpsc::unbounded_channel();
    let may: Arc<std::sync::Mutex<HashSet<u64>>> = Default::default();
    status(app, "starting", "", 0);
    {
        let mut h = app.radio.hearing.lock().unwrap();
        *h = Hearing { want: h.want, ..Default::default() };
    }
    let weak = Arc::downgrade(app);
    let sound = Arc::new(move |who: Option<u64>, is: Sound| {
        if let Some(app) = weak.upgrade() {
            let (was, name) = {
                let mut h = app.radio.hearing.lock().unwrap();
                (h.sounds.insert(who, is), h.people.iter().find(|p| Some(p.id) == who).map(|p| p.name.clone()))
            };
            // Their face on this PC's overlay while they speak. Only for those who know that the bot hears them.
            if let (true, Some(name)) = ((was == Some(Sound::Speaking)) != (is == Sound::Speaking), name) {
                let look = faces::known(&app, &name);
                app.hub.send("radio_speaker", &json!({ "who": name, "station": false, "look": look, "live": is == Sound::Speaking }));
                // The command screens of the squad: that they speak, not a word of what.
                let who = hails::callsign_of(&app, &name);
                app.hub.send("radio_live", &json!({ "who": who, "on": is == Sound::Speaking }));
                app.radio.squad_voice.lock().unwrap().tell(json!({ "live": who, "on": is == Sound::Speaking }));
            }
            changed(&app);
        }
    });
    // How loud they are stays on this PC.
    let weak = Arc::downgrade(app);
    let loud = Arc::new(move |who: u64, rms: f32| {
        let Some(app) = weak.upgrade() else { return };
        let name = app.radio.hearing.lock().unwrap().people.iter().find(|p| p.id == who).map(|p| p.name.clone());
        if let Some(name) = name {
            app.hub.send("radio_live", &json!({ "who": hails::callsign_of(&app, &name), "on": true, "level": height(rms) }));
        }
    });
    let chat = (s.station.chat && s.out == Out::Both).then(Chat::default);
    *app.radio.chat.lock().unwrap() = chat.clone();
    tokio::spawn(run(Arc::downgrade(app), notices, may.clone(), chat.clone().map(Pasted::new)));
    let listen = app.listen.clone();
    tokio::task::spawn_blocking(move || listen.warm());
    Some(Ears { may, tell, name: s.station.name.clone(), sound, loud, back: Default::default(), chat })
}

const WORDS: &str = "The words I hear are shown on my operator's screen, and not saved.";

struct Desk {
    app: St,
    may: Arc<std::sync::Mutex<HashSet<u64>>>,
    here: Vec<Person>,
    /// Those who were in the channel when the bot said that it listens.
    told: HashSet<u64>,
    /// Said "Command?": what they say next is a message, until then.
    open: HashMap<u64, Instant>,
    pasted: Option<Pasted>,
}

/// Until the bot leaves.
async fn run(app: std::sync::Weak<App>, mut notices: mpsc::UnboundedReceiver<Noticed>, may: Arc<std::sync::Mutex<HashSet<u64>>>, pasted: Option<Pasted>) {
    let Some(a) = app.upgrade() else { return };
    let mut d = Desk { app: a, may, here: Vec::new(), told: HashSet::new(), open: HashMap::new(), pasted };
    let mut tell_at: Option<Instant> = None;
    let words = d.app.radio.words.clone();
    loop {
        let n = tokio::select! {
            n = notices.recv() => n,
            _ = words.notified() => {
                let again = std::mem::take(&mut d.app.radio.hearing.lock().unwrap().again);
                if !again.is_empty() {
                    d.told.retain(|id| !again.contains(id));
                    d.allow();
                    if !d.untold().is_empty() && tell_at.is_none() {
                        tell_at = Some(Instant::now());
                    }
                }
                // Those who come later hear it with the welcome.
                if !d.told.is_empty() {
                    d.tell_words().await;
                }
                continue;
            }
            _ = tokio::time::sleep_until(tell_at.unwrap_or_else(Instant::now).into()), if tell_at.is_some() => {
                tell_at = if d.tell_them().await { None } else { Some(Instant::now() + GATHER) };
                continue;
            }
        };
        match n {
            None => break,
            Some(Noticed::Here(people)) => {
                d.here = people;
                if let Some(c) = &mut d.pasted {
                    c.here(&d.here);
                }
                d.allow();
                if !d.untold().is_empty() && tell_at.is_none() {
                    tell_at = Some(Instant::now() + GATHER);
                }
            }
            Some(Noticed::Place(who, pos, words)) => d.placed(who, pos, &words).await,
            Some(Noticed::Word(who, words)) => d.wrote(who, &words).await,
            Some(Noticed::Said(who, sound)) => {
                if notices.len() <= BEHIND {
                    d.app.radio.hearing.lock().unwrap().busy = Some(who);
                    changed(&d.app);
                    d.said(who, sound).await;
                    d.app.radio.hearing.lock().unwrap().busy = None;
                    changed(&d.app);
                } else {
                    d.became(who, "late", None);
                }
            }
        }
    }
    // Another bot may have started meanwhile, with a desk of its own.
    if d.app.radio.bot.lock().await.is_none() {
        *d.app.radio.hearing.lock().unwrap() = Hearing::default();
        status(&d.app, "off", "", 0);
        changed(&d.app);
    }
}

impl Desk {
    fn out(&self, id: u64) -> bool {
        self.app.radio.unheard.lock().unwrap().contains(&id)
    }

    fn untold(&self) -> Vec<Person> {
        self.here.iter().filter(|p| !self.told.contains(&p.id) && !self.out(p.id)).cloned().collect()
    }

    /// Hears exactly the people who are here, know it, and didn't ask otherwise.
    fn allow(&self) {
        let ok: HashSet<u64> = self.here.iter().map(|p| p.id).filter(|id| self.told.contains(id) && !self.out(*id)).collect();
        let n = ok.len();
        *self.may.lock().unwrap() = ok;
        {
            let mut h = self.app.radio.hearing.lock().unwrap();
            (h.people, h.told) = (self.here.clone(), self.told.clone());
        }
        changed(&self.app);
        status(&self.app, if self.told.is_empty() { "starting" } else { "on" }, "", n);
    }

    /// For the page: what became of something that was said, and the words if they may be shown.
    fn became(&self, who: u64, what: &str, words: Option<&str>) {
        let name = self.here.iter().find(|p| p.id == who).map_or("Somebody", |p| p.name.as_str());
        let mut h = self.app.radio.hearing.lock().unwrap();
        let mut l = json!({ "who": name, "what": what, "atMs": wall_ms() });
        if let (true, Some(w)) = (h.shown, words) {
            l["words"] = json!(w);
        }
        h.log.push_front(l);
        h.log.truncate(LOG);
        h.busy = None;
        drop(h);
        changed(&self.app);
    }

    fn known(&self, who: u64) -> Option<Person> {
        self.here.iter().find(|p| p.id == who && self.told.contains(&who) && !self.out(who)).cloned()
    }

    /// Somebody pasted coordinates into the channel's chat.
    async fn placed(&mut self, who: u64, pos: crate::nav::Pos, words: &str) {
        let (Some(p), Some(c)) = (self.known(who), &mut self.pasted) else { return };
        let l = c.came(&self.app, &p, pos, words).await;
        self.became(who, "place", None);
        if let Some(l) = l {
            self.answer(&p, &l).await;
        }
    }

    /// A yes, a no or a place from somebody who was asked, in the chat.
    async fn wrote(&mut self, who: u64, words: &str) {
        let (Some(p), Some(c)) = (self.known(who), &mut self.pasted) else { return };
        if let Some(l) = c.said(&self.app, &p, words, true).await {
            self.answer(&p, &l).await;
        }
    }

    /// About their coordinates. If that is a question, their next words are the answer, without the name.
    async fn answer(&mut self, p: &Person, line: &str) {
        let r = self.say_for(line, p).await;
        if self.pasted.as_ref().is_some_and(|c| c.waits(p.id)) {
            self.open.insert(p.id, Instant::now() + OPEN);
        }
        if let Err(e) = r {
            println!("[radio] the station couldn't speak: {e}");
        }
    }

    /// Tells the people that their words are on the player's screen from now on, if the player wants that.
    async fn tell_words(&self) {
        let open = |h: &Hearing| h.want && !h.shown;
        if !open(&self.app.radio.hearing.lock().unwrap()) {
            return;
        }
        let name = self.app.radio.settings().station.name;
        if self.say(&format!("{name} here. {WORDS}"), "notice").await.is_ok() {
            let mut h = self.app.radio.hearing.lock().unwrap();
            h.shown = h.want;
        }
        changed(&self.app);
    }

    /// Says in the channel that it listens. False: not yet, the bot isn't there.
    async fn tell_them(&mut self) -> bool {
        let new = self.untold();
        if new.is_empty() {
            return true;
        }
        if !self.app.radio.bot.lock().await.as_ref().is_some_and(Bot::on) {
            return false;
        }
        let name = self.app.radio.settings().station.name;
        let hello = if self.told.is_empty() { format!("{name} here.") } else { format!("Welcome, {}.", new.iter().map(|p| p.name.as_str()).take(3).collect::<Vec<_>>().join(", ")) };
        // The AI takes a while to load: have it there for the first message.
        if self.app.radio.settings().station.ai && roleplay::ai_ready(&self.app) {
            let app = self.app.clone();
            tokio::spawn(async move {
                let s = app.hub.settings.read().unwrap().clone();
                if s.ai_engine == "builtin" {
                    let _ = app.ai.ask(&s, &crate::ai::Prompt { max_tokens: 1, ..ears::prompt("Test", "radio check") }, |_| {}).await;
                }
            });
        }
        let want = self.app.radio.hearing.lock().unwrap().want;
        let words = if want { format!(" {WORDS}") } else { String::new() };
        let paste = self.pasted.as_ref().map(Pasted::hello).unwrap_or_default();
        let app = if inapp::bridged(&self.app) { ", also in VerseLink, with your name" } else { "" };
        let text = format!("{hello} I can hear this channel now. Start with \u{201c}{name}\u{201d}, and I pass your message on to the squad{app}. Nothing is recorded.{words}{paste} If you don't want that, say \u{201c}{name}, ignore me\u{201d}.");
        match self.say(&text, "notice").await {
            Ok(()) => {
                {
                    // Switched on while it spoke: that needs a sentence of its own.
                    let mut h = self.app.radio.hearing.lock().unwrap();
                    h.shown = h.want && (want || h.shown);
                }
                self.told.extend(new.iter().map(|p| p.id));
                self.allow();
                self.tell_words().await;
                true
            }
            Err(e) => {
                status(&self.app, "error", &e, 0);
                false
            }
        }
    }

    async fn say(&self, text: &str, how: &str) -> Result<(), String> {
        station_says(&self.app, text, how).await
    }

    /// The same for something this person said here: the squad sees who, and that it came from Discord.
    async fn say_for(&self, text: &str, p: &Person) -> Result<(), String> {
        station_says_for(&self.app, text, "relay", Some(&hails::who(&self.app, p).await.1)).await
    }

    async fn said(&mut self, who: u64, sound: Vec<f32>) {
        // They may have left, or asked not to be heard, since they said it.
        let Some(p) = self.known(who) else { return };
        let name = self.app.radio.settings().station.name;
        let open = self.open.remove(&who).is_some_and(|t| t > Instant::now());
        let listen = self.app.listen.clone();
        // As in VerseLink: its own name, and what people call any station.
        let names = asked::names(&self.app);
        // What it understood, and the message in it if there is one.
        let heard = tokio::task::spawn_blocking(move || crate::hostcost::work(crate::hostcost::Job::Listen, || -> Result<(Option<String>, Option<String>), String> {
            // Of a longer speech only the beginning is looked at, unless it is for the station.
            let start = ears::RATE as usize * 3;
            if !open && sound.len() > start * 3 / 2 {
                let first = listen.words_of(&sound[..start], 3)?;
                if first.as_ref().is_none_or(|t| asked::message(&names, t).is_none()) {
                    return Ok((first.map(|t| t + " \u{2026}"), None));
                }
            }
            let Some(t) = listen.words_of(&sound, LONGEST_S)? else { return Ok((None, None)) };
            let m = asked::message(&names, &t).or_else(|| open.then(|| t.trim().to_owned()));
            Ok((Some(t), m))
        }))
        .await;
        let (words, message) = match heard {
            Ok(Ok((Some(w), Some(m)))) => (w, m),
            Ok(Ok((Some(w), None))) => return self.became(who, if ears::nearly(&name, &w) { "almost" } else { "other" }, Some(&w)),
            Ok(Ok((None, _))) => return self.became(who, "nothing", None),
            Ok(Err(e)) => return status(&self.app, "error", &e, 0),
            Err(_) => return,
        };
        // A call that VerseLink itself said over somebody's microphone: its answer comes by itself.
        if self.app.radio.calls.lock().unwrap().iter().any(|(t, c)| t.elapsed() < Duration::from_secs(40) && ears::alike(c, &format!("{name} {message}"))) {
            return self.became(who, "call", Some(&words));
        }
        // This player wants to land or to leave: the same as their key. Anybody else's words are only passed on.
        if let Some(a) = crate::landing::spoken(&message) {
            if hails::who(&self.app, &p).await.0 == crate::hail::SELF {
                self.became(who, "passed", Some(&words));
                let app = self.app.clone();
                tokio::spawn(async move { let _ = landing::request(&app, landing::By::Voice, Some(a)).await; });
                return;
            }
        }
        if !message.is_empty() && !ears::wants_out(&message) {
            // They answer the station about their coordinates.
            if let Some(c) = &mut self.pasted {
                if let Some(l) = c.said(&self.app, &p, &message, false).await {
                    self.became(who, "place", Some(&words));
                    return self.answer(&p, &l).await;
                }
            }
            // Somebody needs support, or answers a call for it.
            let app = self.app.clone();
            let m = message.as_str();
            if let Some((line, steps)) = hails::told(&app, &p, m, |n| async { let n = n; relay(&app, &n, m).await }).await {
                self.became(who, "hail", Some(&words));
                let r = self.say_for(&line, &p).await;
                hails::voiced(&app, steps, if r.is_ok() { crate::command::Voice::Said } else { crate::command::Voice::Failed });
                if let Err(e) = r {
                    println!("[radio] the station couldn't speak: {e}");
                }
                return;
            }
        }
        let what = match () {
            _ if message.is_empty() => "name",
            _ if ears::wants_out(&message) => "out",
            _ if message.split_whitespace().count() < 2 => "short",
            _ => "passed",
        };
        self.became(who, what, Some(&words));
        let r = if message.is_empty() {
            let r = self.say(&hails::station_line(&self.app, "go", &p.name), "relay").await;
            self.open.insert(who, Instant::now() + OPEN);
            r
        } else if ears::wants_out(&message) {
            self.app.radio.unheard.lock().unwrap().insert(who);
            if let Some(c) = &mut self.pasted {
                c.out(&self.app, who);
            }
            self.allow();
            self.say(&format!("Copy, {}. I don't listen to you any more. If you change your mind, ask my operator.", p.name), "notice").await
        } else if message.split_whitespace().count() < 2 {
            // Too short to pass on, but nobody is left without an answer.
            let r = self.say(&format!("{}, {name}. I hear you. Say again?", p.name), "relay").await;
            self.open.insert(who, Instant::now() + OPEN);
            r
        } else if ears::check(&message) {
            self.say(&hails::station_line(&self.app, "check", &p.name), "relay").await
        } else {
            let t = relay(&self.app, &p.name, &message).await;
            self.say_for(&format!("{} {t}", self.app.radio.settings().station.to_all()), &p).await
        };
        if let Err(e) = r {
            println!("[radio] the station couldn't speak: {e}");
        }
    }
}

/// In the AI's words if there is one and it kept to the message, else as it was heard.
pub(super) async fn relay(app: &St, who: &str, message: &str) -> String {
    if app.radio.settings().station.ai && roleplay::ai_ready(app) {
        let s = app.hub.settings.read().unwrap().clone();
        let p = ears::prompt(who, message);
        let ask = async {
            if s.ai_engine == "builtin" { app.ai.ask(&s, &p, |_| {}).await } else { crate::copilot::ask_ai(&s, &format!("{}\n\n{}", p.system, p.user), None).await }
        };
        // Never the message itself in the log, only why the AI's words weren't used.
        match tokio::time::timeout(AI_WAIT, ask).await {
            Ok(Ok(a)) => match ears::checked(who, message, &a) {
                Some(t) => return t,
                None => println!("[radio] the AI changed a message, so the station repeats it"),
            },
            Ok(Err(e)) => println!("[radio] no words from the AI: {e}"),
            Err(_) => println!("[radio] the AI took too long, so the station repeats the message"),
        }
    }
    ears::as_said(who, message)
}
