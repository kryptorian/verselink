//! The mapper game: points and titles for what the player maps, and for flying low and fast. Everything is counted
//! on this PC, from the player's own map (nav/sections.rs) and telemetry, and stays here.
use crate::nav::{section_name, Nav, Tally};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Titles by points: our own.
const RANKS: &[(u64, &str)] = &[
    (0, "Newcomer"), (250, "Scout"), (1_000, "Pathfinder"), (3_000, "Surveyor"), (8_000, "Cartographer"),
    (20_000, "Master cartographer"), (50_000, "Trailblazer"), (120_000, "World maker"),
];
/// How far a section is mapped: from this share on, its word and the points.
const STATES: &[(f64, &str, u64)] = &[(0.01, "scouted", 50), (0.05, "surveyed", 150), (0.2, "charted", 400), (0.5, "mastered", 1_000), (0.9, "complete", 3_000)];
/// Points: one for each of these square metres, for each height, own place and planet.
const AREA_M2: f64 = 5e6;
const HEIGHT: u64 = 2;
const PLACE: u64 = 25;
const PLANET: u64 = 100;

/// A low pass: at least this fast, at most this high; over when higher than OUT_M.
const FAST: f64 = 120.0;
const LOW_M: f64 = 40.0;
const OUT_M: f64 = 60.0;
/// Staying down there counts again after this long; the next pass within CHAIN_MS makes a streak.
const HOLD_MS: i64 = 5_000;
const CHAIN_MS: i64 = 20_000;
/// Falling towards the ground with less than this left, and pulled up.
const PULL_S: f64 = 1.5;
const PULL_MS: f64 = 40.0;
/// Low enough to count as flying over the ground (and to map its heights).
const GROUND_M: f64 = 3_000.0;
/// A streak from this many on gets its totals shown when it ends.
const TOTALS: u32 = 3;
const CALLS: &[(u32, &str)] = &[(2, "Grass cutter"), (3, "Dust raiser"), (5, "Canyon runner"), (7, "Stone skimmer"), (10, "Shadow racer"), (15, "Gravity's rival")];
const SAVE_MS: i64 = 30_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Low passes are called out by voice. Off until the player wants it.
    calls: bool,
    fly_points: u64,
    /// The most points so far: taking something off the map costs none.
    most: u64,
    low_m: f64,
    drive_m: f64,
    passes: u64,
    best_streak: u32,
    best_session: u64,
    lowest_m: Option<f64>,
    fastest_ms: f64,
}

impl Default for Saved {
    fn default() -> Self {
        Self { calls: false, fly_points: 0, most: 0, low_m: 0.0, drive_m: 0.0, passes: 0, best_streak: 0, best_session: 0, lowest_m: None, fastest_ms: 0.0 }
    }
}

#[derive(Default)]
struct Session {
    points0: u64,
    area0: f64,
    low_m: f64,
    drive_m: f64,
    passes: u64,
    streak: u32,
}

/// The pass under way.
struct Pass {
    since: i64,
    seen: i64,
    low: f64,
    fast: f64,
}

/// What the streak under way brought so far.
#[derive(Default)]
struct Run {
    points: u64,
    low: Option<f64>,
    fast: f64,
    /// The best streak before this one.
    best0: u32,
}

#[derive(Default)]
pub struct Mapper {
    saved: Saved,
    path: Option<PathBuf>,
    session: Session,
    counted: BTreeMap<String, ((usize, usize, usize, bool), Tally)>,
    ready: bool,
    pass: Option<Pass>,
    dive: Option<f64>,
    streak: u32,
    streak_ms: i64,
    run: Run,
    last_ms: i64,
    saved_ms: i64,
    dirty: bool,
}

/// Something to show on the overlay, and to say if the player wants call-outs.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub kind: &'static str,
    pub title: String,
    pub text: String,
    pub points: u64,
    pub say: Option<String>,
    /// Numbers for the overlay's drawing: n in a row, m and v of the pass (web/overlay/streaks.js).
    pub more: Value,
}

impl News {
    pub fn json(&self) -> Value {
        json!({ "kind": self.kind, "title": self.title, "text": self.text, "points": self.points, "more": self.more })
    }
}

fn rank(points: u64) -> usize {
    RANKS.iter().rposition(|(p, _)| points >= *p).unwrap_or(0)
}
fn state(share: f64) -> usize {
    STATES.iter().filter(|(s, ..)| share >= *s).count()
}
fn worth(t: &Tally) -> u64 {
    let sections: u64 = t.sections.iter().map(|s| STATES.iter().take(state(*s)).map(|x| x.2).sum::<u64>()).sum();
    (t.area_m2 / AREA_M2) as u64 + t.heights as u64 * HEIGHT + t.places as u64 * PLACE + sections + if t.area_m2 > 0.0 { PLANET } else { 0 }
}
fn grouped(n: u64) -> String {
    let s = n.to_string();
    s.char_indices().flat_map(|(i, c)| (i > 0 && (s.len() - i) % 3 == 0).then_some(',').into_iter().chain([c])).collect()
}

impl Mapper {
    pub fn load(path: PathBuf) -> Self {
        let saved = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { saved, path: Some(path), ..Self::default() }
    }

    fn store(&mut self, now: i64) {
        (self.dirty, self.saved_ms) = (false, now);
        if let Some(p) = &self.path {
            let _ = std::fs::write(p, serde_json::to_vec_pretty(&self.saved).unwrap_or_default());
        }
    }

    fn map_points(&self) -> u64 {
        self.counted.values().map(|c| worth(&c.1)).sum()
    }
    fn area(&self) -> f64 {
        self.counted.values().map(|c| c.1.area_m2).sum()
    }
    /// All points: the map's and those for flying.
    pub fn points(&self) -> u64 {
        self.saved.most.max(self.map_points() + self.saved.fly_points)
    }
    fn session_points(&self) -> u64 {
        self.points().saturating_sub(self.session.points0)
    }
    /// Whether low passes and new titles are spoken.
    pub fn calls(&self) -> bool {
        self.saved.calls
    }

    /// Points for flying come on top of the most there were.
    fn fly(&mut self, points: u64) {
        self.saved.fly_points += points;
        self.saved.most += points;
    }

    /// Points for a step of the mapping mission (nav/survey.rs).
    pub fn survey(&mut self, title: String, text: String, points: u64, now: i64) -> News {
        self.fly(points);
        self.store(now);
        News { kind: "section", title, text, points, say: None, more: Value::Null }
    }

    /// Counts what is on the map now: call after it grew. The first time it only takes stock.
    pub fn count(&mut self, nav: &Nav, now: i64) -> Vec<News> {
        let (had, mut news) = (self.points(), Vec::new());
        for body in nav.mapped_bodies() {
            let key = nav.tally_key(&body);
            if self.counted.get(&body).is_some_and(|c| c.0 == key) {
                continue;
            }
            let new = nav.tally(&body);
            if self.ready {
                let old = self.counted.get(&body).map(|c| c.1.sections.clone()).unwrap_or_default();
                if old.is_empty() && new.area_m2 > 0.0 {
                    news.push(News { kind: "planet", title: body.clone(), text: "First ground on your map".into(), points: PLANET, say: None, more: Value::Null });
                }
                for (i, share) in new.sections.iter().enumerate() {
                    let (a, b) = (state(old.get(i).copied().unwrap_or(0.0)), state(*share));
                    if b > a {
                        let word = STATES[b - 1].1;
                        news.push(News { kind: "section", title: format!("{} {word}", section_name(i)), text: format!("{body}, {}% mapped", (share * 100.0).round()), points: STATES[a..b].iter().map(|s| s.2).sum(), say: Some(format!("{} of {body} {word}.", section_name(i))), more: Value::Null });
                    }
                }
            }
            self.counted.insert(body, (key, new));
        }
        self.saved.most = self.points();
        if !self.ready {
            self.ready = true;
            (self.session.points0, self.session.area0) = (self.points(), self.area());
        } else {
            news.extend(self.risen(had));
        }
        self.dirty |= self.points() != had;
        self.keep(now);
        news
    }

    /// A new title since there were `had` points.
    fn risen(&mut self, had: u64) -> Option<News> {
        self.saved.best_session = self.saved.best_session.max(self.session_points());
        let r = rank(self.points());
        (r > rank(had)).then(|| News { kind: "rank", title: RANKS[r].1.into(), text: format!("New title at {} points", grouped(RANKS[r].0)), points: 0, say: Some(format!("New title: {}.", RANKS[r].1)), more: Value::Null })
    }

    fn keep(&mut self, now: i64) {
        if self.dirty && (now - self.saved_ms).abs() >= SAVE_MS {
            self.store(now);
        }
    }

    /// Every frame of the real game: kilometres over the ground, low passes and pull-ups.
    pub fn step(&mut self, frame: &Value, now: i64) -> Vec<News> {
        let gap = now - std::mem::replace(&mut self.last_ms, now);
        let mut news = Vec::new();
        if self.streak > 0 && now - self.streak_ms > CHAIN_MS {
            // Long ago (the game was closed): no news any more.
            news.extend(self.over(false).filter(|_| now - self.streak_ms < CHAIN_MS * 3));
        }
        let Some(ship) = frame.pointer("/vehicle/state").filter(|s| s.is_object()) else {
            (self.pass, self.dive) = (None, None);
            return news;
        };
        let ins = |k: &str| ship.pointer(&format!("/flight/instruments/{k}")).and_then(Value::as_f64);
        let (v, up, climb) = (ins("speed").unwrap_or(0.0), ins("radar_altitude").filter(|u| *u > 0.0), ins("vertical_speed_indicator").unwrap_or(0.0));
        let kind = ship["type"].as_str().unwrap_or("");
        let jumping = ship.pointer("/quantum_travel/state") == Some(&json!("QUANTUM_TRAVEL_STATE_TRAVELING")) || v > 2_500.0;
        let d = if (0..=2_000).contains(&gap) && !jumping { v * gap as f64 / 1000.0 } else { 0.0 };
        if kind.ends_with("_GROUND") {
            if v > 1.0 {
                self.saved.drive_m += d;
                self.session.drive_m += d;
                self.dirty = true;
            }
            return news;
        }
        if up.is_some_and(|u| u <= GROUND_M) && v > 5.0 && d > 0.0 {
            self.saved.low_m += d;
            self.session.low_m += d;
            self.dirty = true;
        }
        if jumping || kind.ends_with("_BOAT") || gap > 2_000 {
            (self.pass, self.dive) = (None, None);
            return news;
        }
        // Falling fast towards the ground, then up again.
        match (up, self.dive) {
            (Some(u), _) if climb < -PULL_MS && u / -climb < PULL_S => self.dive = Some(self.dive.unwrap_or(9.0).min(u / -climb)),
            (Some(u), Some(left)) if climb > -5.0 && u > 3.0 && v > 20.0 => {
                self.dive = None;
                news.extend(self.passed("Pulled up", format!("{left:.1} s from the ground"), 40, None, now));
            }
            (_, Some(_)) if v < 20.0 => self.dive = None,
            _ => {}
        }
        // Low and fast. No echo for a moment doesn't end it; slowing down down there does, without counting.
        if let Some(p) = &mut self.pass {
            if let Some(u) = up {
                (p.seen, p.low, p.fast) = (now, p.low.min(u), p.fast.max(v));
            }
            let (long, high, lost) = (now - p.since >= HOLD_MS && up.is_some_and(|u| u <= OUT_M), up.is_some_and(|u| u > OUT_M), now - p.seen > 2_000);
            if v < FAST * 0.6 || lost {
                self.pass = None;
            } else if long || high {
                let (low, fast) = (p.low, p.fast);
                self.pass = if high { None } else { Some(Pass { since: now, seen: now, low: LOW_M, fast: v }) };
                let (word, points) = if low < 12.0 { ("Hair's breadth", 50) } else if low < 22.0 { ("Very close", 25) } else { ("Close pass", 10) };
                news.extend(self.passed(word, format!("{} m up at {} m/s", low.round(), fast.round()), points, Some((low, fast)), now));
            }
        } else if let Some(u) = up.filter(|u| *u <= LOW_M && v >= FAST) {
            self.pass = Some(Pass { since: now, seen: now, low: u, fast: v });
        }
        self.keep(now);
        news
    }

    fn passed(&mut self, word: &str, text: String, points: u64, how: Option<(f64, f64)>, now: i64) -> Vec<News> {
        let had = self.points();
        self.streak = if self.streak > 0 && now - self.streak_ms <= CHAIN_MS { self.streak + 1 } else { 1 };
        self.streak_ms = now;
        let points = points * u64::from(self.streak.min(10));
        if self.streak == 1 {
            self.run = Run { best0: self.saved.best_streak, ..Run::default() };
        }
        self.run.points += points;
        self.fly(points);
        self.saved.passes += 1;
        self.session.passes += 1;
        self.session.streak = self.session.streak.max(self.streak);
        self.saved.best_streak = self.saved.best_streak.max(self.streak);
        if let Some((low, fast)) = how {
            self.saved.lowest_m = Some(self.saved.lowest_m.map_or(low, |l| l.min(low)));
            self.saved.fastest_ms = self.saved.fastest_ms.max(fast);
            self.run.low = Some(self.run.low.map_or(low, |l| l.min(low)));
            self.run.fast = self.run.fast.max(fast);
        }
        self.dirty = true;
        let call = CALLS.iter().find(|(n, _)| *n == self.streak || (self.streak > 15 && *n == 15 && self.streak % 5 == 0)).map(|c| c.1);
        let mut out = vec![News {
            kind: "pass",
            title: call.unwrap_or(word).into(),
            text: if self.streak > 1 { format!("{} in a row · {text}", self.streak) } else { text },
            points,
            say: call.map(|c| format!("{c}! {} in a row.", self.streak)).or((self.streak == 1 && points >= 40).then(|| format!("{word}."))),
            more: json!({ "n": self.streak, "call": call.is_some(), "m": how.map(|h| h.0), "v": how.map(|h| h.1), "within_ms": CHAIN_MS }),
        }];
        out.extend(self.risen(had));
        out
    }

    /// The streak is over: its totals, if it was one worth showing.
    fn over(&mut self, crash: bool) -> Option<News> {
        let (n, run) = (std::mem::take(&mut self.streak), std::mem::take(&mut self.run));
        let best = n > run.best0;
        (n >= TOTALS).then(|| News {
            kind: "streak",
            title: "Streak over".into(),
            text: format!("{n} in a row"),
            points: run.points,
            say: Some(format!("Streak over. {n} in a row, {} points.{}", grouped(run.points), if best { " Your best yet." } else { "" })),
            more: json!({ "n": n, "m": run.low, "v": (run.fast > 0.0).then_some(run.fast), "best": best, "crash": crash }),
        })
    }

    /// Crashed or killed: the streak is over and the pass doesn't count.
    pub fn died(&mut self) -> Option<News> {
        (self.pass, self.dive) = (None, None);
        self.over(true)
    }

    /// Near misses in a row now.
    pub fn in_a_row(&self, now: i64) -> u64 {
        if now - self.streak_ms <= CHAIN_MS { self.streak.into() } else { 0 }
    }

    pub fn set(&mut self, v: &Value, now: i64) {
        if let Some(on) = v["calls"].as_bool() {
            self.saved.calls = on;
        }
        if v["restart"] == true {
            self.session = Session { points0: self.points(), area0: self.area(), ..Session::default() };
        }
        self.store(now);
    }

    pub fn view(&self, now: i64) -> Value {
        let (p, s) = (self.points(), &self.saved);
        let r = rank(p);
        let left = CHAIN_MS - (now - self.streak_ms);
        let mut sections: Vec<(f64, Value)> = self.counted.values().flat_map(|(_, t)| t.sections.iter().enumerate().filter(|(_, x)| **x > 0.0005).map(|(i, x)| {
            let n = state(*x);
            (*x, json!({ "body": t.body, "name": section_name(i), "share": x, "state": n.checked_sub(1).map(|k| STATES[k].1), "next": STATES.get(n).map(|k| k.0) }))
        })).collect();
        sections.sort_by(|a, b| b.0.total_cmp(&a.0));
        json!({
            "points": p, "rank": RANKS[r].1, "from": RANKS[r].0, "next": RANKS.get(r + 1).map(|(at, name)| json!({ "at": at, "name": name })),
            "ranks": RANKS.iter().map(|(at, name)| json!([at, name])).collect::<Vec<_>>(),
            "session": { "points": self.session_points(), "area_km2": (self.area() - self.session.area0).max(0.0) / 1e6, "low_km": self.session.low_m / 1e3, "drive_km": self.session.drive_m / 1e3, "passes": self.session.passes, "streak": self.session.streak },
            "all": { "area_km2": self.area() / 1e6, "low_km": s.low_m / 1e3, "drive_km": s.drive_m / 1e3, "passes": s.passes, "streak": s.best_streak, "best": s.best_session, "lowest_m": s.lowest_m, "fastest": s.fastest_ms,
                "heights": self.counted.values().map(|c| c.1.heights).sum::<usize>(), "places": self.counted.values().map(|c| c.1.places).sum::<usize>(), "bodies": self.counted.len() },
            "streak": { "n": if left > 0 { self.streak } else { 0 }, "left_ms": left.max(0) },
            "sections": sections.into_iter().take(40).map(|x| x.1).collect::<Vec<_>>(),
            "settings": { "calls": s.calls },
        })
    }

    /// The status in words, for the copilot.
    pub fn words(&self) -> String {
        let (p, s, area) = (self.points(), &self.session, (self.area() - self.session.area0).max(0.0) / 1e6);
        let r = rank(p);
        let next = RANKS.get(r + 1).map_or(String::new(), |(at, n)| format!(", {} to {n}", grouped(at - p)));
        let mut out = format!("You're a {} with {} points{next}. This session: {} points, {} square kilometers mapped and {} kilometers flown low.", RANKS[r].1, grouped(p), grouped(self.session_points()), grouped(area.round() as u64), grouped((s.low_m / 1e3).round() as u64));
        if s.passes > 0 {
            out += &format!(" {} near miss{}, best streak {}.", s.passes, if s.passes == 1 { "" } else { "es" }, s.streak);
        }
        out + &format!(" Your best session is {} points.", grouped(self.saved.best_session))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ship(v: f64, up: f64, climb: f64) -> Value {
        json!({ "vehicle": { "state": { "type": "VEHICLE_TYPE_SPACESHIP", "flight": { "instruments": { "speed": v, "radar_altitude": up, "vertical_speed_indicator": climb, "altitude": up + 100.0 } } } } })
    }
    /// Flies for `s` seconds.
    fn fly(m: &mut Mapper, t: &mut i64, s: f64, f: &Value) -> Vec<News> {
        (0..(s * 10.0) as i64).flat_map(|_| { *t += 100; m.step(f, *t) }).collect()
    }

    #[test]
    fn low_passes_make_a_streak() {
        let (mut m, mut t) = (Mapper::default(), 1_000_000);
        m.count(&Nav::load(None), t);
        let (low, high) = (ship(200.0, 18.0, 0.0), ship(200.0, 90.0, 0.0));
        assert!(fly(&mut m, &mut t, 1.0, &low).is_empty());
        let one = fly(&mut m, &mut t, 1.0, &high);
        assert_eq!((one.len(), one[0].title.as_str(), one[0].points, one[0].say.clone()), (1, "Very close", 25, None));
        fly(&mut m, &mut t, 1.0, &low);
        let two = fly(&mut m, &mut t, 1.0, &high);
        assert_eq!((two[0].title.as_str(), two[0].points, two[0].say.as_deref()), ("Grass cutter", 50, Some("Grass cutter! 2 in a row.")));
        assert_eq!(m.view(t)["streak"]["n"], 2);
        // Staying low counts every five seconds.
        let on = fly(&mut m, &mut t, 11.0, &low);
        assert_eq!(on.iter().filter(|n| n.kind == "pass").count(), 2);
        // Too long without one: from the start again. Landing down there counts nothing, nor does a crash.
        let end = fly(&mut m, &mut t, 25.0, &high);
        assert_eq!(m.view(t)["streak"]["n"], 0);
        // The pass that ended as it went up, then the totals, once: 25, 50, 75, 100 and 125.
        let end: Vec<_> = end.iter().filter(|n| n.kind == "streak").collect();
        assert_eq!((end.len(), end[0].points, end[0].more.clone()), (1, 375, json!({ "n": 5, "m": 18.0, "v": 200.0, "best": true, "crash": false })));
        fly(&mut m, &mut t, 2.0, &low);
        assert!(fly(&mut m, &mut t, 3.0, &ship(20.0, 5.0, 0.0)).is_empty() && fly(&mut m, &mut t, 1.0, &high).is_empty());
        fly(&mut m, &mut t, 2.0, &low);
        assert_eq!(m.died(), None);
        assert!(fly(&mut m, &mut t, 2.0, &high).is_empty());
        let v = m.view(t);
        // The pass under way when it went up after 11 s counted too.
        assert_eq!((v["all"]["passes"].as_u64(), v["all"]["streak"].as_u64(), v["all"]["lowest_m"].as_f64()), (Some(5), Some(5), Some(18.0)));
        assert!((v["session"]["low_km"].as_f64().unwrap() - 9.6).abs() < 0.5, "{v}");
        assert_eq!(v["points"], v["session"]["points"]);
        assert!(m.words().contains("5 near misses, best streak 5"), "{}", m.words());
    }

    #[test]
    fn a_crash_ends_the_streak_with_its_totals_and_an_old_one_says_nothing() {
        let (mut m, mut t) = (Mapper::default(), 1_000_000);
        let low = ship(200.0, 9.0, 0.0);
        fly(&mut m, &mut t, 16.0, &low);
        let end = m.died().unwrap();
        assert_eq!((end.points, end.more["n"].as_u64(), end.more["crash"].as_bool()), (300, Some(3), Some(true)));
        assert_eq!(m.died(), None);
        fly(&mut m, &mut t, 16.0, &low);
        t += 3_600_000;
        assert!(m.step(&low, t).is_empty() && m.streak == 0);
        // No better than the first one.
        fly(&mut m, &mut t, 16.0, &low);
        assert_eq!(m.died().unwrap().more["best"], false);
    }

    #[test]
    fn pulls_up_just_in_time_but_not_when_landing_or_far_up() {
        let (mut m, mut t) = (Mapper::default(), 1_000_000);
        fly(&mut m, &mut t, 1.0, &ship(300.0, 200.0, -180.0));
        let n = fly(&mut m, &mut t, 1.0, &ship(300.0, 80.0, 20.0));
        assert_eq!((n[0].title.as_str(), n[0].say.as_deref()), ("Pulled up", Some("Pulled up.")));
        fly(&mut m, &mut t, 1.0, &ship(300.0, 900.0, -180.0));
        assert!(fly(&mut m, &mut t, 1.0, &ship(300.0, 800.0, 20.0)).is_empty());
        // Into the ground.
        fly(&mut m, &mut t, 1.0, &ship(300.0, 100.0, -180.0));
        assert!(fly(&mut m, &mut t, 1.0, &ship(0.0, 2.0, 0.0)).is_empty());
        // A ground vehicle's way counts apart, and a quantum jump not at all.
        let mut car = ship(30.0, 1.0, 0.0);
        car["vehicle"]["state"]["type"] = json!("VEHICLE_TYPE_GROUND");
        fly(&mut m, &mut t, 100.0, &car);
        fly(&mut m, &mut t, 10.0, &ship(90_000.0, 20.0, 0.0));
        let v = m.view(t);
        assert!((v["all"]["drive_km"].as_f64().unwrap() - 3.0).abs() < 0.1 && v["all"]["low_km"].as_f64().unwrap() < 2.0, "{v}");
    }

    #[test]
    fn points_titles_and_the_file() {
        assert_eq!((rank(0), rank(249), rank(250), rank(9_999_999)), (0, 0, 1, 7));
        assert_eq!((grouped(7), grouped(1_234), grouped(1_234_567)), ("7".into(), "1,234".into(), "1,234,567".into()));
        let t = Tally { body: "Daymar".into(), area_m2: 1e9, sections: vec![0.06, 0.005], heights: 10, places: 2 };
        assert_eq!(worth(&t), 200 + 20 + 50 + 200 + 100);
        let p = std::env::temp_dir().join(format!("mapper-{}.json", std::process::id()));
        let mut m = Mapper::load(p.clone());
        assert!(!m.calls());
        m.fly(300);
        m.set(&json!({ "calls": true }), 5);
        let m = Mapper::load(p.clone());
        assert_eq!((m.points(), m.calls(), m.view(0)["rank"].clone()), (300, true, json!("Scout")));
        std::fs::remove_file(p).unwrap();
    }
}
