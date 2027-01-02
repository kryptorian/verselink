//! The squad's voices in VerseLink itself, without Discord: short messages (clip.rs) that go through the
//! squad session and are played on every PC that wants them. A message is a call in the player's chosen voice,
//! made on their own PC, or their real voice while they held their key. The host's station speaks here too.
//! Nothing is kept: a message is passed on, played once, and gone. Nothing here reads the game.

use super::*;
use crate::{clip, squad::{RadioLink, Wants}};
use base64::Engine as _;

/// More than this waiting to be played would come long after it mattered.
const BEHIND: usize = 6;
const SHORTEST: Duration = Duration::from_millis(150);

/// One thing to be heard by the squad, and what goes with it.
struct Say {
    c: Sent,
    station: bool,
    sound: Vec<f32>,
    rate: u32,
    /// Who sent it: their id and their name in the session.
    from: String,
    by: String,
    /// As it came, if it came from a squadmate.
    clip: Option<Vec<u8>>,
    /// This player hears it.
    play: bool,
    how: &'static str,
    /// The words may be on the squad's screens.
    words: bool,
}

pub(super) enum Way {
    Host { id: String, handle: String },
    Member(RadioLink),
}

/// How a message gets to the squad now.
pub(super) async fn way(app: &App) -> Result<Way, String> {
    match &*app.squad.lock().await {
        Squad::None => Err("You aren't in a squad session. Host or join one on the Squad page first.".into()),
        Squad::Host(h) => {
            if !heard_by(app, Wants::App) {
                return Err("Nobody in your session can hear it yet. They need VerseLink 0.4.224 or newer, on “Only VerseLink” or “VerseLink and Discord”.".into());
            }
            let handle = h.state().members.into_iter().find(|m| m.is_host).map(|m| m.handle).unwrap_or_default();
            Ok(Way::Host { id: h.self_id.clone(), handle })
        }
        Squad::Member(m) => {
            if m.view().0.is_some_and(|s| !s.voice) {
                return Err("The host's VerseLink is too old for voice messages. They need 0.4.224 or newer.".into());
            }
            Ok(Way::Member(m.radio_link()))
        }
    }
}

fn heard_by(app: &App, least: Wants) -> bool {
    app.radio.squad_voice.lock().unwrap().wanted(least)
}

/// The host's station can speak in VerseLink: no bot does it on Discord. It does so for the host alone too,
/// but not while they try a call only on themselves.
pub(super) async fn open(app: &App) -> bool {
    voices(app) && app.radio.settings().app_wants() >= Wants::App && app.radio.bot.lock().await.is_none() && matches!(&*app.squad.lock().await, Squad::Host(_)) && (heard_by(app, Wants::App) || !hails::testing(app))
}

/// This squadmate hears the station here.
pub(super) fn hears(app: &App, id: &str) -> bool {
    app.radio.squad_voice.lock().unwrap().wants(id) >= Wants::App
}

/// This player keeps VerseLink and Discord connected.
pub(super) fn bridged(app: &App) -> bool {
    app.radio.settings().out == Out::Both
}

/// This squadmate hears nothing of Discord except what comes from here.
pub(super) fn only_here(app: &App, id: &str) -> bool {
    app.radio.squad_voice.lock().unwrap().wants(id) >= Wants::All
}

pub(super) fn in_line(sound: &[f32], rate: u32) -> Option<String> {
    clip::pack(sound, rate).map(|b| base64::engine::general_purpose::STANDARD.encode(b))
}

/// Adds what the bot says on Discord to what the squad is told, if somebody who isn't in the channel wants it.
pub(super) fn with_bot(app: &App, v: &mut Value, sound: &[f32], rate: u32) {
    if bridged(app) && heard_by(app, Wants::All) {
        if let Some(c) = in_line(sound, rate) {
            (v["clip"], v["bot"]) = (json!(c), json!(true));
        }
    }
}

/// The player isn't in the channel and wants to hear here what this PC's own bot says there.
pub(super) fn also_here(app: &App, sound: &[f32], rate: u32) {
    if app.radio.settings().app_wants() == Wants::All {
        play(app, sound, rate);
    }
}

/// The sound that came with something the host told.
pub(super) fn opened(v: &Value) -> Option<(Vec<f32>, u32)> {
    let b = v["clip"].as_str().filter(|b| b.len() <= clip::MAX * 4 / 3 + 4)?;
    base64::engine::general_purpose::STANDARD.decode(b).ok().and_then(|b| clip::unpack(&b))
}

fn play(app: &App, sound: &[f32], rate: u32) {
    let k = app.radio.settings().app.volume as f32;
    play_here(app, &sound.iter().map(|x| x * k).collect::<Vec<_>>(), rate, Duration::ZERO);
}

/// Shows it and plays it here, and sends it to everybody else.
fn put(app: &App, s: &Say) {
    if s.station {
        asked::spoke(app);
    }
    if s.play {
        play(app, &s.sound, s.rate);
    }
    let mut v = face(app, &s.c, s.station, &s.sound, s.rate, Duration::ZERO, false);
    if !s.words {
        v["text"] = json!("");
    }
    let sound = s.clip.as_ref().map(|b| base64::engine::general_purpose::STANDARD.encode(b)).or_else(|| in_line(&s.sound, s.rate));
    (v["clip"], v["from"], v["by"]) = (json!(sound), json!(s.from), json!(s.by));
    faces::tell(app, &s.c.callsign, &s.c.look, v);
    note(app, &s.c.callsign, &s.c.text, s.how);
    changed(app);
}

/// Takes a place in the line of what is spoken. None: too much is waiting.
struct Place(Arc<AtomicUsize>);

impl Place {
    fn take(n: &Arc<AtomicUsize>, most: usize) -> Option<Self> {
        let p = Self(n.clone());
        (n.fetch_add(1, Ordering::SeqCst) < most).then_some(p)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// On the host's PC: one message after the other, and the station's answer to a call.
fn queue(app: &St, s: Say, reply: Option<Sent>) -> Result<(), String> {
    let place = Place::take(&app.radio.waiting, WAITING).ok_or("The radio is busy. Try again in a moment.")?;
    let app = app.clone();
    // The people on Discord hear of a call in the station's words. Its own way of dealing with support is said there already.
    if !s.station && !s.c.hail && !s.c.text.is_empty() {
        let (app, who, line) = (app.clone(), s.c.callsign.clone(), Settings::bare_line(&s.c.callsign, &s.c.text).to_owned());
        tokio::spawn(async move { to_discord(&app, &who, &line).await });
    }
    tokio::spawn(async move {
        let _place = place;
        let turn = app.radio.turn.clone();
        let _mine = turn.lock().await;
        put(&app, &s);
        let long = seconds(&s.sound, s.rate) + Duration::from_millis(350);
        let Some(r) = reply else { return tokio::time::sleep(long).await };
        // The answer is made while the call is heard.
        let (made, _) = tokio::join!(sound_of(&app, &r), tokio::time::sleep(long));
        match made {
            Ok((sound, rate)) => {
                tokio::time::sleep(BREATH - Duration::from_millis(350)).await;
                let long = seconds(&sound, rate);
                put(&app, &station(&app, r, sound, rate, "answer", true));
                tokio::time::sleep(long + Duration::from_millis(350)).await;
            }
            Err(e) => println!("[radio] the station couldn't answer: {e}"),
        }
    });
    Ok(())
}

/// The station repeats a squadmate's call in the voice channel, if a bot is there and somebody could need it.
async fn to_discord(app: &St, who: &str, line: &str) {
    if !bridged(app) || !app.radio.bot.lock().await.as_ref().is_some_and(Bot::on) {
        return;
    }
    // Everybody there has VerseLink too.
    if hails::hears(app) && !command::guests(app).await {
        return;
    }
    let words = listening::relay(app, who, line).await;
    if let Err(e) = station_says(app, &format!("{} {words}", app.radio.settings().station.to_all()), "discord").await {
        println!("[radio] a call wasn't repeated on Discord: {e}");
    }
}

fn station(app: &App, c: Sent, sound: Vec<f32>, rate: u32, how: &'static str, words: bool) -> Say {
    Say { c, station: true, sound, rate, from: String::new(), by: String::new(), clip: None, play: app.radio.settings().app_wants() >= Wants::App, how, words }
}

/// The station says this to everybody, now. Whoever calls this has the turn.
pub(super) async fn station_line(app: &St, c: Sent, sound: Vec<f32>, rate: u32, how: &str) {
    let long = seconds(&sound, rate);
    // What somebody told it is never written on the squad's screens.
    let (how, words) = if how == "relay" { ("relay", false) } else { ("answer", true) };
    put(app, &station(app, c, sound, rate, how, words));
    tokio::time::sleep(long + Duration::from_millis(350)).await;
}

/// This player's message for the squad. `spoken`: their real voice, which they needn't hear again.
/// `clear`: that voice without its effects, for a host whose station understands it.
/// `reply`: what this PC's station answers, if this player hosts.
#[allow(clippy::too_many_arguments)]
pub(super) async fn send(app: &St, way: Way, c: Sent, sound: Vec<f32>, rate: u32, spoken: bool, clear: Option<Vec<f32>>, reply: Option<Sent>) -> Result<(), String> {
    let how = if spoken { "voice app" } else { "app" };
    match way {
        Way::Host { id, handle } => queue(app, Say { c, station: false, sound, rate, from: id, by: handle, clip: None, play: !spoken, how, words: true }, reply),
        Way::Member(l) => {
            let b = clip::pack(&sound, rate).ok_or("That sound can't be sent.")?;
            let shared = Sent { look: faces::own_shared(&app.radio.settings()), tagged: String::new(), raw: clear.is_some(), ..c.clone() };
            let b = clear.and_then(|s| clip::pack(&s, TALK_RATE)).unwrap_or(b);
            l.voice(&shared, &b).await?;
            note(app, &c.callsign, &c.text, how);
            changed(app);
            let app = app.clone();
            tokio::spawn(async move {
                let turn = app.radio.turn.clone();
                let _mine = turn.lock().await;
                if !spoken {
                    play(&app, &sound, rate);
                }
                face(&app, &c, false, &sound, rate, Duration::ZERO, false);
                tokio::time::sleep(seconds(&sound, rate)).await;
            });
            Ok(())
        }
    }
}

/// What the squad host does with a squadmate's message: checks it, plays it, and passes it on as it came.
pub(in crate::server) fn from_squad(app: &St) -> crate::squad::OnVoice {
    let weak = Arc::downgrade(app);
    Arc::new(move |id: String, handle: String, head: Sent, b: Vec<u8>| {
        let weak = weak.clone();
        Box::pin(async move {
            let app = weak.upgrade().ok_or("The host is closing.")?;
            let (sound, rate, b) = tokio::task::spawn_blocking(move || clip::unpack(&b).map(|(s, r)| (s, r, b))).await.ok().flatten().filter(|(s, r, _)| seconds(s, *r) >= SHORTEST).ok_or("There was nothing to hear.")?;
            let name = crate::radio::tidy(&head.callsign, 24);
            let head = Sent { callsign: if name.is_empty() { handle.clone() } else { name }, ..head };
            let head_only = head.only;
            let raw = head.raw && head.text.trim().is_empty();
            let c = if head.text.trim().is_empty() { Sent { callsign: head.callsign, effect: head.effect, fx: head.fx.cleaned(), look: head.look.cleaned(), ..Default::default() } } else { head.checked()? };
            if raw && head_only {
                return asked::only(&app, (id, c.callsign), crate::listen::to_16k(&sound, rate, 1));
            }
            // The station understands the voice as it was; the squad hears it with its effects.
            let (sound, b, clear) = if raw {
                let clear = crate::listen::to_16k(&sound, rate, 1);
                let out = if c.effect { voice_fx(clear.clone(), &c).await } else { clear.clone() };
                let b = clip::pack(&out, TALK_RATE).ok_or("That sound can't be sent.")?;
                (out, b, Some(clear))
            } else {
                (sound, b, None)
            };
            let rate = if raw { TALK_RATE } else { rate };
            let who = (id.clone(), c.callsign.clone());
            let s = app.radio.settings();
            let reply = if c.kind.is_empty() || !voices(&app) { None } else {
                let call = s.calls.iter().find(|x| x.kind == c.kind).cloned().unwrap_or_else(|| Call { kind: c.kind.clone(), ..Default::default() });
                answer(&app, &s, &call, &c.callsign, c.hail)
            };
            let hear = s.app_wants() >= Wants::App && !s.app.muted(&handle);
            if hear && c.text.is_empty() {
                match &clear {
                    Some(s) => scenes::voice(&app, &c.callsign, s, TALK_RATE),
                    None => scenes::voice(&app, &c.callsign, &sound, rate),
                }
            }
            let how = if c.text.is_empty() { "voice app" } else { "app" };
            let typed = (c.typed && c.kind.is_empty()).then(|| Settings::bare_line(&c.callsign, &c.text).to_owned());
            queue(&app, Say { c, station: false, sound, rate, from: id, by: handle, clip: Some(b), play: hear, how, words: true }, reply)?;
            if let Some(s) = clear {
                asked::heard(&app, who, s);
            } else if let Some(t) = typed {
                asked::read(&app, who, t);
            }
            Ok(())
        })
    })
}

/// A voice that came from the host, for this player: played after those before it. False: it has none, or isn't wanted.
pub(super) fn arrived(app: &St, who: &str, look: &crate::radio::Look, v: &Value, shown: Value) -> bool {
    let s = app.radio.settings();
    if !v["clip"].is_string() || s.app_wants() < if v["bot"] == true { Wants::All } else { Wants::App } || s.app.muted(v["by"].as_str().unwrap_or("")) {
        return false;
    }
    // Late is worse than never: the player still sees who spoke.
    let Some(place) = Place::take(&app.radio.coming, BEHIND) else { return false };
    let Some((sound, rate)) = opened(v) else { return false };
    if shown["text"] == "" && v["station"] != true {
        scenes::voice(app, who, &sound, rate);
    }
    let (app, who, look) = (app.clone(), who.to_owned(), look.clone());
    let how = match (v["station"] == true, shown["text"] == "") {
        (true, _) => "answer",
        (_, true) => "voice app",
        _ => "app",
    };
    tokio::spawn(async move {
        let _place = place;
        let turn = app.radio.turn.clone();
        let _mine = turn.lock().await;
        play(&app, &sound, rate);
        note_via(&app, &who, shown["text"].as_str().unwrap_or(""), how, shown["via"].as_str());
        changed(&app);
        faces::show(&app, &who, &look, shown);
        tokio::time::sleep(seconds(&sound, rate) + Duration::from_millis(200)).await;
    });
    true
}

/// For the page: whether a message would get anywhere, and the squadmates who can be muted.
pub(super) async fn view(app: &App) -> Value {
    let no = way(app).await.err();
    let mates: Vec<String> = match &*app.squad.lock().await {
        Squad::None => vec![],
        Squad::Host(h) => h.state().members.into_iter().filter(|m| !m.is_host).map(|m| m.handle).collect(),
        Squad::Member(m) => m.view().0.map(|s| s.members.into_iter().filter(|x| x.id != m.id).map(|m| m.handle).collect()).unwrap_or_default(),
    };
    json!({ "no": no, "mates": mates, "station": asked::view(app).await, "bot": app.radio.settings().app_wants() == Wants::All })
}
