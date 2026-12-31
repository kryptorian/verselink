//! The landing request: one press of the player sends one request to the game, and the station they are at
//! answers on this PC. Arriving never sends anything. Where the player is goes to nobody else.

use super::*;
use crate::landing::{self, Move};

#[derive(Default)]
pub(super) struct Place {
    watch: std::sync::Mutex<landing::Watch>,
    asked: std::sync::Mutex<Option<std::time::Instant>>,
    n: AtomicUsize,
}

pub(super) fn at(app: &App) -> Option<String> {
    app.radio.place.watch.lock().unwrap().at.clone()
}

/// Who speaks as the player's own station now. At a station, and if they want that, its control.
/// Only while nobody else hears it: in a squad or on Discord that would tell the others where they are.
pub(super) fn own_station(app: &App) -> crate::radio::Station {
    let s = app.radio.settings();
    let shared = in_squad(app) || app.radio.bot.try_lock().map_or(true, |b| b.is_some());
    match at(app).filter(|_| s.landing.auto && !shared) {
        Some(p) => crate::radio::Station { name: crate::radio::tidy(&landing::called(&p), 24), role: "station".into(), ..s.station },
        None => s.station,
    }
}

pub(super) fn view(app: &App) -> Value {
    let auto = app.radio.settings().landing.auto;
    let f = app.hub.last_frame_value();
    json!({ "at": at(app), "control": at(app).filter(|_| auto).map(|p| landing::called(&p)), "landed": f.as_ref().and_then(landing::landed), "speaks": own_station(app).name })
}

/// Follows where the player is, for as long as the app runs.
pub(in crate::server) fn begin(app: &St) {
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let mut was = None;
        loop {
            tokio::time::sleep(Duration::from_millis(1_500)).await;
            let Some(app) = weak.upgrade() else { break };
            let Some(f) = app.hub.last_frame_value() else { continue };
            // The pages offer landing or takeoff.
            let now = landing::landed(&f);
            if now != was {
                was = now;
                changed(&app);
            }
            let Some(m) = app.radio.place.watch.lock().unwrap().tick(&f, app.hub.clock()) else { continue };
            changed(&app);
            let s = app.radio.settings();
            // Only pilots are greeted, and only if they want the station to take over.
            if !s.landing.auto || !s.app.news || now != Some(false) {
                continue;
            }
            let who = if s.callsign.is_empty() { "Pilot" } else { &s.callsign };
            match m {
                Move::Arrived(p) => { let me = landing::called(&p); control(&app, &me, &format!("{who}, {me}. You are with me now. Ask when you want to land.")).await }
                Move::Left(_) => control(&app, &asked::called(&app), &format!("{who}, {} has you again.", asked::called(&app))).await,
            }
        }
    });
}

/// A station's control says this to the player, on this PC only.
async fn control(app: &St, name: &str, text: &str) {
    say(app, true, name, text).await;
}

/// One side of the talk, heard and shown here only. Without the voices it can still be read.
async fn say(app: &St, station: bool, name: &str, text: &str) {
    let s = app.radio.settings();
    let mut c = Sent { callsign: name.into(), text: crate::radio::tidy(text, 300), effect: s.effect, ..Default::default() };
    if station {
        (c.voice, c.speed, c.fx) = (s.station.voice.clone(), 1.0, s.places.station());
    } else {
        (c.voice, c.speed, c.fx, c.look) = (s.voice.clone(), s.speed, s.places.now(None), s.look.clone());
    }
    match if voices(app) { sound_of(app, &c).await } else { Err(String::new()) } {
        Ok((sound, rate)) => {
            let k = s.app.volume as f32;
            let pause = if station { BREATH } else { Duration::ZERO };
            play_here(app, &sound.iter().map(|x| x * k).collect::<Vec<_>>(), rate, pause);
            face(app, &c, station, &sound, rate, pause, false);
        }
        Err(_) => { faces::show(app, &c.callsign, &c.look, json!({ "station": station, "text": c.text, "ms": c.text.len() * 65, "after": 0, "step": 40, "levels": [] })); }
    }
    note(app, &c.callsign, &c.text, if station { "answer" } else { "me" });
    changed(app);
}

/// The player asks to land or to leave: with their key, or with the button on the page.
pub(super) async fn request(app: &St, key: bool) -> Result<Value, String> {
    let s = app.radio.settings();
    let sends = !key || s.landing.sends();
    let leaving = match app.hub.last_frame_value().as_ref().and_then(landing::landed) {
        Some(l) => l,
        // The key is the game's too, and there it may do something else on foot.
        None if !sends => return Ok(json!({ "ok": false })),
        None => return Err("Sit down in your ship first.".into()),
    };
    {
        let mut a = app.radio.place.asked.lock().unwrap();
        if a.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return Err("One request at a time.".into());
        }
        *a = Some(std::time::Instant::now());
    }
    // One press, one request. Nothing else in VerseLink sends it.
    if sends {
        let r = app.source.trigger(landing::ACTION).await;
        println!("[action] {} -> {}", landing::ACTION, r.status);
        if let Some(e) = landing::refused(&r.status, &r.message) {
            return Err(e);
        }
    }
    // Far from any station nobody answers.
    let Some(place) = at(app) else { return Ok(json!({ "ok": true, "sent": sends, "leaving": leaving })) };
    let (ask, copy) = landing::lines(&place, &s.callsign, leaving, app.radio.place.n.fetch_add(1, Ordering::SeqCst));
    let me = app.clone();
    tokio::spawn(async move {
        let who = if s.callsign.is_empty() { "Pilot".to_owned() } else { s.callsign };
        say(&me, false, &who, &ask).await;
        control(&me, &landing::called(&place), &copy).await;
    });
    Ok(json!({ "ok": true, "sent": sends, "leaving": leaving }))
}
