//! How high the ground is: hills and mountains on a calibrated planet's map, from the player's own
//! `/showlocation` (how far from the planet's centre) and, in a ship or vehicle, the height above sea
//! level and above the ground it reports. Well below the ground around it, a position may be in a cave:
//! the app asks. Kept with the uncovered ground on this PC (explore.rs), and in no list file.
use super::{
    paint::{Point, Spot},
    *,
};

/// Readings kept per planet or moon.
const KEEP: usize = 10_000;
/// When they are full, heights that the ones before and after on the way tell as well go: up to this far apart.
const THIN_M: f64 = 2_500.0;
/// Heights that make sense for ground.
pub(super) const SPAN: std::ops::RangeInclusive<f64> = -6_000.0..=20_000.0;
/// Closer than this a new reading takes the place of the old one.
const SAME_M: f64 = 60.0;
/// The ground around a position, to tell a cave: this far, and at least this much lower and this steep.
const AROUND_M: f64 = 2_500.0;
const CAVE_M: f64 = 25.0;
const STEEP: f64 = 0.2;
/// The same cave goes on this far from the last position in it.
const SAME_CAVE_M: f64 = 800.0;
/// Positions in a cave are joined to one way up to this far and this long apart.
const JOIN_M: f64 = 600.0;
const JOIN_MS: i64 = 3 * 3600 * 1000;
/// Water spreads from a position over ground at most this much higher, no further than this from it and
/// from the nearest place with a known height, in squares of this size.
const SHORE_M: f64 = 6.0;
/// Ground this much lower isn't under the same water.
const DROP_M: f64 = 15.0;
const WATER_M: f64 = 6_000.0;
const KNOWN_M: f64 = 900.0;
const SQUARE_M: f64 = 200.0;
/// "No water" reaches this far.
const LAND_M: f64 = 1_500.0;
/// Without heights around: a pond.
const POND_M: f64 = 400.0;
/// Heights that may be the sea as well as a beach, over sea level.
const LOW_M: std::ops::RangeInclusive<f64> = -5.0..=5.0;
/// The player isn't asked again this near to an answer.
const ASKED_M: f64 = 500.0;
/// How far the ground is land around a ship that stood there, at least.
pub(super) const DRY_M: f64 = 150.0;
/// How far the water's edge counts around a beach, at least and at most.
const BEACH_M: f64 = 1_500.0;
const BEACH_MOST_M: f64 = 6_000.0;
/// "I'm at the sea" is about the position taken just now.
const NOW_MS: i64 = 10 * 60 * 1000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Reading {
    pub(super) pos: Pos,
    pub(super) t: i64,
    /// The ground above sea level, where a ship said so; else worked out from the distance to the centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    h: Option<f64>,
    /// How far sea level is from the centre here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sea: Option<f64>,
    /// "": ground, "land": ground a ship stood on or the player called solid (never water, however low), "mouth": ground at a cave's entrance, "cave", or "ask": the player hasn't said yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    kind: String,
}

impl Reading {
    /// Measured in flight, where the app had moved the player on to.
    pub(super) fn on_the_way(&self) -> bool {
        self.h.is_some() && self.sea.is_none()
    }
    fn is_ground(&self) -> bool {
        matches!(self.kind.as_str(), "" | "land" | "mouth")
    }
}

/// The player's sea level, in metres on the game's scale.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Zero {
    h: f64,
    /// The position it is from.
    t: i64,
    /// The player said it's the sea; else some water, which may be a lake in the hills.
    sea: bool,
}
/// Water with ground this much lower somewhere on the planet isn't the sea.
const LAKE_M: f64 = 30.0;

/// A place whose distance from the centre is known, as it lies on the planet now.
struct Mark {
    at: Pos,
    t: i64,
    h: Option<f64>,
    sea: Option<f64>,
    ground: bool,
}

/// The same with its height.
pub(super) struct Placed {
    pub(super) at: Pos,
    pub(super) t: i64,
    pub(super) h: f64,
    pub(super) ground: bool,
}

/// Where the player is: at a position they typed (its time), or on their way since then.
struct Here {
    body: String,
    at: Pos,
    fix: Option<i64>,
}

/// Water that spreads with the ship: how high it stands, the paint under it and the places it runs from.
#[derive(Debug)]
pub(super) struct Filling {
    body: String,
    level: f64,
    base: Vec<paint::Dab>,
    seeds: Vec<Pos>,
}

/// Whether ground at `h` lies under water that stands at `level`.
fn level_with(level: f64, h: f64) -> bool {
    (level - DROP_M..=level + SHORE_M).contains(&h)
}

pub(super) fn on_ball(a: f64, o: f64, r: f64) -> Pos {
    Pos { x: r * a.cos() * o.cos(), y: r * a.cos() * o.sin(), z: r * a.sin() }
}

pub(super) fn ll(p: Pos) -> (f64, f64) {
    ((p.z / p.len()).asin(), p.y.atan2(p.x))
}

/// One way through a cave, in the order it was walked; the first place may be the entrance.
struct Way {
    mouth: bool,
    at: Vec<(Pos, i64)>,
}

/// The mean of `list` (distance, value), nearer ones counting more.
pub(super) fn weighed(list: impl Iterator<Item = (f64, f64)>) -> Option<f64> {
    let (sum, all) = list.fold((0.0, 0.0), |(s, a), (d, v)| { let w = 1.0 / (d * d + 100.0); (s + w * v, a + w) });
    (all > 0.0).then(|| sum / all)
}

/// Along the ground, whatever the heights.
pub(super) fn flat(a: Pos, b: Pos) -> f64 {
    let (la, lb) = (a.len().max(1.0), b.len().max(1.0));
    let k = la / lb;
    a.sub(Pos { x: b.x * k, y: b.y * k, z: b.z * k }).len()
}

impl Nav {
    fn readings(&self, body: &str) -> &[Reading] {
        self.explore.heights(body)
    }

    /// Every height known: the player's own, and what friends took on foot (paint.rs).
    fn marks(&self, body: &str) -> Vec<Mark> {
        let own = self.readings(body).iter().filter_map(|r| Some(Mark { at: self.local(r.pos, r.t, body)?, t: r.t, h: r.h, sea: r.sea, ground: r.is_ground() }));
        let theirs = self.friend_points(body).into_iter().flatten().filter(|p| p.kind != Spot::Seen).map(|p| Mark { at: p.pos(), t: 0, h: (p.kind == Spot::Sea).then_some(0.0), sea: (p.kind == Spot::Sea).then_some(p.r), ground: p.kind.is_ground() });
        own.chain(theirs).collect()
    }

    /// Sea level's distance from the centre near `p`, from the readings that know it.
    fn sea_at(marks: &[Mark], p: Pos) -> Option<f64> {
        weighed(marks.iter().filter_map(|m| Some((flat(p, m.at), m.sea?))))
    }

    /// Everything with its height. Without any sea level: above the lowest one on foot.
    pub(super) fn placed(&self, body: &str) -> (Vec<Placed>, bool) {
        let all = self.marks(body);
        let sea = all.iter().any(|m| m.sea.is_some());
        let ship = all.iter().any(|m| m.h.is_some());
        let low = all.iter().filter(|m| m.ground).map(|m| m.at.len()).fold(f64::INFINITY, f64::min);
        let h = |m: &Mark| m.h.or_else(|| if sea { Some(m.at.len() - Self::sea_at(&all, m.at)?) } else { (!ship && low.is_finite()).then(|| m.at.len() - low) });
        (all.iter().filter_map(|m| Some(Placed { at: m.at, t: m.t, h: h(m)?, ground: m.ground })).filter(|p| SPAN.contains(&p.h)).collect(), sea || ship)
    }

    /// What to take off the game's heights so that they count from the player's sea level. Without
    /// one the game's own 0 stays, which is its sea level.
    pub(super) fn zero(&self, body: &str) -> f64 {
        let Some(z) = self.explore.zero(body) else { return 0.0 };
        let lake = !z.sea && self.placed(body).0.iter().any(|p| p.ground && p.h < z.h - LAKE_M);
        if lake { 0.0 } else { z.h }
    }

    /// The height at a position on the game's scale, if something on the planet tells it.
    fn height_at(&self, body: &str, at: Pos, t: i64) -> Option<f64> {
        let own = self.readings(body).iter().find(|r| r.t == t && r.sea.is_some()).and_then(|r| r.h);
        own.or_else(|| Some(at.len() - Self::sea_at(&self.marks(body), at)?))
    }

    /// How high a place on the ground is over sea level, if anything says where that is.
    pub(super) fn above_sea(&self, body: &str, at: Pos) -> Option<f64> {
        Some(at.len() - Self::sea_at(&self.marks(body), at)?)
    }

    fn add_reading(&mut self, body: &str, mut r: Reading) {
        let at = self.local(r.pos, r.t, body);
        let near: Vec<bool> = self.readings(body).iter().map(|o| o.is_ground() && r.is_ground() && o.kind != "mouth" && at.zip(self.local(o.pos, o.t, body)).is_some_and(|(a, b)| flat(a, b) < SAME_M)).collect();
        // Flying over it again doesn't make it water.
        if r.kind.is_empty() && self.readings(body).iter().zip(&near).any(|(o, n)| *n && o.kind == "land") {
            r.kind = "land".into();
        }
        let list = self.explore.heights_mut(body);
        let mut i = 0;
        list.retain(|_| { i += 1; !near[i - 1] });
        if list.len() >= KEEP {
            self.thin_heights(body);
        }
        let list = self.explore.heights_mut(body);
        if list.len() >= KEEP {
            // Nothing to spare: heights measured from the air first, then the oldest.
            let i = list.iter().position(|r| r.h.is_some() && r.sea.is_none()).unwrap_or(0);
            list.remove(i);
        }
        list.push(r);
    }

    /// Makes room without losing any ground: takes out heights from the air on even ground, where the line between
    /// the ones before and after is as good. Every second one at most, so gaps don't grow fast.
    fn thin_heights(&mut self, body: &str) {
        let mut own: Vec<(i64, Pos, f64)> = self.readings(body).iter().filter(|r| r.on_the_way() && r.kind.is_empty()).filter_map(|r| Some((r.t, self.local(r.pos, r.t, body)?, r.h?))).collect();
        own.sort_by_key(|r| r.0);
        for off in [2.0, 5.0, 10.0, 20.0, 40.0, 80.0] {
            let mut out = std::collections::BTreeSet::new();
            let mut i = 1;
            while i + 1 < own.len() {
                let (a, m, b) = (&own[i - 1], &own[i], &own[i + 1]);
                let (x, y) = (flat(a.1, m.1), flat(m.1, b.1));
                if x + y < THIN_M && flat(a.1, b.1) > (x + y) * 0.9 && (a.2 + (b.2 - a.2) * x / (x + y).max(1.0) - m.2).abs() <= off {
                    out.insert(m.0);
                    i += 1;
                }
                i += 1;
            }
            if out.len() * 20 >= KEEP {
                self.explore.heights_mut(body).retain(|r| !(r.on_the_way() && out.contains(&r.t)));
                return;
            }
        }
    }

    /// Once: takes out heights that versions up to 0.4.126 measured from too high. They read about 0
    /// on a planet whose ground lies high, and lie far apart (the higher, the rarer) or end in a wall.
    /// Every other height stays, also far apart: a flight back over known ground leaves such gaps.
    pub(super) fn clean_heights(&mut self) {
        for body in self.explore.all_heights().map(|(b, _)| b.clone()).collect::<Vec<_>>() {
            let mut own: Vec<Reading> = self.readings(&body).to_vec();
            own.sort_by_key(|r| r.t);
            let ship: Vec<(i64, Pos, f64, Option<f64>)> = own.iter().filter(|r| r.kind.is_empty()).filter_map(|r| Some((r.t, self.local(r.pos, r.t, &body)?, r.h?, r.sea))).collect();
            let zero = |h: f64| h.abs() < 60.0;
            let mut real: Vec<f64> = ship.iter().map(|r| r.2).filter(|h| !zero(*h)).collect();
            real.sort_by(f64::total_cmp);
            if real.get(real.len() / 2).is_none_or(|h| *h < 800.0) {
                continue;
            }
            let mut bad = std::collections::BTreeSet::new();
            let near = |a: &(i64, Pos, f64, Option<f64>), b: &(i64, Pos, f64, Option<f64>)| b.0 - a.0 < 10 * 60 * 1000;
            let wall = |a: &(i64, Pos, f64, Option<f64>), b: &(i64, Pos, f64, Option<f64>)| near(a, b) && (a.2 - b.2).abs() > 800.0 && (a.2 - b.2).abs() > flat(a.1, b.1) * 0.5;
            for (i, r) in ship.iter().enumerate() {
                let height = r.3.map(|sea| r.1.len() - sea - r.2);
                if height.is_some_and(|up| up > MEASURE_M) || r.3.is_none() && zero(r.2) && i > 0 && near(&ship[i - 1], r) && flat(ship[i - 1].1, r.1) > MEASURE_M * 0.55 {
                    bad.insert(r.0);
                }
            }
            let mut from = 0;
            for i in 1..=ship.len() {
                if i < ship.len() && near(&ship[i - 1], &ship[i]) && !wall(&ship[i - 1], &ship[i]) {
                    continue;
                }
                let walls = from > 0 && wall(&ship[from - 1], &ship[from]) || i < ship.len() && wall(&ship[i - 1], &ship[i]);
                if walls && ship[from..i].iter().all(|r| zero(r.2)) {
                    bad.extend(ship[from..i].iter().map(|r| r.0));
                }
                from = i;
            }
            // At sea on purpose ("I'm at the sea") stays.
            self.explore.heights_mut(&body).retain(|r| !(r.kind.is_empty() && bad.contains(&r.t) && !(r.h == Some(0.0) && r.sea.is_some())));
        }
    }

    /// The ground under a ship on its way, by the place the app has moved it on to.
    pub(super) fn height_below(&mut self, body: &str, frame: &Value, pos: Pos, t: i64) {
        // Between 1 and 1.5 km up, 0 may mean no echo; where the sea was just before, it is the sea.
        let sea = || {
            let (up, h) = low_sea(frame)?;
            let (last, here) = (self.readings(body).last()?, self.local(pos, t, body)?);
            (last.on_the_way() && last.h.is_some_and(|l| l.abs() < 60.0) && flat(self.local(last.pos, last.t, body)?, here) < MEASURE_M).then_some((up, h))
        };
        if let Some((_, h)) = ship_heights(frame).or_else(sea).filter(|(_, h)| SPAN.contains(h)) {
            self.add_reading(body, Reading { pos, t, h: Some(h.round()), sea: None, kind: String::new() });
        }
    }

    /// A position just taken: how high it is, and whether it may be in a cave.
    pub(super) fn height_fix(&mut self, f: &Fix, frame: Option<&Value>, flying: bool) -> Option<String> {
        let body = f.body_key().to_owned();
        let at = self.local(f.pos, f.at_ms, &body)?;
        let foot = frame.is_some_and(|f| f.pointer("/vehicle/state").is_none_or(Value::is_null) && f.pointer("/actor/state/locomotion").and_then(Value::as_str) == Some("ACTOR_LOCOMOTION_STATE_ON_FOOT"));
        let inside = self.explore.inside.as_deref() == Some(body.as_str());
        let mut r = Reading { pos: f.pos, t: f.at_ms, h: None, sea: None, kind: String::new() };
        if let Some((alt, h)) = frame.and_then(ship_heights) {
            (r.h, r.sea) = (Some(h.round()), Some(at.len() - alt));
        } else if flying || !(foot || inside && frame.is_none_or(|f| f.pointer("/vehicle/state").is_none_or(Value::is_null))) {
            return None;
        }
        if flying || r.h.is_some() {
            self.explore.inside = None;
        }
        let marks = self.marks(&body);
        let h = r.h.or_else(|| Some(at.len() - Self::sea_at(&marks, at)?));
        // On a station over the planet, or a wrong planet.
        if h.map_or_else(|| self.saved.spins.get(&body).is_some_and(|s| s.r_m > 0.0 && (at.len() - s.r_m).abs() > 20_000.0), |h| !SPAN.contains(&h)) {
            return None;
        }
        let (all, known) = self.placed(&body);
        let around: Vec<(f64, f64)> = all.iter().filter(|p| p.ground).map(|p| (flat(at, p.at), if h.is_some() { p.h } else { p.at.len() })).filter(|(d, _)| known == h.is_some() && *d <= AROUND_M && *d >= 1.0).collect();
        let nearest = around.iter().map(|(d, _)| *d).fold(f64::INFINITY, f64::min);
        let below = weighed(around.into_iter()).map_or(0.0, |g| g - h.unwrap_or(at.len()));
        let in_cave = inside || self.cave_ways(&body).iter().flat_map(|w| &w.at).any(|(p, _)| flat(at, *p) < SAME_CAVE_M);
        let mut say = None;
        if inside || in_cave && below >= CAVE_M * 0.4 {
            r.kind = "cave".into();
        } else if below >= CAVE_M && below >= nearest * STEEP {
            r.kind = "ask".into();
            say = Some(format!("You're about {} metres below the ground around you. Is this a cave? Answer on the Exploration page.", below.round()));
        }
        let cave = r.kind == "cave";
        if r.kind.is_empty() && frame.and_then(|f| f.pointer("/vehicle/state/flight/state/is_landed")).and_then(Value::as_bool) == Some(true) {
            r.kind = "land".into();
        }
        self.add_reading(&body, r);
        if cave { self.how_deep(&body, f.at_ms) } else { say }
    }

    /// The ways walked through caves: the player's own, then friends'.
    fn cave_ways(&self, body: &str) -> Vec<Way> {
        let mut own: Vec<&Reading> = self.readings(body).iter().filter(|r| r.kind != "ask").collect();
        own.sort_by_key(|r| r.t);
        let mut ways: Vec<Way> = Vec::new();
        let (mut open, mut last): (bool, Option<(Pos, i64, bool)>) = (false, None);
        for r in own {
            let Some(p) = self.local(r.pos, r.t, body) else { continue };
            let near = last.filter(|(q, t, _)| flat(p, *q) <= JOIN_M && r.t - t <= JOIN_MS);
            match r.kind.as_str() {
                "mouth" => ways.push(Way { mouth: true, at: vec![(p, r.t)] }),
                "cave" if open && near.is_some() => ways.last_mut().unwrap().at.push((p, r.t)),
                // Into a cave from the ground just before it: that is the entrance.
                "cave" => ways.push(Way { mouth: near.is_some(), at: near.map(|(q, t, _)| (q, t)).into_iter().chain([(p, r.t)]).collect() }),
                _ => {}
            }
            open = r.kind == "cave" || r.kind == "mouth";
            last = Some((p, r.t, open));
        }
        for points in self.friend_points(body) {
            let mut walking = false;
            for p in points {
                match p.kind {
                    Spot::Mouth | Spot::In => ways.push(Way { mouth: p.kind == Spot::Mouth, at: vec![(p.pos(), 0)] }),
                    Spot::Cave if walking => ways.last_mut().unwrap().at.push((p.pos(), 0)),
                    Spot::Cave => ways.push(Way { mouth: false, at: vec![(p.pos(), 0)] }),
                    _ => {}
                }
                walking = matches!(p.kind, Spot::Mouth | Spot::In | Spot::Cave);
            }
        }
        // An entrance alone is no cave yet, but shows that there is one.
        ways
    }

    /// The ways that belong to one cave, with the distance from the centre its depth counts from.
    fn caves(&self, body: &str) -> Vec<(f64, bool, Vec<Way>)> {
        let mut caves: Vec<Vec<Way>> = Vec::new();
        for w in self.cave_ways(body) {
            let (mut same, other): (Vec<_>, Vec<_>) = caves.into_iter().partition(|c| c.iter().flat_map(|o| &o.at).any(|(p, _)| w.at.iter().any(|(q, _)| flat(*p, *q) < SAME_CAVE_M)));
            caves = other;
            let mut one: Vec<Way> = same.drain(..).flatten().collect();
            one.push(w);
            caves.push(one);
        }
        let marks = self.marks(body);
        caves
            .into_iter()
            .map(|c| {
                let mouth = c.iter().filter(|w| w.mouth).map(|w| w.at[0].0.len()).reduce(f64::max);
                let around = || weighed(marks.iter().filter(|m| m.ground).map(|m| (flat(c[0].at[0].0, m.at), m.at.len())).filter(|(d, _)| *d <= AROUND_M));
                let high = c.iter().flat_map(|w| &w.at).map(|(p, _)| p.len()).fold(0.0, f64::max);
                (mouth.or_else(around).unwrap_or(high), mouth.is_some(), c)
            })
            .collect()
    }

    /// What to say at a position in a cave.
    fn how_deep(&self, body: &str, t: i64) -> Option<String> {
        let (top, mouth, ways) = self.caves(body).into_iter().find(|(.., w)| w.iter().any(|w| w.at.iter().any(|p| p.1 == t)))?;
        let way = ways.iter().find(|w| w.at.iter().any(|p| p.1 == t))?;
        let i = way.at.iter().position(|p| p.1 == t)?;
        let deep = |p: Pos| (top - p.len()).round();
        let d = deep(way.at[i].0);
        let said = format!("{} metres {} {}", d.abs(), if d < 0.0 { "above" } else { "below" }, if mouth { "the entrance" } else { "the ground outside" });
        let more = i.checked_sub(1).filter(|j| *j > 0 || !way.mouth).map(|j| d - deep(way.at[j].0)).filter(|m| m.abs() >= 1.0);
        Some(more.map_or(format!("{said}."), |m| format!("{said}, {} {} than at your last position.", m.abs(), if m > 0.0 { "deeper" } else { "higher" })))
    }

    /// "I'm at a cave entrance": positions on foot count as in this cave from now on, until "I'm out".
    pub fn cave_walk(&mut self, on: bool, now_ms: i64) -> Result<String, String> {
        if !on {
            self.explore.inside = None;
            return Ok("Out of the cave.".into());
        }
        let f = self.fixes.last().cloned().filter(|f| now_ms - f.at_ms <= NOW_MS).ok_or("Type /showlocation at the entrance first, then press this.")?;
        let body = f.body_key().to_owned();
        self.local(f.pos, f.at_ms, &body).filter(|_| !is_space(&body)).ok_or("Calibrate this planet first: only then the app knows how deep you are.")?;
        let list = self.explore.heights_mut(&body);
        let was = list.iter().position(|r| r.t == f.at_ms).map(|i| list.remove(i));
        list.push(Reading { kind: "mouth".into(), ..was.unwrap_or(Reading { pos: f.pos, t: f.at_ms, h: None, sea: None, kind: String::new() }) });
        self.explore.inside = Some(body.clone());
        self.explore_changed();
        let said = self.cave_spot(&body, f.pos, f.at_ms);
        Ok(format!("{said} Type /showlocation every few steps and at every bend: the cave is drawn along your way."))
    }

    /// Whether the player is in a cave now (the button).
    pub(super) fn in_cave(&self) -> bool {
        self.explore.inside.is_some()
    }

    /// The player's points of a planet for a friend's map, only what `/showlocation` gave on foot and what
    /// the player said themselves: distances from the centre, never a ship's height above the sea.
    pub(super) fn points_to_share(&self, body: &str) -> Vec<Point> {
        let at = |p: Pos, kind| Point { lat: (p.z / p.len()).asin(), lon: p.y.atan2(p.x), r: p.len(), kind };
        let mut out: Vec<Point> = Vec::new();
        for w in self.cave_ways(body).iter().filter(|w| w.at[0].1 > 0) {
            out.extend(w.at.iter().enumerate().map(|(i, (p, _))| at(*p, if i > 0 { Spot::Cave } else if w.mouth { Spot::Mouth } else { Spot::In })));
        }
        for r in self.readings(body).iter().filter(|r| matches!(r.kind.as_str(), "" | "land")) {
            let kind = if r.h == Some(0.0) && r.sea.is_some() { Spot::Sea } else if r.h.is_none() { Spot::Ground } else { continue };
            out.extend(self.local(r.pos, r.t, body).map(|p| at(p, kind)));
        }
        let mut seen: Vec<Pos> = Vec::new();
        for p in self.track.iter().rev().filter(|f| f.body_key() == body).filter_map(|f| self.local(f.pos, f.at_ms, body)) {
            if !seen.iter().any(|q| flat(p, *q) < 500.0) {
                seen.push(p);
            }
        }
        out.extend(seen.into_iter().map(|p| at(p, Spot::Seen)));
        out.truncate(paint::POINTS);
        out
    }

    /// The player's answer: a cave goes on the map as a spot, with its area.
    pub fn cave(&mut self, body: &str, t: i64, yes: bool) -> Result<String, String> {
        let r = self.explore.heights_mut(body).iter_mut().find(|r| r.t == t && r.kind == "ask").ok_or("That question is gone.")?;
        r.kind = if yes { "cave".into() } else { String::new() };
        let pos = r.pos;
        if yes && self.fixes.last().is_some_and(|f| f.at_ms == t) {
            self.explore.inside = Some(body.to_owned());
        }
        self.explore_changed();
        Ok(if yes { format!("{} Each /showlocation inside adds to it.", self.cave_spot(body, pos, t)) } else { "Kept as low ground.".into() })
    }

    /// Puts a cave on the map as a spot, unless it is there already.
    fn cave_spot(&mut self, body: &str, pos: Pos, t: i64) -> String {
        let here = self.local(pos, t, body);
        let known = self.saved.bookmarks.iter().any(|b| b.kind == "cave" && b.body_key() == body && here.zip(self.local(b.pos, b.saved_ms, body)).is_some_and(|(a, b)| flat(a, b) < SAME_CAVE_M));
        if known || self.saved.bookmarks.len() >= MAX_BOOKMARKS {
            return "Added to the cave on your map.".into();
        }
        self.saved.next_id += 1;
        let n = self.saved.bookmarks.iter().filter(|b| b.name.starts_with("Cave ")).count() + 1;
        let (path, place) = self.track.iter().rev().find(|f| f.at_ms == t).map(|f| (f.path.clone(), f.place.clone())).unwrap_or_default();
        self.saved.bookmarks.push(Bookmark { id: self.saved.next_id, name: format!("Cave {n}"), pos, place, surface: true, saved_ms: t, kind: "cave".into(), ore: String::new(), body: body.to_owned(), path, qt: None, note: String::new(), shot: String::new(), found: String::new(), near: false, area: 0.0, pin: false, look: Default::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new() });
        self.store();
        format!("Cave {n} is on your map.")
    }

    /// A position just taken about as low as the sea: is it solid ground, a beach or water? By height alone
    /// they are the same. Not where the map knows already.
    pub(super) fn shore_ask(&self, now_ms: i64) -> Value {
        let ask = || {
            let f = self.fixes.last().filter(|f| now_ms - f.at_ms <= NOW_MS)?;
            let body = f.body_key();
            let at = self.local(f.pos, f.at_ms, body).filter(|_| !is_space(body) && self.explore.inside.is_none())?;
            let own = self.readings(body).iter().find(|r| r.t == f.at_ms).filter(|r| r.is_ground())?;
            let h = self.height_at(body, at, f.at_ms)? - self.zero(body);
            let known = !LOW_M.contains(&h)
                || self.readings(body).iter().filter(|r| r.kind == "land" && r.t != f.at_ms).filter_map(|r| self.local(r.pos, r.t, body)).any(|p| flat(at, p) < ASKED_M)
                || self.painted_at(body, (at.z / at.len()).asin(), at.y.atan2(at.x), ASKED_M / at.len(), now_ms);
            (!known).then(|| json!({ "body": body, "t": f.at_ms, "landed": own.kind == "land" }))
        };
        ask().unwrap_or(Value::Null)
    }

    /// The player's answer "solid ground" about a position.
    pub fn solid(&mut self, body: &str, t: i64) -> Result<String, String> {
        let r = self.explore.heights_mut(body).iter_mut().find(|r| r.t == t && r.is_ground()).ok_or("That question is gone.")?;
        if r.kind.is_empty() {
            r.kind = "land".into();
        }
        self.explore_changed();
        Ok("Solid ground here, even at sea level.".into())
    }

    /// "I'm at the sea": the position taken just now is at sea level.
    pub fn at_sea(&mut self, now_ms: i64) -> Result<String, String> {
        let f = self.fixes.last().cloned().filter(|f| now_ms - f.at_ms <= NOW_MS).ok_or("Type /showlocation at the water first, then press this.")?;
        let body = f.body_key().to_owned();
        let at = self.local(f.pos, f.at_ms, &body).ok_or("Calibrate this planet first.")?;
        if let Some(h) = self.height_at(&body, at, f.at_ms) {
            if !self.readings(&body).iter().any(|r| r.t == f.at_ms) {
                self.add_reading(&body, Reading { pos: f.pos, t: f.at_ms, h: None, sea: None, kind: String::new() });
            }
            self.explore.set_zero(&body, Some(Zero { h: h.round(), t: f.at_ms, sea: true }));
            self.explore_changed();
            return Ok(format!("Sea level on {body} is set here: every height there counts from this water."));
        }
        self.explore.heights_mut(&body).retain(|r| r.t != f.at_ms);
        self.add_reading(&body, Reading { pos: f.pos, t: f.at_ms, h: Some(0.0), sea: Some(at.len()), kind: String::new() });
        self.explore_changed();
        Ok(format!("Sea level on {body} is set here."))
    }

    /// A pin put on the map by hand, as the waypoint: on the ground there, as far as its height is known.
    pub fn drop_pin(&mut self, body: &str, lat: f64, lon: f64, now_ms: i64) -> Result<String, String> {
        let id = self.pin_at(body, lat, lon, now_ms)?;
        self.set_target(Some(id))?;
        let name = self.saved.bookmarks.iter().find(|b| b.id == id).map_or("", |b| &b.name);
        Ok(format!("{name} is your waypoint."))
    }

    /// Makes a whole planet or moon the waypoint, to fly to it through space: a spot at its centre.
    pub fn target_body(&mut self, body: &str, space: &str, kind: &str, now_ms: i64) -> Result<String, String> {
        if !is_space(space) || !matches!(kind, "planet" | "moon") {
            return Err("The app doesn't know which star system this is in yet.".into());
        }
        let old = self.saved.bookmarks.iter().find(|b| b.name == body && b.body_key() == space && matches!(b.kind.as_str(), "planet" | "moon")).map(|b| b.id);
        let id = match old {
            Some(id) => id,
            None => {
                let been = self.been_view().into_iter().find(|b| b["name"] == body).and_then(|b| serde_json::from_value(b["pos"].clone()).ok());
                let near = self.saved.bookmarks.iter().find(|b| b.body_key() == body && !body_local(b.pos)).map(|b| b.pos);
                let pos: Pos = self.saved.spins.get(body).map(|s| Pos { x: s.cx, y: s.cy, z: 0.0 }).or(been).or(near).ok_or("The app doesn't know where this is yet: type /showlocation there once.")?;
                if self.saved.bookmarks.len() >= MAX_BOOKMARKS {
                    return Err(format!("You have {MAX_BOOKMARKS} bookmarks; delete some first."));
                }
                self.saved.next_id += 1;
                let (id, path) = (self.saved.next_id, Vec::new());
                self.saved.bookmarks.push(Bookmark { id, name: body.to_owned(), pos, place: String::new(), surface: false, saved_ms: now_ms, kind: kind.to_owned(), ore: String::new(), body: space.to_owned(), path, qt: Some(false), note: String::new(), shot: String::new(), found: String::new(), near: false, area: 0.0, pin: false, look: Default::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new() });
                id
            }
        };
        self.set_target(Some(id))?;
        Ok(format!("{body} is your waypoint."))
    }

    /// Saves a spot at a place the player clicked on the map; its id.
    pub(super) fn pin_at(&mut self, body: &str, lat: f64, lon: f64, now_ms: i64) -> Result<u64, String> {
        let spin = self.saved.spins.get(body).ok_or("Calibrate this planet first.")?;
        if !(lat.abs() <= std::f64::consts::FRAC_PI_2 && lon.is_finite()) {
            return Err("No such place.".into());
        }
        if self.saved.bookmarks.len() >= MAX_BOOKMARKS {
            return Err(format!("You have {MAX_BOOKMARKS} bookmarks; delete some first."));
        }
        let pos = spin.to_system(self.on_ground(body, lat, lon, None), now_ms);
        self.saved.next_id += 1;
        let (id, n) = (self.saved.next_id, self.saved.bookmarks.iter().filter_map(|b| b.name.strip_prefix("Pin ")?.parse::<u32>().ok()).max().unwrap_or(0) + 1);
        let path = self.saved.bookmarks.iter().find(|b| b.body_key() == body && !b.path.is_empty()).map(|b| b.path.clone()).unwrap_or_default();
        self.saved.bookmarks.push(Bookmark { id, name: format!("Pin {n}"), pos, place: String::new(), surface: true, saved_ms: now_ms, kind: "place".into(), ore: String::new(), body: body.to_owned(), path, qt: Some(false), note: String::new(), shot: String::new(), found: String::new(), near: false, area: 0.0, pin: true, look: Default::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new() });
        self.store();
        Ok(id)
    }

    /// A place on the ground, as high as measured by a ship right above it (`frame`) or around it.
    pub(super) fn on_ground(&self, body: &str, lat: f64, lon: f64, frame: Option<&Value>) -> Pos {
        let on = |r: f64| Pos { x: r * lat.cos() * lon.cos(), y: r * lat.cos() * lon.sin(), z: r * lat.sin() };
        let plain = on(self.plain_radius(body, on(self.saved.spins.get(body).map_or(1.0, |s| s.r_m.max(1.0)))));
        let near = |p: &&Placed| p.ground && flat(plain, p.at) < 5_000.0;
        let (all, known) = self.placed(body);
        let h = frame.and_then(ship_heights).map(|(_, h)| h).or_else(|| weighed(all.iter().filter(near).map(|p| (flat(plain, p.at), p.h))).filter(|_| known));
        on(h.and_then(|h| Some(h + Self::sea_at(&self.marks(body), plain)?)).unwrap_or(plain.len()))
    }

    /// How far the ground is from the centre near a place, by `/showlocation` alone: from the nearest
    /// position on foot, else about the planet's radius.
    fn plain_radius(&self, body: &str, at: Pos) -> f64 {
        let foot = self.readings(body).iter().filter(|r| r.h.is_none() && r.is_ground()).filter_map(|r| self.local(r.pos, r.t, body));
        foot.map(|p| (flat(at, p), p.len())).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(at.len(), |(_, r)| r)
    }

    /// Where a pin is for someone else: without what the ship measured.
    pub(super) fn pin_to_share(&self, b: &Bookmark) -> Pos {
        let Some((s, l)) = self.saved.spins.get(b.body_key()).zip(self.local(b.pos, b.saved_ms, b.body_key())) else { return b.pos };
        let k = self.plain_radius(b.body_key(), Pos { x: l.x / l.len() * s.r_m, y: l.y / l.len() * s.r_m, z: l.z / l.len() * s.r_m }) / l.len();
        s.to_system(Pos { x: l.x * k, y: l.y * k, z: l.z * k }, b.saved_ms)
    }

    /// Takes the newest height off again.
    pub fn drop_height(&mut self, body: &str) -> Result<String, String> {
        let last = self.explore.heights_mut(body).pop().ok_or("No heights here.")?;
        if self.explore.zero(body).is_some_and(|z| z.t == last.t) {
            self.explore.set_zero(body, None);
        }
        self.explore_changed();
        Ok("Took the last height off.".into())
    }

    /// The newest position the player still has to say something about.
    pub(super) fn cave_ask(&self) -> Value {
        let all = self.explore.all_heights().flat_map(|(b, l)| l.iter().filter(|r| r.kind == "ask").map(move |r| (r.t, b)));
        all.max().map_or(Value::Null, |(t, b)| json!({ "body": b, "t": t }))
    }

    /// For the page: heights [latitude, longitude, metres], whether 0 is the sea, whether the player
    /// found water there, and the caves: ways of [latitude, longitude, metres below the entrance].
    /// Taken already, just now or before.
    pub fn has_fix(&self, p: Pos) -> bool {
        self.fixes.iter().any(|f| f.pos == p)
    }

    /// Where the player is for "this is water": on their way in a ship as the app has moved them on, else at the
    /// last position (`fix`: only there). `said`: what to do when it isn't known.
    fn here(&self, fix: bool, now_ms: i64, said: &str) -> Result<Here, String> {
        let f = self.fixes.last().ok_or(said)?;
        let body = f.body_key().to_owned();
        if is_space(&body) {
            return Err("That's for planets and moons.".into());
        }
        let at = self.local(f.pos, f.at_ms, &body).ok_or("Calibrate this planet first.")?;
        let moving = self.explore.speed > 20.0 && !fix;
        if let Some((_, lat, lon, r)) = self.explore.place(now_ms).filter(|(b, ..)| *b == body && !fix) {
            let on = Pos { x: r * lat.cos() * lon.cos(), y: r * lat.cos() * lon.sin(), z: r * lat.sin() };
            if moving || flat(on, at) > SAME_M {
                return Ok(Here { body, at: on, fix: None });
            }
        } else if moving {
            return Err("I don't know where you are any more. Type /showlocation once, then say it again.".into());
        }
        if now_ms - f.at_ms > NOW_MS {
            return Err(said.into());
        }
        Ok(Here { body, at, fix: Some(f.at_ms) })
    }

    /// Round dabs of `kind` over all the ground about as high as `level` that hangs together with `at`.
    fn spread(&self, body: &str, at: Pos, level: Option<f64>, reach: f64, kind: &str, flown: bool) -> (Vec<Value>, f64) {
        let ((lat, lon), r) = (ll(at), at.len());
        // Metres east and north of the position.
        let wrap = |d: f64| (d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        let ground: Vec<(f64, f64, f64)> = self.ground_before(body, i64::MAX).into_iter().map(|(a, o, h)| (wrap(o - lon) * lat.cos() * r, (a - lat) * r, h)).filter(|p| p.0.hypot(p.1) < reach + KNOWN_M).collect();
        let pools = water_from(&ground, level, reach);
        let across = pools.iter().map(|p| p.0.hypot(p.1) + p.2).fold(0.0, f64::max);
        (pools.iter().map(|(x, y, m)| json!([lat + y / r, lon + x / (lat.cos().max(0.01) * r), m / r, kind, flown])).collect(), across)
    }

    /// "This is water", "fill with water": paints water where the player is, over all the ground about as low
    /// as there that hangs together with it. In flight it goes on with the ship until the ground rises.
    /// `fix`: at the last position itself, also when the ship has flown on.
    pub fn water_here(&mut self, frame: Option<&Value>, fix: bool, now_ms: i64) -> Result<String, String> {
        let h = self.here(fix, now_ms, "Type /showlocation at the water first, then do this again.")?;
        let (body, flown) = (h.body, h.fix.is_none());
        let measured = frame.filter(|_| flown).and_then(ship_heights).map(|(_, h)| h.round()).filter(|h| SPAN.contains(h));
        if let (Some(f), Some(_)) = (frame, measured) {
            let pos = self.saved.spins.get(&body).map_or(h.at, |s| s.to_system(h.at, now_ms));
            self.height_below(&body, f, pos, now_ms);
        }
        let base = self.own_dabs(&body, now_ms);
        let (dabs, across) = self.spread(&body, h.at, measured, WATER_M, "water", flown);
        self.paint(&body, &json!(dabs), now_ms)?;
        self.painted_mark(&body);
        // The player knows better than the landing gear: it may stand in the shallows.
        let near: Vec<i64> = self.readings(&body).iter().filter(|r| r.kind == "land" && (Some(r.t) == h.fix || self.local(r.pos, r.t, &body).is_some_and(|p| flat(p, h.at) < SAME_M))).map(|r| r.t).collect();
        self.explore.heights_mut(&body).iter_mut().filter(|r| near.contains(&r.t)).for_each(|r| r.kind.clear());
        // The lowest water is 0, unless the player said where the sea is.
        let level = h.fix.map_or(measured, |t| self.height_at(&body, h.at, t).map(f64::round));
        if let Some(l) = level.filter(|l| self.explore.zero(&body).is_none_or(|z| !z.sea && *l < z.h)) {
            self.explore.set_zero(&body, Some(Zero { h: l, t: h.fix.unwrap_or(now_ms), sea: false }));
        }
        self.explore_changed();
        let far = if dabs.len() > 1 { format!("up to {:.1} kilometres from you", across / 1000.0) } else { "here".into() };
        if flown && self.explore.speed > 20.0 {
            let Some(level) = level else { return Ok(format!("Water on {body} here, but only a small patch: I can't measure the ground from up here. Fly lower than one kilometre and say it again.")) };
            self.explore.filling = Some(Filling { body: body.clone(), level, base, seeds: vec![h.at] });
            return Ok(format!("Water on {body}, {far}. Fly on: I keep filling until the ground rises."));
        }
        Ok(if dabs.len() > 1 { format!("Water on {body}, {far}.") } else { format!("Water on {body} here. With more heights around it, the app finds the shore.") })
    }

    /// "No water", "island below": the ground where the player is, is land, however low. An island is small; else
    /// the ground as low as here is land too, for some way.
    pub fn land_here(&mut self, frame: Option<&Value>, island: bool, now_ms: i64) -> Result<String, String> {
        let h = self.here(false, now_ms, "Type /showlocation there first, then do this again.")?;
        let flown = h.fix.is_none();
        let measured = frame.filter(|_| flown).and_then(ship_heights).map(|(_, h)| h);
        let (dabs, across) = if island {
            let ((lat, lon), r) = (ll(h.at), h.at.len());
            (vec![json!([lat, lon, POND_M / r, "land", flown])], POND_M)
        } else {
            self.spread(&h.body, h.at, measured, LAND_M, "land", flown)
        };
        self.paint(&h.body, &json!(dabs), now_ms)?;
        self.painted_mark(&h.body);
        let far = if across < 1_000.0 { format!("{:.0} metres", (across / 100.0).round() * 100.0) } else { format!("{:.1} kilometres", across / 1000.0) };
        Ok(format!("{} here, about {far} around you. Still water further on? Say it again there.", if island { "An island" } else { "No water, solid ground" }))
    }

    fn painted_mark(&mut self, body: &str) {
        if let Some(n) = self.paint.last_stroke(body) {
            self.did(quick::Done::Painted(body.to_owned(), n));
        }
    }

    /// "Stop filling".
    pub fn fill_stop(&mut self) -> Result<String, String> {
        self.explore.filling.take().map(|_| "The water stops here.".into()).ok_or("I'm not filling any water.".into())
    }

    /// The ship measured the ground on its way while water spreads with it: more of it, or its end.
    /// Returns whether the map changed and what to say.
    pub(super) fn fill_on(&mut self, body: &str, at: Pos, frame: &Value, now_ms: i64) -> (bool, Option<String>) {
        let Some(mut f) = self.explore.filling.take() else { return (false, None) };
        if f.body != body {
            return (false, None);
        }
        let ground = ship_heights(frame).map(|(_, h)| h);
        if f.seeds.last().is_some_and(|s| flat(*s, at) > WATER_M * 0.7) && ground.is_some_and(|h| level_with(f.level, h)) {
            // The last two places are worked out again with every new height, so that a shore found later
            // takes back water that was put down ahead of the ship.
            if f.seeds.len() > 1 {
                let first = f.seeds.remove(0);
                let (dabs, _) = self.spread(body, first, Some(f.level), WATER_M, "water", true);
                f.base = paint::laid(&f.base, &json!(dabs));
            }
            f.seeds.push(at);
        }
        let dabs: Vec<Value> = f.seeds.iter().flat_map(|s| self.spread(body, *s, Some(f.level), WATER_M, "water", true).0).collect();
        if !self.repaint(body, &f.base, &json!(dabs), now_ms) {
            return (false, Some("This map is full, so the water stops here.".into()));
        }
        let say = match ground {
            None => "I can't measure the ground from up here, so the water stops.",
            Some(h) if h > f.level + SHORE_M => "The ground rises here, so the water stops.",
            Some(h) if !level_with(f.level, h) => "The ground drops here, so the water stops.",
            _ => {
                self.explore.filling = Some(f);
                return (true, None);
            }
        };
        (true, Some(say.into()))
    }

    /// The same with the water where the player clicked it (radians).
    pub fn beach_facing(&mut self, lat: f64, lon: f64, now_ms: i64) -> Result<String, String> {
        let at = self.fixes.last().cloned().and_then(|f| self.local(f.pos, f.at_ms, f.body_key()));
        let to = Pos { x: lat.cos() * lon.cos(), y: lat.cos() * lon.sin(), z: lat.sin() };
        self.at_beach(at.map_or(0.0, |p| sphere_bearing(p, to)), false, now_ms)
    }

    /// "I'm on the beach": where the player is, is the water's edge, with the water towards `bearing` (degrees
    /// from north) and land behind. `aimed`: that is where the ship points; else the player clicked the water.
    pub fn at_beach(&mut self, bearing: f64, aimed: bool, now_ms: i64) -> Result<String, String> {
        // The way the ship points is about where it is now, a click about the position typed.
        let Here { body, at, fix } = self.here(!aimed, now_ms, "Type /showlocation on the beach first, then do this again.")?;
        if !bearing.is_finite() {
            return Err("Which side is the water? Point your ship at it, or click it on the Exploration map.".into());
        }
        let (lat, lon) = ((at.z / at.len()).asin(), at.y.atan2(at.x));
        // The height taken here colours the ground up to the next one, so the edge counts as far as that; and as
        // far as water painted right over the beach before.
        let next = self.ground_before(&body, i64::MAX).into_iter().map(|(a, o, _)| flat(at, Pos { x: a.cos() * o.cos(), y: a.cos() * o.sin(), z: a.sin() }) / at.len()).filter(|d| *d > KNOWN_M / at.len()).fold(BEACH_MOST_M / at.len(), f64::min);
        let r = self.water_over(&body, lat, lon, now_ms).max(next).clamp(BEACH_M / at.len(), BEACH_MOST_M / at.len());
        let deg = bearing.rem_euclid(360.0);
        self.paint(&body, &json!([[lat, lon, r, format!("{}{deg:.0}", if aimed { "aim" } else { "shore" })]]), now_ms)?;
        self.painted_mark(&body);
        // Nothing told the height of the sea yet: it's here.
        if fix.is_some_and(|t| self.height_at(&body, at, t).is_none()) {
            self.at_sea(now_ms)?;
        }
        let way = ["north", "northeast", "east", "southeast", "south", "southwest", "west", "northwest"][((deg + 22.5) / 45.0) as usize % 8];
        Ok(if aimed { format!("The water's edge is where you are, the water ahead of your ship ({way}). Wrong side? Click the water on the map, then press “I'm on the beach, water is here”.") } else { format!("The water's edge is where you are, the water to the {way}.") })
    }

    /// The ground's heights known before a time: latitude, longitude (radians) and metres.
    pub(super) fn ground_before(&self, body: &str, t: i64) -> Vec<(f64, f64, f64)> {
        self.placed(body).0.iter().filter(|p| p.ground && p.t < t).map(|p| ((p.at.z / p.at.len()).asin(), p.at.y.atan2(p.at.x), p.h)).collect()
    }

    /// Where a ship stood or the player said "solid ground" is land, about halfway to the next height:
    /// latitude, longitude and radius in radians.
    pub(super) fn dry(&self, body: &str) -> Vec<[f64; 3]> {
        let all = self.placed(body).0;
        self.readings(body).iter().filter(|r| r.kind == "land").filter_map(|r| self.local(r.pos, r.t, body)).map(|p| {
            let next = all.iter().filter(|o| o.ground).map(|o| flat(p, o.at)).filter(|d| *d > 20.0).fold(f64::INFINITY, f64::min);
            [(p.z / p.len()).asin(), p.y.atan2(p.x), (next / 2.0).clamp(DRY_M, BEACH_M) / p.len()]
        }).collect()
    }

    pub(super) fn heights_view(&self, body: &str) -> Value {
        let ((all, sea), zero) = (self.placed(body), self.zero(body));
        let ground: Vec<[f64; 3]> = all.iter().filter(|p| p.ground).map(|p| { let (a, o) = ll(p.at); [a, o, (p.h - zero).round()] }).collect();
        let caves: Vec<Value> = self.caves(body).iter().map(|(top, mouth, ways)| {
            // Some ways start in the middle of the cave, after a break.
            let mouths: Vec<bool> = ways.iter().map(|w| w.mouth).collect();
            let ways: Vec<Vec<[f64; 3]>> = ways.iter().map(|w| w.at.iter().map(|(p, _)| { let (a, o) = ll(*p); [a, o, ((top - p.len()) * 10.0).round() / 10.0] }).collect()).collect();
            json!({ "mouth": mouth, "mouths": mouths, "ways": ways })
        }).collect();
        // Water only where the player said there is some.
        let water = self.marks(body).iter().any(|m| m.h == Some(0.0) && m.sea.is_some()) || zero != 0.0;
        let (guess, areas) = self.areas_view(body);
        json!({ "ground": ground, "guess": guess, "areas": areas, "sea": sea, "zero": zero, "water": water, "dry": self.dry(body), "bare": self.bare(body), "caves": caves })
    }
}

/// Where the water at 0, 0 reaches, by the heights around ([metres east, north, height]): round pools
/// (east, north, radius) that cover it. `level`: how high it stands, else as the nearest height; `reach`: no further.
fn water_from(ground: &[(f64, f64, f64)], level: Option<f64>, reach: f64) -> Vec<(f64, f64, f64)> {
    let pond = vec![(0.0, 0.0, POND_M)];
    let height = |x: f64, y: f64| {
        let near = || ground.iter().map(move |p| ((p.0 - x).hypot(p.1 - y), p.2));
        // The nearest ones decide: a hill a kilometre away says nothing about the shore.
        let (sum, all) = near().filter(|(d, _)| *d < KNOWN_M).fold((0.0, 0.0), |(s, a), (d, h)| { let w = (d * d + 1_600.0).powi(-2); (s + w * h, a + w) });
        (all > 0.0).then(|| sum / all)
    };
    let Some(level) = level.or_else(|| ground.iter().map(|p| (p.0.hypot(p.1), p.2)).filter(|(d, _)| *d < KNOWN_M).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, h)| h)) else { return pond };
    if ground.len() < 4 {
        return pond;
    }
    let n = (reach / SQUARE_M) as i32;
    let mut wet = std::collections::BTreeSet::from([(0, 0)]);
    let mut dry = std::collections::BTreeSet::new();
    let mut next = vec![(0, 0)];
    while let Some((i, j)) = next.pop() {
        for c in [(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)] {
            if wet.contains(&c) || dry.contains(&c) {
                continue;
            }
            let low = c.0 * c.0 + c.1 * c.1 <= n * n && height(f64::from(c.0) * SQUARE_M, f64::from(c.1) * SQUARE_M).is_some_and(|h| level_with(level, h));
            if low {
                wet.insert(c);
                next.push(c);
            } else {
                dry.insert(c);
            }
        }
    }
    pools(&wet, &dry, SQUARE_M)
}

/// Round pools (x, y, radius in metres) that cover the squares `wet`, each `square` metres wide; `dry` are the ones around.
pub(super) fn pools(wet: &std::collections::BTreeSet<(i32, i32)>, dry: &std::collections::BTreeSet<(i32, i32)>, square: f64) -> Vec<(f64, f64, f64)> {
    // Big pools first; each covers the squares well inside it.
    let far = |a: &(i32, i32), b: &(i32, i32)| f64::from(a.0 - b.0).hypot(f64::from(a.1 - b.1));
    let mut left: Vec<((i32, i32), f64)> = wet.iter().map(|w| (*w, dry.iter().map(|d| far(w, d)).fold(f64::INFINITY, f64::min))).collect();
    left.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut pools = Vec::new();
    let mut done = std::collections::BTreeSet::new();
    for &(c, room) in &left {
        if done.contains(&c) {
            continue;
        }
        // Out to where its edge gets soft; the shore itself may lie in that edge.
        done.extend(left.iter().filter(|(w, edge)| far(w, &c) <= room * if *edge < 1.5 { 1.0 } else { 0.8 }).map(|(w, _)| *w));
        // The outer part of a dab is its soft edge.
        pools.push((f64::from(c.0) * square, f64::from(c.1) * square, room * square * 1.15));
    }
    pools
}

/// From higher up than this a ship measures no ground: the game may not have it loaded there and then
/// gives the height over 0 instead (Nyx I, 48 km up: "ground" at -12 m where it lies at 5,400 m).
const MEASURE_M: f64 = 3_000.0;

/// How far a ship flies between two measured heights, by its height over the ground.
pub(super) fn every(up: Option<f64>) -> f64 {
    up.map_or(500.0, |u| (u * 0.5).clamp(250.0, 1_500.0))
}

/// A ship's height above sea level, and the ground's under it.
pub(super) fn ship_heights(frame: &Value) -> Option<(f64, f64)> {
    let ins = |k: &str| frame.pointer(&format!("/vehicle/state/flight/instruments/{k}")).and_then(Value::as_f64);
    let (alt, up) = (ins("altitude")?, ins("radar_altitude")?);
    // 0 while moving fast: no radar echo from up there.
    let ground = alt - up.max(0.0);
    let doubtful = up > MEASURE_M || up > 1_000.0 && ground.abs() < 60.0;
    ((up > 0.0 || ins("speed").unwrap_or(0.0) < 5.0) && !doubtful).then_some((alt, ground))
}

/// The same where a ship is a little too high to be sure that there is sea below.
fn low_sea(frame: &Value) -> Option<(f64, f64)> {
    let ins = |k: &str| frame.pointer(&format!("/vehicle/state/flight/instruments/{k}")).and_then(Value::as_f64);
    let (alt, up) = (ins("altitude")?, ins("radar_altitude")?);
    (up > 1_000.0 && up <= 1_500.0 && (alt - up).abs() < 60.0).then_some((alt, alt - up))
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_798_000_000_000;
    fn nav() -> Nav {
        let mut n = Nav::load(None);
        n.saved.spins.insert("Daymar".into(), Spin { cx: 1e10, cy: 0.0, omega: 1e-4, t_ref_ms: T, at_ms: T, r_m: 295e3, span_s: 0.0 });
        n
    }
    /// `/showlocation` at so many metres east of a point on the equator, `h` over 295 km.
    fn take(n: &mut Nav, east: f64, h: f64, t: i64, frame: &Value) -> Option<String> {
        let (a, r) = (east / 295e3, 295e3 + h);
        let pos = n.saved.spins["Daymar"].to_system(Pos { x: r * a.cos(), y: r * a.sin(), z: 0.0 }, t);
        n.fix(pos, "Daymar", "Daymar", true, t);
        n.after_fix();
        n.explore_fix(Some(frame));
        n.explore.news.clone()
    }
    fn foot() -> Value {
        json!({ "actor": { "state": { "locomotion": "ACTOR_LOCOMOTION_STATE_ON_FOOT" } } })
    }
    fn ship(alt: f64, up: f64) -> Value {
        json!({ "vehicle": { "state": { "name": "Rover", "flight": { "instruments": { "altitude": alt, "radar_altitude": up, "speed": 0.0, "heading": 0.0 } } } } })
    }
    fn ground(n: &Nav) -> Vec<i64> {
        n.heights_view("Daymar")["ground"].as_array().unwrap().iter().map(|g| g[2].as_f64().unwrap().round() as i64).collect()
    }

    #[test]
    fn a_whole_planet_can_be_the_waypoint() {
        let mut n = Nav::load(None);
        n.saved.spins.insert("Nyx I".into(), Spin { cx: 6e9, cy: -3e9, omega: 1e-5, t_ref_ms: 0, at_ms: 0, r_m: 1e6, span_s: 0.0 });
        assert!(n.target_body("Nyx I", "", "planet", 1).is_err());
        assert!(n.target_body("Nyx II", "Space (Nyx)", "planet", 1).is_err());
        n.target_body("Nyx I", "Space (Nyx)", "planet", 1).unwrap();
        n.set_target(None).unwrap();
        n.target_body("Nyx I", "Space (Nyx)", "planet", 2).unwrap();
        let t = n.target().unwrap();
        assert_eq!((t.name.as_str(), t.pos.x, t.pos.y, n.saved.bookmarks.len()), ("Nyx I", 6e9, -3e9, 1));
    }

    #[test]
    fn heights_from_the_sea_or_a_ship() {
        let mut n = nav();
        take(&mut n, 0.0, 120.0, T + 1_000, &foot());
        take(&mut n, 5_000.0, 900.0, T + 60_000, &foot());
        // Nothing known about the sea: above the lowest.
        assert_eq!((ground(&n), n.heights_view("Daymar")["sea"].clone()), (vec![0, 780], json!(false)));
        take(&mut n, 9_000.0, 20.0, T + 120_000, &foot());
        n.at_sea(T + 130_000).unwrap();
        assert_eq!((ground(&n), n.heights_view("Daymar")["sea"].clone()), (vec![100, 880, 0], json!(true)));
        assert!(n.at_sea(T + 9_000_000).is_err());
        // High ground: a ship says 5,400 and 5,200 m. Water there makes it 0, for the whole planet.
        let mut n = nav();
        take(&mut n, 0.0, 5_700.0, T + 1_000, &ship(5_700.0, 300.0));
        take(&mut n, 6_000.0, 5_210.0, T + 60_000, &ship(5_210.0, 10.0));
        assert_eq!(ground(&n), [5_400, 5_200]);
        n.water_here(None, false, T + 61_000).unwrap();
        assert_eq!((ground(&n), n.around(None, 0, T + 61_000)["zero"].clone()), (vec![200, 0], json!(5_200.0)));
        // Lower ground elsewhere: that was a lake, not the sea. The sea on foot, by the ship's scale.
        take(&mut n, 20_000.0, 4_400.0, T + 120_000, &ship(4_400.0, 100.0));
        assert_eq!(ground(&n), [5_400, 5_200, 4_300]);
        take(&mut n, 26_000.0, 4_000.0, T + 180_000, &foot());
        n.at_sea(T + 181_000).unwrap();
        assert_eq!(ground(&n), [1_400, 1_200, 300, 0]);
        // Another lake doesn't move it; taking the height off does.
        take(&mut n, 32_000.0, 4_100.0, T + 240_000, &foot());
        n.water_here(None, false, T + 241_000).unwrap();
        assert_eq!(ground(&n), [1_400, 1_200, 300, 0, 100]);
        n.drop_height("Daymar").unwrap();
        n.drop_height("Daymar").unwrap();
        assert_eq!(ground(&n), [5_400, 5_200, 4_300]);
        // A ship knows by itself: 700 m over the sea, 300 m over the ground.
        let mut n = nav();
        take(&mut n, 0.0, 800.0, T + 1_000, &ship(700.0, 300.0));
        take(&mut n, 6_000.0, 1_100.0, T + 60_000, &foot());
        assert_eq!(ground(&n), [400, 1_000]);
        n.drop_height("Daymar").unwrap();
        assert_eq!(ground(&n), [400]);
    }

    #[test]
    fn a_landed_ship_stands_on_land() {
        let mut n = nav();
        let landed = |yes: bool| { let mut f = ship(6.75, 6.7); f["vehicle"]["state"]["flight"]["state"] = json!({ "is_landed": yes }); f };
        let dry = |n: &Nav| n.heights_view("Daymar")["dry"].as_array().unwrap().iter().map(|d| (d[2].as_f64().unwrap() * 295e3).round()).collect::<Vec<_>>();
        take(&mut n, 0.0, 6.7, T + 1_000, &landed(false));
        assert_eq!(dry(&n), [0.0; 0]);
        take(&mut n, 1_000.0, 6.7, T + 60_000, &landed(true));
        assert_eq!((dry(&n), ground(&n)), (vec![500.0], vec![0, 0]));
        // Still land after flying low over it.
        take(&mut n, 1_010.0, 6.7, T + 60_500, &landed(false));
        assert_eq!((dry(&n), ground(&n)), (vec![505.0], vec![0, 0]));
        // Unless the player says it's water.
        n.water_here(None, false, T + 61_000).unwrap();
        assert_eq!(dry(&n), [0.0; 0]);
    }

    #[test]
    fn asks_whether_low_ground_is_water() {
        let mut n = nav();
        let asks = |n: &Nav, t: i64| n.shore_ask(t)["t"].as_i64();
        assert_eq!(asks(&n, T), None);
        take(&mut n, 0.0, 6.7, T + 1_000, &ship(6.7, 6.7));
        assert_eq!((asks(&n, T + 2_000), asks(&n, T + 900_000)), (Some(T + 1_000), None));
        n.solid("Daymar", T + 1_000).unwrap();
        assert_eq!(n.heights_view("Daymar")["dry"].as_array().unwrap().len(), 1);
        // Not again right beside it, nor up on a hill; further on, yes.
        take(&mut n, 200.0, 6.7, T + 10_000, &ship(6.7, 6.7));
        assert_eq!(asks(&n, T + 11_000), None);
        take(&mut n, 3_000.0, 86.7, T + 20_000, &ship(86.7, 6.7));
        assert_eq!(asks(&n, T + 21_000), None);
        take(&mut n, 6_000.0, 6.7, T + 30_000, &ship(6.7, 6.7));
        assert_eq!(asks(&n, T + 31_000), Some(T + 30_000));
        // A beach or water answers it too, but not for the coast further on.
        n.at_beach(90.0, true, T + 32_000).unwrap();
        assert_eq!(asks(&n, T + 33_000), None);
        take(&mut n, 7_000.0, 6.7, T + 40_000, &ship(6.7, 6.7));
        assert_eq!(asks(&n, T + 41_000), Some(T + 40_000));
        n.water_here(None, false, T + 42_000).unwrap();
        assert_eq!(asks(&n, T + 43_000), None);
        assert!(n.solid("Daymar", T + 5).is_err());
    }

    #[test]
    fn a_beach_is_the_edge_of_the_water() {
        let mut n = nav();
        assert!(n.at_beach(90.0, true, T).is_err());
        take(&mut n, 0.0, 20.0, T + 1_000, &foot());
        n.water_here(None, false, T + 2_000).unwrap();
        let dabs = |n: &Nav| n.painted("Daymar")["dabs"].as_array().unwrap().iter().map(|d| (d[3].as_str().unwrap().to_owned(), (d[2].as_f64().unwrap() * 295e3).round())).collect::<Vec<_>>();
        assert_eq!(dabs(&n), [("water".into(), POND_M)]);
        // It takes the place of the water painted over the beach; said again, the new side counts.
        n.at_beach(85.2, true, T + 3_000).unwrap();
        assert_eq!(dabs(&n), [("aim85".into(), BEACH_MOST_M)]);
        assert_eq!(n.heights_view("Daymar")["water"], json!(true));
        assert!(n.share_map("Daymar", "Daymar", true, false, T + 4_000).is_err(), "where a ship points stays here");
        assert!(n.at_beach(-90.0, false, T + 5_000).unwrap().ends_with("to the west."));
        assert_eq!(dabs(&n), [("shore270".into(), BEACH_MOST_M)]);
        assert_eq!(n.share_map("Daymar", "Daymar", true, false, T + 6_000).unwrap()[0].count()[0], 1);
        // Another beach further on stays beside it. Undo takes it off.
        take(&mut n, 1_000.0, 20.0, T + 7_000, &foot());
        n.at_beach(0.0, false, T + 8_000).unwrap();
        assert_eq!(dabs(&n), [("shore270".into(), BEACH_MOST_M), ("shore0".into(), BEACH_M)]);
        n.unpaint("Daymar").unwrap();
        assert_eq!(dabs(&n).len(), 1);
        assert!(n.at_beach(f64::NAN, false, T + 9_000).is_err());
    }

    #[test]
    fn no_ground_from_too_high() {
        assert_eq!(ship_heights(&ship(48_000.0, 48_012.0)), None);
        assert_eq!(ship_heights(&ship(5_700.0, 5_712.0)), None);
        assert_eq!(ship_heights(&ship(2_000.0, 2_005.0)), None);
        assert_eq!(ship_heights(&ship(5_700.0, 300.0)), Some((5_700.0, 5_400.0)));
        assert_eq!(ship_heights(&ship(305.0, 300.0)), Some((305.0, 5.0)));
        // A map from before: down from 48 km, then low over high ground, up again, and a flight at the sea.
        let mut n = nav();
        let at = |x: f64, t: i64| Spin { cx: 1e10, cy: 0.0, omega: 1e-4, t_ref_ms: T, at_ms: T, r_m: 295e3, span_s: 0.0 }.to_system(Pos { x: 295e3 * (x / 295e3).cos(), y: 295e3 * (x / 295e3).sin(), z: 0.0 }, t);
        let mut put = |x: f64, s: i64, h: f64| { let t = T + s * 1_000; n.explore.heights_mut("Daymar").push(Reading { pos: at(x, t), t, h: Some(h), sea: None, kind: String::new() }) };
        for (x, s, h) in [(0.0, 0, -12.0), (5e3, 10, -11.0), (10e3, 20, -12.0), (11e3, 24, -12.0), (11.5e3, 26, 5_400.0), (11.8e3, 28, 5_420.0), (12.1e3, 30, 5_390.0), (12.6e3, 32, -10.0), (30e3, 9_000, 0.0), (30.3e3, 9_002, 0.0), (30.6e3, 9_004, 40.0)] {
            put(x, s, h);
        }
        n.clean_heights();
        assert_eq!(ground(&n), [5_400, 5_420, 5_390, 0, 0, 40]);
        // Good heights stay, however far apart: hills by the sea, and high ground.
        for good in [[0.0, 90.0, 0.0, 1_200.0, 30.0, 150.0], [900.0, 2_500.0, 5_400.0, 1_100.0, 3_000.0, 700.0]] {
            let mut n = nav();
            for (i, h) in good.into_iter().enumerate() {
                let t = T + i as i64 * 5_000;
                n.explore.heights_mut("Daymar").push(Reading { pos: at(i as f64 * 4e3, t), t, h: Some(h), sea: None, kind: String::new() });
            }
            n.clean_heights();
            assert_eq!(ground(&n), good.map(|h| h as i64));
        }
    }

    #[test]
    fn pins_on_the_map() {
        let mut n = nav();
        // The ship is at 5,700 m, 300 m over the ground: a pin next to it lies at 5,400 m.
        take(&mut n, 0.0, 5_700.0, T + 1_000, &ship(5_700.0, 300.0));
        assert_eq!(n.drop_pin("Daymar", 0.0, 1_000.0 / 295e3, T + 2_000).unwrap(), "Pin 1 is your waypoint.");
        let b = n.target().unwrap().clone();
        let at = n.local(b.pos, b.saved_ms, "Daymar").unwrap();
        assert!((at.len() - 300_400.0).abs() < 2.0, "{}", at.len());
        assert!((n.guidance().unwrap().distance_m - 1_063.0).abs() < 30.0);
        // Shared, it says nothing the ship measured.
        let s = n.share(b.id, "Here", "Daymar").unwrap();
        assert!((n.local(s.pos, s.saved_ms, "Daymar").unwrap().len() - 295_000.0).abs() < 1.0);
        assert!(n.drop_pin("Daymar", 2.0, 0.0, T).is_err() && n.drop_pin("Yela", 0.0, 0.0, T).is_err());
        assert_eq!(n.drop_pin("Daymar", 0.1, 0.0, T + 3_000).unwrap(), "Pin 2 is your waypoint.");
    }

    #[test]
    fn water_fills_the_low_ground() {
        let mut n = nav();
        let at = |x: f64, y: f64| (x - 1_500.0).hypot(y);
        // A lake 2 km across the middle, hills around, and another one behind them.
        let ground: Vec<(f64, f64, f64)> = (-12..=16).flat_map(|i| (-10..=10).map(move |j| (f64::from(i) * 500.0, f64::from(j) * 500.0))).map(|(x, y)| (x, y, if at(x, y) < 2_300.0 || x < -4_000.0 { 0.0 } else { 150.0 })).collect();
        let pools = water_from(&ground, None, WATER_M);
        let wet = |x: f64, y: f64| pools.iter().any(|p| (p.0 - x).hypot(p.1 - y) < p.2 * 0.8);
        assert!(wet(0.0, 0.0) && wet(1_500.0, 0.0) && wet(3_000.0, 0.0) && wet(1_500.0, 1_400.0));
        assert!(!wet(-2_500.0, 0.0) && !wet(-5_000.0, 0.0) && !wet(1_500.0, 3_500.0) && pools.len() < 200, "{}", pools.len());
        // Nothing known around: a pond. It can be taken back like any paint.
        take(&mut n, 0.0, 120.0, T + 1_000, &foot());
        assert!(n.water_here(None, false, T + 2_000).unwrap().starts_with("Water on Daymar here"));
        let p = n.painted("Daymar");
        assert!(p["dabs"].as_array().unwrap().len() == 1 && p["dabs"][0][3] == "water" && p["dabs"][0][1].as_f64().unwrap().abs() < 1e-4, "{p}");
        n.unpaint("Daymar").unwrap();
        assert!(n.water_here(None, false, T + 9_000_000).is_err());
    }

    #[test]
    fn a_full_store_loses_no_ground_and_the_sea_counts_from_higher_up() {
        let mut n = nav();
        let spin = n.saved.spins["Daymar"];
        let at = |i: usize| { let (o, a) = ((i % 200) as f64 * 250.0 / 295e3, (i / 200) as f64 * 1_000.0 / 295e3); Pos { x: 295e3 * a.cos() * o.cos(), y: 295e3 * a.cos() * o.sin(), z: 295e3 * a.sin() } };
        // Lanes over flat ground with a hill now and then.
        let h = |i: usize| if i % 50 == 25 { 300.0 } else { 20.0 };
        *n.explore.heights_mut("Daymar") = (0..KEEP).map(|i| { let t = T + i as i64; Reading { pos: spin.to_system(at(i), t), t, h: Some(h(i)), sea: None, kind: String::new() } }).collect();
        n.add_reading("Daymar", Reading { pos: spin.to_system(at(KEEP), T + 99_999), t: T + 99_999, h: Some(7.0), sea: None, kind: String::new() });
        let left = n.readings("Daymar");
        assert!((KEEP / 3..KEEP * 3 / 4).contains(&left.len()), "{}", left.len());
        assert!(left[0].t == T && left.iter().filter(|r| r.h == Some(300.0)).count() == KEEP / 50);
        // 1,013 m over the sea: not sure by itself, but right after other sea it is.
        let t = T + 200_000;
        let (here, next) = (Pos { x: 0.0, y: 295e3, z: 0.0 }, Pos { x: 500.0, y: 295e3, z: 0.0 });
        let before = n.readings("Daymar").len();
        n.explore.heights_mut("Daymar").last_mut().unwrap().h = Some(500.0);
        n.height_below("Daymar", &ship(1_013.0, 1_013.0), spin.to_system(here, t), t);
        assert_eq!(n.readings("Daymar").len(), before);
        n.height_below("Daymar", &ship(700.0, 700.0), spin.to_system(here, t), t);
        n.height_below("Daymar", &ship(1_013.0, 1_013.0), spin.to_system(next, t + 1), t + 1);
        assert_eq!(n.readings("Daymar").len(), before + 2);
    }

    #[test]
    fn a_hill_measured_later_stands_out_of_painted_water() {
        let mut n = nav();
        let spin = n.saved.spins["Daymar"];
        let put = |n: &mut Nav, x: f64, h: f64, t: i64| { let o = x / 295e3; n.add_reading("Daymar", Reading { pos: spin.to_system(Pos { x: 295e3 * o.cos(), y: 295e3 * o.sin(), z: 0.0 }, t), t, h: Some(h), sea: None, kind: String::new() }); };
        // The sea as the player painted it, before anyone knew of the hill in its middle; its top is flat.
        n.paint("Daymar", &json!([[0.0, 0.0, 4_000.0 / 295e3, "water", true]]), T).unwrap();
        for i in -18..=18 {
            let x = f64::from(i) * 200.0;
            put(&mut n, x, if x.abs() < 900.0 { 150.0 } else { 0.0 }, T + 1_000 + i64::from(i));
        }
        let bare = n.bare("Daymar");
        let out = |x: f64| bare.iter().any(|b| (b[1] * 295e3 - x).abs() < b[2] * 295e3);
        assert!(out(0.0) && out(700.0) && out(-700.0) && !out(1_300.0) && !out(-2_000.0), "{bare:?}");
        assert!(bare.len() < 10);
        let marks = n.marked("Daymar", 295e3).0;
        assert_eq!(n.water_levels("Daymar", &marks), [Some(0.0)]);
        // A lake up there, painted where its height was known: it stays water.
        n.paint("Daymar", &json!([[0.0, 0.0, 600.0 / 295e3, "water", true]]), T + 9_000).unwrap();
        let bare = n.bare("Daymar");
        assert!(!bare.iter().any(|b| (b[1] * 295e3).abs() < 500.0), "{bare:?}");
        // Without any water there is nothing to stand out of.
        n.clear_paint("Daymar");
        assert!(n.bare("Daymar").is_empty());
    }

    #[test]
    fn water_and_land_by_voice_in_flight() {
        let mut n = nav();
        let frame = |alt: f64, up: f64, v: f64| {
            let mut f = ship(alt, up);
            f["vehicle"]["state"]["flight"]["instruments"]["speed"] = json!(v);
            f["vehicle"]["state"]["flight"]["instruments"]["heading"] = json!(90.0);
            f
        };
        // A lake at 500 m, 12 km long, with hills at both ends; flown over at 200 m/s, 300 m up.
        let ground = |x: f64| if (0.0..12_000.0).contains(&x) { 500.0 } else { 560.0 };
        let mut t = T + 1_000;
        n.explore_step(&frame(ground(-2_000.0) + 300.0, 300.0, 200.0), t);
        take(&mut n, -2_000.0, 860.0, t, &frame(ground(-2_000.0) + 300.0, 300.0, 200.0));
        let r = n.explore.place(t).unwrap().3;
        let kind = |n: &Nav, x: f64| n.marked("Daymar", r).0.iter().rev().find(|d| ((d.1 - x / 295e3) * r).hypot(d.0 * r) < d.2 * r * 0.8).map(|d| d.3.clone()).unwrap_or_default();
        let mut x = -2_000.0;
        let mut fly = |n: &mut Nav, to: f64| {
            let mut said = Vec::new();
            while x < to {
                (x, t) = (x + 100.0, t + 500);
                said.extend(n.explore_step(&frame(ground(x) + 300.0, 300.0, 200.0), t).say);
            }
            (t, said)
        };
        let (now, _) = fly(&mut n, 1_500.0);
        assert!(n.water_here(Some(&frame(800.0, 300.0, 200.0)), false, now).unwrap().ends_with("until the ground rises."));
        assert_eq!((kind(&n, 1_500.0).as_str(), kind(&n, -1_500.0).as_str(), kind(&n, 6_000.0).as_str()), ("water", "", ""));
        let (_, said) = fly(&mut n, 11_000.0);
        assert!(said.is_empty() && kind(&n, 6_000.0) == "water" && kind(&n, 10_500.0) == "water", "{said:?}");
        // The hill beyond: it ends there, and the water put down ahead of the ship goes again.
        let (now, said) = fly(&mut n, 14_000.0);
        assert_eq!(said, ["The ground rises here, so the water stops."]);
        assert_eq!((kind(&n, 11_300.0).as_str(), kind(&n, 13_500.0).as_str(), kind(&n, -1_000.0).as_str()), ("water", "", ""));
        let many = n.painted("Daymar")["dabs"].as_array().unwrap().len();
        assert!(n.fill_stop().is_err() && many < 150, "{many}");
        // Placed by the ship's own way: that stays on this PC.
        assert!(n.share_map("Daymar", "Daymar", true, false, now).is_err());
        // The whole stroke comes off at once.
        n.unpaint("Daymar").unwrap();
        assert_eq!(kind(&n, 6_000.0), "");
        // Water said by mistake on the hill, then an island in it, then no water at all.
        let f = frame(860.0, 300.0, 200.0);
        n.water_here(Some(&f), false, now).unwrap();
        assert_eq!(kind(&n, 14_000.0), "water");
        assert!(n.land_here(Some(&f), true, now).unwrap().starts_with("An island here, about 400 metres"));
        assert_eq!((kind(&n, 14_000.0).as_str(), kind(&n, 13_300.0).as_str()), ("land", "water"));
        assert!(n.explore.filling.is_none(), "saying it ends the water");
        assert!(n.land_here(Some(&f), false, now).unwrap().starts_with("No water"));
        assert_eq!((kind(&n, 14_000.0).as_str(), kind(&n, 13_300.0).as_str()), ("land", "land"));
        // The position typed at the start, whatever the ship did since. Long after it, nothing.
        n.water_here(None, true, now).unwrap();
        assert_eq!((kind(&n, -2_000.0).as_str(), n.explore.filling.is_none()), ("water", true));
        assert!(n.land_here(Some(&f), false, now + 9_000_000).is_err());
    }

    #[test]
    fn asks_about_a_cave_and_draws_it() {
        let mut n = nav();
        for (i, (e, h)) in [(0.0, 200.0), (400.0, 215.0), (900.0, 205.0)].into_iter().enumerate() {
            assert_eq!(take(&mut n, e, h, T + 1_000 + i as i64 * 60_000, &foot()), None);
        }
        // A gentle valley is no cave.
        assert_eq!(take(&mut n, 2_600.0, 190.0, T + 300_000, &foot()), None);
        let t = T + 400_000;
        assert!(take(&mut n, 420.0, 140.0, t, &foot()).unwrap().contains("Is this a cave?"));
        assert_eq!(n.cave_ask()["t"], json!(t));
        assert!(n.cave("Daymar", t, true).unwrap().starts_with("Cave 1"));
        assert!(n.cave("Daymar", t, true).is_err());
        assert_eq!(n.saved.bookmarks.last().unwrap().kind, "cave");
        // Further in: the same cave, without asking; it says how deep.
        assert_eq!(take(&mut n, 600.0, 120.0, t + 60_000, &foot()).unwrap(), "95 metres below the ground outside, 20 deeper than at your last position.");
        let v = n.heights_view("Daymar");
        assert_eq!((v["caves"][0]["ways"][0].as_array().unwrap().len(), n.cave_ask(), ground(&n).len()), (2, Value::Null, 4));
    }

    #[test]
    fn walks_a_cave_and_shares_it_without_a_ships_numbers() {
        let mut n = nav();
        take(&mut n, 9_000.0, 800.0, T + 1_000, &ship(700.0, 300.0));
        take(&mut n, 0.0, 200.0, T + 60_000, &foot());
        assert!(n.cave_walk(true, T + 9_000_000).is_err());
        assert!(n.cave_walk(true, T + 61_000).unwrap().starts_with("Cave 1") && n.in_cave());
        assert_eq!(take(&mut n, 20.0, 188.0, T + 90_000, &foot()).unwrap(), "12 metres below the entrance.");
        assert_eq!(take(&mut n, 40.0, 170.0, T + 120_000, &foot()).unwrap(), "30 metres below the entrance, 18 deeper than at your last position.");
        n.cave_walk(false, T + 121_000).unwrap();
        let deep = |n: &Nav| n.heights_view("Daymar")["caves"][0]["ways"][0].as_array().unwrap().iter().map(|p| p[2].as_f64().unwrap().round() as i64).collect::<Vec<_>>();
        assert_eq!((deep(&n), ground(&n).len()), (vec![0, 12, 30], 2));

        let map = n.share_map("Daymar", "Daymar", true, true, T + 200_000).unwrap();
        let file = share::write_list(&[], &map, &[], &[]);
        // Where it was and how far from the centre; not the ship's 400 m over the sea.
        assert!(!file.contains("sea") && !file.contains("400"), "{file}");
        let share::List { bad, maps, .. } = share::read_list(&file).unwrap();
        let mut f = nav();
        f.import_map(&maps[0]);
        f.import_map(&maps[0]);
        assert_eq!((bad, deep(&f), ground(&f).len()), (0, vec![0, 12, 30], 1));
        // The way goes on for the friend, below the same entrance.
        assert!(take(&mut f, 60.0, 150.0, T + 300_000, &foot()).unwrap().starts_with("50 metres below the entrance"));
    }
}
