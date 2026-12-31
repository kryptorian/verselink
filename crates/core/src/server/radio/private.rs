//! A private call between two squadmates: Command connects them, both accept, and from then on each hears
//! the other live, by an open microphone or their talk key, and nobody else does. The voice goes through the squad session
//! (and the relay, if there is one), never straight from PC to PC, so nobody learns anybody's address.
//! The host's PC passes it on without playing, showing or keeping it. The rest of the squad may hear it as radio
//! chatter from far away with a few words in it (farradio.rs), made on the host's PC, so that the full words go to
//! nobody else. Nothing here reads the game.

use super::*;
use std::sync::atomic::AtomicU64;
use crate::{farradio::{chatter, Overheard}, hail::SELF, live, radiofx::TALK_RATE, squad::{LookError, RadioLink}};

/// Without an answer the question goes away, and a call that nobody speaks in ends.
const ASKED: Duration = Duration::from_secs(45);
const IDLE: Duration = Duration::from_secs(15 * 60);

struct End {
    /// SELF for the host, else the squadmate's id.
    key: String,
    name: String,
    yes: bool,
    /// What the others will hear of them.
    said: Overheard,
}

struct Link {
    n: u64,
    ends: [End; 2],
    /// One of the two asked for it themselves.
    by: Option<usize>,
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
    /// The microphone of an open call: off while the player has muted it.
    mic: AtomicBool,
    gate: std::sync::Mutex<live::Gate>,
    /// Who speaks for the player now: a new voice ends the one before.
    turn: AtomicU64,
    /// The player's character speaks into the call: the open microphone waits, and a cough doesn't cut it off.
    saying: AtomicBool,
    /// When the other was last heard here.
    other: std::sync::Mutex<Option<std::time::Instant>>,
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
    let mine = c.1.iter().find_map(|l| l.of(who).map(|i| json!({ "n": l.n, "with": l.ends[1 - i].name, "on": l.on(), "yes": l.ends[i].yes, "asks": l.by == Some(1 - i) })));
    let all: Vec<Value> = c.1.iter().map(|l| json!({ "n": l.n, "names": [l.ends[0].name, l.ends[1].name], "on": l.on() })).collect();
    (json!(mine), if commands { json!(all) } else { Value::Null })
}

/// Who is in a call with whom, for everybody's screen.
pub(super) fn pairs(app: &App) -> Vec<[String; 2]> {
    app.radio.private.all.lock().unwrap().1.iter().filter(|l| l.on()).map(|l| [l.ends[0].key.clone(), l.ends[1].key.clone()]).collect()
}

/// Two pilots of the session are asked to talk with each other. `by`: the one of them who asks has accepted with that.
pub(super) fn connect(app: &App, a: (String, String), b: (String, String), by: &str) -> Result<(), String> {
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
    let by_key = by;
    let by = [&a.0, &b.0].iter().position(|k| *k == by);
    c.1.push(Link { n, by, ends: [a, b].map(|(key, name)| End { yes: key == by_key, key, name, said: Default::default() }), at: std::time::Instant::now() });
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
/// The others get only what `chatter` leaves of it.
fn pass(app: &St, from: &str, b: Vec<u8>) -> bool {
    let all = app.radio.settings().app.overheard;
    let (to, far) = {
        let mut c = app.radio.private.all.lock().unwrap();
        let Some((l, i)) = c.1.iter_mut().filter(|l| l.on()).find_map(|l| l.of(from).map(|i| (l, i))) else { return false };
        l.at = std::time::Instant::now();
        let far = if all { l.ends[i].said.take(&b).map(|s| (s, [&l.ends[i], &l.ends[1 - i]].map(|e| (e.key.clone(), e.name.clone())))) } else { None };
        (l.ends[1 - i].key.clone(), far)
    };
    if let Some((voice, [who, with])) = far {
        let app = app.clone();
        tokio::spawn(async move { overheard(&app, voice, who, with).await });
    }
    if to == SELF {
        hear(app, &b);
    } else {
        app.radio.squad_voice.lock().unwrap().live(&to, b);
    }
    true
}

/// The rest of the squad hears that these two talk, and a few words of it.
async fn overheard(app: &St, voice: Vec<f32>, who: (String, String), with: (String, String)) {
    let Ok(sound) = tokio::task::spawn_blocking(move || chatter(&voice)).await else { return };
    let (own, handle) = match &*app.squad.lock().await {
        Squad::Host(h) => (h.self_id.clone(), h.state().members.into_iter().find(|m| if who.0 == SELF { m.is_host } else { m.id == who.0 }).map(|m| m.handle).unwrap_or_default()),
        _ => return,
    };
    if who.0 != SELF && with.0 != SELF && !app.radio.settings().app.muted(&handle) {
        far(app, &who.1, &with.1, sound.clone());
    }
    let id = |k: &str| if k == SELF { own.clone() } else { k.to_owned() };
    let look = faces::known(app, &who.1);
    let long = seconds(&sound, TALK_RATE).as_millis() as u64;
    faces::tell(app, &who.1, &look, json!({
        "far": true, "with": with.1, "not": [id(&who.0), id(&with.0)], "by": handle, "station": false, "text": "", "ms": long, "after": 0, "step": 40, "levels": [], "clip": inapp::in_line(&sound, TALK_RATE),
    }));
}

/// The same on a squadmate's PC, as the host sent it.
pub(super) fn arrived(app: &St, who: &str, v: &Value) {
    let s = app.radio.settings();
    if s.app.muted(v["by"].as_str().unwrap_or("")) {
        return;
    }
    if let Some((sound, rate)) = inapp::opened(v) {
        far(app, who, &crate::radio::tidy(v["with"].as_str().unwrap_or(""), 40), if rate == TALK_RATE { sound } else { crate::listen::to_16k(&sound, rate, 1) });
    }
}

/// Two others are heard far away. It never holds up a call or the station: it has its own way to the ears.
fn far(app: &St, who: &str, with: &str, sound: Vec<f32>) {
    let s = app.radio.settings().app;
    // In a call of their own the player hears only that.
    if !s.hear || s.far <= 0.0 || app.radio.private.now.lock().unwrap()["on"] == true {
        return;
    }
    let win = TALK_RATE as usize / 25;
    let levels: Vec<f64> = sound.chunks(win).map(|w| height((w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt() * 0.6)).collect();
    faces::show(app, who, &faces::known(app, who), json!({ "station": false, "far": true, "with": with, "text": "", "ms": seconds(&sound, TALK_RATE).as_millis() as u64, "after": 0, "step": 40, "levels": levels }));
    note(app, who, with, "far");
    changed(app);
    let k = (s.far * s.volume) as f32;
    let app = app.clone();
    tokio::spawn(async move {
        // The player keeps only two seconds waiting, so it goes there bit by bit.
        let bits: Vec<&[f32]> = sound.chunks(TALK_RATE as usize / 2).collect();
        let n = bits.len();
        for (i, b) in bits.into_iter().enumerate() {
            if app.radio.private.now.lock().unwrap()["on"] == true {
                break;
            }
            app.radio.private.play(Heard { sound: b.iter().map(|x| x * k).collect(), last: i + 1 == n });
            if i > 0 {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    });
}

impl Calls {
    fn play(&self, h: Heard) {
        let mut q = self.heard.lock().unwrap();
        q.push_back(h);
        // Nobody plays it (a browser without the program): it must not pile up.
        while q.len() > 100 {
            q.pop_front();
        }
        drop(q);
        self.news.notify_one();
    }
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
    *p.other.lock().unwrap() = (!last).then(std::time::Instant::now);
    let k = app.radio.settings().app.volume as f32;
    sound.iter_mut().for_each(|x| *x *= k);
    p.play(Heard { sound, last });
}

/// The player's own call as the host tells it. What changed is said to the player alone.
pub(super) fn follow(app: &St, line: &Value) {
    let line = if line["n"].is_u64() { json!({ "n": line["n"], "with": crate::radio::tidy(line["with"].as_str().unwrap_or(""), 40), "on": line["on"] == true, "yes": line["yes"] == true, "asks": line["asks"] == true }) } else { Value::Null };
    let was = std::mem::replace(&mut *app.radio.private.now.lock().unwrap(), line.clone());
    if was == line {
        return;
    }
    let name = |v: &Value| v["with"].as_str().unwrap_or("Somebody").to_owned();
    let same = was["n"] == line["n"];
    if (!same || line.is_null()) && was["n"].is_u64() {
        if app.radio.private.talk.lock().unwrap().take().is_some() {
            talking(app, json!({ "phase": "sent", "to": "call" }));
        }
        app.radio.private.saying.store(false, Ordering::SeqCst);
        app.radio.private.turn.fetch_add(1, Ordering::SeqCst);
        app.radio.private.mic.store(false, Ordering::SeqCst);
        *app.radio.private.ear.lock().unwrap() = Default::default();
        if was["on"] == true {
            app.hub.squad(&format!("The call with {} is over.", name(&was)));
        } else if was["yes"] == true {
            app.hub.squad(&format!("{} can't talk now.", name(&was)));
        }
    }
    let s = app.radio.settings();
    if line["n"].is_u64() && !same && line["yes"] != true {
        let how = if s.hails.coming.is_empty() { "Accept on the Squad page.".to_owned() } else { format!("Press {} to accept.", s.hails.coming.replace('+', " ")) };
        let how = if s.app.open_mic { format!("{how} That opens your microphone, for this call alone.") } else { how };
        let who = name(&line);
        app.hub.squad(&if line["asks"] == true { format!("{who} wants to talk with you directly. {how}") } else { format!("Command wants to connect you with {who}. {how}") });
    }
    if line["on"] == true && !(same && was["on"] == true) {
        let how = if s.app.open_mic { "Your microphone is open. Just talk.".to_owned() } else if s.talk_key.is_empty() { "Set a talk key on the Squad page to speak.".to_owned() } else { format!("Hold {} to talk.", s.talk_key.replace('+', " ")) };
        app.hub.squad(&format!("You're connected with {}. {how}", name(&line)));
        listen(app, line["n"].as_u64().unwrap_or(0));
        microphone(app, s.app.open_mic);
    }
}

/// Is the player in a call where both have accepted?
pub(super) fn talks(app: &App) -> bool {
    app.radio.private.now.lock().unwrap()["on"] == true
}

/// For the page: "open", "muted", or nothing outside a call.
pub(super) fn mic_is(app: &App) -> &'static str {
    match (talks(app), app.radio.private.mic.load(Ordering::SeqCst)) {
        (false, _) => "",
        (_, true) => "open",
        _ => "muted",
    }
}

/// The player opens or mutes their microphone in a call. The desktop app hears of it and does it.
pub(super) fn microphone(app: &App, on: bool) {
    let p = &app.radio.private;
    let on = on && talks(app);
    p.mic.store(on, Ordering::SeqCst);
    *p.gate.lock().unwrap() = Default::default();
    if on {
        app.hub.send("radio_call_mic", &json!({}));
    } else if talk_ends(app) {
        talking(app, json!({ "phase": "sent", "to": "call" }));
    }
    changed(app);
}

/// The player's character says a call or typed words into the call, and nobody else gets them.
pub(super) async fn says(app: &St, c: Sent) -> Result<(String, Duration), String> {
    let (sound, rate) = sound_of(app, &c).await?;
    let n = { let l = app.radio.private.now.lock().unwrap(); if l["on"] != true { return Err("The call is over.".into()) } l["n"].as_u64().unwrap_or(0) };
    // The effects are in it already.
    let mut mouth = live::Mouth::new(false).ok_or("That voice can't be sent.")?;
    let turn = app.radio.private.turn.fetch_add(1, Ordering::SeqCst) + 1;
    app.radio.private.talk.lock().unwrap().take();
    app.radio.private.saying.store(true, Ordering::SeqCst);
    let out = line_out(app, n);
    let long = seconds(&sound, rate);
    play_here(app, &sound, rate, Duration::ZERO);
    face(app, &c, false, &sound, rate, Duration::ZERO, false);
    note(app, &c.callsign, &c.text, "call");
    changed(app);
    let app = app.clone();
    tokio::spawn(async move {
        // As fast as somebody speaks: the other keeps only two seconds waiting.
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        for p in sound.chunks((rate as usize / 5).max(1)) {
            tick.tick().await;
            if app.radio.private.turn.load(Ordering::SeqCst) != turn {
                break;
            }
            if let Some(b) = mouth.speak(p, rate, false) {
                let _ = out.send(b);
            }
        }
        if let Some(b) = mouth.speak(&[], rate, true) {
            let _ = out.send(b);
        }
        if app.radio.private.turn.load(Ordering::SeqCst) == turn {
            *app.radio.private.gate.lock().unwrap() = Default::default();
            app.radio.private.saying.store(false, Ordering::SeqCst);
        }
    });
    Ok((c.text, long))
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

/// The key for direct calls: accepts one, hangs up, or asks the one who comes, or whom the player comes to.
pub(super) async fn direct(app: &St) -> Result<(), String> {
    let l = app.radio.private.now.lock().unwrap().clone();
    if l["n"].is_u64() {
        return hails::act(app, json!({ "do": "line", "n": l["n"], "yes": l["yes"] != true })).await;
    }
    let (me, to) = command::partner(app).ok_or("Nobody to talk with directly yet. Somebody has to ask for support and somebody has to come.")?;
    hails::act(app, json!({ "do": "connect", "a": me, "b": to })).await
}

/// The talk key went down: in a call, what comes now goes to the other alone, and no message is made of it.
pub(super) fn talk_begins(app: &St) {
    let n = { let l = app.radio.private.now.lock().unwrap(); if l["on"] != true { return } l["n"].as_u64().unwrap_or(0) };
    let s = app.radio.settings();
    let Some(mouth) = live::Mouth::new(s.effect) else { return };
    app.radio.private.turn.fetch_add(1, Ordering::SeqCst);
    app.radio.private.saying.store(false, Ordering::SeqCst);
    let out = line_out(app, n);
    *app.radio.private.talk.lock().unwrap() = Some(Talk { mouth, out });
}

/// Takes pieces of the player's voice to the other one, for as long as somebody puts some in.
fn line_out(app: &St, n: u64) -> tokio::sync::mpsc::UnboundedSender<Vec<u8>> {
    let (out, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let Some(l) = (match weak.upgrade() { Some(a) => Some(link(&a).await), None => None }) else { return };
        let mut lost = 0;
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
            lost = if ok { 0 } else { lost + 1 };
            if lost > 0 {
                println!("[radio] a piece of a call didn't get through");
            }
            // Once, not for every piece.
            if lost == 3 {
                app.hub.squad("Your voice doesn't get through right now.");
            }
        }
    });
    out
}

pub(super) fn talk_goes_on(app: &App, sound: &[f32], rate: u32) {
    if let Some(t) = &mut *app.radio.private.talk.lock().unwrap() {
        if let Some(b) = t.mouth.speak(sound, rate, false) {
            let _ = t.out.send(b);
        }
    }
}

/// A piece of the open microphone during a call.
fn open_mic(app: &St, sound: &[f32], rate: u32, mic: &str) {
    let p = &app.radio.private;
    if p.saying.load(Ordering::SeqCst) {
        return;
    }
    let echo = p.other.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(1));
    let step = p.gate.lock().unwrap().hear(sound, rate, echo);
    let level = |s: &[f32]| app.hub.send("radio_talk", &json!({ "phase": "level", "level": height((s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()) }));
    match step {
        live::Step::Silent => {}
        live::Step::Begin(all) => {
            talk_begins(app);
            talking(app, json!({ "phase": "open", "mic": mic }));
            talk_goes_on(app, &all, rate);
            level(sound);
        }
        live::Step::On => {
            talk_goes_on(app, sound, rate);
            level(sound);
        }
        live::Step::End => {
            talk_ends(app);
            talking(app, json!({ "phase": "sent", "to": "call" }));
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
    /// The player is in a direct call.
    pub fn radio_in_call(&self) -> bool {
        talks(&self.app)
    }

    /// A direct call is on, and its microphone isn't muted.
    pub fn radio_call_open(&self) -> bool {
        mic_is(&self.app) == "open"
    }

    /// What the open microphone hears during a call. Only a voice in it goes to the other one.
    pub fn radio_call_hears(&self, sound: &[f32], rate: u32, mic: &str) {
        if self.radio_call_open() {
            open_mic(&self.app, sound, rate, mic);
        }
    }

    /// The microphone of a call can't be used: it is muted, and the player knows why.
    pub fn radio_call_deaf(&self, why: &str) {
        microphone(&self.app, false);
        talking(&self.app, json!({ "phase": "error", "why": why }));
        self.app.hub.squad(why);
    }

    /// The other's voice, for when the quick way to the ears doesn't work: it comes like any other call, a little later.
    pub fn radio_call_slowly(&self, sound: &[f32]) {
        play_here(&self.app, sound, TALK_RATE, Duration::ZERO);
    }

    /// The next piece of the other's voice in a private call, or of two others far away. Waits for it.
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
