//! The player's own map of a planet: what they say the ground is (water, ice, sand, forest…), painted
//! by hand on the Exploration page in round dabs, and what kind of planet it is. Kept in painted.json beside
//! the spots.
//!
//! A map can go to friends in a list file (share.rs). It holds only what the player painted and typed,
//! and if they tick it the places where they typed `/showlocation` (heights.rs, points_to_share):
//! nothing from the telemetry feed, and not the ground the app uncovered along a flight.
use std::collections::BTreeMap;

use super::*;

/// What ground can be; "" takes paint off again.
const GROUND: &[&str] = &["water", "land", "ice", "sand", "rock", "grass", "bushes", "trees", "forest", "pines", "palms", "swamp", "lava", "town"];
/// Two beaches this close are the same place.
const SAME_M: f64 = 100.0;
/// The water's edge: "shore" (the player clicked the water) or "aim" (their ship pointed at it) and the
/// degrees from north to the water. The middle of the dab is on the edge: water on that side, land on the other.
const SHORES: [&str; 2] = ["shore", "aim"];
pub(super) fn shore(kind: &str) -> Option<f64> {
    let deg = SHORES.iter().find_map(|s| kind.strip_prefix(s))?;
    deg.parse::<f64>().ok().filter(|d| (0.0..=360.0).contains(d))
}
/// Kinds of planet, for the drawing under the paint.
const WORLDS: &[&str] = &["rock", "desert", "ice", "ocean", "green", "lava", "gas", "city", "barren"];
/// Dabs per planet and per layer; friends' maps kept per planet; steps to undo.
const DABS: usize = 5_000;
const FRIENDS: usize = 24;
const UNDO: usize = 30;
/// This part of a dab is solid, the rest is its soft edge.
const SOLID: f64 = 0.7;

/// Points in one map.
pub(super) const POINTS: usize = 3_000;

/// What a player's own position says about its place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Spot {
    /// They were there.
    Seen,
    Ground,
    Sea,
    /// A way through a cave: from its entrance, or from somewhere inside, then on.
    Mouth,
    In,
    Cave,
}

impl Spot {
    pub(super) fn is_ground(self) -> bool {
        matches!(self, Self::Ground | Self::Sea | Self::Mouth)
    }
}

/// A position as it lies on the planet: angles in radians, metres from the centre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Point {
    pub(super) lat: f64,
    pub(super) lon: f64,
    pub(super) r: f64,
    pub(super) kind: Spot,
}

impl Point {
    pub(super) fn pos(&self) -> Pos {
        Pos { x: self.r * self.lat.cos() * self.lon.cos(), y: self.r * self.lat.cos() * self.lon.sin(), z: self.r * self.lat.sin() }
    }

    fn read(v: &Value) -> Option<Self> {
        let num = |i: usize| v[i].as_f64().filter(|n| n.is_finite());
        let (lat, lon, r) = (num(0)?, num(1)?, num(2)?);
        let kind = serde_json::from_value(v[3].clone()).ok()?;
        (lat.abs() <= 1.571 && lon.abs() <= 100.0 && (1e4..=1e8).contains(&r)).then(|| Self { lat: round(lat), lon: wrap(lon), r, kind })
    }
}

/// A round dab: latitude, longitude and radius in radians, the ground, and whether its place comes from
/// the ship's own numbers (heading and speed since the last `/showlocation`): that is telemetry and stays
/// on this PC.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dab(f64, f64, f64, String, #[serde(default)] bool, #[serde(default)] i64);

impl Dab {
    fn read(v: &Value) -> Option<Self> {
        let num = |i: usize| v[i].as_f64().filter(|n| n.is_finite());
        let kind = v[3].as_str().filter(|k| k.is_empty() || GROUND.contains(k) || shore(k).is_some())?;
        let (lat, lon, r) = (num(0)?, num(1)?, num(2)?);
        (lat.abs() <= 1.571 && lon.abs() <= 100.0 && r > 0.0 && r <= 1.0).then(|| Self(round(lat), wrap(lon), r.max(1e-7), kind.to_owned(), v[4] == true, v[5].as_i64().unwrap_or(0).max(0)))
    }

    /// Not for friends: which way the ship pointed or flew is telemetry.
    fn stays(&self) -> bool {
        self.4 || self.3.starts_with("aim")
    }

    fn apart(&self, o: &Self) -> f64 {
        // From the chord: exact for dabs a few metres apart too.
        let at = |d: &Self| Pos { x: d.0.cos() * d.1.cos(), y: d.0.cos() * d.1.sin(), z: d.0.sin() };
        2.0 * (at(self).sub(at(o)).len() / 2.0).min(1.0).asin()
    }
}

/// Puts new dabs on top of old ones. `same`: beaches this close are one; `friends`: a friend's map lies under it.
fn lay(old: &mut Vec<Dab>, new: Vec<Dab>, same: f64, friends: bool) {
    for d in new {
        // Said again at the same place: the new edge counts.
        if shore(&d.3).is_some() {
            old.retain(|o| shore(&o.3).is_none() || o.apart(&d) > same);
        }
        // What lies wholly under it is gone, so a map painted over and over stays small. Beaches
        // stay: they make the coast together.
        old.retain(|o| shore(&d.3).is_some() && shore(&o.3).is_some() || o.2 > d.2 * SOLID || o.apart(&d) + o.2 > d.2 * SOLID);
        if !d.3.is_empty() || friends || old.iter().any(|o| o.apart(&d) < o.2 + d.2) {
            old.push(d);
        }
    }
}

/// What the player painted at a place, round and `r` wide (radians).
pub(super) struct Said {
    pub(super) lat: f64,
    pub(super) lon: f64,
    pub(super) r: f64,
    pub(super) what: Ground,
    /// How high the water stands there, if a height tells it.
    pub(super) level: Option<f64>,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Ground {
    Water,
    Land,
    /// The water's edge, with the way to the water from north.
    Shore(f64),
    /// Says nothing about water.
    Open,
}

/// The dabs of one stroke of one kind, without those that others cover.
fn thin(new: &Value) -> Vec<Dab> {
    let mut all: Vec<Dab> = new.as_array().into_iter().flatten().filter_map(Dab::read).collect();
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut out: Vec<Dab> = Vec::new();
    for d in all {
        if !out.iter().any(|o| o.apart(&d) + d.2 * SOLID <= o.2 * 0.8) {
            out.push(d);
        }
    }
    out
}

/// Ground measured this much higher than painted water stands out of it, in metres.
pub(super) const OUT_M: f64 = 12.0;
/// A height this close to the middle of a dab tells how high its water stands.
const MIDDLE_M: f64 = 300.0;
/// How far bare ground reaches around a height, at least and at most.
const BARE_M: (f64, f64) = (100.0, 600.0);

/// Measured heights, by latitude, to find those under a dab fast.
pub(super) struct Heights(Vec<(f64, Pos, f64, i64)>);

impl Heights {
    /// From 1 on the ball: each with its distance (radians), its height and when it was measured.
    fn within(&self, lat: f64, at: Pos, r: f64) -> impl Iterator<Item = (f64, f64, i64)> + '_ {
        let from = self.0.partition_point(|p| p.0 < lat - r);
        self.0[from..].iter().take_while(move |p| p.0 <= lat + r).map(move |p| (p.1.sub(at).len(), p.2, p.3)).filter(move |p| p.0 < r)
    }

    /// How high the water of a dab stands: as the ground in its middle was when it was painted, else as the
    /// lowest ground in it. A hill measured later must not lift it.
    fn level(&self, d: &Dab, r_m: f64) -> Option<f64> {
        let (mut low, mut middle) = (f64::INFINITY, None::<(f64, f64)>);
        for (far, h, t) in self.within(d.0, unit(d.0, d.1), d.2) {
            low = low.min(h);
            if far * r_m < MIDDLE_M && t <= d.5 && middle.is_none_or(|m| far < m.0) {
                middle = Some((far, h));
            }
        }
        middle.map(|m| m.1).or(low.is_finite().then_some(low))
    }
}

fn unit(lat: f64, lon: f64) -> Pos {
    Pos { x: lat.cos() * lon.cos(), y: lat.cos() * lon.sin(), z: lat.sin() }
}

/// `new`, one stroke, on top of `old`.
pub(super) fn laid(old: &[Dab], new: &Value) -> Vec<Dab> {
    let mut all = old.to_vec();
    lay(&mut all, thin(new), 0.0, false);
    all
}

fn round(a: f64) -> f64 {
    (a * 1e9).round() / 1e9
}

fn wrap(a: f64) -> f64 {
    round((a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI)
}

/// One person's paint. Planets turn and everyone calibrates for themselves, so it also says which way
/// longitude 0 pointed in the star system at one moment (0: longitudes as the game counts them).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Layer {
    /// The same map again replaces the older one.
    #[serde(default)]
    id: i64,
    #[serde(default)]
    at_ms: i64,
    #[serde(default)]
    angle: f64,
    #[serde(default)]
    dabs: Vec<Dab>,
    /// Only in friends' maps: the player's own come from their positions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    points: Vec<Point>,
    /// Who mapped it, as they typed it; empty: the player.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    by: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Painted {
    #[serde(default)]
    world: String,
    #[serde(default)]
    own: Layer,
    #[serde(default)]
    friends: Vec<Layer>,
}

#[derive(Default)]
pub(super) struct Paint {
    maps: BTreeMap<String, Painted>,
    undo: Vec<(String, Layer, u64)>,
    /// Strokes so far, to know one again.
    strokes: u64,
}

impl Paint {
    /// The newest stroke on a planet that Undo would take off.
    pub(super) fn last_stroke(&self, body: &str) -> Option<u64> {
        self.undo.iter().rev().find(|(b, ..)| b == body).map(|(.., n)| *n)
    }
}

/// A painted map as it stands in a list file, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct SharedMap {
    pub body: String,
    world: String,
    layer: Layer,
}

impl SharedMap {
    pub fn file(&self) -> Value {
        let short = |a: f64| (a * 1e7).round() / 1e7;
        let dabs: Vec<Value> = self.layer.dabs.iter().map(|d| {
            let mut row = vec![json!(short(d.0)), json!(short(d.1)), json!(short(d.2).max(1e-7)), json!(d.3)];
            // When it was painted; versions before 0.4.168 skip it.
            if d.5 > 0 {
                row.extend([json!(0), json!(d.5)]);
            }
            Value::Array(row)
        }).collect();
        let points: Vec<Value> = self.layer.points.iter().map(|p| json!([short(p.lat), short(p.lon), (p.r * 10.0).round() / 10.0, p.kind])).collect();
        json!({ "body": self.body, "world": self.world, "id": self.layer.id, "at": self.layer.at_ms, "angle": self.layer.angle, "dabs": dabs, "points": points, "by": self.layer.by })
    }

    /// The player who shares it; friends' maps in the same file keep their own names.
    pub fn credit(&mut self, by: &str) {
        if self.layer.by.is_empty() {
            self.layer.by = by.to_owned();
        }
    }

    pub fn by(&self) -> &str {
        &self.layer.by
    }

    pub fn read(v: &Value) -> Option<Self> {
        let body = clean_name(v["body"].as_str()?)?;
        let rows = v["dabs"].as_array().filter(|d| d.len() <= DABS)?;
        let points = v["points"].as_array().map(Vec::as_slice).unwrap_or_default();
        let world = v["world"].as_str().filter(|w| WORLDS.contains(w)).unwrap_or("");
        let layer = Layer { id: v["id"].as_i64()?, at_ms: v["at"].as_i64().filter(|t| *t >= 0)?, angle: v["angle"].as_f64().filter(|a| a.is_finite())?, dabs: rows.iter().filter_map(Dab::read).map(|d| Dab { 5: d.5.min(v["at"].as_i64().unwrap_or(0)), ..d }).collect(), points: points.iter().take(POINTS).filter_map(Point::read).collect(), by: clean_by(v["by"].as_str().unwrap_or("")) };
        (!layer.dabs.is_empty() || !layer.points.is_empty() || !world.is_empty()).then(|| Self { body, world: world.to_owned(), layer })
    }

    /// How many dabs, points, and points in caves.
    pub fn count(&self) -> [usize; 3] {
        let l = &self.layer;
        [l.dabs.len(), l.points.len(), l.points.iter().filter(|p| matches!(p.kind, Spot::Cave | Spot::In)).count()]
    }
}

impl Nav {
    fn painted_path(&self) -> Option<PathBuf> {
        self.path.as_ref().map(|p| p.with_file_name("painted.json"))
    }

    pub(super) fn load_painted(&mut self) {
        self.paint.maps = self.painted_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // Up to 0.4.168 a friend's file could bring their ground along. Only spots are shared now: off with it, in the file too.
        let was: usize = self.paint.maps.values().map(|m| m.friends.len()).sum();
        if was > 0 {
            self.paint.maps.values_mut().for_each(|m| m.friends.clear());
            self.store_painted();
        }
    }

    /// All paint on a planet, the player's and their friends', as it lies now: where two people say something
    /// else the newer one counts. And how many maps wait for a calibration.
    fn all_dabs(&self, body: &str) -> (Vec<Dab>, usize) {
        const MOST: usize = 20_000;
        let Some(m) = self.paint.maps.get(body) else { return Default::default() };
        let mut waiting = 0;
        let mut all: Vec<(i64, usize, Dab)> = Vec::new();
        for (i, l) in m.friends.iter().chain([&m.own]).enumerate().filter(|(_, l)| !l.dabs.is_empty()) {
            // Paint from before it kept its time: the player's own over friends'.
            let own = i == m.friends.len();
            match self.turned(body, l) {
                Some(d) => all.extend(d.into_iter().map(|d| (d.5.max(own as i64), i, d))),
                None => waiting += 1,
            }
        }
        all.sort_by_key(|d| d.0);
        let mut out: Vec<(usize, Dab)> = Vec::with_capacity(all.len());
        for (_, i, d) in all {
            // What a friend rubbed out is their own: everyone else's comes back on top.
            let back: Vec<_> = if d.3.is_empty() && i < m.friends.len() { out.iter().filter(|(j, o)| *j != i && o.apart(&d) < o.2 + d.2).cloned().collect() } else { Vec::new() };
            out.push((i, d));
            if out.len() + back.len() <= MOST {
                out.extend(back);
            }
        }
        (out.into_iter().map(|o| o.1).collect(), waiting)
    }

    /// Names on the maps, each once.
    pub(super) fn painters(&self) -> impl Iterator<Item = &String> {
        self.paint.maps.values().flat_map(|m| &m.friends).map(|l| &l.by)
    }

    /// Takes a friend's maps off all planets: how many.
    pub(super) fn forget_painter(&mut self, name: &str) -> usize {
        let mut n = 0;
        for m in self.paint.maps.values_mut() {
            let was = m.friends.len();
            m.friends.retain(|l| l.by != name);
            n += was - m.friends.len();
        }
        self.store_painted();
        n
    }

    /// Only one person's paint, for `Nav::only`.
    pub(super) fn painted_by(&self, who: &str) -> Paint {
        let maps = self.paint.maps.iter().map(|(b, m)| (b.clone(), Painted { world: m.world.clone(), own: if who.is_empty() { m.own.clone() } else { Layer::default() }, friends: m.friends.iter().filter(|l| l.by == who).cloned().collect() }));
        Paint { maps: maps.collect(), undo: if who.is_empty() { self.paint.undo.clone() } else { Vec::new() }, strokes: 0 }
    }

    fn store_painted(&self) {
        if let (Some(p), Ok(b)) = (self.painted_path(), serde_json::to_vec(&self.paint.maps)) {
            let _ = std::fs::write(p, b);
        }
    }

    /// How far a layer's longitudes are from this PC's; None: the planet isn't calibrated here yet.
    fn shift(&self, body: &str, l: &Layer) -> Option<f64> {
        if l.at_ms == 0 {
            return Some(0.0);
        }
        self.saved.spins.get(body).map(|s| l.angle - s.turn(l.at_ms))
    }

    fn turned(&self, body: &str, l: &Layer) -> Option<Vec<Dab>> {
        let by = self.shift(body, l)?;
        Some(l.dabs.iter().map(|d| Dab(d.0, wrap(d.1 + by), d.2, d.3.clone(), d.4, d.5)).collect())
    }

    /// The player's paint in the longitudes of now, ready to paint on.
    fn own_now(&self, body: &str, now_ms: i64) -> Layer {
        let was = self.paint.maps.get(body).map(|m| m.own.clone()).unwrap_or_default();
        let (at_ms, angle) = self.saved.spins.get(body).map_or((0, 0.0), |s| (now_ms, s.turn(now_ms).rem_euclid(std::f64::consts::TAU)));
        Layer { points: Vec::new(), by: String::new(), id: if was.id == 0 { now_ms } else { was.id }, at_ms, angle, dabs: self.turned(body, &was).unwrap_or_default() }
    }

    /// Paints one stroke. `dabs`: [latitude, longitude, radius, ground] each, "" takes paint off.
    pub fn paint(&mut self, body: &str, dabs: &Value, now_ms: i64) -> Result<(), String> {
        if body.is_empty() || is_space(body) || clean_name(body).is_none() {
            return Err("Paint on a planet or moon.".into());
        }
        let new: Vec<Dab> = dabs.as_array().into_iter().flatten().take(2_000).filter_map(Dab::read).map(|d| Dab { 5: now_ms, ..d }).collect();
        if new.is_empty() {
            return Err("Nothing to paint.".into());
        }
        let mut own = self.own_now(body, now_ms);
        let map = self.paint.maps.entry(body.to_owned()).or_default();
        let before = std::mem::replace(&mut map.own, Layer::default());
        let friends = !map.friends.is_empty();
        let same = SAME_M / self.saved.spins.get(body).map_or(SAME_M, |s| s.r_m.max(SAME_M));
        lay(&mut own.dabs, new, same, friends);
        let full = own.dabs.len() > DABS;
        map.own = if full { before.clone() } else { own };
        if full {
            return Err(format!("This map is full ({DABS} dabs): paint big areas with a bigger brush."));
        }
        // Painted by hand in between: water that still spreads (heights.rs) would wipe that away.
        self.explore.filling = None;
        self.paint.strokes += 1;
        self.paint.undo.push((body.to_owned(), before, self.paint.strokes));
        if self.paint.undo.len() > UNDO {
            self.paint.undo.remove(0);
        }
        self.store_painted();
        Ok(())
    }

    /// The player's own dabs as they stand now.
    pub(super) fn own_dabs(&self, body: &str, now_ms: i64) -> Vec<Dab> {
        self.own_now(body, now_ms).dabs
    }

    /// The player's paint within `reach` (radians) of a place, in the order it lies, without the strokes made at `but`.
    pub(super) fn paint_near(&self, body: &str, lat: f64, lon: f64, reach: f64, but: i64, now_ms: i64) -> Vec<Said> {
        let here = Dab(lat, lon, 0.0, String::new(), false, 0);
        let (heights, r_m) = self.heights_by_lat(body);
        self.own_dabs(body, now_ms).into_iter().filter(|d| (but == 0 || d.5 != but) && d.apart(&here) < d.2 + reach).filter_map(|d| {
            let what = match (d.3.as_str(), shore(&d.3)) { (_, Some(way)) => Ground::Shore(way.to_radians()), ("water", _) => Ground::Water, ("" | "ice", _) => Ground::Open, _ => Ground::Land };
            let level = (what == Ground::Water).then(|| heights.level(&d, r_m)).flatten();
            Some(Said { lat: d.0, lon: d.1, r: d.2, what, level })
        }).collect()
    }

    /// Takes the stroke made at this moment off again, whatever was painted since.
    pub(super) fn unpaint_at(&mut self, body: &str, at: i64) {
        if let Some(m) = self.paint.maps.get_mut(body) {
            m.own.dabs.retain(|d| d.5 != at);
        }
    }

    /// Goes on with a stroke that `paint` began: `base` is what lay there before it, `dabs` the whole
    /// stroke as it is now. Undo takes all of it off at once. False: the map is full.
    pub(super) fn repaint(&mut self, body: &str, base: &[Dab], dabs: &Value, now_ms: i64) -> bool {
        let mut own = self.own_now(body, now_ms);
        let was = std::mem::replace(&mut own.dabs, base.to_vec());
        lay(&mut own.dabs, thin(dabs).into_iter().map(|d| Dab { 5: now_ms, ..d }).collect(), 0.0, false);
        if own.dabs.len() > DABS {
            return false;
        }
        if own.dabs != was {
            self.paint.maps.entry(body.to_owned()).or_default().own = own;
            self.store_painted();
        }
        true
    }

    pub(super) fn heights_by_lat(&self, body: &str) -> (Heights, f64) {
        let mut all: Vec<_> = self.placed(body).0.iter().filter(|p| p.ground).map(|p| { let (a, o) = super::heights::ll(p.at); (a, unit(a, o), p.h, p.t) }).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        (Heights(all), self.saved.spins.get(body).map_or(1.0, |s| s.r_m))
    }

    /// Measured ground that stands out of the water painted over it: latitude, longitude and radius in
    /// radians, about halfway to the next ground as low as the water.
    pub(super) fn bare(&self, body: &str) -> Vec<[f64; 3]> {
        let dabs = self.all_dabs(body).0;
        if !dabs.iter().any(|d| d.3 == "water") {
            return Vec::new();
        }
        let (heights, r_m) = self.heights_by_lat(body);
        // The last dab over a height says what is there.
        let mut over: Vec<Option<usize>> = vec![None; heights.0.len()];
        for (i, d) in dabs.iter().enumerate() {
            let (at, r) = (unit(d.0, d.1), d.2);
            let from = heights.0.partition_point(|p| p.0 < d.0 - r);
            for (k, p) in heights.0[from..].iter().enumerate().take_while(|(_, p)| p.0 <= d.0 + r) {
                if p.1.sub(at).len() < r {
                    over[from + k] = Some(i);
                }
            }
        }
        let mut levels: BTreeMap<usize, Option<f64>> = BTreeMap::new();
        let mut out: Vec<(Pos, [f64; 3])> = Vec::new();
        for (k, i) in over.iter().enumerate() {
            let Some(i) = i.filter(|i| dabs[*i].3 == "water") else { continue };
            let p = heights.0[k];
            let Some(level) = *levels.entry(i).or_insert_with(|| heights.level(&dabs[i], r_m)) else { continue };
            if p.2 <= level + OUT_M || out.iter().rev().take(200).any(|(at, b)| at.sub(p.1).len() < b[2] * 0.3) {
                continue;
            }
            let reach = BARE_M.1 * 2.0 / r_m;
            let next = heights.within(p.0, p.1, reach).filter(|o| o.1 <= level + OUT_M).map(|o| o.0).fold(reach, f64::min);
            let lon = p.1.y.atan2(p.1.x);
            out.push((p.1, [p.0, lon, (next / 2.0).clamp(BARE_M.0 / r_m, BARE_M.1 / r_m)]));
        }
        out.into_iter().map(|o| o.1).collect()
    }

    /// How high each water of `marked` stands over the sea, by its place in that list.
    pub(super) fn water_levels(&self, body: &str, marks: &[(f64, f64, f64, String, i64)]) -> Vec<Option<f64>> {
        let ((heights, r_m), zero) = (self.heights_by_lat(body), self.zero(body));
        marks.iter().map(|m| (m.3 == "water").then(|| heights.level(&Dab(m.0, m.1, m.2, m.3.clone(), false, m.4), r_m)).flatten().map(|h| h - zero)).collect()
    }

    /// What the player said is water, land or a beach, as (latitude, longitude, radius, kind, when it was painted) in the order it is
    /// drawn, as on the map (`withDry` in ground.js), and the kind of world.
    pub(super) fn marked(&self, body: &str, r_m: f64) -> (Vec<(f64, f64, f64, String, i64)>, String) {
        let dry: Vec<Dab> = self.dry(body).into_iter().map(|[a, o, r]| Dab(a, o, r, "land".into(), false, 0)).collect();
        let Some(m) = self.paint.maps.get(body) else { return (dry.into_iter().map(|d| (d.0, d.1, d.2, d.3, d.5)).collect(), String::new()) };
        let dabs = self.all_dabs(body).0;
        let beach = |d: &Dab| dabs.iter().any(|b| shore(&b.3).is_some() && b.apart(d) < 500.0 / r_m);
        let over: Vec<Dab> = dry.iter().filter(|d| !beach(d)).map(|d| Dab(d.0, d.1, super::heights::DRY_M / r_m, d.3.clone(), false, 0)).collect();
        (dry.into_iter().chain(dabs).chain(over).map(|d| (d.0, d.1, d.2, d.3, d.5)).collect(), m.world.clone())
    }

    /// Whether the player said what is here: in painted water or land, or at a beach up to `near` away (radians).
    pub(super) fn painted_at(&self, body: &str, lat: f64, lon: f64, near: f64, now_ms: i64) -> bool {
        let here = Dab(lat, lon, 0.0, String::new(), false, 0);
        self.own_now(body, now_ms).dabs.iter().any(|o| o.apart(&here) < if shore(&o.3).is_some() { near } else if matches!(o.3.as_str(), "water" | "land") { o.2 } else { 0.0 })
    }

    /// How big a dab at a place has to be to take the place of the water painted over it, in radians.
    pub(super) fn water_over(&self, body: &str, lat: f64, lon: f64, now_ms: i64) -> f64 {
        let here = Dab(lat, lon, 0.0, String::new(), false, 0);
        let own = self.own_now(body, now_ms).dabs;
        own.iter().filter(|o| o.3 == "water" && o.apart(&here) < o.2).map(|o| (o.apart(&here) + o.2) / SOLID * 1.01).fold(0.0, f64::max)
    }

    /// Takes the last stroke on this planet back.
    pub fn unpaint(&mut self, body: &str) -> Result<(), String> {
        let i = self.paint.undo.iter().rposition(|(b, ..)| b == body).ok_or("Nothing to undo.")?;
        let (_, was, _) = self.paint.undo.remove(i);
        self.explore.filling = None;
        self.paint.maps.entry(body.to_owned()).or_default().own = was;
        self.store_painted();
        Ok(())
    }

    /// Takes all paint off, friends' too.
    pub fn clear_paint(&mut self, body: &str) {
        self.explore.filling = None;
        if let Some(m) = self.paint.maps.get_mut(body) {
            (m.own, m.friends) = Default::default();
        }
        self.paint.undo.retain(|(b, ..)| b != body);
        self.store_painted();
    }

    pub fn set_world(&mut self, body: &str, world: &str) -> Result<(), String> {
        if body.is_empty() || is_space(body) || !(world.is_empty() || WORLDS.contains(&world)) {
            return Err("Not a kind of planet.".into());
        }
        self.paint.maps.entry(body.to_owned()).or_default().world = world.to_owned();
        self.store_painted();
        Ok(())
    }

    /// For the page: { dabs, world, undo, waiting }.
    pub(super) fn painted(&self, body: &str) -> Value {
        let Some(m) = self.paint.maps.get(body) else { return json!({ "dabs": [], "world": "", "undo": false, "waiting": 0 }) };
        let (dabs, waiting) = self.all_dabs(body);
        json!({ "dabs": dabs, "world": m.world, "undo": self.paint.undo.iter().any(|(b, ..)| b == body), "waiting": waiting })
    }

    pub(super) fn worlds(&self) -> Value {
        json!(self.paint.maps.iter().filter(|(_, m)| !m.world.is_empty()).map(|(b, m)| (b.clone(), m.world.clone())).collect::<BTreeMap<_, _>>())
    }

    /// Friends' points in the longitudes of now, map by map.
    pub(super) fn friend_points(&self, body: &str) -> Vec<Vec<Point>> {
        self.points_by(body).into_iter().map(|p| p.1).collect()
    }

    /// The same with who took them.
    pub(super) fn points_by(&self, body: &str) -> Vec<(String, Vec<Point>)> {
        let Some(m) = self.paint.maps.get(body) else { return Vec::new() };
        m.friends.iter().filter(|l| !l.points.is_empty()).filter_map(|l| { let by = self.shift(body, l)?; Some((l.by.clone(), l.points.iter().map(|p| Point { lon: wrap(p.lon + by), ..*p }).collect())) }).collect()
    }

    /// Planets with something for a list file: how many dabs of paint, and how many points.
    pub(super) fn paint_counts(&self) -> Value {
        let bodies = self.saved.spins.keys().filter(|b| !is_space(b));
        let count = |b: &str| (self.paint.maps.get(b).map_or(0, |m| m.own.dabs.iter().filter(|d| !d.stays()).count() + m.friends.iter().map(|l| l.dabs.len()).sum::<usize>()), self.points_to_share(b).len() + self.paint.maps.get(b).map_or(0, |m| m.friends.iter().map(|l| l.points.len()).sum()));
        json!(bodies.map(|b| (b.clone(), count(b))).filter(|(_, c)| c.0 + c.1 > 0).map(|(b, c)| (b, json!({ "dabs": c.0, "points": c.1 }))).collect::<BTreeMap<_, _>>())
    }

    /// The map of a planet for a list file, under the name the player typed for it: the paint, the points,
    /// or both. Everyone's map stays their own, so it can still say who mapped what.
    pub fn share_map(&mut self, body: &str, name: &str, paint: bool, points: bool, now_ms: i64) -> Result<Vec<SharedMap>, String> {
        if !self.saved.spins.contains_key(body) {
            return Err(format!("Calibrate {body} first: only then your map lands in the right place at your friends'."));
        }
        let body_name = share::clean_body(name, false);
        if body_name.is_empty() {
            return Err("Type which planet or moon the map is of.".into());
        }
        let mut own = self.own_now(body, now_ms);
        own.dabs.retain(|d| paint && !d.stays());
        if points {
            own.points = self.points_to_share(body);
        }
        let map = self.paint.maps.entry(body.to_owned()).or_default();
        // The same number again the next time, so a newer map takes the place of this one.
        map.own.id = own.id;
        let world = map.world.clone();
        let friends = map.friends.iter().map(|l| Layer { dabs: if paint { l.dabs.clone() } else { Vec::new() }, points: if points { l.points.clone() } else { Vec::new() }, ..l.clone() });
        let maps: Vec<SharedMap> = friends.chain([own]).filter(|l| !l.dabs.is_empty() || !l.points.is_empty()).map(|layer| SharedMap { body: body_name.clone(), world: world.clone(), layer }).collect();
        if maps.is_empty() {
            return Err("Nothing on that map yet.".into());
        }
        self.store_painted();
        Ok(maps)
    }

    /// Puts a friend's map beside the player's own; the same map again replaces it.
    pub fn import_map(&mut self, s: &SharedMap) {
        let own = self.paint.maps.entry(s.body.clone()).or_default();
        if own.world.is_empty() {
            own.world = s.world.clone();
        }
        // Someone passing on an older copy doesn't undo a newer one.
        let newer = own.friends.iter().any(|l| l.id == s.layer.id && l.at_ms > s.layer.at_ms);
        if !(s.layer.dabs.is_empty() && s.layer.points.is_empty()) && own.own.id != s.layer.id && !newer {
            own.friends.retain(|l| l.id != s.layer.id);
            own.friends.push(Layer { by: if s.layer.by.is_empty() { share::FRIEND.into() } else { s.layer.by.clone() }, ..s.layer.clone() });
            if own.friends.len() > FRIENDS {
                own.friends.remove(0);
            }
        }
        self.store_painted();
    }

    pub fn calibrated(&self, body: &str) -> bool {
        self.saved.spins.contains_key(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_798_000_000_000;
    fn nav(t_ref_ms: i64, turned: f64) -> Nav {
        let mut n = Nav::load(None);
        let omega = 1e-4;
        n.saved.spins.insert("Daymar".into(), Spin { cx: 1e10, cy: 0.0, omega, t_ref_ms: t_ref_ms - (turned / omega * 1000.0) as i64, at_ms: t_ref_ms, r_m: 295e3, span_s: 0.0 });
        n
    }
    fn dabs(n: &Nav) -> Vec<Value> {
        n.painted("Daymar")["dabs"].as_array().unwrap().clone()
    }

    #[test]
    fn paints_covers_erases_and_undoes() {
        let mut n = nav(T, 0.0);
        n.paint("Daymar", &json!([[0.1, 0.2, 0.01, "water"], [0.1, 0.205, 0.01, "water"]]), T).unwrap();
        n.paint("Daymar", &json!([[0.1, 0.2, 0.05, "ice"]]), T + 5_000).unwrap();
        assert_eq!(dabs(&n).len(), 1);
        n.unpaint("Daymar").unwrap();
        assert_eq!((dabs(&n).len(), dabs(&n)[0][3].clone()), (2, json!("water")));
        n.paint("Daymar", &json!([[0.1, 0.2, 0.1, ""]]), T).unwrap();
        assert!(dabs(&n).is_empty());
        for bad in [json!([[0.1, 0.2, 0.05, "cheese"]]), json!([[9.0, 0.2, 0.05, "ice"]]), json!([[0.1, 0.2, 0.0, "ice"]]), json!("x")] {
            assert!(n.paint("Daymar", &bad, T).is_err());
        }
        assert!(n.paint("Space (Stanton)", &json!([[0.1, 0.2, 0.05, "ice"]]), T).is_err());
        assert!(n.set_world("Daymar", "desert").is_ok() && n.set_world("Daymar", "cheese").is_err());
    }

    #[test]
    fn a_friends_ground_from_an_older_version_goes_for_good() {
        let dir = std::env::temp_dir().join(format!("verselink-friends-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let layer = |by: &str, kind: &str| json!({ "id": 5, "at_ms": 0, "angle": 0.0, "dabs": [[0.1, 0.2, 0.05, kind, false, 1]], "points": [], "by": by });
        std::fs::write(dir.join("painted.json"), json!({ "Daymar": { "world": "desert", "own": layer("", "water"), "friends": [layer("Ann", "land")] } }).to_string()).unwrap();
        std::fs::write(dir.join("fields.json"), json!({ "space:Stanton": [[1.0, 2.0, 9.0, "asteroids", ""], [5.0, 6.0, 9.0, "nebula", "Ann"]] }).to_string()).unwrap();
        let n = Nav::load(Some(dir.join("bookmarks.json")));
        assert_eq!(dabs(&n).len(), 1);
        assert_eq!(n.painted("Daymar")["world"], "desert");
        assert_eq!(n.fields_view("space:Stanton")["dabs"].as_array().unwrap().len(), 1);
        for f in ["painted.json", "fields.json"] {
            let kept = std::fs::read_to_string(dir.join(f)).unwrap();
            assert!(!kept.contains("Ann") && kept.len() > 20, "{f}: {kept}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn everyone_keeps_their_own_map_and_the_newest_word_counts() {
        let (mut me, mut ann) = (nav(T, 0.0), nav(T, 0.0));
        let give = |n: &mut Nav, by: &str, t: i64| -> Vec<SharedMap> {
            let mut m = n.share_map("Daymar", "Daymar", true, false, t).unwrap();
            m.iter_mut().for_each(|m| m.credit(by));
            read_list(&share::write_list(&[], &m, &[], &[])).unwrap().maps
        };
        let top = |n: &Nav| dabs(n).last().unwrap()[3].as_str().unwrap().to_owned();
        me.paint("Daymar", &json!([[0.1, 0.1, 0.01, "water"]]), T + 1_000).unwrap();
        ann.paint("Daymar", &json!([[0.1, 0.1, 0.012, "land"], [0.3, 0.3, 0.01, "water"]]), T + 2_000).unwrap();
        for m in give(&mut ann, "Ann", T + 3_000) {
            me.import_map(&m);
        }
        // Hers is newer; then mine is.
        assert!(top(&me) != "" && dabs(&me).iter().position(|d| d[3] == "land") > dabs(&me).iter().position(|d| d[0] == 0.1 && d[3] == "water"));
        me.paint("Daymar", &json!([[0.1, 0.1, 0.01, "water"]]), T + 4_000).unwrap();
        assert_eq!(top(&me), "water");
        // One by one, and passed on with both names.
        assert_eq!(me.explored_by("Daymar", "")["paint"]["dabs"].as_array().unwrap().len(), 2);
        assert_eq!(me.explored_by("Daymar", "Ann")["paint"]["dabs"].as_array().unwrap().len(), 2);
        let all = give(&mut me, "Me", T + 5_000);
        assert_eq!(all.iter().map(SharedMap::by).collect::<Vec<_>>(), ["Ann", "Me"]);
        // She rubs hers out: mine there stays.
        ann.paint("Daymar", &json!([[0.1, 0.1, 0.05, ""]]), T + 6_000).unwrap();
        ann.paint("Daymar", &json!([[0.1, 0.1, 0.001, "land"], [0.1, 0.1, 0.05, ""]]), T + 6_500).unwrap();
        if let Ok(m) = ann.share_map("Daymar", "Daymar", true, false, T + 7_000) {
            m.iter().for_each(|m| me.import_map(m));
        }
        assert_eq!(top(&me), "water");
        assert!(me.people() == ["A friend"] || me.people() == ["Ann"], "{:?}", me.people());
        let who = me.people().remove(0);
        me.forget_person(&who).unwrap();
        assert_eq!((dabs(&me).len(), me.people().len()), (2, 0));
        assert!(me.forget_person("Ann").is_err());
    }

    #[test]
    fn stays_on_its_ground_after_a_new_calibration_and_at_a_friend() {
        let mut n = nav(T, 0.0);
        let spot = n.saved.spins["Daymar"].to_system(Pos { x: 295e3 * 0.3f64.cos(), y: 295e3 * 0.3f64.sin(), z: 0.0 }, T + 60_000);
        n.paint("Daymar", &json!([[0.0, 0.3, 0.01, "forest"]]), T + 60_000).unwrap();
        let file = share::write_list(&[], &n.share_map("Daymar", "daymar", true, false, T + 90_000).unwrap(), &[], &[]);
        assert!(n.share_map("Daymar", "", true, false, T).is_err());
        // The friend calibrated an hour later, with longitude 0 somewhere else.
        let mut f = nav(T + 3_600_000, 1.3);
        let share::List { spots, bad, maps, .. } = read_list(&file).unwrap();
        assert_eq!((spots.len(), bad, maps.len(), maps[0].body.as_str()), (0, 0, 1, "Daymar"));
        f.import_map(&maps[0]);
        f.import_map(&maps[0]);
        let there = f.local(spot, T + 60_000, "Daymar").unwrap();
        let d = dabs(&f);
        assert_eq!(d.len(), 1);
        assert!((d[0][1].as_f64().unwrap() - there.y.atan2(there.x)).abs() < 1e-5, "{d:?}");
        // The friend's own newer paint lies on top, and theirs can be rubbed out there.
        f.paint("Daymar", &json!([[0.0, 0.0, 0.01, "sand"]]), T + 120_000).unwrap();
        assert_eq!(dabs(&f)[1][3], "sand");
        // Not calibrated there: it waits.
        let mut g = Nav::load(None);
        g.import_map(&maps[0]);
        assert_eq!((dabs(&g).len(), g.painted("Daymar")["waiting"].clone()), (0, json!(1)));
    }
}
