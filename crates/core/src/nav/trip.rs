//! Multi-stop trips: saved spots in a short order, the waypoint moving on when you arrive.
//! Guidance only: the app sets its own waypoint and presses nothing in the game. Arriving is seen
//! at a `/showlocation` fix, since the game gives no position by itself.
use super::*;

/// Stops in one trip.
pub const MAX_STOPS: usize = 30;
/// Never closer than this to count as arrived.
const MIN_ARRIVE_M: f64 = 30.0;
/// Two places the app can't compare (other planet, not calibrated) count as this far apart, so the
/// order keeps each planet's stops together.
const FAR_M: f64 = 1e12;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Trip {
    /// Bookmark ids, in the order to visit.
    pub stops: Vec<u64>,
    /// The stop you're heading for.
    pub at: usize,
    pub started: bool,
    /// After the last stop, go round again.
    pub looping: bool,
    /// Rounds finished.
    pub laps: u32,
    /// How close counts as arrived.
    pub radius_m: f64,
    /// The app keeps the order short (until the player moves a stop by hand).
    pub auto: bool,
}

impl Default for Trip {
    fn default() -> Self {
        Self { stops: Vec::new(), at: 0, started: false, looping: false, laps: 0, radius_m: 500.0, auto: true }
    }
}

impl Trip {
    fn current(&self) -> Option<u64> {
        self.started.then(|| self.stops.get(self.at).copied()).flatten()
    }
    fn end(&mut self) {
        self.started = false;
        self.at = 0;
        self.laps = 0;
    }
}

/// A short order to visit points with distances `d`, starting near `from` (distance to each point)
/// and ending near `to`; `closed` also counts the way back from the last to the first.
/// Nearest-neighbour from every start, improved by reversing and moving stretches until nothing
/// gets shorter: not proven the shortest, but close to it for this few stops.
pub fn short_order(d: &[Vec<f64>], from: Option<&[f64]>, to: Option<&[f64]>, closed: bool) -> Vec<usize> {
    let n = d.len();
    let cost = |p: &[usize]| -> f64 {
        let Some((&a, &z)) = p.first().zip(p.last()) else { return 0.0 };
        p.windows(2).map(|w| d[w[0]][w[1]]).sum::<f64>() + from.map_or(0.0, |f| f[a]) + to.map_or(0.0, |t| t[z]) + if closed { d[z][a] } else { 0.0 }
    };
    let mut best: Vec<usize> = (0..n).collect();
    let mut best_c = cost(&best);
    for start in 0..n {
        let mut p = vec![start];
        while p.len() < n {
            let last = p[p.len() - 1];
            let next = (0..n).filter(|i| !p.contains(i)).min_by(|a, b| d[last][*a].total_cmp(&d[last][*b])).unwrap();
            p.push(next);
        }
        let mut c = cost(&p);
        loop {
            let before = c;
            for i in 0..n {
                for j in i + 1..n {
                    // The stretch turned round.
                    p[i..=j].reverse();
                    let r = cost(&p);
                    if r < c - 1e-6 { c = r } else { p[i..=j].reverse() }
                    // One stop moved to the other end of the stretch, both ways.
                    p[i..=j].rotate_left(1);
                    let r = cost(&p);
                    if r < c - 1e-6 { c = r } else { p[i..=j].rotate_right(1) }
                    p[i..=j].rotate_right(1);
                    let r = cost(&p);
                    if r < c - 1e-6 { c = r } else { p[i..=j].rotate_left(1) }
                }
            }
            if c >= before - 1e-6 {
                break;
            }
        }
        if c < best_c - 1e-6 {
            best_c = c;
            best = p;
        }
    }
    best
}

/// Along the ground between two places fixed on the same body, plus the difference in height.
pub(super) fn ground_m(a: Pos, b: Pos) -> f64 {
    let (ra, rb) = (a.len(), b.len());
    if ra < 1.0 || rb < 1.0 {
        return b.sub(a).len();
    }
    // From the chord between the unit vectors: exact for metres as well as for half a planet.
    let u = Pos { x: a.x / ra - b.x / rb, y: a.y / ra - b.y / rb, z: a.z / ra - b.z / rb }.len();
    (2.0 * (u / 2.0).min(1.0).asin() * (ra + rb) / 2.0).hypot(rb - ra)
}

impl Nav {
    /// How far apart two positions are, or None when the app can't compare them.
    pub(super) fn apart(&self, a: At, b: At) -> Option<f64> {
        if other_system(a, b) {
            return None;
        }
        let (fa, fb) = (self.frame_of(a.pos, a.body), self.frame_of(b.pos, b.body));
        if !fa.is_empty() && fa == fb && !is_space(&fa) {
            return Some(ground_m(self.local(a.pos, a.t, a.body)?, self.local(b.pos, b.t, b.body)?));
        }
        if body_local(a.pos) || body_local(b.pos) {
            return None;
        }
        // Star-system positions: spots on a turning planet are put where they are at one moment.
        let t = a.t.max(b.t);
        let at = |p: At| self.spin_for(p.pos, p.body).map_or(p.pos, |s| s.to_system(s.to_body(p.pos, p.t), t));
        Some(at(b).sub(at(a)).len())
    }

    fn stop(&self, id: u64) -> Option<At<'_>> {
        self.saved.bookmarks.iter().find(|b| b.id == id).map(Bookmark::at)
    }

    fn me(&self) -> Option<At<'_>> {
        self.fixes.last().map(Fix::at)
    }

    fn way(&self, a: Option<At>, b: Option<At>) -> Option<f64> {
        self.apart(a?, b?)
    }

    fn ordered<'a>(&'a self, ids: &[u64], from: Option<At<'a>>, to: Option<At<'a>>, closed: bool) -> Vec<u64> {
        let far = |a, b| self.way(a, b).unwrap_or(FAR_M);
        let at: Vec<_> = ids.iter().map(|i| self.stop(*i)).collect();
        let d: Vec<Vec<f64>> = at.iter().map(|a| at.iter().map(|b| far(*a, *b)).collect()).collect();
        let row = |p: Option<At<'a>>| p.map(|p| at.iter().map(|b| far(Some(p), *b)).collect::<Vec<f64>>());
        short_order(&d, row(from).as_deref(), row(to).as_deref(), closed).into_iter().map(|i| ids[i]).collect()
    }

    /// Puts the stops in a short order: all of them, or on the way only those still to come.
    fn trip_sort(&mut self) {
        let t = &self.saved.trip;
        let sorted = if t.started {
            let (done, rest) = t.stops.split_at((t.at + 1).min(t.stops.len()));
            let back = if t.looping { t.stops.first().and_then(|i| self.stop(*i)) } else { None };
            let rest = self.ordered(rest, done.last().and_then(|i| self.stop(*i)), back, false);
            [done, &rest].concat()
        } else {
            self.ordered(&t.stops, self.me(), None, t.looping)
        };
        self.saved.trip.stops = sorted;
    }

    /// The waypoint is the trip's current stop (false: no trip, or a detour to another spot).
    pub fn on_trip(&self) -> bool {
        self.saved.trip.current().is_some_and(|c| self.saved.target == Some(c))
    }

    pub fn trip_add(&mut self, ids: &[u64]) -> Result<String, String> {
        let mut n = 0;
        for &id in ids {
            if self.stop(id).is_none() || self.saved.trip.stops.contains(&id) {
                continue;
            }
            if self.saved.trip.stops.len() >= MAX_STOPS {
                if n == 0 {
                    return Err(format!("A trip has at most {MAX_STOPS} stops."));
                }
                break;
            }
            self.saved.trip.stops.push(id);
            n += 1;
        }
        if n == 0 {
            return Err("Already in the trip.".into());
        }
        if self.saved.trip.auto {
            self.trip_sort();
        }
        self.store();
        Ok(format!("Added to the trip: {} stop{} now.", self.saved.trip.stops.len(), if self.saved.trip.stops.len() == 1 { "" } else { "s" }))
    }

    pub fn trip_remove(&mut self, id: u64) {
        let was_on = self.on_trip();
        let t = &mut self.saved.trip;
        let Some(i) = t.stops.iter().position(|s| *s == id) else { return };
        t.stops.remove(i);
        if t.started {
            if i < t.at {
                t.at -= 1;
            } else if t.at >= t.stops.len() {
                if t.looping && !t.stops.is_empty() { t.at = 0 } else { t.end() }
            }
            if was_on {
                self.saved.target = self.saved.trip.current();
            }
        }
        self.store();
    }

    /// Moves a stop up (-1) or down (1): from then on the order is the player's.
    pub fn trip_move(&mut self, id: u64, by: i64) -> Result<(), String> {
        let t = &mut self.saved.trip;
        let i = t.stops.iter().position(|s| *s == id).ok_or("Not in the trip.")?;
        let j = i as i64 + by.signum();
        if j >= 0 && (j as usize) < t.stops.len() {
            let cur = t.current();
            t.stops.swap(i, j as usize);
            t.auto = false;
            if let Some(c) = cur {
                t.at = t.stops.iter().position(|s| *s == c).unwrap_or(0);
            }
            self.store();
        }
        Ok(())
    }

    pub fn trip_order(&mut self) {
        self.saved.trip.auto = true;
        self.trip_sort();
        self.store();
    }

    pub fn trip_set(&mut self, looping: Option<bool>, radius_m: Option<f64>) {
        if let Some(r) = radius_m.filter(|r| r.is_finite()) {
            self.saved.trip.radius_m = r.clamp(50.0, 10_000.0);
        }
        if let Some(l) = looping {
            self.saved.trip.looping = l;
            if self.saved.trip.auto {
                self.trip_sort();
            }
        }
        self.store();
    }

    pub fn trip_start(&mut self) -> Result<String, String> {
        if self.saved.trip.stops.len() < 2 {
            return Err("Add at least two saved spots to the trip first.".into());
        }
        self.saved.trip.end();
        if self.saved.trip.auto {
            self.trip_sort();
        }
        self.saved.trip.started = true;
        self.saved.target = self.saved.trip.current();
        self.store();
        Ok(format!("Trip started, {} stops. First: {}.", self.saved.trip.stops.len(), self.next_words()))
    }

    /// Back to the trip after a detour to another spot.
    pub fn trip_resume(&mut self) -> Result<String, String> {
        let c = self.saved.trip.current().ok_or("No trip is running.")?;
        self.saved.target = Some(c);
        self.store();
        Ok(format!("Back to the trip: {}.", self.next_words()))
    }

    pub fn trip_end(&mut self) -> Result<String, String> {
        if !self.saved.trip.started {
            return Err("No trip is running.".into());
        }
        if self.on_trip() {
            self.saved.target = None;
        }
        self.saved.trip.end();
        self.store();
        Ok("Trip ended. Its stops are kept.".into())
    }

    pub fn trip_clear(&mut self) {
        let _ = self.trip_end();
        self.saved.trip.stops.clear();
        self.saved.trip.auto = true;
        self.store();
    }

    /// The current stop's name, and how far it is when that is known.
    fn next_words(&self) -> String {
        let name = self.target().map(|b| b.name.clone()).unwrap_or_default();
        match self.way(self.me(), self.saved.target.and_then(|t| self.stop(t))) {
            Some(m) => format!("{name}, {} away", distance_words(m)),
            None => name,
        }
    }

    /// On to the next stop (or back to the one before).
    pub fn trip_step(&mut self, by: i64) -> Result<String, String> {
        let t = &mut self.saved.trip;
        if !t.started || t.stops.is_empty() {
            return Err("No trip is running.".into());
        }
        let n = t.stops.len();
        if by < 0 {
            t.at = if t.at > 0 { t.at - 1 } else if t.looping { n - 1 } else { 0 };
        } else if t.at + 1 < n {
            t.at += 1;
        } else if t.looping {
            t.at = 0;
            t.laps += 1;
        } else {
            t.end();
            self.saved.target = None;
            self.store();
            return Ok("That was the last stop: trip finished.".into());
        }
        self.saved.target = self.saved.trip.current();
        self.store();
        let t = &self.saved.trip;
        Ok(format!("Stop {} of {n}: {}.", t.at + 1, self.next_words()))
    }

    /// How close to the current stop counts as arrived: the player's distance, but less where
    /// another stop is close by, so one fix never skips it.
    fn arrive_m(&self) -> f64 {
        let t = &self.saved.trip;
        let cur = t.current().and_then(|c| self.stop(c));
        let near = t.stops.iter().filter(|s| Some(**s) != t.current()).filter_map(|s| self.way(cur, self.stop(*s))).fold(f64::INFINITY, f64::min);
        t.radius_m.min(near / 2.0).max(MIN_ARRIVE_M)
    }

    /// After a new fix: arrived at the current stop? Then the waypoint moves on. Returns what to say.
    pub(super) fn arrive(&mut self) -> Option<String> {
        if !self.on_trip() {
            return None;
        }
        let d = self.way(self.me(), self.saved.target.and_then(|t| self.stop(t)))?;
        if d > self.arrive_m() {
            return None;
        }
        let here = self.target()?.name.clone();
        let next = self.trip_step(1).ok()?;
        Some(format!("Arrived at {here}. {next}"))
    }

    pub(super) fn trip_view(&self) -> Value {
        let t = &self.saved.trip;
        let at = |i: usize| self.stop(t.stops[i]);
        // The way to each stop from the one before (to the first: back from the last, on a round trip).
        let legs: Vec<Option<f64>> = (0..t.stops.len())
            .map(|i| match i {
                0 if t.looping && t.stops.len() > 1 => self.way(at(t.stops.len() - 1), at(0)),
                0 => None,
                _ => self.way(at(i - 1), at(i)),
            })
            .collect();
        let counted = &legs[usize::from(!t.looping).min(legs.len())..];
        let total = counted.iter().copied().collect::<Option<Vec<f64>>>().map(|l| l.iter().sum::<f64>());
        json!({
            "stops": t.stops, "at": t.at, "started": t.started, "looping": t.looping, "laps": t.laps, "auto": t.auto,
            "radius_m": t.radius_m, "arrive_m": if t.started { self.arrive_m() } else { t.radius_m },
            "legs": legs, "total_m": total, "on": self.on_trip(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: f64 = 295_000.0;

    fn at(lat_m: f64, lon_m: f64) -> Pos {
        let (la, lo) = (lat_m / R, lon_m / R);
        Pos { x: R * la.cos() * lo.cos(), y: R * la.cos() * lo.sin(), z: R * la.sin() }
    }

    fn nav(spots: &[(f64, f64)]) -> (Nav, Vec<u64>) {
        let mut n = Nav::load(None);
        let ids = spots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                n.fix(at(s.0, s.1), "", "Daymar", true, i as i64 * 1000);
                n.save(&format!("S{i}"), "mining", "").unwrap().id
            })
            .collect();
        (n, ids)
    }

    fn go(n: &mut Nav, p: (f64, f64), t: i64) -> Option<String> {
        n.fix(at(p.0, p.1), "", "Daymar", true, t);
        n.after_fix();
        n.trip_msg.clone()
    }

    #[test]
    fn short_order_matches_the_best_one() {
        // Against every order, for a few scattered sets of 7.
        fn all(k: usize, p: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
            if k == p.len() {
                out.push(p.clone());
                return;
            }
            for i in k..p.len() {
                p.swap(k, i);
                all(k + 1, p, out);
                p.swap(k, i);
            }
        }
        let mut perms = vec![];
        all(0, &mut (0..7).collect(), &mut perms);
        let mut seed = 7u64;
        let mut rnd = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 40) as f64 / 1000.0
        };
        for round in 0..12 {
            let pts: Vec<(f64, f64)> = (0..8).map(|_| (rnd(), rnd())).collect();
            let m = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
            let d: Vec<Vec<f64>> = (0..7).map(|i| (0..7).map(|j| m(pts[i], pts[j])).collect()).collect();
            let from: Vec<f64> = (0..7).map(|i| m(pts[7], pts[i])).collect();
            let closed = round % 2 == 0;
            let cost = |p: &[usize]| from[p[0]] + p.windows(2).map(|w| d[w[0]][w[1]]).sum::<f64>() + if closed { d[p[6]][p[0]] } else { 0.0 };
            let best = perms.iter().map(|p| cost(p)).fold(f64::INFINITY, f64::min);
            let got = short_order(&d, Some(&from), None, closed);
            let mut s = got.clone();
            s.sort();
            assert_eq!(s, (0..7).collect::<Vec<_>>());
            assert!(cost(&got) <= best * 1.03 + 1e-6, "{} vs {best}", cost(&got));
        }
        assert!(short_order(&[], None, None, true).is_empty());
    }

    #[test]
    fn trip_moves_on_at_arrival() {
        // Saved in a zigzag; you stand next to S0.
        let (mut n, ids) = nav(&[(0.0, 0.0), (0.0, 30_000.0), (0.0, 10_000.0), (0.0, 20_000.0)]);
        n.fix(at(0.0, -3_000.0), "", "Daymar", true, 50_000);
        assert!(n.trip_start().is_err());
        n.trip_add(&ids).unwrap();
        assert!(n.trip_add(&ids).is_err());
        assert_eq!(n.saved.trip.stops, [ids[0], ids[2], ids[3], ids[1]]);
        assert!(n.trip_start().unwrap().contains("First: S0, 3.0 kilometres away"));
        let v = n.trip_view();
        assert!((v["total_m"].as_f64().unwrap() - 30_000.0).abs() < 1.0, "{v}");
        assert_eq!(go(&mut n, (0.0, -900.0), 60_000), None);
        assert_eq!(go(&mut n, (0.0, -100.0), 70_000).unwrap(), "Arrived at S0. Stop 2 of 4: S2, 10.1 kilometres away.");
        // A detour stops the trip from moving on; resume picks it up.
        n.set_target(Some(ids[1])).unwrap();
        assert_eq!(go(&mut n, (0.0, 10_000.0), 80_000), None);
        n.trip_resume().unwrap();
        assert!(go(&mut n, (0.0, 10_010.0), 90_000).unwrap().starts_with("Arrived at S2"));
        // Deleting the spot you head for goes to the next.
        n.delete(ids[3]);
        assert_eq!(n.saved.target, Some(ids[1]));
        assert!(go(&mut n, (0.0, 30_000.0), 100_000).unwrap().ends_with("trip finished."));
        assert_eq!((n.saved.target, n.saved.trip.started, n.saved.trip.stops.len()), (None, false, 3));
    }

    #[test]
    fn round_trips_and_close_stops() {
        let (mut n, ids) = nav(&[(0.0, 0.0), (0.0, 200.0), (300.0, 100.0)]);
        n.trip_set(Some(true), Some(500.0));
        n.trip_add(&ids).unwrap();
        n.trip_start().unwrap();
        let first = n.saved.target;
        // Stops 200 m apart: 500 m would count for all of them at once.
        assert!((n.arrive_m() - 100.0).abs() < 60.0, "{}", n.arrive_m());
        for _ in 0..3 {
            n.trip_step(1).unwrap();
        }
        assert_eq!((n.saved.target, n.saved.trip.laps), (first, 1));
        n.trip_step(-1).unwrap();
        assert_eq!(n.saved.trip.at, 2);
        // Moving a stop by hand keeps the one you're heading for.
        let cur = n.saved.target.unwrap();
        n.trip_move(cur, -1).unwrap();
        assert_eq!((n.saved.trip.at, n.saved.trip.auto, n.saved.target), (1, false, Some(cur)));
        n.trip_clear();
        assert_eq!((n.saved.target, n.saved.trip.stops.len()), (None, 0));
    }

    #[test]
    fn planets_stay_together() {
        let (mut n, mut ids) = nav(&[(0.0, 0.0), (0.0, 50_000.0)]);
        n.fix(at(0.0, 1_000.0), "", "Yela", true, 9_000);
        ids.insert(1, n.save("Y", "place", "").unwrap().id);
        n.fix(at(0.0, 0.0), "", "Daymar", true, 10_000);
        n.trip_add(&ids).unwrap();
        assert_eq!(n.saved.trip.stops, [ids[0], ids[2], ids[1]]);
        assert!(n.trip_view()["total_m"].is_null());
    }
}
