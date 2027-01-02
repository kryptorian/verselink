//! Exploring: places and ground appear on the map as the player gets to them, like in old games.
//!
//! * Places: when the ship comes out of quantum at a place the game names, the player's next
//!   `/showlocation` puts it on the map ("near", since the ship stops short of it). Taken at the place
//!   itself, where the game's location names say so, it is exact. The app has no list of places.
//! * Ground: around every position, and along the way flown over a calibrated planet since the last
//!   one (heading and speed), a piece of the map is uncovered. Kept in explored.json beside the spots.
//!
//! Everything stays on this PC. Shared spots carry only what the player typed for them (share.rs).
use std::collections::BTreeMap;

use super::*;

/// After a quantum jump the place counts for the next position if you're still about there.
const ARRIVED_MS: i64 = 10 * 60 * 1000;
const ARRIVED_M: f64 = 50_000.0;
/// A jump that ended with more of the way left than this was broken off.
const LEFT_SHARE: f64 = 0.03;
const LEFT_M: f64 = 5e6;
/// Faster than ships fly.
const JUMP_MS: f64 = 2_500.0;
/// The estimate of where you are is followed this long after a position; the next one puts right what was
/// measured meanwhile (`straighten`). After the first time the player hears that a new one would help.
const FOLLOW_MS: i64 = 90 * 60 * 1000;
const REMIND_MS: i64 = 20 * 60 * 1000;
const REMIND_M: f64 = 20_000.0;
/// The estimate may be this far off for the way flown, or so many metres; else something else happened.
const OFF_SHARE: f64 = 0.3;
const OFF_M: f64 = 3_000.0;
const GAP_MS: i64 = 15_000;
/// The game may be silent for this long while the ship flies on as before.
const BREAK_MS: i64 = 60_000;
/// Uncovered around you: on foot, and in a ship by its height.
const FOOT_M: f64 = 1_500.0;
const WIDEST_M: f64 = 50_000.0;
/// Pieces kept per planet or moon; the smallest go first.
const PIECES: usize = 3_000;
const SAVE_MS: i64 = 30_000;
/// Two positions further apart than this in one star system: you travelled between planets.
const LEG_M: f64 = 5e7;
const LEG_MS: i64 = 2 * 3600 * 1000;
const LEGS: usize = 150;

/// A round piece of uncovered ground. The position is kept as the game gave it, with its time, so a
/// better calibration later moves it along like the saved spots.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Piece(f64, f64, f64, i64, f64);

impl Piece {
    fn pos(&self) -> Pos {
        Pos { x: self.0, y: self.1, z: self.2 }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Known {
    #[serde(default)]
    ground: BTreeMap<String, Vec<Piece>>,
    /// Planets and moons the player has been at: star system, and about where they are in it.
    #[serde(default)]
    bodies: BTreeMap<String, (String, Pos)>,
    /// How high the ground is (heights.rs).
    #[serde(default)]
    heights: BTreeMap<String, Vec<heights::Reading>>,
    /// Heights measured from too high are out (clean_heights).
    #[serde(default)]
    cleaned: bool,
    /// Where the player's sea lies on the game's scale of heights: heights count from there.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    zero: BTreeMap<String, heights::Zero>,
    /// Areas whose ground is estimated between corners (areas.rs).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    areas: BTreeMap<String, Vec<areas::Area>>,
}

struct Arrived {
    name: String,
    /// Called after the mission: its text names no place.
    titled: bool,
    at_ms: i64,
    flown_m: f64,
}

/// Where the ship is over a planet, moved on from the last position.
struct Over {
    body: String,
    fix_ms: i64,
    lat: f64,
    lon: f64,
    r: f64,
    /// Metres since the last piece, and since the last height.
    moved: f64,
    measured: f64,
    /// Metres flown since that position, and when each piece and height was taken on the way.
    flown: f64,
    way: Vec<(i64, f64)>,
    reminded: bool,
}

#[derive(Default)]
pub(super) struct Explore {
    known: Known,
    /// The jump under way: where to, how far it was at most, how far is left.
    jump: Option<(String, f64, Option<f64>)>,
    /// That jump goes to a planet or moon itself.
    to_globe: bool,
    arrived: Option<Arrived>,
    pub(super) objective: Option<objective::Objective>,
    over: Option<Over>,
    /// The place above this planet got lost on the way: nothing goes on the map until the next position.
    /// With whether the player has heard of it.
    lost: Option<(String, bool)>,
    last_ms: i64,
    pub(super) speed: f64,
    /// Water spreading with the ship.
    pub(super) filling: Option<heights::Filling>,
    ship: String,
    /// What the last position put on the map: what to say.
    pub(super) news: Option<String>,
    /// Spots already asked a picture for, and the one the last position is about.
    pub(super) pictured: std::collections::BTreeSet<u64>,
    pub(super) bare: Option<(u64, String)>,
    /// Walking through a cave there (heights.rs).
    pub(super) inside: Option<String>,
    dirty: bool,
    saved_ms: i64,
}

/// What a frame led to.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    /// A place not on the map yet, the first time you get there.
    pub ask: Option<String>,
    /// A place on the map without a picture.
    pub bare: Option<(u64, String)>,
    /// More ground uncovered, or more water on it.
    pub uncovered: bool,
    /// Water that spread with the ship came to its end (heights.rs).
    pub say: Option<String>,
}

fn unit(p: Pos) -> (f64, f64, f64) {
    let l = p.len().max(1.0);
    (p.x / l, p.y / l, p.z / l)
}

impl Explore {
    pub(super) fn heights(&self, body: &str) -> &[heights::Reading] {
        self.known.heights.get(body).map_or(&[], Vec::as_slice)
    }
    /// Planets and moons with uncovered ground, and in how many pieces.
    pub(super) fn mapped_ground(&self) -> impl Iterator<Item = (&String, usize)> {
        self.known.ground.iter().map(|(b, l)| (b, l.len()))
    }
    pub(super) fn areas(&self, body: &str) -> &[areas::Area] {
        self.known.areas.get(body).map_or(&[], Vec::as_slice)
    }
    pub(super) fn areas_mut(&mut self, body: &str) -> &mut Vec<areas::Area> {
        self.known.areas.entry(body.to_owned()).or_default()
    }
    pub(super) fn all_heights(&self) -> impl Iterator<Item = (&String, &Vec<heights::Reading>)> {
        self.known.heights.iter()
    }
    /// Where the player is over a planet, moved on from the last position: its name, latitude, longitude, radius.
    pub(super) fn place(&self, now_ms: i64) -> Option<(&str, f64, f64, f64)> {
        self.over.as_ref().filter(|o| now_ms - o.fix_ms <= FOLLOW_MS).map(|o| (o.body.as_str(), o.lat, o.lon, o.r))
    }
    pub(super) fn zero(&self, body: &str) -> Option<&heights::Zero> {
        self.known.zero.get(body)
    }
    pub(super) fn set_zero(&mut self, body: &str, zero: Option<heights::Zero>) {
        self.dirty = true;
        match zero {
            Some(z) => { self.known.zero.insert(body.to_owned(), z); }
            None => { self.known.zero.remove(body); }
        }
    }
    pub(super) fn heights_mut(&mut self, body: &str) -> &mut Vec<heights::Reading> {
        self.dirty = true;
        self.known.heights.entry(body.to_owned()).or_default()
    }
}

impl Nav {
    pub(super) fn explore_changed(&mut self) {
        self.store_explored(self.explore.saved_ms);
    }

    pub(super) fn load_explored(&mut self) {
        let file = self.explored_path().and_then(|p| std::fs::read(p).ok());
        match file.and_then(|b| serde_json::from_slice(&b).ok()) {
            Some(k) => {
                self.explore.known = k;
                if !self.explore.known.cleaned {
                    self.clean_heights();
                }
            }
            // The first time: what the positions taken so far show.
            None => {
                for f in self.track.clone() {
                    self.uncover_at(&f, FOOT_M);
                }
            }
        }
        self.explore.known.cleaned = true;
    }

    fn explored_path(&self) -> Option<PathBuf> {
        self.path.as_ref().map(|p| p.with_file_name("explored.json"))
    }

    fn store_explored(&mut self, now_ms: i64) {
        (self.explore.dirty, self.explore.saved_ms) = (false, now_ms);
        if let (Some(p), Ok(b)) = (self.explored_path(), serde_json::to_vec(&self.explore.known)) {
            let _ = std::fs::write(p, b);
        }
    }

    /// The planets and moons you've been at.
    /// The planets and moons you have been to, with the map of space they are on and roughly where.
    pub(super) fn been_view(&self) -> Vec<Value> {
        self.explore.known.bodies.iter().map(|(n, (s, p))| json!({ "name": n, "space": space_in(s), "pos": p })).collect()
    }
    pub(super) fn explored_bodies(&self) -> Vec<String> {
        self.explore.known.bodies.keys().cloned().collect()
    }
    pub(super) fn know_body(&mut self, name: &str, system: &str, pos: Pos) {
        self.explore.known.bodies.insert(name.to_owned(), (system.to_owned(), pos));
        self.store_explored(0);
    }
    /// Takes one off that list: its star system and place. The ground stays, should it be one after all.
    pub(super) fn forget_body(&mut self, name: &str) -> Option<(String, Pos)> {
        let was = self.explore.known.bodies.remove(name)?;
        self.store_explored(0);
        Some(was)
    }

    fn uncover_at(&mut self, f: &Fix, r: f64) -> bool {
        let body = f.body_key().to_owned();
        if body.is_empty() || is_space(&body) {
            return false;
        }
        let system = system_of(&f.body, &f.path);
        if !body_local(f.pos) && is_system_name(system) && !self.explore.known.bodies.contains_key(&body) {
            self.explore.known.bodies.insert(body.clone(), (system.to_owned(), f.pos));
            self.explore.dirty = true;
        }
        self.uncover(&body, f.pos, f.at_ms, r)
    }

    /// Uncovers `r` metres around a position; false when that was clear already.
    fn uncover(&mut self, body: &str, pos: Pos, t: i64, r: f64) -> bool {
        let here = self.local(pos, t, body);
        let near = |p: &Piece| match (here, self.local(p.pos(), p.3, body)) {
            (Some(a), Some(b)) => a.sub(b).len(),
            (None, None) => pos.sub(p.pos()).len(),
            _ => f64::INFINITY,
        };
        if self.explore.known.ground.get(body).is_some_and(|l| l.iter().any(|p| p.4 >= r * 0.8 && near(p) < p.4 * 0.3)) {
            return false;
        }
        let list = self.explore.known.ground.entry(body.to_owned()).or_default();
        if list.len() >= PIECES {
            if let Some(i) = (0..list.len()).min_by(|&a, &b| list[a].4.total_cmp(&list[b].4)) {
                list.remove(i);
            }
        }
        list.push(Piece(pos.x.round(), pos.y.round(), pos.z.round(), t, r.round()));
        self.explore.dirty = true;
        true
    }

    /// Call with every frame of the real game: watches quantum jumps, and uncovers the ground below.
    pub fn explore_step(&mut self, frame: &Value, now_ms: i64) -> Step {
        let mut out = Step::default();
        let gap = now_ms - std::mem::replace(&mut self.explore.last_ms, now_ms);
        let dt = gap.clamp(0, 2_000) as f64 / 1000.0;
        if self.explore.dirty && now_ms - self.explore.saved_ms >= SAVE_MS {
            self.store_explored(now_ms);
        }
        let Some(ship) = frame.pointer("/vehicle/state") else {
            // On foot: the place you jumped to still counts. A ship that flies on without you doesn't.
            if self.explore.speed > 20.0 {
                self.explore.over = None;
            }
            self.explore.speed = 0.0;
            return out;
        };
        if let Some(n) = ship["name"].as_str().filter(|n| *n != self.explore.ship) {
            self.explore.ship = n.to_owned();
        }
        let ins = |k: &str| ship.pointer(&format!("/flight/instruments/{k}")).and_then(Value::as_f64);
        let v = ins("speed").unwrap_or(0.0).max(0.0);
        self.explore.speed = v;
        let qt = &ship["quantum_travel"];
        if qt["state"] == "QUANTUM_TRAVEL_STATE_TRAVELING" {
            (self.explore.arrived, self.explore.over, self.explore.objective, self.explore.lost) = (None, None, None, None);
            let left = qt["remaining_distance_m"].as_f64();
            let name = qt.pointer("/destination/display_name").and_then(Value::as_str).unwrap_or("").trim();
            let j = self.explore.jump.get_or_insert_with(|| (String::new(), 0.0, None));
            // A planet's own marker is no place.
            let globe = qt.pointer("/destination/id").and_then(Value::as_str).is_some_and(body_id);
            if !name.is_empty() && !globe {
                j.0 = name.to_owned();
            }
            self.explore.to_globe = globe;
            if left.is_some() {
                (j.1, j.2) = (j.1.max(left.unwrap_or(0.0)), left);
            }
            return out;
        }
        if let Some((name, all, left)) = self.explore.jump.take() {
            let there = left.is_none_or(|l| l <= (all * LEFT_SHARE).max(LEFT_M));
            // A mission's marker often has no name: the mission says what is there.
            let blank = !self.explore.to_globe && mission::unnamed(&name);
            let (name, titled) = if blank { self.mission_place().unwrap_or_default() } else { (name, false) };
            if there && gap <= GAP_MS && (titled || self.is_place(&name)) {
                let known = self.saved.found_asked.contains(&name) && !titled;
                if !self.saved.found_off && !self.mapped(&name) && !known && self.saved.bookmarks.len() < MAX_BOOKMARKS {
                    if !titled {
                        self.saved.found_asked.push(name.clone());
                        self.store();
                    }
                    out.ask = Some(name.clone());
                }
                // What the mission sends you to, by its own marker or by the place in its text.
                let sent = blank || self.tracked().is_some_and(|(t, o)| self.place_in(o, t).as_deref() == Some(name.as_str()));
                let kind = if sent { self.at_objective(now_ms) } else { None };
                if titled && out.ask.is_some() {
                    out.ask = kind;
                }
                if !titled {
                    out.bare = self.bare_spot(&name);
                }
                self.explore.arrived = Some(Arrived { name, titled, at_ms: now_ms, flown_m: 0.0 });
            }
            return out;
        }
        if v > JUMP_MS {
            (self.explore.arrived, self.explore.over) = (None, None);
            return out;
        }
        self.leave_objective(v * dt, now_ms);
        if let Some(a) = &mut self.explore.arrived {
            a.flown_m += v * dt;
            if a.flown_m > ARRIVED_M || now_ms - a.at_ms > ARRIVED_MS {
                self.explore.arrived = None;
            }
        }
        (out.uncovered, out.say) = self.follow(frame, v, gap, now_ms);
        out
    }

    /// Which way the ship points, degrees from north on our map.
    pub fn ship_way(&self, frame: Option<&Value>) -> Option<f64> {
        let h = frame?.pointer("/vehicle/state/flight/instruments/heading").and_then(Value::as_f64)?;
        let own = h - if self.saved.compass_turn { 180.0 } else { 0.0 };
        Some(if self.saved.compass_mirror == Some(true) { 360.0 - own } else { own })
    }

    /// In a quantum jump, or as fast as one.
    pub(super) fn jumping(&self) -> bool {
        self.explore.jump.is_some() || self.explore.speed > JUMP_MS
    }
    /// The place a jump ended at with this very frame.
    pub(super) fn arrived_at(&self, now_ms: i64) -> Option<String> {
        self.explore.arrived.as_ref().filter(|a| a.at_ms == now_ms && !a.titled).map(|a| a.name.clone())
    }
    /// An objective done says that you're at its place: the next position puts it on the map.
    pub(super) fn mission_took_you(&mut self, name: &str, now_ms: i64) {
        if self.explore.arrived.is_none() && !self.jumping() {
            self.explore.arrived = Some(Arrived { name: name.to_owned(), titled: false, at_ms: now_ms, flown_m: 0.0 });
        }
    }
    /// Where you are over a planet, moved on from your last position: its name and the place there now.
    pub(super) fn over_now(&self, now_ms: i64) -> Option<(String, Option<Pos>)> {
        let o = self.explore.over.as_ref()?;
        let l = Pos { x: o.r * o.lat.cos() * o.lon.cos(), y: o.r * o.lat.cos() * o.lon.sin(), z: o.r * o.lat.sin() };
        Some((o.body.clone(), Some(self.saved.spins.get(&o.body).map_or(l, |s| s.to_system(l, now_ms)))))
    }

    /// Where the ship is over a planet, for the live terrain: { known, calibrated, fix_ms, ground, marks }, with the
    /// heights measured before `before` as metres right (compass 90) and up (compass 0) of the ship;
    /// marks: the same with their radius, kind ("water", "land", "shore", "" for wiped), the way to the water and how high the water stands.
    pub fn around(&self, frame: Option<&Value>, before: i64, now_ms: i64) -> Value {
        const FAR_M: f64 = 25_000.0;
        use std::f64::consts::PI;
        let here = body(frame);
        let calibrated = self.saved.spins.contains_key(&here);
        let Some(o) = self.explore.over.as_ref().filter(|o| here.is_empty() || o.body == here).filter(|o| now_ms - o.fix_ms <= FOLLOW_MS) else {
            return json!({ "known": false, "calibrated": calibrated, "ground": [], "zero": self.zero(&here), "body": here, "world": self.marked(&here, 1.0).1, "way": self.target_on(&here).map(|(b, _)| json!({ "name": b.name })) });
        };
        // The game's compass may count differently from ours: turned to its way.
        let (e, n) = match (self.saved.compass_turn, self.saved.compass_mirror == Some(true)) { (false, false) => (1.0, 1.0), (true, false) => (-1.0, -1.0), (false, true) => (-1.0, 1.0), (true, true) => (1.0, -1.0) };
        let flat = |lat: f64, lon: f64| {
            let d = (lon - o.lon + PI).rem_euclid(2.0 * PI) - PI;
            (d * o.lat.cos() * o.r, (lat - o.lat) * o.r)
        };
        let ground: Vec<[f64; 3]> = self.ground_before(&o.body, before).into_iter().filter_map(|(lat, lon, h)| {
            let (x, y) = flat(lat, lon);
            (x.hypot(y) < FAR_M).then(|| [(x * e).round(), (y * n).round(), h.round()])
        }).collect();
        let (marks, world) = self.marked(&o.body, o.r);
        // Only those near the ship: their water level takes a look at the heights in them.
        let marks: Vec<_> = marks.into_iter().filter(|m| { let (x, y) = flat(m.0, m.1); x.hypot(y) - m.2 * o.r < FAR_M }).collect();
        let levels = self.water_levels(&o.body, &marks);
        let marks: Vec<Value> = marks.into_iter().zip(levels).map(|((lat, lon, r, kind, _), level)| {
            let ((x, y), r) = (flat(lat, lon), r * o.r);
            let way = super::paint::shore(&kind).map(f64::to_radians);
            let (ux, uy) = way.map_or((0.0, 0.0), |b| (b.sin() * e, b.cos() * n));
            json!([(x * e).round(), (y * n).round(), r.round(), if way.is_some() { "shore" } else { &kind }, ux, uy, level.map(f64::round)])
        }).collect();
        // The waypoint, as far and in the direction it lies over the ground.
        let way = self.target_on(&o.body).map(|(b, at)| {
            let (lat, d) = ((at.z / at.len().max(1.0)).clamp(-1.0, 1.0).asin(), at.y.atan2(at.x) - o.lon);
            let (east, north) = (lat.cos() * d.sin(), o.lat.cos() * lat.sin() - o.lat.sin() * lat.cos() * d.cos());
            let far = east.hypot(north).atan2(o.lat.sin() * lat.sin() + o.lat.cos() * lat.cos() * d.cos()) * o.r;
            let k = far / east.hypot(north).max(1e-12);
            json!({ "name": b.name, "e": (east * k * e).round(), "n": (north * k * n).round() })
        });
        json!({ "known": true, "calibrated": true, "way": way, "fix_ms": o.fix_ms, "ground": ground, "zero": self.zero(&o.body), "body": o.body, "world": world, "marks": marks })
    }

    /// The waypoint if it is a spot on this planet, and where it is on it.
    fn target_on(&self, body: &str) -> Option<(&Bookmark, Pos)> {
        let b = self.saved.bookmarks.iter().find(|b| Some(b.id) == self.saved.target && b.body_key() == body)?;
        Some((b, self.local(b.pos, b.saved_ms, body)?))
    }

    /// Moves the place above the planet on, and uncovers a piece whenever it has moved enough.
    fn follow(&mut self, frame: &Value, v: f64, gap: i64, now_ms: i64) -> (bool, Option<String>) {
        let ins = |k: &str| frame.pointer(&format!("/vehicle/state/flight/instruments/{k}")).and_then(Value::as_f64);
        let here = body(Some(frame));
        let Some(mut o) = self.explore.over.take() else {
            let say = match &mut self.explore.lost {
                Some((b, said)) if !*said && v > 20.0 && *b == here && ins("altitude").is_some() => {
                    *said = true;
                    Some("Mapping is paused, because I no longer know where you are. Type /showlocation and it goes on.".to_owned())
                }
                _ => None,
            };
            return (false, say);
        };
        let (Some(h), Some(alt)) = (ins("heading"), ins("altitude")) else {
            // Ships that are off give no numbers; one that left the planet gives no altitude.
            if v < 20.0 {
                self.explore.over = Some(o);
            }
            return (false, None);
        };
        if !here.is_empty() && here != o.body {
            return (false, None);
        }
        if gap > BREAK_MS || now_ms - o.fix_ms > FOLLOW_MS {
            // Said once it flies: a parked ship misses nothing.
            self.explore.lost = Some((o.body, false));
            self.explore.filling = None;
            return (true, None);
        }
        let up = ins("vertical_speed_indicator").unwrap_or(0.0);
        let d = if still::parked(frame, v) { 0.0 } else { (v * v - up * up).max(0.0).sqrt() } * gap.max(0) as f64 / 1000.0;
        // The game's compass may count differently from ours: turn its number back.
        let own = h - if self.saved.compass_turn { 180.0 } else { 0.0 };
        let a = if self.saved.compass_mirror == Some(true) { 360.0 - own } else { own }.to_radians();
        o.lat = (o.lat + d * a.cos() / o.r).clamp(-1.55, 1.55);
        o.lon += d * a.sin() / (o.r * o.lat.cos());
        o.moved += d;
        o.measured += d;
        o.flown += d;
        let r = sight(Some(alt));
        let (mut new, mut say) = (false, None);
        // Low over the ground its height is measured more often: the way to map hills fast.
        let (piece, height) = (o.moved >= r * 0.35, o.measured >= heights::every(ins("radar_altitude")));
        if piece || height {
            o.way.push((now_ms, o.flown));
            let l = Pos { x: o.r * o.lat.cos() * o.lon.cos(), y: o.r * o.lat.cos() * o.lon.sin(), z: o.r * o.lat.sin() };
            let spin = self.saved.spins.get(&o.body).copied();
            let pos = spin.map_or(l, |s| s.to_system(l, now_ms));
            if piece {
                o.moved = 0.0;
                new = self.uncover(&o.body, pos, now_ms, r);
            }
            if height {
                o.measured = 0.0;
                self.height_below(&o.body, frame, pos, now_ms);
                // Over ground that is clear already the page still hears of new hills now and then.
                new |= piece;
                let (more, end) = self.fill_on(&o.body, l, frame, now_ms);
                (new, say) = (new | more, end);
            }
        }
        if say.is_none() && !o.reminded && now_ms - o.fix_ms > REMIND_MS && o.flown > REMIND_M {
            o.reminded = true;
            say = Some("I'm still mapping. Your last position is 20 minutes old: type /showlocation now and then to keep the map exact.".into());
        }
        self.explore.over = Some(o);
        (new, say)
    }

    /// A new position says how far the estimate was off: what went on the map on the way moves to where it
    /// belongs, the more the later it was taken.
    fn straighten(&mut self, f: &Fix) {
        let Some(o) = self.explore.over.take().filter(|o| o.body == f.body_key() && !o.way.is_empty() && f.at_ms - o.fix_ms <= FOLLOW_MS) else { return };
        let Some(l) = self.local(f.pos, f.at_ms, &o.body) else { return };
        let (lat, lon) = heights::ll(l);
        let (dlat, dlon) = (lat - o.lat, (lon - o.lon + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI);
        let off = (dlat * o.r).hypot(dlon * o.lat.cos() * o.r);
        if off < 30.0 || off > (o.flown * OFF_SHARE).max(OFF_M) || o.flown < 1.0 {
            return;
        }
        let spin = self.saved.spins.get(&o.body).copied();
        let put = |p: Pos, t: i64| {
            let k = o.way[o.way.binary_search_by_key(&t, |w| w.0).ok()?].1 / o.flown;
            let at = spin.map_or(p, |s| s.to_body(p, t));
            let ((a, b), r) = (heights::ll(at), at.len());
            let (a, b) = (a + dlat * k, b + dlon * k);
            let at = Pos { x: r * a.cos() * b.cos(), y: r * a.cos() * b.sin(), z: r * a.sin() };
            Some(spin.map_or(at, |s| s.to_system(at, t)))
        };
        for r in self.explore.known.heights.get_mut(&o.body).into_iter().flatten().filter(|r| r.on_the_way()) {
            if let Some(p) = put(r.pos, r.t) {
                r.pos = p;
            }
        }
        for p in self.explore.known.ground.get_mut(&o.body).into_iter().flatten() {
            if let Some(n) = put(p.pos(), p.3) {
                (p.0, p.1, p.2) = (n.x.round(), n.y.round(), n.z.round());
            }
        }
        self.explore.dirty = true;
    }

    /// Call with the frame a new position was taken with, after `after_fix`.
    pub fn explore_fix(&mut self, frame: Option<&Value>) {
        (self.explore.news, self.explore.bare) = (None, None);
        let Some(f) = self.fixes.last().cloned() else { return };
        let ins = |k: &str| frame.and_then(|f| f.pointer(&format!("/vehicle/state/flight/instruments/{k}"))).and_then(Value::as_f64);
        if self.calib.is_none() {
            self.straighten(&f);
        }
        self.explore.lost = None;
        let place = self.place_here(frame);
        // Some stations stand alone in the names, where a planet would be: nothing to uncover there.
        if place.as_deref() != Some(f.body_key()) {
            self.uncover_at(&f, sight(ins("altitude")));
        }
        let flying = self.explore.speed > 20.0;
        let cave = self.calib.is_none().then(|| self.height_fix(&f, frame, flying)).flatten();
        // Followed only where a position can be worked out both ways, by the planet's own name.
        self.explore.over = self.local(f.pos, f.at_ms, f.body_key()).filter(|_| body_local(f.pos) || self.saved.spins.contains_key(f.body_key())).map(|l| {
            let r = l.len();
            Over { body: f.body_key().to_owned(), fix_ms: f.at_ms, lat: (l.z / r).asin(), lon: l.y.atan2(l.x), r, moved: 0.0, measured: 0.0, flown: 0.0, way: Vec::new(), reminded: false }
        });
        self.store_explored(f.at_ms);
        if self.calib.is_none() {
            let at = f.at_ms;
            let own = !self.saved.found_off && self.find_place(f, place, ins("altitude"));
            self.objective_fix(own, frame, at);
        }
        if let Some(c) = cave {
            self.explore.news = Some(self.explore.news.take().map_or(c.clone(), |n| format!("{n} {c}")));
        }
    }

    /// Whether this position belongs to a place with a name of its own (a mission's objective: objective.rs).
    fn find_place(&mut self, mut f: Fix, at: Option<String>, alt: Option<f64>) -> bool {
        let near = self.explore.arrived.take_if(|a| f.at_ms - a.at_ms <= ARRIVED_MS);
        let exact = at.is_some();
        let Some(name) = at.or(near.filter(|a| !a.titled).map(|a| a.name)) else { return false };
        let system = system_of(&f.body, &f.path).to_owned();
        if f.body == name {
            (f.body, f.surface) = (space_in(&system), false);
        }
        if let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.is_named(&name) && (b.system().is_empty() || system.is_empty() || b.system() == system)) {
            // Now you're really there: that position is better than the one from the jump.
            if exact && b.near {
                (b.pos, b.saved_ms, b.body, b.path, b.surface, b.near, b.flown) = (f.pos, f.at_ms, f.body.clone(), f.path.clone(), f.surface, false, false);
                self.explore.news = Some(format!("{name} is now exact on your map."));
                self.store();
            }
            self.explore.bare = self.bare_spot(&name);
            return true;
        }
        if self.saved.found_hidden.contains(&name) || self.saved.bookmarks.len() >= MAX_BOOKMARKS {
            return true;
        }
        // In space or high over a planet it's a station (the player can change the type).
        let high = is_space(&f.body) || alt.is_some_and(|a| a > self.high_over(&f.body));
        self.saved.next_id += 1;
        self.saved.bookmarks.push(Bookmark {
            id: self.saved.next_id, name: clean_name(&name).unwrap_or_else(|| "Place".into()), pos: f.pos, place: name.clone(), surface: f.surface, saved_ms: f.at_ms,
            kind: if high { "station".into() } else { default_kind() }, ore: String::new(), body: f.body.clone(), path: f.path.clone(), qt: (!exact).then_some(true), note: String::new(), shot: String::new(),
            found: name.clone(), near: !exact, area: 0.0, pin: false, look: Default::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new(),
        });
        self.explore.news = Some(if exact { format!("New on your map: {name}.") } else { format!("New on your map: {name}, about here.") });
        self.explore.bare = Some((self.saved.next_id, name.clone()));
        self.explore.pictured.insert(self.saved.next_id);
        self.store();
        true
    }

    /// The place you're at by the game's location names: not the planet, the star system or your ship.
    /// Straight after the star system comes a planet, unless you've set a quantum course to it as a place.
    pub(super) fn place_here(&self, frame: Option<&Value>) -> Option<String> {
        let h = frame?.pointer("/actor/state/location/hierarchy")?.as_array()?;
        let last = h.last()?;
        let (name, id) = (last["display_name"].as_str()?.trim(), last["id"].as_str().unwrap_or(""));
        let i = id.to_ascii_lowercase();
        let ship = &self.explore.ship;
        let mine = !ship.is_empty() && (name.contains(ship.as_str()) || ship.contains(name));
        let planet = body_id(id) || (body(frame) == name && self.is_body(name, false));
        (h.len() > 1 && !planet && !i.ends_with("star") && !i.contains("solarsystem") && !mine && self.is_place(name)).then(|| name.to_owned())
    }

    /// Not a planet, moon or star system, nor one of the numbered points around a planet.
    pub(super) fn is_place(&self, name: &str) -> bool {
        if let Some(k) = self.saved.kinds.get(name) {
            return !bodies::is_globe(k);
        }
        let known = JUMP_ALT_M.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) || self.saved.spins.contains_key(name) || self.explore.known.bodies.contains_key(name);
        // "Nyx", "Nyx System", "Nyx II"
        let system = name.split_once(' ').map_or(is_system_name(name), |(a, b)| is_system_name(a) && (b == "System" || b.chars().all(|c| "IVX".contains(c))));
        !name.is_empty() && !known && !system && !name.starts_with("OM-")
    }

    /// On the map already, or taken off it by the player.
    fn mapped(&self, name: &str) -> bool {
        self.saved.found_hidden.iter().any(|h| h == name) || self.saved.bookmarks.iter().any(|b| b.is_named(name))
    }

    /// Places you set a quantum course to that aren't on the map yet, newest first.
    pub(super) fn heard_of(&self) -> Vec<Value> {
        self.saved.qt_seen.iter().rev().filter(|n| self.is_place(n) && !self.mapped(n)).take(50).map(|n| json!({ "name": n, "body": self.saved.qt_places.get(n) })).collect()
    }

    pub fn set_found(&mut self, on: bool) {
        self.saved.found_off = !on;
        self.store();
    }

    /// Places taken off the map come back at the next visit.
    pub fn unhide_found(&mut self) {
        self.saved.found_hidden.clear();
        self.store();
    }

    /// Covers a planet's map again.
    pub fn cover(&mut self, body: &str) {
        self.explore.known.ground.remove(body);
        self.explore.known.heights.remove(body);
        self.explore.known.zero.remove(body);
        self.store_explored(0);
    }

    /// Forgets the ground uncovered in this time (None: all of it).
    pub(super) fn cover_span(&mut self, span: Option<(i64, i64)>) {
        match span {
            Some((a, z)) => self.explore.known.ground.values_mut().for_each(|l| l.retain(|p| p.3 < a || p.3 > z)),
            None => self.explore.known.ground.clear(),
        }
        self.explore.known.heights.values_mut().for_each(|l| l.retain(|r| span.is_some_and(|(a, z)| r.t < a || r.t > z)));
        self.explore.known.ground.retain(|_, l| !l.is_empty());
        self.store_explored(0);
    }

    pub(super) fn not_explored(&mut self, body: &str) {
        self.explore.known.bodies.remove(body);
        self.cover(body);
    }

    /// For the map: the ground uncovered on `body` as [lat, lon, size in radians, height above the
    /// centre], or on the map of space the planets seen and the ways travelled between them.
    /// One person's map: the player's own ("") or a friend's.
    pub fn explored_by(&self, body: &str, who: &str) -> Value {
        let mut v = self.only(who).explored(body);
        v["bodies"] = json!(self.been_view());
        v
    }

    fn only(&self, who: &str) -> Nav {
        let mut n = Nav::load(None);
        n.saved.spins = self.saved.spins.clone();
        (n.paint, n.fields) = (self.painted_by(who), self.fields_by(who));
        n.saved.bookmarks = self.saved.bookmarks.iter().filter(|b| b.by == who || b.also.iter().any(|a| a.0 == who)).map(|b| Bookmark { by: who.to_owned(), also: Vec::new(), ..b.clone() }).collect();
        if who.is_empty() {
            n.explore.known = self.explore.known.clone();
            n.track = self.track.clone();
        }
        n
    }

    /// The ground the player uncovered, where it is on the planet, and how far around.
    pub(super) fn own_ground(&self, body: &str) -> Vec<(Pos, f64)> {
        self.explore.known.ground.get(body).into_iter().flatten().filter_map(|p| Some((self.local(p.pos(), p.3, body)?, p.4))).collect()
    }

    pub fn explored(&self, body: &str) -> Value {
        let bodies = self.been_view();
        if is_space(body) {
            let legs: Vec<[Pos; 2]> = self
                .track
                .windows(2)
                .filter(|w| w.iter().all(|f| !body_local(f.pos) && space_in(system_of(&f.body, &f.path)) == body))
                .filter(|w| w[1].at_ms - w[0].at_ms <= LEG_MS && w[1].pos.sub(w[0].pos).len() >= LEG_M)
                .map(|w| [w[0].pos, w[1].pos])
                .collect();
            return json!({ "body": body, "bodies": bodies, "legs": legs[legs.len().saturating_sub(LEGS)..], "ground": [], "paint": self.fields_view(body) });
        }
        let all = self.explore.known.ground.get(body).map(Vec::as_slice).unwrap_or_default();
        let seen: Vec<(Pos, f64)> = all.iter().filter_map(|p| Some((self.local(p.pos(), p.3, body)?, p.4))).collect();
        let ground: Vec<[f64; 3]> = seen.iter().map(|(l, r)| [(l.z / l.len()).asin(), l.y.atan2(l.x), r / l.len()]).collect();
        json!({ "body": body, "bodies": bodies, "legs": [], "ground": ground, "share": share(&seen), "waiting": all.len() - seen.len(), "paused": self.explore.lost.as_ref().is_some_and(|l| l.0 == body), "paint": self.painted(body), "heights": self.heights_view(body) })
    }
}

/// How far around you the map clears: by the height above the planet, on foot or landed a little.
fn sight(alt: Option<f64>) -> f64 {
    alt.map_or(FOOT_M, |a| (a * 4.0).clamp(FOOT_M, WIDEST_M))
}

/// The part of the planet uncovered (0-1): counted at points spread evenly over it.
fn share(seen: &[(Pos, f64)]) -> f64 {
    const N: usize = 4_000;
    if seen.is_empty() {
        return 0.0;
    }
    let caps: Vec<((f64, f64, f64), f64)> = seen.iter().map(|(l, r)| (unit(*l), (r / l.len()).min(1.5).cos())).collect();
    let hit = (0..N)
        .filter(|&i| {
            let z = 1.0 - (2 * i + 1) as f64 / N as f64;
            let (s, a) = ((1.0 - z * z).sqrt(), i as f64 * 2.399_963_229_728_653);
            let (x, y) = (s * a.cos(), s * a.sin());
            caps.iter().any(|((cx, cy, cz), c)| cx * x + cy * y + cz * z >= *c)
        })
        .count();
    // One piece alone can fall between the points.
    let one = caps.iter().map(|(_, c)| (1.0 - c) / 2.0).fold(0.0, f64::max);
    (hit as f64 / N as f64).max(one)
}

impl Bookmark {
    pub(super) fn is_named(&self, name: &str) -> bool {
        [&self.found, &self.place, &self.name].into_iter().any(|n| n.eq_ignore_ascii_case(name))
    }
    pub(super) fn system(&self) -> &str {
        system_of(&self.body, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(names: &[(&str, &str)], ship: Option<Value>) -> Value {
        let h: Vec<Value> = names.iter().map(|(n, i)| json!({ "display_name": n, "id": i })).collect();
        let mut f = json!({ "actor": { "state": { "location": { "hierarchy": h } } } });
        if let Some(s) = ship {
            f["vehicle"] = json!({ "state": s });
        }
        f
    }
    fn jump(to: &str, left: f64) -> Value {
        json!({ "name": "Cutlass Black", "quantum_travel": { "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "destination": { "display_name": to }, "remaining_distance_m": left } })
    }
    fn fly(speed: f64, heading: f64, alt: Option<f64>) -> Value {
        json!({ "name": "Cutlass Black", "quantum_travel": { "state": "QUANTUM_TRAVEL_STATE_IDLE" }, "flight": { "instruments": { "speed": speed, "heading": heading, "altitude": alt } } })
    }
    const SYS: (&str, &str) = ("Stanton", "StantonSolarSystem");
    const MOON: (&str, &str) = ("Daymar", "Stanton2b");

    /// A position typed in the game, as the server takes it.
    fn typed(n: &mut Nav, p: Pos, f: &Value, t: i64) {
        let (b, s) = (n.body_at(p, Some(f)), near_body(Some(f)));
        n.fix(p, "", &b, s, t).path = path(Some(f));
        n.after_fix();
        n.explore_fix(Some(f));
    }

    #[test]
    fn a_jump_and_a_position_put_a_place_on_the_map() {
        let mut n = Nav::load(None);
        let there = |s| frame(&[SYS], Some(s));
        n.observe(&there(jump("Everus Harbor", 5e9)), 500);
        for i in 0..5 {
            n.explore_step(&there(jump("Everus Harbor", 4e9 - 1e9 * f64::from(i))), 1_000 + 500 * i64::from(i));
        }
        assert_eq!(n.explore_step(&there(fly(100.0, 0.0, None)), 3_500).ask.as_deref(), Some("Everus Harbor"));
        let (a, b) = (Pos { x: 12e9, y: 1e9, z: 5e3 }, Pos { x: 12e9 + 9e3, y: 1e9, z: 5e3 });
        typed(&mut n, a, &there(fly(100.0, 0.0, None)), 20_000);
        let s = n.saved.bookmarks[0].clone();
        assert_eq!((s.name.as_str(), s.near, s.qt, s.body.as_str()), ("Everus Harbor", true, Some(true), "Space (Stanton)"));
        assert_eq!(s.kind, "station");
        assert!(n.fix_words().unwrap().contains("New on your map"));
        // The next position isn't a place, and once at the station it's exact.
        typed(&mut n, Pos { x: 12e9 + 1e3, ..a }, &there(fly(100.0, 0.0, None)), 30_000);
        assert_eq!((n.saved.bookmarks.len(), n.fix_words()), (1, None));
        typed(&mut n, b, &frame(&[SYS, ("Everus Harbor", "RR_HUR_LEO")], None), 60_000);
        assert!(!n.saved.bookmarks[0].near && n.saved.bookmarks[0].pos == b && n.saved.bookmarks.len() == 1);
        // Deleted: it stays off, also when you come by again.
        n.delete(s.id);
        typed(&mut n, a, &frame(&[SYS, ("Everus Harbor", "RR_HUR_LEO")], None), 90_000);
        assert!(n.saved.bookmarks.is_empty());
        n.unhide_found();
        typed(&mut n, b, &frame(&[SYS, ("Everus Harbor", "RR_HUR_LEO")], None), 95_000);
        assert_eq!(n.saved.bookmarks.len(), 1);
    }

    #[test]
    fn a_mission_names_the_place_it_sends_you_to() {
        let mut n = Nav::load(None);
        let there = |s: Value, title: &str, objective: &str, done: u32| {
            let mut f = frame(&[SYS], Some(s));
            f["actor"]["state"]["tracked_contract"] = json!({ "details": { "contract_id": title, "title": title, "current_objective": { "text": objective }, "objectives_completed": done, "objectives_total": 3 } });
            f
        };
        let go = |n: &mut Nav, t: i64, to: &str, title: &str, objective: &str| {
            for (i, left) in [4e9, 2e9, 0.0].into_iter().enumerate() {
                let f = there(jump(to, left), title, objective, 0);
                n.explore_step(&f, t + 500 * i as i64);
                n.witness(&f, t + 500 * i as i64);
            }
            let f = there(fly(100.0, 0.0, None), title, objective, 0);
            let s = n.explore_step(&f, t + 1_500);
            n.witness(&f, t + 1_500);
            (s, f)
        };
        let p = |i: f64| Pos { x: 12e9 + i * 1e6, y: 1e9, z: 5e3 };
        // The marker has no name; the objective has.
        let (s, f) = go(&mut n, 1_000, "", "Haul", "Deliver 0/8 boxes to Kudre Ore");
        assert_eq!((s.ask.as_deref(), s.bare), (Some("Kudre Ore"), None));
        typed(&mut n, p(0.0), &f, 5_000);
        assert_eq!((n.saved.bookmarks[0].name.as_str(), n.saved.bookmarks[0].near), ("Kudre Ore", true));
        assert_eq!(n.take_bare(), Some((1, "Kudre Ore".into())));
        // Finished there: it counts for the place. The same picture isn't asked for again.
        n.witness(&there(fly(10.0, 0.0, None), "Haul", "Deliver 0/8 boxes to Kudre Ore", 3), 6_000);
        assert_eq!(n.deeds_view()[0]["missions"], json!([["Haul", 1]]));
        let (s, _) = go(&mut n, 100_000, "Kudre Ore", "Haul", "Deliver 0/8 boxes to Kudre Ore");
        assert_eq!((s.ask, s.bare), (None, None));
        // No place in the text: the type of objective, another number for another place.
        for (i, name) in [(5.0, "Combat objective"), (9.0, "Combat objective 2")] {
            let t = 1_000_000 * i as i64;
            let (s, f) = go(&mut n, t, "Mission Objective", "Clear the wreck", "Eliminate hostiles 0/5");
            assert_eq!(s.ask.as_deref(), (i == 5.0).then_some("Combat objective"));
            typed(&mut n, p(i), &f, t + 5_000);
            let b = n.saved.bookmarks.last().unwrap();
            assert_eq!((b.name.as_str(), b.kind.as_str(), b.note.as_str(), b.near), (name, "mission", "Mission: Clear the wreck", true));
        }
        let (_, f) = go(&mut n, 20_000_000, "", "Clear the wreck", "Eliminate hostiles 0/5");
        typed(&mut n, Pos { x: p(9.0).x + 500.0, ..p(9.0) }, &f, 20_005_000);
        assert_eq!(n.saved.bookmarks.len(), 3);
        // A planet's marker, and no mission: nothing.
        let mut f = there(jump("Hurston", 0.0), "Clear the wreck", "", 0);
        f["vehicle"]["state"]["quantum_travel"]["destination"]["id"] = json!("OOC_Stanton_1_Hurston");
        n.explore_step(&f, 30_000_000);
        assert_eq!(n.explore_step(&there(fly(9.0, 0.0, None), "Clear the wreck", "", 0), 30_000_500).ask, None);
        // An objective done at a place you flew to yourself.
        n.explore.arrived = None;
        n.witness(&there(fly(9.0, 0.0, None), "Bunker", "Go to Shubin SAL-2", 0), 40_000_000);
        let f = there(fly(9.0, 0.0, None), "Bunker", "Clear it", 1);
        n.witness(&f, 40_001_000);
        typed(&mut n, p(30.0), &f, 40_002_000);
        assert_eq!(n.saved.bookmarks.last().unwrap().name, "Shubin SAL-2");
        assert_eq!(n.deeds_view()[3]["objectives"], 1);
    }

    #[test]
    fn low_flight_measures_the_ground_often() {
        let mut n = Nav::load(None);
        let spin = Spin { cx: 1e10, cy: 5e9, omega: 1e-4, t_ref_ms: 0, at_ms: 0, r_m: 295_000.0, span_s: 0.0 };
        n.saved.spins.insert("Daymar".into(), spin);
        // 250 m/s for 100 s: 25 km, first low and then high over the same way.
        let mut count = |up: f64, mut t: i64| {
            let mut f = fly(250.0, 90.0, Some(1_000.0 + up));
            f["flight"]["instruments"]["radar_altitude"] = json!(up);
            let f = frame(&[SYS, MOON], Some(f));
            let before = n.heights_view("Daymar")["ground"].as_array().map_or(0, Vec::len);
            n.explore_step(&f, t);
            typed(&mut n, spin.to_system(Pos { x: 0.0, y: if up > 1e3 { 296e3 } else { -296e3 }, z: 0.0 }, t), &f, t);
            for _ in 0..1_000 {
                t += 100;
                n.explore_step(&f, t);
            }
            n.heights_view("Daymar")["ground"].as_array().unwrap().len() - before
        };
        let (low, high) = (count(300.0, 1_000_000), count(2_500.0, 9_000_000));
        assert!((80..=102).contains(&low) && (17..=22).contains(&high), "{low} low, {high} high");
        // Around the ship: the way it came lies behind it, to the west; only what was there before.
        let (f, now) = (frame(&[SYS, MOON], Some(fly(250.0, 90.0, Some(5_000.0)))), 9_100_000);
        let v = n.around(Some(&f), i64::MAX, now);
        let g = v["ground"].as_array().unwrap();
        assert!(v["known"] == true && (15..=25).contains(&g.len()) && g.iter().all(|p| p[0].as_f64().unwrap() <= 1.0 && p[1].as_f64().unwrap().abs() < 50.0), "{v}");
        n.saved.compass_turn = true;
        assert!(n.around(Some(&f), i64::MAX, now)["ground"][0][0].as_f64().unwrap() > 0.0);
        assert_eq!(n.around(Some(&f), 1, now)["ground"], json!([]));
        // A beach right at the ship, the water in the east: near it, the edge as far as painted, and the way there.
        // The compass is turned round here: both go with it.
        let (name, lat, lon, r) = { let o = n.explore.over.as_ref().unwrap(); (o.body.clone(), o.lat, o.lon, o.r) };
        n.paint(&name, &json!([[lat, lon + 0.001, 0.005, "shore90"], [lat, lon, 0.002, "water"], [lat, lon + 1.5, 0.001, "water"]]), now).unwrap();
        let v = n.around(Some(&f), i64::MAX, now);
        let m = v["marks"].as_array().unwrap();
        assert_eq!((m.len(), m[0][3].clone(), m[1][3].clone()), (2, json!("shore"), json!("water")));
        assert!((m[0][0].as_f64().unwrap() + 0.001 * lat.cos() * r).abs() < 1.0 && (m[0][2].as_f64().unwrap() - 0.005 * r).abs() < 1.0);
        assert!((m[0][4].as_f64().unwrap() + 1.0).abs() < 1e-9 && m[0][5].as_f64().unwrap().abs() < 1e-9);
        // The waypoint, 0.02 rad to the north-east; far away it is as far as the way over the ground.
        assert_eq!(v["way"], json!(null));
        n.saved.compass_turn = false;
        for (d, far) in [(0.02, 0.02 * r), (2.0, 2.0 * r)] {
            // Along the great circle at 45 degrees.
            let c = std::f64::consts::FRAC_1_SQRT_2;
            let s = (lat.sin() * f64::cos(d) + lat.cos() * f64::sin(d) * c).asin();
            let l = lon + (c * f64::sin(d) * lat.cos()).atan2(f64::cos(d) - lat.sin() * s.sin());
            let over = n.explore.over.take();
            typed(&mut n, spin.to_system(Pos { x: r * s.cos() * l.cos(), y: r * s.cos() * l.sin(), z: r * s.sin() }, now), &f, now);
            let id = n.save("Peak", "", "").unwrap().id;
            n.set_target(Some(id)).unwrap();
            n.explore.over = over;
            let w = n.around(Some(&f), i64::MAX, now)["way"].clone();
            let (e, u) = (w["e"].as_f64().unwrap(), w["n"].as_f64().unwrap());
            assert!((e.hypot(u) / far - 1.0).abs() < 0.01 && (e / u - 1.0).abs() < 0.02 && w["name"] == "Peak", "{w} {far}");
        }
        assert_eq!(n.around(Some(&f), 1, now + FOLLOW_MS)["way"]["name"], json!("Peak"));
        assert_eq!(n.around(Some(&f), 1, now + FOLLOW_MS)["known"], json!(false));
    }

    #[test]
    fn a_long_flight_stays_on_the_map_and_the_next_position_puts_it_right() {
        let mut n = Nav::load(None);
        let spin = Spin { cx: 1e10, cy: 5e9, omega: 1e-4, t_ref_ms: 0, at_ms: 0, r_m: 295_000.0, span_s: 0.0 };
        n.saved.spins.insert("Daymar".into(), spin);
        let f = |v: f64| { let mut f = fly(v, 90.0, Some(300.0)); f["flight"]["instruments"]["radar_altitude"] = json!(200.0); frame(&[SYS, MOON], Some(f)) };
        let on = |east: f64, north: f64| { let (o, a) = (east / 295e3, north / 295e3); Pos { x: 295e3 * a.cos() * o.cos(), y: 295e3 * a.cos() * o.sin(), z: 295e3 * a.sin() } };
        let heights = |n: &Nav| -> Vec<(f64, f64)> { n.heights_view("Daymar")["ground"].as_array().unwrap().iter().map(|g| (g[1].as_f64().unwrap() * 295e3, g[0].as_f64().unwrap() * 295e3)).collect() };
        let mut t = 1_000_000;
        n.explore_step(&f(60.0), t);
        typed(&mut n, spin.to_system(on(0.0, 0.0), t), &f(60.0), t);
        // Straight east by the numbers for 30 minutes, with a break of half a minute in the telemetry.
        let (mut said, from) = (Vec::new(), t);
        while t < from + 1_800_000 {
            t += if t == from + 600_000 { 30_000 } else { 500 };
            said.extend(n.explore_step(&f(60.0), t).say);
        }
        assert!(said.len() == 1 && said[0].starts_with("I'm still mapping"), "{said:?}");
        let end = |n: &Nav| heights(n).into_iter().fold((0.0, 0.0), |a: (f64, f64), b| if b.0 > a.0 { b } else { a });
        let was = end(&n);
        assert!((was.0 - 108_000.0).abs() < 400.0 && was.1.abs() < 1.0, "{was:?}");
        // Really the ship drifted 2 km to the north on the way: all that was measured goes there, little by little.
        typed(&mut n, spin.to_system(on(108_000.0, 2_000.0), t), &f(60.0), t);
        let half = heights(&n).into_iter().find(|g| (g.0 - 54_000.0).abs() < 300.0).unwrap();
        assert!((end(&n).1 - 2_000.0).abs() < 20.0 && (half.1 - 1_000.0).abs() < 20.0, "{:?} {half:?}", end(&n));
        // The game silent for minutes: paused, said once, until the next position.
        t += 200_000;
        assert!(n.explore_step(&f(60.0), t).uncovered && n.explored("Daymar")["paused"] == true);
        let said: Vec<String> = (1..10).filter_map(|i| n.explore_step(&f(60.0), t + i * 500).say).collect();
        assert!(said.len() == 1 && said[0].starts_with("Mapping is paused"), "{said:?}");
        typed(&mut n, spin.to_system(on(120_000.0, 2_000.0), t + 9_000), &f(60.0), t + 9_000);
        assert_eq!(n.explored("Daymar")["paused"], json!(false));
    }

    #[test]
    fn only_places_you_really_reach() {
        let mut n = Nav::load(None);
        let at = |i: i64| Pos { x: 12e9 + i as f64 * 1e6, y: 1e9, z: 5e3 };
        let mut t = 0;
        // Broken off half way, a planet, a numbered point, and flown on for too long.
        for (to, left, on) in [("Port Tressler", 2e9, 1), ("Hurston", 0.0, 1), ("OM-1", 0.0, 1), ("Seraphim Station", 1e4, 1_200)] {
            for l in [4e9, left] {
                t += 500;
                n.explore_step(&frame(&[SYS], Some(jump(to, l))), t);
            }
            for _ in 0..on {
                t += 1_000;
                n.explore_step(&frame(&[SYS], Some(fly(100.0, 0.0, None))), t);
            }
            typed(&mut n, at(t), &frame(&[SYS], Some(fly(100.0, 0.0, None))), t);
            assert!(n.saved.bookmarks.is_empty(), "{to}");
        }
        // The planet, the star system and your own ship are no places.
        for names in [vec![SYS], vec![SYS, MOON], vec![SYS, MOON, ("Cutlass Black", "ship_12")]] {
            t += 1_000;
            typed(&mut n, at(t), &frame(&names, None), t);
            assert!(n.saved.bookmarks.is_empty(), "{names:?}");
        }
        n.set_found(false);
        typed(&mut n, at(t + 1), &frame(&[SYS, MOON, ("Kudre Ore", "x")], None), t + 1);
        assert!(n.saved.bookmarks.is_empty());
    }

    #[test]
    fn flying_uncovers_the_ground_and_it_stays() {
        let dir = std::env::temp_dir().join(format!("scdash-explore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bookmarks.json");
        let mut n = Nav::load(Some(file.clone()));
        let spin = Spin { cx: 1e10, cy: 5e9, omega: 1e-4, t_ref_ms: 0, at_ms: 0, r_m: 295_000.0, span_s: 0.0 };
        n.saved.spins.insert("Daymar".into(), spin);
        n.store();
        // East along the equator, 300 m/s at 5 km for 10 minutes: 180 km.
        let start = Pos { x: 300_000.0, y: 0.0, z: 0.0 };
        let mut t = 1_000_000;
        let ship = frame(&[SYS, MOON], Some(fly(300.0, 90.0, Some(5_000.0))));
        n.explore_step(&ship, t);
        typed(&mut n, spin.to_system(start, t), &ship, t);
        let first = n.explored("Daymar")["share"].as_f64().unwrap();
        for _ in 0..6_000 {
            t += 100;
            n.explore_step(&ship, t);
        }
        let v = n.explored("Daymar");
        let g = v["ground"].as_array().unwrap();
        let end = g.iter().map(|p| p[1].as_f64().unwrap()).fold(0.0, f64::max);
        assert!((end - 0.6).abs() < 0.03, "{end} radians east");
        assert!(g.len() > 20 && g.len() < 60, "{}", g.len());
        assert!(v["share"].as_f64().unwrap() > first * 3.0, "{first} {v}");
        // Back the same way: nothing new.
        typed(&mut n, spin.to_system(start, t), &ship, t);
        assert_eq!(n.explored("Daymar")["ground"].as_array().unwrap().len(), g.len());
        let n = Nav::load(Some(file.clone()));
        assert_eq!(n.explored("Daymar")["ground"].as_array().unwrap().len(), g.len());
        assert_eq!(n.explored("Space (Stanton)")["bodies"][0]["name"], "Daymar");
        // From before there was an explored.json: the positions taken so far.
        std::fs::remove_file(dir.join("explored.json")).unwrap();
        let mut n = Nav::load(Some(file));
        assert_eq!(n.explored("Daymar")["ground"].as_array().unwrap().len(), 1);
        n.forget_track(None);
        assert_eq!(n.explored("Daymar")["ground"].as_array().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
