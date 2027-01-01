//! Quick marks: what is below the ship on a planet, or around it in space, with one press or a few words.
//! A mark goes where the player is now: at a position they just typed, or else where the app has moved them
//! on from it. The last marks can be taken back.
use super::*;

/// A position this new is where the player is, also in a moving ship.
const JUST_MS: i64 = 30_000;
/// After this long without a new position a slow player may be anywhere.
const NOW_MS: i64 = 10 * 60 * 1000;
/// Marks that can be taken back.
const KEEP: usize = 20;
/// Landed this close to a spot of the map: nothing to ask.
const NEAR_M: f64 = 1_000.0;

/// The phrase that does it, its name and its picture (web/marks.js; else a kind of spot).
pub type Mark = (&'static str, &'static str, &'static str);
/// At most nine are offered over the game, by number; the rest is on the Dashboard only.
pub const GROUND: &[Mark] = &[
    ("fill with water", "Water", "water"),
    ("no water below", "No water", "land"),
    ("island below", "Island", "island"),
    ("this is a beach", "Beach", "beach"),
    ("save cave", "Cave", "cave"),
    ("save mining spot", "Ore", "mining"),
    ("save base", "Base", "base"),
    ("save wreck", "Wreck", "wreck"),
    ("save enemy", "Enemy", "enemy"),
    ("save location", "Location", "place"),
    ("save camp", "Camp", "camp"),
    OBJECTIVE,
];
pub const OBJECTIVE: Mark = ("save mission objective", "My mission objective", "mission");
pub const SPACE: &[Mark] = &[
    ("save asteroid area", "Asteroids", "asteroids"),
    ("save nebula", "Nebula", "nebula"),
    ("save station", "Station", "station"),
    ("save asteroid station", "Asteroid station", "rockstation"),
    ("save wreck", "Wreck", "wreck"),
    ("save mining spot", "Ore", "mining"),
    ("save enemy", "Enemy", "enemy"),
    ("save space marker", "Marker", "other"),
    OBJECTIVE,
];
/// Puts the base the player landed at where they are (bases.rs); its name stands in the label.
pub const BASE_HERE: Mark = ("base is here", "My base is here", "base");
/// What the ground can be like at a mission's objective (objective.rs).
pub const TERRAIN: [Mark; 8] = [
    ("terrain water", "Water", "water"),
    ("terrain beach", "Beach", "beach"),
    ("terrain sand", "Sand", "sand"),
    ("terrain rock", "Rock", "rock"),
    ("terrain grass", "Grass", "grass"),
    ("terrain forest", "Forest", "leafy"),
    ("terrain snow", "Snow", "snow"),
    ("terrain cave", "Cave", "cave"),
];
/// What can be where the player landed, by number.
const LANDED: [&str; 7] = ["save base", "save camp", "save cave", "save mining spot", "save wreck", "save enemy", "save location"];
/// While water spreads with the ship this takes the place of "fill with water".
const STOP: Mark = ("stop filling", "Stop filling", "stop");

#[derive(Debug)]
pub(super) enum Done {
    /// A stroke on this planet, by its number (paint.rs).
    Painted(String, u64),
    Saved(u64),
    Moved(Box<Bookmark>),
    Cleared(bases::Cleared),
}

/// Where a mark goes: the position, its time, and whether it comes from the ship's own numbers.
pub(super) type Spot = (Pos, i64, bool);

impl Nav {
    pub fn quick_marks(&self, space: bool) -> Vec<Mark> {
        let mut list = if space { SPACE } else { GROUND }.to_vec();
        if !space && self.explore.filling.is_some() {
            list[0] = STOP;
        }
        list
    }

    /// What to offer after a landing; the objective only with a mission tracked.
    pub fn landed_marks(&self) -> Vec<Mark> {
        let own = self.tracked().is_some().then_some(OBJECTIVE);
        own.into_iter().chain(LANDED.iter().filter_map(|p| GROUND.iter().find(|m| m.0 == *p).copied())).collect()
    }

    /// Whether marks are about space now, not about the ground below.
    pub fn marks_space(&self, frame: Option<&Value>) -> bool {
        match frame {
            // The same as the Dashboard (onPlanet in web/navview.js): the altitude decides, and without instruments the names.
            Some(f) => match f.pointer("/vehicle/state/flight/instruments") {
                Some(i) => !i["altitude"].is_number(),
                None => body(frame).is_empty(),
            },
            None => self.fixes.last().is_some_and(|f| is_space(f.body_key())),
        }
    }

    /// The last position is too old to say where a slow player is.
    pub fn fix_old(&self, now_ms: i64) -> bool {
        self.explore.speed <= 20.0 && self.fixes.last().is_none_or(|f| now_ms - f.at_ms > NOW_MS)
    }

    pub(super) fn spot_now(&self, frame: Option<&Value>, now_ms: i64) -> Result<Spot, String> {
        let f = self.fixes.last().ok_or("No position yet: type /showlocation in the game chat first.")?;
        let at_fix = (f.pos, f.at_ms, false);
        let age = now_ms - f.at_ms;
        if age <= JUST_MS {
            return Ok(at_fix);
        }
        let lost = || Err("I don't know where you are any more. Type /showlocation, then do this again.".to_owned());
        let still = || if age <= NOW_MS { Ok(at_fix) } else { lost() };
        if !is_space(f.body_key()) {
            let Some((_, lat, lon, _)) = self.explore.place(now_ms).filter(|(b, ..)| *b == f.body_key()) else {
                return if self.explore.speed > 20.0 { lost() } else { still() };
            };
            let on = self.on_ground(f.body_key(), lat, lon, frame);
            let moved = self.local(f.pos, f.at_ms, f.body_key()).is_some_and(|p| sphere_m(p, on) > 60.0);
            if !moved {
                return still();
            }
            return Ok((self.saved.spins.get(f.body_key()).map_or(on, |s| s.to_system(on, now_ms)), now_ms, true));
        }
        // In space: along the way flown into the last position, as long as the ship didn't turn.
        match self.flown_on() {
            Some(m) if m < 500.0 => still(),
            Some(m) => self.sky_way().map_or_else(lost, |w| Ok((Pos { x: f.pos.x + w.x * m, y: f.pos.y + w.y * m, z: f.pos.z + w.z * m }, now_ms, true))),
            None => lost(),
        }
    }

    /// Whether to ask a player who just landed what is here: not in space, not at a spot they have already.
    /// Tells if the app knows where they are, and the name the game gives the place ("" out in the wild).
    pub fn landed_at(&self, frame: Option<&Value>, now_ms: i64) -> Option<(bool, String)> {
        let body = body(frame);
        if body.is_empty() || self.marks_space(frame) {
            return None;
        }
        let last = path(frame).last().and_then(|p| p.rsplit_once(" [").map(|(n, _)| n.to_owned())).filter(|n| *n != body && !is_system_name(n)).unwrap_or_default();
        let named = |b: &Bookmark| !last.is_empty() && b.body_key() == body && b.is_named(&last);
        let here = self.fixes.last().filter(|f| f.body_key() == body).and_then(|_| self.spot_now(frame, now_ms).ok()).map(|(pos, t, _)| (pos, t));
        let local = here.and_then(|(pos, t)| self.local(pos, t, &body));
        let near = |b: &Bookmark| b.body_key() == body && local.zip(self.local(b.pos, b.saved_ms, &body)).is_some_and(|(a, b)| sphere_m(b, a) < NEAR_M);
        (!self.saved.bookmarks.iter().any(|b| named(b) || near(b))).then_some((here.is_some(), last))
    }

    /// Saves a spot where the player is now. One worked out from the ship's way is "about here".
    pub fn save_here(&mut self, name: &str, kind: &str, ore: &str, frame: Option<&Value>, now_ms: i64) -> Result<Bookmark, String> {
        let (pos, at_ms, flown) = self.spot_now(frame, now_ms)?;
        let mut b = self.save(name, kind, ore)?;
        if flown {
            let s = self.saved.bookmarks.iter_mut().find(|s| s.id == b.id).ok_or("No such bookmark.")?;
            (s.pos, s.saved_ms, s.near, s.flown) = (pos, at_ms, true, true);
            b = s.clone();
            self.store();
        }
        self.did(Done::Saved(b.id));
        Ok(b)
    }

    pub(super) fn did(&mut self, d: Done) {
        self.quick.push(d);
        if self.quick.len() > KEEP {
            self.quick.remove(0);
        }
    }

    /// Takes the last mark back, whether paint or a spot.
    pub fn undo_mark(&mut self) -> Result<String, String> {
        match self.quick.pop().ok_or("No mark to take back.")? {
            Done::Painted(body, stroke) => {
                if self.paint.last_stroke(&body) != Some(stroke) {
                    return Err("The map was changed since. Use Undo on the Exploration page.".into());
                }
                self.unpaint(&body)?;
                self.explore_changed();
                Ok("Took the last mark off the map.".into())
            }
            Done::Moved(was) => self.put_back(*was),
            Done::Cleared(what) => Ok(self.bring_back(what)),
            Done::Saved(id) => {
                let name = self.saved.bookmarks.iter().find(|b| b.id == id).map(|b| b.name.clone()).ok_or("That spot is gone already.")?;
                self.delete(id);
                Ok(format!("Took {name} off the map."))
            }
        }
    }
}

/// Metres along the ground between two places of a planet.
pub(super) fn sphere_m(a: Pos, b: Pos) -> f64 {
    let k = a.len().max(1.0) / b.len().max(1.0);
    a.sub(Pos { x: b.x * k, y: b.y * k, z: b.z * k }).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_798_000_000_000;

    fn ship(speed: f64, alt: Option<f64>, body: Option<&str>) -> Value {
        let mut names = vec![json!({ "display_name": "Stanton", "id": "StantonStar" })];
        names.extend(body.map(|b| json!({ "display_name": b, "id": "Stanton2b" })));
        json!({ "actor": { "state": { "location": { "hierarchy": names } } }, "vehicle": { "state": { "name": "Cutlass", "quantum_travel": { "state": "QUANTUM_TRAVEL_STATE_IDLE" },
            "flight": { "instruments": { "speed": speed, "heading": 90.0, "altitude": alt, "radar_altitude": alt.map(|_| 300.0), "g_meter": { "current": 0.0 } } } } } })
    }

    #[test]
    fn a_mark_goes_where_the_ship_is_now() {
        let mut n = Nav::load(None);
        n.saved.spins.insert("Daymar".into(), Spin { cx: 1e10, cy: 0.0, omega: 1e-4, t_ref_ms: T, at_ms: T, r_m: 295e3, span_s: 0.0 });
        assert!(n.save_here("", "cave", "", None, T).is_err());
        let f = ship(200.0, Some(700.0), Some("Daymar"));
        n.explore_step(&f, T);
        let pos = n.saved.spins["Daymar"].to_system(Pos { x: 295.7e3, y: 0.0, z: 0.0 }, T);
        n.fix(pos, "", "Daymar", true, T);
        n.after_fix();
        n.explore_fix(Some(&f));
        // Just typed: exactly there.
        let b = n.save_here("", "cave", "", Some(&f), T + 5_000).unwrap();
        assert!(b.pos == pos && !b.near && !b.flown && n.share(b.id, "Cave", "Daymar").is_ok());
        // A minute on at 200 m/s to the east: 12 km further, on the ground (400 m), about here, and not for friends.
        let mut t = T;
        while t < T + 60_000 {
            t += 500;
            n.explore_step(&f, t);
        }
        let b = n.save_here("", "wreck", "", Some(&f), t).unwrap();
        let l = n.local(b.pos, b.saved_ms, "Daymar").unwrap();
        assert!((l.y.atan2(l.x) * 295.7e3 - 12_000.0).abs() < 200.0 && (l.len() - 295.4e3).abs() < 5.0, "{l:?}");
        assert!(b.near && b.flown && n.share(b.id, "Wreck", "Daymar").is_err());
        // Taken back one by one, newest first; the paint too.
        n.water_here(Some(&f), false, t).unwrap();
        assert_eq!(n.quick_marks(false)[0].0, "stop filling");
        assert!(n.undo_mark().unwrap().starts_with("Took the last mark") && n.undo_mark().is_ok() && n.undo_mark().is_ok() && n.undo_mark().is_err());
        assert!(n.saved.bookmarks.is_empty() && n.painted("Daymar")["dabs"].as_array().unwrap().is_empty());
        // Painted by hand in between: that stays.
        n.land_here(Some(&f), true, t).unwrap();
        n.paint("Daymar", &json!([[0.5, 0.5, 0.01, "water"]]), t).unwrap();
        assert!(n.undo_mark().is_err() && n.painted("Daymar")["dabs"].as_array().unwrap().len() == 2);
        // Long after the last position nobody knows.
        assert!(n.save_here("", "cave", "", Some(&f), t + 3_600_000).is_err());
        // There now: exact, and it can be shared.
        n.land_here(Some(&f), true, t).unwrap();
        let id = n.save_here("", "cave", "", Some(&f), t).unwrap().id;
        n.fix(Pos { z: 1.0, ..pos }, "", "Daymar", true, t + 1_000);
        n.move_here(Some(id), None, t + 1_000).unwrap();
        assert!(n.share(id, "Cave", "Daymar").is_ok());
    }

    #[test]
    fn in_space_along_the_way_until_a_turn() {
        let mut n = Nav::load(None);
        let f = ship(500.0, None, None);
        let (mut t, at) = (T, |x: f64| Pos { x: 2e10 + x, y: 1e9, z: 0.0 });
        let fix = |n: &mut Nav, p: Pos, t: i64| {
            n.fix(p, "", "Space (Stanton)", false, t).path = path(Some(&f));
            n.set_fix_heading(Some(90.0));
            n.after_fix();
            n.explore_fix(Some(&f));
        };
        fix(&mut n, at(0.0), t);
        let fly = |n: &mut Nav, s: i64, g: f64, t: &mut i64| for _ in 0..s * 4 {
            *t += 250;
            let mut f = f.clone();
            f["vehicle"]["state"]["flight"]["instruments"]["g_meter"]["current"] = json!(g);
            n.sky_step(&f, *t);
        };
        fly(&mut n, 20, 0.0, &mut t);
        fix(&mut n, at(10_000.0), t);
        fly(&mut n, 60, 0.0, &mut t);
        let b = n.save_here("", "asteroids", "", Some(&f), t).unwrap();
        assert!(b.near && b.flown && (b.pos.x - at(40_000.0).x).abs() < 1_000.0 && b.pos.y == 1e9, "{:?}", b.pos);
        fly(&mut n, 10, 6.0, &mut t);
        assert!(n.save_here("", "asteroids", "", Some(&f), t).is_err());
        assert!(n.marks_space(Some(&f)) && !n.marks_space(Some(&ship(1.0, Some(5.0), Some("Daymar")))) && n.marks_space(None));
    }

    #[test]
    fn every_mark_is_a_command_for_the_app_only() {
        use crate::copilot::{parse, Command};
        for (p, label, _) in GROUND.iter().chain(SPACE).chain(&TERRAIN).chain([&STOP]) {
            assert!(matches!(parse(p), Some(Command::Nav(_))), "{p}");
            assert!(!label.is_empty());
        }
    }
}
