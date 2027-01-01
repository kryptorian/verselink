//! Bases in their right place: a jump ends a way off the base, so the player puts it where they landed or clicked.
//! Also names the player says out loud, and clearing the bases that never got a name.
use super::{
    quick::{sphere_m, Done},
    *,
};

/// What can be put in its place after a landing.
const BASES: [&str; 6] = ["base", "camp", "city", "place", "station", "favourite"];
/// A base is asked about this far from where its spot is, if the game names it; else only this near.
const NAMED_M: f64 = 60_000.0;
const NEAR_M: f64 = 4_000.0;
/// Closer than this it is right already: one the player saved on the spot, and one the app put there roughly.
const SAME_M: f64 = 300.0;
const ROUGH_M: f64 = 40.0;

/// Spots taken off at once: as they were. Their place on a trip isn't kept.
#[derive(Debug, Clone)]
pub(super) enum Cleared {
    Spots(Vec<Bookmark>),
    Blocks(Vec<(u64, Vec<blocks::Block>)>),
}

impl Nav {
    /// The base the player seems to have landed at, and how far off its spot is: the one the game names, else the nearest.
    pub fn base_here(&self, frame: Option<&Value>, now_ms: i64) -> Option<(u64, String, f64)> {
        let (pos, t, _) = self.spot_now(frame, now_ms).ok()?;
        let body = self.fixes.last()?.body_key().to_owned();
        if is_space(&body) || self.marks_space(frame) {
            return None;
        }
        let here = self.local(pos, t, &body)?;
        let last = path(frame).last().and_then(|p| p.rsplit_once(" [").map(|(n, _)| n.to_owned())).filter(|n| *n != body).unwrap_or_default();
        let survey = self.survey_spot();
        let far = |b: &Bookmark| self.local(b.pos, b.saved_ms, &body).map(|p| sphere_m(p, here));
        self.saved.bookmarks.iter().filter(|b| b.body_key() == body && b.by.is_empty() && BASES.contains(&b.kind.as_str()) && !is_pin_name(&b.name) && survey != Some(b.id))
            .filter_map(|b| Some((!last.is_empty() && b.is_named(&last), b, far(b)?)))
            .filter(|(named, _, d)| *d < if *named { NAMED_M } else { NEAR_M })
            // A base before a mere place, then the nearest.
            .min_by(|a, b| (!a.0, !matches!(a.1.kind.as_str(), "base" | "city")).cmp(&(!b.0, !matches!(b.1.kind.as_str(), "base" | "city"))).then(a.2.total_cmp(&b.2)))
            .map(|(_, b, d)| (b.id, b.name.clone(), d))
    }

    /// The same, if it is worth asking: its spot isn't where the player stands.
    pub fn base_off(&self, frame: Option<&Value>, now_ms: i64) -> Option<(u64, String, f64)> {
        let b = self.base_here(frame, now_ms)?;
        let rough = self.saved.bookmarks.iter().any(|o| o.id == b.0 && o.near);
        (b.2 > if rough { ROUGH_M } else { SAME_M }).then_some(b)
    }

    pub fn fix_body(&self) -> String {
        self.fixes.last().map(|f| f.body_key().to_owned()).unwrap_or_default()
    }

    /// The base that the game names here, while its spot is only about there and the app doesn't know where the player is.
    pub fn base_rough(&self, frame: Option<&Value>, now_ms: i64) -> Option<String> {
        let (body, last) = (body(frame), path(frame).last().and_then(|p| p.rsplit_once(" [").map(|(n, _)| n.to_owned()))?);
        let lost = self.fixes.last().is_none_or(|f| f.body_key() != body) || self.spot_now(frame, now_ms).is_err();
        self.saved.bookmarks.iter().find(|b| lost && b.near && b.by.is_empty() && last != body && b.body_key() == body && b.is_named(&last)).map(|b| b.name.clone())
    }

    /// Puts a spot where the player is now. Without an id: the base they are at.
    pub fn move_here(&mut self, id: Option<u64>, frame: Option<&Value>, now_ms: i64) -> Result<(u64, String), String> {
        let (pos, t, flown) = self.spot_now(frame, now_ms)?;
        let id = match id {
            Some(id) => id,
            None => self.base_here(frame, now_ms).map(|b| b.0).ok_or("There is no base of yours near here. Say save base to save a new one.")?,
        };
        let f = self.fixes.last().cloned().ok_or("No position yet: type /showlocation in the game chat first.")?;
        let b = self.saved.bookmarks.iter().find(|b| b.id == id).ok_or("No such bookmark.")?;
        if b.body_key() != f.body_key() {
            return Err(format!("{} isn't where you are: it is {}.", b.name, if is_space(b.body_key()) { "in space".to_owned() } else { format!("on {}", b.body_key()) }));
        }
        let (name, far) = self.put(id, pos, t, (flown, flown, false))?;
        Ok((id, format!("{name} is where you are now{}{}", moved(far), if flown { ", as far as I can tell. Type /showlocation and do it again for the exact place." } else { "." })))
    }

    /// Puts a spot at a place clicked on the map, in radians.
    pub fn move_to(&mut self, id: u64, lat: f64, lon: f64, now_ms: i64) -> Result<String, String> {
        let b = self.saved.bookmarks.iter().find(|b| b.id == id).ok_or("No such bookmark.")?;
        let body = b.body_key().to_owned();
        let spin = *self.saved.spins.get(&body).ok_or("Calibrate this planet first.")?;
        if !(lat.abs() <= std::f64::consts::FRAC_PI_2 && lon.is_finite()) {
            return Err("No such place.".into());
        }
        let pos = spin.to_system(self.on_ground(&body, lat, lon, None), now_ms);
        // Its height may be one that the ship measured: that stays on this PC.
        let (name, far) = self.put(id, pos, now_ms, (false, false, true))?;
        Ok(format!("{name} is there now{}.", moved(far)))
    }

    /// `marks`: about there, worked out from the ship's way, clicked on the map.
    pub(super) fn put(&mut self, id: u64, pos: Pos, t: i64, marks: (bool, bool, bool)) -> Result<(String, Option<f64>), String> {
        let b = self.saved.bookmarks.iter().find(|b| b.id == id).ok_or("No such bookmark.")?;
        let (body, name) = (b.body_key().to_owned(), b.name.clone());
        let far = self.local(b.pos, b.saved_ms, &body).zip(self.local(pos, t, &body)).map(|(a, b)| sphere_m(a, b));
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id).ok_or("No such bookmark.")?;
        let was = Box::new(b.clone());
        (b.pos, b.saved_ms, b.near, b.flown, b.pin) = (pos, t, marks.0, marks.1, marks.2);
        self.did(Done::Moved(was));
        self.store();
        Ok((name, far))
    }

    pub(super) fn put_back(&mut self, w: Bookmark) -> Result<String, String> {
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == w.id).ok_or("That spot is gone already.")?;
        (b.pos, b.saved_ms, (b.near, b.flown, b.pin), b.surface) = (w.pos, w.saved_ms, (w.near, w.flown, w.pin), w.surface);
        b.body = w.body;
        let said = format!("{} is back where it was.", b.name);
        self.store();
        Ok(said)
    }

    /// Takes these spots off the map, or only the buildings drawn at them.
    pub fn clear_spots(&mut self, ids: &[u64], only_blocks: bool) -> Result<String, String> {
        let picked = |b: &&Bookmark| ids.contains(&b.id) && (!only_blocks || !b.blocks.is_empty());
        let old: Vec<Bookmark> = self.saved.bookmarks.iter().filter(picked).cloned().collect();
        let n = old.len();
        if n == 0 {
            return Err("Nothing picked.".into());
        }
        let many = if n == 1 { "" } else { "s" };
        if only_blocks {
            for b in self.saved.bookmarks.iter_mut().filter(|b| ids.contains(&b.id)) {
                b.blocks.clear();
            }
            self.did(Done::Cleared(Cleared::Blocks(old.into_iter().map(|b| (b.id, b.blocks)).collect())));
            self.store();
            return Ok(format!("Took the buildings off {n} spot{many}. Undo last mark brings them back."));
        }
        old.iter().for_each(|b| self.delete(b.id));
        self.did(Done::Cleared(Cleared::Spots(old)));
        Ok(format!("Took {n} spot{many} off the map. Undo last mark brings them back."))
    }

    pub(super) fn bring_back(&mut self, c: Cleared) -> String {
        let n = match c {
            Cleared::Spots(list) => {
                let list: Vec<Bookmark> = list.into_iter().filter(|b| !self.saved.bookmarks.iter().any(|o| o.id == b.id)).collect();
                self.saved.found_hidden.retain(|h| !list.iter().any(|b| b.found == *h));
                let n = list.len();
                self.saved.bookmarks.extend(list);
                self.saved.bookmarks.sort_by_key(|b| b.id);
                n
            }
            Cleared::Blocks(list) => {
                let n = list.len();
                for (id, blocks) in list {
                    if let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.id == id && b.blocks.is_empty()) {
                        b.blocks = blocks;
                    }
                }
                n
            }
        };
        self.store();
        format!("Brought {n} spot{} back.", if n == 1 { "" } else { "s" })
    }

    /// The name that was said: written like a name, or as the game or the player writes one that sounds the same
    /// (but not one of `wrong`, which the player turned down).
    pub fn said_name(&self, said: &str, wrong: &[String]) -> Option<String> {
        let plain = said.trim().trim_matches(|c: char| !c.is_alphanumeric());
        let low = plain.to_lowercase();
        let lead = ["the name of the base is ", "the name of this base is ", "the name of this place is ", "the name is ", "its name is ", "it is called ", "it's called ", "this is called ", "call it ", "name it ", "call this ", "name this ", "save it as ", "save as ", "this is ", "it's ", "it is "];
        // Only where the cut falls on the same letters.
        let cut = lead.iter().find(|l| low.starts_with(*l)).map_or(0, |l| l.len());
        let plain = plain.get(cut..).unwrap_or(plain).trim();
        if plain.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            return None;
        }
        let key = |t: &str| t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let heard = key(plain);
        let known = self.saved.qt_seen.iter().map(String::as_str).chain(self.saved.bookmarks.iter().filter(|b| !is_generic(b)).map(|b| b.name.as_str()));
        let like = known.filter(|n| !wrong.iter().any(|w| w == n)).map(|n| (letters_off(&heard, &key(n)), key(n).chars().count(), n)).filter(|(d, len, _)| if *len > 10 { *d * 10 <= *len * 3 } else { *d * 6 <= *len }).min_by_key(|x| x.0);
        like.map(|(.., n)| n.to_owned()).or_else(|| clean_name(&plain.split_whitespace().enumerate().map(|(i, w)| {
            let small = i > 0 && ["of", "the", "and", "at", "on", "in"].contains(&w.to_lowercase().as_str());
            let mut c = w.chars();
            if small { w.to_lowercase() } else { c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }
        }).collect::<Vec<_>>().join(" ")))
    }
}

fn is_pin_name(n: &str) -> bool {
    n.strip_prefix("Pin ").is_some_and(|x| x.parse::<u32>().is_ok())
}

/// The app named it itself: after the planet or the place, with a number.
pub fn is_generic(b: &Bookmark) -> bool {
    b.name.rsplit_once(' ').is_some_and(|(head, n)| n.parse::<u32>().is_ok() && (head == b.place || head == b.body || ["Location", "Base", "Camp"].contains(&head)))
}

fn moved(far: Option<f64>) -> String {
    far.filter(|m| *m >= 1.0).map_or(String::new(), |m| format!(", {} from where it was", distance_words(m)))
}

/// How many letters to change, add or leave out to make one from the other.
fn letters_off(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut left = i + 1;
        for (j, y) in b.iter().enumerate() {
            let new = (row[j] + usize::from(x != *y)).min(row[j + 1] + 1).min(left + 1);
            row[j] = std::mem::replace(&mut left, new);
        }
        row[b.len()] = left;
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_798_000_000_000;
    const SPIN: Spin = Spin { cx: 1e10, cy: 0.0, omega: 1e-4, t_ref_ms: T, at_ms: T, r_m: 295e3, span_s: 0.0 };

    fn at(east: f64, t: i64) -> Pos {
        let o = east / SPIN.r_m;
        SPIN.to_system(Pos { x: SPIN.r_m * o.cos(), y: SPIN.r_m * o.sin(), z: 0.0 }, t)
    }
    fn nav() -> Nav {
        let mut n = Nav::load(None);
        n.saved.spins.insert("Daymar".into(), SPIN);
        n
    }
    fn stand(n: &mut Nav, east: f64, t: i64) {
        n.fix(at(east, t), "Daymar", "Daymar", true, t);
        n.after_fix();
        n.explore_fix(None);
    }
    fn place(n: &Nav, id: u64) -> f64 {
        let b = n.saved.bookmarks.iter().find(|b| b.id == id).unwrap();
        let l = n.local(b.pos, b.saved_ms, "Daymar").unwrap();
        l.y.atan2(l.x) * SPIN.r_m
    }

    #[test]
    fn a_base_goes_where_the_player_landed() {
        let mut n = nav();
        stand(&mut n, 0.0, T);
        let id = n.save("Burchards Main Site", "base", "").unwrap().id;
        let cave = n.save("Hole", "cave", "").unwrap().id;
        assert!(n.base_off(None, T + 1_000).is_none(), "right there already");
        // An hour later the planet has turned; 1.5 km further on.
        let t = T + 3_600_000;
        stand(&mut n, 1_500.0, t);
        let (found, name, far) = n.base_off(None, t).unwrap();
        assert!(found == id && name == "Burchards Main Site" && (far - 1_500.0).abs() < 5.0, "{far}");
        let (_, said) = n.move_here(None, None, t).unwrap();
        assert!(said.contains("1.5 kilometres from where it was"), "{said}");
        assert!((place(&n, id) - 1_500.0).abs() < 2.0 && place(&n, cave).abs() < 2.0);
        assert!(n.base_off(None, t).is_none());
        n.undo_mark().unwrap();
        assert!(place(&n, id).abs() < 2.0);
        // Far from any base.
        stand(&mut n, 20_000.0, t + 60_000);
        assert!(n.base_here(None, t + 60_000).is_none() && n.move_here(None, None, t + 60_000).is_err());
        n.move_here(Some(id), None, t + 60_000).unwrap();
        assert!((place(&n, id) - 20_000.0).abs() < 2.0, "the one picked on the map");
    }

    #[test]
    fn a_base_goes_where_the_player_clicked() {
        let mut n = nav();
        stand(&mut n, 0.0, T);
        let id = n.save("Outpost", "base", "").unwrap().id;
        n.move_to(id, 0.0, 2_950.0 / SPIN.r_m, T + 900_000).unwrap();
        let b = n.saved.bookmarks[0].clone();
        assert!((place(&n, id) - 2_950.0).abs() < 2.0 && b.pin && !b.near);
        assert!(n.move_to(id, 9.0, 0.0, T).is_err() && n.move_to(99, 0.0, 0.0, T).is_err());
        n.undo_mark().unwrap();
        assert!(place(&n, id).abs() < 2.0 && !n.saved.bookmarks[0].pin);
    }

    #[test]
    fn nameless_bases_are_cleared_and_come_back() {
        let mut n = nav();
        stand(&mut n, 0.0, T);
        let (a, b, own) = (n.save("", "base", "").unwrap(), n.save("", "base", "").unwrap(), n.save("Burchards Main Site", "base", "").unwrap());
        assert!(a.name == "Daymar 1" && is_generic(&a) && is_generic(&b) && !is_generic(&own));
        n.set_blocks(own.id, &json!([["group", 0, 0, 70, 50, 8, 0]])).unwrap();
        n.clear_spots(&[a.id, own.id], true).unwrap();
        assert!(n.saved.bookmarks.iter().all(|b| b.blocks.is_empty()));
        n.undo_mark().unwrap();
        assert_eq!(n.saved.bookmarks[2].blocks.len(), 1);
        n.clear_spots(&[a.id, b.id], false).unwrap();
        assert_eq!(n.saved.bookmarks.len(), 1);
        n.undo_mark().unwrap();
        assert_eq!(n.saved.bookmarks.iter().map(|b| b.id).collect::<Vec<_>>(), [a.id, b.id, own.id]);
        assert!(n.clear_spots(&[], false).is_err());
    }

    #[test]
    fn a_said_name_is_written_like_one() {
        let mut n = nav();
        let name = |n: &Nav, t: &str| n.said_name(t, &[]).unwrap_or_default();
        assert_eq!(name(&n, "burchards main site."), "Burchards Main Site");
        assert_eq!(name(&n, "Call it edge of the world"), "Edge of the World");
        assert_eq!(name(&n, "It's called home"), "Home");
        assert_eq!(name(&n, "."), "");
        // As the game writes it.
        n.saved.qt_seen.push("Burchard's Main Site".into());
        assert_eq!(name(&n, "burchers main sight"), "Burchard's Main Site");
        assert_eq!(n.said_name("burchers main sight", &["Burchard's Main Site".into()]).as_deref(), Some("Burchers Main Sight"));
        assert_eq!(name(&n, "the name is Kudre Ore"), "Kudre Ore");
        assert_eq!((letters_off("abc", "abc"), letters_off("abc", "adc"), letters_off("", "ab"), letters_off("kitten", "sitting")), (0, 1, 2, 3));
    }
}
