//! A private call between two squadmates: Command connects them, both accept, and from then on each hears
//! the other live while they hold their talk key, and nobody else does. The voice goes through the squad session
//! (and the relay, if there is one), never straight from PC to PC, so nobody learns anybody's address.
//! The host's PC passes it on without playing, showing or keeping it. Nothing here reads the game.

use super::*;
use crate::{hail::SELF, live, squad::{LookError, RadioLink}};

/// Without an answer the question goes away, and a call that nobody speaks in ends.
const ASKED: Duration = Duration::from_secs(45);
const IDLE: Duration = Duration::from_secs(15 * 60);

struct End {
    /// SELF for the host, else the squadmate's id.
    key: String,
    name: String,
    yes: bool,
}

struct Link {
    n: u64,
    ends: [End; 2],
    /// When it was asked, and then when somebody last spoke.
    at: std::time::Instant,
}

impl Link {
    fn on(&self) -> bool {
        self.ends.iter().all(|e| e.yes)
    }
    fn of(&self, key: &str) -> Option<usize> {
        self.ends.iter().position(|e| e.key == key)
    }
}

/// What this PC has to do with calls.
#[derive(Default)]
pub(super) struct Calls {
    /// All calls of the session, on the host's PC.
    all: std::sync::Mutex<(u64, Vec<Link>)>,
    /// This player's own: { n, with, on, yes }.
    now: std::sync::Mutex<Value>,
    /// The player's talk key is down in a call.
    talk: std::sync::Mutex<Option<Talk>>,
    /// The other's voice, for the desktop app to play.
    heard: std::sync::Mutex<VecDeque<Heard>>,
    news: tokio::sync::Notify,
    ear: std::sync::Mutex<live::Ear>,
}

struct Talk {
    mouth: live::Mouth,
    out: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
}

/// A piece of the other's voice at radiofx::TALK_RATE. `last`: they let go of their key.
pub struct Heard {
    pub sound: Vec<f32>,
    pub last: bool,
}

/// For one player's screen, and for whoever speaks for Command.
pub(super) fn view(app: &App, who: &str, commands: bool) -> (Value, Value) {
    let c = app.radio.private.all.lock().unwrap();
    let mine = c.1.iter().find_map(|l| l.of(who).map(|i| json!({ "n": l.n, "with": l.ends[1 - i].name, "on": l.on(), "yes": l.ends[i].yes })));
    let all: Vec<Value> = c.1.iter().map(|l| json!({ "n": l.n, "names": [l.ends[0].name, l.ends[1].name], "on": l.on() })).collect();
    (json!(mine), if commands { json!(all) } else { Value::Null })
}

/// Command connects two pilots of the session.
pub(super) fn connect(app: &App, a: (String, String), b: (String, String)) -> Result<(), String> {
    if a.0 == b.0 {
        return Err("Pick two different pilots.".into());
    }
    let mut c = app.radio.private.all.lock().unwrap();
    for (key, name) in [&a, &b] {
        if c.1.iter().any(|l| l.of(key).is_some()) {
            return Err(format!("{name} is in a call already, or being asked."));
        }
    }
    c.0 += 1;
    let n = c.0;
    c.1.push(Link { n, ends: [a, b].map(|(key, name)| End { key, name, yes: false }), at: std::time::Instant::now() });
    Ok(())
}

/// One of the two accepts, or ends it. `any`: Command may end every call.
pub(super) fn answer(app: &App, from: &str, n: u64, yes: bool, any: bool) -> Result<(), String> {
    let mut c = app.radio.private.all.lock().unwrap();
    let i = c.1.iter().position(|l| l.n == n && (any || l.of(from).is_some())).ok_or("That call is over.")?;
    if !yes {
        c.1.remove(i);
        return Ok(());
    }
    let l = &mut c.1[i];
    let e = l.of(from).ok_or("Only the two pilots can accept it.")?;
    l.ends[e].yes = true;
    l.at = std::time::Instant::now();
    if l.on() {
        // Nothing of an earlier call is heard in this one.
        let v = app.radio.squad_voice.lock().unwrap().clone();
        l.ends.iter().for_each(|e| v.quiet(&e.key));
    }
    Ok(())
}

/// Every second on the host's PC, with those who are here: true if something ended.
pub(super) fn tick(app: &App, here: &[String]) -> bool {
    let mut c = app.radio.private.all.lock().unwrap();
    let before = c.1.len();
    c.1.retain(|l| l.at.elapsed() < if l.on() { IDLE } else { ASKED } && l.ends.iter().all(|e| here.contains(&e.key)));
    c.1.len() != before
}

pub(super) fn left(app: &St) {
    app.radio.private.all.lock().unwrap().1.clear();
    follow(app, &Value::Null);
}

/// On the host's PC: a piece of somebody's voice goes to the one they are in a call with, and to nobody else.
fn pass(app: &App, from: &str, b: Vec<u8>) -> bool {
    let to = {
        let mut c = app.radio.private.all.lock().unwrap();
        let Some((l, i)) = c.1.iter_mut().filter(|l| l.on()).find_map(|l| l.of(from).map(|i| (l, i))) else { return false };
        l.at = std::time::Instant::now();
        l.ends[1 - i].key.clone()
    };
    if to == SELF {
        hear(app, &b);
    } else {
        app.radio.squad_voice.lock().unwrap().live(&to, b);
    }
    true
}

pub(in crate::server) fn from_squad(app: &St) -> crate::squad::OnLive {
    let weak = Arc::downgrade(app);
    Arc::new(move |id: &str, b: Vec<u8>| weak.upgrade().is_some_and(|app| pass(&app, id, b)))
}

/// A piece of the other's voice for this player.
fn hear(app: &App, b: &[u8]) {
    let p = &app.radio.private;
    let Some((mut sound, first, last)) = p.ear.lock().unwrap().open(b) else { return };
    let with = p.now.lock().unwrap()["with"].as_str().unwrap_or("").to_owned();
    let rms = (sound.iter().map(|x| x * x).sum::<f32>() / sound.len().max(1) as f32).sqrt();
    if first || last {
        app.hub.send("radio_speaker", &json!({ "who": with, "station": false, "look": faces::known(app, &with), "live": first && !last }));
    }
    app.hub.send("radio_live", &json!({ "who": with, "on": !last, "level": height(rms) }));
    let k = app.radio.settings().app.volume as f32;
    sound.iter_mut().for_each(|x| *x *= k);
    let mut q = p.heard.lock().unwrap();
    q.push_back(Heard { sound, last });
    // Nobody plays it (a browser without the program): it must not pile up.
    while q.len() > 100 {
        q.pop_front();
    }
    drop(q);
    p.news.notify_one();
}

/// The player's own call as the host tells it. What changed is said to the player alone.
pub(super) fn follow(app: &St, line: &Value) {
    let line = if line["n"].is_u64() { json!({ "n": line["n"], "with": crate::radio::tidy(line["with"].as_str().unwrap_or(""), 40), "on": line["on"] == true, "yes": line["yes"] == true }) } else { Value::Null };
    let was = std::mem::replace(&mut *app.radio.private.now.lock().unwrap(), line.clone());
    if was == line {
        return;
    }
    let name = |v: &Value| v["with"].as_str().unwrap_or("Somebody").to_owned();
    let same = was["n"] == line["n"];
    if (!same || line.is_null()) && was["n"].is_u64() {
        app.radio.private.talk.lock().unwrap().take();
        *app.radio.private.ear.lock().unwrap() = Default::default();
        if was["on"] == true {
            app.hub.say(&format!("The call with {} is over.", name(&was)), "voice");
        } else if was["yes"] == true {
            app.hub.say(&format!("{} can't talk now.", name(&was)), "voice");
        }
    }
    let s = app.radio.settings();
    if line["n"].is_u64() && !same && line["yes"] != true {
        let how = if s.hails.coming.is_empty() { "Accept on the command screen.".to_owned() } else { format!("Press {} to accept.", s.hails.coming.replace('+', " ")) };
        app.hub.say(&format!("Command wants to connect you with {}. {how}", name(&line)), "voice");
    }
    if line["on"] == true && !(same && was["on"] == true) {
        let how = if s.talk_key.is_empty() { "Set a talk key on the Squad radio page to speak.".to_owned() } else { format!("Hold {} to talk.", s.talk_key.replace('+', " ")) };
        app.hub.say(&format!("You're connected with {}. {how}", name(&line)), "voice");
        listen(app, line["n"].as_u64().unwrap_or(0));
    }
}

fn is_on(app: &App, n: u64) -> bool {
    let l = app.radio.private.now.lock().unwrap();
    l["on"] == true && l["n"] == n
}

async fn link(app: &App) -> Option<RadioLink> {
    match &*app.squad.lock().await {
        Squad::Member(m) => Some(m.radio_link()),
        _ => None,
    }
}

/// A squadmate's PC asks the host for the other's voice while the call is on. To the host it comes by itself.
fn listen(app: &St, n: u64) {
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let Some(l) = (match weak.upgrade() { Some(a) => link(&a).await, None => None }) else { return };
        let mut after = 0;
        loop {
            let r = l.live(after).await;
            let Some(app) = weak.upgrade().filter(|a| is_on(a, n)) else { break };
            match r {
                Ok((n, all)) => {
                    after = n;
                    all.iter().for_each(|b| hear(&app, b));
                }
                Err(LookError::Never) => break,
                Err(LookError::Later) => tokio::time::sleep(Duration::from_millis(700)).await,
            }
        }
    });
}

/// The keys "on my way" and "can't come" answer a waiting call first. False: none waits.
pub(super) async fn key(app: &St, r: crate::hail::Reply) -> Result<bool, String> {
    use crate::hail::Reply;
    let l = app.radio.private.now.lock().unwrap().clone();
    let yes = match r {
        Reply::Coming if l["n"].is_u64() && l["yes"] != true => true,
        Reply::No if l["n"].is_u64() && l["yes"] != true => false,
        _ => return Ok(false),
    };
    hails::act(app, json!({ "do": "line", "n": l["n"], "yes": yes })).await?;
    Ok(true)
}

/// The talk key went down: in a call, what comes now goes to the other alone, and no message is made of it.
pub(super) fn talk_begins(app: &St) {
    let n = { let l = app.radio.private.now.lock().unwrap(); if l["on"] != true { return } l["n"].as_u64().unwrap_or(0) };
    let s = app.radio.settings();
    let Some(mouth) = live::Mouth::new(s.effect) else { return };
    let (out, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    *app.radio.private.talk.lock().unwrap() = Some(Talk { mouth, out });
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let Some(l) = (match weak.upgrade() { Some(a) => Some(link(&a).await), None => None }) else { return };
        while let Some(mut b) = rx.recv().await {
            // On a slow line several pieces go together.
            while let Some(more) = rx.try_recv().ok() {
                if !live::join(&mut b, &more) {
                    break;
                }
            }
            let Some(app) = weak.upgrade().filter(|a| is_on(a, n)) else { break };
            let ok = match &l {
                Some(l) => l.speak(b).await.is_ok(),
                None => pass(&app, SELF, b),
            };
            if !ok {
                println!("[radio] a piece of a call didn't get through");
            }
        }
    });
}

pub(super) fn talk_goes_on(app: &App, sound: &[f32], rate: u32) {
    if let Some(t) = &mut *app.radio.private.talk.lock().unwrap() {
        if let Some(b) = t.mouth.speak(sound, rate, false) {
            let _ = t.out.send(b);
        }
    }
}

/// The key is up. True: it was for the call, so that is all.
pub(super) fn talk_ends(app: &App) -> bool {
    let Some(mut t) = app.radio.private.talk.lock().unwrap().take() else { return false };
    if let Some(b) = t.mouth.speak(&[], crate::radiofx::TALK_RATE, true) {
        let _ = t.out.send(b);
    }
    true
}

impl Running {
    /// The next piece of the other's voice in a private call. Waits for it.
    pub async fn radio_call_sound(&self) -> Heard {
        let p = &self.app.radio.private;
        loop {
            let wait = p.news.notified();
            if let Some(h) = p.heard.lock().unwrap().pop_front() {
                return h;
            }
            wait.await;
        }
    }
}
