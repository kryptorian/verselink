//! Location bookmarks and a simple "fly back" guide, from the game's own `/showlocation` chat
//! command. The player types it in the game; the game copies one line to the clipboard:
//! `Coordinates: x:-18930539477.345909 y:-2610440212.648087 z:-9310.137000` (metres, in the
//! star system's own frame). The app reads the clipboard only when the player asks (a button or
//! a push-to-talk phrase), never types into the game, and keeps everything on this PC.
//!
//! Limits, said plainly in the app:
//! * Planets and moons turn, so a spot ON a planet moves in system coordinates: a surface
//!   bookmark is only right for a short while after it was saved. Bookmarks in space hold.
//! * The game doesn't say which way you face in space, so the guide compares two fixes: the way
//!   you moved between them against the way to the bookmark ("12° off course, closing").
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

mod share;
mod track;
mod aim;
mod areas;
mod bases;
mod blocks;
mod bodies;
mod deeds;
mod marker;
mod mission;
pub mod objective;
use bodies::{by_id, is_globe, station_name};
mod explore;
mod fields;
mod galaxy;
mod heights;
mod paint;
mod pictures;
mod planets;
mod sections;
pub mod quick;
mod sky;
mod still;
mod survey;
pub use survey::SurveyNews;
mod trip;

pub use fields::SharedField;
pub use marker::distance_in;
pub use paint::SharedMap;
pub use planets::{stations, system_of_body};
pub use pictures::{Cut, Look, ICONS};
pub use sections::{section_name, Tally};
pub use share::{list_text, List, read_list, read_qr, write_list, Shared, SharedPicture, PICTURES};
pub use trip::Trip;

pub const MAX_BOOKMARKS: usize = 500;
/// Two fixes closer than this tell nothing about the way you're moving.
const MIN_MOVE_M: f64 = 20.0;
/// Fixes older than this are too old to compare.
const FIX_PAIR_MS: i64 = 15 * 60 * 1000;
/// Calibration: time to wait between the three /showlocation (the countdown and the copilot's prompt).
pub const CALIB_GAP_MS: i64 = 60_000;
/// Height above sea level from which a quantum drive can engage, per planet and moon: the game's
/// quantum "obstruction radius" minus the body's radius (api.star-citizen.wiki, Dec 2026). Bodies
/// not listed are learned from the player's own jumps, and a jump from lower down corrects the list.
const JUMP_ALT_M: [(&str, f64); 33] = [
    ("Hurston", 8_900.0), ("Arial", 5_050.0), ("Aberdeen", 5_048.0), ("Magda", 5_017.0), ("Ita", 4_000.0),
    ("Crusader", 90_000.0), ("Cellin", 3_667.0), ("Daymar", 3_833.0), ("Yela", 4_000.0),
    ("ArcCorp", 7_130.0), ("Lyria", 4_000.0), ("Wala", 3_167.0),
    ("microTech", 10_875.0), ("Calliope", 3_667.0), ("Clio", 4_003.0), ("Euterpe", 4_167.0),
    ("Pyro I", 8_000.0), ("Monox", 8_000.0), ("Pyro II", 8_000.0), ("Bloom", 8_000.0), ("Pyro III", 8_000.0), ("Pyro IV", 8_000.0),
    ("Pyro V", 72_700.0), ("Terminus", 8_000.0), ("Pyro VI", 8_000.0),
    ("Ignis", 4_000.0), ("Vatra", 4_000.0), ("Adir", 4_000.0), ("Fairo", 4_000.0), ("Fuego", 4_000.0), ("Vuur", 4_000.0),
    ("Nyx I", 8_900.0), ("Delamar", 2_000.0),
];
/// Air this thin (share of the density at sea level) counts as thin.
const THIN: f64 = 0.10;
/// Below this density (kg/m3) there is no air worth the name.
const NO_AIR: f64 = 0.001;

/// What the player's own flying showed about a planet's air and quantum height (telemetry gives
/// air density and altitude live, never a table).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Air {
    /// The lowest height a quantum trip started from.
    #[serde(default)]
    pub jump_seen_m: Option<f64>,
    /// Lowest and highest (altitude, density) seen in air.
    #[serde(default)]
    pub lo: Option<(f64, f64)>,
    #[serde(default)]
    pub hi: Option<(f64, f64)>,
    /// The lowest height without air, on a body that has some.
    #[serde(default)]
    pub clear_m: Option<f64>,
    /// No air even near the ground.
    #[serde(default)]
    pub airless: bool,
}

impl Air {
    fn sample(&mut self, alt: f64, density: f64, ground: Option<f64>) {
        if density > NO_AIR {
            self.airless = false;
            if self.lo.is_none_or(|l| alt < l.0) {
                self.lo = Some((alt, density));
            }
            if self.hi.is_none_or(|h| alt > h.0) {
                self.hi = Some((alt, density));
            }
        } else if self.lo.is_some_and(|l| alt > l.0) {
            if self.clear_m.is_none_or(|c| alt < c) {
                self.clear_m = Some(alt);
            }
        } else if self.lo.is_none() && ground.is_some_and(|g| g < 1_000.0) {
            self.airless = true;
        }
    }

    /// Where the air gets thin, from the two samples (density falling off exponentially, as air
    /// does); needs 1.5 km between them. Never above the height where it was seen to end.
    pub fn thin_m(&self) -> Option<f64> {
        let fit = match (self.lo, self.hi) {
            (Some(l), Some(h)) if h.0 - l.0 >= 1_500.0 && l.1 > h.1 * 1.15 => {
                let scale = (h.0 - l.0) / (l.1 / h.1).ln();
                Some(scale * (1.0 / THIN).ln())
            }
            _ => None,
        };
        match (fit, self.clear_m) {
            (Some(f), Some(c)) => Some(f.min(c)),
            (f, c) => f.or(c),
        }
        .filter(|m| *m <= 200_000.0)
    }
}

/// Fixes kept for the "closer or farther" list.
const TRAIL: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pos {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Pos {
    pub fn sub(self, o: Pos) -> Pos {
        Pos { x: self.x - o.x, y: self.y - o.y, z: self.z - o.z }
    }
    pub fn dot(self, o: Pos) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
}

/// How a planet or moon turns, worked out from the player's own fixes (see `Nav::calibrate`).
/// The game turns bodies about an axis parallel to the star system's z axis; the body's
/// centre is taken to be at z = 0 (only the latitude on the globe depends on that guess, not
/// distances).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Spin {
    pub cx: f64,
    pub cy: f64,
    /// Radians per second (sign = direction).
    pub omega: f64,
    /// Time the body-fixed frame lines up with the star-system frame.
    pub t_ref_ms: i64,
    /// When the calibration was taken.
    pub at_ms: i64,
    /// Distance from the body's centre (z = 0 assumed) at calibration: finds the body for a
    /// position by where it is, whatever the game called the place. 0 in old calibrations.
    #[serde(default)]
    pub r_m: f64,
    /// Seconds between the first and last position it was worked out from: the longer, the finer (nav/still.rs). 0 in old ones.
    #[serde(default)]
    pub span_s: f64,
}

impl Spin {
    fn turn(&self, t_ms: i64) -> f64 {
        self.omega * (t_ms - self.t_ref_ms) as f64 / 1000.0
    }
    /// Star-system position at `t_ms` -> fixed on the body.
    pub fn to_body(&self, p: Pos, t_ms: i64) -> Pos {
        let (s, c) = (-self.turn(t_ms)).sin_cos();
        let (x, y) = (p.x - self.cx, p.y - self.cy);
        Pos { x: x * c - y * s, y: x * s + y * c, z: p.z }
    }
    /// Fixed on the body -> star-system position at `t_ms`.
    pub fn to_system(&self, l: Pos, t_ms: i64) -> Pos {
        let (s, c) = self.turn(t_ms).sin_cos();
        Pos { x: l.x * c - l.y * s + self.cx, y: l.x * s + l.y * c + self.cy, z: l.z }
    }
    pub fn period_h(&self) -> f64 {
        std::f64::consts::TAU / self.omega.abs() / 3600.0
    }
}

/// Three star-system fixes of a spot that doesn't move on the body, at least a few seconds
/// apart -> how the body turns. Err says why not (the player moved, too close in time, ...).
pub fn solve_spin(f: &[(Pos, i64)]) -> Result<Spin, String> {
    let [(a, ta), (b, tb), (c, tc)] = f else { return Err("Needs three positions.".into()) };
    if [a.z, b.z, c.z].iter().any(|z| (z - a.z).abs() > 3.0) {
        return Err("The height changed between the three positions: stand still (or stay landed) and try again.".into());
    }
    // Circle through the three points in the x-y plane, relative to the first (keeps precision).
    let (bx, by, cx, cy) = (b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
    let d = 2.0 * (bx * cy - by * cx);
    let chord = (cx * cx + cy * cy).sqrt();
    if chord < 50.0 || d.abs() < 1e-6 {
        return Err("The positions are too close together: wait about a minute between them.".into());
    }
    let ux = (cy * (bx * bx + by * by) - by * (cx * cx + cy * cy)) / d;
    let uy = (bx * (cx * cx + cy * cy) - cx * (bx * bx + by * by)) / d;
    let ang = |px: f64, py: f64| (py - uy).atan2(px - ux);
    let wrap = |x: f64| (x + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    let (a0, a1, a2) = (ang(0.0, 0.0), ang(bx, by), ang(cx, cy));
    let (d1, d2) = (wrap(a1 - a0), wrap(a2 - a1));
    let (t1, t2) = ((tb - ta) as f64 / 1000.0, (tc - tb) as f64 / 1000.0);
    if t1 < 5.0 || t2 < 5.0 {
        return Err("Take the positions at least 5 seconds apart.".into());
    }
    let (w1, w2) = (d1 / t1, d2 / t2);
    if w1.signum() != w2.signum() || (w1 - w2).abs() > 0.15 * w1.abs().max(w2.abs()) {
        return Err("The three positions don't fit one turning planet: you may have moved. Stand still and try again.".into());
    }
    let omega = (d1 + d2) / (t1 + t2);
    let rho = (ux * ux + uy * uy).sqrt();
    let period_h = std::f64::consts::TAU / omega.abs() / 3600.0;
    if !(0.2..=200.0).contains(&period_h) || !(1_000.0..=5_000_000.0).contains(&rho) {
        return Err(format!("That doesn't look like a planet turning (one turn every {period_h:.1} h, {:.0} km from its axis). Stand still and try again.", rho / 1000.0));
    }
    let r_m = (rho * rho + a.z * a.z).sqrt();
    Ok(Spin { cx: a.x + ux, cy: a.y + uy, omega, t_ref_ms: *ta, at_ms: *tc, r_m, span_s: t1 + t2 })
}

/// The position in a `/showlocation` line, or `None` if the text isn't one.
pub fn parse(text: &str) -> Option<Pos> {
    let t = text.trim();
    if t.len() > 300 {
        return None;
    }
    let rest = &t[t.find("Coordinates:")? + "Coordinates:".len()..];
    let mut got = [None; 3];
    for part in rest.split_whitespace() {
        let (k, v) = part.split_once(':')?;
        let i = match k.trim().to_ascii_lowercase().as_str() {
            "x" => 0,
            "y" => 1,
            "z" => 2,
            _ => continue,
        };
        let n: f64 = v.trim().parse().ok()?;
        if !n.is_finite() || n.abs() > 1e14 {
            return None;
        }
        got[i] = Some(n);
    }
    Some(Pos { x: got[0]?, y: got[1]?, z: got[2]? })
}

/// The same line with other words around it, as people paste it into a chat: the position and those words.
pub fn pasted(text: &str) -> Option<(Pos, String)> {
    const HEAD: &str = "Coordinates:";
    let at = text.find(HEAD)?;
    let rest: Vec<&str> = text[at + HEAD.len()..].split_whitespace().collect();
    let line = rest.get(..3)?.join(" ");
    let words = format!("{} {}", &text[..at], rest[3..].join(" "));
    Some((parse(&format!("{HEAD} {line}"))?, words.split_whitespace().collect::<Vec<_>>().join(" ")))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: u64,
    pub name: String,
    pub pos: Pos,
    /// Where the game said you were when it was saved (location names from telemetry).
    #[serde(default)]
    pub place: String,
    /// Saved on or near a planet or moon (it turns, so the spot drifts).
    #[serde(default)]
    pub surface: bool,
    pub saved_ms: i64,
    /// What it is: one of KINDS.
    #[serde(default = "default_kind")]
    pub kind: String,
    /// For mining spots: the ore the player noted (free text, e.g. "Quantanium").
    #[serde(default)]
    pub ore: String,
    /// The planet or moon it was saved on, from the location names (empty in space).
    #[serde(default)]
    pub body: String,
    /// The game's location names when it was saved ("name [id]", outermost first).
    #[serde(default)]
    pub path: Vec<String>,
    /// A place the game lets you quantum to. None: the player didn't say, so it counts as one if
    /// it is a "location" at a place they have quantum travelled to (see `Nav::is_jump`).
    #[serde(default)]
    pub qt: Option<bool>,
    /// The player's own note.
    #[serde(default)]
    pub note: String,
    /// One of the player's own screenshots, as the Gallery names it: "shots/<file>" or "saved/<file>".
    #[serde(default)]
    pub shot: String,
    /// The app put it on the map by itself, under this name of the game's (nav/explore.rs).
    #[serde(default)]
    pub found: String,
    /// Its position is where the quantum jump ended, not the place itself.
    #[serde(default)]
    pub near: bool,
    /// For asteroid areas and nebulas: how far they reach, in metres (0: the map's usual size).
    #[serde(default)]
    pub area: f64,
    /// Put on the map by hand: its height may come from the ship's measurements, so that stays here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pin: bool,
    /// What its picture shows (nav/pictures.rs).
    #[serde(default, skip_serializing_if = "Look::is_empty")]
    pub look: Look,
    /// Worked out from the ship's heading and speed (nav/quick.rs): that is telemetry and stays on this PC.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flown: bool,
    /// Who mapped it, as the friend who shared it typed it; empty: the player.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// Others who marked it too, with when they took the position.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<(String, i64)>,
    /// The buildings the player drew there (nav/blocks.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<blocks::Block>,
}

/// A spot or fix in space has this instead of a planet's name: "Space (Stanton)". Nothing turns
/// there: star-system positions hold, and can be compared within one star system.
const SPACE: &str = "Space";

pub fn is_space(body: &str) -> bool {
    body == SPACE || body.starts_with("Space (")
}

/// The body name for a point in space of a star system ("" when it isn't known).
pub fn space_in(system: &str) -> String {
    let s = system_name(system);
    if s.is_empty() { SPACE.to_owned() } else { format!("{SPACE} ({s})") }
}

/// "Nyx System", "nyx" -> "Nyx"; a name we don't know stays as it is.
fn system_name(n: &str) -> &str {
    let n = n.trim();
    SYSTEMS.into_iter().find(|s| n.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case(s))).unwrap_or(n)
}

/// The star system a spot or fix is in, as far as its names tell ("" = not known).
fn system_of<'a>(body: &'a str, path: &'a [String]) -> &'a str {
    match body.strip_prefix("Space (").and_then(|b| b.strip_suffix(')')) {
        Some(s) => s,
        None => system_name(path.first().filter(|p| *p != "-").and_then(|p| p.split(" [").next()).unwrap_or("")),
    }
}

/// A position with what is needed to compare it: when it was taken, its body and star system.
#[derive(Clone, Copy, Debug)]
struct At<'a> {
    pos: Pos,
    t: i64,
    body: &'a str,
    system: &'a str,
}

fn key<'a>(body: &'a str, place: &'a str, path: &[String]) -> &'a str {
    let k = if !body.is_empty() { body } else if path.is_empty() { place } else { "" };
    if is_system_name(k) { "" } else { k }
}

impl Bookmark {
    /// The body it belongs to; spots saved before 0.4.55 had no body name: their place name.
    pub fn body_key(&self) -> &str {
        key(&self.body, &self.place, &self.path)
    }
    fn at(&self) -> At<'_> {
        At { pos: self.pos, t: self.saved_ms, body: self.body_key(), system: system_of(&self.body, &self.path) }
    }
}

impl Fix {
    pub fn body_key(&self) -> &str {
        key(&self.body, &self.place, &self.path)
    }
    fn at(&self) -> At<'_> {
        At { pos: self.pos, t: self.at_ms, body: self.body_key(), system: system_of(&self.body, &self.path) }
    }
}

/// Bookmark kinds the page (web/placekinds.js) and voice know. Unknown values become "other".
pub const KINDS: [&str; 19] = ["place", "station", "rockstation", "planet", "moon", "asteroids", "nebula", "gate", "city", "base", "camp", "cave", "mining", "wreck", "secret", "favourite", "enemy", "mission", "other"];

fn default_kind() -> String {
    "place".into()
}

fn clean_kind(k: &str) -> String {
    let k = k.trim().to_ascii_lowercase();
    if k.is_empty() {
        return default_kind();
    }
    KINDS.iter().find(|x| **x == k).map(|x| (*x).to_owned()).unwrap_or_else(|| "other".into())
}

fn clean_ore(o: &str) -> String {
    o.trim().chars().filter(|c| !c.is_control()).take(40).collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fix {
    pub pos: Pos,
    pub at_ms: i64,
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub surface: bool,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub path: Vec<String>,
    /// The ship's compass heading at the fix (in a ship only).
    #[serde(default)]
    pub heading: Option<f64>,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    /// The mapping mission under way (nav/survey.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    survey: Option<survey::Survey>,
    /// Whether the game's compass numbers run the other way round from ours (learned from two
    /// fixes in a moving ship, whose heading the game reports). None: not known yet.
    #[serde(default)]
    compass_mirror: Option<bool>,
    /// Whether the game's compass is also turned half way round from ours (set from the number
    /// the player saw on the helmet compass while walking).
    #[serde(default)]
    compass_turn: bool,
    /// (the app's own number, the helmet's number) for walks the player checked.
    #[serde(default)]
    compass_samples: Vec<(f64, f64)>,
    /// (direction flown seen from above, the ship's heading) for straight flights in space (nav/aim.rs).
    #[serde(default)]
    space_compass: Vec<(f64, f64)>,
    /// Watch the clipboard for /showlocation text (opt-in, see server.rs nav_watch).
    #[serde(default)]
    auto: bool,
    /// Planet and moon spins the player calibrated, by name.
    #[serde(default)]
    spins: std::collections::BTreeMap<String, Spin>,
    /// The last calibration results (newest last), for the diagnostics.
    #[serde(default)]
    calib_log: Vec<String>,
    /// What was learned about each body's air and quantum height, by name.
    #[serde(default)]
    air: std::collections::BTreeMap<String, Air>,
    /// Names of the places the player set a quantum course to (newest last).
    #[serde(default)]
    qt_seen: Vec<String>,
    /// Quantum destinations where a jump ended close above a planet or moon, and which one: the game
    /// gives only a destination's name, not whether it is on a planet.
    #[serde(default)]
    qt_places: std::collections::BTreeMap<String, String>,
    bookmarks: Vec<Bookmark>,
    target: Option<u64>,
    next_id: u64,
    #[serde(default)]
    trip: Trip,
    /// Places aren't put on the map by themselves (nav/explore.rs).
    #[serde(default)]
    found_off: bool,
    /// Places the player took off the map, and the ones told about already.
    #[serde(default)]
    found_hidden: Vec<String>,
    /// The last marker found by flying at it (marker.rs): done again, it moves.
    marker: Option<u64>,
    #[serde(default)]
    found_asked: Vec<String>,
    /// What the player says a named place is, one of KINDS (nav/bodies.rs).
    #[serde(default)]
    kinds: std::collections::BTreeMap<String, String>,
}

pub struct Nav {
    path: Option<PathBuf>,
    saved: Saved,
    /// The last two fixes (newest last).
    fixes: Vec<Fix>,
    /// A calibration in progress: the body and the positions so far.
    calib: Option<(String, Vec<(Pos, i64)>)>,
    /// What to tell the player about the calibration after the last fix.
    calib_msg: Option<(bool, String)>,
    /// The last few fixes (this run only), to show whether you got closer.
    trail: Vec<Fix>,
    /// Calibration: how many points the copilot has already prompted for.
    calib_said: usize,
    /// The last height seen near a body: (body, altitude, time), for where a quantum trip began.
    last_alt: Option<(String, f64, i64)>,
    in_quantum: bool,
    /// Where the last jump went and when it ended (0 = still going), until the planet is known.
    went_to: Option<(String, i64)>,
    /// Learned something not saved yet; when the file was last written for it.
    air_dirty: bool,
    air_saved_ms: i64,
    /// Every position taken, oldest first (nav/track.rs).
    track: Vec<Fix>,
    /// The last fix reached a stop of the trip: what to say.
    trip_msg: Option<String>,
    /// Which way the ship points in space, learned from how it flies (nav/aim.rs).
    aim: aim::Aim,
    finder: Option<marker::Finder>,
    /// How you moved since the last fix, for the map of space (nav/sky.rs).
    sky: sky::Sky,
    explore: explore::Explore,
    /// What the player painted on their planets (nav/paint.rs).
    paint: paint::Paint,
    fields: fields::Fields,
    galaxy: galaxy::Galaxy,
    deeds: deeds::Deeds,
    /// The last quick marks, for taking them back.
    quick: Vec<quick::Done>,
}

impl Nav {
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut saved: Saved = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // Before 0.4.59 a star system could be taken for a planet ("Nyx"): undo that.
        for b in &mut saved.bookmarks {
            let system = b.path.first().and_then(|p| p.split(" [").next()).unwrap_or("").to_owned();
            if is_system_name(&b.body) || (!system.is_empty() && b.body == system) {
                b.body.clear();
            }
        }
        saved.spins.retain(|k, _| !is_system_name(k));
        saved.bookmarks.retain(|b| b.note != share::HAIL_NOTE && b.note != share::PILOT_NOTE);
        saved.target = saved.target.filter(|t| saved.bookmarks.iter().any(|b| b.id == *t));
        // Spots saved with location names but no planet (older rule): work it out again.
        for b in &mut saved.bookmarks {
            if b.body.is_empty() && !b.path.is_empty() && b.path[0] != "-" {
                b.body = body(Some(&path_frame(&b.path)));
                if b.body.is_empty() {
                    b.body = space_in(system_of("", &b.path));
                    b.surface = false;
                }
            }
        }
        let known: Vec<u64> = saved.bookmarks.iter().map(|b| b.id).collect();
        saved.trip.stops.retain(|s| known.contains(s));
        if saved.trip.at >= saved.trip.stops.len() {
            saved.trip.at = 0;
            saved.trip.started = false;
        }
        let track = path.as_deref().map(Self::load_track).unwrap_or_default();
        let mut nav = Self { track, explore: Default::default(), paint: Default::default(), fields: Default::default(), galaxy: Default::default(), deeds: Default::default(), quick: Vec::new(), trip_msg: None, aim: Default::default(), finder: None, sky: Default::default(), path, saved, fixes: Vec::new(), calib: None, calib_msg: None, trail: Vec::new(), calib_said: 0, last_alt: None, in_quantum: false, went_to: None, air_dirty: false, air_saved_ms: 0 };
        // Shared spots from before they said who mapped them.
        nav.saved.bookmarks.iter_mut().filter(|b| b.by.is_empty() && b.note == "Shared with you.").for_each(|b| b.by = share::FRIEND.into());
        nav.load_explored();
        nav.load_painted();
        nav.load_fields();
        nav.load_galaxy();
        nav.load_deeds();
        nav.settle_all();
        nav
    }

    fn store(&self) {
        if let Some(p) = &self.path {
            if let Ok(b) = serde_json::to_vec_pretty(&self.saved) {
                let _ = std::fs::write(p, b);
            }
        }
    }

    /// Above this height nothing stands on the ground of `body` any more: stations are up there.
    fn high_over(&self, body: &str) -> f64 {
        self.heights()[body]["jump_m"].as_f64().map_or(30_000.0, |j| (j * 1.5).max(30_000.0))
    }

    /// Learns from a telemetry frame (about once a second): how the air thins with height, the
    /// height quantum trips start from, and the names of places the game lets you quantum to.
    /// Returns true when the page should be told.
    pub fn observe(&mut self, frame: &Value, now_ms: i64) -> bool {
        let Some(ship) = frame.pointer("/vehicle/state") else {
            self.in_quantum = false;
            self.last_alt = None;
            return false;
        };
        let mut tell = false;
        let qt = ship.get("quantum_travel");
        if let Some(name) = qt.and_then(|q| q.pointer("/destination/display_name")).and_then(Value::as_str).filter(|n| !n.is_empty()) {
            if !self.saved.qt_seen.iter().any(|n| n == name) {
                self.saved.qt_seen.push(name.to_owned());
                if self.saved.qt_seen.len() > 300 {
                    self.saved.qt_seen.remove(0);
                }
                self.store();
                tell = true;
            }
        }
        let travelling = qt.and_then(|q| q.get("state")).and_then(Value::as_str) == Some("QUANTUM_TRAVEL_STATE_TRAVELING");
        if travelling && !self.in_quantum {
            if let Some((body, alt, at)) = self.last_alt.take() {
                if now_ms - at <= 5_000 {
                    let a = self.saved.air.entry(body).or_default();
                    if a.jump_seen_m.is_none_or(|j| alt < j) {
                        a.jump_seen_m = Some(alt);
                        self.store();
                        tell = true;
                    }
                }
            }
        }
        self.in_quantum = travelling;
        if travelling {
            if let Some(to) = qt.and_then(|q| q.pointer("/destination/display_name")).and_then(Value::as_str).filter(|n| !n.is_empty()) {
                self.went_to = Some((to.to_owned(), 0));
            }
            return tell;
        }
        if let Some((_, ended @ 0)) = &mut self.went_to {
            *ended = now_ms;
        }
        let ins = |k: &str| ship.pointer(&format!("/flight/instruments/{k}")).and_then(Value::as_f64);
        let name = body(Some(frame));
        let (Some(alt), false) = (ins("altitude"), name.is_empty()) else {
            self.last_alt = None;
            return tell;
        };
        if let Some((to, ended)) = self.went_to.take() {
            // Low over the planet right after the jump: the place is on it (stations are higher up).
            let low = self.high_over(&name);
            if now_ms - ended <= 60_000 && alt <= low && to != name && self.saved.qt_places.get(&to) != Some(&name) {
                self.saved.qt_places.insert(to, name.clone());
                self.store();
                tell = true;
            }
        }
        self.last_alt = Some((name.clone(), alt, now_ms));
        // Not having a density in the frame says nothing about the air.
        if let Some(d) = ins("atmospheric_density") {
            let a = self.saved.air.entry(name).or_default();
            let before = a.clone();
            a.sample(alt, d, ins("radar_altitude").filter(|g| *g >= 0.0));
            self.air_dirty |= *a != before;
        }
        if self.air_dirty && now_ms - self.air_saved_ms >= 10_000 {
            self.air_dirty = false;
            self.air_saved_ms = now_ms;
            self.store();
            tell = true;
        }
        tell
    }

    /// Whether the game lets you quantum to this spot, as far as the app knows.
    pub fn is_jump(&self, b: &Bookmark) -> bool {
        b.qt.unwrap_or_else(|| matches!(b.kind.as_str(), "place" | "base") && self.qt_place(&b.place, b.body_key()))
    }

    /// `place` is somewhere you set a quantum course to before (not the planet itself).
    fn qt_place(&self, place: &str, body: &str) -> bool {
        !place.is_empty() && place != body && self.saved.qt_seen.iter().any(|n| n == place)
    }

    /// Marks a spot as a quantum destination, or not one.
    pub fn set_jump(&mut self, id: u64, on: bool) -> Result<(), String> {
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id).ok_or("No such bookmark.")?;
        b.qt = Some(on);
        self.store();
        Ok(())
    }

    /// How high over sea level the quantum drive needs you at `body`, when known.
    pub fn jump_height(&self, body: &str) -> Option<f64> {
        self.heights()[body]["jump_m"].as_f64()
    }

    /// Heights to climb to, per body: { jump_m, jump_from: "data" | "seen", thin_m, airless }.
    fn heights(&self) -> Value {
        let mut out = serde_json::Map::new();
        for (n, m) in JUMP_ALT_M {
            out.insert(n.into(), json!({ "jump_m": m, "jump_from": "data" }));
        }
        for (n, a) in &self.saved.air {
            let v = out.entry(n.clone()).or_insert_with(|| json!({ "jump_m": a.jump_seen_m, "jump_from": "seen" }));
            if let Some(seen) = a.jump_seen_m.filter(|s| v["jump_m"].as_f64().is_some_and(|m| *s < m)) {
                v["jump_m"] = json!(seen);
                v["jump_from"] = json!("seen");
            }
            v["thin_m"] = json!(a.thin_m());
            v["airless"] = json!(a.airless);
        }
        Value::Object(out)
    }

    /// A new position fix (from the clipboard or pasted text).
    /// Starts calibrating `body`: the next three fixes, standing still, about a minute apart.
    pub fn start_calibration(&mut self, body: &str) -> Result<(), String> {
        let body = body.trim();
        if body.is_empty() {
            return Err("Go to the planet or moon first (land or stand on it), then calibrate.".into());
        }
        if is_space(body) || !self.is_body(body, true) {
            return Err("Nothing turns in space: there's nothing to calibrate here.".into());
        }
        self.calib = Some((body.to_owned(), Vec::new()));
        self.calib_msg = None;
        self.calib_said = 0;
        Ok(())
    }

    /// Forgets a body's calibration.
    pub fn forget_spin(&mut self, body: &str) {
        self.saved.spins.remove(body);
        self.store();
    }

    /// "Not a planet": takes the name off every spot that has it, and its calibration.
    pub fn not_a_body(&mut self, body: &str) -> usize {
        let mut n = 0;
        for b in &mut self.saved.bookmarks {
            if b.body_key() == body {
                b.body.clear();
                if b.path.is_empty() {
                    b.path.push(String::from("-"));
                }
                n += 1;
            }
        }
        self.saved.spins.remove(body);
        self.not_explored(body);
        for f in &mut self.fixes {
            if f.body_key() == body {
                f.body.clear();
                if f.path.is_empty() {
                    f.path.push(String::from("-"));
                }
            }
        }
        self.store();
        n
    }

    pub fn cancel_calibration(&mut self) {
        self.calib = None;
    }

    pub fn calibrating(&self) -> bool {
        self.calib.is_some()
    }

    /// The calibration news from the last fix, once: (finished or failed, words).
    pub fn take_calib_msg(&mut self) -> Option<(bool, String)> {
        self.calib_msg.take()
    }

    fn calib_add(&mut self, pos: Pos, t: i64) {
        let Some((body, pts)) = self.calib.as_mut() else { return };
        if pts.last().is_some_and(|(_, lt)| t - lt < 5_000) {
            self.calib_msg = Some((false, "Too soon: wait for the countdown, then type /showlocation again.".into()));
            return;
        }
        pts.push((pos, t));
        if pts.len() < 3 {
            self.calib_msg = Some((false, format!("Calibrating {body}: {} of 3 taken. Stay where you are. I'll tell you when to type /showlocation again, in one minute.", pts.len())));
            return;
        }
        let body = body.clone();
        let res = solve_spin(pts);
        let detail = pts.iter().map(|(p, t)| format!("{:.3},{:.3},{:.3}@{t}", p.x, p.y, p.z)).collect::<Vec<_>>().join(" ");
        self.calib = None;
        self.calib_msg = Some(match res {
            Ok(spin) => {
                let line = format!("{body} calibrated: it turns once every {:.1} hours. Your spots there now go on the globe and don't drift.", spin.period_h());
                self.saved.spins.insert(body.clone(), spin);
                self.store();
                (true, line)
            }
            Err(e) => (true, format!("Calibration failed. {e}")),
        });
        if let Some((_, m)) = &self.calib_msg {
            self.saved.calib_log.push(format!("{body}: {m} [{detail}]"));
            let n = self.saved.calib_log.len();
            if n > 5 {
                self.saved.calib_log.drain(..n - 5);
            }
            self.store();
        }
    }

    /// Calibrating and the wait after the last point is over: the line to say, once per point.
    pub fn calib_due(&mut self, now_ms: i64) -> Option<String> {
        let (body, pts) = self.calib.as_ref()?;
        let (n, last) = (pts.len(), pts.last()?.1);
        if n >= 3 || self.calib_said >= n || now_ms - last < CALIB_GAP_MS {
            return None;
        }
        self.calib_said = n;
        Some(format!("Type slash show location now. Point {} of 3 for {body}.", n + 1))
    }

    /// A position fixed on its body (the game's own planet-centred numbers, or a calibrated
    /// body's frame), or None for a star-system position on an uncalibrated body / in space.
    pub fn local(&self, pos: Pos, t_ms: i64, body: &str) -> Option<Pos> {
        if is_space(body) {
            return None;
        }
        if body_local(pos) {
            return Some(pos);
        }
        self.spin_for(pos, body).map(|s| s.to_body(pos, t_ms))
    }

    /// Where the map puts a position: fixed on its body, or as it is in space.
    fn shown(&self, a: At) -> Option<Pos> {
        if is_space(a.body) { Some(a.pos) } else { self.local(a.pos, a.t, a.body) }
    }

    /// The calibration that covers `pos`: the body whose centre is near (within 3 times the
    /// calibrated distance, so orbit and the surface both count), else by name.
    fn spin_for(&self, pos: Pos, body: &str) -> Option<&Spin> {
        self.spin_named(pos, body).map(|(_, s)| s)
    }

    fn spin_named(&self, pos: Pos, body: &str) -> Option<(&str, &Spin)> {
        if is_space(body) {
            return None;
        }
        let near = self
            .saved
            .spins
            .iter()
            .filter(|(_, s)| s.r_m > 0.0)
            .map(|(n, s)| ((n.as_str(), s), Pos { x: pos.x - s.cx, y: pos.y - s.cy, z: pos.z }.len() / s.r_m))
            .filter(|(_, k)| *k < 3.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(ns, _)| ns);
        near.or_else(|| self.saved.spins.get_key_value(body).map(|(n, s)| (n.as_str(), s)))
    }

    /// Which body frame a position's `local` is in (same frame = comparable), or "".
    pub fn frame_of(&self, pos: Pos, body: &str) -> String {
        if is_space(body) {
            return body.to_owned();
        }
        if body_local(pos) {
            return format!("game:{body}");
        }
        self.spin_named(pos, body).map(|(n, _)| n.to_owned()).unwrap_or_default()
    }

    /// Sets the heading of the newest fix, and learns which way the game's compass runs.
    pub fn set_fix_heading(&mut self, heading: Option<f64>) {
        let Some(f) = self.fixes.last_mut() else { return };
        f.heading = heading;
        if self.fixes.len() < 2 {
            return;
        }
        let (a, b) = (&self.fixes[0], &self.fixes[1]);
        let (Some(ha), Some(hb)) = (a.heading, b.heading) else { return };
        if b.at_ms - a.at_ms > 120_000 {
            return;
        }
        let (Some(la), Some(lb)) = (self.local(a.pos, a.at_ms, a.body_key()), self.local(b.pos, b.at_ms, b.body_key())) else { return };
        if self.frame_of(a.pos, a.body_key()) != self.frame_of(b.pos, b.body_key()) || lb.sub(la).len() < 100.0 {
            return;
        }
        let diff = |x: f64, y: f64| ((x - y + 540.0).rem_euclid(360.0) - 180.0).abs();
        let h = if diff(ha, hb) < 30.0 { (ha + ((hb - ha + 540.0).rem_euclid(360.0) - 180.0) / 2.0).rem_euclid(360.0) } else { return };
        let raw = sphere_bearing(la, lb);
        let mut c: Vec<(f64, bool, bool)> = CONVENTIONS.iter().map(|&(m, t)| (diff(convert(raw, m, t), h), m, t)).collect();
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        if c[0].0 < 25.0 && c[1].0 > 40.0 {
            self.saved.compass_mirror = Some(c[0].1);
            self.saved.compass_turn = c[0].2;
            self.store();
        }
    }

    /// The way you moved between your last two fixes, in the app's own numbers (before any
    /// compass correction), if they are close enough in time and far enough apart.
    fn raw_travel(&self) -> Option<f64> {
        let [a, b] = self.fixes.as_slice() else { return None };
        if b.at_ms - a.at_ms > FIX_PAIR_MS || self.frame_of(a.pos, a.body_key()) != self.frame_of(b.pos, b.body_key()) {
            return None;
        }
        let (la, lb) = (self.local(a.pos, a.at_ms, a.body_key())?, self.local(b.pos, b.at_ms, b.body_key())?);
        (lb.sub(la).len() >= 5.0).then(|| sphere_bearing(la, lb))
    }

    /// The player says the helmet compass showed `helmet` while walking between the last two
    /// fixes: picks the way of counting that fits, and keeps it.
    pub fn compass_check(&mut self, helmet: f64) -> Result<String, String> {
        let raw = self.raw_travel().ok_or("Walk at least 10 metres in a straight line, with /showlocation before and after, then enter the number again.")?;
        let diff = |x: f64, y: f64| ((x - y + 540.0).rem_euclid(360.0) - 180.0).abs();
        let helmet = helmet.rem_euclid(360.0);
        // Replace a sample for the same walk, keep a few others: together they tell the ways of
        // counting apart (one walk alone can fit two of them equally).
        self.saved.compass_samples.retain(|&(r, _)| diff(r, raw) > 0.01);
        self.saved.compass_samples.push((raw, helmet));
        if self.saved.compass_samples.len() > 6 {
            self.saved.compass_samples.remove(0);
        }
        let n = self.saved.compass_samples.len() as f64;
        let mut fit: Vec<(f64, bool, bool)> = CONVENTIONS
            .iter()
            .map(|&(m, t)| (self.saved.compass_samples.iter().map(|&(r, h)| diff(convert(r, m, t), h)).sum::<f64>() / n, m, t))
            .collect();
        fit.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (off, m, t) = fit[0];
        self.saved.compass_mirror = Some(m);
        self.saved.compass_turn = t;
        self.store();
        let now = convert(raw, m, t).round() as i64;
        Ok(if fit[1].0 - off < 20.0 {
            format!("Set for now: your last steps read {now}. That walk fits two ways the numbers could run: walk toward a quite different number (for example 0 or 180), type /showlocation before and after, and enter the helmet number again.")
        } else if off < 30.0 {
            format!("Compass set. Your last steps now read {now}, like your helmet.")
        } else {
            format!("Compass set as close as it goes: your last steps read {now}, helmet said {}. Try again after walking straight.", helmet.round() as i64)
        })
    }

    /// The recent fixes: distance to the waypoint, and the way you moved from the one before
    /// (app's own number and corrected), all in the planet's turning frame.
    fn trail_view(&self) -> Vec<Value> {
        let tgt = self.saved.target.and_then(|id| self.saved.bookmarks.iter().find(|b| b.id == id));
        let mut out = Vec::new();
        let mut last: Option<(Pos, String)> = None;
        for f in &self.trail {
            let here = self.local(f.pos, f.at_ms, f.body_key()).map(|l| (l, self.frame_of(f.pos, f.body_key())));
            let dist = match (tgt, &here) {
                (Some(t), Some((l, fr))) if self.frame_of(t.pos, t.body_key()) == *fr && !fr.is_empty() => self.local(t.pos, t.saved_ms, t.body_key()).map(|tl| tl.sub(*l).len()),
                _ => None,
            };
            let raw = match (&last, &here) {
                (Some((a, fa)), Some((b, fb))) if fa == fb && b.sub(*a).len() >= 5.0 => Some(sphere_bearing(*a, *b)),
                _ => None,
            };
            let moved = match (&last, &here) {
                (Some((a, fa)), Some((b, fb))) if fa == fb => Some(b.sub(*a).len()),
                _ => None,
            };
            out.push(json!({
                "at_ms": f.at_ms,
                "dist_m": dist,
                "moved_m": moved,
                "travel_raw": raw,
                "travel": raw.map(|r| convert(r, self.saved.compass_mirror == Some(true), self.saved.compass_turn)),
            }));
            last = here;
        }
        out
    }

    pub fn compass_reset(&mut self) {
        self.saved.compass_mirror = None;
        self.saved.compass_turn = false;
        self.saved.compass_samples.clear();
        self.store();
    }

    fn bearing(&self, a: Pos, b: Pos) -> f64 {
        convert(sphere_bearing(a, b), self.saved.compass_mirror == Some(true), self.saved.compass_turn)
    }

    /// Where bookmark `b` is, in the same frame as fix `f` at the fix's time.
    fn target_for(&self, b: &Bookmark, f: &Fix) -> Option<Pos> {
        if other_system(b.at(), f.at()) {
            return None;
        }
        if body_local(f.pos) {
            return (b.body_key() == f.body_key()).then(|| self.local(b.pos, b.saved_ms, b.body_key())).flatten().filter(|_| body_local(b.pos));
        }
        if body_local(b.pos) {
            return None;
        }
        match self.spin_for(b.pos, b.body_key()) {
            Some(s) => Some(s.to_system(s.to_body(b.pos, b.saved_ms), f.at_ms)),
            None => Some(b.pos),
        }
    }

    /// For the countdown at a marker in space (approach.rs); None when the waypoint isn't one.
    /// `jump_to`: the names of the quantum destination.
    pub fn marker_way(&self, jump_to: &[&str]) -> Option<crate::approach::Way> {
        let (b, f) = (self.target()?, self.fixes.last()?);
        if !is_space(b.body_key()) || body_local(f.pos) {
            return None;
        }
        let named = |n: &str| jump_to.iter().any(|j| !j.is_empty() && j.trim().eq_ignore_ascii_case(n.trim()));
        let dest = self.saved.bookmarks.iter().find(|d| d.id != b.id && (named(&d.name) || (self.is_jump(d) && named(&d.place))));
        Some(crate::approach::Way {
            id: b.id, name: b.name.clone(), marker: self.target_for(b, f)?, fix: f.pos, fix_ms: f.at_ms, guidance: self.guidance(),
            destination: dest.and_then(|d| self.target_for(d, f)),
        })
    }

    pub fn auto(&self) -> bool {
        self.saved.auto
    }

    pub fn set_auto(&mut self, on: bool) {
        self.saved.auto = on;
        self.store();
    }

    /// The same position again (the clipboard read twice) keeps the first fix, so the
    /// direction from the two latest fixes isn't lost.
    pub fn fix(&mut self, pos: Pos, place: &str, body: &str, surface: bool, now_ms: i64) -> &mut Fix {
        if self.fixes.last().is_some_and(|f| f.pos.x == pos.x && f.pos.y == pos.y && f.pos.z == pos.z) {
            return self.fixes.last_mut().unwrap();
        }
        if self.calib.is_some() {
            self.calib_add(pos, now_ms);
        }
        self.fixes.push(Fix { pos, at_ms: now_ms, place: place.to_owned(), surface: !is_space(body) && (surface || !body.is_empty()), body: body.to_owned(), path: Vec::new(), heading: None });
        if self.fixes.len() > 2 {
            self.fixes.remove(0);
        }
        self.trail.push(self.fixes.last().unwrap().clone());
        if self.trail.len() > TRAIL {
            self.trail.remove(0);
        }
        self.fixes.last_mut().unwrap()
    }

    /// Saves the newest fix as a bookmark. `name` empty: the place and a number.
    pub fn save(&mut self, name: &str, kind: &str, ore: &str) -> Result<Bookmark, String> {
        let f = self.fixes.last().ok_or("No position yet: type /showlocation in the game chat first.")?.clone();
        if self.saved.bookmarks.len() >= MAX_BOOKMARKS {
            return Err(format!("You have {MAX_BOOKMARKS} bookmarks; delete some first."));
        }
        self.saved.next_id += 1;
        let id = self.saved.next_id;
        let name = clean_name(name).unwrap_or_else(|| {
            let base = if f.place.is_empty() { "Location".to_owned() } else { f.place.clone() };
            format!("{base} {}", self.saved.bookmarks.iter().filter(|b| b.name.starts_with(&base)).count() + 1)
        });
        let kind = clean_kind(kind);
        let ore = if kind == "mining" { clean_ore(ore) } else { String::new() };
        let b = Bookmark { id, name, pos: f.pos, place: f.place.clone(), surface: f.surface, saved_ms: f.at_ms, kind, ore, body: f.body.clone(), path: f.path.clone(), qt: None, note: String::new(), shot: String::new(), found: String::new(), near: false, area: 0.0, pin: false, look: Default::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new() };
        self.saved.bookmarks.push(b.clone());
        self.store();
        Ok(b)
    }

    pub fn rename(&mut self, id: u64, name: &str) -> Result<(), String> {
        let name = clean_name(name).ok_or("Give it a name.")?;
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id).ok_or("No such bookmark.")?;
        b.name = name;
        self.store();
        Ok(())
    }

    /// The planet, moon or space that `pos`, just taken, is on: what telemetry says, unless the
    /// position itself tells better (planet-centred, or low over a calibrated planet).
    pub fn body_at(&self, pos: Pos, frame: Option<&Value>) -> String {
        let (w, b) = (whereabouts(frame), body(frame));
        // A station that stands where a planet's name would be.
        if !b.is_empty() && !self.is_body(&b, by_id(frame, &b)) {
            return space_in(system_of("", &path(frame)));
        }
        let low = || self.spin_named(pos, &b).is_some_and(|(_, s)| Pos { x: pos.x - s.cx, y: pos.y - s.cy, z: pos.z }.len() < s.r_m * 1.05);
        if is_space(&w) && (body_local(pos) || low()) { b } else { w }
    }

    /// Marks a spot as a fixed point in space, or as one on (or near) a planet or moon.
    pub fn set_space(&mut self, id: u64, on: bool) -> Result<(), String> {
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id).ok_or("No such bookmark.")?;
        let named = body(Some(&path_frame(&b.path)));
        if !on && self.saved.kinds.get(&named).map_or_else(|| station_name(&named), |k| !is_globe(k)) {
            return Err(format!("{named} isn't a planet or moon."));
        }
        if on != is_space(&b.body) {
            b.body = if on { space_in(system_of(&b.body, &b.path)) } else { named };
            b.surface = !on && !b.body.is_empty();
            self.store();
        }
        Ok(())
    }

    /// Changes what a bookmark is (and its ore, for mining spots).
    pub fn set_kind(&mut self, id: u64, kind: &str, ore: &str) -> Result<(), String> {
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id).ok_or("No such bookmark.")?;
        b.kind = clean_kind(kind);
        b.ore = if b.kind == "mining" { clean_ore(ore) } else { String::new() };
        // A place the game named: from now on the app knows what that name is.
        let (found, kind) = (b.found.clone(), b.kind.clone());
        if !found.is_empty() && (is_space(&b.body) || self.saved.kinds.contains_key(&found)) {
            self.mark(&found, &kind)?;
        }
        self.store();
        Ok(())
    }

    /// How far an asteroid area or nebula reaches.
    pub fn set_area(&mut self, id: u64, m: f64) -> Result<(), String> {
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id).ok_or("No such bookmark.")?;
        b.area = if m.is_finite() { m.clamp(0.0, 1e11) } else { 0.0 };
        self.store();
        Ok(())
    }

    /// Sets a spot's note and screenshot; None leaves it as it is.
    pub fn set_details(&mut self, id: u64, note: Option<&str>, shot: Option<&str>) -> Result<(), String> {
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id).ok_or("No such bookmark.")?;
        if let Some(s) = shot {
            let ok = s.is_empty() || s.split_once('/').is_some_and(|(src, name)| matches!(src, "shots" | "saved") && crate::gallery::valid_name(name));
            if !ok {
                return Err("That isn't one of your screenshots.".into());
            }
            if b.shot != s {
                b.look = Look { icons: std::mem::take(&mut b.look.icons), ..Look::default() };
            }
            b.shot = s.to_owned();
        }
        if let Some(n) = note {
            b.note = n.chars().filter(|c| !c.is_control() || *c == '\n').take(500).collect::<String>().trim().to_owned();
        }
        self.store();
        Ok(())
    }

    pub fn delete(&mut self, id: u64) {
        self.trip_remove(id);
        // One the app put there: it stays away at the next visit too.
        if let Some(b) = self.saved.bookmarks.iter().find(|b| b.id == id && !b.found.is_empty()) {
            self.saved.found_hidden.push(b.found.clone());
        }
        self.saved.bookmarks.retain(|b| b.id != id);
        if self.saved.target == Some(id) {
            self.saved.target = None;
        }
        self.store();
    }

    pub fn set_target(&mut self, id: Option<u64>) -> Result<(), String> {
        if let Some(id) = id {
            if !self.saved.bookmarks.iter().any(|b| b.id == id) {
                return Err("No such bookmark.".into());
            }
        }
        self.saved.target = id;
        self.store();
        Ok(())
    }

    /// Steps the target through the bookmarks (newest first order as listed). Returns its name.
    pub fn step_target(&mut self, by: i64) -> Option<String> {
        debug_assert!(!self.on_trip(), "a trip steps through its own stops");
        let n = self.saved.bookmarks.len() as i64;
        if n == 0 {
            return None;
        }
        let cur = self.saved.target.and_then(|t| self.saved.bookmarks.iter().position(|b| b.id == t)).map(|i| i as i64);
        let i = match cur {
            Some(c) => (c + by).rem_euclid(n),
            None if by >= 0 => n - 1,
            None => 0,
        } as usize;
        self.saved.target = Some(self.saved.bookmarks[i].id);
        self.store();
        Some(self.saved.bookmarks[i].name.clone())
    }

    pub fn target(&self) -> Option<&Bookmark> {
        self.saved.target.and_then(|t| self.saved.bookmarks.iter().find(|b| b.id == t))
    }

    /// Distance to the target from the newest fix, and (with two fixes far enough apart) how far
    /// off the way you're moving is, and how fast you're closing.
    pub fn guidance(&self) -> Option<Guidance> {
        let t = self.target()?;
        let last = self.fixes.last()?;
        let spun = self.spin_for(t.pos, t.body_key()).is_some() && !body_local(t.pos);
        let surface = t.surface && !spun && !body_local(t.pos);
        let Some(tp) = self.target_for(t, last) else {
            return Some(Guidance { target: t.name.clone(), distance_m: 0.0, off_deg: None, closing_ms: None, eta_s: None, fix_age_ms: 0, surface, frames_differ: true, bearing_deg: None, turn_deg: None, travel_deg: None });
        };
        // On a calibrated (or planet-centred) body, work in the body's own frame: in star-system
        // numbers the planet's spin would swamp how you walk or fly.
        let lf = |p: Pos, t: i64, b: &str| self.local(p, t, b).map(|l| (l, self.frame_of(p, b)));
        if let (Some((tl, tf)), Some((ll, lfr))) = (lf(t.pos, t.saved_ms, t.body_key()), lf(last.pos, last.at_ms, last.body_key())) {
            if tf == lfr && !tf.is_empty() {
                let to = tl.sub(ll);
                let distance_m = to.len();
                let mut g = Guidance { target: t.name.clone(), distance_m, off_deg: None, closing_ms: None, eta_s: None, fix_age_ms: 0, surface: false, frames_differ: false, bearing_deg: Some(self.bearing(ll, tl)), turn_deg: None, travel_deg: None };
                if let Some(prev) = self.fixes.first().filter(|_| self.fixes.len() == 2) {
                    if let Some((pl, pf)) = lf(prev.pos, prev.at_ms, prev.body_key()) {
                        let moved = ll.sub(pl);
                        let dt = (last.at_ms - prev.at_ms) as f64 / 1000.0;
                        if pf == tf && moved.len() >= 5.0 && dt > 0.0 && last.at_ms - prev.at_ms <= FIX_PAIR_MS && distance_m > 1.0 {
                            let travel = self.bearing(pl, ll);
                            let turn = (g.bearing_deg.unwrap() - travel + 540.0).rem_euclid(360.0) - 180.0;
                            g.turn_deg = Some(turn);
                            g.travel_deg = Some(travel);
                            g.off_deg = Some(turn.abs());
                            let closing = (tl.sub(pl).len() - distance_m) / dt;
                            g.closing_ms = Some(closing);
                            if closing > 0.3 {
                                g.eta_s = Some(distance_m / closing);
                            }
                        }
                    }
                }
                return Some(g);
            }
        }
        let to = tp.sub(last.pos);
        let distance_m = to.len();
        let mut g = Guidance { target: t.name.clone(), distance_m, off_deg: None, closing_ms: None, eta_s: None, fix_age_ms: 0, surface, frames_differ: false, bearing_deg: None, turn_deg: None, travel_deg: None };
        if self.fixes.len() == 2 {
            let prev = &self.fixes[0];
            let moved = last.pos.sub(prev.pos);
            let dt = (last.at_ms - prev.at_ms) as f64 / 1000.0;
            if let Some(tprev) = self.target_for(t, prev) {
                if moved.len() >= MIN_MOVE_M && dt > 0.0 && last.at_ms - prev.at_ms <= FIX_PAIR_MS && distance_m > 1.0 {
                    let cos = (moved.dot(to) / (moved.len() * distance_m)).clamp(-1.0, 1.0);
                    g.off_deg = Some(cos.acos().to_degrees());
                    let before = tprev.sub(prev.pos).len();
                    let closing = (before - distance_m) / dt;
                    g.closing_ms = Some(closing);
                    // Faster than any ship flies: there was a quantum jump in between.
                    if closing > 0.5 && closing < 2_500.0 {
                        g.eta_s = Some(distance_m / closing);
                    }
                }
            }
        }
        Some(g)
    }

    pub fn view(&self, now_ms: i64) -> Value {
        let mut g = self.guidance();
        if let (Some(g), Some(f)) = (g.as_mut(), self.fixes.last()) {
            g.fix_age_ms = now_ms - f.at_ms;
        }
        let bookmarks: Vec<Value> = self
            .saved
            .bookmarks
            .iter()
            .zip(self.deeds_view())
            .map(|(b, deeds)| {
                let mut v = serde_json::to_value(b).unwrap_or(Value::Null);
                v["local"] = json!(self.shown(b.at()));
                v["space"] = json!(is_space(b.body_key()));
                v["body_key"] = json!(b.body_key());
                v["frame"] = json!(self.frame_of(b.pos, b.body_key()));
                v["jump"] = json!(self.is_jump(b));
                v["deeds"] = deeds;
                v
            })
            .collect();
        let prev = (self.fixes.len() == 2).then(|| {
            let f = &self.fixes[0];
            let mut v = serde_json::to_value(f).unwrap_or(Value::Null);
            v["local"] = json!(self.shown(f.at()));
            v["frame"] = json!(self.frame_of(f.pos, f.body_key()));
            v
        });
        let fix = self.fixes.last().map(|f| {
            let mut v = serde_json::to_value(f).unwrap_or(Value::Null);
            v["local"] = json!(self.shown(f.at()));
            v["body_key"] = json!(f.body_key());
            v["frame"] = json!(self.frame_of(f.pos, f.body_key()));
            v["jump"] = json!(self.qt_place(&f.place, f.body_key()));
            v
        });
        let spins: serde_json::Map<String, Value> = self.saved.spins.iter().map(|(k, s)| (k.clone(), json!({ "period_h": s.period_h(), "at_ms": s.at_ms }))).collect();
        json!({
            "spins": spins,
            "qt_places": self.saved.qt_places,
            "calib_log": self.saved.calib_log,
            "spin_detail": self.saved.spins,
            "calibrating": self.calib.as_ref().map(|(b, p)| json!({ "body": b, "count": p.len(), "next_ms": p.last().map(|l| l.1 + CALIB_GAP_MS) })),
            "bookmarks": bookmarks,
            "target": self.saved.target,
            "auto": self.saved.auto,
            "fix": fix,
            "worlds": self.worlds(), "cave_ask": self.cave_ask(), "shore_ask": self.shore_ask(now_ms), "in_cave": self.in_cave(), "filling": self.explore.filling.is_some(), "painted": self.paint_counts(), "fields": self.field_counts(), "people": self.people(),
            "kinds": self.saved.kinds, "been": self.been_view(), "prev": prev,
            "compass_mirror": self.saved.compass_mirror,
            "compass_turn": self.saved.compass_turn,
            "compass_samples": self.saved.compass_samples,
            "trail": self.trail_view(),
            "path": self.recent_view(now_ms),
            "trip": self.trip_view(),
            "guidance": g,
            "aim": self.aim_view(), "space_compass": self.saved.space_compass,
            "sky": self.sky_view(now_ms),
            "heights": self.heights(),
            "galaxy": self.galaxy_view(),
            "found": { "on": !self.saved.found_off, "hidden": self.saved.found_hidden.len(), "heard": self.heard_of() },
        })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Guidance {
    pub target: String,
    pub distance_m: f64,
    /// Angle between the way you moved and the way to the bookmark (0 = straight at it).
    pub off_deg: Option<f64>,
    /// Metres per second towards the bookmark (negative: moving away).
    pub closing_ms: Option<f64>,
    pub eta_s: Option<f64>,
    pub fix_age_ms: i64,
    pub surface: bool,
    /// On a placed planet or moon: compass direction to the waypoint (0 = north pole).
    pub bearing_deg: Option<f64>,
    /// From the way you moved between your last two fixes: + = turn right, - = left.
    pub turn_deg: Option<f64>,
    /// The compass direction you moved in between your last two fixes.
    pub travel_deg: Option<f64>,
    /// One position is measured from a planet's centre and the other is a star-system position:
    /// they can't be compared.
    pub frames_differ: bool,
}

/// A /showlocation position this close to 0,0,0 is taken as measured from the centre of the
/// planet or moon you're on (it turns with it, so it doesn't drift). web/trip/globe.js uses the same.
pub const LOCAL_MAX_M: f64 = 2e7;

pub fn body_local(p: Pos) -> bool {
    let r = p.len();
    r > 1.0 && r < LOCAL_MAX_M
}

impl Guidance {
    /// One spoken line.
    pub fn words(&self) -> String {
        if self.frames_differ {
            return format!("{}: can't tell how far. They are on different planets, in different star systems, or one is on a planet that isn't calibrated.", self.target);
        }
        let mut s = format!("{}: {}", self.target, distance_words(self.distance_m));
        if let Some(b) = self.bearing_deg {
            if let Some(tr) = self.travel_deg {
                s += &format!(". You were going {}", tr.round() as i64);
            }
            s += &format!(". Face {} on your compass", b.round() as i64);
            match self.turn_deg {
                Some(t) if t.abs() < 10.0 => s += ". You're going the right way",
                Some(t) => s += &format!(". Turn {} degrees {}", t.abs().round() as i64, if t > 0.0 { "right" } else { "left" }),
                None => s += ". Walk a few steps and update for left or right",
            }
            if let Some(eta) = self.eta_s {
                s += &format!(", about {} away", time_words(eta));
            }
            return s + ".";
        }
        match (self.off_deg, self.closing_ms) {
            (Some(off), Some(c)) if c > 0.5 => {
                s += &format!(", {} off your course, closing", (off.round() as i64).to_string() + " degrees");
                if let Some(eta) = self.eta_s {
                    s += &format!(", about {} away", time_words(eta));
                }
            }
            (Some(off), Some(_)) => s += &format!(", {} degrees off your course, not closing", off.round() as i64),
            _ => s += ". Take another fix after moving to get a direction",
        }
        if self.surface {
            s += ". Planet spots drift as the planet turns";
        }
        s + "."
    }
}

/// A name for who mapped something: short, on one line.
pub fn clean_by(name: &str) -> String {
    clean_name(name).unwrap_or_default().chars().take(30).collect::<String>().trim().to_owned()
}

fn clean_name(name: &str) -> Option<String> {
    let n: String = name.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_owned();
    (!n.is_empty()).then_some(n)
}

pub fn distance_words(m: f64) -> String {
    if m < 1000.0 {
        format!("{} metres", m.round() as i64)
    } else if m < 1_000_000.0 {
        format!("{:.1} kilometres", m / 1000.0)
    } else if m < 1e9 {
        format!("{} thousand kilometres", ((m / 1e6).round() as i64))
    } else {
        format!("{:.1} gigametres", m / 1e9)
    }
}

/// "40 seconds", "35 minutes", "5 hours 31 minutes", "2 weeks 2 days", "35 years 22 weeks".
pub fn time_words(s: f64) -> String {
    let s = s.max(0.0).round() as i64;
    let many = |n: i64, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    if s < 90 {
        return many(s, "second");
    }
    if s < 5400 {
        return many((s + 30) / 60, "minute");
    }
    // The two biggest units that count.
    const UNITS: [(&str, i64); 5] = [("year", 365 * 86_400), ("week", 7 * 86_400), ("day", 86_400), ("hour", 3_600), ("minute", 60)];
    let i = UNITS.iter().position(|(_, u)| s >= *u).unwrap_or(4);
    let (big, u) = UNITS[i];
    let Some((small, v)) = UNITS.get(i + 1) else { return many(s / u, big) };
    match s % u / v {
        0 => many(s / u, big),
        n => format!("{} {}", many(s / u, big), many(n, small)),
    }
}

/// On or near a planet or moon: altitude is reported only near one.
pub fn near_body(frame: Option<&Value>) -> bool {
    frame.and_then(|f| f.pointer("/vehicle/flight_instruments/altitude")).is_some_and(|v| v.is_number()) || !body(frame).is_empty()
}

/// Known to be in two different star systems: their positions have nothing to do with each other.
fn other_system(a: At, b: At) -> bool {
    !a.system.is_empty() && !b.system.is_empty() && !a.system.eq_ignore_ascii_case(b.system)
}

/// The planet or moon the player is at, or space: in a ship the game gives an altitude only near
/// a planet; on foot, no planet or moon among the location names.
pub fn whereabouts(frame: Option<&Value>) -> String {
    let b = body(frame);
    let path = path(frame);
    if path.is_empty() {
        return b;
    }
    // Ground vehicles and ships that are off have no instruments: then the names decide.
    let space = match frame.and_then(|f| f.pointer("/vehicle/state/flight/instruments")).filter(|v| v.is_object()) {
        Some(i) => !i["altitude"].is_number(),
        None => b.is_empty(),
    };
    if space { space_in(system_of("", &path)) } else { b }
}

/// Planets and moons by id: "Nyx1", "Stanton2b" (game) or "OOC_Stanton_2b_Daymar" (older form).
fn body_id(i: &str) -> bool {
    let t = i.trim_end_matches(|c: char| c.is_ascii_lowercase() && i.len() > 1);
    let digits = t.chars().rev().take_while(char::is_ascii_digit).count();
    let game = digits > 0 && digits <= 2 && t.len() > digits && t[..t.len() - digits].chars().all(|c| c.is_ascii_alphabetic()) && i.len() - t.len() <= 1;
    game || (i.starts_with("OOC_") && i.matches('_').count() >= 2)
}

/// The planet or moon the player is at, from the location names (outermost first: system,
/// planet, moon, then the local place). Planets and moons with an object container id
/// ("OOC_<system>_<n>_<name>") are picked by id. The game's real ids aren't documented, so
/// otherwise: the second entry when there are two (system, planet), else the one before the
/// local place.
pub fn body(frame: Option<&Value>) -> String {
    let Some(h) = frame.and_then(|f| f.pointer("/actor/state/location/hierarchy")).and_then(Value::as_array) else {
        return String::new();
    };
    let name = |l: &Value| l.get("display_name").and_then(Value::as_str).unwrap_or("").to_owned();
    let id = |l: &Value| l.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
    // The first entry is the star system and the next may be the star: never a planet. The real
    // game sends e.g. "Nyx System [NyxSolarSystem] > Nyx [NyxStar] > Nyx I [Nyx1]".
    let system = h.first().map(name).unwrap_or_default();
    let star = |l: &Value| {
        let i = id(l).to_ascii_lowercase();
        i.ends_with("star") || i.contains("solarsystem") || is_system_name(&name(l)) || name(l) == system
    };
    let rest: Vec<&Value> = h.iter().skip(1).filter(|l| !star(l)).collect();
    if let Some(l) = rest.iter().rev().find(|l| body_id(&id(l))) {
        return name(l);
    }
    // Otherwise the first entry after the system and star (a planet), unless it's the only one
    // and looks like a local place we can't tell apart: then still the best guess.
    rest.first().map(|l| name(l)).unwrap_or_default()
}

/// Compass direction from `a` to `b` on a body (both in the body's frame, north = +z).
/// Ways the game's compass could count compared with ours: (mirrored, turned half way round).
const CONVENTIONS: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];

fn convert(d: f64, mirror: bool, turn: bool) -> f64 {
    let d = if mirror { 360.0 - d } else { d };
    (if turn { d + 180.0 } else { d }).rem_euclid(360.0)
}

fn sphere_bearing(a: Pos, b: Pos) -> f64 {
    let ll = |p: Pos| { let r = p.len(); ((p.z / r).asin(), p.y.atan2(p.x)) };
    let ((la1, lo1), (la2, lo2)) = (ll(a), ll(b));
    let y = (lo2 - lo1).sin() * la2.cos();
    let x = la1.cos() * la2.sin() - la1.sin() * la2.cos() * (lo2 - lo1).cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

#[allow(dead_code)]
fn compass_word(d: f64) -> &'static str {
    ["north", "north east", "east", "south east", "south", "south west", "west", "north west"][((d.rem_euclid(360.0) / 45.0).round() as usize) % 8]
}

/// The saved "name [id]" list back into the shape `body` reads.
fn path_frame(path: &[String]) -> Value {
    let h: Vec<Value> = path
        .iter()
        .map(|p| {
            let (n, i) = p.rsplit_once(" [").map(|(n, i)| (n, i.trim_end_matches(']'))).unwrap_or((p.as_str(), ""));
            json!({ "display_name": n, "id": i })
        })
        .collect();
    json!({ "actor": { "state": { "location": { "hierarchy": h } } } })
}

/// Star systems (names only, to keep them out of the planet list).
const SYSTEMS: [&str; 8] = ["Stanton", "Pyro", "Nyx", "Castra", "Terra", "Magnus", "Odin", "Oso"];

pub fn is_system_name(n: &str) -> bool {
    SYSTEMS.iter().any(|s| s.eq_ignore_ascii_case(n.trim()))
}

/// The location names as the game gave them ("name [id]" each, outermost first), kept with a
/// fix so the planet grouping can be checked against what the game really sends.
pub fn path(frame: Option<&Value>) -> Vec<String> {
    frame
        .and_then(|f| f.pointer("/actor/state/location/hierarchy"))
        .and_then(Value::as_array)
        .map(|h| {
            h.iter()
                .map(|l| format!("{} [{}]", l.get("display_name").and_then(Value::as_str).unwrap_or(""), l.get("id").and_then(Value::as_str).unwrap_or("")))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_body() {
        let mut n = Nav::load(None);
        n.fix(Pos { x: 1.0, y: 2.0, z: 3.0 }, "Kudre Ore", "Daymar", false, 0);
        let b = n.save("", "Mining", " Quantanium ").unwrap();
        assert_eq!((b.kind.as_str(), b.ore.as_str(), b.body.as_str(), b.surface), ("mining", "Quantanium", "Daymar", true));
        let c = n.save("", "volcano", "x").unwrap();
        assert_eq!((c.kind.as_str(), c.ore.as_str()), ("other", ""));
        n.set_kind(c.id, "cave", "").unwrap();
        let f = serde_json::json!({"actor":{"state":{"location":{"hierarchy":[
            {"id":"OOC_Stanton","display_name":"Stanton"},{"id":"OOC_Stanton_2_Crusader","display_name":"Crusader"},
            {"id":"OOC_Stanton_2b_Daymar","display_name":"Daymar"},{"id":"Outpost_Stanton_2b_KudreOre","display_name":"Kudre Ore"}]}}}});
        assert_eq!(body(Some(&f)), "Daymar");
        // Ids not in the OOC form: the planet after the system.
        let g = serde_json::json!({"actor":{"state":{"location":{"hierarchy":[
            {"id":"Nyx","display_name":"Nyx"},{"id":"NyxI","display_name":"Nyx I"}]}}}});
        assert_eq!(body(Some(&g)), "Nyx I");
        let sys = serde_json::json!({"actor":{"state":{"location":{"hierarchy":[{"id":"OOC_Nyx_System","display_name":"Nyx"},{"id":"X_1","display_name":"Levski"}]}}}});
        assert_eq!(body(Some(&sys)), "Levski");
        assert!(!by_id(Some(&sys), "Levski") && by_id(Some(&f), "Daymar"));
        let real = serde_json::json!({"actor":{"state":{"location":{"hierarchy":[{"id":"NyxSolarSystem","display_name":"Nyx System"},{"id":"NyxStar","display_name":"Nyx"},{"id":"Nyx1","display_name":"Nyx I"}]}}}});
        assert_eq!(body(Some(&real)), "Nyx I");
        let moon = serde_json::json!({"actor":{"state":{"location":{"hierarchy":[{"id":"StantonSolarSystem","display_name":"Stanton"},{"id":"StantonStar","display_name":"Stanton"},{"id":"Stanton2","display_name":"Crusader"},{"id":"Stanton2b","display_name":"Daymar"},{"id":"Outpost_Kudre","display_name":"Kudre Ore"}]}}}});
        assert_eq!(body(Some(&moon)), "Daymar");
        assert_eq!(body(Some(&path_frame(&["Nyx System [NyxSolarSystem]".into(), "Nyx [NyxStar]".into(), "Nyx I [Nyx1]".into()]))), "Nyx I");
        let only = serde_json::json!({"actor":{"state":{"location":{"hierarchy":[{"id":"OOC_Nyx_System","display_name":"Nyx"}]}}}});
        assert_eq!(body(Some(&only)), "");
        assert_eq!(path(Some(&g)), vec!["Nyx [Nyx]", "Nyx I [NyxI]"]);
        let old: Bookmark = serde_json::from_str(r#"{"id":1,"name":"a","pos":{"x":0,"y":0,"z":0},"saved_ms":0}"#).unwrap();
        assert_eq!(old.kind, "place");
    }

    #[test]
    fn calibrates_a_turning_planet() {
        // A planet at (1e10, 5e9, 0) turning once every 3 hours; you stand still on it.
        let (cx, cy, w) = (1.0e10, 5.0e9, std::f64::consts::TAU / (3.0 * 3600.0));
        let spot = Pos { x: 200_000.0, y: 50_000.0, z: 120_000.0 };
        let at = |t: i64| { let a = w * t as f64 / 1000.0; Pos { x: cx + spot.x * a.cos() - spot.y * a.sin(), y: cy + spot.x * a.sin() + spot.y * a.cos(), z: spot.z } };
        let mut n = Nav::load(None);
        assert!(n.start_calibration("").is_err());
        n.start_calibration("Nyx I").unwrap();
        n.fix(at(0), "", "Nyx I", true, 0);
        assert!(n.calib_due(30_000).is_none(), "still counting down");
        assert!(n.calib_due(60_000).unwrap().contains("2 of 3"));
        assert!(n.calib_due(61_000).is_none(), "said once");
        assert!(n.take_calib_msg().unwrap().1.contains("1 of 3"));
        n.save("Camp", "place", "").unwrap();
        n.fix(at(60_000), "", "Nyx I", true, 60_000);
        n.fix(at(120_000), "", "Nyx I", true, 120_000);
        let (done, msg) = n.take_calib_msg().unwrap();
        assert!(done && msg.contains("3.0 hours"), "{msg}");
        // The spot saved during calibration is fixed on the body now: an hour later, standing
        // at the same spot, it's 0 m away (not the ~600 km a star-system position drifts).
        let camp = n.saved.bookmarks[0].id;
        n.set_target(Some(camp)).unwrap();
        n.fix(at(3_600_000), "", "Nyx I", true, 3_600_000);
        let g = n.guidance().unwrap();
        assert!(g.distance_m < 1.0 && !g.surface && !g.frames_differ, "{g:?}");
        let l = n.local(at(3_600_000), 3_600_000, "Nyx I").unwrap();
        assert!(l.sub(n.local(at(0), 0, "Nyx I").unwrap()).len() < 1.0);
        // A spot from before 0.4.55 (no body name, no location names) counts by its place name.
        n.saved.bookmarks.push(Bookmark { id: 99, name: "Old".into(), pos: at(500_000), place: "Nyx I".into(), surface: false, saved_ms: 500_000, kind: "place".into(), ore: String::new(), body: String::new(), path: Vec::new(), qt: None, note: String::new(), shot: String::new(), found: String::new(), near: false, area: 0.0, pin: false, look: Default::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new() });
        let v = n.view(0);
        assert!(v["bookmarks"].as_array().unwrap().iter().find(|b| b["id"] == 99).unwrap()["local"].is_object());
        assert_eq!(n.saved.calib_log.len(), 1);
        // Found by position even under another name (the game said "Nyx", calibrated as "Nyx I").
        n.saved.bookmarks.push(Bookmark { id: 98, name: "Other name".into(), pos: at(600_000), place: "x".into(), surface: true, saved_ms: 600_000, kind: "cave".into(), ore: String::new(), body: "Nyx".into(), path: vec!["Nyx [Nyx]".into()], qt: None, note: String::new(), shot: String::new(), found: String::new(), near: false, area: 0.0, pin: false, look: Default::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new() });
        let v = n.view(0);
        assert!(v["bookmarks"].as_array().unwrap().iter().find(|b| b["id"] == 98).unwrap()["local"].is_object());
        // Walking on the turning planet: left/right from the way you walked, in the body's frame.
        let walk = |dx: f64, dy: f64, t: i64| { let l = Pos { x: spot.x + dx, y: spot.y + dy, z: spot.z }; let a = w * t as f64 / 1000.0; Pos { x: cx + l.x * a.cos() - l.y * a.sin(), y: cy + l.x * a.sin() + l.y * a.cos(), z: l.z } };
        n.fix(walk(0.0, 0.0, 3_700_000), "", "Nyx I", true, 3_700_000);
        n.fix(walk(-30.0, 0.0, 3_730_000), "", "Nyx I", true, 3_730_000);
        let g = n.guidance().unwrap();
        assert!(g.bearing_deg.is_some() && g.turn_deg.is_some(), "{g:?}");
        assert!((g.turn_deg.unwrap().abs() - 180.0).abs() < 5.0, "walked away from camp: turn around, {g:?}");
        // Walking off between fixes fails the check.
        n.start_calibration("Nyx I").unwrap();
        n.fix(at(4_000_000), "", "Nyx I", true, 4_000_000);
        n.fix(Pos { z: spot.z + 40.0, ..at(4_060_000) }, "", "Nyx I", true, 4_060_000);
        n.fix(at(4_120_000), "", "Nyx I", true, 4_120_000);
        assert!(n.take_calib_msg().unwrap().1.contains("failed"));
    }

    #[test]
    fn reads_showlocation() {
        let p = parse("Coordinates: x:-43498588585.727356 y:-18397314648.922775 z:33676.674324").unwrap();
        assert_eq!((p.x, p.z), (-43498588585.727356, 33676.674324));
        assert!(parse("  Coordinates: x:1 y:2 z:3\r\n").is_some());
        assert!(parse("Coordinates: x:1 y:2").is_none());
        assert!(parse("hello").is_none());
        assert!(parse("Coordinates: x:nan y:2 z:3").is_none());
    }

    #[test]
    fn helmet_number_sets_compass() {
        assert_eq!(convert(90.0, true, false), 270.0);
        assert_eq!(convert(90.0, false, true), 270.0);
        assert_eq!(convert(10.0, true, true), 170.0);
        let mut n = Nav::load(None);
        let r = 1_000_000.0;
        // On the equator (planet-centre numbers), walking towards +y = east in the app's numbers.
        n.fix(Pos { x: r, y: 0.0, z: 0.0 }, "", "Moon", true, 0);
        assert!(n.compass_check(90.0).is_err(), "needs two fixes");
        n.fix(Pos { x: r, y: 50.0, z: 0.0 }, "", "Moon", true, 30_000);
        assert!((n.raw_travel().unwrap() - 90.0).abs() < 1.0);
        n.compass_check(272.0).unwrap();
        assert_eq!(n.saved.compass_mirror, Some(true));
        assert!(!n.saved.compass_turn);
        // A second walk north: the app says 0, the helmet 180 -> turned half way, not mirrored.
        n.compass_reset();
        n.compass_check(270.0).unwrap();
        n.fix(Pos { x: r, y: 50.0, z: 60.0 }, "", "Moon", true, 60_000);
        assert!(n.raw_travel().unwrap() < 1.0);
        n.compass_check(180.0).unwrap();
        assert_eq!((n.saved.compass_mirror, n.saved.compass_turn), (Some(false), true));
        assert_eq!(n.view(0)["trail"].as_array().unwrap().len(), 3);
        n.compass_reset();
        assert_eq!(n.saved.compass_mirror, None);
    }

    #[test]
    fn bookmarks_and_guidance() {
        let mut n = Nav::load(None);
        assert!(n.save("x", "", "").is_err(), "no fix yet");
        n.fix(Pos { x: 0.0, y: 0.0, z: 1e9 }, "Yela", "", false, 0);
        let b = n.save("", "", "").unwrap();
        assert_eq!(b.name, "Yela 1");
        n.set_target(Some(b.id)).unwrap();
        // Fly away 1000 m along x, then back towards it along -x.
        n.fix(Pos { x: 10_000.0, y: 0.0, z: 1e9 }, "", "", false, 100_000);
        n.fix(Pos { x: 9_000.0, y: 0.0, z: 1e9 }, "", "", false, 110_000);
        let g = n.guidance().unwrap();
        assert_eq!(g.distance_m.round(), 9000.0);
        assert!(g.off_deg.unwrap() < 0.1);
        assert!((g.closing_ms.unwrap() - 100.0).abs() < 0.01);
        assert_eq!(g.eta_s.unwrap().round(), 90.0);
        assert!(g.words().contains("0 degrees off your course, closing"), "{}", g.words());
        // Sideways: 90 degrees off, not closing.
        n.fix(Pos { x: 9_000.0, y: 1_000.0, z: 1e9 }, "", "", false, 120_000);
        let g = n.guidance().unwrap();
        assert!((g.off_deg.unwrap() - 90.0 - 6.34).abs() < 0.1, "{:?}", g.off_deg);
        assert!(g.words().contains("not closing"));
        assert_eq!(n.step_target(1).as_deref(), Some("Yela 1"));
        // A planet-centre position can't be compared with a star-system one.
        n.fix(Pos { x: 200_000.0, y: 0.0, z: 0.0 }, "", "Daymar", false, 130_000);
        let g = n.guidance().unwrap();
        assert!(g.frames_differ && g.words().contains("can't tell"));
        n.delete(b.id);
        assert!(n.guidance().is_none());
    }

    fn ship(body: &str, alt: Option<f64>, ground: f64, air: f64, qt: Value) -> Value {
        json!({ "actor": { "state": { "location": { "hierarchy": [{ "id": "NyxSolarSystem", "display_name": "Nyx System" }, { "id": "Nyx1", "display_name": body }] } } },
                "vehicle": { "state": { "quantum_travel": qt, "flight": { "instruments": { "altitude": alt, "radar_altitude": ground, "atmospheric_density": air } } } } })
    }

    #[test]
    fn a_lower_jump_corrects_the_list() {
        let (mut n, q) = (Nav::load(None), |s: &str| json!({ "state": format!("QUANTUM_TRAVEL_STATE_{s}") }));
        n.observe(&ship("Daymar", Some(3_500.0), 3_400.0, 0.1, q("IDLE")), 1_000);
        n.observe(&ship("Daymar", None, 0.0, 0.0, q("TRAVELING")), 2_000);
        assert_eq!((n.heights()["Daymar"]["jump_m"].as_f64(), n.heights()["Daymar"]["jump_from"].as_str()), (Some(3_500.0), Some("seen")));
    }

    #[test]
    fn learns_air_and_jump_height() {
        let mut n = Nav::load(None);
        let idle = json!({ "state": "QUANTUM_TRAVEL_STATE_IDLE" });
        // Air that falls to a tenth every 10 km.
        for (i, alt) in [500.0, 1_000.0, 2_000.0, 4_000.0].into_iter().enumerate() {
            n.observe(&ship("Nyx I", Some(alt), alt, 1.2 * 10f64.powf(-alt / 10_000.0), idle.clone()), i as i64 * 1_000);
        }
        let thin = n.saved.air["Nyx I"].thin_m().unwrap();
        assert!((thin - 10_000.0).abs() < 1.0, "{thin}");
        assert_eq!((n.heights()["Nyx I"]["jump_m"].as_f64(), n.heights()["Nyx I"]["jump_from"].as_str()), (Some(8_900.0), Some("data")));
        n.observe(&ship("Nyx I", Some(9_500.0), 9_000.0, 0.13, idle.clone()), 5_000);
        let going = json!({ "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "destination": { "id": "x", "display_name": "Outpost A" } });
        assert!(n.observe(&ship("Nyx I", None, 0.0, 0.0, going), 6_000));
        assert_eq!(n.heights()["Nyx I"]["jump_m"], 8_900.0, "a jump from higher up says nothing new");
        assert_eq!(n.heights()["Hurston"]["jump_m"], 8_900.0);
        // Out of the jump and low over the planet: the destination is a place there.
        let idle2 = json!({ "state": "QUANTUM_TRAVEL_STATE_IDLE" });
        assert!(n.view(0)["qt_places"]["Outpost A"].is_null());
        assert!(n.observe(&ship("Nyx I", Some(12_000.0), 11_000.0, 0.13, idle2.clone()), 7_000));
        assert_eq!(n.view(0)["qt_places"]["Outpost A"], "Nyx I");
        // A station high above it isn't.
        let up = json!({ "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "destination": { "id": "y", "display_name": "High Station" } });
        n.observe(&ship("Nyx I", None, 0.0, 0.0, up), 8_000);
        n.observe(&ship("Nyx I", Some(140_000.0), 139_000.0, 0.0, idle2), 9_000);
        assert!(n.view(0)["qt_places"]["High Station"].is_null());
        // A location saved at a place you jumped to counts as a jump spot; a cave there doesn't.
        n.fix(Pos { x: 1.0, y: 1e6, z: 0.0 }, "Outpost A", "Nyx I", true, 10_000);
        let a = n.save("", "place", "").unwrap();
        let c = n.save("", "cave", "").unwrap();
        assert!(n.is_jump(&a) && !n.is_jump(&c));
        let base = n.save("", "base", "").unwrap();
        assert!(n.is_jump(&base), "a base there counts too");
        n.delete(base.id);
        // Every type is kept as it is; an unknown one becomes "other".
        for k in KINDS {
            n.set_kind(c.id, k, "").unwrap();
            assert_eq!(n.saved.bookmarks.iter().find(|b| b.id == c.id).unwrap().kind, k);
        }
        n.set_kind(c.id, "castle", "").unwrap();
        assert_eq!(n.saved.bookmarks.iter().find(|b| b.id == c.id).unwrap().kind, "other");
        n.set_kind(c.id, "cave", "").unwrap();
        n.set_jump(a.id, false).unwrap();
        n.set_jump(c.id, true).unwrap();
        assert_eq!(n.view(0)["bookmarks"][0]["jump"], false);
        assert_eq!(n.view(0)["bookmarks"][1]["jump"], true);
        // No air near the ground: a moon without an atmosphere.
        n.observe(&ship("Rock", Some(300.0), 200.0, 0.0, idle), 20_000);
        assert_eq!(n.heights()["Rock"]["airless"], true);
        assert!(n.heights()["Rock"]["thin_m"].is_null());
    }
}
