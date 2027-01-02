//! Radio calls (radio.rs) on the page, by hotkey, and from squadmates. Only landing.rs reads the game, for this player alone.

use std::{
    collections::{HashMap, VecDeque},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

pub(super) mod asked;
pub(super) mod command;
pub(super) mod faces;
pub(super) mod hails;
pub(super) mod position;
pub(super) mod inapp;
pub(super) mod landing;
mod listening;
pub(super) mod news;
mod pasted;
pub(super) mod testrun;
pub(super) mod private;

use super::*;
use crate::{
    discord_voice::{clean_key, Bot, Rest},
    expressive::{self, Engine},
    radiofx::TALK_RATE,
    radio::{Call, Out, Sent, Settings, Words},
};

/// Calls waiting to be spoken. More would be spoken long after they mattered.
const WAITING: usize = 4;
const GAP: Duration = Duration::from_millis(600);
/// While the player sets a key, no key sends anything: at most this long.
const HOLD_MS: i64 = 20_000;
const SEEN: usize = 20;
/// A call can't wait longer for the expressive voice. The line is still finished for the next time.
const ACT_WAIT: Duration = Duration::from_secs(8);
const ACT_LONGEST: Duration = Duration::from_secs(120);
/// Expressive lines kept in memory.
const ACTED: usize = 80;
/// Between a call and the station's answer.
const BREATH: Duration = Duration::from_millis(900);
/// The page looked this recently: the desktop app keeps the lists of sound devices fresh for it.
const LOOKED_MS: i64 = 15_000;

pub(super) struct Radio {
    set: std::sync::Mutex<Settings>,
    dir: PathBuf,
    /// The bot's key: encrypted on disk where the system can do that (secret.rs), else until the app closes.
    key: std::sync::Mutex<Option<String>>,
    bot: Mutex<Option<Bot>>,
    waiting: Arc<AtomicUsize>,
    /// Voices from the squad that wait to be played here.
    coming: Arc<AtomicUsize>,
    /// One at a time: two calls never talk over each other.
    turn: Arc<Mutex<()>>,
    /// What was said last, by call ("3") and by answer ("answer 3").
    last: std::sync::Mutex<HashMap<String, String>>,
    pressed: std::sync::Mutex<Option<std::time::Instant>>,
    hold: std::sync::Mutex<i64>,
    seen: std::sync::Mutex<VecDeque<Value>>,
    /// Sound for the desktop app to play here.
    sounds: std::sync::Mutex<VecDeque<Vec<u8>>>,
    /// Calls for the desktop app to say over the player's microphone.
    over_mic: std::sync::Mutex<VecDeque<OverMic>>,
    /// What the desktop app says about the microphone and the cable; nothing in a browser.
    mic: std::sync::Mutex<Value>,
    looked: std::sync::Mutex<i64>,
    /// What becomes of the player's own voice right now, for the page.
    talking: std::sync::Mutex<Value>,
    /// Calls said lately, so that a listening station knows them when it hears them.
    calls: std::sync::Mutex<VecDeque<(std::time::Instant, String)>>,
    /// People in the channel who asked the station not to listen to them, by Discord's number. Until the app closes.
    unheard: std::sync::Mutex<std::collections::HashSet<u64>>,
    ears: std::sync::Mutex<Value>,
    /// Whose sound comes and what became of it, for the page. Only in memory, and gone when the bot leaves.
    hearing: std::sync::Mutex<listening::Hearing>,
    /// The bot takes coordinates from its channel's chat.
    chat: std::sync::Mutex<Option<crate::discord_voice::Chat>>,
    /// The player switched the heard words on or off.
    words: Arc<tokio::sync::Notify>,
    /// Lines from the expressive voice, a few of them kept, and how it is doing.
    acted: std::sync::Mutex<VecDeque<(String, Sound)>>,
    acting: AtomicBool,
    engine: std::sync::Mutex<Value>,
    samples: std::sync::Mutex<HashMap<String, Arc<Vec<u8>>>>,
    writing: AtomicBool,
    /// How the others in the squad session look, and the way to their overlays if this player hosts it.
    squad_looks: std::sync::Mutex<Vec<(String, crate::radio::Look)>>,
    squad_voice: std::sync::Mutex<crate::squad::HostVoice>,
    /// Calls for support, and the marks of those the player is on the way to.
    hails: hails::Hails,
    position: position::Position,
    asked: asked::Asked,
    /// What the player says goes to the station alone, until they change it or close the app.
    only: AtomicBool,
    /// A squad session is open (in_squad).
    in_squad: AtomicBool,
    /// The station the player is at.
    place: landing::Place,
    /// The talk button on the page is held down.
    mouth: AtomicBool,
    /// The last key the desktop app saw, what it is for, and why that didn't work. For the page only, never kept.
    saw: std::sync::Mutex<Value>,
    testrun: testrun::Test,
    private: private::Calls,
    pub(super) marks: hail_place::Marks,
    /// Another address than Discord's, for tests.
    pub(super) test: std::sync::Mutex<Option<(String, String)>>,
}

/// One channel and its rate.
type Sound = (Vec<f32>, u32);

/// A call on its way into the virtual cable: one channel, its rate, and how loud.
pub struct OverMic {
    pub sound: Vec<f32>,
    pub rate: u32,
    pub level: f32,
}

impl Radio {
    pub(super) fn load(dir: &std::path::Path) -> Self {
        let read = |p: PathBuf| std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<Settings>(&b).ok());
        let set = read(dir.join("radio.json")).and_then(|s| s.cleaned().ok()).unwrap_or_default();
        Self {
            set: std::sync::Mutex::new(set),
            dir: dir.to_owned(),
            key: Default::default(),
            bot: Mutex::new(None),
            waiting: Default::default(),
            coming: Default::default(),
            turn: Default::default(),
            last: Default::default(),
            pressed: Default::default(),
            hold: Default::default(),
            seen: Default::default(),
            sounds: Default::default(),
            over_mic: Default::default(),
            mic: Default::default(),
            looked: Default::default(),
            talking: Default::default(),
            calls: Default::default(),
            unheard: Default::default(),
            ears: Default::default(),
            hearing: Default::default(),
            chat: Default::default(),
            words: Default::default(),
            acted: Default::default(),
            acting: AtomicBool::new(false),
            engine: Default::default(),
            samples: Default::default(),
            writing: AtomicBool::new(false),
            squad_looks: Default::default(),
            squad_voice: Default::default(),
            hails: Default::default(),
            position: position::Position::load(dir),
            asked: Default::default(),
            only: Default::default(),
            in_squad: Default::default(),
            place: Default::default(),
            mouth: Default::default(),
            saw: Default::default(),
            testrun: Default::default(),
            private: Default::default(),
            marks: Default::default(),
            test: Default::default(),
        }
    }

    fn settings(&self) -> Settings {
        self.set.lock().unwrap().clone()
    }

    fn key_file(&self) -> PathBuf {
        self.dir.join("discord-bot.bin")
    }

    /// The bot's key, read from its file at the first need.
    async fn bot_key(&self) -> Option<String> {
        if let Some(k) = self.key.lock().unwrap().clone() {
            return Some(k);
        }
        let f = self.key_file();
        let k = tokio::task::spawn_blocking(move || crate::secret::load(&f)).await.ok().flatten();
        *self.key.lock().unwrap() = k.clone();
        k
    }

    fn rest(&self) -> Result<Rest, String> {
        Rest::new(self.test.lock().unwrap().as_ref().map(|t| t.0.as_str()))
    }

    /// The call whose key this is; the one with the most keys held wins.
    pub(super) fn key(&self, now: i64, hit: impl Fn(&str) -> bool) -> Option<u32> {
        if now < *self.hold.lock().unwrap() {
            return None;
        }
        let s = self.set.lock().unwrap();
        s.calls.iter().filter(|c| !c.key.is_empty() && hit(&c.key)).max_by_key(|c| c.key.matches('+').count()).map(|c| c.id)
    }

    pub(super) fn sound(&self) -> Option<Vec<u8>> {
        self.sounds.lock().unwrap().pop_front()
    }

    pub(super) fn callsign(&self) -> String {
        self.set.lock().unwrap().callsign.clone()
    }

    pub(super) fn card_key(&self) -> String {
        self.set.lock().unwrap().card_key.clone()
    }

    pub(super) async fn stop(&self) {
        if let Some(b) = self.bot.lock().await.take() {
            b.leave().await;
        }
    }
}

/// Hosting or joining a squad: a player who still has the setting to try it alone would talk to nobody. From here the
/// squad hears them in VerseLink. They can pick another way, also the old one, on Squad and setup.
pub(super) fn in_a_squad(app: &App) {
    let mut s = app.radio.settings();
    if s.out == Out::Me {
        // Their own bot is in a channel already: then both.
        s.out = if app.radio.bot.try_lock().is_ok_and(|b| b.is_none()) { Out::App } else { Out::Both };
        match save(app, s) {
            Ok(()) => app.hub.say("Your squad hears your calls and your voice in VerseLink now.", "voice"),
            Err(e) => eprintln!("[radio] {e}"),
        }
        app.hub.send("radio", &json!({}));
    }
}

fn save(app: &App, s: Settings) -> Result<(), String> {
    let s = s.cleaned()?;
    let keys: Vec<(&str, &str)> = s.calls.iter().map(|c| (c.name.as_str(), c.key.as_str())).chain([("Your own voice", s.talk_key.as_str()), ("In ship / on foot", s.places.key.as_str()), ("On my way", s.hails.coming.as_str()), ("Hold on", s.hails.hold.as_str()), ("Can't come", s.hails.no.as_str()), ("Direct call", s.hails.direct.as_str()), ("Count a kill", s.kill_key.as_str()), ("Landing request", s.landing.key.as_str()), ("Send the roleplay card", s.card_key.as_str())]).filter(|k| !k.1.is_empty()).collect();
    for (i, (_, key)) in keys.iter().enumerate() {
        if !marks::usable(key) {
            return Err(format!("{key} would get in the way of typing or flying. Use an F key, a number pad key, or one with Ctrl, Alt or Shift."));
        }
        if let Some((name, _)) = keys[..i].iter().find(|o| marks::clash(o.1, key)) {
            return Err(format!("{key} is already the key for “{name}”."));
        }
        if let Some(what) = taken(app, key) {
            return Err(format!("{key} is already the key for {what}."));
        }
    }
    let _ = std::fs::create_dir_all(&app.radio.dir);
    std::fs::write(app.radio.dir.join("radio.json"), serde_json::to_vec_pretty(&s).unwrap_or_default()).map_err(|e| format!("Couldn't save: {e}"))?;
    *app.radio.set.lock().unwrap() = s;
    Ok(())
}

/// A key was pressed for a kill of the player's. `alone`: it does nothing else, so the player hears that it counted.
fn killed(app: &St, alone: bool) {
    let s = app.hub.settings.read().unwrap().clone();
    let lim = &s.alerts.limits;
    let k = app.hub.kills.lock().unwrap().pressed(app.hub.clock(), lim.ms("kill_gap"), lim.ms("kill_chain"));
    if let crate::kills::Heard::Kill { n, row, total } = k {
        if alone { cheer(app, &s, n, row, total) } else { drop(app.hub.killed(row)) }
    }
}

/// A squad session is open, hosted or joined. While somebody works on it, the last answer counts.
pub(super) fn in_squad(app: &App) -> bool {
    if let Ok(s) = app.squad.try_lock() {
        app.radio.in_squad.store(!matches!(*s, Squad::None), Ordering::SeqCst);
    }
    app.radio.in_squad.load(Ordering::SeqCst)
}

/// The station can tell this player something in its own voice.
pub(super) fn speaks(app: &App) -> bool {
    voices(app)
}

/// The squad's own use of a key, for the pages where other keys are set.
pub(super) fn uses(app: &App, key: &str) -> Option<String> {
    uses_radio(app, key).or_else(|| scenes::uses(app, key))
}

fn uses_radio(app: &App, key: &str) -> Option<String> {
    let s = app.radio.settings();
    let own = [("your own voice", s.talk_key.as_str()), ("in ship or on foot", &s.places.key), ("“On my way”", &s.hails.coming), ("“Hold on”", &s.hails.hold), ("“Can't come”", &s.hails.no), ("direct calls", &s.hails.direct), ("counting a kill", &s.kill_key), ("the landing request", &s.landing.key), ("sending the roleplay card", &s.card_key)];
    own.into_iter().map(|(n, k)| (n.to_owned(), k)).chain(s.calls.iter().map(|c| (format!("the squad call “{}”", c.name), c.key.as_str()))).filter(|(_, k)| !k.is_empty() && marks::clash(k, key)).map(|x| x.0).collect::<Vec<_>>().into_iter().next()
}

/// What else in VerseLink a key does.
fn taken(app: &App, key: &str) -> Option<String> {
    taken_besides(app, key).or_else(|| scenes::uses(app, key))
}

/// What a key does already, for a scene that wants it.
pub(super) fn key_for(app: &App, key: &str) -> Option<String> {
    uses_radio(app, key).or_else(|| taken_besides(app, key))
}

fn taken_besides(app: &App, key: &str) -> Option<String> {
    let same = |k: &str| !k.is_empty() && marks::clash(k, key);
    if same(&app.hub.settings.read().unwrap().voice_key) {
        return Some("push-to-talk".into());
    }
    if same(&app.replay_key.lock().unwrap()) {
        return Some("your video recorder".into());
    }
    if same(app.ingame.lock().unwrap()["hotkey"].as_str().unwrap_or("")) {
        return Some("moving the overlays".into());
    }
    app.marks.uses(key).map(|p| format!("the mark “{p}”"))
}

/// Tells the pages that something changed.
fn changed(app: &App) {
    app.hub.send("radio", &json!({}));
}

fn note(app: &App, who: &str, text: &str, how: &str) {
    note_via(app, who, text, how, None);
}

/// `via`: who on Discord the station speaks for.
fn note_via(app: &App, who: &str, text: &str, how: &str, via: Option<&str>) {
    let mut s = app.radio.seen.lock().unwrap();
    s.push_front(json!({ "who": who, "text": text, "how": how, "via": via, "atMs": wall_ms() }));
    s.truncate(SEEN);
    drop(s);
    // What others say may bring up a scene's card. Not the player's own words.
    if !["me", "mic", "voice me", "voice only", "far", "call"].contains(&how) {
        scenes::heard(app, who, text);
    }
}

/// The voices are on this PC. Not `Voice::ready`: that waits while a line is being made.
fn voices(app: &App) -> bool {
    app.voice.installed() && crate::voice::runtime_path().is_some()
}

fn engine_is(app: &App, v: Value) {
    let mut e = app.radio.engine.lock().unwrap();
    if *e != v {
        *e = v;
        drop(e);
        changed(app);
    }
}

/// The line from the player's own voice server. If that takes longer than `wait` it goes on by
/// itself, one line at a time, so that the next press of the same line finds it ready.
async fn acted(app: &St, c: &Sent, wait: Duration) -> Result<Sound, String> {
    let v = app.radio.settings().voicing;
    let style = c.style();
    let text = if c.tagged.is_empty() { c.text.clone() } else { c.tagged.clone() };
    let id = format!("{:?}|{}|{}|{:.2}|{}|{text}", v.engine, v.url, c.voice, c.speed, style.instruct_prompt);
    let find = |app: &App| app.radio.acted.lock().unwrap().iter().find(|(k, _)| *k == id).map(|(_, s)| s.clone());
    if let Some(s) = find(app) {
        return Ok(s);
    }
    if app.radio.acting.swap(true, Ordering::SeqCst) {
        return Err("The voice server is still busy with another line.".into());
    }
    let (me, c, id2) = (app.clone(), c.clone(), id.clone());
    let work = tokio::spawn(async move {
        let t = std::time::Instant::now();
        let r = async {
            // CosyVoice 3 speaks like a sample it hears: a sentence from the chosen Kokoro voice, so no real person's.
            let mut sample = Vec::new();
            if v.engine == Engine::CosyVoice3 {
                let have = me.radio.samples.lock().unwrap().get(&c.voice).cloned();
                let s = match have {
                    Some(s) => s,
                    None => {
                        let (k, voice) = (me.voice.clone(), c.voice.clone());
                        let s = tokio::task::spawn_blocking(move || k.render(expressive::SAMPLE, &voice, 1.0)).await.map_err(|_| "The voice stopped.".to_owned())??;
                        me.radio.samples.lock().unwrap().insert(c.voice.clone(), s.clone());
                        s
                    }
                };
                sample = s.as_ref().clone();
            }
            expressive::render(&v, &text, &style, &c.voice, c.speed, sample, ACT_LONGEST).await
        }
        .await;
        me.radio.acting.store(false, Ordering::SeqCst);
        match &r {
            Ok(s) => {
                let mut a = me.radio.acted.lock().unwrap();
                a.push_back((id2, s.clone()));
                while a.len() > ACTED {
                    a.pop_front();
                }
                drop(a);
                engine_is(&me, json!({ "phase": "on", "error": "", "seconds": (t.elapsed().as_secs_f64() * 10.0).round() / 10.0 }));
            }
            Err(e) => engine_is(&me, json!({ "phase": "error", "error": e, "seconds": 0 })),
        }
        r
    });
    match tokio::time::timeout(wait, work).await {
        Ok(r) => r.map_err(|_| "The voice server's line was lost.".to_owned())?,
        Err(_) => Err("The voice server needs longer for this line.".into()),
    }
}

/// Text to sound, with the engine the player chose. Whatever goes wrong there, Kokoro says it.
async fn sound_of(app: &St, c: &Sent) -> Result<Sound, String> {
    if voices(app) && app.radio.settings().voicing.engine != Engine::Kokoro {
        match acted(app, c, ACT_WAIT).await {
            Ok((s, rate)) => return Ok((if c.effect { crate::radiofx::radio_sound(&s, rate, &c.fx) } else { s }, rate)),
            Err(e) => println!("[radio] Kokoro speaks instead: {e}"),
        }
    }
    plain_sound(app, c).await
}

/// Text to sound with Kokoro.
async fn plain_sound(app: &St, c: &Sent) -> Result<Sound, String> {
    if !voices(app) {
        return Err("The neural voices aren't on this PC yet. Download them on the Copilot page first.".into());
    }
    let (voice, c) = (app.voice.clone(), c.clone());
    tokio::task::spawn_blocking(move || {
        crate::hostcost::work(crate::hostcost::Job::Speak, || {
            let wav = voice.render(&c.text, &c.voice, c.speed)?;
            let (s, rate) = crate::radio::samples(&wav);
            Ok((if c.effect { crate::radiofx::radio_sound(&s, rate, &c.fx) } else { s }, rate))
        })
    })
    .await
    .map_err(|_| "The voice stopped.".to_owned())?
}

/// Plays a call on this PC, for the player alone. `after`: a pause before it.
fn play_here(app: &App, sound: &[f32], rate: u32, after: Duration) {
    let mut all = vec![0.0; (after.as_secs_f64() * rate as f64) as usize];
    all.extend_from_slice(sound);
    {
        let mut q = app.radio.sounds.lock().unwrap();
        q.push_back(scdash_tts::wav(&all, rate));
        while q.len() > WAITING * 2 {
            q.pop_front();
        }
    }
    app.hub.send("radio_play", &json!({}));
}

/// Tells the overlay on this PC that this is heard now (after a pause), so that a face can say it.
/// `aloud`: it is heard in the voice channel, so squadmates' overlays show it too.
fn face(app: &App, c: &Sent, station: bool, sound: &[f32], rate: u32, after: Duration, aloud: bool) -> Value {
    face_via(app, c, station, sound, rate, after, aloud, None)
}

#[allow(clippy::too_many_arguments)]
fn face_via(app: &App, c: &Sent, station: bool, sound: &[f32], rate: u32, after: Duration, aloud: bool, via: Option<&str>) -> Value {
    const STEP: usize = 40;
    // Loudspeakers may bring it back into the microphone that listens for kills.
    if !c.text.is_empty() {
        app.hub.kills.lock().unwrap().speaking(&c.text, app.hub.clock() + after.as_millis() as i64, seconds(sound, rate).as_millis() as i64);
    }
    let win = (rate as usize * STEP / 1000).max(1);
    let loud: Vec<f32> = sound.chunks(win).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    // The mouth follows the words, not the hum behind them.
    let mut l = loud.clone();
    l.sort_by(f32::total_cmp);
    let (floor, peak) = (l.get(l.len() / 6).copied().unwrap_or(0.0), l.last().copied().unwrap_or(0.0));
    let levels: Vec<f64> = loud.iter().map(|x| (((x - floor) / (peak - floor).max(0.03)).clamp(0.0, 1.0) as f64 * 100.0).round() / 100.0).collect();
    let mut v = json!({
        "station": station, "text": c.text, "ms": seconds(sound, rate).as_millis() as u64, "after": after.as_millis() as u64, "step": STEP, "levels": levels,
    });
    if let Some(n) = via {
        v["via"] = json!(n);
    }
    if aloud {
        let mut v = v.clone();
        inapp::with_bot(app, &mut v, sound, rate);
        faces::tell(app, &c.callsign, &c.look, v);
    }
    faces::show(app, &c.callsign, &c.look, v.clone());
    v
}

fn seconds(sound: &[f32], rate: u32) -> Duration {
    Duration::from_secs_f64(sound.len() as f64 / rate.max(1) as f64)
}

/// What the station says to a call, if there is a station. One answer, and only to a call.
/// `hail`: it says more in a moment, to everybody, so this is as short as it gets.
fn answer(app: &App, s: &Settings, c: &Call, who: &str, hail: bool) -> Option<Sent> {
    if hail && c.reply == Words::Ready {
        let line = if ["support", "medic"].contains(&c.kind.as_str()) { "I hear you." } else { "Copy." };
        return s.answer(&Call { reply: Words::Own, replies: vec![line.into()], ..c.clone() }, who, None);
    }
    let k = if c.id == 0 { format!("answer {}", c.kind) } else { format!("answer {}", c.id) };
    let last = app.radio.last.lock().unwrap().get(&k).cloned();
    let a = s.answer(c, who, last.as_deref())?;
    // Only the line itself, without who calls whom.
    if let Some(l) = s.answers(c).into_iter().find(|l| a.tagged.ends_with(l.as_str())) {
        app.radio.last.lock().unwrap().insert(k, l);
    }
    Some(a)
}

/// The player's own microphone works through the cable now.
fn mic_on(app: &App) -> Result<(), String> {
    let m = app.radio.mic.lock().unwrap();
    match m["phase"].as_str() {
        Some("on") => Ok(()),
        Some("error") => Err(m["error"].as_str().unwrap_or("The virtual microphone doesn't work.").to_owned()),
        Some(_) => Err("Your virtual microphone is off. Switch it on first.".into()),
        None => Err("The virtual microphone needs the VerseLink program on Windows.".into()),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// The bot says the call.
    Bot,
    /// The player's own microphone says it.
    Mic,
    /// It was said already, on a squadmate's own microphone.
    Said,
}

/// One call and the station's answer to it, after those before them. Comes back once they are in the queue.
async fn speak(app: &St, c: Sent, way: Way, reply: Option<Sent>) -> Result<(), String> {
    let c = c.checked()?;
    let bot = app.radio.bot.lock().await.as_ref().is_some_and(Bot::on);
    if way == Way::Mic {
        mic_on(app)?;
    } else if !bot {
        return Err("The bot isn't in a voice channel.".into());
    }
    // Only the bot speaks for the station: an answer never comes out of the player's own microphone.
    let reply = reply.filter(|_| bot);
    if !voices(app) {
        return Err("The neural voices aren't on this PC yet. Download them on the Copilot page first.".into());
    }
    // The host's bot answers what a squadmate says over their own microphone.
    let host = match &*app.squad.lock().await {
        Squad::Member(m) if way == Way::Mic && app.radio.bot.lock().await.is_none() && m.view().0.is_some_and(|s| s.station) => Some(m.radio_link()),
        _ => None,
    };
    if app.radio.waiting.fetch_add(1, Ordering::SeqCst) >= WAITING {
        app.radio.waiting.fetch_sub(1, Ordering::SeqCst);
        return Err("The radio is busy. Try again in a moment.".into());
    }
    // The bot doesn't hear itself: only a call over somebody's microphone comes back to it.
    if way != Way::Bot {
        let mut l = app.radio.calls.lock().unwrap();
        l.push_front((std::time::Instant::now(), c.text.clone()));
        l.truncate(WAITING * 2);
    }
    if way != Way::Said {
        note(app, &c.callsign, &c.text, if way == Way::Mic { "mic" } else { "squad" });
        changed(app);
    }
    let app = app.clone();
    tokio::spawn(async move {
        let turn = app.radio.turn.clone();
        let mine = turn.lock().await;
        if let Err(e) = say_both(&app, &c, way, reply).await {
            println!("[radio] {e}");
            app.hub.squad(&e);
        }
        app.radio.waiting.fetch_sub(1, Ordering::SeqCst);
        drop(mine);
        if let Some(l) = host {
            if let Err(e) = l.send(&Sent { said: true, look: Default::default(), ..c }).await {
                println!("[radio] no answer from the host's station: {e}");
            }
        }
    });
    Ok(())
}

async fn say_both(app: &St, c: &Sent, way: Way, reply: Option<Sent>) -> Result<(), String> {
    if way != Way::Said {
        let (sound, rate) = sound_of(app, c).await?;
        let long = seconds(&sound, rate);
        if way == Way::Mic {
            let m = app.radio.settings().mic;
            mic_on(app)?;
            if m.hear {
                play_here(app, &sound, rate, Duration::ZERO);
            }
            face(app, c, false, &sound, rate, Duration::ZERO, true);
            app.radio.over_mic.lock().unwrap().push_back(OverMic { sound, rate, level: m.level as f32 });
        } else if app.radio.bot.lock().await.as_ref().is_some_and(|b| b.play(sound.clone(), rate)) {
            inapp::also_here(app, &sound, rate);
            face(app, c, false, &sound, rate, Duration::ZERO, true);
        } else {
            println!("[radio] the bot left before a call was spoken");
            return Ok(());
        }
        // The answer is made while the call is heard.
        let (made, _) = tokio::join!(
            async {
                match &reply {
                    Some(r) => Some(sound_of(app, r).await),
                    None => None,
                }
            },
            tokio::time::sleep(long + Duration::from_millis(350))
        );
        return match (reply, made) {
            (Some(r), Some(made)) => say_answer(app, &r, made?).await,
            _ => Ok(()),
        };
    }
    match reply {
        Some(r) => say_answer(app, &r, sound_of(app, &r).await?).await,
        None => Ok(()),
    }
}

/// The station answers in the channel, through the bot. Without the bot there it stays silent.
async fn say_answer(app: &St, r: &Sent, (sound, rate): (Vec<f32>, u32)) -> Result<(), String> {
    tokio::time::sleep(BREATH - Duration::from_millis(350)).await;
    let long = seconds(&sound, rate);
    if app.radio.bot.lock().await.as_ref().is_some_and(|b| b.play(sound.clone(), rate)) {
        inapp::also_here(app, &sound, rate);
        face(app, r, true, &sound, rate, Duration::ZERO, true);
        note(app, &r.callsign, &r.text, "answer");
        changed(app);
        tokio::time::sleep(long + Duration::from_millis(350)).await;
    }
    Ok(())
}

/// Says this in the station's voice, and comes back when it is over.
async fn station_says(app: &St, text: &str, how: &str) -> Result<(), String> {
    station_says_for(app, text, how, None).await
}

/// `via`: it is about what this person said on Discord, and the squad sees that.
async fn station_says_for(app: &St, text: &str, how: &str, via: Option<&str>) -> Result<(), String> {
    let s = app.radio.settings();
    let c = Sent { callsign: s.station.name.clone(), text: crate::radio::tidy(text, 400), voice: s.station.voice.clone(), speed: 1.0, effect: s.effect, fx: s.places.station(), ..Default::default() };
    let turn = app.radio.turn.clone();
    let _mine = turn.lock().await;
    // What people must know comes in the voice that never garbles it.
    let (sound, rate) = if how == "notice" { plain_sound(app, &c).await? } else { sound_of(app, &c).await? };
    let long = seconds(&sound, rate);
    if how != "notice" && inapp::open(app).await {
        inapp::station_line(app, c, sound, rate, how).await;
        return Ok(());
    }
    if !app.radio.bot.lock().await.as_ref().is_some_and(|b| b.play(sound.clone(), rate)) {
        return Err("The bot isn't in a voice channel.".into());
    }
    asked::spoke(app);
    // The squad heard the call itself: this is only for the people in the channel.
    if how == "discord" {
        note(app, &c.callsign, &c.text, how);
        changed(app);
        tokio::time::sleep(long + Duration::from_millis(350)).await;
        return Ok(());
    }
    let v = face_via(app, &c, true, &sound, rate, Duration::ZERO, false, via);
    // Squadmates hear it in the channel. What somebody there said is never written on their screens.
    let mut told = json!({ "station": true, "text": "", "ms": v["ms"], "after": 0, "step": v["step"], "levels": v["levels"] });
    // What it says about the channel itself is only for the people in it.
    if how != "notice" {
        inapp::also_here(app, &sound, rate);
        inapp::with_bot(app, &mut told, &sound, rate);
    }
    if let Some(n) = via {
        told["via"] = json!(n);
    }
    faces::tell(app, &c.callsign, &c.look, told);
    note_via(app, &c.callsign, &c.text, how, via);
    changed(&app);
    tokio::time::sleep(long + Duration::from_millis(350)).await;
    Ok(())
}

/// The station speaks to the player: in the channel if a bot is there, to the squad if they talk in VerseLink, else on this PC only.
async fn station_to_player(app: &St, text: &str) -> Result<(), String> {
    let out = app.radio.settings().out;
    if out != Out::Me && app.radio.bot.lock().await.as_ref().is_some_and(Bot::on) || out.in_app() && inapp::open(app).await {
        return station_says(app, text, "answer").await;
    }
    let s = app.radio.settings();
    let c = Sent { callsign: landing::own_station(app).name.clone(), text: crate::radio::tidy(text, 400), voice: s.station.voice.clone(), speed: 1.0, effect: s.effect, fx: s.places.station(), ..Default::default() };
    let (sound, rate) = sound_of(app, &c).await?;
    play_here(app, &sound, rate, Duration::ZERO);
    asked::spoke(app);
    face(app, &c, true, &sound, rate, Duration::ZERO, false);
    note(app, &c.callsign, &c.text, "answer");
    changed(app);
    Ok(())
}

/// The call with this number, and the line a press of it says now.
fn next(app: &App, s: &Settings, id: u32) -> Result<(Call, Sent), String> {
    let c = s.calls.iter().find(|c| c.id == id).ok_or("That call is gone.")?;
    let k = id.to_string();
    let last = app.radio.last.lock().unwrap().get(&k).cloned();
    let line = s.pick(c, last.as_deref())?;
    app.radio.last.lock().unwrap().insert(k, line.clone());
    let sent = s.sent(c, &line)?;
    Ok((c.clone(), sent))
}

async fn hear(app: &St, id: u32) -> Result<Vec<u8>, String> {
    let c = next(app, &app.radio.settings(), id)?.1;
    // Nobody waits for this one but the player: time enough for a slow voice server.
    if voices(app) && app.radio.settings().voicing.engine != Engine::Kokoro {
        let _ = acted(app, &c, ACT_LONGEST).await;
    }
    let (sound, rate) = sound_of(app, &c).await?;
    Ok(scdash_tts::wav(&sound, rate))
}

/// The player pressed a call's key or button: exactly one line, said once.
pub(super) async fn press(app: &St, id: u32) -> Result<String, String> {
    // Counted even if the call can't go out now: two quick presses are two kills.
    if app.radio.settings().calls.iter().any(|c| c.id == id && c.counts()) {
        killed(app, false);
    }
    may_press(app)?;
    let s = app.radio.settings();
    let (call, out) = next(app, &s, id)?;
    // Asking for support, or answering: the station answers as always, and then passes that on.
    let line = app.radio.last.lock().unwrap().get(&id.to_string()).map(|l| crate::expressive::strip(l)).unwrap_or_default();
    go(app, &s, call, out, line).await.map(|r| r.0)
}

/// Not two at once.
pub(super) fn may_press(app: &App) -> Result<(), String> {
    let mut p = app.radio.pressed.lock().unwrap();
    if p.is_some_and(|t| t.elapsed() < GAP) {
        return Err("One call at a time.".into());
    }
    *p = Some(std::time::Instant::now());
    Ok(())
}

/// The squad hears what the player's character says now.
pub(super) async fn reaches_squad(app: &App) -> bool {
    app.voice.installed() && app.radio.settings().out != Out::Me && !asked::alone(app).await
}

/// A roleplay card goes out like any call. `text` already says who calls whom; `line` is the part after that.
pub(super) async fn say_card(app: &St, kind: &str, text: &str, line: &str) -> Result<String, String> {
    let s = app.radio.settings();
    let call = Call { kind: kind.into(), ..Default::default() };
    let out = s.card(&call, text)?;
    go(app, &s, call, out, line.to_owned()).await.map(|r| r.0)
}

/// Of what the player types, this many characters are spoken.
const TYPED_LONGEST: usize = 160;

/// The player typed something: their character says it, to whoever hears their calls. Exactly those words, once.
/// `support`: it asks for support too, and then the words may be empty.
async fn say_typed(app: &St, words: &str, support: bool) -> Result<String, String> {
    let words = crate::radio::tidy(&crate::expressive::strip(words), TYPED_LONGEST);
    if words.is_empty() && !support {
        return Err("Type what your character should say first.".into());
    }
    may_press(app)?;
    let s = app.radio.settings();
    if support {
        let ask = async || hails::act(app, json!({ "do": "ask", "words": words, "on": hail_place::named(app, &words) })).await;
        // A test stays with the player, so nothing of it is spoken to the squad.
        if hails::testing(app) {
            return ask().await.map(|_| String::new());
        }
        let call = s.calls.iter().find(|c| c.kind == "support").cloned().unwrap_or_else(|| Call { kind: "support".into(), ..Default::default() });
        let line = match words.as_str() {
            "" => s.pick(&call, None)?,
            w if crate::hail::wants_support(w) => w.to_owned(),
            w => format!("I need support. {w}"),
        };
        // Only the player would hear it: then the squad gets it in writing, as the station's words.
        if s.out != Out::Me {
            match go(app, &s, call.clone(), s.sent(&call, &line)?, words.clone()).await {
                Ok(t) => return Ok(t.0),
                Err(e) => println!("[radio] a typed call for support wasn't spoken: {e}"),
            }
        }
        return ask().await.map(|_| String::new());
    }
    let call = Call::default();
    let mut out = s.sent(&call, &words)?;
    out.typed = true;
    *app.radio.talking.lock().unwrap() = json!({});
    if private::talks(app) {
        return private::says(app, out).await.map(|r| r.0);
    }
    if s.out.in_app() && app.radio.only.load(Ordering::SeqCst) {
        return typed_only(app, out, &words).await;
    }
    let (text, after) = go(app, &s, call, out, words.clone()).await?;
    // Whoever hears it as a message answers it: the host's station reads it there, and over a microphone the bot listens.
    let elsewhere = s.out == Out::Mic || s.out.in_app() && matches!(&*app.squad.lock().await, Squad::Member(_)) && command::knows(app, "typed");
    if !elsewhere {
        let app = app.clone();
        tokio::spawn(async move { hails::understood(&app, &words, after).await });
    }
    Ok(text)
}

/// Typed words for the station alone. The player hears their character, the squad hears the station's answer.
async fn typed_only(app: &St, c: Sent, words: &str) -> Result<String, String> {
    let (sound, rate) = sound_of(app, &c).await?;
    let long = seconds(&sound, rate);
    let text = c.text.clone();
    let member = match inapp::way(app).await {
        Ok(inapp::Way::Member(l)) => Some(l),
        _ => None,
    };
    if let Some(l) = &member {
        if !asked::there(app).await || !command::knows(app, "only") {
            return Err("The station of your squad's host can't take a message for it alone now. Pick “Everybody” instead.".into());
        }
        // The host's station listens to it like to a voice, so it goes without effects and
        // without who speaks, which would only be in the way of what was asked.
        let (plain, r) = sound_of(app, &Sent { effect: false, text: words.to_owned(), ..c.clone() }).await?;
        let b = crate::clip::pack(&crate::listen::to_16k(&plain, r, 1), TALK_RATE).ok_or("That sound can't be sent.")?;
        let head = Sent { callsign: c.callsign.clone(), effect: c.effect, fx: c.fx, look: c.look.clone(), raw: true, only: true, ..Default::default() };
        l.voice(&head, &b).await?;
    }
    play_here(app, &sound, rate, Duration::ZERO);
    face(app, &c, false, &sound, rate, Duration::ZERO, false);
    note(app, &c.callsign, &text, "voice only");
    changed(app);
    if member.is_none() {
        let (app, said) = (app.clone(), asked::with_name(app, words));
        tokio::spawn(async move { hails::understood(&app, &said, long).await });
    }
    Ok(text)
}

/// A call goes where the player's calls go. `line`: without who calls whom.
async fn go(app: &St, s: &Settings, call: Call, mut out: Sent, line: String) -> Result<(String, Duration), String> {
    // In a direct call it is for the other one alone. A call for support always goes to everybody.
    if private::talks(app) && !["support", "medic"].contains(&call.kind.as_str()) {
        return private::says(app, out).await;
    }
    let text = out.text.clone();
    // What the player typed gets an answer to its words, not to its kind.
    let typed = out.typed;
    let answer = |s: &Settings, hail: bool| if typed { None } else { answer(app, s, &call, &s.callsign, hail) };
    let hail = if s.out == Out::Me && !hails::view(app)["test"].as_bool().unwrap_or(false) { None } else { hails::of_call(app, &call, &line).await };
    out.hail = hail.is_some();
    let mut heard_here = Duration::ZERO;
    // Nobody in the squad would hear it: the station does.
    let out_now = if asked::alone(app).await { Out::Me } else { s.out };
    match out_now {
        Out::Me => {
            let (sound, rate) = sound_of(app, &out).await?;
            heard_here = seconds(&sound, rate);
            play_here(app, &sound, rate, Duration::ZERO);
            face(app, &out, false, &sound, rate, Duration::ZERO, false);
            note(app, &out.callsign, &text, "me");
            changed(app);
            // Only the player hears it, so at a station its control may answer.
            let here = Settings { station: landing::own_station(app), ..s.clone() };
            if let Some(r) = answer(&here, hail.is_some()) {
                let (sound, rate) = sound_of(app, &r).await?;
                heard_here += BREATH + seconds(&sound, rate);
                play_here(app, &sound, rate, BREATH);
                face(app, &r, true, &sound, rate, BREATH, false);
                note(app, &r.callsign, &r.text, "answer");
                changed(app);
            }
        }
        Out::App | Out::Both => {
            let way = inapp::way(app).await?;
            let (sound, rate) = sound_of(app, &out).await?;
            let r = if matches!(way, inapp::Way::Host { .. }) { answer(s, hail.is_some()) } else { None };
            heard_here = seconds(&sound, rate);
            inapp::send(app, way, out, sound, rate, false, None, r).await?;
        }
        Out::Mic => {
            let r = answer(s, hail.is_some());
            speak(app, out, Way::Mic, r).await?;
        }
        Out::Squad => {
            let own = app.radio.bot.lock().await.is_some();
            let link = match &*app.squad.lock().await {
                Squad::Member(m) if !own => Some(m.radio_link()),
                _ => None,
            };
            match link {
                Some(l) => {
                    l.send(&Sent { look: faces::own_shared(&s), ..out.clone() }).await?;
                    // Its sound is made on the host's PC, so this one only knows the words.
                    faces::show(app, &out.callsign, &out.look, json!({ "station": false, "text": text, "ms": text.len() * 65, "after": 1_000, "step": 40, "levels": [] }));
                    note(app, &out.callsign, &text, "host");
                    changed(app);
                }
                None => {
                    let r = answer(s, hail.is_some());
                    speak(app, out, Way::Bot, r).await?;
                }
            }
        }
    }
    if let Some(v) = hail {
        hails::then(app, v, heard_here);
    }
    Ok((text, heard_here))
}

/// The player's own voice into the channel, after the calls before it.
async fn say_voice(app: &St, c: Sent, sound: Vec<f32>, own: bool) -> Result<(), String> {
    if !app.radio.bot.lock().await.as_ref().is_some_and(Bot::on) {
        return Err(if own { "Your bot isn't in a voice channel. Let it join first." } else { "The bot isn't in a voice channel." }.into());
    }
    if app.radio.waiting.fetch_add(1, Ordering::SeqCst) >= WAITING {
        app.radio.waiting.fetch_sub(1, Ordering::SeqCst);
        return Err("The radio is busy. Try again in a moment.".into());
    }
    let app = app.clone();
    tokio::spawn(async move {
        let sound = voice_fx(sound, &c).await;
        let turn = app.radio.turn.clone();
        let mine = turn.lock().await;
        let long = seconds(&sound, TALK_RATE);
        if app.radio.bot.lock().await.as_ref().is_some_and(|b| b.play(sound.clone(), TALK_RATE)) {
            face(&app, &c, false, &sound, TALK_RATE, Duration::ZERO, true);
            note(&app, &c.callsign, "", "voice");
            if own {
                talking(&app, json!({ "phase": "sent", "to": "bot" }));
            }
            changed(&app);
            tokio::time::sleep(long + Duration::from_millis(350)).await;
        } else if own {
            talking(&app, json!({ "phase": "error", "why": "Your bot has left the voice channel." }));
        }
        app.radio.waiting.fetch_sub(1, Ordering::SeqCst);
        drop(mine);
    });
    Ok(())
}

async fn voice_fx(sound: Vec<f32>, c: &Sent) -> Vec<f32> {
    if !c.effect {
        return sound;
    }
    let fx = c.fx;
    tokio::task::spawn_blocking(move || crate::radiofx::radio_sound(&sound, TALK_RATE, &fx)).await.unwrap_or_default()
}

/// How high a voice wave stands for this loudness, from 0 to 1.
fn height(rms: f32) -> f64 {
    ((rms / 0.12).sqrt().min(1.0) as f64 * 100.0).round() / 100.0
}

/// Tells the page and the player's own overlay what becomes of their voice. Nobody else sees it.
fn talking(app: &App, mut v: Value) {
    let s = app.radio.settings();
    v["who"] = json!(s.callsign);
    v["look"] = json!(s.look);
    app.hub.send("radio_talk", &v);
    *app.radio.talking.lock().unwrap() = v;
}

/// What the desktop app recorded while the talk key was down: one channel, and the microphone's name.
pub struct Spoken {
    pub samples: Vec<f32>,
    pub rate: u32,
    pub mic: String,
}

impl Spoken {
    /// The voice in it, or why there is none.
    fn voice(self) -> Result<Vec<f32>, String> {
        let mic = if self.mic.is_empty() { "Your microphone" } else { &self.mic };
        if self.samples.len() < self.rate as usize * 3 / 10 {
            return Err("That was too short. Hold the key until you have finished talking.".into());
        }
        if self.samples.iter().all(|x| x.abs() < 0.002) {
            return Err(format!("{mic} sent only silence. Pick your microphone on the Squad page and check that it isn't muted. Windows' privacy settings must let desktop apps use it."));
        }
        crate::radiofx::talk(&crate::listen::to_16k(&self.samples, self.rate, 1)).ok_or(format!("I heard no voice on {mic}. If that is the wrong microphone, pick yours on the Squad page."))
    }
}

/// The player spoke while they held their key. One press, one message; it is kept nowhere.
async fn talk(app: &St, spoken: Spoken) -> Result<(), String> {
    let sound = spoken.voice()?;
    let s = app.radio.settings();
    let head = Sent { callsign: s.callsign.clone(), effect: s.effect, fx: s.places.now(None), look: s.look.clone(), ..Default::default() };
    match s.out {
        Out::Me => {
            let heard = sound.clone();
            let out = voice_fx(sound, &head).await;
            play_here(app, &out, TALK_RATE, Duration::ZERO);
            face(app, &head, false, &out, TALK_RATE, Duration::ZERO, false);
            note(app, &head.callsign, "", "voice me");
            talking(app, json!({ "phase": "sent", "to": "me" }));
            hails::spoken(app, heard, seconds(&out, TALK_RATE));
        }
        Out::App | Out::Both => {
            let heard = sound.clone();
            let way = match inapp::way(app).await {
                w if app.radio.only.load(Ordering::SeqCst) => return only(app, w.ok(), head, heard).await,
                Ok(w) => w,
                // The station is always there for the player.
                Err(_) if asked::alone(app).await && asked::here(app) => {
                    note(app, &head.callsign, "", "voice me");
                    talking(app, json!({ "phase": "sent", "to": "station" }));
                    changed(app);
                    hails::spoken(app, heard, Duration::ZERO);
                    return Ok(());
                }
                Err(e) => return Err(e),
            };
            let there = asked::there(app).await;
            let out = voice_fx(sound, &head).await;
            let long = seconds(&out, TALK_RATE);
            inapp::send(app, way, head, out, TALK_RATE, true, there.then(|| heard.clone()), None).await?;
            talking(app, json!({ "phase": "sent", "to": "app", "station": if there { "host" } else { "" } }));
            if !there {
                hails::spoken(app, heard, long);
            }
        }
        Out::Mic => return Err("On “Discord, as me” your friends hear you live already. Your own voice with effects goes through a bot.".into()),
        Out::Squad => {
            let own = app.radio.bot.lock().await.is_some();
            let link = match &*app.squad.lock().await {
                Squad::Member(m) if !own => Some(m.radio_link()),
                _ => None,
            };
            let heard = sound.clone();
            match link {
                Some(l) => {
                    l.talk(&Sent { look: faces::own_shared(&s), ..head.clone() }, &sound).await?;
                    face(app, &head, false, &sound, TALK_RATE, Duration::from_millis(500), false);
                    note(app, &head.callsign, "", "voice host");
                    talking(app, json!({ "phase": "sent", "to": "host" }));
                }
                None => say_voice(app, head, sound, true).await?,
            }
            hails::spoken(app, heard, Duration::ZERO);
        }
    }
    changed(app);
    Ok(())
}

/// The player's voice for the station alone. It answers aloud, so the squad hears that.
async fn only(app: &St, way: Option<inapp::Way>, head: Sent, sound: Vec<f32>) -> Result<(), String> {
    let (mut to, mut l) = ("", None);
    if let Some(inapp::Way::Member(x)) = way {
        if !asked::there(app).await {
            return Err("The station of your squad's host can't understand voices now. Talk to everybody instead.".into());
        }
        if !command::knows(app, "only") {
            return Err("The host's VerseLink is too old for that, so everybody would hear you. Talk to everybody instead.".into());
        }
        (to, l) = ("host", Some(x));
    } else if !asked::here(app) {
        return Err("Your station can't understand voices yet. It needs a speech recogniser and the neural voices, both on the Copilot page.".into());
    }
    let who = head.callsign.clone();
    if let Some(l) = l {
        let b = crate::clip::pack(&sound, TALK_RATE).ok_or("That sound can't be sent.")?;
        l.voice(&Sent { raw: true, only: true, ..head }, &b).await?;
    }
    note(app, &who, "", "voice only");
    talking(app, json!({ "phase": "sent", "to": "station", "station": to }));
    changed(app);
    if to.is_empty() {
        hails::spoken_to(app, sound);
    }
    Ok(())
}

/// What the squad host does with a squadmate's own voice: the same as with their calls.
pub(super) fn talk_from_squad(app: &St) -> crate::squad::OnTalk {
    let weak = Arc::downgrade(app);
    Arc::new(move |handle: String, c: Sent, sound: Vec<f32>| {
        let weak = weak.clone();
        Box::pin(async move {
            let app = weak.upgrade().ok_or("The host is closing.")?;
            if !app.radio.settings().squad {
                return Err("The host hasn't opened their radio bot for the squad.".to_owned());
            }
            let sound = crate::radiofx::talk(&sound).ok_or("There was nothing to hear.")?;
            let name = crate::radio::tidy(&c.callsign, 24);
            let c = Sent { callsign: if name.is_empty() { handle } else { name }, effect: c.effect, fx: c.fx.cleaned(), look: c.look.cleaned(), ..Default::default() };
            say_voice(&app, c, sound, false).await
        })
    })
}

/// What else than a call one of the player's radio keys does.
pub enum RadioKey {
    /// Talk while this key is down.
    Talk(String),
    /// Switch between "in ship" and "on foot".
    Place,
    /// Answer whoever asks for support.
    Hail(crate::hail::Reply),
    /// Accept, start or end a direct call with a squadmate.
    Direct,
    /// The player got a kill.
    Kill,
    /// The player asks to land, or to take off.
    Landing,
    /// The roleplay card goes out in the player's chosen voice, or the scene on a card is done.
    Card,
    /// A scene of the player's character.
    Scene(u32),
    /// An order of the squad's commander.
    Order(u32),
}

impl Running {
    /// The talk key or the place key, if this press is one of them.
    pub fn radio_extra_key(&self, hit: impl Fn(&str) -> bool) -> Option<RadioKey> {
        let r = &self.app.radio;
        if wall_ms() < *r.hold.lock().unwrap() {
            return None;
        }
        let s = r.set.lock().unwrap();
        if !s.talk_key.is_empty() && hit(&s.talk_key) {
            return Some(RadioKey::Talk(s.talk_key.clone()));
        }
        use crate::hail::Reply;
        for (key, r) in [(&s.hails.coming, Reply::Coming), (&s.hails.hold, Reply::Hold), (&s.hails.no, Reply::No)] {
            if !key.is_empty() && hit(key) {
                return Some(RadioKey::Hail(r));
            }
        }
        if !s.hails.direct.is_empty() && hit(&s.hails.direct) {
            return Some(RadioKey::Direct);
        }
        if !s.kill_key.is_empty() && hit(&s.kill_key) {
            return Some(RadioKey::Kill);
        }
        if !s.landing.key.is_empty() && hit(&s.landing.key) {
            return Some(RadioKey::Landing);
        }
        if !s.card_key.is_empty() && hit(&s.card_key) {
            return Some(RadioKey::Card);
        }
        if let Some((id, _)) = scenes::key(&self.app, &hit) {
            return Some(RadioKey::Scene(id));
        }
        if let Some(id) = scenes::order_key(&self.app, &hit) {
            return Some(RadioKey::Order(id));
        }
        (!s.places.key.is_empty() && hit(&s.places.key)).then_some(RadioKey::Place)
    }

    /// The player's answer to the newest call for support.
    pub async fn radio_hail(&self, r: crate::hail::Reply) {
        match private::key(&self.app, r).await {
            Ok(false) => {}
            Ok(true) => return,
            Err(e) => return self.app.hub.squad(&e),
        }
        match position::key(&self.app, r).await {
            Ok(false) => {}
            Ok(true) => return,
            Err(e) => return self.app.hub.squad(&e),
        }
        if let Err(e) = hails::act(&self.app, json!({ "do": "answer", "reply": r })).await {
            self.app.hub.squad(&e);
        }
    }

    /// The talk button on the Squad page is still held.
    pub fn radio_mouth(&self) -> bool {
        self.app.radio.mouth.load(Ordering::SeqCst)
    }

    /// The player's key for the landing request: one press, one request.
    pub async fn radio_landing(&self) {
        if let Err(e) = landing::request(&self.app, landing::By::Key, None).await {
            self.app.hub.squad(&e);
        }
    }

    /// The player's key for the roleplay card that is up.
    pub async fn radio_card(&self) {
        if let Err(e) = roleplay::send(&self.app).await {
            self.app.hub.squad(&e);
        }
    }

    /// The player's key for direct calls.
    pub async fn radio_direct(&self) {
        if let Err(e) = private::direct(&self.app).await {
            self.app.hub.squad(&e);
        }
    }

    /// The player's key for a kill.
    pub fn radio_kill(&self) {
        killed(&self.app, true);
    }

    /// The player's effects are now the other set. Only the player hears that.
    pub fn radio_switch_place(&self) {
        let mut s = self.app.radio.settings();
        s.places.on_foot = !s.places.on_foot;
        let foot = s.places.on_foot;
        if save(&self.app, s).is_ok() {
            self.app.hub.squad(if foot { "Radio: on foot." } else { "Radio: in ship." });
            changed(&self.app);
        }
    }

    /// A short tone for the player: their microphone is open for the radio, or closed again.
    pub fn radio_blip(&self, down: bool) {
        play_here(&self.app, &crate::radiofx::blip(down), scdash_tts::SAMPLE_RATE as u32, Duration::ZERO);
    }

    /// The talk key is down: the microphone opens ("opening"), or it hears now ("open").
    pub fn radio_talking(&self, v: Value) {
        if v["phase"] == "open" {
            private::talk_begins(&self.app);
        }
        talking(&self.app, v);
    }

    /// How loud the player is, for the page and the overlay on this PC. Only the loudness, never the sound.
    /// In a private call the sound itself goes to the other one.
    pub fn radio_talk_level(&self, sound: &[f32], rate: u32) {
        private::talk_goes_on(&self.app, sound, rate);
        let rms = (sound.iter().map(|x| x * x).sum::<f32>() / sound.len().max(1) as f32).sqrt();
        self.app.hub.send("radio_talk", &json!({ "phase": "level", "level": height(rms) }));
    }

    /// What the player said while they held the talk key.
    pub async fn radio_talk(&self, sound: Result<Spoken, String>) {
        if private::talk_ends(&self.app) && sound.is_ok() {
            return talking(&self.app, json!({ "phase": "sent", "to": "call" }));
        }
        talking(&self.app, json!({ "phase": "processing" }));
        let r = match sound {
            Ok(s) => talk(&self.app, s).await,
            Err(e) => Err(e),
        };
        if let Err(e) = r {
            println!("[radio] {e}");
            talking(&self.app, json!({ "phase": "error", "why": e }));
            self.app.hub.squad(&e);
        }
    }

    /// The call that a key press is for, if any.
    pub fn radio_key(&self, hit: impl Fn(&str) -> bool) -> Option<u32> {
        self.app.radio.key(wall_ms(), hit)
    }

    /// A key came in, `name` as the player writes it: the page shows it, so that they can tell whether their keys arrive.
    pub fn radio_saw(&self, name: &str, hit: impl Fn(&str) -> bool) {
        let r = &self.app.radio;
        let what = {
            let s = r.set.lock().unwrap();
            let call = s.calls.iter().find(|c| !c.key.is_empty() && hit(&c.key)).map(|c| c.name.clone());
            let own = [(&s.talk_key, "Hold to talk"), (&s.hails.coming, "On my way"), (&s.hails.hold, "Hold on"), (&s.hails.no, "Can't come"), (&s.hails.direct, "Direct call"), (&s.kill_key, "Count a kill"), (&s.landing.key, "Landing request"), (&s.card_key, "Send the roleplay card"), (&s.places.key, "In ship or on foot")];
            call.or_else(|| own.iter().find(|(k, _)| !k.is_empty() && hit(k)).map(|o| o.1.to_owned())).or_else(|| scenes::key(&self.app, &hit).map(|s| s.1))
        };
        let v = json!({ "key": name, "does": what, "atMs": wall_ms() });
        *r.saw.lock().unwrap() = v.clone();
        self.app.hub.send("radio_key", &v);
    }

    /// One key press, one call. If it can't go out, the copilot tells the player, and nobody else.
    pub async fn radio_pressed(&self, id: u32) {
        if let Err(e) = press(&self.app, id).await {
            println!("[radio] {e}");
            if !e.starts_with("One call") {
                self.app.hub.squad(&e);
            }
            let v = {
                let mut v = self.app.radio.saw.lock().unwrap();
                v["why"] = json!(e);
                v.clone()
            };
            self.app.hub.send("radio_key", &v);
        }
    }

    /// The next radio call to say over the player's microphone. Nothing but radio calls is ever in here.
    pub fn radio_over_mic(&self) -> Option<OverMic> {
        self.app.radio.over_mic.lock().unwrap().pop_front()
    }

    /// The player wants their microphone and calls in the cable: which microphone, which cable.
    pub fn radio_mic(&self) -> crate::radio::Mic {
        self.app.radio.settings().mic
    }

    /// The Squad page is open, or the calls go to the cable: worth looking for sound devices.
    pub fn radio_looked(&self) -> bool {
        wall_ms() - *self.app.radio.looked.lock().unwrap() < LOOKED_MS || self.app.radio.settings().out == Out::Mic
    }

    /// How the microphone and the cable are doing, for the page.
    pub fn set_radio_mic(&self, v: Value) {
        let mut m = self.app.radio.mic.lock().unwrap();
        if *m != v {
            *m = v;
            drop(m);
            changed(&self.app);
        }
    }

    /// The next radio call to play on this PC, after a "radio_play" event.
    pub fn radio_sound(&self) -> Option<Vec<u8>> {
        self.app.radio.sound()
    }
}

async fn view(app: &St) -> Value {
    let s = app.radio.settings();
    *app.radio.looked.lock().unwrap() = wall_ms();
    let bot = app.radio.bot.lock().await.as_ref().map(Bot::status);
    let has_key = app.radio.bot_key().await.is_some();
    let kinds: Vec<Value> = crate::radio::kinds().iter().map(|k| json!({ "id": k.id, "name": k.name, "group": k.group })).collect();
    let characters: Vec<Value> = crate::roleplay::CHARACTERS.iter().map(|(id, name, _)| json!({ "id": id, "name": name })).collect();
    let examples: HashMap<u32, Vec<String>> = s.calls.iter().map(|c| (c.id, s.choices(c).unwrap_or_default())).collect();
    let answers: HashMap<u32, Vec<String>> = s.calls.iter().map(|c| (c.id, s.answers(c))).collect();
    let squad = match &*app.squad.lock().await {
        Squad::None => json!({ "role": "none" }),
        Squad::Host(_) => json!({ "role": "host" }),
        Squad::Member(m) => json!({ "role": "member", "radio": m.view().0.is_some_and(|s| s.radio), "station": m.view().0.is_some_and(|s| s.station) }),
    };
    let ptt = app.ptt.lock().unwrap()["method"].clone();
    json!({
        "settings": s, "only": app.radio.only.load(Ordering::SeqCst), "toAll": s.station.to_all(), "stationLines": crate::radio::STATION_LINES.iter().map(|(id, when, l)| json!({ "id": id, "when": when, "ready": l })).collect::<Vec<_>>(), "examples": examples, "answers": answers, "ears": *app.radio.ears.lock().unwrap(), "hearing": listening::hearing(app), "chat": pasted::view(app), "earsNeed": listening::missing(app), "recogniser": app.listen.active().map(|m| m.id), "mic": *app.radio.mic.lock().unwrap(), "talking": *app.radio.talking.lock().unwrap(), "kinds": kinds, "characters": characters,
        "voices": crate::voice::VOICES.iter().map(|(id, label)| json!({ "id": id, "label": label })).collect::<Vec<_>>(),
        "voiceReady": voices(app), "engine": *app.radio.engine.lock().unwrap(), "ai": roleplay::ai_ready(app), "writing": app.radio.writing.load(Ordering::SeqCst),
        "positionsOff": position::off(app), "hails": hails::view(app), "canHail": hails::can(app).await, "inApp": inapp::view(app).await, "callMic": private::mic_is(app), "mates": faces::mates(app), "place": landing::view(app), "bot": bot, "hasKey": has_key, "keeps": crate::secret::available(),
        "squad": squad, "seen": *app.radio.seen.lock().unwrap(), "keys": ptt == "keyboard watcher", "saw": *app.radio.saw.lock().unwrap(),
        "desktop": app.window.lock().unwrap()["desktop"] == true,
    })
}

pub(super) async fn info(State(app): State<St>) -> Json<Value> {
    Json(view(&app).await)
}

/// What the squad host does with a squadmate's call: speaks it, if the player allows that.
pub(super) fn from_squad(app: &St) -> crate::squad::OnRadio {
    let weak = Arc::downgrade(app);
    Arc::new(move |handle: String, c: Sent| {
        let weak = weak.clone();
        Box::pin(async move {
            let app = weak.upgrade().ok_or("The host is closing.")?;
            if !app.radio.settings().squad {
                return Err("The host hasn't opened their radio bot for the squad.".to_owned());
            }
            let s = app.radio.settings();
            let c = Sent { callsign: if c.callsign.trim().is_empty() { handle } else { c.callsign.clone() }, ..c }.checked()?;
            // The host's own words for this answer, if they have that call too.
            let call = s.calls.iter().find(|x| !c.kind.is_empty() && x.kind == c.kind).cloned().unwrap_or_else(|| Call { kind: c.kind.clone(), ..Default::default() });
            let r = answer(&app, &s, &call, &c.callsign, c.hail);
            if c.said && r.is_none() {
                return Err("The host has no station that answers.".into());
            }
            let way = if c.said { Way::Said } else { Way::Bot };
            speak(&app, c, way, r).await
        })
    })
}

/// Whether squadmates can use this bot now: shown to them.
async fn tell_squad(app: &App) {
    let s = app.radio.settings();
    let open = s.squad && app.radio.bot.lock().await.as_ref().is_some_and(Bot::on);
    if let Squad::Host(h) = &*app.squad.lock().await {
        h.set_radio(open, open && s.station.on);
        *app.radio.squad_voice.lock().unwrap() = h.voice();
    }
    asked::tell(app).await;
}

pub(super) async fn squad_started(app: &St) {
    tell_squad(app).await;
}

async fn join(app: &St) -> Result<(), String> {
    let s = app.radio.settings();
    if s.out == Out::App {
        return Err("You are on “Only VerseLink”, so the bot stays out. Pick “VerseLink and Discord” or “Only Discord” first.".into());
    }
    if s.guild.is_empty() || s.channel.is_empty() {
        return Err("Pick a server and a voice channel first.".into());
    }
    let key = app.radio.bot_key().await.ok_or("Paste your bot's key first.")?;
    let gateway = app.radio.test.lock().unwrap().as_ref().map(|t| t.1.clone());
    let weak = Arc::downgrade(app);
    let told = Arc::new(move |_: &crate::discord_voice::Status| {
        let weak = weak.clone();
        tokio::spawn(async move {
            if let Some(app) = weak.upgrade() {
                tell_squad(&app).await;
                changed(&app);
            }
        });
    });
    let mut bot = app.radio.bot.lock().await;
    if let Some(old) = bot.take() {
        old.leave().await;
    }
    *bot = Some(Bot::join(key, &s.guild, &s.channel, gateway, told, listening::begin(app, &s))?);
    // Loads the voice now, so that the first call doesn't wait for it. Nobody hears this.
    if voices(app) {
        let voice = app.voice.clone();
        tokio::task::spawn_blocking(move || voice.render("Radio check.", &s.voice, s.speed).map(|_| ()));
    }
    Ok(())
}

/// Lets the AI write lines for one call; the player reads them before any key says one.
async fn write_lines(app: &St, id: u32, reply: bool) -> Result<(), String> {
    let s = app.radio.settings();
    let c: Call = s.calls.iter().find(|c| c.id == id).cloned().ok_or("That call is gone.")?;
    if !roleplay::ai_ready(app) {
        return Err("The local AI isn't on this PC yet. Set it up on the Copilot page first.".into());
    }
    if app.radio.writing.swap(true, Ordering::SeqCst) {
        return Err("The AI is still writing.".into());
    }
    let ai = app.hub.settings.read().unwrap().clone();
    let r: Result<_, String> = async {
        let mut best = Vec::new();
        for acted in [true, false] {
            let p = if reply { s.reply_prompt(&c, acted) } else { s.prompt(&c, acted) };
            let a = if ai.ai_engine == "builtin" { app.ai.ask(&ai, &p, |_| {}).await? } else { crate::copilot::ask_ai(&ai, &format!("{}\n\n{}", p.system, p.user), p.schema.clone()).await? };
            let l = crate::radio::acted_lines(&a);
            if l.len() > best.len() {
                best = l;
            }
            if best.len() >= 3 {
                break;
            }
        }
        Ok(best)
    }
    .await;
    app.radio.writing.store(false, Ordering::SeqCst);
    let acted = r?;
    let lines: Vec<String> = acted.iter().map(|l| l.0.clone()).collect();
    if lines.is_empty() {
        return Err("The AI wrote nothing usable. Try again.".into());
    }
    // The settings may have changed while it wrote.
    let mut s = app.radio.settings();
    if let Some(c) = s.calls.iter_mut().find(|c| c.id == id) {
        c.styles.extend(acted.into_iter().filter_map(|(l, s)| Some((l, s?))));
        if reply {
            (c.ai_replies, c.reply) = (lines, Words::Ai);
        } else {
            (c.ai, c.words) = (lines, Words::Ai);
        }
    }
    save(app, s)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Body {
    id: u32,
    key: String,
    guild: String,
    on: bool,
    reply: bool,
    settings: Option<Settings>,
    /// A picture in base64.
    picture: String,
    handle: String,
    /// About a call for support: what to do, with which words, which one, and the answer.
    #[serde(rename = "do")]
    what: String,
    words: String,
    answer: Value,
}

pub(super) async fn act(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: Body = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    // A line of this call for the page to play, going nowhere else.
    if action == "hear" {
        return match hear(&app, b.id).await {
            Ok(wav) => ([(axum::http::header::CONTENT_TYPE, "audio/wav")], wav).into_response(),
            Err(e) => error(StatusCode::BAD_REQUEST, e),
        };
    }
    // Eight seconds of the sounds around the player, without words. Needs no voices.
    if action == "around" {
        let p = app.radio.settings().places;
        let fx = p.now(Some(crate::expressive::Emotion::Urgent));
        let wav = tokio::task::spawn_blocking(move || scdash_tts::wav(&crate::radiofx::around_only(scdash_tts::SAMPLE_RATE as u32, 8.0, &fx), scdash_tts::SAMPLE_RATE as u32)).await.unwrap_or_default();
        return ([(axum::http::header::CONTENT_TYPE, "audio/wav")], wav).into_response();
    }
    let r: Result<Value, String> = async {
        match action.as_str() {
            "save" => {
                let was = app.radio.settings();
                let new = b.settings.ok_or("Bad request")?;
                if new.voicing != was.voicing {
                    if new.voicing.engine != Engine::Kokoro && !new.voicing.url.trim().is_empty() {
                        expressive::check_url(&new.voicing.url).await?;
                    }
                    *app.radio.engine.lock().unwrap() = Value::Null;
                }
                save(&app, new)?;
                app.portraits.tidy_own(&app.radio.settings().look.image);
                let now = app.radio.settings();
                if (&was.callsign, &was.discord_name) != (&now.callsign, &now.discord_name) {
                    hails::renamed(&app);
                }
                tell_squad(&app).await;
                // Another channel picked while the bot is in one: it moves. Listening starts and ends with coming in,
                // because the people there are told then, and by the station's name.
                let ears = |s: &Settings| s.station.listen.then(|| (s.station.name.clone(), s.station.chat && s.out == Out::Both, s.out == Out::Both));
                if (&was.guild, &was.channel, ears(&was)) != (&now.guild, &now.channel, ears(&now)) && app.radio.bot.lock().await.is_some() {
                    if now.guild.is_empty() || now.out == Out::App { app.radio.stop().await } else { let _ = join(&app).await; }
                }
                // Only VerseLink: no bot of this player is on Discord.
                if now.out == Out::App && app.radio.bot.lock().await.is_some() {
                    app.radio.stop().await;
                    tell_squad(&app).await;
                }
            }
            "press" => {
                let text = press(&app, b.id).await?;
                return Ok(json!({ "said": text }));
            }
            // Typed on the page, spoken by the player's character.
            "say" => {
                let text = say_typed(&app, &b.words, b.what == "support").await?;
                return Ok(json!({ "said": text }));
            }
            "landing" => {
                let said = match b.what.as_str() {
                    "land" => Some(crate::landing::Ask::Land),
                    "leave" => Some(crate::landing::Ask::Takeoff),
                    _ => None,
                };
                return landing::request(&app, landing::By::Page, said).await;
            }
            // Shows what the bot hears people say, once it has told them.
            "words" => listening::show_words(&app, b.on),
            // Off the ignore list, because that person asked for it.
            "listen-again" => listening::listen_again(&app, &b.key)?,
            // The player picked a picture: made small, and kept on this PC.
            "picture" => {
                use base64::Engine as _;
                let bytes = base64::engine::general_purpose::STANDARD.decode(b.picture.as_bytes()).map_err(|_| "Bad request")?;
                let me = app.clone();
                let image = tokio::task::spawn_blocking(move || me.portraits.add_own(&bytes)).await.map_err(|e| e.to_string())??;
                let mut s = app.radio.settings();
                s.look.image = image;
                save(&app, s)?;
                app.portraits.tidy_own(&app.radio.settings().look.image);
            }
            "mate-block" => app.portraits.block(&b.handle, b.on, wall_ms()),
            "mate-forget" => app.portraits.forget(&b.handle),
            // Two made-up lines for the overlay, silent: where does it sit, how does it look?
            "face" => {
                let s = app.radio.settings();
                let who = if s.callsign.is_empty() { "Talon two".to_owned() } else { s.callsign.clone() };
                let line = |who: &str, look: &crate::radio::Look, station: bool, text: String| {
                    faces::show(&app, who, look, json!({ "station": station, "text": text, "ms": text.len() * 65, "after": 0, "step": 40, "levels": [] }));
                };
                line(&who, &s.look, false, format!("{}, this is {who}. Moving to your position now.", s.station.name));
                line(&s.station.name, &Default::default(), true, format!("Copy, {who}. The way is clear."));
                return Ok(json!({ "ok": true }));
            }
            // The player asks for support, answers somebody who did, or no longer needs it. The position has its own way in.
            "hail" => match b.what.as_str() {
                "ask" => hails::act(&app, json!({ "do": "ask", "words": b.words, "on": hail_place::named(&app, &b.words) })).await?,
                "answer" => hails::act(&app, json!({ "do": "answer", "id": b.id, "reply": b.answer })).await?,
                "over" => hails::act(&app, json!({ "do": "over" })).await?,
                "position" => position::answer(&app, b.on).await?,
                "example" => hails::example(&app),
                "test" => hails::test(&app, b.on).await?,
                "me" => hails::claim(&app, b.id)?,
                _ => return Err("Bad request".into()),
            },
            // Setting a key: the old ones rest meanwhile.
            // The talk button on the page. The desktop app opens the microphone while it is held.
            "mouth" => {
                if b.on && app.window.lock().unwrap()["desktop"] != true {
                    return Err("Talking works in the VerseLink program, not in a browser.".into());
                }
                app.radio.mouth.store(b.on, Ordering::SeqCst);
                if b.on {
                    app.hub.send("radio_mouth", &json!({}));
                }
            }
            "call-mic" => private::microphone(&app, b.on),
            "only" => app.radio.only.store(b.on, Ordering::SeqCst),
            "hold" => *app.radio.hold.lock().unwrap() = if b.on { wall_ms() + HOLD_MS } else { 0 },
            // One line with the chosen engine, and no Kokoro behind it: does the player's server work?
            "engine" => {
                let s = app.radio.settings();
                if s.voicing.engine == Engine::Kokoro {
                    return Err("Pick one of the CosyVoice engines first.".into());
                }
                if !voices(&app) {
                    return Err("Download the neural voices on the Copilot page first.".into());
                }
                let c = s.calls.first().cloned().unwrap_or_default();
                acted(&app, &s.sent(&c, "[quick_breath] Radio check. Can anybody hear me out there?")?, ACT_LONGEST).await?;
            }
            "write" => write_lines(&app, b.id, b.reply).await?,
            "key" => {
                let key = clean_key(&b.key)?;
                let about = app.radio.rest()?.about(&key).await?;
                let (f, k) = (app.radio.key_file(), key.clone());
                *app.radio.key.lock().unwrap() = Some(key);
                if crate::secret::available() {
                    tokio::task::spawn_blocking(move || crate::secret::save(&f, &k)).await.map_err(|e| e.to_string())?.map_err(|e| e.replace("passphrase", "bot key"))?;
                }
                return Ok(json!({ "about": about }));
            }
            "forget" => {
                app.radio.stop().await;
                *app.radio.key.lock().unwrap() = None;
                crate::secret::forget(&app.radio.key_file());
                let s = Settings { guild: String::new(), channel: String::new(), ..app.radio.settings() };
                save(&app, s)?;
            }
            "about" => {
                let key = app.radio.bot_key().await.ok_or("Paste your bot's key first.")?;
                return Ok(json!({ "about": app.radio.rest()?.about(&key).await? }));
            }
            "channels" => {
                let key = app.radio.bot_key().await.ok_or("Paste your bot's key first.")?;
                return Ok(json!({ "channels": app.radio.rest()?.channels(&key, &b.guild).await? }));
            }
            "join" => join(&app).await?,
            "leave" => {
                app.radio.stop().await;
                tell_squad(&app).await;
            }
            _ => return Err("Unknown radio action".into()),
        }
        changed(&app);
        Ok(view(&app).await)
    }
    .await;
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::Pos;
    use crate::discord_voice::fake::{self, until, CHANNEL, GUILD, KEY};

    async fn app(name: &str) -> (Running, String) {
        let dir = std::env::temp_dir().join(format!("scdash-radio-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The real voices, for the test that speaks (see discord_voice.rs).
        if let Some(v) = std::env::var_os("SCDASH_TEST_VOICE") {
            let _ = std::fs::create_dir_all(dir.join("voice"));
            for f in crate::voice::FILES {
                std::fs::hard_link(PathBuf::from(&v).join(f.name), dir.join("voice").join(f.name)).unwrap();
            }
        }
        // The recognisers and the AI, for the test that listens: folders named listen and ai.
        #[cfg(unix)]
        if let Some(v) = std::env::var_os("SCDASH_TEST_EARS") {
            for f in ["listen", "ai"] {
                std::os::unix::fs::symlink(PathBuf::from(&v).join(f), dir.join(f)).unwrap();
            }
        }
        let r = start(Options { mode: Mode::Mock, port: 0, config_path: dir.join("config.json"), data_dir: dir, ..Default::default() }).await.unwrap();
        let base = format!("http://{}", r.addr);
        (r, base)
    }

    async fn send(url: String, body: Value) -> (u16, Value) {
        let r = reqwest::Client::new().post(url).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    /// Like `until`, for what a slow PC has to speak first.
    async fn spoken(what: &str, ok: impl Fn() -> bool) {
        let t = std::time::Instant::now();
        while !ok() {
            assert!(t.elapsed() < Duration::from_secs(60), "{what}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn keys_and_settings_are_kept_and_checked() {
        let (r, base) = app("keys").await;
        let v: Value = reqwest::get(format!("{base}/api/radio")).await.unwrap().json().await.unwrap();
        let mut s = v["settings"].clone();
        assert_eq!((s["out"].as_str(), v["bot"].is_null(), v["hasKey"].as_bool()), (Some("me"), true, Some(false)));
        s["calls"][0]["key"] = json!("Ctrl+F5");
        s["calls"][1]["key"] = json!("Numpad4");
        assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        assert_eq!(r.radio_key(|k| k == "Ctrl+F5"), Some(1));
        assert_eq!(r.radio_key(|k| k == "F5"), None);
        // While a key is being set, none of them calls.
        send(format!("{base}/api/radio/hold"), json!({ "on": true })).await;
        assert_eq!(r.radio_key(|k| k == "Ctrl+F5"), None);
        send(format!("{base}/api/radio/hold"), json!({ "on": false })).await;
        for (k, why) in [("Ctrl+F5", "Under attack"), ("W", "typing"), ("F9", "push-to-talk"), ("Ctrl+Shift+O", "overlays")] {
            let mut s = s.clone();
            s["calls"][2]["key"] = json!(k);
            let (code, e) = send(format!("{base}/api/radio/save"), json!({ "settings": s })).await;
            assert!(code == 400 && e["error"].as_str().unwrap().contains(why), "{k}: {e}");
        }
        // Nothing to speak with yet, and nowhere to speak.
        let (code, e) = send(format!("{base}/api/radio/press"), json!({ "id": 1 })).await;
        assert!(code == 400 && e["error"].as_str().unwrap().contains("voices"), "{e}");
        assert_eq!(send(format!("{base}/api/radio/join"), json!({})).await.0, 400);
        assert_eq!(send(format!("{base}/api/radio/key"), json!({ "key": "nonsense" })).await.0, 400);
        r.stop().await;
    }

    /// Everything but the sound: key, channel, joining, and who may use the bot.
    #[tokio::test]
    async fn the_bot_is_set_up_from_the_page() {
        let (r, base) = app("bot").await;
        let f = fake::start().await;
        *r.app.radio.test.lock().unwrap() = Some((f.api.clone(), f.gateway.clone()));
        let (code, v) = send(format!("{base}/api/radio/key"), json!({ "key": KEY })).await;
        assert_eq!((code, v["about"]["name"].as_str()), (200, Some("Talon radio")));
        assert!(!v.to_string().contains(KEY));
        let (_, v) = send(format!("{base}/api/radio/channels"), json!({ "guild": GUILD })).await;
        assert_eq!(v["channels"][0]["id"], CHANNEL);
        let mut s = json!(Settings::default());
        s["guild"] = json!(GUILD);
        s["channel"] = json!(CHANNEL);
        s["out"] = json!("squad");
        assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        // Saved channel, but nobody asked it to join: it stays out, also when a key is pressed.
        let (code, e) = send(format!("{base}/api/radio/press"), json!({ "id": 1 })).await;
        assert!(code == 400 && e["error"].as_str().unwrap().contains("isn't in a voice channel"));
        assert!(f.seen.lock().unwrap().sent.is_empty());
        let (code, v) = send(format!("{base}/api/radio/join"), json!({})).await;
        assert_eq!((code, v["bot"]["phase"].as_str()), (200, Some("connecting")));
        assert!(!v.to_string().contains(KEY));
        until("no join", || f.seen.lock().unwrap().sent.iter().any(|v| v["op"] == 4)).await;
        let saved = std::fs::read_to_string(r.app.data_dir.join("radio.json")).unwrap();
        assert!(!saved.contains(KEY));
        let (code, v) = send(format!("{base}/api/radio/forget"), json!({})).await;
        assert_eq!((code, v["hasKey"].as_bool(), v["bot"].is_null()), (200, Some(false), true));
        r.stop().await;
    }

    fn png(shade: u8) -> String {
        use base64::Engine as _;
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_fn(400, 300, |x, y| image::Rgb([shade, (x % 256) as u8, (x * 7919 ^ y * 104_729) as u8])).write_to(&mut out, image::ImageFormat::Png).unwrap();
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    }

    /// Reads the page's state until it is as wanted.
    async fn wait(base: &str, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..150 {
            let v: Value = reqwest::get(format!("{base}/api/radio")).await.unwrap().json().await.unwrap();
            if ok(&v) {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("never: {what}");
    }

    /// The page and the overlay always learn what became of the player's own voice.
    #[tokio::test]
    async fn the_talk_key_says_how_it_goes() {
        let (r, base) = app("talk-states").await;
        let voice: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.1).collect();
        let spoken = |samples: &[f32]| Spoken { samples: samples.to_vec(), rate: 48_000, mic: "Headset".into() };
        let now = || async { reqwest::get(format!("{base}/api/radio")).await.unwrap().json::<Value>().await.unwrap()["talking"].clone() };
        let mut events = r.subscribe();
        r.radio_talking(json!({ "phase": "open", "mic": "Headset" }));
        assert_eq!(now().await["mic"], "Headset");
        r.radio_talk_level(&voice, 48_000);
        r.radio_talk(Ok(spoken(&voice))).await;
        assert_eq!((now().await["phase"].as_str(), now().await["to"].as_str()), (Some("sent"), Some("me")));
        let mut phases = Vec::new();
        while let Ok(e) = events.try_recv() {
            if e.kind == "radio_talk" {
                phases.push(serde_json::from_str::<Value>(&e.data).unwrap()["phase"].as_str().unwrap().to_owned());
            }
        }
        // Once more when it is clear what the station made of it: here it has no recogniser.
        phases.dedup();
        assert_eq!(phases, ["open", "level", "processing", "sent"]);
        assert_eq!(now().await["station"], "deaf");
        let mut s = json!(r.app.radio.settings());
        s["out"] = json!("squad");
        send(format!("{base}/api/radio/save"), json!({ "settings": s })).await;
        r.radio_talk(Ok(spoken(&voice))).await;
        assert!(now().await["why"].as_str().unwrap().contains("isn't in a voice channel"));
        r.radio_talk(Ok(spoken(&vec![0.0; 48_000]))).await;
        assert!(now().await["why"].as_str().unwrap().starts_with("Headset sent only silence"));
        r.radio_talk(Err("No microphone found.".into())).await;
        assert_eq!(now().await["why"], "No microphone found.");
        r.stop().await;
    }

    /// Pictures go both ways through the session, stay on the other PC, and can be refused; speakers show there too.
    #[tokio::test]
    async fn own_pictures_reach_the_squad() {
        let ((host, a), (mate, b)) = (app("pic-host").await, app("pic-mate").await);
        let mut names = Vec::new();
        for (base, sign, shade) in [(&a, "Boss", 10u8), (&b, "Viper", 200)] {
            assert_eq!(send(format!("{base}/api/radio/picture"), json!({ "picture": "bm90IGEgcGljdHVyZQ==" })).await.0, 400);
            let (code, v) = send(format!("{base}/api/radio/picture"), json!({ "picture": png(shade) })).await;
            assert_eq!(code, 200, "{v}");
            let mut s = v["settings"].clone();
            s["callsign"] = json!(sign);
            s["look"]["line"] = json!("Test wing");
            s["sharePic"] = json!(true);
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
            names.push(s["look"]["image"].as_str().unwrap().to_owned());
        }
        let get = |base: &str, name: &str| reqwest::get(format!("{base}/api/radio/picture/{name}"));
        assert_eq!(get(&a, &names[0]).await.unwrap().status(), 200);
        assert_eq!(get(&b, &names[0]).await.unwrap().status(), 404);
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Boss", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        assert_eq!(send(format!("{b}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Viper" })).await.0, 200);
        wait(&b, "the host's picture at the mate", |v| v["mates"][0]["image"] == names[0].as_str()).await;
        wait(&a, "the mate's picture at the host", |v| v["mates"][0]["image"] == names[1].as_str() && v["mates"][0]["here"] == true).await;
        assert_eq!(get(&b, &names[0]).await.unwrap().status(), 200);
        // Without being in the session nobody gets one.
        assert_eq!(reqwest::get(format!("http://127.0.0.1:{}/squad/picture/{}", h["port"], names[1])).await.unwrap().status(), 401);
        // The host's radio speaks: the mate's overlay shows it, with the picture. Their own call isn't shown twice.
        let mut events = mate.subscribe();
        let look = host.app.radio.settings().look;
        // Before that somebody spoke in the channel themselves: that they do, under their callsign, nothing else.
        host.app.radio.hails.names.lock().unwrap().insert("x".into(), ["Talon".into(), "talon_77".into()]);
        assert_eq!((hails::callsign_of(&host.app, "Talon_77"), hails::callsign_of(&host.app, "Stranger")), ("Talon".to_owned(), "Stranger".to_owned()));
        host.app.radio.squad_voice.lock().unwrap().tell(json!({ "live": "Talon", "on": true, "words": "secret" }));
        let live = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let e = events.recv().await.unwrap();
                if e.kind == "radio_live" {
                    return format!("{e:?}");
                }
            }
        })
        .await
        .expect("the mate never heard that somebody speaks");
        assert!(live.contains("Talon") && !live.contains("secret"), "{live}");
        faces::tell(&host.app, "Viper", &Default::default(), json!({ "station": false, "text": "Mine.", "ms": 10, "step": 40, "levels": [] }));
        faces::tell(&host.app, "Boss", &look, json!({ "station": false, "text": "On my way.", "ms": 900, "step": 40, "levels": [0.5, 7.0] }));
        let seen = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let e = format!("{:?}", events.recv().await.unwrap());
                if e.contains("radio_speaker") {
                    return e;
                }
            }
        })
        .await
        .expect("the mate's overlay never heard of it");
        assert!(seen.contains("On my way.") && seen.contains(&names[0]) && !seen.contains("7.0"), "{seen}");
        // Blocked: gone from this PC and not fetched again. Then the host stops sharing theirs.
        send(format!("{b}/api/radio/mate-block"), json!({ "handle": "boss", "on": true })).await;
        assert_eq!(get(&b, &names[0]).await.unwrap().status(), 404);
        send(format!("{b}/api/radio/mate-block"), json!({ "handle": "Boss", "on": false })).await;
        wait(&b, "the picture again", |v| v["mates"][0]["image"] == names[0].as_str()).await;
        let mut s = json!(host.app.radio.settings());
        s["sharePic"] = json!(false);
        send(format!("{a}/api/radio/save"), json!({ "settings": s })).await;
        for _ in 0..80 {
            if faces::known(&mate.app, "Boss").image.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(faces::known(&mate.app, "Boss"), crate::radio::Look { line: "Test wing".into(), image: String::new() });
        host.stop().await;
        mate.stop().await;
    }

    /// A voice message reaches everybody in the session who wants it, and nobody else, without any bot.
    #[tokio::test]
    async fn voices_go_round_in_verselink() {
        let ((host, a), (mate, b), (third, c)) = (app("in-host").await, app("in-mate").await, app("in-third").await);
        let set = async |base: &str, r: &Running, f: &dyn Fn(&mut Value)| {
            let mut s = json!(r.app.radio.settings());
            f(&mut s);
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        };
        for (base, r, sign) in [(&a, &host, "Boss"), (&b, &mate, "Viper"), (&c, &third, "Raven")] {
            set(base, r, &|s| (s["callsign"], s["out"]) = (json!(sign), json!("app"))).await;
        }
        let voice: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.1).collect();
        let speak = async |r: &Running| {
            r.radio_talk(Ok(Spoken { samples: voice.clone(), rate: 48_000, mic: "Headset".into() })).await;
            r.app.radio.talking.lock().unwrap().clone()
        };
        let sounds = |r: &Running| r.app.radio.sounds.lock().unwrap().drain(..).count();
        assert!(speak(&mate).await["why"].as_str().unwrap().contains("aren't in a squad session"));
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        assert!(speak(&host).await["why"].as_str().unwrap().contains("Nobody in your session"));
        for (base, n) in [(&b, "Vip"), (&c, "Rav")] {
            assert_eq!(send(format!("{base}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": n })).await.0, 200);
        }
        until("nobody listens", || inapp_ready(&host, 2)).await;
        assert_eq!(speak(&mate).await["to"], "app");
        until("the host and the third don't hear the mate", || sounds_at(&host) == 1 && sounds_at(&third) == 1).await;
        assert_eq!((sounds(&host), sounds(&mate), sounds(&third)), (1, 0, 1));
        tokio::time::sleep(Duration::from_millis(1_600)).await;
        assert_eq!(speak(&host).await["to"], "app");
        until("they don't hear the host", || sounds_at(&mate) == 1 && sounds_at(&third) == 1).await;
        assert_eq!((sounds(&host), sounds(&mate), sounds(&third)), (0, 1, 1));
        // What the bot says on Discord isn't for those who don't want it, and the muted aren't played.
        set(&b, &mate, &|s| s["out"] = json!("both")).await;
        set(&c, &third, &|s| s["app"]["muted"] = json!(["vip"])).await;
        // Their next question carries the wish: the one that waits now still has the old one.
        speak(&mate).await;
        until("the host doesn't hear the mate again", || sounds_at(&host) == 1).await;
        until("the wish never came", || host.app.radio.squad_voice.lock().unwrap().wanted(crate::squad::Wants::All)).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!((sounds(&host), sounds(&mate), sounds(&third)), (1, 0, 0));
        face(&host.app, &Sent { callsign: "Boss".into(), text: "On my way.".into(), ..Default::default() }, false, &voice, 48_000, Duration::ZERO, true);
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert_eq!((sounds(&mate), sounds(&third)), (0, 0), "the host keeps VerseLink and Discord apart");
        set(&a, &host, &|s| s["out"] = json!("both")).await;
        face(&host.app, &Sent { callsign: "Boss".into(), text: "On my way.".into(), ..Default::default() }, false, &voice, 48_000, Duration::ZERO, true);
        until("the third doesn't hear the bot", || sounds_at(&third) == 1).await;
        assert_eq!((sounds(&mate), sounds(&third)), (0, 1));
        // Only Discord: nothing of VerseLink's voices is played, and their words go nowhere here.
        set(&c, &third, &|s| (s["out"], s["app"]["muted"]) = (json!("squad"), json!([]))).await;
        speak(&host).await;
        until("the third still wants it", || !host.app.radio.squad_voice.lock().unwrap().wanted(crate::squad::Wants::All)).await;
        tokio::time::sleep(Duration::from_millis(1_600)).await;
        (sounds(&mate), sounds(&third));
        speak(&host).await;
        until("the mate doesn't hear the host", || sounds_at(&mate) == 1).await;
        assert_eq!(sounds(&third), 0);
        // Rubbish and strangers.
        let post = async |token: &str, body: Vec<u8>| reqwest::Client::new().post(format!("http://127.0.0.1:{}/squad/voice", h["port"])).bearer_auth(token).body(body).send().await.unwrap().status().as_u16();
        assert_eq!(post("x", b"{}\nabc".to_vec()).await, 401);
        for r in [third, mate, host] {
            r.stop().await;
        }
    }

    /// The same as people do it: through a relay, as fast as somebody speaks, and the host is one of the two.
    /// Needs the relay on 8790 (see squad/relay.rs, through_the_relay).
    #[tokio::test]
    #[ignore = "needs the relay running on this PC"]
    async fn a_direct_call_through_the_relay() {
        let ((host, a), (mate, b)) = (app("relay-call-host").await, app("relay-call-mate").await);
        for (base, sign) in [(&a, "Boss"), (&b, "Viper")] {
            let mut s = json!(Settings { out: Out::App, ..Default::default() });
            s["callsign"] = json!(sign);
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        }
        assert_eq!(send(format!("{a}/api/squad/relay"), json!({ "url": "http://127.0.0.1:8790", "key": "" })).await.0, 200);
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Boss", "listen": [], "relay": true, "ask": false })).await;
        let r = send(format!("{b}/api/squad/join"), json!({ "address": h["invite"], "code": "", "handle": "Viper" })).await;
        assert_eq!(r.0, 200, "{}", r.1);
        let get = async |base: &str| reqwest::get(format!("{base}/api/command")).await.unwrap().json::<Value>().await.unwrap();
        let sees = async |base: &str, what: &str, f: &dyn Fn(&Value) -> bool| {
            for _ in 0..100 {
                let v = get(base).await;
                if f(&v) {
                    return v;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("not in time: {what}: {}", get(base).await);
        };
        let v = sees(&a, "everybody", &|v| v["pilots"].as_array().is_some_and(|p| p.len() == 2)).await;
        let id = |n: &str| v["pilots"].as_array().unwrap().iter().find(|p| p["name"] == n).unwrap()["id"].clone();
        assert_eq!(send(format!("{a}/api/command/connect"), json!({ "id": id("Boss"), "to": id("Viper") })).await.0, 200);
        let n = sees(&b, "the question", &|v| v["line"]["with"] == "Boss").await["line"]["n"].clone();
        for base in [&a, &b] {
            let r = send(format!("{base}/api/command/line"), json!({ "call": n, "yes": true })).await;
            println!("accepts: {} {}", r.0, r.1["error"]);
        }
        for base in [&a, &b] {
            sees(base, "the call", &|v| v["line"]["on"] == true).await;
        }
        let voice: Vec<f32> = (0..48_000 * 6).map(|i| (i as f32 * 0.09).sin() * 0.1).collect();
        for (from, to, name) in [(&host, &mate, "host to mate"), (&mate, &host, "mate to host"), (&host, &mate, "host again"), (&mate, &host, "mate again")] {
            let speaks = async {
                from.radio_talking(json!({ "phase": "open", "mic": "Headset" }));
                for c in voice.chunks(4_800) {
                    from.radio_talk_level(c, 48_000);
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                from.radio_talk(Ok(Spoken { samples: voice.clone(), rate: 48_000, mic: "Headset".into() })).await;
            };
            let t = std::time::Instant::now();
            let hears = async {
                let (mut n, mut first) = (0, None);
                while let Ok(h) = tokio::time::timeout(Duration::from_secs(8), to.radio_call_sound()).await {
                    first.get_or_insert(t.elapsed());
                    n += h.sound.len();
                    if h.last { break }
                }
                (n, first)
            };
            let ((), (n, first)) = tokio::join!(speaks, hears);
            println!("{name}: {n} of 96000 samples, first after {first:?}");
            assert!(n.abs_diff(96_000) < 1_300, "{name}: {n}");
        }
        // The microphone is open from the start: a voice goes, silence doesn't. Muted, nothing goes.
        assert!(host.radio_call_open() && mate.radio_call_open());
        let quiet = vec![0.0005f32; 4_800];
        let heard = async |to: &Running, s: u64| {
            let (mut n, mut lasts) = (0, 0);
            while let Ok(h) = tokio::time::timeout(Duration::from_secs(s), to.radio_call_sound()).await {
                n += h.sound.len();
                lasts += h.last as u32;
            }
            (n, lasts)
        };
        let open = async |from: &Running, loud: bool| {
            for i in 0..50 {
                from.radio_call_hears(if loud && (10..30).contains(&i) { &voice[i * 4_800..(i + 1) * 4_800] } else { &quiet }, 48_000, "Headset");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        for (from, to) in [(&host, &mate), (&mate, &host)] {
            let ((), (n, lasts)) = tokio::join!(open(from, true), heard(to, 3));
            println!("open microphone: {n} samples, {lasts} end");
            // Two seconds, a little before it, and the pause that ends it.
            assert!((40_000..56_000).contains(&n) && lasts == 1, "{n} {lasts}");
        }
        assert_eq!(tokio::join!(open(&mate, false), heard(&host, 3)).1, (0, 0));
        assert_eq!(send(format!("{b}/api/radio/call-mic"), json!({ "on": false })).await.0, 200);
        assert_eq!(tokio::join!(open(&mate, true), heard(&host, 3)).1, (0, 0));
        // Quick calls and typed words go into the call too, and nowhere else.
        if std::env::var("SCDASH_TEST_VOICE").is_ok() {
            for (act, v) in [("say", json!({ "words": "I am right behind you." })), ("press", json!({ "id": mate.app.radio.settings().calls.iter().find(|c| c.kind != "support").unwrap().id }))] {
                let (r, (n, lasts)) = tokio::join!(send(format!("{b}/api/radio/{act}"), v), heard(&host, 25));
                assert_eq!(r.0, 200, "{act}: {}", r.1);
                println!("{act}: {} -> {n} samples, {lasts} end", r.1["said"]);
                assert!(n > 16_000 && lasts == 1, "{act}: {n} {lasts}");
            }
            assert!(!host.app.radio.seen.lock().unwrap().iter().any(|s| s["who"] == "Viper"));
        }
        mate.stop().await;
        host.stop().await;
    }

    /// Command connects two pilots: only they hear each other, only while a key is down, and no message is made of it.
    /// The rest of the squad gets chatter from far away, or nothing at all.
    #[tokio::test]
    async fn two_pilots_talk_alone() {
        let ((host, a), (mate, b), (third, c)) = (app("call-host").await, app("call-mate").await, app("call-third").await);
        for (base, sign) in [(&a, "Boss"), (&b, "Viper"), (&c, "Raven")] {
            let mut s = json!(Settings { out: Out::App, ..Default::default() });
            (s["callsign"], s["hails"]["coming"]) = (json!(sign), json!("F7"));
            s["app"]["overheard"] = json!(false);
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        }
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        for (base, n) in [(&b, "Vip"), (&c, "Rav")] {
            assert_eq!(send(format!("{base}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": n })).await.0, 200);
        }
        let get = async |base: &str| reqwest::get(format!("{base}/api/command")).await.unwrap().json::<Value>().await.unwrap();
        let does = |base: &str, act: &str, v: Value| send(format!("{base}/api/command/{act}"), v);
        let sees = async |base: &str, what: &str, f: &dyn Fn(&Value) -> bool| {
            for _ in 0..80 {
                let v = get(base).await;
                if f(&v) {
                    return v;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("not in time: {what}: {}", get(base).await);
        };
        let v = sees(&a, "everybody", &|v| ["Viper", "Raven"].iter().all(|n| v["pilots"].as_array().unwrap().iter().any(|p| p["name"] == *n))).await;
        sees(&b, "the room", &|v| v["ready"] == true).await;
        let id = |n: &str| v["pilots"].as_array().unwrap().iter().find(|p| p["name"] == n).unwrap()["id"].clone();
        // Only Command connects.
        assert_eq!(does(&b, "connect", json!({ "id": id("Viper"), "to": id("Raven") })).await.0, 400);
        assert_eq!(does(&a, "connect", json!({ "id": id("Viper"), "to": id("Viper") })).await.0, 400);
        assert_eq!(does(&a, "connect", json!({ "id": id("Viper"), "to": id("Raven") })).await.0, 200);
        assert_eq!(does(&a, "connect", json!({ "id": id("Boss"), "to": id("Raven") })).await.0, 400);
        sees(&b, "the question", &|v| v["line"]["with"] == "Raven" && v["line"]["on"] == false && v["lines"] == json!([])).await;
        sees(&c, "the question", &|v| v["line"]["with"] == "Viper").await;
        mate.radio_hail(crate::hail::Reply::Coming).await;
        third.radio_hail(crate::hail::Reply::Coming).await;
        sees(&b, "the call", &|v| v["line"]["on"] == true).await;
        sees(&c, "the call", &|v| v["line"]["on"] == true).await;
        assert_eq!(get(&a).await["lines"][0]["on"], true);
        let voice: Vec<f32> = (0..48_000 * 2).map(|i| (i as f32 * 0.09).sin() * 0.1).collect();
        let says = async |r: &Running| {
            r.radio_talking(json!({ "phase": "open", "mic": "Headset" }));
            for c in voice.chunks(4_800) {
                r.radio_talk_level(c, 48_000);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            r.radio_talk(Ok(Spoken { samples: voice.clone(), rate: 48_000, mic: "Headset".into() })).await;
            assert_eq!(r.app.radio.talking.lock().unwrap()["to"], "call");
        };
        let all_of = async |r: &Running| {
            tokio::time::timeout(Duration::from_secs(8), async {
                let mut n = 0;
                loop {
                    let h = r.radio_call_sound().await;
                    n += h.sound.len();
                    if h.last {
                        return n;
                    }
                }
            })
            .await
            .expect("the voice never came to its end")
        };
        let silent = async |r: &Running| tokio::time::timeout(Duration::from_millis(400), r.radio_call_sound()).await.is_err() && sounds_at(r) == 0;
        says(&mate).await;
        assert!(all_of(&third).await.abs_diff(32_000) < 1_300);
        says(&third).await;
        assert!(all_of(&mate).await.abs_diff(32_000) < 1_300);
        assert!(silent(&host).await && silent(&mate).await && silent(&third).await);
        // Either of them ends it. After that nothing goes through, and the key makes messages again.
        let n = get(&b).await["line"]["n"].clone();
        assert_eq!(does(&b, "line", json!({ "call": n, "yes": false })).await.0, 200);
        sees(&c, "the end", &|v| v["line"].is_null()).await;
        // The host can be one of the two.
        assert_eq!(does(&a, "connect", json!({ "id": id("Boss"), "to": id("Raven") })).await.0, 200);
        let n = sees(&c, "the host's question", &|v| v["line"]["with"] == "Boss").await["line"]["n"].clone();
        assert_eq!(does(&a, "line", json!({ "call": n, "yes": true })).await.0, 200);
        third.radio_hail(crate::hail::Reply::Coming).await;
        sees(&c, "the host's call", &|v| v["line"]["on"] == true).await;
        says(&host).await;
        assert!(all_of(&third).await.abs_diff(32_000) < 1_300);
        says(&third).await;
        assert!(all_of(&host).await.abs_diff(32_000) < 1_300);
        assert!(silent(&mate).await);
        // Overheard: the third gets chatter as long as what was said, and who talks with whom, but never the voice itself.
        let mut s = get_settings(&a).await;
        s["app"]["overheard"] = json!(true);
        assert_eq!(send(format!("{a}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        sees(&b, "who talks", &|v| v["overheard"] == true && v["pairs"] == json!([[id("Boss"), id("Raven")]]) && v["lines"] == json!([]) && v["line"].is_null()).await;
        let mut told = mate.app.hub.subscribe();
        says(&third).await;
        assert!(all_of(&host).await.abs_diff(32_000) < 1_300);
        assert!(all_of(&mate).await.abs_diff(32_000) < 8_000);
        let shown = async {
            loop {
                let e = told.recv().await.unwrap();
                // The station's own words to the mate about the call before this are none of it.
                let v: Value = serde_json::from_str(&e.data).unwrap_or_default();
                if e.kind == "radio_speaker" && v["station"] != true {
                    return v;
                }
            }
        };
        let shown = tokio::time::timeout(Duration::from_secs(3), shown).await.unwrap();
        assert_eq!((&shown["who"], &shown["with"], &shown["far"], &shown["text"]), (&json!("Raven"), &json!("Boss"), &json!(true), &json!("")));
        assert!(silent(&third).await && silent(&host).await);
        assert_eq!(does(&a, "line", json!({ "call": n, "yes": false })).await.0, 200);
        sees(&c, "the end", &|v| v["line"].is_null()).await;
        // Two pilots do it themselves once one comes to the other. Whoever asks has accepted with that.
        assert_eq!(send(format!("{b}/api/radio/hail"), json!({ "do": "ask" })).await.0, 200);
        sees(&c, "the call for support", &|v| v["calls"][0]["name"] == "Viper").await;
        assert_eq!(does(&c, "connect", json!({ "id": id("Raven"), "to": id("Viper") })).await.0, 400);
        third.radio_hail(crate::hail::Reply::Coming).await;
        sees(&b, "Raven comes", &|v| v["calls"][0]["answers"][0]["what"] == "coming").await;
        assert_eq!(does(&c, "connect", json!({ "id": id("Boss"), "to": id("Viper") })).await.0, 400);
        mate.radio_direct().await;
        let v = sees(&c, "Viper's question", &|v| v["line"]["with"] == "Viper").await;
        assert_eq!((&v["line"]["asks"], &v["line"]["yes"]), (&json!(true), &json!(false)));
        assert_eq!(get(&b).await["line"]["yes"], true);
        third.radio_direct().await;
        sees(&b, "the direct call", &|v| v["line"]["on"] == true).await;
        says(&mate).await;
        assert!(all_of(&third).await.abs_diff(32_000) < 1_300);
        // The host isn't one of them, so it hears them from afar too.
        assert!(all_of(&host).await.abs_diff(32_000) < 8_000);
        third.radio_direct().await;
        sees(&b, "the end of it", &|v| v["line"].is_null()).await;
        // Only to Command, whose station can't understand anybody here: they are told, and nobody hears them.
        assert_eq!(send(format!("{b}/api/radio/only"), json!({ "on": true })).await.0, 200);
        mate.radio_talk(Ok(Spoken { samples: voice.clone(), rate: 48_000, mic: "Headset".into() })).await;
        let v = mate.app.radio.talking.lock().unwrap().clone();
        assert!(v["phase"] == "error" && v["why"].as_str().unwrap().contains("Talk to everybody instead"), "{v}");
        // Also if it comes to the host all the same.
        let Ok(inapp::Way::Member(l)) = inapp::way(&mate.app).await else { panic!("no session") };
        let clip = crate::clip::pack(&vec![0.1; TALK_RATE as usize], TALK_RATE).unwrap();
        assert!(l.voice(&Sent { callsign: "Viper".into(), raw: true, only: true, ..Default::default() }, &clip).await.is_err());
        assert!(silent(&host).await && silent(&mate).await && silent(&third).await);
        assert_eq!(send(format!("{b}/api/radio/only"), json!({ "on": false })).await.0, 200);
        // The talk button opens the program's microphone, so it says so in a browser.
        assert_eq!(send(format!("{b}/api/radio/mouth"), json!({ "on": true })).await.0, 400);
        assert!(!mate.radio_mouth());
        for r in [third, mate, host] {
            r.stop().await;
        }
    }

    async fn get_settings(base: &str) -> Value {
        reqwest::get(format!("{base}/api/radio")).await.unwrap().json::<Value>().await.unwrap()["settings"].clone()
    }

    fn sounds_at(r: &Running) -> usize {
        r.app.radio.sounds.lock().unwrap().len()
    }

    fn inapp_ready(r: &Running, n: usize) -> bool {
        r.app.radio.squad_voice.lock().unwrap().listeners() == n
    }

    /// Somebody who is only on Discord pastes where they are, says yes, and the squad sees it until they take it back.
    #[tokio::test]
    async fn people_on_discord_share_where_they_are() {
        use crate::discord_voice::{Chat, Person};
        let ((host, a), (mate, b)) = (app("paste").await, app("paste-mate").await);
        let f = fake::start().await;
        *host.app.radio.test.lock().unwrap() = Some((f.api.clone(), f.gateway.clone()));
        send(format!("{a}/api/radio/key"), json!({ "key": KEY })).await;
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        assert_eq!(send(format!("{b}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Raven" })).await.0, 200);
        let set = async |change: &dyn Fn(&mut Value)| {
            let mut s = get_settings(&a).await;
            change(&mut s);
            assert_eq!(send(format!("{a}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        };
        set(&|s| (s["guild"], s["channel"], s["out"], s["station"]["chat"]) = (json!(GUILD), json!(CHANNEL), json!("app"), json!(true))).await;
        // Only VerseLink: the bot stays out.
        let (code, e) = send(format!("{a}/api/radio/join"), json!({})).await;
        assert!(code == 400 && e["error"].as_str().unwrap().contains("Only VerseLink"), "{e}");
        set(&|s| s["out"] = json!("both")).await;
        assert_eq!(send(format!("{a}/api/radio/join"), json!({})).await.0, 200);
        until("not on", || host.app.radio.bot.try_lock().is_ok_and(|b| b.as_ref().is_some_and(Bot::on))).await;
        listening::pretend(&host.app, &[(5001, "Falcon"), (5002, "Raven")]);
        let person = |id: u64, name: &str| Person { id, name: name.into(), muted: false };
        let (falcon, raven) = (person(5001, "Falcon"), person(5002, "Raven"));
        let mut desk = pasted::Pasted::new(Chat::default());
        let pos = Pos { x: -18_930_439_540.0, y: -2_610_058_765.0, z: 3_210.0 };
        // Raven is in VerseLink and shares it there.
        assert!(desk.came(&host.app, &raven, pos, "").await.unwrap().contains("in VerseLink too"));
        let row = async |who: &str| {
            let v: Value = reqwest::get(format!("{b}/api/command")).await.unwrap().json().await.unwrap();
            (v["pilots"].as_array().unwrap().iter().find(|p| p["name"] == who).cloned().unwrap_or(Value::Null), v["discord"].clone())
        };
        let sees = async |what: &str, ok: &dyn Fn(&Value) -> bool| {
            for _ in 0..100 {
                if ok(&row("Falcon").await.0) { return; }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("{what}: {}", row("Falcon").await.0);
        };
        // A pilot who doesn't command sees who is there from Discord, without Discord's number.
        sees("not listed", &|p| p["app"] == false && p["voice"] == true && p["share"].is_null()).await;
        assert!(!row("Falcon").await.0.to_string().contains("5001") && row("Falcon").await.1["tell"] == true);
        let l = desk.came(&host.app, &falcon, pos, "").await.unwrap();
        assert!(l.contains("May the squad") && l.contains("star system"), "{l}");
        assert!(desk.said(&host.app, &falcon, "tell everybody that I am late for dinner", false).await.is_none());
        assert!(desk.said(&host.app, &falcon, "yes", true).await.unwrap().contains("which star system"));
        assert!(row("Falcon").await.0["share"].is_null());
        let l = desk.said(&host.app, &falcon, "Stanton", true).await.unwrap();
        assert!(l.starts_with("All wings, this is Command: Falcon is in Stanton. Their position is on your map.") && l.contains("forget my position"), "{l}");
        sees("no position", &|p| p["share"]["pos"]["x"] == pos.x && p["share"]["system"] == "Stanton").await;
        // The next one goes straight to the map, and not aloud each time.
        assert!(desk.came(&host.app, &falcon, Pos { x: pos.x + 5e6, ..pos }, "").await.is_none());
        sees("it didn't move", &|p| p["share"]["pos"]["x"] == pos.x + 5e6).await;
        assert!(desk.said(&host.app, &falcon, "forget my position", false).await.unwrap().contains("is gone"));
        sees("still there", &|p| p["share"].is_null()).await;
        // No is no.
        desk.came(&host.app, &falcon, pos, "Stanton").await.unwrap();
        assert!(desk.said(&host.app, &falcon, "no", true).await.unwrap().contains("forgot") && !desk.waits(5001));
        // Whoever leaves the channel takes their position along.
        desk.came(&host.app, &falcon, pos, "Stanton").await.unwrap();
        assert!(desk.said(&host.app, &falcon, "yes", false).await.unwrap().contains("Stanton"));
        sees("no position again", &|p| p["share"]["pos"].is_object()).await;
        listening::pretend(&host.app, &[(5002, "Raven")]);
        sees("still listed", &|p| p.is_null()).await;
        listening::pretend(&host.app, &[(5001, "Falcon"), (5002, "Raven")]);
        sees("it came back", &|p| p["app"] == false && p["share"].is_null()).await;
        // Only VerseLink again: the bot leaves.
        set(&|s| s["out"] = json!("app")).await;
        assert!(host.app.radio.bot.lock().await.is_none());
        for r in [mate, host] {
            r.stop().await;
        }
    }

    #[tokio::test]
    async fn the_squad_leaves_the_copilot_alone() {
        let (r, base) = app("quiet").await;
        let mut events = r.app.hub.subscribe();
        r.radio_pressed(99).await;
        r.app.hub.squad("Viper is on the way.");
        let mut shown = 0;
        // The game's data never stops coming, so by the clock.
        let end = tokio::time::Instant::now() + Duration::from_millis(2_500);
        while let Ok(Ok(e)) = tokio::time::timeout_at(end, events.recv()).await {
            assert!(!(e.kind == "say" && !e.data.contains("\"kind\":\"alert\"")) && e.kind != "ai", "{} {}", e.kind, e.data);
            shown += (e.kind == "radio_speaker" && e.data.contains("\"station\":true")) as u32;
        }
        assert!(shown >= 1);
        // And no key wakes both.
        let mut s = get_settings(&base).await;
        s["calls"][0]["key"] = json!("F7");
        assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        assert!(uses(&r.app, "F7").unwrap().contains("squad call") && uses(&r.app, "F9").is_none());
        r.stop().await;
    }

    #[tokio::test]
    async fn a_key_counts_a_kill() {
        let (r, base) = app("kills").await;
        let mut s = get_settings(&base).await;
        s["killKey"] = json!("F7");
        s["calls"].as_array_mut().unwrap().push(json!({ "id": 40, "kind": "down", "key": "F10" }));
        assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        assert!(uses(&r.app, "F7").unwrap().contains("counting a kill"));
        let total = || kills_view(&r.app)["total"].as_u64().unwrap();
        assert!(matches!(r.radio_extra_key(|k| k == "F7"), Some(RadioKey::Kill)));
        r.radio_kill();
        r.radio_kill();
        assert_eq!(total(), 2, "two quick presses are two kills");
        let id = r.app.radio.key(wall_ms(), |k| k == "F10").unwrap();
        r.radio_pressed(id).await;
        assert_eq!(total(), 3, "Target down counts too");
        let other = r.app.radio.settings().calls[0].id;
        r.radio_pressed(other).await;
        assert_eq!(total(), 3);
        let mut s = get_settings(&base).await;
        s["calls"].as_array_mut().unwrap().last_mut().unwrap()["kill"] = json!(false);
        assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        r.radio_pressed(id).await;
        assert_eq!(total(), 3, "switched off");
        // Told aloud, only while the player wants that.
        r.overheard("I got a kill", 800).await;
        assert_eq!(total(), 3);
        r.app.hub.settings.write().unwrap().alerts.kill_words = true;
        tokio::time::sleep(Duration::from_millis(3_100)).await;
        r.overheard("I got two kills", 800).await;
        assert_eq!(total(), 5);
        assert!(!in_squad(&r.app));
        assert_eq!(send(format!("{base}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await.0, 200);
        assert!(in_squad(&r.app));
        r.stop().await;
    }

    #[tokio::test]
    async fn a_roleplay_card_goes_out_without_the_game_in_it() {
        let (r, base) = app("card").await;
        let mut s = get_settings(&base).await;
        s["callsign"] = json!("Viper");
        s["cardKey"] = json!("F10");
        assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        assert!(matches!(r.radio_extra_key(|k| k == "F10"), Some(RadioKey::Card)));
        r.app.hub.settings.write().unwrap().roleplay = crate::roleplay::Settings { on: true, reports_to: "Talon lead".into(), ..Default::default() };
        assert_eq!(send(format!("{base}/api/roleplay"), json!({ "show": "send" })).await.0, 400, "no card yet");
        tokio::time::sleep(GAP).await;
        while r.app.hub.last_frame_value().is_none() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let mut events = r.app.hub.subscribe();
        assert_eq!(send(format!("{base}/api/roleplay"), json!({ "show": "report" })).await.0, 200);
        let shown = loop {
            let e = events.recv().await.unwrap();
            if e.kind == "roleplay" {
                break serde_json::from_str::<Value>(&e.data).unwrap();
            }
        };
        let say = shown["say"].as_str().unwrap();
        assert!(say.starts_with("Talon lead, Viper. ") && shown["key"] == "F10", "{shown}");
        // Without the voices nothing can be said, but the words are the ones that were shown.
        let s = r.app.radio.settings();
        assert_eq!(s.card(&Call::default(), say).unwrap().text, say);
        let (code, v) = send(format!("{base}/api/roleplay"), json!({ "show": "send" })).await;
        assert!(code == 200 && v["said"] == say || code == 400 && v["error"].as_str().unwrap().contains("voices"), "{v}");
        r.stop().await;
    }

    #[tokio::test]
    async fn one_press_asks_the_station_to_land() {
        let (r, base) = app("landing").await;
        let said = || r.app.radio.seen.lock().unwrap().iter().map(|e| e["text"].as_str().unwrap_or("").to_owned()).collect::<Vec<_>>().join(" | ");
        let mut s = get_settings(&base).await;
        s["callsign"] = json!("Viper");
        s["landing"] = json!({ "auto": true, "key": "F10", "bound": false });
        assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        assert!(uses(&r.app, "F10").unwrap().contains("landing request"));
        assert!(matches!(r.radio_extra_key(|k| k == "F10"), Some(RadioKey::Landing)));
        // On foot there is nothing to land. The game's frames are ours from here.
        r.app.source.stop();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let frame = |ship: bool, down: bool| {
            let mut f = json!({ "actor": { "state": { "location": { "hierarchy": [{ "id": "a", "display_name": "Stanton" }, { "id": "b", "display_name": "Area18" }] } } } });
            if ship {
                f["vehicle"] = json!({ "state": { "flight": { "state": { "is_landed": down } } } });
            }
            f
        };
        r.app.hub.frame(&frame(false, false));
        assert!(landing::request(&r.app, landing::By::Key, None).await.unwrap_err().contains("ship"));
        tokio::time::timeout(Duration::from_secs(8), async { while landing::at(&r.app).as_deref() != Some("Area18") { tokio::time::sleep(Duration::from_millis(100)).await } }).await.expect("knows the place");
        assert_eq!(asked::called(&r.app), "Area18 Control");
        // The game has the key too: nothing is sent, and the station still answers, once.
        let mut s = get_settings(&base).await;
        s["landing"]["bound"] = json!(true);
        assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        r.app.hub.frame(&frame(true, true));
        let a = landing::request(&r.app, landing::By::Key, None).await.unwrap();
        assert_eq!((&a["sent"], &a["ask"]), (&json!(false), &json!("takeoff")));
        assert!(landing::request(&r.app, landing::By::Key, None).await.is_err(), "not twice");
        tokio::time::timeout(Duration::from_secs(5), async { while !said().contains("Viper, Area18 Control.") { tokio::time::sleep(Duration::from_millis(50)).await } }).await.expect("answers");
        assert!(said().contains("Area18 Control, Viper,"), "{}", said());
        // Coming in: control checks, grants, and says welcome once they stand.
        // Just lifted off, the same key still asks to leave. Once they flew away it asks to land.
        tokio::time::sleep(Duration::from_secs(7)).await;
        let away = |speed: f64| { let mut f = frame(true, false); f["vehicle"]["state"]["flight"]["instruments"] = json!({ "speed": speed }); f };
        r.app.hub.frame(&away(10.0));
        *r.app.radio.place.asked_for_test() = None;
        assert_eq!(landing::request(&r.app, landing::By::Key, None).await.unwrap()["ask"], "takeoff");
        r.app.hub.frame(&away(150.0));
        tokio::time::timeout(Duration::from_secs(8), async { while landing::view(&r.app)["ask"] != "land" { tokio::time::sleep(Duration::from_millis(100)).await } }).await.expect("comes in");
        r.app.radio.seen.lock().unwrap().clear();
        *r.app.radio.place.asked_for_test() = None;
        assert_eq!(landing::request(&r.app, landing::By::Key, None).await.unwrap()["ask"], "land");
        tokio::time::timeout(Duration::from_secs(40), async { while !said().contains("granted") { tokio::time::sleep(Duration::from_millis(100)).await } }).await.expect("grants");
        assert!(said().contains("hold on") && !said().contains("elcome"), "{}", said());
        r.app.hub.frame(&frame(true, true));
        tokio::time::timeout(Duration::from_secs(20), async { while !said().contains("Area18.") && !said().contains("Area18 is yours") { tokio::time::sleep(Duration::from_millis(100)).await } }).await.expect("welcomes");
        // Asked again and again: the pilot gets impatient, and control has a reason each time.
        r.app.radio.seen.lock().unwrap().clear();
        *r.app.radio.place.asked_for_test() = None;
        for _ in 0..3 {
            assert_eq!(landing::request(&r.app, landing::By::Key, None).await.unwrap()["ask"], "takeoff");
            tokio::time::sleep(Duration::from_secs(9)).await;
        }
        println!("{}", said());
        let n = r.app.radio.seen.lock().unwrap().iter().filter(|e| e["text"].as_str().unwrap_or("").starts_with("Area18 Control, Viper")).count();
        assert!(n == 3, "{}", said());
        // And they are out.
        r.app.hub.frame(&away(60.0));
        tokio::time::timeout(Duration::from_secs(20), async { while !["Clear skies", "ly safe", "Come back", "next time"].iter().any(|w| r.app.radio.seen.lock().unwrap()[0]["text"].as_str().unwrap_or("").contains(w)) { tokio::time::sleep(Duration::from_millis(100)).await } }).await.expect("says goodbye");
        println!("{}", said());
        // In words, somewhere that the game doesn't name: it counts like the key, and the player's own station answers.
        let mut f = frame(true, true);
        f["actor"]["state"]["location"]["hierarchy"] = json!([{ "id": "a", "display_name": "Stanton" }]);
        r.app.hub.frame(&f);
        tokio::time::timeout(Duration::from_secs(40), async { while landing::at(&r.app).is_some() { tokio::time::sleep(Duration::from_millis(100)).await } }).await.expect("gone");
        r.app.radio.seen.lock().unwrap().clear();
        *r.app.radio.place.asked_for_test() = None;
        hails::understood(&r.app, "Command, request takeoff.", Duration::ZERO).await;
        tokio::time::timeout(Duration::from_secs(20), async { while !said().contains("Viper, Command.") { tokio::time::sleep(Duration::from_millis(50)).await } }).await.expect("answers");
        // The replaced game takes no requests from here, and that is shown.
        println!("{} {}", said(), landing::view(&r.app)["last"]);
        assert!(!said().contains("Command, Viper,") && landing::view(&r.app)["last"]["text"].as_str().unwrap().len() > 10);
        // On foot they are told why not.
        r.app.hub.frame(&frame(false, false));
        r.app.radio.seen.lock().unwrap().clear();
        hails::understood(&r.app, "Command, request landing.", Duration::ZERO).await;
        assert!(said().contains("Sit down in your ship first."), "{}", said());
        // In a squad the others would hear where the player is, so their own station stays.
        assert_eq!(send(format!("{base}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await.0, 200);
        assert_eq!(landing::own_station(&r.app).name, "Command");
        r.stop().await;
    }

    #[tokio::test]
    async fn squadmates_need_the_host_to_open_the_bot() {
        let ((host, a), (mate, b)) = (app("host").await, app("mate").await);
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        let (code, _) = send(format!("{b}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Mate" })).await;
        assert_eq!(code, 200);
        let mut s = json!(Settings::default());
        s["out"] = json!("squad");
        send(format!("{b}/api/radio/save"), json!({ "settings": s })).await;
        let (code, e) = send(format!("{b}/api/radio/press"), json!({ "id": 1 })).await;
        assert!(code == 400 && e["error"].as_str().unwrap().contains("isn't open"), "{e}");
        host.stop().await;
        mate.stop().await;
    }

    /// A squadmate asks for support, two others hear of it, one comes and gets the position, the other never does.
    #[tokio::test]
    async fn a_call_for_support_goes_round() {
        let ((host, a), (mate, b), (third, c)) = (app("hail-host").await, app("hail-mate").await, app("hail-third").await);
        for (base, sign) in [(&a, "Boss"), (&b, "Viper"), (&c, "Raven")] {
            let mut s = json!(Settings::default());
            s["callsign"] = json!(sign);
            s["hails"]["coming"] = json!("F7");
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        }
        let ask = |base: &str, v: Value| send(format!("{base}/api/radio/hail"), v);
        let (code, e) = ask(&b, json!({ "do": "ask" })).await;
        assert!(code == 400 && e["error"].as_str().unwrap().contains("Nobody would hear it"), "{e}");
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        for (base, n) in [(&b, "Vip"), (&c, "Rav")] {
            assert_eq!(send(format!("{base}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": n })).await.0, 200);
        }
        assert_eq!(reqwest::Client::new().post(format!("http://127.0.0.1:{}/squad/hail", h["port"])).json(&json!({ "do": "list" })).send().await.unwrap().status(), 401);
        tokio::time::sleep(Duration::from_millis(500)).await;
        // Before the call nothing of a typed position goes anywhere.
        assert!(!hails::wants_spot(&mate.app));
        let (code, v) = ask(&b, json!({ "do": "ask", "words": "Engine is dead on Daymar" })).await;
        assert!(code == 200 && v["hails"]["hails"][0]["mine"] == true, "{v}");
        assert!(hails::wants_spot(&mate.app));
        for base in [&a, &c] {
            let v = wait(base, "the call", |v| v["hails"]["hails"][0]["name"] == "Viper").await;
            assert!(v["hails"]["hails"][0]["words"] == "Engine is dead on Daymar" && v["hails"]["hails"][0]["on"] == "Daymar", "{v}");
        }
        let line = "Coordinates: x:-18930439540.0 y:-2610058765.0 z:3210.0";
        let pos = crate::nav::parse(line).unwrap();
        // The player's own planet, ship and place, as the game tells them, are on their fix. They must not come along.
        hails::spot(&mate.app, pos, wall_ms() - 2_000).await.unwrap();
        wait(&a, "that there is a position", |v| v["hails"]["hails"][0]["spot"] == true).await;
        let secret = "18930439540";
        let sees = async |base: &str| {
            let mut all = String::new();
            for x in ["radio", "nav", "squad"] {
                all += &reqwest::get(format!("{base}/api/{x}")).await.unwrap().text().await.unwrap();
            }
            all.contains(secret)
        };
        assert!(!sees(&a).await && !sees(&c).await);
        // Raven's own waypoint before that.
        third.app.nav.lock().unwrap().hail_spot("Old", "", pos, 5).unwrap();
        let old = third.app.nav.lock().unwrap().view(0)["bookmarks"][0]["id"].as_u64();
        third.app.nav.lock().unwrap().set_target(old).unwrap();
        assert!(matches!(third.radio_extra_key(|k| k == "F7"), Some(RadioKey::Hail(crate::hail::Reply::Coming))));
        third.radio_hail(crate::hail::Reply::Coming).await;
        let v = wait(&b, "the answer", |v| v["hails"]["hails"][0]["answers"][0]["what"] == "coming").await;
        assert_eq!(v["hails"]["hails"][0]["answers"][0]["name"], "Raven");
        let goes = || { let n = third.app.nav.lock().unwrap(); n.target().map(|t| (t.name.clone(), t.pos, t.place.clone(), t.path.clone())) };
        assert_eq!(goes(), Some(("Viper needs support".into(), pos, String::new(), vec![])));
        assert!(!sees(&a).await && a != c);
        // A newer position moves the mark; there is still one.
        hails::spot(&mate.app, Pos { x: pos.x + 900.0, ..pos }, wall_ms()).await.unwrap();
        until("no new position", || goes().is_some_and(|g| g.1.x == pos.x + 900.0)).await;
        assert_eq!(third.app.nav.lock().unwrap().view(0)["bookmarks"].as_array().unwrap().len(), 2);
        // It is nobody else's to share.
        let id = third.app.nav.lock().unwrap().target().unwrap().id;
        assert!(third.app.nav.lock().unwrap().share(id, "x", "").is_err());
        // The host can't come. Then the mate no longer needs anybody.
        assert_eq!(ask(&a, json!({ "do": "answer", "answer": "no" })).await.0, 200);
        assert!(!sees(&a).await);
        assert_eq!(ask(&b, json!({ "do": "over" })).await.0, 200);
        wait(&c, "the end", |v| v["hails"]["hails"][0]["done"] == "over").await;
        until("the mark stays", || goes().is_some_and(|g| g.0 == "Old needs support")).await;
        assert!(!hails::wants_spot(&mate.app));
        // Leaving takes everything along.
        send(format!("{c}/api/squad/leave"), json!({})).await;
        assert_eq!(hails::view(&third.app)["hails"], json!([]));
        for r in [third, mate, host] {
            r.stop().await;
        }
    }

    /// A position typed while the own call is open waits for a yes. And the switch that keeps every position here.
    #[tokio::test]
    async fn a_position_waits_for_a_yes_and_one_switch_stops_them_all() {
        let ((host, a), (mate, b)) = (app("pos-host").await, app("pos-mate").await);
        for (base, sign) in [(&a, "Boss"), (&b, "Viper")] {
            let mut s = json!(Settings::default());
            s["callsign"] = json!(sign);
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        }
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        assert_eq!(send(format!("{b}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Vip" })).await.0, 200);
        let hail = |base: &str, v: Value| send(format!("{base}/api/radio/hail"), v);
        let pos = crate::nav::parse("Coordinates: x:-18930439540.0 y:-2610058765.0 z:3210.0").unwrap();
        let asks = || position::view(&mate.app);
        // What the host has of it.
        let there = async || { tokio::time::sleep(Duration::from_millis(600)).await; hails::view(&host.app)["hails"][0]["spot"] == true };
        tokio::time::sleep(Duration::from_millis(500)).await;
        // No call, no question, nothing to say yes to.
        command::typed(&mate.app, pos, wall_ms()).await;
        assert!(asks().is_null());
        assert_eq!(hail(&b, json!({ "do": "position", "on": true })).await.0, 400);
        assert_eq!(hail(&b, json!({ "do": "ask", "words": "Engine is dead" })).await.0, 200);
        wait(&a, "the call", |v| v["hails"]["hails"][0]["name"] == "Viper").await;
        // Typed: it asks, and nothing has gone. A no, or other words, send nothing.
        command::typed(&mate.app, pos, wall_ms()).await;
        assert!(asks()["keys"] == true && !there().await);
        assert!(!position::said(&mate.app, "yes, he is here", false).await && !asks().is_null());
        assert_eq!(hail(&b, json!({ "do": "position", "on": false })).await.0, 200);
        assert!(asks().is_null() && !there().await);
        // "On my way" on the keys is a yes, once.
        command::typed(&mate.app, pos, wall_ms()).await;
        mate.radio_hail(crate::hail::Reply::Coming).await;
        assert!(asks().is_null() && there().await);
        // The next one asks again, and the switch forgets it and takes back what was sent.
        command::typed(&mate.app, pos, wall_ms()).await;
        assert!(!asks().is_null());
        let share = |on: bool| send(format!("{b}/api/positions"), json!({ "share": on }));
        let (code, v) = share(false).await;
        assert!(code == 200 && v["note"].is_null() && asks().is_null() && !there().await, "{v}");
        command::typed(&mate.app, pos, wall_ms()).await;
        assert!(asks().is_null() && hails::spot(&mate.app, pos, wall_ms()).await.is_err() && !there().await);
        assert_eq!(send(format!("{b}/api/command/share"), json!({ "yes": true, "system": "Stanton" })).await.0, 400);
        for (url, v) in [("nav/share", json!({ "id": 1 })), ("nav/list_write", json!({ "spots": [] }))] {
            let (code, v) = send(format!("{b}/api/{url}"), v).await;
            assert!(code == 403 && v["error"] == position::OFF, "{url}: {v}");
        }
        // Back on: the squad gets it after the agreement, and so do those who come, without a question.
        assert_eq!(share(true).await.0, 200);
        assert_eq!(send(format!("{b}/api/command/share"), json!({ "yes": true, "system": "Stanton" })).await.0, 200);
        command::typed(&mate.app, pos, wall_ms()).await;
        assert!(asks().is_null() && there().await);
        let placed = async || { tokio::time::sleep(Duration::from_millis(600)).await; command::view(&host.app).await["pilots"].as_array().unwrap().iter().any(|p| p["name"] == "Viper" && !p["share"].is_null()) };
        assert!(placed().await);
        assert_eq!(share(false).await.0, 200);
        assert!(!placed().await && !there().await && !command::sharing(&mate.app));
        // The question goes with the call. And while somebody else calls, the keys are for them.
        assert_eq!(share(true).await.0, 200);
        command::typed(&mate.app, pos, wall_ms()).await;
        assert_eq!(hail(&a, json!({ "do": "ask", "words": "Me too" })).await.0, 200);
        until("the keys stay", || asks()["keys"] == false).await;
        mate.radio_hail(crate::hail::Reply::Coming).await;
        assert!(!asks().is_null());
        assert_eq!(hail(&b, json!({ "do": "over" })).await.0, 200);
        until("the question stays", || asks().is_null()).await;
        for r in [mate, host] {
            r.stop().await;
        }
    }

    /// Shared positions: only after a yes, only what was typed, and gone when they stop. Who said what: only for the station.
    #[tokio::test]
    async fn the_command_screen_goes_round() {
        let ((host, a), (mate, b), (third, c)) = (app("cmd-host").await, app("cmd-mate").await, app("cmd-third").await);
        for (base, sign) in [(&a, "Boss"), (&b, "Viper"), (&c, "Raven")] {
            let mut s = json!(Settings::default());
            s["callsign"] = json!(sign);
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        }
        let get = async |base: &str| reqwest::get(format!("{base}/api/command")).await.unwrap().json::<Value>().await.unwrap();
        let does = |base: &str, act: &str, v: Value| send(format!("{base}/api/command/{act}"), v);
        let wait_for = async |base: &str, what: &str, f: &dyn Fn(&Value) -> bool| {
            for _ in 0..80 {
                let v = get(base).await;
                if f(&v) {
                    return v;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("not in time: {what}: {}", get(base).await);
        };
        assert_eq!(does(&a, "share", json!({ "yes": true, "system": "Stanton" })).await.0, 400);
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        for (base, n) in [(&b, "Vip"), (&c, "Rav")] {
            assert_eq!(send(format!("{base}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": n })).await.0, 200);
        }
        let all3 = |v: &Value| v["pilots"].as_array().is_some_and(|p| ["Boss", "Viper", "Raven"].iter().all(|n| p.iter().any(|p| p["name"] == *n)));
        for base in [&a, &b, &c] {
            wait_for(base, "everybody", &all3).await;
        }
        let row = |v: &Value, n: &str| v["pilots"].as_array().unwrap().iter().find(|p| p["name"] == n).cloned().unwrap_or_default();
        let pos = crate::nav::parse("Coordinates: x:-18930439540.0 y:-2610058765.0 z:3210.0").unwrap();
        let km = |k: f64| Pos { x: pos.x + k * 1000.0, ..pos };
        // Without a yes nothing goes anywhere, not even when the player types it.
        assert_eq!(does(&b, "share", json!({ "system": "Stanton" })).await.0, 400);
        assert_eq!(does(&b, "share", json!({ "yes": true, "system": "Earth" })).await.0, 400);
        command::typed(&mate.app, pos, wall_ms()).await;
        assert!(!command::sharing(&mate.app) && row(&get(&a).await, "Viper")["share"].is_null());
        // Viper and Raven agree and type.
        for (base, r, p) in [(&b, &mate, pos), (&c, &third, km(500.0))] {
            let (code, v) = does(base, "share", json!({ "yes": true, "system": "Stanton" })).await;
            assert!(code == 200 && v["sharing"]["system"] == "Stanton", "{v}");
            command::typed(&r.app, p, wall_ms() - 3_000).await;
        }
        for base in [&a, &b, &c] {
            let v = wait_for(base, "both positions", &|v| ["Viper", "Raven"].iter().all(|n| row(v, n)["share"]["pos"].is_object())).await;
            assert!(row(&v, "Boss")["share"].is_null(), "{v}");
        }
        assert_eq!(row(&get(&b).await, "Raven")["far"]["me"]["m"], 500_000.0);
        // A call: the log is only for the host, and says whose app got it.
        assert_eq!(send(format!("{b}/api/radio/hail"), json!({ "do": "ask", "words": "Engine is dead" })).await.0, 200);
        let v = wait_for(&a, "that all got it", &|v| v["log"][1]["not"] == json!([]) && v["log"][1]["got"].as_array().is_some_and(|g| g.len() == 3)).await;
        let id = v["calls"][0]["id"].clone();
        assert!(v["commands"] == true && v["log"][0]["from"] == "Viper" && v["log"][0]["text"] == "Engine is dead" && row(&v, "Raven")["far"][id.to_string()]["m"] == 500_000.0, "{v}");
        let v = wait_for(&c, "the call", &|v| v["calls"][0]["name"] == "Viper").await;
        assert!(v["log"].is_null() && v["commands"] == false, "{v}");
        let raven = row(&v, "Raven")["id"].clone();
        for act in ["say", "again", "close"] {
            assert_eq!(does(&c, act, json!({ "call": id, "text": "Hi" })).await.0, 400);
        }
        assert_eq!(does(&c, "control", json!({ "id": raven, "yes": true })).await.0, 400);
        assert_eq!(reqwest::get(format!("{c}/api/command/load")).await.unwrap().status(), 400);
        assert_eq!(reqwest::get(format!("{a}/api/command/load")).await.unwrap().status(), 200);
        // Command tells Raven. Only Raven reads it.
        assert_eq!(does(&a, "say", json!({ "call": id, "to": raven, "text": "You're nearest. Can you go?" })).await.0, 200);
        wait_for(&c, "the note", &|v| v["notes"][0]["text"] == "You're nearest. Can you go?").await;
        assert_eq!(get(&b).await["notes"], json!([]));
        send(format!("{c}/api/radio/hail"), json!({ "do": "answer", "answer": "coming" })).await;
        let v = wait_for(&a, "the answer", &|v| v["calls"][0]["answers"][0]["what"] == "coming").await;
        let last = v["log"].as_array().unwrap().last().unwrap().clone();
        assert!(last["to"] == json!(["Viper"]) && last["text"] == "Raven is on the way." && last["voice"] == "none", "{v}");
        // The host puts Raven at the station.
        assert_eq!(does(&a, "control", json!({ "id": raven, "yes": true })).await.0, 200);
        let v = wait_for(&c, "the station", &|v| v["commands"] == true && v["log"].is_array()).await;
        assert!(v["log"].as_array().unwrap().iter().any(|s| s["text"] == "You're nearest. Can you go?"), "{v}");
        assert_eq!(get(&b).await["log"], Value::Null);
        // The boss makes Viper the waypoint; it follows a new position, and goes when Viper stops.
        let viper = row(&get(&a).await, "Viper")["id"].clone();
        let (code, v) = does(&a, "go", json!({ "id": viper })).await;
        assert!(code == 200 && v["waypoint"] == viper, "{v}");
        let goes = || host.app.nav.lock().unwrap().target().map(|t| (t.name.clone(), t.pos.x));
        assert_eq!(goes(), Some(("Viper".into(), pos.x)));
        let spot = host.app.nav.lock().unwrap().target().unwrap().id;
        assert!(host.app.nav.lock().unwrap().share(spot, "x", "").is_err());
        command::typed(&mate.app, km(9.0), wall_ms()).await;
        until("the waypoint stays behind", || goes().is_some_and(|g| g.1 == km(9.0).x)).await;
        assert_eq!(does(&b, "unshare", json!({})).await.0, 200);
        assert!(!command::sharing(&mate.app));
        for base in [&a, &c] {
            wait_for(base, "no position", &|v| row(v, "Viper")["share"].is_null()).await;
        }
        until("the waypoint is gone", || goes().is_none()).await;
        // Raven at the station ends the call; whoever leaves takes everything along.
        assert_eq!(does(&c, "close", json!({ "call": id })).await.0, 200);
        wait_for(&b, "the end", &|v| v["calls"][0]["done"] == "over").await;
        send(format!("{c}/api/squad/leave"), json!({})).await;
        assert!(!command::sharing(&third.app));
        let v = get(&c).await;
        assert!(v["role"] == "none" && v["pilots"] == json!([]) && v["log"].is_null(), "{v}");
        wait_for(&a, "Raven gone", &|v| v["pilots"].as_array().unwrap().len() == 2).await;
        for r in [third, mate, host] {
            r.stop().await;
        }
    }

    /// The player's own call is theirs also when it comes by voice under another name, and never offered to them, except in a test.
    #[tokio::test]
    async fn an_own_call_is_not_offered_to_oneself() {
        let ((host, a), (mate, b)) = (app("own-host").await, app("own-mate").await);
        for (base, sign, discord) in [(&a, "Eagle One", ""), (&b, "Viper", "viper_99")] {
            let mut s = json!(Settings::default());
            (s["callsign"], s["discordName"]) = (json!(sign), json!(discord));
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        }
        let ask = |base: &str, v: Value| send(format!("{base}/api/radio/hail"), v);
        let hail = |r: &Running| hails::view(&r.app)["hails"][0].clone();
        let says = async |name: &str, text: &str| {
            let p = crate::discord_voice::Person { id: name.len() as u64, name: name.into(), muted: false };
            hails::told(&host.app, &p, text, |n| async move { format!("{n} said more.") }).await.map(|t| t.0)
        };
        // Alone, without a bot or a session: the whole round, from the call to the waypoint.
        assert_eq!(ask(&a, json!({ "do": "ask" })).await.0, 400);
        let (code, v) = ask(&a, json!({ "do": "test", "on": true })).await;
        assert!(code == 200 && v["canHail"] == true && v["hails"]["test"] == true, "{v}");
        assert_eq!(ask(&a, json!({ "do": "ask", "words": "I'm on Daymar" })).await.0, 200);
        let pos = Pos { x: -18930439540.0, y: -2610058765.0, z: 3210.0 };
        hails::spot(&host.app, pos, wall_ms()).await.unwrap();
        assert!(host.app.nav.lock().unwrap().target().is_none());
        host.radio_hail(crate::hail::Reply::Coming).await;
        assert_eq!(host.app.nav.lock().unwrap().target().unwrap().pos, pos);
        assert_eq!(hail(&host)["answers"][0]["what"], "coming");
        assert_eq!(ask(&a, json!({ "do": "test", "on": false })).await.0, 200);
        assert!(hail(&host)["done"] == "over" && host.app.nav.lock().unwrap().target().is_none());
        *host.app.radio.hails.board.lock().unwrap() = Default::default();

        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        assert_eq!(send(format!("{b}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Vip" })).await.0, 200);
        until("the host doesn't know the names", || !host.app.radio.hails.names.lock().unwrap().is_empty()).await;
        // Under their callsign they are known.
        let t = says("eagle one", "I need support").await.unwrap();
        assert!(t.contains("Eagle One requests support.") && hail(&host)["mine"] == true, "{t}");
        until("the squadmate doesn't hear of it", || hail(&mate)["name"] == "Eagle One" && hail(&mate)["mine"] == false).await;
        // The squadmate by their name in Discord.
        assert_eq!(says("viper_99", "on my way").await.unwrap(), "Eagle One, Command. Your call was answered. Viper is on the way.");
        until("it isn't the squadmate who comes", || hail(&mate)["my"] == "coming").await;
        assert_eq!(says("Eagle One", "I don't need support any more").await.unwrap(), "All wings, this is Command: Eagle One no longer needs support. Thank you.");
        // Under a name that nobody told the station: offered, until the player says that it is them.
        *host.app.radio.hails.board.lock().unwrap() = Default::default();
        says("rookie", "I need support").await.unwrap();
        assert!(hail(&host)["mine"] == false && hail(&host)["voice"] == true);
        assert_eq!(ask(&a, json!({ "do": "me", "id": hail(&host)["id"] })).await.0, 200);
        assert!(hail(&host)["mine"] == true && hail(&host)["name"] == "Eagle One" && host.app.radio.settings().discord_name == "rookie");
        assert_eq!(says("Rookie", "cancel my call").await.unwrap(), "All wings, this is Command: Eagle One no longer needs support.");
        // A squadmate's test stays with them.
        *host.app.radio.hails.board.lock().unwrap() = Default::default();
        assert_eq!(ask(&b, json!({ "do": "test", "on": true })).await.0, 200);
        assert_eq!(ask(&b, json!({ "do": "ask" })).await.0, 200);
        assert!(hail(&mate)["test"] == true && hails::view(&host.app)["hails"] == json!([]), "{}", hails::view(&host.app));
        assert!(says("eagle one", "on my way").await.is_none());
        mate.radio_hail(crate::hail::Reply::Hold).await;
        assert_eq!(hail(&mate)["my"], "hold");
        mate.stop().await;
        host.stop().await;
    }

    #[tokio::test]
    async fn the_microphone_must_be_on_before_a_call_goes_there() {
        let (r, base) = app("mic").await;
        let mut s = json!(Settings::default());
        s["out"] = json!("mic");
        s["station"]["on"] = json!(true);
        let (code, v) = send(format!("{base}/api/radio/save"), json!({ "settings": s })).await;
        assert!(code == 200 && v["mic"].is_null() && v["answers"]["2"].as_array().unwrap().len() == 2, "{v}");
        let why = |e: Value| e["error"].as_str().unwrap().to_owned();
        assert!(why(send(format!("{base}/api/radio/press"), json!({ "id": 1 })).await.1).contains("on Windows"));
        tokio::time::sleep(GAP).await;
        r.set_radio_mic(json!({ "phase": "off" }));
        assert!(why(send(format!("{base}/api/radio/press"), json!({ "id": 1 })).await.1).contains("Switch it on"));
        tokio::time::sleep(GAP).await;
        // On: only the voices are missing now, and nothing was put in the cable meanwhile.
        r.set_radio_mic(json!({ "phase": "on" }));
        assert!(why(send(format!("{base}/api/radio/press"), json!({ "id": 1 })).await.1).contains("voices"));
        assert!(r.radio_over_mic().is_none());
        // Settings from 0.4.192 have none of the new parts.
        let old: Settings = serde_json::from_value(json!({ "callsign": "Talon two", "out": "squad", "calls": [{ "id": 1, "kind": "copy", "words": "ready" }] })).unwrap();
        assert!(!old.mic.on && !old.station.on && old.cleaned().unwrap().calls[0].reply == Words::Ready);
        r.stop().await;
    }

    /// Whatever the player says to the station, it answers: with a bot that the squad may not use, again soon after, and alone.
    #[tokio::test]
    #[ignore]
    async fn the_station_never_ignores_the_player() {
        let (host, a) = app("answers").await;
        let f = fake::start().await;
        *host.app.radio.test.lock().unwrap() = Some((f.api.clone(), f.gateway.clone()));
        send(format!("{a}/api/radio/key"), json!({ "key": KEY })).await;
        let mut s = json!(Settings::default());
        for (k, v) in [("guild", json!(GUILD)), ("channel", json!(CHANNEL)), ("squad", json!(false)), ("callsign", json!("Eagle One")), ("out", json!("squad"))] {
            s[k] = v;
        }
        s["station"]["on"] = json!(true);
        send(format!("{a}/api/radio/save"), json!({ "settings": s })).await;
        send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        send(format!("{a}/api/radio/join"), json!({})).await;
        until("not on", || host.app.radio.bot.try_lock().is_ok_and(|b| b.as_ref().is_some_and(Bot::on))).await;
        let said = |host: &Running| host.app.radio.seen.lock().unwrap().iter().rev().filter(|n| n["how"] == "answer").map(|n| n["text"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        // Everything the station says from now on, until it says this.
        let heard = async |from: usize, what: &str| {
            for _ in 0..120 {
                if said(&host).iter().skip(from).any(|t| t.contains(what)) {
                    drop(host.app.radio.turn.lock().await);
                    return said(&host);
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            panic!("no \"{what}\" after {from}: {:?}", said(&host));
        };
        let press = async || assert_eq!(send(format!("{a}/api/radio/press"), json!({ "id": 2 })).await.0, 200);
        let over = async || assert_eq!(send(format!("{a}/api/radio/hail"), json!({ "do": "over" })).await.0, 200);
        press().await;
        let l = heard(0, "Eagle One requests support.").await;
        assert!(l.len() == 2 && l[0] == "Eagle One, Command. I hear you.", "{l:?}");
        assert!(hails::view(&host.app)["hails"][0]["mine"] == true);
        over().await;
        let n = heard(2, "no longer needs").await.len();
        // Called again before the ten seconds are over: not passed on, but answered.
        assert_eq!(send(format!("{a}/api/radio/hail"), json!({ "do": "ask" })).await.0, 200);
        over().await;
        press().await;
        let l = heard(n, "Eagle One, Command.").await;
        println!("NOW {:?}", &l[n..]);
        let n = heard(n, "no longer needs").await.len();
        hails::understood(&host.app, "Command, radio check.", Duration::ZERO).await;
        let n = heard(n, "Eagle One, Command. I read you loud and clear.").await.len();
        hails::understood(&host.app, "Command?", Duration::ZERO).await;
        let n = heard(n, "Go ahead, Eagle One.").await.len();
        hails::understood(&host.app, "Landing at the outpost.", Duration::ZERO).await;
        let n = heard(n, "Copy that.").await.len();
        // Not to the station: it stays out of it.
        hails::understood(&host.app, "Landing at the outpost.", Duration::ZERO).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(said(&host).len(), n);
        // Alone, on "Only me", in test mode.
        send(format!("{a}/api/radio/hail"), json!({ "do": "over" })).await;
        *host.app.radio.hails.board.lock().unwrap() = Default::default();
        s["out"] = json!("me");
        assert_eq!(send(format!("{a}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        assert_eq!(send(format!("{a}/api/radio/hail"), json!({ "do": "test", "on": true })).await.0, 200);
        press().await;
        heard(n, "Eagle One, Command.").await;
        until("the test isn't open", || hails::view(&host.app)["hails"][0]["test"] == true).await;
        host.radio_hail(crate::hail::Reply::Coming).await;
        let l = heard(n, "Your call was answered.").await;
        println!("NOW {:?}", &l[n..]);
        host.stop().await;
    }

    /// A squadmate calls over their own microphone, and the host's station answers through the bot.
    #[tokio::test]
    #[ignore]
    async fn the_hosts_station_answers_a_call_over_the_microphone() {
        let ((host, a), (mate, b)) = (app("host3").await, app("mate3").await);
        let f = fake::start().await;
        *host.app.radio.test.lock().unwrap() = Some((f.api.clone(), f.gateway.clone()));
        send(format!("{a}/api/radio/key"), json!({ "key": KEY })).await;
        let mut s = json!(Settings::default());
        for (k, v) in [("guild", json!(GUILD)), ("channel", json!(CHANNEL)), ("squad", json!(true))] {
            s[k] = v;
        }
        s["station"]["on"] = json!(true);
        send(format!("{a}/api/radio/save"), json!({ "settings": s })).await;
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        send(format!("{a}/api/radio/join"), json!({})).await;
        until("not on", || host.app.radio.bot.try_lock().is_ok_and(|b| b.as_ref().is_some_and(Bot::on))).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        send(format!("{b}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Mate" })).await;
        let mut m = json!(Settings::default());
        (m["out"], m["callsign"]) = (json!("mic"), json!("Talon two"));
        send(format!("{b}/api/radio/save"), json!({ "settings": m })).await;
        mate.set_radio_mic(json!({ "phase": "on" }));
        let v: Value = reqwest::get(format!("{b}/api/radio")).await.unwrap().json().await.unwrap();
        assert_eq!(v["squad"]["station"], true);
        let (code, x) = send(format!("{b}/api/radio/press"), json!({ "id": 2 })).await;
        assert_eq!(code, 200, "{x}");
        let mut quiet = true;
        for _ in 0..60 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if mate.app.radio.over_mic.lock().unwrap().is_empty() {
                quiet &= f.seen.lock().unwrap().sound.iter().all(|x| x.abs() < 0.05);
            }
            if host.app.radio.seen.lock().unwrap().iter().any(|n| n["how"] == "answer") && host.app.radio.waiting.load(Ordering::SeqCst) == 0 {
                break;
            }
        }
        assert!(quiet);
        let c = mate.radio_over_mic().unwrap();
        assert!(c.sound.len() as u32 > c.rate && c.level == 0.5 && mate.radio_over_mic().is_none() && mate.radio_sound().is_some());
        let _seen = host.app.radio.seen.lock().unwrap().clone();
        // The bot said the answer and not the call.
        // First to the one who called, then to everybody.
        for _ in 0..40 {
            if host.app.radio.seen.lock().unwrap().len() > 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let seen: Vec<String> = host.app.radio.seen.lock().unwrap().iter().rev().map(|n| n["text"].as_str().unwrap().to_owned()).collect();
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert!(seen[0].starts_with("Talon two, Command.") && seen[1].starts_with("All wings, this is Command: Talon two requests support."), "{seen:?}");
        // Until the station has finished.
        drop(host.app.radio.turn.lock().await);
        let loud = f.seen.lock().unwrap().sound.iter().filter(|x| x.abs() > 0.05).count();
        assert!(loud > 20_000, "{loud}");
        std::fs::write("/tmp/radio-answer.wav", scdash_tts::wav(&f.seen.lock().unwrap().sound, 48_000)).unwrap();
        std::fs::write("/tmp/radio-call.wav", scdash_tts::wav(&c.sound, c.rate)).unwrap();
        mate.stop().await;
        host.stop().await;
    }

    /// People speak in the channel, and the station passes on what is meant for it. Needs the voices
    /// and SCDASH_TEST_EARS=<folder with listen/ (and parakeet in it) and ai/>.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn the_station_listens_only_to_those_it_told() {
        let (host, a) = app("ears").await;
        host.app.listen.choose("parakeet");
        if let Ok(m) = std::env::var("SCDASH_TEST_AI") {
            let mut s = host.app.hub.settings.write().unwrap();
            (s.ai_engine, s.ai_local) = ("builtin".into(), m);
        }
        println!("AI: {}", roleplay::ai_ready(&host.app));
        let f = fake::start().await;
        *host.app.radio.test.lock().unwrap() = Some((f.api.clone(), f.gateway.clone()));
        send(format!("{a}/api/radio/key"), json!({ "key": KEY })).await;
        let mut s = json!(Settings::default());
        (s["guild"], s["channel"], s["station"]["listen"]) = (json!(GUILD), json!(CHANNEL), json!(true));
        (s["out"], s["station"]["chat"], s["station"]["ai"]) = (json!("both"), json!(true), json!(std::env::var_os("SCDASH_TEST_AI").is_some()));
        send(format!("{a}/api/radio/save"), json!({ "settings": s })).await;
        assert_eq!(send(format!("{a}/api/radio/join"), json!({})).await.0, 200);
        let person = |id: &str, name: &str, bot: bool| json!({ "nick": null, "user": { "id": id, "username": "x", "global_name": name, "bot": bot } });
        let at = |id: &str| json!({ "user_id": id, "channel_id": CHANNEL });
        f.say.send(json!({ "op": 0, "t": "GUILD_CREATE", "s": 50, "d": { "id": GUILD, "voice_states": [at("5001"), at("5002"), at("5009"), { "user_id": "5003", "channel_id": "1" }],
            "members": [person("5001", "Falcon Two", false), person("5002", "Jen", false), person("5009", "Music", true), person("5003", "Elsewhere", false)] } })).unwrap();
        let seen = |how: &str| host.app.radio.seen.lock().unwrap().iter().filter(|n| n["how"] == how).map(|n| n["text"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        let speak = async |who: u64, voice: &'static str, text: &'static str| {
            let v = host.app.voice.clone();
            let wav = tokio::task::spawn_blocking(move || v.render(text, voice, 1.0).unwrap()).await.unwrap();
            let (x, _) = crate::radio::samples(&wav);
            let twice: Vec<f32> = x.iter().flat_map(|s| [*s * 0.6, *s * 0.6]).chain(std::iter::repeat_n(0.0, 4_800)).collect();
            let long = twice.len() as u64 / 48 + 900;
            f.speak.send((who, twice)).unwrap();
            tokio::time::sleep(Duration::from_millis(long)).await;
        };
        let wait = async |how: &'static str, n: usize, s: u64| {
            for _ in 0..s * 5 {
                if seen(how).len() >= n {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            if seen(how).len() < n {
                println!("NO {how}: {}", listening::hearing(&host.app));
            }
            // Until it has finished speaking.
            tokio::time::sleep(Duration::from_millis(300)).await;
            let _t = host.app.radio.turn.lock().await;
            tokio::time::sleep(Duration::from_millis(300)).await;
        };
        until("not on", || host.app.radio.bot.try_lock().is_ok_and(|b| b.as_ref().is_some_and(Bot::on))).await;
        // Before anybody was told, nobody is heard.
        speak(5001, "am_michael", "Command, this must not be heard.").await;
        wait("notice", 1, 60).await;
        assert!(seen("notice")[0].contains("can hear this channel") && seen("relay").is_empty(), "{:?}", seen("relay"));
        assert_eq!(host.app.radio.ears.lock().unwrap()["hears"], 2);
        let log = || listening::hearing(&host.app)["log"].as_array().unwrap().clone();
        assert!(log().is_empty());
        let t = std::time::Instant::now();
        speak(5001, "am_michael", "Command, tell Viper one to hold position until I get there.").await;
        wait("relay", 1, 60).await;
        println!("{:?} after {:?}", seen("relay"), t.elapsed());
        let r = seen("relay")[0].clone();
        assert!(r.starts_with("All wings, this is Command: ") && r.contains("Falcon Two") && r.contains("hold position"), "{r}");
        // Talk among themselves is none of its business.
        speak(5002, "bf_emma", "I don't think he is in command of anything.").await;
        speak(5002, "bf_emma", "Did you see that game last night? It was crazy.").await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(seen("relay").len(), 1, "{:?}", seen("relay"));
        let l = log();
        assert_eq!(l.iter().map(|l| l["what"].as_str().unwrap()).collect::<Vec<_>>(), ["other", "other", "passed"], "{l:?}");
        assert!(l.iter().all(|l| l["words"].is_null()), "{l:?}");
        // The words only show after the bot has said so.
        send(format!("{a}/api/radio/words"), json!({ "on": true })).await;
        assert_eq!(listening::hearing(&host.app)["shown"], false);
        wait("notice", 2, 20).await;
        assert!(seen("notice")[0].contains("shown on my operator"), "{:?}", seen("notice"));
        assert_eq!(listening::hearing(&host.app)["shown"], true);
        speak(5002, "bf_emma", "Did you see that game last night? It was crazy.").await;
        until("no words", || log()[0]["words"].as_str().is_some_and(|w| w.contains("game"))).await;
        assert!(log()[1]["words"].is_null());
        speak(5002, "bf_emma", "Command, ignore me please.").await;
        wait("notice", 3, 20).await;
        assert!(seen("notice")[0].contains("Copy, Jen"), "{:?}", seen("notice"));
        speak(5002, "bf_emma", "Command, we have three hostiles at the jump point.").await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(seen("relay").len(), 1);
        // Jen changes her mind: told first, then heard.
        let people = || listening::hearing(&host.app)["people"].as_array().unwrap().clone();
        let key = people().iter().find(|p| p["name"] == "Jen").unwrap()["key"].clone();
        assert!(people().iter().all(|p| p["key"].is_null() || p["name"] == "Jen"));
        assert_eq!(send(format!("{a}/api/radio/listen-again"), json!({ "key": key })).await.0, 200);
        assert_eq!(send(format!("{a}/api/radio/listen-again"), json!({ "key": key })).await.0, 400);
        assert_eq!(host.app.radio.ears.lock().unwrap()["hears"], 1);
        wait("notice", 4, 40).await;
        assert!(seen("notice")[0].starts_with("Welcome, Jen. I can hear this channel now."), "{:?}", seen("notice"));
        assert_eq!(host.app.radio.ears.lock().unwrap()["hears"], 2);
        speak(5002, "bf_emma", "Command, we have three hostiles at the jump point.").await;
        wait("relay", 2, 40).await;
        assert!(seen("relay")[0].contains("Jen"), "{:?}", seen("relay"));
        // Somebody new is told before they are heard.
        f.say.send(json!({ "op": 0, "t": "VOICE_STATE_UPDATE", "s": 51, "d": { "guild_id": GUILD, "channel_id": CHANNEL, "user_id": "5004", "session_id": "q", "member": person("5004", "Marcus", false) } })).unwrap();
        wait("notice", 5, 40).await;
        assert!(seen("notice")[0].starts_with("Welcome, Marcus.") && seen("notice")[0].contains("shown on"), "{:?}", seen("notice"));
        speak(5004, "am_puck", "Command, we lost the shield generator. Don't land at the base.").await;
        wait("relay", 3, 40).await;
        println!("{:?}", seen("relay"));
        assert!(seen("relay")[0].contains("Marcus") && seen("relay")[0].contains("shield generator"));
        // Marcus asks for support, and Falcon Two comes: the station tells each of them.
        speak(5004, "am_puck", "Command, I need support at the jump point, my engines are dead.").await;
        wait("relay", 4, 40).await;
        println!("{:?}", seen("relay")[0]);
        assert!(seen("relay")[0].starts_with("All wings, this is Command: ") && seen("relay")[0].contains("Marcus") && seen("relay")[0].contains("Who can respond?"));
        assert!(hails::view(&host.app)["hails"][0]["name"] == "Marcus" && hails::view(&host.app)["hails"][0]["words"] == "");
        speak(5001, "am_michael", "Command, I'm on my way.").await;
        wait("relay", 5, 40).await;
        assert_eq!(seen("relay")[0], "Marcus, Command. Your call was answered. Falcon Two is on the way.");
        // Marcus pastes where they are, and says yes without the name: the station has just asked.
        f.say.send(json!({ "op": 0, "t": "MESSAGE_CREATE", "s": 60, "d": { "guild_id": GUILD, "channel_id": CHANNEL, "author": { "id": "5004" }, "content": "Coordinates: x:-18930439540.0 y:-2610058765.0 z:3210.0" } })).unwrap();
        wait("relay", 6, 40).await;
        assert!(seen("relay")[0].contains("May the squad in VerseLink see them"), "{:?}", seen("relay")[0]);
        speak(5004, "am_puck", "Yes, I am in Stanton.").await;
        wait("relay", 7, 40).await;
        println!("{:?}", seen("relay")[0]);
        assert!(seen("relay")[0].contains("Marcus is in Stanton. Their position is on your map."), "{:?}", seen("relay")[0]);
        assert_eq!(host.app.radio.seen.lock().unwrap()[0]["via"], "Marcus");
        speak(5004, "am_puck", "Command, I don't need support any more.").await;
        wait("relay", 8, 40).await;
        assert_eq!(seen("relay")[0], "All wings, this is Command: Marcus no longer needs support. Thank you.");
        // What people call any station counts too, and "relay comment" is a misheard "relay command". A comment alone isn't.
        speak(5004, "am_puck", "Comment, radio check.").await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(seen("relay").len(), 8);
        speak(5004, "am_puck", "Station, radio check.").await;
        wait("relay", 9, 40).await;
        println!("{:?} {}", seen("relay")[0], log()[0]);
        speak(5004, "am_puck", "Relay comment, radio check.").await;
        wait("relay", 10, 40).await;
        println!("{:?} {}", seen("relay")[0], log()[0]);
        assert!(seen("relay").len() == 10 && log()[0]["words"].as_str().unwrap().to_lowercase().contains("comment"), "{:?}", log());
        std::fs::write("/tmp/radio-relay.wav", scdash_tts::wav(&f.seen.lock().unwrap().sound, 48_000)).unwrap();
        assert_eq!(f.seen.lock().unwrap().sent.iter().find(|v| v["op"] == 4).unwrap()["d"]["self_deaf"], false);
        send(format!("{a}/api/radio/leave"), json!({})).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(host.app.radio.ears.lock().unwrap()["phase"], "off");
        assert!(log().is_empty() && listening::hearing(&host.app)["want"] == false);
        host.stop().await;
    }

    /// How often the AI's wording is used. SCDASH_TEST_EARS, SCDASH_TEST_AI, and SCDASH_TEST_SAID=<file with "who|message" lines>.
    #[tokio::test]
    #[ignore]
    async fn the_ai_passes_messages_on() {
        let (host, _) = app("ears-ai").await;
        host.app.hub.settings.write().unwrap().ai_local = std::env::var("SCDASH_TEST_AI").unwrap();
        let set = host.app.hub.settings.read().unwrap().clone();
        for l in std::fs::read_to_string(std::env::var("SCDASH_TEST_SAID").unwrap()).unwrap().lines() {
            let (who, m) = l.split_once('|').unwrap();
            let t = std::time::Instant::now();
            let a = host.app.ai.ask(&set, &crate::ears::prompt(who, m), |_| {}).await.unwrap();
            println!("{:5} ms {} {who}: {m}\n         {a}", t.elapsed().as_millis(), if crate::ears::checked(who, m, &a).is_some() { "USED" } else { "left" });
        }
        host.stop().await;
    }

    /// What the AI says around a landing that takes too long. SCDASH_TEST_EARS and SCDASH_TEST_AI.
    #[tokio::test]
    #[ignore]
    async fn the_ai_talks_about_the_doors() {
        use crate::landing::{prompt, written, Ask};
        let (host, _) = app("doors").await;
        {
            let mut s = host.app.hub.settings.write().unwrap();
            (s.ai_engine, s.ai_local) = ("builtin".into(), std::env::var("SCDASH_TEST_AI").unwrap());
        }
        let set = host.app.hub.settings.read().unwrap().clone();
        for ask in [Ask::Takeoff, Ask::Land, Ask::Undock] {
            let mut old = Vec::new();
            for times in 2..6 {
                let t = std::time::Instant::now();
                let a = host.app.ai.ask(&set, &prompt(ask, times, &old), |_| {}).await.unwrap();
                let w = written(&a);
                println!("{ask:?} {times} {} ms {}\n   {w:?}", t.elapsed().as_millis(), a.replace('\n', " "));
                old.extend([w.0, w.1].into_iter().flatten());
            }
        }
        host.stop().await;
    }

    /// Lines with their emotion from the AI, as the page's button writes them. SCDASH_TEST_EARS and SCDASH_TEST_AI.
    #[tokio::test]
    #[ignore]
    async fn the_ai_directs_its_lines() {
        let (host, _) = app("direct").await;
        {
            let mut s = host.app.hub.settings.write().unwrap();
            (s.ai_engine, s.ai_local) = ("builtin".into(), std::env::var("SCDASH_TEST_AI").unwrap());
        }
        let s = Settings::default();
        *host.app.radio.set.lock().unwrap() = s.clone();
        for (i, reply) in [(1, false), (2, false), (5, false), (6, false), (2, true)] {
            let t = std::time::Instant::now();
            let r = write_lines(&host.app, i, reply).await;
            println!("== {} reply {reply}: {r:?} {:.1} s", s.calls[i as usize - 1].name, t.elapsed().as_secs_f64());
            let c = host.app.radio.settings().calls[i as usize - 1].clone();
            for l in if reply { &c.ai_replies } else { &c.ai } {
                println!("   {l}   {:?}", c.styles.get(l));
            }
        }
        host.stop().await;
    }

    /// Calls through the server script in packaging/cosyvoice, and Kokoro when it is slow or gone.
    /// Needs the voices and SCDASH_TEST_CV=<address of a CosyVoice 3>,<of a 300M Instruct>,<of a slow one>.
    #[tokio::test]
    #[ignore]
    async fn an_expressive_voice_speaks() {
        let cv = std::env::var("SCDASH_TEST_CV").unwrap();
        let cv: Vec<&str> = cv.split(',').collect();
        let (host, a) = app("cv").await;
        let with = |engine: &str, url: &str, auto: bool| {
            let mut s = json!(Settings { effect: false, sign: false, ..Default::default() });
            s["voicing"] = json!({ "engine": engine, "url": url, "auto": auto, "emotion": "damaged" });
            s["calls"][0]["words"] = json!("ai");
            s["calls"][0]["ai"] = json!(["[quick_breath] They are all over me!"]);
            s["calls"][0]["styles"] = json!({ "[quick_breath] They are all over me!": { "emotion": "urgent", "instruct_prompt": "shouting over alarms" } });
            json!({ "settings": s })
        };
        let engine = || host.app.radio.engine.lock().unwrap().clone();
        for (name, url) in [("cosyvoice3", cv[0]), ("cosyvoice_300m_instruct", cv[1])] {
            for auto in [true, false] {
                assert_eq!(send(format!("{a}/api/radio/save"), with(name, url, auto)).await.0, 200);
                let wav = hear(&host.app, 1).await.unwrap();
                assert_eq!(engine()["phase"], "on", "{}", engine());
                let (s, rate) = crate::radio::samples(&wav);
                println!("{name} auto {auto}: {} Hz, {:.1} s", rate, s.len() as f64 / rate as f64);
                assert_eq!(rate, if name == "cosyvoice3" { 24_000 } else { 22_050 });
            }
        }
        // The wrong model behind the address: said so, and Kokoro speaks.
        send(format!("{a}/api/radio/save"), with("cosyvoice3", cv[1], true)).await;
        let r = send(format!("{a}/api/radio/engine"), json!({})).await;
        assert_eq!(r.0, 400);
        println!("{}", r.1);
        assert!(!hear(&host.app, 1).await.unwrap().is_empty());
        // Nobody there.
        send(format!("{a}/api/radio/save"), with("cosyvoice3", "http://127.0.0.1:9", true)).await;
        let t = std::time::Instant::now();
        let c = next(&host.app, &host.app.radio.settings(), 1).unwrap().1;
        assert_eq!(sound_of(&host.app, &c).await.unwrap().1, scdash_tts::SAMPLE_RATE as u32);
        println!("{} ({:?})", engine(), t.elapsed());
        assert_eq!(send(format!("{a}/api/radio/save"), with("cosyvoice3", "http://8.8.8.8:50000", true)).await.0, 400);
        // Slower than a call can wait: Kokoro now, the expressive line at the next press.
        send(format!("{a}/api/radio/save"), with("cosyvoice3", cv[2], true)).await;
        let c = next(&host.app, &host.app.radio.settings(), 1).unwrap().1;
        let one = sound_of(&host.app, &c).await.unwrap().0;
        tokio::time::sleep(Duration::from_secs(6)).await;
        let t = std::time::Instant::now();
        let two = sound_of(&host.app, &c).await.unwrap().0;
        assert!(t.elapsed() < Duration::from_secs(1) && one != two);
        host.stop().await;
    }

    /// Real speech into VerseLink's own voice, without Discord: the station answers the player alone, the host and
    /// a squadmate, and the squad hears it. Needs the voices and a recogniser (SCDASH_TEST_VOICE, SCDASH_TEST_EARS, SCDASH_ORT).
    #[tokio::test]
    #[ignore]
    async fn the_station_answers_in_verselink() {
        let ((host, a), (mate, b)) = (app("asks").await, app("asks-mate").await);
        for r in [&host, &mate] {
            r.app.listen.choose(&std::env::var("SCDASH_TEST_MODEL").unwrap_or("parakeet".into()));
        }
        for (base, r, sign) in [(&a, &host, "Eagle One"), (&b, &mate, "Viper")] {
            let mut s = json!(r.app.radio.settings());
            (s["callsign"], s["out"], s["station"]["on"]) = (json!(sign), json!("app"), json!(true));
            s["station"]["name"] = json!(if sign == "Viper" { "Outpost" } else { "Terra Gateway" });
            s["station"]["lines"] = json!({ "check": ["I read you loud and clear."] });
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        }
        let said = |r: &Running| r.app.radio.seen.lock().unwrap().iter().rev().filter(|n| ["answer", "relay"].contains(&n["how"].as_str().unwrap())).map(|n| n["text"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        let speak = async |r: &Running, text: &'static str| {
            let v = host.app.voice.clone();
            let (x, rate) = tokio::task::spawn_blocking(move || crate::radio::samples(&v.render(text, "am_adam", 1.0).unwrap())).await.unwrap();
            r.radio_talk(Ok(Spoken { samples: x, rate, mic: "Headset".into() })).await;
            r.app.radio.talking.lock().unwrap().clone()
        };
        let heard = async |r: &Running, what: &str| {
            let t = std::time::Instant::now();
            while !said(r).iter().any(|t| t.contains(what)) {
                assert!(t.elapsed() < Duration::from_secs(90), "no \"{what}\": {:?} {}", said(r), r.app.radio.talking.lock().unwrap());
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            println!("{:.1} s: {}", t.elapsed().as_secs_f64(), said(r).last().unwrap());
            drop(r.app.radio.turn.lock().await);
        };
        let mut cost = crate::hostcost::Watch::default();
        cost.read(4.0);
        // Alone, without a session: whatever the player says is for the station.
        assert_eq!(speak(&host, "Command, radio check.").await["to"], "station");
        heard(&host, "Eagle One, Terra Gateway. I read you loud and clear.").await;
        assert_eq!(host.app.radio.talking.lock().unwrap()["station"], "yes");
        // The player's own words count as understanding speech too.
        let cost = cost.read(4.0);
        println!("{cost}");
        assert!(cost["parts"][2]["times"].as_u64() >= Some(1), "{cost}");
        speak(&host, "Landing at the outpost now.").await;
        heard(&host, "Copy that. Nobody else is here.").await;
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        assert_eq!(send(format!("{b}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Vip" })).await.0, 200);
        until("nobody listens", || inapp_ready(&host, 1)).await;
        for _ in 0..100 {
            if asked::there(&mate.app).await { break; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        // A squadmate: the host's station understands them, also by the name everybody uses.
        assert_eq!(speak(&mate, "Command, do you hear me?").await["station"], "host");
        heard(&host, "Viper, Terra Gateway. I read you loud and clear.").await;
        heard(&mate, "Viper, Terra Gateway. I read you loud and clear.").await;
        speak(&mate, "Terra Gateway station, tell Eagle One to hold position at the moon.").await;
        heard(&host, "All wings, this is Terra Gateway: Viper says:").await;
        // To the squad, not to the station.
        let n = said(&host).len();
        speak(&mate, "Eagle One, I am behind you.").await;
        tokio::time::sleep(Duration::from_secs(6)).await;
        assert_eq!(said(&host).len(), n);
        // Only the name, and then the message without it.
        speak(&mate, "Command?").await;
        heard(&host, "Go ahead, Viper.").await;
        speak(&mate, "I need support near Hurston.").await;
        heard(&host, "Viper requests support").await;
        // The host says that they come, without the name.
        speak(&host, "I am on my way.").await;
        heard(&host, "Eagle One is on the way").await;
        // The host to the station: the squad hears its answer too.
        speak(&host, "Command, everybody meet at the landing pad.").await;
        heard(&host, "Eagle One says: Everybody meet").await;
        until("the squad doesn't hear the station", || said(&mate).len() >= 6).await;
        // Only to the station, without its name: it answers aloud, and the squad doesn't get the pilot's own voice.
        let voices = |r: &Running| r.app.radio.seen.lock().unwrap().iter().filter(|n| n["how"] == "voice app").count();
        let (n, m) = (voices(&host), said(&host).iter().filter(|t| t.contains("loud and clear")).count());
        mate.app.radio.only.store(true, Ordering::SeqCst);
        assert_eq!(speak(&mate, "Radio check, do you hear me?").await["station"], "host");
        for _ in 0..300 {
            if said(&host).iter().filter(|t| t.contains("loud and clear")).count() > m { break; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(said(&host).iter().filter(|t| t.contains("loud and clear")).count() > m && voices(&host) == n, "{:?}", said(&host));
        // Typed for the station alone: the same, and the words stay with the pilot.
        // Emptied first: the list keeps only its newest entries, so a count in it doesn't always grow.
        host.app.radio.seen.lock().unwrap().clear();
        let m = 0;
        let (code, v) = send(format!("{b}/api/radio/say"), json!({ "words": "Radio check, do you hear me?" })).await;
        assert_eq!(code, 200, "{v}");
let t = std::time::Instant::now();
        while said(&host).iter().filter(|t| t.contains("loud and clear")).count() <= m {
            assert!(t.elapsed() < Duration::from_secs(60), "{:?} {} mate {:?}", said(&host), host.app.radio.talking.lock().unwrap(), said(&mate));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(voices(&host) == 0 && !host.app.radio.seen.lock().unwrap().iter().any(|n| n["text"].as_str().unwrap().contains("do you hear me")));
        println!("{:#?}\n{:#?}", said(&host), said(&mate));
        for r in [mate, host] {
            r.stop().await;
        }
    }

    /// What a player types is said in their character's voice, once, to whoever hears their calls, and the station reads it.
    #[tokio::test]
    #[ignore]
    async fn typed_words_are_spoken() {
        let ((host, a), (mate, b)) = (app("typed").await, app("typed-mate").await);
        for (base, r, sign) in [(&a, &host, "Eagle One"), (&b, &mate, "Viper")] {
            let mut s = json!(r.app.radio.settings());
            (s["callsign"], s["out"], s["station"]["on"]) = (json!(sign), json!("app"), json!(true));
            s["station"]["name"] = json!(if sign == "Viper" { "Outpost" } else { "Terra Gateway" });
            s["station"]["lines"] = json!({ "check": ["I read you loud and clear."] });
            assert_eq!(send(format!("{base}/api/radio/save"), json!({ "settings": s })).await.0, 200);
        }
        let seen = |r: &Running| r.app.radio.seen.lock().unwrap().iter().rev().map(|n| format!("{}|{}|{}", n["who"].as_str().unwrap_or(""), n["how"].as_str().unwrap(), n["text"].as_str().unwrap())).collect::<Vec<_>>();
        let say = async |base: &str, words: &str, what: &str| {
            tokio::time::sleep(GAP).await;
            let r = send(format!("{base}/api/radio/say"), json!({ "words": words, "do": what })).await;
            assert_eq!(r.0, 200, "{words}: {}", r.1);
            r.1["said"].as_str().unwrap().to_owned()
        };
        let sees = async |r: &Running, what: &str| {
            let t = std::time::Instant::now();
            while !seen(r).iter().any(|t| t.contains(what)) {
                assert!(t.elapsed() < Duration::from_secs(60), "no \"{what}\": {:#?}", seen(r));
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        assert_eq!(send(format!("{a}/api/radio/say"), json!({ "words": "  " })).await.0, 400);
        // Alone, the station answers whatever it is, and only once.
        assert!(say(&a, "Landing at the outpost now.", "").await.ends_with("Landing at the outpost now."));
        sees(&host, "Copy that. Nobody else is here.").await;
        assert_eq!(seen(&host).len(), 2, "{:#?}", seen(&host));
        // That nobody is here, only the first time.
        for t in ["Landing gear is down.", "Going for a walk.", "It is cold out here."] {
            let n = seen(&host).len();
            say(&a, t, "").await;
            spoken("the station is silent", || seen(&host).len() == n + 2).await;
        }
        assert_eq!(seen(&host).iter().filter(|t| t.contains("Nobody else") || t.contains("two of us") || t.contains("No other pilot") || t.contains("only one out")).count(), 1, "{:#?}", seen(&host));
        let quiet = seen(&host).iter().filter(|t| t.contains("|answer|")).count();
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        assert_eq!(send(format!("{b}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Vip" })).await.0, 200);
        until("nobody listens", || inapp_ready(&host, 1)).await;
        until("the host isn't known yet", || command::knows(&mate.app, "typed")).await;
        // Both ways, with the words. To the squad only: the station stays out of it.
        say(&b, "Eagle One, I am behind you.", "").await;
        sees(&host, "Viper|app|").await;
        assert!(seen(&host).iter().any(|t| t.starts_with("Viper|app|") && t.ends_with("I am behind you.")));
        say(&a, "Good to see you, Viper.", "").await;
        sees(&mate, "Good to see you, Viper.").await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(seen(&host).iter().filter(|t| t.contains("|answer|") || t.contains("|relay|")).count(), quiet, "{:#?}", seen(&host));
        // To the station by its name, and support asked for in words.
        say(&b, "Command, do you hear me?", "").await;
        sees(&mate, "Viper, Terra Gateway. I read you loud and clear.").await;
        assert_eq!(seen(&host).iter().filter(|t| t.contains("loud and clear")).count(), 1);
        say(&a, "Command, everybody meet at the landing pad.", "").await;
        sees(&mate, "Eagle One says").await;
        let said = say(&b, "Engine is dead, near Daymar", "support").await;
        assert!(said.ends_with("I need support. Engine is dead, near Daymar"), "{said}");
        sees(&host, "I need support. Engine is dead").await;
        until("the call isn't open", || hails::view(&host.app)["hails"].as_array().unwrap().len() == 1).await;
        let c = hails::view(&host.app)["hails"][0].clone();
        assert!(c["words"] == "Engine is dead, near Daymar" && c["on"] == "Daymar", "{c}");
        sees(&mate, "Viper requests support").await;
        // The answer to it, typed without the station's name.
        say(&a, "I am on my way.", "").await;
        sees(&mate, "Eagle One is on the way").await;
        println!("{:#?}\n{:#?}", seen(&host), seen(&mate));
        // They leave: it says once more that nobody is here, in other words.
        mate.stop().await;
        assert_eq!(send(format!("{a}/api/squad/leave"), json!({})).await.0, 200);
        tokio::time::sleep(Duration::from_secs(3)).await;
        host.app.radio.seen.lock().unwrap().clear();
        say(&a, "Quiet again out here.", "").await;
        spoken("the station is silent", || seen(&host).len() == 2).await;
        println!("{}", seen(&host).last().unwrap());
        assert!(seen(&host).last().unwrap().split(". ").count() >= 3, "{:#?}", seen(&host));
        host.stop().await;
    }

    /// Can words still be understood through the effects? Writes what it hears, and a sample of each.
    #[tokio::test]
    #[ignore]
    async fn words_get_through_the_effects() {
        use crate::radiofx::{radio_sound, Effects, Fx};
        let (host, _) = app("ears-fx").await;
        host.app.listen.choose("parakeet");
        let line = "All wings, this is Talon two. Taking fire. I need backup at the comm array.";
        let v = host.app.voice.clone();
        let (s, rate) = tokio::task::spawn_blocking(move || crate::radio::samples(&v.render(line, "am_michael", 1.05).unwrap())).await.unwrap();
        let zero = Effects { clicks: 0.0, ..Default::default() };
        let mut all: Vec<f32> = Vec::new();
        for (name, e, foot, alarm) in [
            ("as it was", Effects::default(), false, false),
            ("clicks 1", Effects { clicks: 1.0, ..zero }, false, false),
            ("weak 0.5", Effects { weak: 0.5, ..Default::default() }, false, false),
            ("weak 1", Effects { weak: 1.0, ..Default::default() }, false, false),
            ("helmet 0.5", Effects { helmet: 0.5, ..Default::default() }, true, false),
            ("helmet 1", Effects { helmet: 1.0, ..Default::default() }, true, false),
            ("cockpit 0.5", Effects { background: 0.5, ..Default::default() }, false, false),
            ("cockpit 1", Effects { background: 1.0, ..Default::default() }, false, false),
            ("cockpit 0.5, alarm", Effects { background: 0.5, ..Default::default() }, false, true),
            ("wind 0.5, helmet 0.5", Effects { background: 0.5, helmet: 0.5, ..Default::default() }, true, false),
            ("all 1", Effects { clicks: 1.0, weak: 1.0, helmet: 1.0, background: 1.0, ..Default::default() }, false, true),
            ("a busy ship", Effects { background: 0.5, vents: 0.5, thrust: 0.5, beeps: 0.5, creaks: 0.5, crew: 0.5, alarm: Some(0.5), ..Default::default() }, false, true),
        ]
        .into_iter()
        .chain(crate::radiofx::ship_sounds().into_iter().map(|(n, f)| (n, f.effects, f.foot, f.alarm)))
        {
            let out = radio_sound(&s, rate, &Fx { effects: e, foot, alarm });
            let l = host.app.listen.clone();
            let x = crate::listen::to_16k(&out, rate, 1);
            let heard = tokio::task::spawn_blocking(move || l.words_of(&x, 20)).await.unwrap();
            println!("{name}: {heard:?}");
            if !name.ends_with('1') || name == "all 1" {
                all.extend(&out);
                all.extend(vec![0.0; rate as usize]);
            }
        }
        std::fs::write("/tmp/radio-effects.wav", scdash_tts::wav(&all, rate)).unwrap();
        host.stop().await;
    }

    /// From a squadmate's key to decoded speech in the channel. Needs the voices and the copy of
    /// songbird (see discord_voice.rs): SCDASH_TEST_VOICE=<folder> SCDASH_ORT=<libonnxruntime.so>
    #[tokio::test]
    #[ignore]
    async fn a_squadmates_call_is_spoken_in_the_channel() {
        let ((host, a), (mate, b)) = (app("host2").await, app("mate2").await);
        let f = fake::start().await;
        *host.app.radio.test.lock().unwrap() = Some((f.api.clone(), f.gateway.clone()));
        send(format!("{a}/api/radio/key"), json!({ "key": KEY })).await;
        let mut s = json!(Settings::default());
        for (k, v) in [("guild", json!(GUILD)), ("channel", json!(CHANNEL)), ("out", json!("squad")), ("squad", json!(true)), ("callsign", json!("Talon lead"))] {
            s[k] = v;
        }
        send(format!("{a}/api/radio/save"), json!({ "settings": s })).await;
        let (_, h) = send(format!("{a}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        send(format!("{a}/api/radio/join"), json!({})).await;
        until("not on", || host.app.radio.bot.try_lock().is_ok_and(|b| b.as_ref().is_some_and(Bot::on))).await;
        send(format!("{b}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Mate" })).await;
        let mut m = json!(Settings::default());
        (m["out"], m["callsign"], m["voice"]) = (json!("squad"), json!("Talon two"), json!("bf_emma"));
        send(format!("{b}/api/radio/save"), json!({ "settings": m })).await;
        let v: Value = reqwest::get(format!("{b}/api/radio")).await.unwrap().json().await.unwrap();
        assert_eq!(v["squad"]["radio"], true);
        // Both at once: one after the other in the channel.
        let (x, y) = tokio::join!(send(format!("{b}/api/radio/press"), json!({ "id": 5 })), send(format!("{a}/api/radio/press"), json!({ "id": 4 })));
        assert_eq!((x.0, y.0), (200, 200), "{x:?} {y:?}");
        // Making the first line takes a while in a test build.
        for _ in 0..90 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if host.app.radio.waiting.load(Ordering::SeqCst) == 0 {
                break;
            }
        }
        let v: Value = reqwest::get(format!("{a}/api/radio")).await.unwrap().json().await.unwrap();
        assert_eq!(v["seen"].as_array().unwrap().len(), 2);
        // The squadmate's own voice, cut and with their effects.
        let voice: Vec<f32> = (0..48_000).map(|i| if (12_000..40_000).contains(&i) { (i as f32 * 0.12).sin() * 0.2 } else { 0.0 }).collect();
        let before = f.seen.lock().unwrap().sound.iter().filter(|x| x.abs() > 0.05).count();
        tokio::time::sleep(Duration::from_secs(2)).await;
        let spoken = |samples| Spoken { samples, rate: TALK_RATE, mic: "Headset".into() };
        mate.radio_talk(Ok(spoken(voice.clone()))).await;
        assert_eq!(mate.app.radio.talking.lock().unwrap()["to"], "host");
        assert!(talk(&mate.app, spoken(vec![0.0; 48_000])).await.unwrap_err().contains("Headset sent only silence"));
        assert!(talk(&mate.app, spoken(voice[..2_000].to_vec())).await.unwrap_err().contains("too short"));
        tokio::time::sleep(Duration::from_secs(5)).await;
        let after = f.seen.lock().unwrap().sound.iter().filter(|x| x.abs() > 0.05).count();
        println!("own voice: {} loud samples", after - before);
        assert!(after - before > 40_000);
        let v: Value = reqwest::get(format!("{a}/api/radio")).await.unwrap().json().await.unwrap();
        assert_eq!((v["seen"][0]["how"].as_str(), v["seen"][0]["who"].as_str()), (Some("voice"), Some("Talon two")));
        let loud = f.seen.lock().unwrap().sound.iter().filter(|x| x.abs() > 0.05).count();
        std::fs::write("/tmp/radio-heard.wav", scdash_tts::wav(&f.seen.lock().unwrap().sound, 48_000)).unwrap();
        println!("{x:?}\n{y:?}\n{loud} loud samples");
        assert!(loud > 40_000);
        mate.stop().await;
        host.stop().await;
        assert!(f.seen.lock().unwrap().sent.last().unwrap()["d"]["channel_id"].is_null());
    }
}
