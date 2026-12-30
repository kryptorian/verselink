//! "Nearing your marker. Cut the engines in 10 seconds", a countdown, and "Cut engines now".
//! It only speaks. Cutting the engines is the player's own key or "engines off": telemetry never
//! presses anything.
//!
//! Only for a waypoint in space: near a planet a ship without engines falls. The game gives no
//! position between two /showlocation, so where you are is an estimate: flying, from the last fix,
//! the course of the last two, and the speed since; in quantum travel, from the distance left to
//! the destination, along the line of the jump.

use serde_json::Value;

use crate::{
    copilot::duration_words,
    limits::Limits,
    nav::{Guidance, Pos},
};

/// Further off course than this, flying on wouldn't bring you near.
const MAX_OFF_DEG: f64 = 10.0;
const COUNT_FROM: u32 = 5;
/// A new fix has to put the marker this much further away before it's all said again.
const AGAIN_S: f64 = 10.0;

/// The marker and the last fix, in star-system metres.
#[derive(Debug, Clone)]
pub struct Way {
    pub id: u64,
    pub name: String,
    pub marker: Pos,
    pub fix: Pos,
    pub fix_ms: i64,
    /// From the last fix; without two fixes the course isn't known.
    pub guidance: Option<Guidance>,
    /// Where the quantum jump goes, when it's a saved spot.
    pub destination: Option<Pos>,
}

/// One thing to say: the alert (messages.rs) and its words.
pub type Line = (&'static str, Vec<(&'static str, String)>);

#[derive(Default)]
pub struct Approach {
    marker: u64,
    fix_ms: i64,
    /// Metres flown since the last fix.
    flown: f64,
    last: Option<i64>,
    jumping: bool,
    /// There was a jump since the last fix, so it says nothing about now.
    lost: bool,
    /// Fixes taken during this jump, with the distance that was left.
    marks: Vec<(Pos, f64)>,
    /// Left at the start of the jump, and the last point the speed was measured from.
    start_left: f64,
    since: Option<(i64, f64)>,
    rate: Option<f64>,
    near: bool,
    count: u32,
    done: bool,
}

impl Approach {
    fn again(&mut self) {
        (self.near, self.count, self.done) = (false, COUNT_FROM + 1, false);
    }

    /// Call with every frame; `now` in milliseconds on a clock that never jumps.
    pub fn step(&mut self, f: &Value, way: Option<&Way>, now: i64, lim: &Limits) -> Vec<Line> {
        let num = |p: &str| f.pointer(p).and_then(Value::as_f64).filter(|v| v.is_finite());
        let dt = self.last.map_or(0.0, |t| ((now - t) as f64 / 1000.0).clamp(0.0, 2.0));
        self.last = Some(now);
        let speed = num("/vehicle/state/flight/instruments/speed").unwrap_or(0.0);
        let left = num("/vehicle/state/quantum_travel/remaining_distance_m").unwrap_or(0.0);
        let jumping = f.pointer("/vehicle/state/quantum_travel/state").and_then(Value::as_str) == Some("QUANTUM_TRAVEL_STATE_TRAVELING");
        if jumping != self.jumping {
            self.jumping = jumping;
            self.lost |= !jumping;
            self.marks.clear();
            (self.start_left, self.since, self.rate) = (left, None, None);
            self.again();
        }
        self.flown += speed * dt;
        self.start_left = self.start_left.max(left);
        let Some(w) = way else {
            self.marker = 0;
            return vec![];
        };
        if w.id != self.marker {
            self.marker = w.id;
            self.again();
        }
        if w.fix_ms != self.fix_ms {
            (self.fix_ms, self.flown, self.lost) = (w.fix_ms, 0.0, false);
            if jumping && left > 0.0 {
                self.marks.push((w.fix, left));
            }
        }
        let secs = if jumping { self.in_quantum(w, left, now, lim) } else { self.flying(w, f, speed) };
        self.words(w, secs.map(|s| s - lim.get("cut_lead")), lim)
    }

    /// Seconds to the nearest point to the marker, in normal flight.
    fn flying(&self, w: &Way, f: &Value, speed: f64) -> Option<f64> {
        let near_planet = f.pointer("/vehicle/state/flight/instruments/altitude").is_some_and(Value::is_number);
        let g = w.guidance.as_ref().filter(|g| !g.frames_differ)?;
        let off = g.off_deg.filter(|o| *o <= MAX_OFF_DEG)?;
        (!near_planet && !self.lost && speed > 20.0).then(|| (g.distance_m * off.to_radians().cos() - self.flown) / speed)
    }

    /// The same in a jump that passes near the marker.
    fn in_quantum(&mut self, w: &Way, left: f64, now: i64, lim: &Limits) -> Option<f64> {
        match self.since {
            Some((t, l)) if now - t >= 250 => {
                let r = (l - left) / ((now - t) as f64 / 1000.0);
                self.rate = Some(r);
                self.since = Some((now, left));
            }
            None => self.since = Some((now, left)),
            _ => {}
        }
        // The line of the jump: two fixes on the way, or from the last fix before it to the
        // destination (if its length fits what the game says is left).
        let (from, to, end_left) = match self.marks.as_slice() {
            [.., a, b] if b.0.sub(a.0).len() > 1000.0 => (a.0, b.0, b.1),
            _ => {
                let d = w.destination?;
                let long = d.sub(w.fix).len();
                if self.lost || !self.marks.is_empty() || (long - self.start_left).abs() > long * 0.1 {
                    return None;
                }
                (w.fix, d, 0.0)
            }
        };
        let way = to.sub(from);
        let along = w.marker.sub(to).dot(way) / way.len(); // past `to` when positive
        let gap = w.marker.sub(to);
        let miss = (gap.dot(gap) - along * along).max(0.0).sqrt();
        let at_marker = end_left - along; // what is left when you pass it
        let rate = self.rate.filter(|r| *r > 100.0)?;
        // At the end of the jump the drive stops by itself.
        (miss <= lim.get("cut_miss") * 1000.0 && at_marker > rate).then(|| (left - at_marker) / rate)
    }

    fn words(&mut self, w: &Way, secs: Option<f64>, lim: &Limits) -> Vec<Line> {
        let Some(t) = secs else { return vec![] };
        let notice = lim.get("cut_notice");
        if t > notice + AGAIN_S {
            self.again();
        }
        if self.done || t > notice {
            return vec![];
        }
        if t <= 0.1 {
            self.done = true;
            // Set or found out too late: no word about a point well behind you.
            return if t > -2.0 { vec![("cut_now", vec![])] } else { vec![] };
        }
        let n = t.ceil() as u32;
        if !self.near {
            self.near = true;
            if t > f64::from(COUNT_FROM) {
                return vec![("cut_near", vec![("place", w.name.clone()), ("time", duration_words(t))])];
            }
        }
        if n <= COUNT_FROM && n < self.count {
            self.count = n;
            return vec![("cut_count", vec![("n", n.to_string())])];
        }
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn guidance(distance_m: f64, off: f64) -> Guidance {
        Guidance { target: "Rock".into(), distance_m, off_deg: Some(off), closing_ms: None, eta_s: None, fix_age_ms: 0, surface: false, frames_differ: false, bearing_deg: None, turn_deg: None, travel_deg: None }
    }
    fn way(distance: f64, off: f64, fix_ms: i64) -> Way {
        let o = Pos { x: 0.0, y: 0.0, z: 0.0 };
        Way { id: 1, name: "Rock".into(), marker: Pos { x: distance, ..o }, fix: o, fix_ms, guidance: Some(guidance(distance, off)), destination: None }
    }
    fn ship(speed: f64, altitude: Option<f64>) -> Value {
        json!({ "vehicle": { "state": { "flight": { "instruments": { "speed": speed, "altitude": altitude } } } } })
    }
    fn jump(left: f64) -> Value {
        json!({ "vehicle": { "state": { "quantum_travel": { "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "remaining_distance_m": left }, "flight": { "instruments": { "speed": 1.0 } } } } })
    }
    fn say(l: Vec<Line>, t: i64, out: &mut Vec<(i64, String)>) {
        for (id, v) in l {
            out.push((t, if id == "cut_count" { v[0].1.clone() } else { id.into() }));
        }
    }
    const ALL: [&str; 7] = ["cut_near", "5", "4", "3", "2", "1", "cut_now"];
    fn words(o: &[(i64, String)]) -> Vec<&str> {
        o.iter().map(|x| x.1.as_str()).collect()
    }

    #[test]
    fn counts_down_while_flying() {
        let lim = Limits::default();
        let (mut a, mut out) = (Approach::default(), vec![]);
        // 30 km at 1000 m/s: there after 30 s, told `cut_lead` earlier.
        for t in (0..40_000).step_by(50) {
            say(a.step(&ship(1000.0, None), Some(&way(30_000.0, 2.0, 7)), t, &lim), t, &mut out);
        }
        assert_eq!(words(&out), ALL);
        let want = 30_000.0 - lim.get("cut_lead") * 1000.0;
        assert!((out[6].0 as f64 - want).abs() < 200.0, "{out:?}");
        assert!((out[6].0 - out[5].0 - 1000).abs() < 200);
        // A new fix nearby doesn't start it again; one far away does.
        let mut more = vec![];
        for t in (40_000..41_000).step_by(50) {
            say(a.step(&ship(1000.0, None), Some(&way(900.0, 2.0, 8)), t, &lim), t, &mut more);
        }
        assert!(more.is_empty(), "{more:?}");
        for t in (41_000..80_000).step_by(50) {
            say(a.step(&ship(1000.0, None), Some(&way(30_000.0, 2.0, 9)), t, &lim), t, &mut more);
        }
        assert_eq!(words(&more), ALL);
    }

    #[test]
    fn stays_quiet_when_it_should() {
        let lim = Limits::default();
        for (f, w) in [
            (ship(1000.0, None), Some(way(10_000.0, 40.0, 7))), // off course
            (ship(1000.0, Some(900.0)), Some(way(10_000.0, 1.0, 7))), // near a planet: you'd fall
            (ship(5.0, None), Some(way(100.0, 1.0, 7))),
            (json!({}), Some(way(100.0, 1.0, 7))),
            (ship(1000.0, None), None),
        ] {
            let mut a = Approach::default();
            let n: usize = (0..20_000).step_by(50).map(|t| a.step(&f, w.as_ref(), t, &lim).len()).sum();
            assert_eq!(n, 0, "{f}");
        }
        // After a jump the last fix is from before it.
        let mut a = Approach::default();
        a.step(&jump(5e9), Some(&way(30_000.0, 1.0, 7)), 0, &lim);
        let n: usize = (50..60_000).step_by(50).map(|t| a.step(&ship(1000.0, None), Some(&way(30_000.0, 1.0, 7)), t, &lim).len()).sum();
        assert_eq!(n, 0);
    }

    #[test]
    fn a_jump_that_passes_the_marker() {
        let lim = Limits::default();
        let o = Pos { x: 0.0, y: 0.0, z: 0.0 };
        // 60 million km in 60 s, with the marker two thirds of the way and `aside` off the line.
        let run = |dest: Option<Pos>, aside: f64, two_fixes: bool| {
            let (mut a, mut out) = (Approach::default(), vec![]);
            for t in (0..60_000i64).step_by(50) {
                let x = 1e6 * t as f64;
                let taken = if two_fixes { [(0, 0), (5_000, 1), (10_000, 2)].into_iter().filter(|k| k.0 <= t).last().unwrap() } else { (0, 0) };
                let w = Way { marker: Pos { x: 4e10, y: aside, z: 0.0 }, fix: Pos { x: 1e6 * taken.0 as f64, ..o }, fix_ms: 7 + taken.1, destination: dest, ..way(4e10, 0.0, 7) };
                // Before the jump there's a fix too.
                if t == 0 {
                    a.step(&ship(0.0, None), Some(&w), -50, &lim);
                }
                say(a.step(&jump(6e10 - x), Some(&w), t, &lim), t, &mut out);
            }
            out
        };
        let end = Pos { x: 6e10, ..o };
        for out in [run(Some(end), 1e6, false), run(None, 1e6, true)] {
            assert_eq!(words(&out), ALL);
            assert!((out[6].0 as f64 - (40_000.0 - lim.get("cut_lead") * 1000.0)).abs() < 400.0, "{out:?}");
        }
        assert!(run(Some(end), 1e9, false).is_empty()); // passes too far away
        assert!(run(None, 1e6, false).is_empty()); // nothing says where the jump goes
        assert!(run(Some(Pos { x: 9e10, ..o }), 1e6, false).is_empty()); // the last fix is an old one
    }
}
