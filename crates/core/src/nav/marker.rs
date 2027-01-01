//! A waypoint for a marker that the game shows but doesn't tell: the player flies straight at it between two
//! /showlocation, and says how far away it still is. The line and the distance give the place, roughly.
use super::{quick::{sphere_m, Done}, *};

/// The two positions lie at least this far apart.
const LEG_M: f64 = 200.0;
/// Farther than this no marker is, in metres.
const FAR_M: f64 = 2e11;
/// Another distance within this time corrects the one just said.
const AGAIN_MS: i64 = 90_000;
/// The whole thing is forgotten after this.
const OPEN_MS: i64 = 1_200_000;

#[derive(Debug, Clone, Default)]
pub(super) struct Finder {
    began: i64,
    a: Option<Fix>,
    b: Option<Fix>,
    /// Saved with this spot, at this time.
    done: Option<(u64, i64)>,
}

impl Nav {
    pub fn finder_start(&mut self, now_ms: i64) -> String {
        self.finder = Some(Finder { began: now_ms, ..Default::default() });
        "Point your ship straight at the marker, then type /showlocation.".into()
    }

    pub fn finder_stop(&mut self) {
        self.finder = None;
    }

    /// Whether the app waits for a position or a distance.
    pub fn finding(&self, now_ms: i64) -> bool {
        self.finder.as_ref().is_some_and(|f| now_ms - f.began < OPEN_MS && f.done.is_none_or(|d| now_ms - d.1 < AGAIN_MS))
    }

    /// Whether a distance can be said now.
    pub fn finder_waits(&self, now_ms: i64) -> bool {
        self.finding(now_ms) && self.finder.as_ref().is_some_and(|f| f.b.is_some())
    }

    /// For the pages: 1 the first position, 2 the second, 3 the distance, 4 saved.
    pub fn finder_view(&self, now_ms: i64) -> Value {
        let Some(f) = self.finder.as_ref().filter(|_| self.finding(now_ms)) else { return Value::Null };
        let step = if f.done.is_some() { 4 } else if f.b.is_some() { 3 } else if f.a.is_some() { 2 } else { 1 };
        json!({ "step": step, "name": f.done.and_then(|d| self.spot_name(d.0)), "left_ms": f.done.map_or(OPEN_MS - (now_ms - f.began), |d| AGAIN_MS - (now_ms - d.1)) })
    }

    /// A new position came in: what to do next, if it was for this.
    pub fn finder_fix(&mut self, now_ms: i64) -> Option<String> {
        if !self.finding(now_ms) {
            return None;
        }
        let f = self.fixes.last()?.clone();
        let old = self.finder.as_ref()?.clone();
        if old.done.is_some() || f.at_ms < old.began - 5_000 {
            return None;
        }
        let calibrated = is_space(f.body_key()) || self.local(f.pos, f.at_ms, f.body_key()).is_some();
        if !calibrated {
            self.finder = None;
            return Some(format!("{} isn't calibrated yet, so I can't draw a line there. Calibrate it first, or do this from space.", f.body_key()));
        }
        let first = |n: &mut Self, why: &str| {
            n.finder = Some(Finder { began: now_ms, a: Some(f.clone()), ..Default::default() });
            Some(format!("{why}Now fly straight at the marker for ten seconds or longer, stop, and type /showlocation again."))
        };
        // The distance is still open and they typed another: a longer line, if it is on the way.
        let Some(a) = old.a else { return first(self, "Got it. ") };
        if a.at_ms == f.at_ms || old.b.as_ref().is_some_and(|b| b.at_ms == f.at_ms) {
            return None;
        }
        let Some((_, _, len)) = self.leg(&a, &f) else { return first(self, "You jumped or changed planet on the way, so this is the new start. ") };
        if len < LEG_M {
            return Some(format!("That is only {} from the first position. Fly straight at the marker a bit longer, stop, and type /showlocation again.", distance_words(len)));
        }
        let n = self.finder.as_mut()?;
        (n.b, n.began) = (Some(f), now_ms);
        Some("Got the line. How many kilometres away is the marker now? Say the number.".into())
    }

    /// The way between the two: both fixed on the planet or in space, and how long it is.
    fn leg(&self, a: &Fix, b: &Fix) -> Option<(Pos, Pos, f64)> {
        let space = is_space(b.body_key());
        if space != is_space(a.body_key()) || (!space && a.body_key() != b.body_key()) || b.at_ms - a.at_ms > FIX_PAIR_MS || other_system(a.at(), b.at()) {
            return None;
        }
        let (p, q) = if space { (!body_local(a.pos) && !body_local(b.pos)).then_some((a.pos, b.pos))? } else { (self.local(a.pos, a.at_ms, b.body_key())?, self.local(b.pos, b.at_ms, b.body_key())?) };
        let len = q.sub(p).len();
        // Faster than ships fly: a quantum jump, which ends beside the marker and not on the line.
        (len < 2_500.0 * ((b.at_ms - a.at_ms) as f64 / 1000.0).max(1.0)).then_some((p, q, len))
    }

    /// How far the marker is from the second position, in metres: saves it there and makes it the waypoint.
    pub fn finder_far(&mut self, far: f64, now_ms: i64) -> Result<(u64, String), String> {
        let f = self.finder.clone().filter(|_| self.finder_waits(now_ms)).ok_or("First fly straight at the marker between two /showlocation.")?;
        let (Some(a), Some(b)) = (f.a, f.b) else { return Err("First fly straight at the marker between two /showlocation.".into()) };
        if !(far.is_finite() && (50.0..FAR_M).contains(&far)) {
            return Err("That distance can't be right. Say it in kilometres, such as twelve point four.".into());
        }
        let (p, q, len) = self.leg(&a, &b).ok_or("The two positions don't fit together any more. Start again.")?;
        let d = q.sub(p);
        let on = |k: f64| Pos { x: q.x + d.x / len * k, y: q.y + d.y / len * k, z: q.z + d.z / len * k };
        let space = is_space(b.body_key());
        // Where it is, when, and on which planet.
        let (pos, t, body) = if space {
            let end = on(far);
            let system = system_of(b.body_key(), &b.path);
            // On a planet or moon that the line ends at: it turns with it.
            let world = self.saved.spins.iter().find(|(n, s)| {
                let (x, y) = (end.x - s.cx, end.y - s.cy);
                (x * x + y * y + end.z * end.z).sqrt() < s.r_m * 1.03 && self.saved.bookmarks.iter().find(|o| o.body_key() == *n).is_none_or(|o| { let other = system_of(&o.body, &o.path); other.is_empty() || system.is_empty() || other == system })
            });
            match world.map(|(n, s)| (n.clone(), *s)) {
                Some((name, s)) => {
                    let l = s.to_body(end, b.at_ms);
                    let g = self.on_ground(&name, (l.z / l.len()).asin(), l.y.atan2(l.x), None);
                    (s.to_system(g, b.at_ms), b.at_ms, name)
                }
                None => (end, b.at_ms, b.body.clone()),
            }
        } else {
            let body = b.body_key().to_owned();
            let g = self.ground_ahead(&body, p, q, far)?;
            (self.saved.spins.get(&body).filter(|_| !body_local(b.pos)).map_or(g, |s| s.to_system(g, b.at_ms)), b.at_ms, body)
        };
        let ground = !is_space(&body);
        // Said again, or flown again for the same marker: that one moves.
        let id = match f.done.map(|d| d.0).or(self.saved.marker.filter(|m| self.saved.target == Some(*m))).filter(|id| self.saved.bookmarks.iter().any(|o| o.id == *id && is_space(o.body_key()) != ground)) {
            Some(id) => {
                self.put(id, pos, t, (true, false, ground))?;
                if let Some(o) = self.saved.bookmarks.iter_mut().find(|o| o.id == id) {
                    (o.body, o.surface) = (body, ground);
                }
                id
            }
            None => {
                let title = self.tracked().map(|(t, _)| t.to_owned()).filter(|t| !t.is_empty());
                let n = self.saved.bookmarks.iter().filter_map(|o| o.name.strip_prefix("Marker ")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
                let new = self.save(title.as_deref().unwrap_or(&format!("Marker {n}")), if title.is_some() { "mission" } else { "other" }, "")?;
                let o = self.saved.bookmarks.iter_mut().find(|o| o.id == new.id).ok_or("No such bookmark.")?;
                (o.pos, o.saved_ms, o.surface, o.near, o.pin, o.place) = (pos, t, ground, true, ground, String::new());
                if o.body != body {
                    (o.body, o.path) = (body, if ground { Vec::new() } else { b.path.clone() });
                }
                self.did(Done::Saved(new.id));
                new.id
            }
        };
        self.saved.marker = Some(id);
        self.set_target(Some(id))?;
        // The nose points at it: the compass needn't learn that again.
        self.aim_again();
        if let Some(f) = &mut self.finder {
            f.done = Some((id, now_ms));
        }
        let name = self.spot_name(id).unwrap_or_default();
        Ok((id, format!("{name} is your waypoint, about {} ahead of where you typed it. Wrong number? Say it again. Do the same again closer by for a better place.", distance_words(far))))
    }

    /// The ground this far from `q` in a straight line, on the way that led from `p` to `q`.
    fn ground_ahead(&self, body: &str, p: Pos, q: Pos, far: f64) -> Result<Pos, String> {
        let up = Pos { x: q.x / q.len(), y: q.y / q.len(), z: q.z / q.len() };
        let d = q.sub(p);
        let rise = d.dot(up);
        let side = d.sub(Pos { x: up.x * rise, y: up.y * rise, z: up.z * rise });
        // Steep up, and not the small climb of a level flight: what it points at isn't on this planet.
        if rise > side.len() * 0.5 {
            return Err("That marker is up in space. Fly out to space first and do it there.".into());
        }
        let flat = side.len();
        let way = if flat > d.len() * 0.02 { Pos { x: side.x / flat, y: side.y / flat, z: side.z / flat } } else { Pos { x: 0.0, y: 0.0, z: 0.0 } };
        let mut r = self.on_ground(body, (q.z / q.len()).asin(), q.y.atan2(q.x), None).len();
        let mut at = q;
        for _ in 0..3 {
            // The triangle of the planet's middle, the ship and the marker.
            let c = (q.len() * q.len() + r * r - far * far) / (2.0 * q.len() * r);
            if c < -1.0 {
                return Err("That is farther than the other side of this planet. Is the marker somewhere else? Then do it from space.".into());
            }
            let o = c.min(1.0).acos();
            let dir = Pos { x: up.x * o.cos() + way.x * o.sin(), y: up.y * o.cos() + way.y * o.sin(), z: up.z * o.cos() + way.z * o.sin() };
            at = self.on_ground(body, (dir.z / dir.len()).clamp(-1.0, 1.0).asin(), dir.y.atan2(dir.x), None);
            r = at.len();
        }
        debug_assert!(sphere_m(at, q).is_finite());
        Ok(at)
    }
}

/// A distance in the player's words, in metres: "12.4", "twelve point four kilometres", "800 m", "1,250 km".
/// Without a unit it is kilometres.
pub fn distance_in(text: &str) -> Option<f64> {
    let low = text.to_lowercase().replace('-', " ");
    let mut words: Vec<String> = Vec::new();
    for w in low.split_whitespace() {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        // "12km" and "12.4k": the number and its unit.
        let cut = w.find(|c: char| c.is_alphabetic()).filter(|i| *i > 0 && w.starts_with(|c: char| c.is_ascii_digit()));
        match cut {
            Some(i) => words.extend([w[..i].to_owned(), w[i..].to_owned()]),
            None if !w.is_empty() => words.push(w.to_owned()),
            None => {}
        }
    }
    let small = |w: &str| ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"].iter().position(|x| *x == w).or((w == "oh").then_some(0)).map(|n| n as f64);
    let tens = |w: &str| ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"].iter().position(|x| *x == w).map(|n| (n as f64 + 2.0) * 10.0);
    let (mut all, mut part, mut point, mut seen, mut unit) = (0.0, 0.0, None::<f64>, false, None);
    for (i, w) in words.iter().enumerate() {
        if let Some(n) = digits(w) {
            if let Some(k) = point { part += n * k / 10f64.powi(w.len() as i32 - 1); point = Some(k / 10f64.powi(w.len() as i32)); } else if seen { return None } else { part = n; }
            seen = true;
        } else if let Some(n) = small(w) {
            if let Some(k) = point { part += n * k; point = Some(k / 10.0); } else { part += n; }
            seen = true;
        } else if let Some(n) = tens(w) {
            part += n * point.unwrap_or(1.0);
            seen = true;
        } else {
            match w.as_str() {
                "point" | "comma" | "dot" if seen || i + 1 < words.len() => point = Some(0.1),
                "hundred" => part = part.max(1.0) * 100.0,
                "thousand" => { all += part.max(1.0) * 1e3; part = 0.0; seen = true; }
                "million" => { all = (all + part).max(1.0) * 1e6; part = 0.0; seen = true; }
                "a" | "and" | "about" | "around" | "it" | "is" | "its" | "it's" | "away" | "roughly" | "the" | "marker" | "distance" | "still" | "now" | "to" | "go" => {}
                "km" | "k" | "kilometer" | "kilometers" | "kilometre" | "kilometres" | "kilo" | "kilos" | "klicks" | "clicks" => unit = Some(1e3),
                "m" | "meter" | "meters" | "metre" | "metres" => unit = Some(1.0),
                "mm" | "megameter" | "megameters" | "megametres" => unit = Some(1e6),
                "gm" | "gigameter" | "gigameters" | "gigametres" => unit = Some(1e9),
                _ => return None,
            }
        }
    }
    let n = (all + part) * unit.unwrap_or(1e3);
    (seen && n > 0.0).then_some(n)
}

/// "12.4", "12,4" and "1,250.5": a comma before exactly three digits only groups them.
fn digits(w: &str) -> Option<f64> {
    if !w.starts_with(|c: char| c.is_ascii_digit()) || !w.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let groups = w.split(',').skip(1).all(|g| g.split('.').next().is_some_and(|d| d.len() == 3));
    if groups { w.replace(',', "") } else { w.replace(',', ".") }.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_798_000_000_000;
    const SPIN: Spin = Spin { cx: 1e10, cy: 0.0, omega: 1e-4, t_ref_ms: T, at_ms: T, r_m: 295e3, span_s: 0.0 };

    fn fly(n: &mut Nav, p: Pos, body: &str, t: i64) -> Option<String> {
        n.fix(p, "", body, body == "Daymar", t);
        n.set_fix_heading(Some(0.0));
        n.after_fix();
        n.finder_fix(t)
    }

    #[test]
    fn a_marker_in_space_lies_on_the_line() {
        let mut n = Nav::load(None);
        let p = |k: f64| Pos { x: 2e10 + 0.6 * k, y: 3e9, z: 0.8 * k };
        n.finder_start(T);
        assert!(n.finder_far(5e3, T).is_err());
        assert!(fly(&mut n, p(0.0), "Space (Stanton)", T + 1_000).unwrap().starts_with("Got it"));
        assert!(fly(&mut n, p(50.0), "Space (Stanton)", T + 3_000).unwrap().contains("only 50 metres"));
        assert!(fly(&mut n, p(2_000.0), "Space (Stanton)", T + 20_000).unwrap().contains("How many"));
        let (id, said) = n.finder_far(63_500.0, T + 30_000).unwrap();
        let b = n.saved.bookmarks[0].clone();
        assert!(b.pos.sub(p(65_500.0)).len() < 1.0 && b.name == "Marker 1" && b.near && n.saved.target == Some(id) && said.contains("63.5 kilometres"), "{said}");
        assert!(n.aim_view().is_some_and(|a| a["step"] != 1), "the compass knows the nose");
        // The number was wrong: the same one moves, and undo puts it back.
        n.finder_far(43_500.0, T + 40_000).unwrap();
        assert!(n.saved.bookmarks.len() == 1 && n.saved.bookmarks[0].pos.sub(p(45_500.0)).len() < 1.0);
        n.undo_mark().unwrap();
        assert!(n.saved.bookmarks[0].pos.sub(p(65_500.0)).len() < 1.0);
        // Closer by, for the same marker.
        n.finder_start(T + 300_000);
        fly(&mut n, p(40_000.0), "Space (Stanton)", T + 301_000);
        fly(&mut n, p(50_000.0), "Space (Stanton)", T + 320_000);
        n.finder_far(15_000.0, T + 330_000).unwrap();
        assert!(n.saved.bookmarks.len() == 1 && n.saved.bookmarks[0].pos.sub(p(65_000.0)).len() < 1.0);
        assert!(!n.finding(T + 330_000 + AGAIN_MS));
        // A jump on the way starts over.
        n.finder_start(T + 600_000);
        fly(&mut n, p(0.0), "Space (Stanton)", T + 601_000);
        assert!(fly(&mut n, p(5e8), "Space (Stanton)", T + 611_000).unwrap().starts_with("You jumped"));
    }

    #[test]
    fn a_marker_on_a_planet_lies_on_its_ground() {
        let mut n = Nav::load(None);
        n.saved.spins.insert("Daymar".into(), SPIN);
        // 3 km up, level flight to the east over a planet that turns below.
        let at = |east: f64, r: f64, t: i64| { let o = east / 295e3; SPIN.to_system(Pos { x: r * o.cos(), y: r * o.sin(), z: 0.0 }, t) };
        n.finder_start(T);
        fly(&mut n, at(0.0, 298e3, T + 1_000), "Daymar", T + 1_000);
        fly(&mut n, at(4_000.0, 298e3, T + 31_000), "Daymar", T + 31_000);
        // The straight line from there to a place 80 km farther on.
        let goal = at(84_000.0, 295e3, T + 31_000);
        let far = goal.sub(at(4_000.0, 298e3, T + 31_000)).len();
        n.finder_far(far, T + 40_000).unwrap();
        let b = n.saved.bookmarks[0].clone();
        let l = n.local(b.pos, b.saved_ms, "Daymar").unwrap();
        // Nobody measured the ground, so it is taken to be as far out as the ship: still within a few hundred metres.
        assert!((l.y.atan2(l.x) * 295e3 - 84_000.0).abs() < 1_500.0 && l.z.abs() < 1.0 && b.body == "Daymar" && b.surface, "{l:?}");
        assert!(n.finder_far(9e6, T + 41_000).is_err());
        // Straight up.
        n.finder_start(T + 100_000);
        fly(&mut n, at(0.0, 298e3, T + 101_000), "Daymar", T + 101_000);
        fly(&mut n, at(10.0, 300e3, T + 131_000), "Daymar", T + 131_000);
        assert!(n.finder_far(4e5, T + 132_000).unwrap_err().contains("in space"));
        // From space, a line that ends at the moon: it turns along with it.
        let p = |k: f64| Pos { x: SPIN.cx + 295e3 + k, y: 0.0, z: 0.0 };
        n.set_target(None).unwrap();
        n.finder_start(T + 200_000);
        fly(&mut n, p(900e3), "Space (Stanton)", T + 201_000);
        fly(&mut n, p(880e3), "Space (Stanton)", T + 231_000);
        n.finder_far(880e3, T + 232_000).unwrap();
        let b = n.saved.bookmarks.last().unwrap();
        assert!(b.body == "Daymar" && b.surface && n.local(b.pos, b.saved_ms, "Daymar").unwrap().sub(SPIN.to_body(p(0.0), T + 231_000)).len() < 50.0);
    }

    #[test]
    fn distances_in_words() {
        for (t, km) in [("12.4", 12.4), ("12,4 km", 12.4), ("1,250 km", 1250.0), ("twelve point four kilometres", 12.4), ("It's about 800 metres away", 0.8), ("one hundred and twenty three", 123.0), ("two thousand five hundred", 2500.0), ("63km", 63.0), ("twenty one point oh five", 21.05), ("Three.", 3.0), ("45 thousand kilometers", 45_000.0), ("1.2 Gm", 1.2e6), ("12 point 45", 12.45), ("half", 0.0), ("save base", 0.0), ("", 0.0), ("point", 0.0), ("seventy five", 75.0), ("point five", 0.5)] {
            let got = distance_in(t).unwrap_or(0.0) / 1000.0;
            assert!((got - km).abs() < 1e-6, "{t}: {got}");
        }
    }
}
