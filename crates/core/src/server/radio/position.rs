//! Before a position leaves this PC. While the player's own call for support is open, each /showlocation
//! they type waits here until they say yes; without an answer it is forgotten. And the one switch that
//! keeps every position here: to the squad, to those who come, shared spots and places on Discord.

use super::*;
use crate::nav::Pos;
use std::time::Instant;

/// This long the question waits for an answer.
const WAIT: Duration = Duration::from_secs(120);
const FILE: &str = "positions.json";
pub(in crate::server) const OFF: &str = "Sharing positions is switched off. You can switch it on under Settings, Privacy.";

struct Held {
    pos: Pos,
    at_ms: i64,
    since: Instant,
    /// The keys for "On my way" and "Can't come" answer this. Never once somebody else's call is there too:
    /// then they are about that.
    keys: bool,
}

#[derive(Default)]
pub(super) struct Position {
    held: std::sync::Mutex<Option<Held>>,
    off: AtomicBool,
}

impl Position {
    pub(super) fn load(dir: &std::path::Path) -> Self {
        // A file that can't be read counts as switched off.
        let off = match std::fs::read(dir.join(FILE)) {
            Ok(b) => serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["share"].as_bool()) != Some(true),
            Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        };
        Self { held: Default::default(), off: AtomicBool::new(off) }
    }
}

/// The player wants no position to leave this PC.
pub(in crate::server) fn off(app: &App) -> bool {
    app.radio.position.off.load(Ordering::SeqCst)
}

/// For whatever hands out a position.
pub(in crate::server) fn allowed(app: &App) -> Result<(), String> {
    if off(app) { Err(OFF.into()) } else { Ok(()) }
}

fn told(app: &App) {
    app.hub.send("hail", &hails::view(app));
    changed(app);
}

/// The question, for the page and the overlay.
pub(super) fn view(app: &App) -> Value {
    match &*app.radio.position.held.lock().unwrap() {
        Some(h) if h.since.elapsed() < WAIT => json!({ "keys": h.keys, "atMs": h.at_ms }),
        _ => Value::Null,
    }
}

/// A position for those who come: asks first. A newer one takes the place of one that still waits.
pub(super) fn ask(app: &App, pos: Pos, at_ms: i64) {
    let keys = !hails::incoming(app);
    *app.radio.position.held.lock().unwrap() = Some(Held { pos, at_ms, since: Instant::now(), keys });
    told(app);
    let k = app.radio.settings().hails;
    let press = if keys && !k.coming.is_empty() { format!(", or press {}", k.coming.replace('+', " ")) } else { String::new() };
    app.hub.squad(&format!("Send your position to those who come? Say: send my position{press}."));
}

/// The calls changed: the question goes with the call, and the keys with a call of somebody else.
pub(super) fn follow(app: &App, open: bool) {
    let gone = {
        let mut held = app.radio.position.held.lock().unwrap();
        if let Some(h) = held.as_mut().filter(|_| hails::incoming(app)) {
            h.keys = false;
        }
        !open && held.take().is_some()
    };
    if gone {
        told(app);
    }
}

/// Once a second: nobody answered, so it stays here.
pub(super) fn tick(app: &App) {
    let late = app.radio.position.held.lock().unwrap().take_if(|h| h.since.elapsed() >= WAIT).is_some();
    if late {
        told(app);
    }
}

/// The player's answer. Only a yes sends that one position.
pub(super) async fn answer(app: &St, yes: bool) -> Result<(), String> {
    let held = app.radio.position.held.lock().unwrap().take().filter(|h| h.since.elapsed() < WAIT).ok_or("No position is waiting. Type /showlocation in the game chat first.")?;
    told(app);
    if yes {
        hails::spot(app, held.pos, held.at_ms).await?;
        app.hub.squad("Your position goes to those who come.");
    } else {
        app.hub.squad("Your position stays here.");
    }
    Ok(())
}

/// A press of "On my way" or "Can't come" while the question is there and nobody else asks for support.
pub(super) async fn key(app: &St, r: crate::hail::Reply) -> Result<bool, String> {
    let yes = match r {
        crate::hail::Reply::Coming => true,
        crate::hail::Reply::No => false,
        _ => return Ok(false),
    };
    if view(app)["keys"] != true || hails::incoming(app) {
        return Ok(false);
    }
    answer(app, yes).await.map(|()| true)
}

/// What the words mean as an answer. `to_us`: said to the station or the copilot alone, so yes and no are enough.
fn meant(said: &str, to_us: bool) -> Option<bool> {
    let t = said.chars().filter(|c| *c != '\'' && *c != '\u{2019}').map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' }).collect::<String>();
    let words: Vec<&str> = t.split_whitespace().filter(|w| !["please", "ok", "okay"].contains(w)).collect();
    let t = words.join(" ");
    let is = |l: &[&str]| l.contains(&t.as_str());
    if is(&["dont send my position", "do not send my position", "dont send it", "do not send it", "dont send", "do not send", "keep my position"]) || (to_us && is(&["no", "nope", "negative", "cancel"])) {
        return Some(false);
    }
    (is(&["send my position", "send my location", "send position", "yes send my position", "yes send it"]) || (to_us && is(&["yes", "yeah", "yep", "affirmative", "send it", "send"]))).then_some(true)
}

/// Words said while the question is there. True: they answered it.
pub(in crate::server) async fn said(app: &St, said: &str, to_us: bool) -> bool {
    if view(app).is_null() {
        return false;
    }
    let Some(yes) = meant(said, to_us) else { return false };
    if let Err(e) = answer(app, yes).await {
        app.hub.squad(&e);
    }
    true
}

pub(in crate::server) async fn info(State(app): State<St>) -> Json<Value> {
    Json(json!({ "share": !off(&app) }))
}

/// The switch. Off also takes back what others have now, as far as the host can still be reached.
pub(in crate::server) async fn set(State(app): State<St>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap, body: Bytes) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let Some(share) = serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["share"].as_bool()) else { return error(StatusCode::BAD_REQUEST, "Bad request") };
    let was = off(&app);
    if !share {
        // First, so that nothing goes out meanwhile.
        app.radio.position.off.store(true, Ordering::SeqCst);
        app.radio.position.held.lock().unwrap().take();
    }
    let _ = std::fs::create_dir_all(&app.data_dir);
    if let Err(e) = std::fs::write(app.data_dir.join(FILE), json!({ "share": share }).to_string()) {
        told(&app);
        return error(StatusCode::INTERNAL_SERVER_ERROR, if share { format!("Couldn't save it: {e}") } else { format!("It is off until VerseLink closes, but that couldn't be saved: {e}") });
    }
    app.radio.position.off.store(!share, Ordering::SeqCst);
    let mut note = Value::Null;
    if !share && !was {
        if command::stop_sharing(&app).await.is_err() || hails::take_back(&app).await.is_err() {
            note = json!("Nothing more goes out. But the host couldn't take back the position you sent before: end your call for support, or leave the squad.");
        }
    }
    told(&app);
    command::spread(&app);
    Json(json!({ "share": share, "note": note })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clear_words_send_a_position() {
        assert_eq!((meant("Send my position.", false), meant("Don't send my position", false), meant("Do not send it.", false)), (Some(true), Some(false), Some(false)));
        // Said so that squadmates hear it: a plain yes may be for them.
        assert_eq!((meant("Yes.", false), meant("Yes, please.", true), meant("No.", false), meant("No", true)), (None, Some(true), None, Some(false)));
        for t in ["I will send my position later", "should I send my position", "on my way", "yes I think so", "never send my position", ""] {
            assert_eq!(meant(t, true), None, "{t}");
        }
    }

    #[test]
    fn the_switch_is_kept_and_a_broken_file_shares_nothing() {
        let d = std::env::temp_dir().join(format!("scdash-positions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let off = || Position::load(&d).off.load(Ordering::SeqCst);
        assert!(!off());
        for (text, is) in [(r#"{"share":false}"#, true), (r#"{"share":true}"#, false), ("{", true), ("{}", true)] {
            std::fs::write(d.join(FILE), text).unwrap();
            assert_eq!(off(), is, "{text}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
