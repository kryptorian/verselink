//! The station understands what is said to it in VerseLink itself, without Discord, and answers there.
//! A squadmate's voice is understood on the host's PC, when the host's station can do that; the player's own
//! always on their own PC. The words live in memory until the answer is made, and are never logged or saved.
//! The player's own are shown to them alone, so that they see what was understood.

use super::*;
use crate::{ears, hail};
use std::time::Instant;

/// After "Command?" and "Go ahead", this long the next words count without the name.
const OPEN: Duration = Duration::from_secs(20);
/// Messages being understood at once. Later ones would be answered long after they mattered.
const MOST: usize = 4;
/// Of a longer message only this much is looked at first: is it for the station at all?
const START_S: usize = 3;
const LONGEST_S: usize = 20;

#[derive(Default)]
pub(super) struct Asked {
    /// Squadmates who said only the name, until when their next words count.
    open: std::sync::Mutex<HashMap<String, Instant>>,
    busy: Arc<AtomicUsize>,
    /// The message that is being answered: since when, and how long understanding it took.
    now: std::sync::Mutex<Option<(Instant, Duration)>>,
    /// For the last answers: how long understanding took, and how long until the station spoke.
    waits: std::sync::Mutex<VecDeque<(Instant, Duration, Duration)>>,
}

pub(super) fn began(app: &App) {
    *app.radio.asked.now.lock().unwrap() = Some((Instant::now(), Duration::ZERO));
}

pub(super) fn understood(app: &App) {
    if let Some(n) = app.radio.asked.now.lock().unwrap().as_mut() {
        n.1 = n.0.elapsed();
    }
}

/// The station speaks. If somebody waited for that, it is known now how long.
pub(super) fn spoke(app: &App) {
    // Longer ago: that message was for somebody else.
    if let Some((t, u)) = app.radio.asked.now.lock().unwrap().take().filter(|n| n.0.elapsed() < Duration::from_secs(45) && n.1 > Duration::ZERO) {
        let mut w = app.radio.asked.waits.lock().unwrap();
        w.push_back((Instant::now(), u, t.elapsed()));
        if w.len() > 100 {
            w.pop_front();
        }
    }
}

/// In seconds, for the answers since then.
pub(super) fn waits(app: &App, since: Instant) -> Vec<(f64, f64)> {
    app.radio.asked.waits.lock().unwrap().iter().filter(|w| w.0 >= since).map(|w| (w.1.as_secs_f64(), w.2.as_secs_f64())).collect()
}

/// This PC can understand speech and speak.
pub(super) fn here(app: &App) -> bool {
    voices(app) && app.listen.ready()
}

/// The host's station understands this player's voice.
pub(super) async fn there(app: &App) -> bool {
    matches!(&*app.squad.lock().await, Squad::Member(m) if m.view().0.is_some_and(|s| s.hears))
}

/// The player talks in VerseLink, and nobody else is there to hear it.
pub(super) async fn alone(app: &App) -> bool {
    app.radio.settings().out.in_app() && !matches!(&*app.squad.lock().await, Squad::Member(_)) && inapp::way(app).await.is_err()
}

/// Tells the squad whether this host's station understands them.
pub(super) async fn tell(app: &App) {
    if let Squad::Host(h) = &*app.squad.lock().await {
        let Settings { station: s, out, .. } = app.radio.settings();
        // On Discord alone they wouldn't hear its answer.
        h.set_hears((s.on || s.listen) && here(app) && !matches!(out, Out::Squad | Out::Mic));
    }
}

/// What the station that answers this player is called.
pub(super) fn called(app: &App) -> String {
    Some(app.radio.hails.station.lock().unwrap().clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| landing::own_station(app).name)
}

/// All that a station answers to: its name, and what people call any station.
pub(super) fn names(app: &App) -> (Vec<String>, ears::Heed) {
    let set = app.radio.settings().station;
    let own = [set.name, landing::own_station(app).name, app.radio.hails.station.lock().unwrap().clone()];
    // The longer ones first, or "station" would be left over as the message.
    let long = own.iter().filter(|n| !n.is_empty()).flat_map(|n| [format!("{n} station"), format!("{n} control")]);
    (long.chain(own.clone()).chain(["Station control", "Command", "Station"].map(String::from)).filter(|n| !n.is_empty()).collect(), set.heed)
}

/// What was said to the station. Empty: only its name.
pub(super) fn message((names, heed): &(Vec<String>, ears::Heed), said: &str) -> Option<String> {
    names.iter().find_map(|n| ears::for_station(n, said, *heed))
}

/// The same with the station's name in front, if it isn't there.
pub(super) fn with_name(app: &App, said: &str) -> String {
    if message(&names(app), said).is_some() { said.to_owned() } else { format!("{}, {}", called(app), said.trim()) }
}

/// Something to pass on to everybody, not only to answer.
pub(super) fn for_all(message: &str) -> bool {
    message.split_whitespace().count() > 1 && !ears::check(message) && !ears::wants_out(message) && !hail::wants_support(message)
}

/// Shows the player what the station understood of their own words, and whether it was for the station.
pub(super) fn was(app: &App, said: &str, station: &str) {
    if station == "no" {
        app.radio.asked.now.lock().unwrap().take();
    }
    let mut v = app.radio.talking.lock().unwrap().clone();
    if v["phase"] == "sent" {
        (v["heard"], v["station"]) = (json!(said), json!(station));
        talking(app, v);
    }
}

/// No words in it. Alone with the station, the player still gets an answer.
pub(super) async fn unclear(app: &St, after: Duration) {
    was(app, "", "unclear");
    if alone(app).await {
        tokio::time::sleep(after).await;
        let who = Some(hails::own_name(app)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Pilot".into());
        if let Err(e) = station_to_player(app, &format!("{who}, {}. I didn't understand you. Say again?", called(app))).await {
            println!("[radio] the station couldn't answer: {e}");
        }
    }
}

/// Who understands the player, for the page: this PC, the host's, or nobody and why.
pub(super) async fn view(app: &App) -> Value {
    if there(app).await {
        return json!({ "by": "host", "name": called(app) });
    }
    json!({ "by": "here", "name": called(app), "no": listening::missing(app) })
}

/// A squadmate speaks to the station alone. Nobody hears them, so it says if it can't answer.
pub(super) fn only(app: &St, who: (String, String), sound: Vec<f32>) -> Result<(), String> {
    let s = app.radio.settings().station;
    if !(s.on || s.listen) || !here(app) {
        return Err("The station can't understand voices now.".into());
    }
    app.radio.asked.open.lock().unwrap().insert(who.0.clone(), Instant::now() + OPEN);
    heard(app, who, sound);
    Ok(())
}

/// A squadmate's voice on the host's PC, without its effects. `who`: their id in the session and their callsign.
pub(super) fn heard(app: &St, who: (String, String), sound: Vec<f32>) {
    let s = app.radio.settings().station;
    if !(s.on || s.listen) || !here(app) {
        return;
    }
    if app.radio.asked.busy.fetch_add(1, Ordering::SeqCst) >= MOST {
        app.radio.asked.busy.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let app = app.clone();
    tokio::spawn(async move {
        if let Err(e) = understand(&app, who, sound).await {
            println!("[radio] the station couldn't answer in VerseLink: {e}");
        }
        app.radio.asked.busy.fetch_sub(1, Ordering::SeqCst);
    });
}

/// A squadmate typed this and their character says it now: the station answers it as if they had said it.
pub(super) fn read(app: &St, (id, name): (String, String), t: String) {
    let s = app.radio.settings().station;
    if !(s.on || s.listen) || !voices(app) {
        return;
    }
    let open = app.radio.asked.open.lock().unwrap().remove(&id).is_some_and(|t| t > Instant::now());
    let asked = app.radio.hails.board.lock().unwrap().anything_for(&id);
    let Some(m) = message(&names(app), &t).or_else(|| (open || asked && hail::answer_in(&t).is_some()).then_some(t)) else { return };
    let app = app.clone();
    tokio::spawn(async move {
        // Their own words are queued first.
        tokio::time::sleep(Duration::from_millis(200)).await;
        if let Err(e) = answer_to(&app, id, name, &m).await {
            println!("[radio] the station couldn't answer in VerseLink: {e}");
        }
    });
}

async fn understand(app: &St, (id, name): (String, String), sound: Vec<f32>) -> Result<(), String> {
    let open = app.radio.asked.open.lock().unwrap().remove(&id).is_some_and(|t| t > Instant::now());
    // Whoever is asked for support may answer without the name.
    let asked = app.radio.hails.board.lock().unwrap().anything_for(&id);
    let (listen, names) = (app.listen.clone(), names(app));
    began(app);
    let m = tokio::task::spawn_blocking(move || crate::hostcost::work(crate::hostcost::Job::Listen, || -> Result<Option<String>, String> {
        let start = ears::RATE as usize * START_S;
        if !open && !asked && sound.len() > start * 3 / 2 && listen.words_of(&sound[..start], START_S)?.is_none_or(|t| message(&names, &t).is_none()) {
            return Ok(None);
        }
        let Some(t) = listen.words_of(&sound, LONGEST_S)? else { return Ok(None) };
        Ok(message(&names, &t).or_else(|| (open || asked && hail::answer_in(&t).is_some()).then(|| t.trim().to_owned())))
    }))
    .await
    .map_err(|_| "The recogniser stopped.")??;
    self::understood(app);
    match m {
        Some(m) => answer_to(app, id, name, &m).await,
        None => {
            app.radio.asked.now.lock().unwrap().take();
            Ok(())
        }
    }
}

/// The host's station answers a squadmate, and everybody hears it. The same as in the voice channel.
pub(super) async fn answer_to(app: &St, id: String, name: String, message: &str) -> Result<(), String> {
    let station = landing::own_station(app);
    let me = &station.name;
    let few = message.split_whitespace().count() < 2;
    if few {
        app.radio.asked.open.lock().unwrap().insert(id.clone(), Instant::now() + OPEN);
    }
    if message.is_empty() {
        return station_says(app, &hails::station_line(app, "go", &name), "answer").await;
    }
    if ears::wants_out(message) {
        return station_says(app, &format!("Copy, {name}. I only answer when you say my name."), "answer").await;
    }
    if let Some((line, steps)) = hails::told_by(app, (id.clone(), name.clone()), message, |n| async move { listening::relay(app, &n, message).await }).await {
        app.radio.asked.open.lock().unwrap().remove(&id);
        let r = station_says(app, &line, "relay").await;
        hails::voiced(app, steps, if r.is_ok() { crate::command::Voice::Said } else { crate::command::Voice::Failed });
        return r;
    }
    if few {
        return station_says(app, &format!("{name}, {me}. I hear you. Say again?"), "answer").await;
    }
    // Only their own VerseLink may ask their game.
    if crate::landing::spoken(message).is_some() {
        return station_says(app, &format!("{name}, {me}. Press your own landing key, and your station takes it from there."), "answer").await;
    }
    if ears::check(message) {
        return station_says(app, &hails::station_line(app, "check", &name), "answer").await;
    }
    let t = listening::relay(app, &name, message).await;
    station_says(app, &format!("{} {t}", station.to_all()), "relay").await
}
