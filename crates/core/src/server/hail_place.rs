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
pub(super) struct Marks(std::sync::Mutex<HashMap<u64, Mark>>, std::sync::Mutex<HashMap<String, Mark>>);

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

/// What one row of the command screen says about a shared position.
pub(super) fn placed(p: &Value) -> Option<(Pos, i64, &str, u64)> {
    let s = &p["share"];
    Some((serde_json::from_value(s["pos"].clone()).ok()?, s["at"].as_i64()?, s["on"].as_str().unwrap_or(""), s["n"].as_u64().unwrap_or(0)))
}

/// The player goes to a squadmate who shares their position: a mark and the waypoint.
pub(super) fn go(app: &App, p: &Value) -> Result<String, String> {
    let name = p["name"].as_str().unwrap_or("");
    let (pos, at, on, n) = placed(p).ok_or(format!("{name} shares no position now."))?;
    let id = p["id"].as_str().unwrap_or("").to_owned();
    let mut marks = app.radio.marks.1.lock().unwrap();
    let mut nav = app.nav.lock().unwrap();
    let mut before = nav.target().map(|t| t.id);
    if let Some(m) = marks.remove(&id) {
        nav.delete(m.spot);
        if before == Some(m.spot) {
            before = m.before;
        }
    }
    let spot = nav.pilot_spot(name, on, pos, at)?;
    let _ = nav.set_target(Some(spot));
    marks.insert(id, Mark { spot, n, before });
    let lost = nav.hail_lost(spot);
    app.hub.send("nav", &nav.view(wall_ms()));
    Ok(if lost { format!("{name} is on a planet or moon that VerseLink can't tell. Ask them which one.") } else { format!("{name}'s position is your waypoint.") })
}

/// Keeps those marks as the squadmates share now: a new position moves one, no position ends it.
pub(super) fn follow_pilots(app: &App, pilots: &[Value]) {
    let mut marks = app.radio.marks.1.lock().unwrap();
    if marks.is_empty() {
        return;
    }
    let mut nav = app.nav.lock().unwrap();
    let mut changed = false;
    marks.retain(|id, m| {
        let row = pilots.iter().find(|p| p["id"] == **id);
        let now = row.and_then(placed);
        if now.as_ref().is_some_and(|p| p.3 == m.n) {
            return true;
        }
        changed = true;
        let going = nav.target().is_some_and(|t| t.id == m.spot);
        nav.delete(m.spot);
        let moved = now.and_then(|(pos, at, on, n)| Some((nav.pilot_spot(row?["name"].as_str().unwrap_or(""), on, pos, at).ok()?, n)));
        if going {
            let _ = nav.set_target(moved.map(|x| x.0).or(m.before));
        }
        match moved {
            Some((spot, n)) => {
                (m.spot, m.n) = (spot, n);
                true
            }
            None => false,
        }
    });
    if changed {
        app.hub.send("nav", &nav.view(wall_ms()));
    }
}

/// The squadmate whose shared position is the waypoint now, by their id.
pub(super) fn going(app: &App, nav: &crate::nav::Nav) -> Option<String> {
    let t = nav.target()?.id;
    app.radio.marks.1.lock().unwrap().iter().find(|m| m.1.spot == t).map(|m| m.0.clone())
}
