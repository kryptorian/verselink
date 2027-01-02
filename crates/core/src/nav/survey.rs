//! A mapping mission: a square of a planet's ground to make a clear picture of. First the player flies lines over it,
//! from waypoint to waypoint; then they say where there is water, and it runs over all the low ground that hangs
//! together with it. Ground nobody measured yet, above all between two waters, becomes the next waypoint. The
//! result is only shown until the player puts it on the planet's map (paint.rs).
//! The order of trust: what the player painted, then what was measured, then the ground in between.
use super::{
    areas::Plan,
    heights::{ll, on_ball, pools, ship_heights},
    paint::{Ground, Said},
    *,
};
use std::collections::{BTreeSet, VecDeque};

/// Squares across the area.
const N: usize = 60;
/// How wide an area can be, in metres, and how many lines are flown over it.
const SIZE_M: std::ops::RangeInclusive<f64> = 4_000.0..=200_000.0;
const LINES: std::ops::RangeInclusive<usize> = 3..=12;
/// Interpolated ground may be this much off at a shore.
const SHORE_M: f64 = 3.0;
/// Water this much over the sea is a lake with a level of its own; ground so far under that isn't in the lake.
const LAKE_M: f64 = 10.0;
const DROP_M: f64 = 15.0;
/// The same place, when the player clicks it again or answers.
const MARKS: usize = 40;
/// Smaller low ground isn't asked about, in squares; and so many questions and gaps at a time.
const LOW_LEAST: usize = 8;
const ASKS: usize = 4;
const GAPS: usize = 4;
/// Points for the mapper game.
const POINT: u64 = 40;
const GAP: u64 = 80;
const DONE: u64 = 400;
/// Looked at this often.
const EVERY_MS: i64 = 500;

type At = (f64, f64);

/// A waypoint of the mission, in metres east and north of its middle.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Stop {
    at: At,
    #[serde(default)]
    done: bool,
    /// Not on a line: here two waters may meet, or nothing is known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    gap: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Survey {
    body: String,
    /// The middle of the area, as a position at a time: a new calibration moves longitudes.
    pos: Pos,
    t: i64,
    size: f64,
    lines: usize,
    stops: Vec<Stop>,
    /// Where the player said there is water, and where there is none.
    #[serde(default)]
    water: Vec<At>,
    #[serde(default)]
    dry: Vec<At>,
    /// How high the sea stands, if the player moved it.
    #[serde(default)]
    level: Option<f64>,
    /// The spot that stands at the waypoint of now.
    #[serde(default)]
    spot: Option<u64>,
    /// When the result was put on the map.
    #[serde(default)]
    applied: i64,
    /// What was put there, to tell a new result.
    #[serde(default)]
    had: u64,
    #[serde(default)]
    points: u64,
    #[serde(default)]
    paid: bool,
    #[serde(default = "yes")]
    voice: bool,
    #[serde(skip)]
    looked: i64,
    #[serde(skip)]
    too_high: bool,
}
fn yes() -> bool {
    true
}

/// Something to say, and points for the mapper game.
#[derive(Debug, Default, PartialEq)]
pub struct SurveyNews {
    pub say: Option<String>,
    pub title: String,
    pub text: String,
    pub points: u64,
}

/// How much is known about a square.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Known {
    No,
    Between,
    Measured,
}

/// The ground of an area in squares, row by row from the south-west.
struct Field {
    cell: f64,
    h: Vec<f32>,
    known: Vec<Known>,
    said: Vec<Ground>,
}

/// Where the water runs.
#[derive(Default)]
struct Flood {
    /// How far each square is from where the water started, in squares; -1: dry.
    wet: Vec<i32>,
    level: f64,
    auto: f64,
    /// Waters that don't hang together, by their squares.
    waters: Vec<Vec<usize>>,
    /// Low ground that may be water too: its middle, how wide it is and its height.
    low: Vec<(At, f64, f64)>,
    gaps: Vec<Gap>,
}

struct Gap {
    at: At,
    /// The way between the two waters; empty: ground nobody knows.
    way: Vec<At>,
}

impl Field {
    fn middle(&self, i: usize) -> At {
        let m = |k: usize| (k as f64 + 0.5 - N as f64 / 2.0) * self.cell;
        (m(i % N), m(i / N))
    }
    fn square(&self, (x, y): At) -> Option<usize> {
        let k = |v: f64| (v / self.cell + N as f64 / 2.0).floor();
        let (i, j) = (k(x), k(y));
        let ok = |v: f64| (0.0..N as f64).contains(&v);
        (ok(i) && ok(j)).then(|| j as usize * N + i as usize)
    }
    fn beside(i: usize) -> impl Iterator<Item = usize> {
        let (x, y) = ((i % N) as i32, (i / N) as i32);
        [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().map(move |(a, b)| (x + a, y + b)).filter(|(a, b)| (0..N as i32).contains(a) && (0..N as i32).contains(b)).map(|(a, b)| b as usize * N + a as usize)
    }

    /// `ground`: measured heights around [x, y, metres]; each tells the ground up to `reach` away, and for sure up to `near`.
    fn new(size: f64, ground: &[(f64, f64, f64)], said: impl Fn(At) -> Ground, near: f64, reach: f64) -> Self {
        let mut f = Self { cell: size / N as f64, h: vec![0.0; N * N], known: vec![Known::No; N * N], said: vec![Ground::Open; N * N] };
        for i in 0..N * N {
            let p = f.middle(i);
            f.said[i] = said(p);
            let (mut sum, mut all, mut next) = (0.0, 0.0, f64::INFINITY);
            for g in ground {
                let d2 = (g.0 - p.0).powi(2) + (g.1 - p.1).powi(2);
                if d2 < reach * reach {
                    // The nearest ones decide.
                    let w = (d2 + 1_600.0).powi(-2);
                    (sum, all, next) = (sum + w * g.2, all + w, next.min(d2));
                }
            }
            if all > 0.0 {
                f.h[i] = (sum / all) as f32;
                f.known[i] = if next <= near * near { Known::Measured } else { Known::Between };
            }
        }
        f
    }

    /// Low enough for water that stands at `level`, and nobody said otherwise.
    fn lets(&self, i: usize, level: f64, lake: bool) -> bool {
        match self.said[i] {
            Ground::Water => true,
            Ground::Land | Ground::Shore(_) => false,
            Ground::Open => self.known[i] != Known::No && f64::from(self.h[i]) <= level + SHORE_M && (!lake || f64::from(self.h[i]) >= level - DROP_M),
        }
    }

    /// Lets the water run from `from`, over ground up to the sea's level; a lake in the hills has its own.
    fn flood(&self, from: &[At], not: &[At], level: Option<f64>, checked: &[At], near: f64, spacing: f64) -> Flood {
        let mut start: Vec<usize> = from.iter().filter_map(|p| self.square(*p)).collect();
        let painted: Vec<usize> = (0..N * N).filter(|i| self.said[*i] == Ground::Water).collect();
        let height = |i: &usize| (self.known[*i] != Known::No).then(|| f64::from(self.h[*i]));
        // The sea is the lowest water; painted water on a slope goes by its lowest ground.
        let low = start.iter().chain(&painted).filter_map(height).fold(f64::INFINITY, f64::min);
        let auto = if low.is_finite() { if low.abs() <= LAKE_M { low.max(0.0) } else { low } } else { 0.0 }.round();
        let mut out = Flood { wet: vec![-1; N * N], level: level.unwrap_or(auto), auto, ..Flood::default() };
        // Painted water runs on from its edge too, but only where it is as low as the sea.
        start.extend(painted.iter().filter(|i| height(i).is_some_and(|h| h <= out.level + SHORE_M)));
        let mut lakes: Vec<(usize, f64)> = Vec::new();
        let mut next: VecDeque<usize> = VecDeque::new();
        for i in start {
            match height(&i) {
                Some(h) if h > out.level + LAKE_M => lakes.push((i, h)),
                _ if out.wet[i] < 0 => { out.wet[i] = 0; next.push_back(i); }
                _ => {}
            }
        }
        self.run(&mut out.wet, next, out.level, false);
        for (i, h) in lakes {
            if out.wet[i] < 0 {
                out.wet[i] = 0;
                self.run(&mut out.wet, VecDeque::from([i]), h, true);
            }
        }
        for i in painted {
            out.wet[i] = out.wet[i].max(0);
        }
        out.waters = self.parts(|i| out.wet[i] >= 0);
        // Low ground that the water didn't reach.
        let dry: BTreeSet<usize> = not.iter().filter_map(|p| self.square(*p)).collect();
        let mut low: Vec<Vec<usize>> = self.parts(|i| out.wet[i] < 0 && self.said[i] == Ground::Open && self.lets(i, out.level, false)).into_iter().filter(|c| c.len() >= LOW_LEAST && !c.iter().any(|i| dry.contains(i))).collect();
        low.sort_by_key(|c| std::cmp::Reverse(c.len()));
        out.low = low.iter().take(ASKS).map(|c| {
            let h = c.iter().map(|i| f64::from(self.h[*i])).sum::<f64>() / c.len() as f64;
            (self.middle(self.inner(c)), (c.len() as f64).sqrt() * self.cell, h.round())
        }).collect();
        out.gaps = self.gaps(&out, checked, near, spacing);
        out
    }

    fn run(&self, wet: &mut [i32], mut next: VecDeque<usize>, level: f64, lake: bool) {
        while let Some(i) = next.pop_front() {
            for j in Self::beside(i) {
                if wet[j] < 0 && self.lets(j, level, lake) {
                    wet[j] = wet[i] + 1;
                    next.push_back(j);
                }
            }
        }
    }

    /// Squares that hang together.
    fn parts(&self, is: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
        let (mut seen, mut out) = (vec![false; N * N], Vec::new());
        for s in 0..N * N {
            if seen[s] || !is(s) {
                continue;
            }
            seen[s] = true;
            let (mut all, mut k) = (vec![s], 0);
            while k < all.len() {
                for j in Self::beside(all[k]) {
                    if !seen[j] && is(j) {
                        seen[j] = true;
                        all.push(j);
                    }
                }
                k += 1;
            }
            out.push(all);
        }
        out
    }

    /// The square of a patch closest to its middle.
    fn inner(&self, c: &[usize]) -> usize {
        let (x, y) = c.iter().map(|i| self.middle(*i)).fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
        let m = (x / c.len() as f64, y / c.len() as f64);
        *c.iter().min_by(|a, b| apart(self.middle(**a), m).total_cmp(&apart(self.middle(**b), m))).unwrap()
    }

    /// Where two waters may meet, for no measured ground stands between them; then ground nobody knows.
    fn gaps(&self, f: &Flood, checked: &[At], near: f64, spacing: f64) -> Vec<Gap> {
        let mut out: Vec<Gap> = Vec::new();
        let seen = |p: At| checked.iter().any(|c| apart(*c, p) < near.max(self.cell * 1.5));
        // Not through a place the player has looked at, nor through measured or named land.
        let shut: Vec<bool> = (0..N * N).map(|i| matches!(self.said[i], Ground::Land | Ground::Shore(_)) || f.wet[i] < 0 && (self.known[i] == Known::Measured || seen(self.middle(i)))).collect();
        let mut of = vec![usize::MAX; N * N];
        let mut big: Vec<&Vec<usize>> = f.waters.iter().filter(|w| w.len() >= 3).collect();
        big.sort_by_key(|w| std::cmp::Reverse(w.len()));
        for (n, w) in big.iter().enumerate() {
            w.iter().for_each(|i| of[*i] = n);
        }
        let most = ((spacing * 1.6 / self.cell) as i32).max(3);
        let mut met: BTreeSet<(usize, usize)> = BTreeSet::new();
        for n in 0..big.len().min(12) {
            let mut from = vec![usize::MAX; N * N];
            let mut far = vec![-1i32; N * N];
            let mut next: VecDeque<usize> = big[n].iter().copied().collect();
            big[n].iter().for_each(|i| far[*i] = 0);
            while let Some(i) = next.pop_front() {
                if of[i] != usize::MAX && of[i] != n {
                    let pair = (n.min(of[i]), n.max(of[i]));
                    if met.insert(pair) {
                        let (mut way, mut k) = (vec![i], i);
                        while from[k] != usize::MAX {
                            k = from[k];
                            way.push(k);
                        }
                        out.push(Gap { at: self.middle(way[way.len() / 2]), way: way.into_iter().map(|i| self.middle(i)).collect() });
                    }
                    continue;
                }
                if far[i] > most {
                    continue;
                }
                for j in Self::beside(i) {
                    if far[j] < 0 && !shut[j] {
                        (far[j], from[j]) = (far[i] + 1, i);
                        next.push_back(j);
                    }
                }
            }
        }
        out.sort_by_key(|g| g.way.len());
        out.truncate(GAPS);
        // The middle of the widest unknown ground, one after the other.
        let empty: Vec<usize> = (0..N * N).filter(|i| self.known[*i] == Known::No && self.said[*i] == Ground::Open && f.wet[*i] < 0).collect();
        while out.len() < GAPS {
            let known = |p: At| (0..N * N).filter(|i| self.known[*i] != Known::No).map(|i| apart(self.middle(i), p)).fold(f64::INFINITY, f64::min);
            let room = |p: At| out.iter().map(|g| apart(g.at, p)).fold(known(p), f64::min);
            let best = empty.iter().step_by(1 + empty.len() / 300).map(|i| (room(self.middle(*i)), *i)).filter(|(d, i)| *d > self.cell * 2.5 && out.iter().all(|g| apart(g.at, self.middle(*i)) > spacing) && !seen(self.middle(*i))).max_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, i)) = best else { break };
            out.push(Gap { at: self.middle(i), way: Vec::new() });
        }
        out
    }

    /// How much of the area is known, 0 to 1.
    fn share(&self) -> f64 {
        self.known.iter().filter(|k| **k != Known::No).count() as f64 / (N * N) as f64
    }
}

fn apart(a: At, b: At) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The lines over the area, to and fro, from the corner nearest to `from`; a line over known ground is left out.
fn lines(size: f64, n: usize, from: At, known: impl Fn(At) -> bool) -> Vec<Stop> {
    let gap = size / n as f64;
    let row = |k: usize| (k as f64 + 0.5) * gap - size / 2.0;
    // So that the last heights still reach the edge.
    let end = size / 2.0 - gap * 0.35;
    let (up, mut right) = (from.1 <= 0.0, from.0 <= 0.0);
    let mut out = Vec::new();
    for k in 0..n {
        let y = row(if up { k } else { n - 1 - k });
        let there = (0..20).filter(|i| known((end * (f64::from(*i) / 9.5 - 1.0), y))).count();
        if there >= 17 {
            continue;
        }
        let (a, b) = if right { (-end, end) } else { (end, -end) };
        out.extend([a, b].map(|x| Stop { at: (x, y), done: false, gap: String::new() }));
        right = !right;
    }
    out
}

impl Survey {
    fn spacing(&self) -> f64 {
        self.size / self.lines as f64
    }
    /// A height tells for sure what is this near, and the ground in between up to this far.
    fn near(&self) -> f64 {
        (self.size / N as f64 * 1.1).max(350.0)
    }
    fn reach(&self) -> f64 {
        (self.spacing() * 0.55).max(700.0)
    }
    /// Close enough to a waypoint.
    fn there(&self) -> f64 {
        (self.spacing() * 0.12).clamp(400.0, 2_000.0)
    }
    fn now(&self) -> Option<usize> {
        self.stops.iter().position(|s| !s.done)
    }
}

impl Nav {
    fn survey_plan(&self, s: &Survey) -> Option<Plan> {
        Some(Plan::around(ll(self.local(s.pos, s.t, &s.body)?), self.saved.spins.get(&s.body)?.r_m))
    }

    /// The ground and the water of the mission as they are now.
    fn survey_field(&self, s: &Survey, now_ms: i64) -> Option<(Plan, Field)> {
        let plan = self.survey_plan(s)?;
        let (half, zero) = (s.size / 2.0, self.zero(&s.body));
        let far = half + s.reach();
        let (m, r) = (plan.middle, self.saved.spins.get(&s.body)?.r_m);
        let here = on_ball(m.0, m.1, r);
        let ground: Vec<(f64, f64, f64)> = self.placed(&s.body).0.iter().filter(|p| p.ground && super::heights::flat(here, p.at) < far * 1.5).map(|p| { let (x, y) = plan.flat(ll(p.at)); (x, y, p.h - zero) }).filter(|p| p.0.abs() < far && p.1.abs() < far).collect();
        let paint: Vec<(At, f64, Ground, Option<f64>)> = self.paint_near(&s.body, m.0, m.1, half * 1.5 / r, s.applied, now_ms).into_iter().map(|Said { lat, lon, r: wide, what, level }| (plan.flat((lat, lon)), wide * r, what, level.map(|h| h - zero))).collect();
        // Where a ship stood is land, unless the player painted it since.
        let stood: Vec<(At, f64)> = self.dry(&s.body).into_iter().map(|[a, o, w]| (plan.flat((a, o)), (w * r).min(super::heights::DRY_M * 2.0))).collect();
        let said = |p: At| {
            let on = paint.iter().rev().find(|(c, w, ..)| apart(*c, p) < *w).map(|(c, _, what, _)| match what {
                Ground::Shore(way) => if (p.0 - c.0) * way.sin() + (p.1 - c.1) * way.cos() > 0.0 { Ground::Water } else { Ground::Land },
                w => *w,
            });
            on.filter(|g| *g != Ground::Open).unwrap_or(if stood.iter().any(|(c, w)| apart(*c, p) < *w) { Ground::Land } else { Ground::Open })
        };
        let mut f = Field::new(s.size, &ground, said, s.near(), s.reach());
        // Ground measured since that stands out of painted water isn't water.
        for i in 0..N * N {
            if f.said[i] != Ground::Water || f.known[i] != Known::Measured {
                continue;
            }
            let p = f.middle(i);
            if paint.iter().rev().find(|(c, w, ..)| apart(*c, p) < *w).and_then(|m| m.3).is_some_and(|l| f64::from(f.h[i]) > l + super::paint::OUT_M) {
                f.said[i] = Ground::Open;
            }
        }
        Some((plan, f))
    }

    fn survey_flood(s: &Survey, f: &Field) -> Flood {
        let checked: Vec<At> = s.stops.iter().filter(|x| x.done && !x.gap.is_empty()).map(|x| x.at).collect();
        f.flood(&s.water, &s.dry, s.level, &checked, s.near(), s.spacing())
    }

    /// Begins a mission around a place: `lat`, `lon` in radians.
    pub fn survey_start(&mut self, body: &str, lat: f64, lon: f64, size: f64, n: usize, now_ms: i64) -> Result<String, String> {
        let spin = *self.saved.spins.get(body).ok_or(format!("Calibrate {body} first: only then the app knows where you fly."))?;
        if !(lat.abs() <= 1.5 && lon.is_finite()) || !SIZE_M.contains(&size) || !LINES.contains(&n) {
            return Err("Pick a place for the area, away from the poles.".into());
        }
        self.survey_end();
        let mut s = Survey { body: body.to_owned(), pos: spin.to_system(on_ball(lat, lon, spin.r_m), now_ms), t: now_ms, size, lines: n, stops: Vec::new(), water: Vec::new(), dry: Vec::new(), level: None, spot: None, applied: 0, had: 0, points: 0, paid: false, voice: true, looked: 0, too_high: false };
        let (plan, f) = self.survey_field(&s, now_ms).ok_or(format!("Calibrate {body} first."))?;
        let from = self.explore.place(now_ms).filter(|p| p.0 == body).map_or((-size, -size), |(_, a, o, _)| plan.flat((a, o)));
        s.stops = lines(size, n, from, |p| f.square(p).is_some_and(|i| f.known[i] != Known::No));
        let count = s.stops.len();
        self.saved.survey = Some(s);
        self.survey_lead(now_ms)?;
        self.store();
        Ok(if count == 0 { "This area is mapped already. Click the water on the preview.".into() } else { format!("Mission started: {count} waypoints. Fly from one to the next, lower than 3 kilometres over the ground.") })
    }

    /// Puts the waypoint on the next place of the mission.
    pub fn survey_lead(&mut self, now_ms: i64) -> Result<(), String> {
        let Some(mut s) = self.saved.survey.take() else { return Err("No mission.".into()) };
        let r = self.lead(&mut s, now_ms);
        self.saved.survey = Some(s);
        self.store();
        r
    }

    fn lead(&mut self, s: &mut Survey, now_ms: i64) -> Result<(), String> {
        let old = s.spot.filter(|id| self.saved.bookmarks.iter().any(|b| b.id == *id));
        let Some(i) = s.now() else {
            old.into_iter().for_each(|id| self.delete(id));
            s.spot = None;
            return Ok(());
        };
        let plan = self.survey_plan(s).ok_or(format!("Calibrate {} first.", s.body))?;
        let (lat, lon) = plan.back(s.stops[i].at);
        let id = match old {
            Some(id) => id,
            None => self.pin_at(&s.body, lat, lon, now_ms)?,
        };
        let pos = self.saved.spins[&s.body].to_system(self.on_ground(&s.body, lat, lon, None), now_ms);
        if let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.id == id) {
            b.name = if s.stops[i].gap.is_empty() { format!("Survey point {} of {}", i + 1, s.stops.len()) } else { "Survey: the gap".into() };
            // From the ship's numbers in part, so never for friends.
            (b.pos, b.saved_ms, b.kind, b.flown, b.pin) = (pos, now_ms, "other".into(), true, true);
        }
        s.spot = Some(id);
        self.set_target(Some(id))
    }

    /// The spot that stands at the mission's waypoint.
    pub(super) fn survey_spot(&self) -> Option<u64> {
        self.saved.survey.as_ref().and_then(|s| s.spot)
    }

    /// Ends the mission; what was put on the map stays.
    pub fn survey_end(&mut self) {
        if let Some(id) = self.saved.survey.take().and_then(|s| s.spot) {
            self.delete(id);
        }
        self.store();
    }

    /// What the player does on the page.
    pub fn survey_do(&mut self, v: &Value, now_ms: i64) -> Result<(String, Option<SurveyNews>), String> {
        let num = |k: &str| v[k].as_f64().filter(|n| n.is_finite());
        let at = num("x").zip(num("y"));
        let mut s = self.saved.survey.take().ok_or("No mission.")?;
        let mut news = None;
        let half = s.size / 2.0;
        let inside = at.filter(|p| p.0.abs() <= half && p.1.abs() <= half);
        let r = match v["do"].as_str().unwrap_or("") {
            // A click on the preview: water here, or not any more.
            "water" | "dry" => inside.ok_or("That's outside the area.".to_owned()).and_then(|p| {
                let (cell, wet) = (half / N as f64 * 3.0, v["do"] == "water");
                let was = s.water.len();
                s.water.retain(|q| apart(*q, p) > cell);
                s.dry.retain(|q| apart(*q, p) > cell);
                if wet && s.water.len() < was {
                    return Ok("Took that water off.".into());
                }
                let list = if wet { &mut s.water } else { &mut s.dry };
                if list.len() >= MARKS {
                    return Err(format!("{MARKS} marks at most."));
                }
                list.push(p);
                Ok(if wet { "Water runs from here over all the low ground around." } else { "No water here, then." }.into())
            }),
            "level" => { s.level = num("h").map(|h| h.round()); Ok(String::new()) }
            "voice" => { s.voice = v["on"] == true; Ok(String::new()) }
            // The waypoint counts as flown over, or all of them.
            "skip" => { if let Some(i) = s.now() { s.stops[i].done = true; } self.lead(&mut s, now_ms).map(|()| "On to the next one.".into()) }
            "enough" => { s.stops.iter_mut().for_each(|x| x.done = true); self.lead(&mut s, now_ms).map(|()| "Now mark the water.".into()) }
            "lead" => self.lead(&mut s, now_ms).map(|()| "Your waypoint is the next place of the mission.".into()),
            "gap" => match inside {
                Some(p) => {
                    let what = if v["meet"] == true { "meet" } else { "open" };
                    let far = s.size / N as f64 * 2.0;
                    s.stops.retain(|x| x.done || x.gap.is_empty() || apart(x.at, p) > far);
                    let i = s.now().unwrap_or(s.stops.len());
                    s.stops.insert(i, Stop { at: p, done: false, gap: what.into() });
                    self.lead(&mut s, now_ms).map(|()| "The gap is your waypoint. Fly over it lower than 3 kilometres.".into())
                }
                None => Err("That's outside the area.".into()),
            },
            "apply" => self.survey_apply(&mut s, now_ms).map(|(t, n)| { news = n; t }),
            _ => Err("Unknown action.".into()),
        };
        self.saved.survey = Some(s);
        self.store();
        r.map(|t| (t, news))
    }

    /// The result goes on the planet's map as one stroke, in place of the one before.
    fn survey_apply(&mut self, s: &mut Survey, now_ms: i64) -> Result<(String, Option<SurveyNews>), String> {
        let (plan, f) = self.survey_field(s, now_ms).ok_or("Calibrate this planet first.")?;
        let flood = Self::survey_flood(s, &f);
        let wet: BTreeSet<(i32, i32)> = (0..N * N).filter(|i| flood.wet[*i] >= 0 && f.said[*i] != Ground::Water).map(|i| ((i % N) as i32, (i / N) as i32)).collect();
        if wet.is_empty() {
            return Err(if flood.waters.is_empty() { "No water yet: click where it is on the preview." } else { "This water is on your map already." }.into());
        }
        let around = |(x, y): (i32, i32)| [(1, 0), (-1, 0), (0, 1), (0, -1)].map(|(a, b)| (x + a, y + b));
        let water = |c: &(i32, i32)| wet.contains(c) || (0..N as i32).contains(&c.0) && (0..N as i32).contains(&c.1) && flood.wet[c.1 as usize * N + c.0 as usize] >= 0;
        let dry: BTreeSet<(i32, i32)> = wet.iter().flat_map(|c| around(*c)).filter(|c| !water(c)).collect();
        // All water, no shore: one pool over the whole area would reach far out of it.
        let edge: BTreeSet<(i32, i32)> = (-1..=N as i32).flat_map(|k| [(-1, k), (N as i32, k), (k, -1), (k, N as i32)]).collect();
        let r = self.saved.spins[&s.body].r_m;
        let c0 = f.middle(0);
        let dabs: Vec<Value> = pools(&wet, &dry.union(&edge).copied().collect(), f.cell).iter().map(|(x, y, m)| { let (a, o) = plan.back((x + c0.0, y + c0.1)); json!([a, o, m / r, "water", true]) }).collect();
        if s.applied != 0 {
            self.unpaint_at(&s.body, s.applied);
        }
        self.paint(&s.body, &json!(dabs), now_ms)?;
        // Points only for an area that was really looked at, and once.
        let first = !s.paid && f.share() >= 0.6;
        s.paid |= first;
        (s.applied, s.had) = (now_ms, flood.key());
        self.explore_changed();
        let km2 = wet.len() as f64 * f.cell * f.cell / 1e6;
        let news = first.then(|| {
            s.points += DONE;
            SurveyNews { say: Some("Mission complete. The water is on your planet map.".into()), title: "Survey complete".into(), text: format!("{}, {km2:.0} km² of water", s.body), points: DONE }
        });
        Ok((format!("{km2:.0} km² of water are on the map of {}.", s.body), news))
    }

    /// Call with every frame of the real game: whether the waypoint of the mission is mapped.
    pub fn survey_step(&mut self, frame: &Value, now_ms: i64) -> Option<SurveyNews> {
        let s = self.saved.survey.as_mut()?;
        if (now_ms - s.looked).abs() < EVERY_MS {
            return None;
        }
        s.looked = now_ms;
        let s = self.saved.survey.as_ref()?;
        s.now()?;
        let (_, lat, lon, _) = self.explore.place(now_ms).filter(|p| p.0 == s.body)?;
        let here = self.survey_plan(s)?.flat((lat, lon));
        let (there, low) = (s.there(), ship_heights(frame));
        let hit: Vec<usize> = (0..s.stops.len()).filter(|i| !s.stops[*i].done && apart(s.stops[*i].at, here) < there).collect();
        let h = low.map(|(_, h)| (h - self.zero(&s.body)).round());
        let mut s = self.saved.survey.take()?;
        // On foot or in a parked ship without numbers there is no height either, but not for being high.
        let blind = h.is_none() && frame.pointer("/vehicle/state/flight/instruments/altitude").and_then(Value::as_f64).is_none_or(|a| a < 3_000.0);
        let news = if blind { None } else { self.survey_reached(&mut s, &hit, h, now_ms) };
        self.saved.survey = Some(s);
        if news.as_ref().is_some_and(|n| n.points > 0) {
            self.store();
        }
        news
    }

    fn survey_reached(&mut self, s: &mut Survey, hit: &[usize], h: Option<f64>, now_ms: i64) -> Option<SurveyNews> {
        let now = s.now()?;
        if hit.is_empty() {
            s.too_high = false;
            return None;
        }
        let Some(h) = h else {
            let told = std::mem::replace(&mut s.too_high, true);
            return (!told && s.voice).then(|| SurveyNews { say: Some("Too high to measure the ground here. Go lower than three kilometres.".into()), ..SurveyNews::default() });
        };
        s.too_high = false;
        let gap = s.stops[hit[0]].gap.clone();
        let flood = (!gap.is_empty()).then(|| self.survey_field(s, now_ms).map(|(_, f)| Self::survey_flood(s, &f).level)).flatten();
        hit.iter().for_each(|i| s.stops[*i].done = true);
        let (done, all) = (s.stops.iter().filter(|x| x.done).count(), s.stops.len());
        let points = hit.iter().map(|i| if s.stops[*i].gap.is_empty() { POINT } else { GAP }).sum();
        s.points += points;
        // Another waypoint the player set meanwhile stays.
        let mine = self.saved.target.is_none() || self.saved.target == s.spot;
        if mine && (hit.contains(&now) || s.now().is_none()) {
            let _ = self.lead(s, now_ms);
        }
        let (title, mut say) = match (gap.as_str(), flood) {
            ("meet", Some(level)) if h <= level + SHORE_M => ("Gap mapped".to_owned(), format!("The ground here is at {h} metres, low enough: the waters meet.")),
            ("meet", _) => ("Gap mapped".into(), format!("The ground here is at {h} metres, so the waters stay apart.")),
            ("open", _) => ("Gap mapped".into(), format!("Mapped: the ground here is at {h} metres.")),
            _ => (format!("Survey point {done} of {all}"), format!("Point {done} of {all} mapped.")),
        };
        if s.now().is_none() {
            say.push_str(if s.water.is_empty() { " All waypoints done. Now mark the water on the preview." } else { " All waypoints done." });
        }
        Some(SurveyNews { say: s.voice.then_some(say), title, text: format!("{}, ground at {h} m", s.body), points })
    }

    /// For the page.
    pub fn survey_view(&self, now_ms: i64) -> Value {
        let Some(s) = &self.saved.survey else { return json!({ "active": false }) };
        let Some((plan, f)) = self.survey_field(s, now_ms) else { return json!({ "active": true, "body": s.body, "lost": true }) };
        let w = Self::survey_flood(s, &f);
        let code: String = (0..N * N).map(|i| match (f.said[i], f.known[i]) { (Ground::Water, _) => 'w', (Ground::Land | Ground::Shore(_), _) => 'l', (_, Known::Measured) => 'm', (_, Known::Between) => 'e', _ => '.' }).collect();
        let h: Vec<Option<i64>> = (0..N * N).map(|i| (f.known[i] != Known::No).then(|| f64::from(f.h[i]).round() as i64)).collect();
        let geo = |p: At| { let (lat, lon) = plan.back(p); json!({ "x": p.0.round(), "y": p.1.round(), "lat": lat, "lon": lon }) };
        let with = |p: At, more: Value| { let mut v = geo(p); v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); v };
        let now = s.now();
        let known = (0..N * N).filter(|i| f.known[*i] != Known::No).map(|i| f64::from(f.h[i]));
        let (lo, hi) = known.fold((f64::INFINITY, f64::NEG_INFINITY), |a, h| (a.0.min(h), a.1.max(h)));
        let you = self.explore.place(now_ms).filter(|p| p.0 == s.body).map(|(_, a, o, _)| geo(plan.flat((a, o))));
        json!({
            "active": true, "body": s.body, "size": s.size, "n": N, "lat": plan.middle.0, "lon": plan.middle.1, "h": h, "known": code, "wet": w.wet,
            "level": w.level, "auto": w.auto, "own_level": s.level.is_some(), "range": if lo <= hi { json!([lo.floor(), hi.ceil()]) } else { Value::Null },
            "stops": s.stops.iter().enumerate().map(|(i, x)| with(x.at, json!({ "done": x.done, "gap": x.gap, "now": now == Some(i) }))).collect::<Vec<_>>(),
            "water": s.water.iter().map(|p| geo(*p)).collect::<Vec<_>>(), "low": w.low.iter().map(|(p, wide, h)| with(*p, json!({ "wide": wide.round(), "h": h }))).collect::<Vec<_>>(),
            "gaps": w.gaps.iter().map(|g| with(g.at, json!({ "meet": !g.way.is_empty(), "way": g.way.iter().map(|p| [p.0.round(), p.1.round()]).collect::<Vec<_>>() }))).collect::<Vec<_>>(),
            "waters": w.waters.iter().filter(|c| c.len() >= 3).count(), "share": f.share(), "wet_share": w.wet.iter().filter(|x| **x >= 0).count() as f64 / (N * N) as f64,
            "lead": s.spot.is_some() && self.saved.target == s.spot, "applied": s.applied > 0, "same": s.applied > 0 && s.had == w.key(), "points": s.points, "voice": s.voice, "you": you,
        })
    }
}

impl Flood {
    /// The same for the same water.
    fn key(&self) -> u64 {
        self.wet.iter().fold(0xcbf2_9ce4_8422_2325, |k, w| (k ^ u64::from(*w >= 0)).wrapping_mul(0x0100_0000_01b3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_798_000_000_000;
    const SPIN: Spin = Spin { cx: 1e10, cy: 0.0, omega: 1e-4, t_ref_ms: T, at_ms: T, r_m: 295e3, span_s: 0.0 };
    const MID: (f64, f64) = (0.3, 1.0);

    fn nav() -> Nav {
        let mut n = Nav::load(None);
        n.saved.spins.insert("Daymar".into(), SPIN);
        n
    }
    fn frame(h: f64, up: f64) -> Value {
        json!({ "vehicle": { "state": { "name": "Cutlass", "flight": { "instruments": { "altitude": h + up, "radar_altitude": up, "speed": 200.0, "heading": 90.0 } } } } })
    }
    /// A lake land: two basins at sea level, a ridge between them but for a low pass in the north, hills around.
    fn land(x: f64, y: f64) -> f64 {
        let basin = |c: f64| (x - c).hypot(y) < 6_000.0;
        if basin(-7_000.0) || basin(7_000.0) || x.abs() < 3_000.0 && (y - 2_000.0).abs() < 1_500.0 { 0.0 } else { 150.0 }
    }
    fn measure(n: &mut Nav, x: f64, y: f64, t: i64) {
        let (a, o) = Plan::around(MID, SPIN.r_m).back((x, y));
        let h = land(x, y);
        n.height_below("Daymar", &frame(h, 500.0), SPIN.to_system(on_ball(a, o, SPIN.r_m + h), t), t);
    }
    fn fix(n: &mut Nav, x: f64, y: f64, up: f64, t: i64) -> Option<SurveyNews> {
        let (a, o) = Plan::around(MID, SPIN.r_m).back((x, y));
        let f = frame(land(x, y), up);
        n.fix(SPIN.to_system(on_ball(a, o, SPIN.r_m + 500.0), t), "", "Daymar", true, t);
        n.after_fix();
        n.explore_fix(Some(&f));
        n.survey_step(&f, t)
    }
    fn view(n: &Nav) -> Value {
        n.survey_view(T + 10_000_000)
    }

    #[test]
    fn waypoints_lead_over_the_area() {
        let mut n = nav();
        assert!(n.survey_start("Ita", 0.3, 1.0, 30e3, 5, T).is_err() && n.survey_start("Daymar", 0.3, 1.0, 9e9, 5, T).is_err());
        n.survey_start("Daymar", MID.0, MID.1, 30e3, 5, T).unwrap();
        let v = view(&n);
        assert_eq!((v["stops"].as_array().unwrap().len(), n.target().unwrap().name.as_str(), v["share"].as_f64()), (10, "Survey point 1 of 10", Some(0.0)));
        let at = |v: &Value, i: usize| (v["stops"][i]["x"].as_f64().unwrap(), v["stops"][i]["y"].as_f64().unwrap());
        let (x, y) = at(&v, 0);
        assert!(x < 0.0 && y < 0.0, "from the corner");
        // Too high: said once, and not done.
        assert!(fix(&mut n, x, y, 5_000.0, T + 1_000).unwrap().say.unwrap().contains("Too high"));
        assert_eq!(fix(&mut n, x, y, 5_000.0, T + 2_000), None);
        let news = fix(&mut n, x + 200.0, y, 500.0, T + 3_000).unwrap();
        assert_eq!((news.points, news.say.as_deref()), (POINT, Some("Point 1 of 10 mapped.")));
        // One spot that moves on, never one for each waypoint.
        assert!(n.saved.bookmarks.len() == 1 && n.target().unwrap().name == "Survey point 2 of 10");
        // A waypoint of the player's own stays.
        let own = n.save("Home", "base", "").unwrap().id;
        n.set_target(Some(own)).unwrap();
        let (x, y) = at(&v, 1);
        assert!(fix(&mut n, x, y, 500.0, T + 9_000).is_some() && n.target().unwrap().name == "Home");
        n.survey_lead(T + 10_000).unwrap();
        assert_eq!(n.target().unwrap().name, "Survey point 3 of 10");
        n.survey_do(&json!({ "do": "enough" }), T + 11_000).unwrap();
        assert!(n.saved.bookmarks.len() == 1 && n.target().is_none());
        n.survey_end();
        assert_eq!(view(&n)["active"], false);
    }

    /// Flown over in lines, all but the strip between the basins.
    fn flown() -> Nav {
        let mut n = nav();
        n.survey_start("Daymar", MID.0, MID.1, 30e3, 8, T).unwrap();
        for (i, y) in (-7..=7).enumerate() {
            for (j, x) in (-18..=18).enumerate() {
                let (x, y) = (f64::from(x) * 850.0, f64::from(y) * 2_100.0);
                if x.abs() > 3_200.0 || y.abs() > 7_000.0 {
                    measure(&mut n, x, y, T + (i * 100 + j) as i64);
                }
            }
        }
        n.survey_do(&json!({ "do": "enough" }), T + 5_000).unwrap();
        n
    }

    #[test]
    fn water_runs_over_low_ground_and_asks_for_the_gap() {
        let mut n = flown();
        let v = view(&n);
        assert!(v["share"].as_f64().unwrap() > 0.9 && v["waters"] == 0);
        assert_eq!(v["low"].as_array().unwrap().len(), 2, "two low places may be water: {}", v["low"]);
        n.survey_do(&json!({ "do": "water", "x": -7000, "y": 0 }), T + 6_000).unwrap();
        let v = view(&n);
        let wet = |v: &Value, x: f64, y: f64| { let k = |m: f64| (m / 500.0 + 30.0) as usize; v["wet"][k(y) * 60 + k(x)].as_i64().unwrap() >= 0 };
        assert!(wet(&v, -7_000.0, 3_000.0) && !wet(&v, -7_000.0, 9_000.0) && !wet(&v, 7_000.0, 0.0), "{}", v["wet_share"]);
        assert!(v["waters"] == 1 && v["low"].as_array().unwrap().len() == 1);
        n.survey_do(&json!({ "do": "water", "x": 7000, "y": 0 }), T + 7_000).unwrap();
        let v = view(&n);
        assert!(v["waters"] == 2 && v["low"].as_array().unwrap().is_empty());
        let g = v["gaps"][0].clone();
        assert!(g["meet"] == true && g["x"].as_f64().unwrap().abs() < 2_500.0, "{g}");
        // Flown over: the pass is low, and the waters meet.
        n.survey_do(&json!({ "do": "gap", "x": 0, "y": 2000, "meet": true }), T + 8_000).unwrap();
        assert_eq!(n.target().unwrap().name, "Survey: the gap");
        for x in -4..=4 {
            measure(&mut n, f64::from(x) * 800.0, 2_000.0, T + 8_100 + i64::from(x));
        }
        let news = fix(&mut n, 0.0, 2_000.0, 400.0, T + 9_000).unwrap();
        assert!(news.say.unwrap().contains("the waters meet") && news.points == GAP);
        assert_eq!(view(&n)["waters"], 1);
    }

    #[test]
    fn a_ridge_keeps_waters_apart_and_lakes_their_level() {
        let mut n = flown();
        n.survey_do(&json!({ "do": "water", "x": -7000, "y": 0 }), T).unwrap();
        n.survey_do(&json!({ "do": "water", "x": 7000, "y": 0 }), T).unwrap();
        for (i, y) in (-7..=7).enumerate() {
            let (a, o) = Plan::around(MID, SPIN.r_m).back((0.0, f64::from(y) * 900.0));
            n.height_below("Daymar", &frame(90.0, 500.0), SPIN.to_system(on_ball(a, o, SPIN.r_m + 90.0), T + i as i64), T + 7_000 + i as i64);
        }
        let v = view(&n);
        assert!(v["waters"] == 2 && !v["gaps"].as_array().unwrap().iter().any(|g| g["meet"] == true), "{}", v["gaps"]);
        // Higher sea: over the ridge.
        n.survey_do(&json!({ "do": "level", "h": 100 }), T).unwrap();
        assert_eq!(view(&n)["waters"], 1);
        n.survey_do(&json!({ "do": "level", "h": null }), T).unwrap();
        // A lake up on the plateau doesn't run down to the sea.
        let before = view(&n)["wet_share"].as_f64().unwrap();
        n.survey_do(&json!({ "do": "water", "x": 0, "y": 13000 }), T).unwrap();
        let v = view(&n);
        assert!(v["level"] == 0.0 && v["wet_share"].as_f64().unwrap() > before);
    }

    #[test]
    fn the_result_goes_on_the_planet_and_the_players_marks_win() {
        let mut n = flown();
        assert!(n.survey_do(&json!({ "do": "apply" }), T).is_err());
        let p = Plan::around(MID, SPIN.r_m);
        let (a, o) = p.back((-9_000.0, 0.0));
        n.paint("Daymar", &json!([[a, o, 1_200.0 / SPIN.r_m, "land"]]), T + 1).unwrap();
        n.survey_do(&json!({ "do": "water", "x": -6000, "y": 0 }), T + 2).unwrap();
        let (_, news) = n.survey_do(&json!({ "do": "apply" }), T + 3).unwrap();
        assert_eq!(news.unwrap().points, DONE);
        let v = view(&n);
        assert!(v["applied"] == true && v["same"] == true && v["known"].as_str().unwrap().contains('l'));
        let kind = |n: &Nav, x: f64, y: f64| { let (a, o) = p.back((x, y)); n.paint_near("Daymar", a, o, 0.0, 0, T + 4).last().map(|s| s.what == Ground::Water) };
        assert_eq!((kind(&n, -6_000.0, 2_000.0), kind(&n, -9_000.0, 0.0), kind(&n, 0.0, 12_000.0)), (Some(true), Some(false), None));
        // Once more with other water: in place of the first, and no second reward.
        let count = n.painted("Daymar")["dabs"].as_array().unwrap().len();
        let (_, news) = n.survey_do(&json!({ "do": "apply" }), T + 5).unwrap();
        assert!(news.is_none() && n.painted("Daymar")["dabs"].as_array().unwrap().len() == count);
        // All of it at once off again.
        n.unpaint("Daymar").unwrap();
        assert!(n.survey_view(T).is_object());
    }
}
