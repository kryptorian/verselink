//! The landing request: one press of the player sends one request to the game, and the station they are at
//! answers on this PC. Arriving never sends anything. Where the player is goes to nobody else.

use super::*;
use crate::landing::{self, Ask, Move};

#[derive(Default)]
pub(super) struct Place {
    watch: std::sync::Mutex<landing::Watch>,
    ground: std::sync::Mutex<landing::Ground>,
    asked: std::sync::Mutex<Option<(std::time::Instant, Ask)>>,
    /// How many times in a row they asked for that, and which lines were said lately.
    times: std::sync::atomic::AtomicU32,
    said: std::sync::Mutex<landing::Said>,
    /// What the AI found for the next time: (control's reason, the pilot's question). And its last few lines.
    written: std::sync::Mutex<(Option<String>, Option<String>)>,
    old: std::sync::Mutex<Vec<String>>,
    writing: std::sync::atomic::AtomicBool,
    /// Until when the last line is heard.
    until: std::sync::Mutex<Option<std::time::Instant>>,
    /// They asked to leave: who answered them, and when. Control says goodbye once they fly.
    out: std::sync::Mutex<Option<(String, Ask, std::time::Instant)>>,
    n: AtomicUsize,
    /// The request that counts: a newer one ends the talk about the last.
    talk: AtomicUsize,
    /// A landing was granted there: until when touching down is that landing.
    /// What became of the last request, for the page.
    last: std::sync::Mutex<Option<Value>>,
    granted: std::sync::Mutex<Option<(String, std::time::Instant)>>,
}

#[cfg(test)]
impl Place {
    pub(super) fn asked_for_test(&self) -> std::sync::MutexGuard<'_, Option<(std::time::Instant, Ask)>> {
        self.asked.lock().unwrap()
    }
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
    let ask = wants(app);
    json!({ "at": at(app), "control": at(app).filter(|_| auto).map(|p| landing::called(&p)), "ask": ask.map(|a| a.0), "stoodMs": ask.and_then(|a| a.1), "speaks": own_station(app).name, "ai": clever(app), "last": *app.radio.place.last.lock().unwrap() })
}

/// Down, out or off the dock: what the player would ask for now.
fn wants(app: &App) -> Option<(Ask, Option<i64>)> {
    let f = app.hub.last_frame_value()?;
    app.radio.place.ground.lock().unwrap().ask(&f, app.hub.clock())
}

/// Asked again within this time, the pilot gets impatient, and control has a reason.
const AGAIN: Duration = Duration::from_secs(3 * 60);
/// So long control waits for the AI's words. After that it takes a ready line, and the AI's come next time.
const WORDS: Duration = Duration::from_millis(3_500);
/// A request to leave counts that long.
const LEAVING: Duration = Duration::from_secs(10 * 60);
/// From the landing position to the ground.
const TOUCHDOWN: Duration = Duration::from_secs(10 * 60);
/// It has to stand that long: a bounce is no landing.
const STANDS: Duration = Duration::from_secs(4);

/// Follows where the player is, for as long as the app runs.
pub(in crate::server) fn begin(app: &St) {
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let mut was = None;
        let mut down: Option<std::time::Instant> = None;
        loop {
            tokio::time::sleep(Duration::from_millis(1_500)).await;
            let Some(app) = weak.upgrade() else { break };
            let Some(f) = app.hub.last_frame_value() else { continue };
            // The pages offer landing or takeoff.
            let now = landing::landed(&f);
            app.radio.place.ground.lock().unwrap().tick(&f, app.hub.clock());
            let ask = wants(&app).map(|a| a.0);
            if ask != was {
                was = ask;
                changed(&app);
            }
            if now == Some(false) && speed(&f) > landing::AWAY {
                let o = app.radio.place.out.lock().unwrap().take();
                if let Some((me, ask, _)) = o.filter(|o| o.2.elapsed() < LEAVING) {
                    // Whatever was still to be said about the doors is over.
                    app.radio.place.talk.fetch_add(1, Ordering::SeqCst);
                    app.radio.place.asked.lock().unwrap().take();
                    app.radio.place.ground.lock().unwrap().gone();
                    let t = landing::off(&me, &app.radio.settings().callsign, ask, &mut app.radio.place.said.lock().unwrap());
                    quiet(&app).await;
                    control(&app, &me, &t).await;
                }
            }
            if now == Some(true) { down.get_or_insert_with(std::time::Instant::now); } else { down = None }
            if down.is_some_and(|t| t.elapsed() >= STANDS) {
                let g = app.radio.place.granted.lock().unwrap().take();
                if let Some((place, _)) = g.filter(|g| g.1 > std::time::Instant::now()) {
                    let n = app.radio.place.n.load(Ordering::SeqCst);
                    control(&app, &landing::called(&place), &landing::welcome(&place, &app.radio.settings().callsign, n)).await;
                }
            }
            let Some(m) = app.radio.place.watch.lock().unwrap().tick(&f, app.hub.clock()) else { continue };
            if matches!(m, Move::Left(_)) {
                app.radio.place.ground.lock().unwrap().gone();
            }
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

fn speed(f: &Value) -> f64 {
    f.pointer("/vehicle/state/flight/instruments/speed").and_then(Value::as_f64).unwrap_or(0.0).abs()
}

/// Lets the last line end first.
async fn quiet(app: &App) {
    let t = app.radio.place.until.lock().unwrap().map(|t| t.saturating_duration_since(std::time::Instant::now()));
    tokio::time::sleep(t.unwrap_or_default().min(Duration::from_secs(12))).await;
}

/// The smallest model mixes up who says what and why, so with that one the ready lines stay.
fn clever(app: &App) -> bool {
    let s = app.hub.settings.read().unwrap();
    s.ai_engine == "ollama" || s.ai_local.starts_with("gemma") && app.ai.installed(&s.ai_local)
}

/// The AI looks for new words in the background. They are only shown and spoken, and nothing else uses them.
fn write(app: &St, ask: Ask, times: u32) {
    let p = &app.radio.place;
    if !app.radio.settings().landing.ai || !clever(app) || p.writing.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tokio::spawn(async move {
        let s = app.hub.settings.read().unwrap().clone();
        let q = landing::prompt(ask, times, &app.radio.place.old.lock().unwrap().clone());
        let job = async { if s.ai_engine == "builtin" { app.ai.ask(&s, &q, |_| {}).await } else { crate::copilot::ask_ai(&s, &format!("{}\n\n{}", q.system, q.user), q.schema.clone()).await } };
        match tokio::time::timeout(Duration::from_secs(60), job).await {
            Ok(Ok(a)) => {
                let w = landing::written(&a);
                let mut old = app.radio.place.old.lock().unwrap();
                let (known, n) = (old.clone(), old.len());
                let new = |t: Option<String>| t.filter(|t| !known.contains(t));
                let w = (new(w.0), new(w.1));
                old.extend([&w.0, &w.1].into_iter().flatten().cloned());
                let cut = old.len().saturating_sub(6).min(n);
                old.drain(..cut);
                // Asked for something else meanwhile: these words don't fit any more.
                if app.radio.place.asked.lock().unwrap().is_some_and(|a| a.1 == ask) {
                    *app.radio.place.written.lock().unwrap() = w;
                }
            }
            Ok(Err(e)) => println!("[radio] no landing talk from the AI: {e}"),
            Err(_) => println!("[radio] the AI took too long for the landing talk"),
        }
        app.radio.place.writing.store(false, Ordering::SeqCst);
    });
}

/// A station's control says this to the player, on this PC only.
async fn control(app: &St, name: &str, text: &str) {
    say(app, true, name, text).await;
}

/// One side of the talk, heard and shown here only. Says how long it is. Without the voices it can still be read.
async fn say(app: &St, station: bool, name: &str, text: &str) -> Duration {
    let s = app.radio.settings();
    let mut c = Sent { callsign: name.into(), text: crate::radio::tidy(text, 300), effect: s.effect, ..Default::default() };
    if station {
        (c.voice, c.speed, c.fx) = (s.station.voice.clone(), 1.0, s.places.station());
    } else {
        (c.voice, c.speed, c.fx, c.look) = (s.voice.clone(), s.speed, s.places.now(None), s.look.clone());
    }
    let long = match if voices(app) { sound_of(app, &c).await } else { Err(String::new()) } {
        Ok((sound, rate)) => {
            let k = s.app.volume as f32;
            play_here(app, &sound.iter().map(|x| x * k).collect::<Vec<_>>(), rate, Duration::ZERO);
            face(app, &c, station, &sound, rate, Duration::ZERO, false);
            seconds(&sound, rate)
        }
        Err(_) => {
            faces::show(app, &c.callsign, &c.look, json!({ "station": station, "text": c.text, "ms": c.text.len() * 65, "after": 0, "step": 40, "levels": [] }));
            Duration::from_millis(c.text.len() as u64 * 65)
        }
    };
    *app.radio.place.until.lock().unwrap() = Some(std::time::Instant::now() + long);
    note(app, &c.callsign, &c.text, if station { "answer" } else { "me" });
    changed(app);
    long
}

/// Who asks: the game may have the same key, and somebody who spoke said the first line already.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum By {
    Key,
    Page,
    Voice,
}

/// The player asks to land or to leave: with their key, with a button on the page, or in words to the station.
/// It always ends in something they can see or hear.
pub(super) async fn request(app: &St, by: By, said: Option<Ask>) -> Result<Value, String> {
    let r = ask_for(app, by, said).await;
    let last = match &r {
        Ok(v) if v["ok"] == true => json!({ "text": v["said"], "good": true }),
        // On foot the key is only the game's.
        Ok(_) => return r,
        Err(e) => json!({ "text": e, "good": false }),
    };
    let mut l = last;
    l["atMs"] = json!(wall_ms());
    *app.radio.place.last.lock().unwrap() = Some(l);
    changed(app);
    if let (Err(e), By::Voice) = (&r, by) {
        let (s, me) = (app.radio.settings(), asked::called(app));
        control(app, &me, &format!("{}, {me}. {e}", if s.callsign.is_empty() { "Pilot" } else { &s.callsign })).await;
    }
    r
}

async fn ask_for(app: &St, by: By, said: Option<Ask>) -> Result<Value, String> {
    let s = app.radio.settings();
    let sends = by != By::Key || s.landing.sends();
    let ask = match wants(app) {
        Some(a) => said.unwrap_or(a.0),
        // The key is the game's too, and there it may do something else on foot.
        None if !sends => return Ok(json!({ "ok": false })),
        None => return Err("Sit down in your ship first.".into()),
    };
    let times = {
        let mut a = app.radio.place.asked.lock().unwrap();
        let again = a.is_some_and(|(t, was)| was == ask && t.elapsed() < AGAIN);
        if a.is_some_and(|(t, _)| t.elapsed() < Duration::from_secs(2)) {
            // Heard twice, over the talk key and in the voice channel.
            return if by == By::Voice { Ok(json!({ "ok": false })) } else { Err("One request at a time.".into()) };
        }
        *a = Some((std::time::Instant::now(), ask));
        if !again {
            app.radio.place.times.store(0, Ordering::SeqCst);
            *app.radio.place.written.lock().unwrap() = (None, None);
        }
        app.radio.place.times.fetch_add(1, Ordering::SeqCst) + 1
    };
    let leaving = ask != Ask::Land;
    // One press, one request. Nothing else in VerseLink sends it.
    let mut offered = true;
    if sends {
        let r = app.source.trigger(landing::ACTION).await;
        println!("[action] {} -> {}", landing::ACTION, r.status);
        // The game doesn't take it from apps: the station talks all the same, and the player presses the game's own key.
        offered = r.status != "unknown_action";
        if let Some(e) = Some(()).filter(|_| offered).and_then(|_| landing::refused(&r.status, &r.message)) {
            return Err(e);
        }
    }
    // The game doesn't always name the station. Then the player's own one answers.
    let place = at(app);
    let name = place.as_ref().map_or_else(|| asked::called(app), |p| landing::called(p));
    let n = app.radio.place.n.fetch_add(1, Ordering::SeqCst);
    *app.radio.place.out.lock().unwrap() = leaving.then(|| (name.clone(), ask, std::time::Instant::now()));
    let more = times > 1 && (place.is_some() || leaving);
    let mut lines = match () {
        _ if more => {
            let pilot = app.radio.place.written.lock().unwrap().1.take();
            write(app, ask, times);
            landing::again(&name, &s.callsign, ask, times, &mut app.radio.place.said.lock().unwrap(), pilot)
        }
        _ if place.is_none() && !leaving => landing::nowhere(&name, &s.callsign, n),
        _ => landing::talk(&name, &s.callsign, ask, n),
    };
    if by == By::Voice {
        lines.remove(0);
    }
    let (me, mine) = (app.clone(), app.radio.place.talk.fetch_add(1, Ordering::SeqCst) + 1);
    *app.radio.place.granted.lock().unwrap() = None;
    tokio::spawn(async move {
        let who = if s.callsign.is_empty() { "Pilot".to_owned() } else { s.callsign.clone() };
        let mut landing = place.map(|p| (p, std::time::Instant::now() + TOUCHDOWN)).filter(|_| !leaving);
        quiet(&me).await;
        for mut l in lines {
            tokio::time::sleep(Duration::from_millis(l.pause_ms)).await;
            // Control's reason: the AI's, if it has one by now.
            if more && l.station && l.pause_ms < 2_000 {
                let t = std::time::Instant::now();
                let p = &me.radio.place;
                while p.written.lock().unwrap().0.is_none() && p.writing.load(Ordering::SeqCst) && t.elapsed() < WORDS && p.talk.load(Ordering::SeqCst) == mine {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                if let Some(t) = p.written.lock().unwrap().0.take() {
                    l.text = landing::to_them(&name, &s.callsign, &t);
                }
            }
            // A newer request took over.
            if me.radio.place.talk.load(Ordering::SeqCst) != mine {
                return;
            }
            // From the first long pause on they may touch down.
            if l.pause_ms > 2_000 {
                *me.radio.place.granted.lock().unwrap() = landing.take();
            }
            let long = say(&me, l.station, if l.station { &name } else { &who }, &l.text).await;
            tokio::time::sleep(long).await;
        }
    });
    let what = match ask {
        Ask::Land => "Landing",
        Ask::Takeoff => "Takeoff",
        Ask::Undock => "Undocking",
    };
    let said = match () {
        _ if !offered => format!("{what}: the station answers you, but the game doesn't take this request from apps. Press {} in the game too.", landing::GAME_KEY),
        _ if sends => format!("{what} requested, and the game took it. Its own answer is on the game's screen."),
        _ => format!("{what}: the station answers you. The request itself comes from the game's own key."),
    };
    Ok(json!({ "ok": true, "sent": sends && offered, "ask": ask, "said": said }))
}
