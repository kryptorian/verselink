//! What a name from the game is: a planet or moon with a map of its own, or a station (or anything
//! else) in space. The game's location names don't say, and a lone station stands exactly where a
//! planet's name would be. So: the id where it tells, words like "Station", places the player set a
//! quantum course to, and before all of that what the player says it is.
use std::collections::BTreeSet;

use super::*;

/// Words no planet or moon has in its name.
const STATION_WORDS: [&str; 13] = ["station", "harbor", "harbour", "port", "gateway", "transit", "platform", "depot", "shipyard", "terminal", "outpost", "hangar", "stop"];

pub(super) fn station_name(name: &str) -> bool {
    name.split(|c: char| !c.is_alphanumeric()).any(|w| STATION_WORDS.iter().any(|s| w.eq_ignore_ascii_case(s)))
}

/// A type that has a globe.
pub(super) fn is_globe(kind: &str) -> bool {
    matches!(kind, "planet" | "moon")
}

/// Whether the game's own id says that `name` is a planet or moon.
pub(super) fn by_id(frame: Option<&Value>, name: &str) -> bool {
    let h = frame.and_then(|f| f.pointer("/actor/state/location/hierarchy")).and_then(Value::as_array);
    h.is_some_and(|h| h.iter().any(|l| l["display_name"] == name && l["id"].as_str().is_some_and(body_id)))
}

impl Nav {
    /// Whether `name`, found where a planet's name would be, is one. `sure`: the game's id says so.
    pub(super) fn is_body(&self, name: &str, sure: bool) -> bool {
        if let Some(k) = self.saved.kinds.get(name) {
            return is_globe(k);
        }
        let known = || JUMP_ALT_M.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) || self.saved.spins.contains_key(name);
        !station_name(name) && (sure || known() || !self.saved.qt_seen.iter().any(|n| n == name))
    }

    /// Older versions took lone stations for planets: puts them on the map of space instead.
    pub(super) fn settle_all(&mut self) {
        let mut names: BTreeSet<String> = self.saved.bookmarks.iter().map(|b| b.body_key().to_owned()).collect();
        names.extend(self.track.iter().chain(&self.fixes).map(|f| f.body_key().to_owned()));
        names.extend(self.explored_bodies());
        names.retain(|n| !n.is_empty() && !is_space(n));
        let mut changed = false;
        for n in names {
            let mut paths = self.saved.bookmarks.iter().map(|b| &b.path).chain(self.track.iter().map(|f| &f.path)).filter(|p| p.iter().any(|e| e.split(" [").next() == Some(n.as_str()))).peekable();
            // Spots without names from the game keep the planet they have.
            let sure = paths.peek().is_none() || paths.any(|p| by_id(Some(&path_frame(p)), &n));
            if !self.is_body(&n, sure) {
                self.settle(&n, None);
                changed = true;
            }
        }
        if changed {
            self.store();
        }
    }

    /// `name` is no planet: its spots are in space, and it is a spot itself.
    fn settle(&mut self, name: &str, kind: Option<&str>) -> usize {
        let was = self.forget_body(name);
        let mut system = was.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
        let mut n = 0;
        for b in self.saved.bookmarks.iter_mut().filter(|b| b.body_key() == name) {
            let s = system_of("", &b.path).to_owned();
            if system.is_empty() {
                system.clone_from(&s);
            }
            (b.body, b.surface) = (space_in(if s.is_empty() { &system } else { &s }), false);
            n += 1;
        }
        for f in self.track.iter_mut().chain(&mut self.fixes).chain(&mut self.trail).filter(|f| f.body_key() == name) {
            (f.body, f.surface) = (space_in(system_of("", &f.path)), false);
        }
        if let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.found == name || b.name.eq_ignore_ascii_case(name)) {
            if let Some(k) = kind {
                k.clone_into(&mut b.kind);
            } else if b.kind == "place" {
                b.kind = "station".into();
            }
            return n;
        }
        let wanted = kind.is_some() || !(self.saved.found_off || self.saved.found_hidden.iter().any(|h| h == name));
        if let (Some((system, pos)), true, true) = (was, wanted, self.saved.bookmarks.len() < MAX_BOOKMARKS) {
            self.saved.next_id += 1;
            self.saved.bookmarks.push(Bookmark {
                id: self.saved.next_id, name: clean_name(name).unwrap_or_else(|| "Place".into()), pos, place: name.to_owned(), surface: false, saved_ms: wall(), kind: kind.unwrap_or("station").to_owned(),
                ore: String::new(), body: space_in(&system), path: vec![system], qt: Some(true), note: String::new(), shot: String::new(), found: name.to_owned(), near: false, area: 0.0, pin: false, look: Default::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new(),
            });
        }
        n
    }

    /// The player says what a place the game names is. A planet or moon gets a globe of its own,
    /// anything else is a spot on the map of space.
    pub fn mark(&mut self, name: &str, kind: &str) -> Result<String, String> {
        let (name, kind) = (name.trim().to_owned(), clean_kind(kind));
        if name.is_empty() || is_space(&name) {
            return Err("Pick a planet, moon or place first.".into());
        }
        self.saved.kinds.insert(name.clone(), kind.clone());
        let said = if is_globe(&kind) {
            self.unsettle(&name);
            format!("{name} is marked as a {kind}.")
        } else {
            let n = self.settle(&name, Some(&kind));
            let kept = if n > 0 { format!(" Your {n} spot{} there stay on that map.", if n == 1 { "" } else { "s" }) } else { String::new() };
            format!("{name} isn't a planet: it's on the map of its star system now.{kept}")
        };
        self.store();
        Ok(said)
    }

    /// The other way round: a spot of that name is a planet or moon after all.
    fn unsettle(&mut self, name: &str) {
        let Some(i) = self.saved.bookmarks.iter().position(|b| b.found == name && is_space(&b.body)) else { return };
        let b = &self.saved.bookmarks[i];
        let (id, system, pos, own) = (b.id, b.system().to_owned(), b.pos, !b.note.is_empty() || !b.shot.is_empty());
        self.know_body(name, &system, pos);
        // With a note or picture of the player's it stays a spot too.
        if !own {
            self.saved.bookmarks.remove(i);
            self.saved.trip.stops.retain(|s| *s != id);
            self.saved.target = self.saved.target.filter(|t| *t != id);
        }
        for b in self.saved.bookmarks.iter_mut().filter(|b| is_space(&b.body) && body(Some(&path_frame(&b.path))) == name) {
            (b.body, b.surface) = (name.to_owned(), true);
        }
    }
}

fn wall() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(names: &[(&str, &str)]) -> Value {
        let h: Vec<Value> = names.iter().map(|(n, i)| json!({ "display_name": n, "id": i })).collect();
        json!({ "actor": { "state": { "location": { "hierarchy": h } } } })
    }
    const NYX: [(&str, &str); 2] = [("Nyx System", "NyxSolarSystem"), ("Nyx", "NyxStar")];
    const DELTA: &str = "People's Service Station Delta";
    fn stand(n: &mut Nav, pos: Pos, f: &Value, t: i64) {
        let b = n.body_at(pos, Some(f));
        let fix = n.fix(pos, "", &b, false, t);
        fix.path = path(Some(f));
        n.after_fix();
        n.explore_fix(Some(f));
    }

    #[test]
    fn a_lone_station_is_no_planet() {
        let mut n = Nav::load(None);
        let pos = Pos { x: 8e9, y: 3e9, z: 1e6 };
        let f = at(&[NYX[0], NYX[1], (DELTA, "nyx_station_delta")]);
        assert_eq!(body(Some(&f)), DELTA);
        stand(&mut n, pos, &f, 1_000);
        assert_eq!(n.fixes[0].body, "Space (Nyx)");
        let b = &n.saved.bookmarks[0];
        assert_eq!((b.name.as_str(), b.kind.as_str(), b.body.as_str(), b.near), (DELTA, "station", "Space (Nyx)", false));
        assert!(n.explored_bodies().is_empty() && n.start_calibration(DELTA).is_err());
        // Without such a word: a planet, unless you set a quantum course to it before.
        let l = at(&[NYX[0], NYX[1], ("Levski", "levski")]);
        assert_eq!(n.body_at(pos, Some(&l)), "Levski");
        n.saved.qt_seen.push("Levski".into());
        assert_eq!(n.body_at(pos, Some(&l)), "Space (Nyx)");
        n.saved.qt_seen.push("Nyx I".into());
        assert_eq!(n.body_at(pos, Some(&at(&[NYX[0], NYX[1], ("Nyx I", "Nyx1")]))), "Nyx I");
    }

    #[test]
    fn stations_an_older_version_took_for_planets_move_to_space() {
        let mut n = Nav::load(None);
        let (pos, names) = (Pos { x: 8e9, y: 3e9, z: 1e6 }, vec!["Nyx System [NyxSolarSystem]".to_owned(), "Nyx [NyxStar]".into(), format!("{DELTA} [x]")]);
        n.fix(pos, "", DELTA, true, 5).path = names.clone();
        n.save("My locker", "", "").unwrap();
        n.know_body(DELTA, "Nyx", pos);
        n.know_body("Nyx I", "Nyx", pos);
        n.settle_all();
        assert_eq!(n.explored_bodies(), ["Nyx I"]);
        assert_eq!((n.fixes[0].body.as_str(), n.saved.bookmarks[0].body.as_str()), ("Space (Nyx)", "Space (Nyx)"));
        let s = n.saved.bookmarks[1].clone();
        assert_eq!((s.name.as_str(), s.kind.as_str(), s.pos), (DELTA, "station", pos));
        n.settle_all();
        assert_eq!(n.saved.bookmarks.len(), 2);
    }

    #[test]
    fn the_player_says_what_it_is() {
        let mut n = Nav::load(None);
        let (pos, f) = (Pos { x: 8e9, y: 3e9, z: 1e6 }, at(&[NYX[0], NYX[1], ("Glaciem Ring", "ring")]));
        stand(&mut n, pos, &f, 1_000);
        n.save("Good rocks", "mining", "").unwrap();
        assert_eq!(n.explored_bodies(), ["Glaciem Ring"]);
        assert!(n.mark("Glaciem Ring", "asteroids").unwrap().contains("Your 1 spot there"));
        assert_eq!(n.body_at(pos, Some(&f)), "Space (Nyx)");
        assert_eq!(n.saved.bookmarks[0].body, "Space (Nyx)");
        let ring = n.saved.bookmarks[1].clone();
        assert_eq!((ring.name.as_str(), ring.kind.as_str()), ("Glaciem Ring", "asteroids"));
        // Changed to another type, then a moon after all: everything goes back.
        n.set_kind(ring.id, "nebula", "").unwrap();
        assert_eq!((n.saved.kinds["Glaciem Ring"].as_str(), n.saved.bookmarks[1].kind.as_str()), ("nebula", "nebula"));
        n.set_kind(ring.id, "moon", "").unwrap();
        assert_eq!((n.saved.bookmarks.len(), n.saved.bookmarks[0].body.as_str()), (1, "Glaciem Ring"));
        assert_eq!(n.explored_bodies(), ["Glaciem Ring"]);
        assert_eq!(n.body_at(pos, Some(&f)), "Glaciem Ring");
        assert!(n.mark("Space (Nyx)", "moon").is_err());
        // Your own marker keeps the type you give it and stays a marker.
        let own = n.save("Red cloud", "nebula", "").unwrap();
        n.set_kind(own.id, "planet", "").unwrap();
        assert_eq!(n.saved.bookmarks[1].kind, "planet");
    }
}
