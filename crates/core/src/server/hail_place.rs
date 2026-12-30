//! Where a call for support (radio/hails.rs) meets the map. In: only the numbers of a /showlocation
//! line. Out: a mark on this PC's map and its waypoint while the player is on the way, gone after that.
//! What the game says about place, ship or heading is never read here, so it can't get into a call.

use super::*;
use crate::nav::Pos;
use std::collections::HashMap;

struct Mark {
    spot: u64,
    n: u64,
    /// The waypoint before it.
    before: Option<u64>,
}

/// By the call's number.
#[derive(Default)]
pub(super) struct Marks(std::sync::Mutex<HashMap<u64, Mark>>);

/// The planet or moon that somebody names in their words, "" for none.
pub(super) fn named(app: &App, words: &str) -> String {
    app.nav.lock().unwrap().body_named_in(words)
}

/// Keeps the marks as the calls are now: one for each call that the player is on the way to.
pub(super) fn follow(app: &App, hails: &[Value]) {
    let mut marks = app.radio.marks.0.lock().unwrap();
    let mut nav = app.nav.lock().unwrap();
    let mut changed = false;
    let want: HashMap<u64, &Value> = hails.iter().filter(|h| h["where"].is_object()).filter_map(|h| Some((h["id"].as_u64()?, h))).collect();
    marks.retain(|id, m| {
        if want.contains_key(id) {
            return true;
        }
        let going = nav.target().is_some_and(|t| t.id == m.spot);
        nav.delete(m.spot);
        if going {
            let _ = nav.set_target(m.before);
        }
        changed = true;
        false
    });
    let mut say = None;
    for (id, h) in want {
        let (w, old) = (&h["where"], marks.get(&id));
        let n = w["n"].as_u64().unwrap_or(0);
        let Ok(pos) = serde_json::from_value::<Pos>(w["pos"].clone()) else { continue };
        if old.is_some_and(|m| m.n == n) {
            continue;
        }
        let name = h["name"].as_str().unwrap_or("");
        let Ok(b) = nav.hail_spot(name, h["on"].as_str().unwrap_or(""), pos, wall_ms() - w["age"].as_u64().unwrap_or(0).min(3_600_000) as i64) else { continue };
        // The first one becomes the waypoint. After that the player may have picked another.
        let now = nav.target().map(|t| t.id);
        let (go, before) = match old {
            Some(m) => (now == Some(m.spot), m.before),
            None => (true, now),
        };
        if let Some(m) = old {
            nav.delete(m.spot);
        }
        if go {
            let _ = nav.set_target(Some(b));
        }
        if old.is_none() {
            say = Some(if nav.hail_lost(b) { format!("{name} is on a planet or moon that VerseLink can't tell. Ask them which one.") } else { format!("{name}'s position is your waypoint now.") });
        }
        marks.insert(id, Mark { spot: b, n, before });
        changed = true;
    }
    if changed {
        app.hub.send("nav", &nav.view(wall_ms()));
        drop(nav);
        if let Some(t) = say {
            app.hub.say(&t, "voice");
        }
    }
}
