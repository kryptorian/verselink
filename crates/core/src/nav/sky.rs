//! Where you are and where you're heading on the map of space, between two /showlocation. The game
//! gives no position or direction there, so: the way from the fix before the last one to the last is
//! your direction, and your speed moves you on along it. The g-meter is one number without a
//! direction, but it still tells when your way bends: g that doesn't show up as a change of speed
//! turns you. So the app can't follow a turn, but it knows that there was one, and says so instead
//! of showing you in the wrong place.

use super::*;

/// The way has to be this long to give a direction.
const LEG_M: f64 = 30.0;
/// Faster than ships fly: a quantum jump.
const JUMP_MS: f64 = 2_500.0;
/// Speed and g are compared over this long, so single frames don't count.
const WINDOW_MS: i64 = 500;
/// No telemetry for this long: nobody knows what happened meanwhile.
const GAP_MS: i64 = 15_000;
/// Turned further than this, the direction no longer holds.
const BENT_DEG: f64 = 25.0;
/// Below the first you're standing still; setting off again (above the second) can go anywhere.
const STILL_MS: f64 = 3.0;
const OFF_MS: f64 = 20.0;
const G: f64 = 9.81;

#[derive(Clone, Debug, Default)]
pub(super) struct Sky {
    /// The fix this counts from.
    at_ms: i64,
    /// Metres flown along the direction, and how far to the side you may be by now.
    m: f64,
    side_m: f64,
    /// Degrees the way has bent since the fix (added up, so at most this much).
    turned: f64,
    /// Metres since the last turning.
    straight_m: f64,
    /// Why the direction no longer holds ("turn", "stop", "jump", "gap", "seat"), and metres since.
    bent: Option<&'static str>,
    after_m: f64,
    /// The way into the fix wasn't straight or had a jump in it.
    rough: bool,
    jumped: bool,
    still: bool,
    speed: f64,
    last_ms: i64,
    /// What the g-meter shows when nothing pulls.
    rest_g: Option<f64>,
    /// The comparison running: since when, the speed then, g added up, frames.
    window: Option<(i64, f64, f64, u32)>,
}

impl Sky {
    fn lose(&mut self, why: &'static str) {
        if self.bent.is_none() {
            (self.bent, self.after_m) = (Some(why), 0.0);
        }
    }

    /// Call when there is a new fix.
    fn start(&mut self, at_ms: i64) {
        let flown = self.m + self.after_m;
        *self = Self {
            at_ms,
            rough: self.turned >= BENT_DEG && self.straight_m < flown * 0.75,
            jumped: self.bent == Some("jump"),
            still: self.speed < STILL_MS,
            speed: self.speed,
            last_ms: self.last_ms,
            rest_g: self.rest_g,
            ..Default::default()
        };
    }

    fn step(&mut self, frame: &Value, now_ms: i64) {
        let gap = now_ms - std::mem::replace(&mut self.last_ms, now_ms);
        if gap > GAP_MS && now_ms - self.at_ms > GAP_MS {
            self.lose("gap");
        }
        let dt = gap.clamp(0, GAP_MS) as f64 / 1000.0;
        let Some(ship) = frame.pointer("/vehicle/state") else {
            // The ship may fly on without you at the controls; the game no longer says how fast.
            if self.speed > OFF_MS {
                self.lose("seat");
            }
            (self.speed, self.window) = (0.0, None);
            return;
        };
        let ins = |k: &str| ship.pointer(&format!("/flight/instruments/{k}")).and_then(Value::as_f64);
        let v = ins("speed").unwrap_or(0.0).max(0.0);
        if ship.pointer("/quantum_travel/state").and_then(Value::as_str) == Some("QUANTUM_TRAVEL_STATE_TRAVELING") || v > JUMP_MS {
            // Counts over a turn before it: the place is another one now.
            (self.bent, self.after_m, self.speed, self.window) = (Some("jump"), 0.0, 0.0, None);
            return;
        }
        let way = (self.speed + v) / 2.0 * dt;
        self.speed = v;
        if self.still && v > OFF_MS {
            self.still = false;
            self.lose("stop");
        } else if v < STILL_MS {
            self.still = true;
        }
        self.straight_m += way;
        if self.bent.is_some() {
            self.after_m += way;
        } else {
            self.m += way;
            self.side_m += 2.0 * (self.turned.to_radians() / 2.0).sin() * way;
        }
        let Some(g) = ins("g_meter/current").map(f64::abs) else {
            self.window = None;
            return;
        };
        let rest = self.rest_g.map_or(g, |r| r.min(g));
        self.rest_g = Some(rest);
        let (from, v0, sum, n) = self.window.unwrap_or((now_ms, v, 0.0, 0));
        self.window = Some((from, v0, sum + g, n + 1));
        if now_ms - from < WINDOW_MS {
            return;
        }
        let s = (now_ms - from) as f64 / 1000.0;
        let pull = (sum + g) / f64::from(n + 1);
        self.window = Some((now_ms, v, 0.0, 0));
        if s > 3.0 {
            return;
        }
        let (all, along) = ((pull - rest) * G, ((v - v0) / s).abs());
        // Speeding up and braking show on the g-meter too; only what's clearly more turns you.
        if v < STILL_MS || all <= along * 1.25 + 1.5 {
            return;
        }
        self.turned += ((all * all - along * along).sqrt() / v.max(OFF_MS) * s).to_degrees();
        self.straight_m = 0.0;
        if self.turned >= BENT_DEG {
            self.lose("turn");
        }
    }
}

impl Nav {
    /// Call with every frame. True when you're under way on the map of space.
    pub fn sky_step(&mut self, frame: &Value, now_ms: i64) -> bool {
        let Some(f) = self.fixes.last() else { return false };
        if self.sky.at_ms != f.at_ms {
            self.sky.start(f.at_ms);
        }
        if body_local(f.pos) {
            return false;
        }
        self.sky.step(frame, now_ms);
        true
    }

    /// The direction you flew into the last fix (star-system directions).
    pub(super) fn sky_way(&self) -> Option<Pos> {
        let [a, b] = self.fixes.as_slice() else { return None };
        let (moved, ms) = (b.pos.sub(a.pos), b.at_ms - a.at_ms);
        let l = moved.len();
        let flew = b.heading.is_some() && !body_local(a.pos) && !other_system(a.at(), b.at()) && ms <= FIX_PAIR_MS;
        let jumped = l > JUMP_MS * (ms as f64 / 1000.0).max(0.5) || (self.sky.at_ms == b.at_ms && self.sky.jumped);
        (flew && !jumped && l >= LEG_M).then(|| Pos { x: moved.x / l, y: moved.y / l, z: moved.z / l })
    }

    /// Metres flown on from the last fix in the same direction; None: turned, jumped or stopped since.
    pub(super) fn flown_on(&self) -> Option<f64> {
        let f = self.fixes.last()?;
        if self.sky.at_ms != f.at_ms {
            return Some(0.0);
        }
        (self.sky.bent.is_none() && !(self.sky.rough && self.sky.m >= 500.0)).then_some(self.sky.m)
    }

    /// The way from the fix before the last one to the last, a quantum trip too: only good for which way
    /// you roughly face when `sky_way` can't say.
    fn came(&self) -> Option<Pos> {
        let [a, b] = self.fixes.as_slice() else { return None };
        let moved = b.pos.sub(a.pos);
        let l = moved.len();
        let there = !body_local(a.pos) && !other_system(a.at(), b.at()) && b.at_ms - a.at_ms <= FIX_PAIR_MS;
        (there && l >= LEG_M).then(|| Pos { x: moved.x / l, y: moved.y / l, z: moved.z / l })
    }

    /// For the pages: the last fix on the map of space, and how you have moved since.
    pub fn sky_view(&self, now_ms: i64) -> Option<Value> {
        let f = self.fixes.last().filter(|f| !body_local(f.pos))?;
        let system = system_of(f.body_key(), &f.path);
        if system.is_empty() && !is_space(f.body_key()) {
            return None;
        }
        let s = Some(&self.sky).filter(|s| s.at_ms == f.at_ms).cloned().unwrap_or_default();
        // Your way here, back to the last quantum jump.
        let mut next = (f.pos, f.at_ms);
        let path: Vec<Pos> = self
            .track
            .iter()
            .rev()
            .take(12)
            .take_while(|p| now_ms - p.at_ms <= 2 * 3_600_000)
            .filter(|p| !body_local(p.pos) && system_of(p.body_key(), &p.path) == system)
            .take_while(|p| {
                let s = (next.1 - p.at_ms) as f64 / 1000.0;
                let flown = next.0.sub(p.pos).len() <= JUMP_MS * s.max(0.5);
                next = (p.pos, p.at_ms);
                flown
            })
            .map(|p| p.pos)
            .collect();
        Some(json!({
            "space": space_in(system), "at_ms": f.at_ms, "pos": f.pos, "way": self.sky_way(), "came": self.came(), "rough": s.rough,
            "m": s.m, "side_m": s.side_m, "turned": s.turned, "bent": s.bent, "after_m": s.after_m, "speed": s.speed, "g": s.rest_g.is_some(),
            "path": path.into_iter().rev().collect::<Vec<_>>(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ship(speed: f64, g: f64) -> Value {
        json!({ "vehicle": { "state": { "flight": { "instruments": { "speed": speed, "heading": 90.0, "g_meter": { "current": g } } } } } })
    }
    fn at(n: &mut Nav, p: (f64, f64, f64), t: i64) {
        n.fix(Pos { x: p.0, y: p.1, z: p.2 }, "", "Space (Pyro)", false, t);
        n.set_fix_heading(Some(90.0));
    }
    /// Flies `s` seconds at 20 frames a second; speed and g by the seconds gone.
    fn fly(n: &mut Nav, t: &mut i64, s: f64, f: impl Fn(f64) -> (f64, f64)) -> Value {
        for i in 1..=(s * 20.0) as i64 {
            *t += 50;
            let (v, g) = f(i as f64 / 20.0);
            assert!(n.sky_step(&ship(v, g), *t));
        }
        n.sky_view(*t).unwrap()
    }
    fn near(v: &Value, want: f64, by: f64) {
        assert!((v.as_f64().unwrap() - want).abs() <= by, "{v} instead of {want}");
    }

    #[test]
    fn two_fixes_give_the_way_and_speed_moves_you_on() {
        let (mut n, mut t) = (Nav::load(None), 1_000_000);
        at(&mut n, (3e10, 1e10, 0.0), t);
        fly(&mut n, &mut t, 10.0, |_| (300.0, 0.0));
        assert!(n.sky_view(t).unwrap()["way"].is_null(), "one position says nothing about the direction");
        at(&mut n, (3e10 + 2400.0, 1e10 + 1800.0, 0.0), t);
        let v = fly(&mut n, &mut t, 20.0, |_| (300.0, 0.02));
        near(&v["way"]["x"], 0.8, 1e-9);
        near(&v["way"]["y"], 0.6, 1e-9);
        near(&v["m"], 6000.0, 20.0);
        assert!(v["bent"].is_null() && v["side_m"].as_f64().unwrap() < 1.0 && v["space"] == "Space (Pyro)", "{v}");
        // Speeding up straight pulls g too, but it's no turn.
        let v = fly(&mut n, &mut t, 10.0, |s| (300.0 + 40.0 * s, 40.0 / G));
        assert!(v["bent"].is_null() && v["turned"].as_f64().unwrap() < 5.0, "{v}");
        near(&v["m"], 6000.0 + 3000.0 + 2000.0, 60.0);
    }

    #[test]
    fn g_without_a_change_of_speed_is_a_turn() {
        let (mut n, mut t) = (Nav::load(None), 1_000_000);
        at(&mut n, (3e10, 1e10, 0.0), t);
        fly(&mut n, &mut t, 10.0, |_| (400.0, 0.0));
        at(&mut n, (3e10 + 4000.0, 1e10, 0.0), t);
        fly(&mut n, &mut t, 5.0, |_| (400.0, 0.0));
        // 4 g at 400 m/s: 5.6 degrees a second.
        let v = fly(&mut n, &mut t, 2.0, |_| (400.0, 4.0));
        near(&v["turned"], 11.2, 3.0);
        assert!(v["bent"].is_null());
        let v = fly(&mut n, &mut t, 8.0, |_| (400.0, 4.0));
        assert_eq!(v["bent"], "turn");
        let m = v["m"].as_f64().unwrap();
        let v = fly(&mut n, &mut t, 3.0, |_| (400.0, 0.0));
        near(&v["m"], m, 0.1);
        assert!(v["after_m"].as_f64().unwrap() > 3000.0, "{v}");
        // Taken right after that turn, the line between the two isn't the way you fly now.
        at(&mut n, (3e10 + 7000.0, 1e10 + 3000.0, 0.0), t);
        let v = fly(&mut n, &mut t, 1.0, |_| (400.0, 0.0));
        assert!(v["rough"] == true && v["bent"].is_null(), "{v}");
    }

    #[test]
    fn a_stop_a_jump_or_leaving_the_seat_ends_it() {
        let start = || {
            let (mut n, mut t) = (Nav::load(None), 1_000_000);
            at(&mut n, (3e10, 1e10, 0.0), t);
            fly(&mut n, &mut t, 5.0, |_| (200.0, 0.0));
            at(&mut n, (3e10 + 1000.0, 1e10, 0.0), t);
            fly(&mut n, &mut t, 1.0, |_| (200.0, 0.0));
            (n, t)
        };
        let (mut n, mut t) = start();
        let v = fly(&mut n, &mut t, 5.0, |_| (0.0, 0.0));
        assert!(v["bent"].is_null(), "standing still is still on the line");
        assert_eq!(fly(&mut n, &mut t, 2.0, |_| (100.0, 0.0))["bent"], "stop");
        let (mut n, mut t) = start();
        fly(&mut n, &mut t, 2.0, |_| (5e7, 0.0));
        at(&mut n, (3.1e10, 1e10, 0.0), t + 600_000);
        let v = n.sky_view(t).unwrap();
        assert!(v["way"].is_null(), "a jump is no line to fly on along");
        near(&v["came"]["x"], 1.0, 1e-9);
        let (mut n, t) = start();
        n.sky_step(&json!({ "vehicle": null }), t + 50);
        assert_eq!(n.sky_view(t).unwrap()["bent"], "seat");
        let (mut n, t) = start();
        n.sky_step(&ship(200.0, 0.0), t + 60_000);
        assert_eq!(n.sky_view(t).unwrap()["bent"], "gap");
    }
}
