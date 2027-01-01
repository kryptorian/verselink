//! Which way to turn in space. Telemetry has no attitude there, so the app learns it from how you
//! fly: straight ahead between two /showlocation is your nose; after "nose up, don't roll" the next
//! leg shows which way is up for you. With nose and up known, the way to the waypoint is so many
//! degrees right or left, then up or down. Each further leg moves nose and up along, as long as you
//! turn like that and don't roll. A turn that leaves you further off means it's wrong: it learns again.

use super::*;

/// A leg has to be this long to give a direction.
const LEG_M: f64 = 100.0;
/// Faster than ships fly: there was a quantum jump in between.
const JUMP_MS: f64 = 2_500.0;
/// Less than this counts as flying on straight.
const STRAIGHT_DEG: f64 = 12.0;
/// Flights kept to see whether the ship's heading follows its nose in space, and how well they have to agree.
const FLOWN: usize = 12;
const AGREE_DEG: f64 = 8.0;
/// On course: nothing left to learn or to turn.
const ON_COURSE_DEG: f64 = 5.0;

#[derive(Clone, Debug, Default)]
pub(super) struct Aim {
    /// Unit vectors in star-system directions, at the fix taken at `at_ms`.
    nose: Option<Pos>,
    up: Option<Pos>,
    at_ms: i64,
    /// Fixes from before this don't count (started over).
    since_ms: i64,
    /// The last turn made it worse, so it learns again.
    missed: bool,
    /// Where the way to this waypoint began.
    from: Option<(u64, Pos)>,
}

fn unit(v: Pos) -> Option<Pos> {
    let l = v.len();
    (l > 0.0).then(|| Pos { x: v.x / l, y: v.y / l, z: v.z / l })
}
fn cross(a: Pos, b: Pos) -> Pos {
    Pos { x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x }
}
fn mix(a: Pos, ka: f64, b: Pos, kb: f64) -> Pos {
    Pos { x: a.x * ka + b.x * kb, y: a.y * ka + b.y * kb, z: a.z * ka + b.z * kb }
}
fn angle(a: Pos, b: Pos) -> f64 {
    a.dot(b).clamp(-1.0, 1.0).acos().to_degrees()
}
/// Degrees between two compass numbers.
fn apart(a: f64, b: f64) -> f64 {
    ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs()
}
/// Degrees to turn right (minus: left) and then up (minus: down) from nose and up to face `to`.
fn turn(nose: Pos, up: Pos, to: Pos) -> (f64, f64) {
    let right = cross(nose, up);
    (to.dot(right).atan2(to.dot(nose)).to_degrees(), to.dot(up).clamp(-1.0, 1.0).asin().to_degrees())
}
/// Up after turning right or left and then up or down until the nose is at `to`, without rolling.
fn up_after(nose: Pos, up: Pos, to: Pos) -> Option<Pos> {
    let yaw = turn(nose, up, to).0.to_radians();
    let right = mix(cross(nose, up), yaw.cos(), nose, -yaw.sin());
    unit(cross(right, to))
}

impl Nav {
    /// Start over: only legs from the next fix on count.
    pub fn aim_reset(&mut self) {
        let from = self.aim.from;
        self.aim = Aim { from, since_ms: self.fixes.last().map_or(0, |f| f.at_ms), ..Default::default() };
    }

    /// The waypoint, seen from a fix in space (None: nothing to aim at).
    fn aim_at(&self, f: &Fix) -> Option<Pos> {
        if !is_space(f.body_key()) || body_local(f.pos) {
            return None;
        }
        self.target_for(self.target()?, f)
    }

    /// The waypoint was set after the last fix: learns from that one.
    pub(super) fn aim_again(&mut self) {
        self.aim = Aim::default();
        self.aim_fix();
    }

    /// Call after each fix.
    pub(super) fn aim_fix(&mut self) {
        let Some(b) = self.fixes.last().cloned() else { return };
        if self.aim.at_ms == b.at_ms {
            return;
        }
        let (Some(id), Some(to)) = (self.saved.target, self.aim_at(&b)) else {
            self.aim = Aim::default();
            return;
        };
        self.aim.at_ms = b.at_ms;
        if self.aim.from.is_none_or(|(i, _)| i != id) {
            self.aim.from = Some((id, b.pos));
        }
        let Some(a) = (self.fixes.len() == 2).then(|| self.fixes[0].clone()) else { return };
        let (moved, dt) = (b.pos.sub(a.pos), (b.at_ms - a.at_ms) as f64 / 1000.0);
        let apart = other_system(a.at(), b.at()) || !is_space(a.body_key()) || b.heading.is_none() || b.at_ms - a.at_ms > FIX_PAIR_MS;
        if apart || moved.len() > JUMP_MS * dt.max(0.5) {
            // Another place, another ship seat, or a jump: the ship has turned by itself since.
            (self.aim.nose, self.aim.up, self.aim.missed) = (None, None, false);
            return;
        }
        if a.at_ms < self.aim.since_ms || moved.len() < LEG_M {
            return;
        }
        let (Some(way), Some(goal)) = (unit(moved), unit(to.sub(b.pos))) else { return };
        let (nose, up) = (self.aim.nose.replace(way), self.aim.up);
        self.aim.missed = false;
        let Some(nose) = nose else { return };
        let turned = angle(nose, way);
        self.aim.up = match up {
            Some(_) if turned > STRAIGHT_DEG && angle(way, goal) > angle(nose, goal) + 5.0 => {
                self.aim.missed = true;
                None
            }
            Some(up) => up_after(nose, up, way),
            // The leg after "nose up": up is where the nose went. Right round says nothing.
            None if (STRAIGHT_DEG..150.0).contains(&turned) => unit(mix(way, 1.0, nose, -way.dot(nose))).and_then(|u| up_after(nose, u, way)),
            None => None,
        };
    }

    /// The game always sends a heading, but nothing says it means anything in space. So each straight flight
    /// between two fixes is kept with it: once they agree, the heading tells where the nose is, live.
    pub(super) fn space_compass_fix(&mut self) {
        let [a, b] = self.fixes.as_slice() else { return };
        let (Some(ha), Some(hb)) = (a.heading, b.heading) else { return };
        let (moved, ms) = (b.pos.sub(a.pos), b.at_ms - a.at_ms);
        let space = is_space(a.body_key()) && is_space(b.body_key()) && !other_system(a.at(), b.at()) && !body_local(a.pos) && !body_local(b.pos);
        // Straight and level enough: the same heading at both ends, not up or down.
        if !space || !(1..=120_000).contains(&ms) || moved.len() < LEG_M || moved.len() > JUMP_MS * ms as f64 / 1000.0 || apart(ha, hb) > 3.0 || moved.z.abs() > moved.len() * 0.85 {
            return;
        }
        let flown = (moved.y.atan2(moved.x).to_degrees().rem_euclid(360.0), hb);
        if self.saved.space_compass.last() == Some(&flown) {
            return;
        }
        self.saved.space_compass.push(flown);
        if self.saved.space_compass.len() > FLOWN {
            self.saved.space_compass.remove(0);
        }
        self.store();
    }

    /// The heading the ship shows when it points along `to`; None until flights in clearly different
    /// directions agree on it (then also for the last ones: a new patch may count differently).
    fn space_heading(&self, to: Pos) -> Option<f64> {
        let all = &self.saved.space_compass;
        let last = &all[all.len().saturating_sub(5)..];
        let spread = last.iter().flat_map(|a| last.iter().map(move |b| apart(a.0, b.0))).fold(0.0, f64::max);
        if last.len() < 3 || spread < 30.0 || to.z.abs() > 0.95 {
            return None;
        }
        let as_shown = |way: f64, back: bool, by: f64| (if back { -way } else { way } + by).rem_euclid(360.0);
        let fits: Vec<(bool, f64)> = [false, true].into_iter().flat_map(|back| [0.0, 90.0, 180.0, 270.0].map(|by| (back, by))).filter(|&(back, by)| last.iter().all(|&(way, h)| apart(as_shown(way, back, by), h) < AGREE_DEG)).collect();
        let [(back, by)] = fits[..] else { return None };
        Some(as_shown(to.y.atan2(to.x).to_degrees(), back, by))
    }

    /// For the pages: the next step to learn the direction, or where to turn; `way` is how you
    /// flew into the last fix. None when the waypoint or you aren't in space.
    pub(super) fn aim_view(&self) -> Option<Value> {
        let f = self.fixes.last()?;
        let gap = self.aim_at(f)?.sub(f.pos);
        let to = unit(gap)?;
        let fresh = self.aim.at_ms == f.at_ms;
        let nose = self.aim.nose.filter(|_| fresh);
        let off = nose.map(|n| angle(n, to));
        let turn = nose.zip(self.aim.up).map(|(n, u)| turn(n, u, to));
        let step = match (nose, turn) {
            (_, Some(_)) => 0,
            (Some(_), _) if off.is_some_and(|o| o < ON_COURSE_DEG) => 0,
            (Some(_), _) => 2,
            _ => 1,
        };
        let from_m = self.aim.from.filter(|(id, _)| Some(*id) == self.saved.target).map(|(_, p)| gap.len().max(p.sub(self.aim_at(f).unwrap_or(p)).len()));
        Some(json!({ "step": step, "missed": self.aim.missed, "off": off, "right": turn.map(|t| t.0), "up": turn.map(|t| t.1), "way": nose, "up_way": self.aim.up.filter(|_| nose.is_some()), "to": to, "from_m": from_m, "at_ms": f.at_ms, "heading_to": self.space_heading(to), "level": to.z.clamp(-1.0, 1.0).asin().to_degrees() }))
    }

    /// The same to say aloud, after the distance.
    pub(super) fn aim_words(&self) -> Option<String> {
        let v = self.aim_view()?;
        let g = self.guidance()?;
        let mut s = format!("{}: {}. ", self.target()?.name, distance_words(g.distance_m));
        let off = v["off"].as_f64().unwrap_or(0.0);
        match v["step"].as_i64() {
            Some(1) => s += "To find your direction, fly straight ahead for ten seconds, then type show location again",
            Some(2) => {
                if v["missed"] == true {
                    s += "That turn took you further off, so I'll learn your direction again. ";
                }
                s += "Now pull the nose up about 45 degrees. Don't roll or turn sideways. Fly straight for ten seconds, then type show location again";
            }
            _ if off < ON_COURSE_DEG => {
                s += "You're flying straight at it";
                if let Some(eta) = g.eta_s {
                    s += &format!(", about {} away at this speed", time_words(eta));
                    if eta > 86_400.0 {
                        s += ". That's too far without a quantum jump closer";
                    }
                }
            }
            _ => s += &format!("{}, without rolling. Then fly straight and type show location again", turn_words(v["right"].as_f64()?, v["up"].as_f64()?)),
        }
        Some(s + ".")
    }
}

/// "Turn 35 degrees right, then 10 degrees up".
fn turn_words(right: f64, up: f64) -> String {
    let (r, u) = (right.abs().round() as i64, up.abs().round() as i64);
    let side = (r >= 3).then(|| format!("{r} degrees {}", if right > 0.0 { "right" } else { "left" }));
    let tilt = (u >= 3).then(|| format!("{u} degrees {}", if up > 0.0 { "up" } else { "down" }));
    match (side, tilt) {
        (Some(a), Some(b)) => format!("Turn {a}, then {b}"),
        (Some(a), None) | (None, Some(a)) => format!("Turn {a}"),
        _ => "Keep going".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Pos = Pos { x: 2.0e10, y: -1.0e10, z: 3.0e6 };

    /// A ship that turns like a player: right, then up; and can roll.
    struct Ship {
        pos: Pos,
        nose: Pos,
        up: Pos,
        t: i64,
    }
    impl Ship {
        fn turn(&mut self, right: f64, up: f64) {
            let (r, u) = (right.to_radians(), up.to_radians());
            self.nose = unit(mix(self.nose, r.cos(), cross(self.nose, self.up), r.sin())).unwrap();
            let n = self.nose;
            self.nose = unit(mix(n, u.cos(), self.up, u.sin())).unwrap();
            self.up = unit(mix(self.up, u.cos(), n, -u.sin())).unwrap();
        }
        fn roll(&mut self, by: f64) {
            let b = by.to_radians();
            self.up = unit(mix(self.up, b.cos(), cross(self.nose, self.up), b.sin())).unwrap();
        }
        fn fly(&mut self, n: &mut Nav, m: f64) -> Value {
            self.pos = mix(self.pos, 1.0, self.nose, m);
            self.t += 12_000;
            n.fix(self.pos, "", "Space (Stanton)", false, self.t);
            n.set_fix_heading(Some(0.0));
            n.after_fix();
            n.aim_view().unwrap()
        }
    }
    fn start(roll: f64) -> (Nav, Ship) {
        let mut n = Nav::load(None);
        n.fix(Pos { x: P.x + 3.0e5, y: P.y - 4.0e5, z: P.z + 2.0e5 }, "", "Space (Stanton)", false, 1);
        let id = n.save("Rock", "other", "").unwrap().id;
        n.set_target(Some(id)).unwrap();
        n.fixes.clear();
        let mut s = Ship { pos: P, nose: unit(Pos { x: 0.3, y: 0.8, z: -0.4 }).unwrap(), up: Pos { x: 0.0, y: 0.0, z: 1.0 }, t: 1_000 };
        s.up = unit(mix(s.up, 1.0, s.nose, -s.up.dot(s.nose))).unwrap();
        s.roll(roll);
        (n, s)
    }

    #[test]
    fn learns_the_direction_and_aims() {
        // Whatever way up the ship is, two legs are enough to point it at the marker.
        for roll in [0.0, 77.0, 180.0, -130.0] {
            let (mut n, mut s) = start(roll);
            assert_eq!(s.fly(&mut n, 0.0)["step"], 1);
            assert!(n.fix_words().unwrap().contains("fly straight"));
            assert_eq!(s.fly(&mut n, 3000.0)["step"], 2);
            assert!(n.fix_words().unwrap().contains("nose up"));
            s.turn(0.0, 45.0);
            let v = s.fly(&mut n, 3000.0);
            assert_eq!(v["step"], 0);
            assert!(n.fix_words().unwrap().contains("Turn "), "{:?}", n.fix_words());
            // Not quite as told, and the rest is put right with the next one.
            s.turn(v["right"].as_f64().unwrap() * 0.8, v["up"].as_f64().unwrap() * 0.7);
            let v = s.fly(&mut n, 3000.0);
            assert!(v["off"].as_f64().unwrap() > 5.0 && v["step"] == 0, "{v}");
            s.turn(v["right"].as_f64().unwrap(), v["up"].as_f64().unwrap());
            let v = s.fly(&mut n, 3000.0);
            assert!(v["off"].as_f64().unwrap() < 1.0, "{roll}: {v}");
            assert!(n.fix_words().unwrap().contains("straight at it"));
        }
    }

    #[test]
    fn learns_again_when_it_was_wrong() {
        let (mut n, mut s) = start(0.0);
        s.fly(&mut n, 0.0);
        s.fly(&mut n, 3000.0);
        s.turn(0.0, 45.0);
        let v = s.fly(&mut n, 3000.0);
        s.roll(180.0);
        s.turn(v["right"].as_f64().unwrap(), v["up"].as_f64().unwrap());
        let v = s.fly(&mut n, 3000.0);
        assert_eq!((&v["step"], &v["missed"]), (&json!(2), &json!(true)));
        s.turn(0.0, 40.0);
        let v = s.fly(&mut n, 3000.0);
        s.turn(v["right"].as_f64().unwrap(), v["up"].as_f64().unwrap());
        assert!(s.fly(&mut n, 3000.0)["off"].as_f64().unwrap() < 1.0);
        // A quantum jump, or starting over, forgets it.
        assert_eq!(s.fly(&mut n, 1e8)["step"], 1);
        assert_eq!(s.fly(&mut n, 3000.0)["step"], 2);
        n.aim_reset();
        assert_eq!(n.aim_view().unwrap()["step"], 1);
        assert_eq!(s.fly(&mut n, 3000.0)["step"], 2);
        n.set_target(None).unwrap();
        assert!(n.aim_view().is_none());
    }

    #[test]
    fn the_heading_counts_only_once_proven() {
        // Clockwise from +y like a compass; the same number whatever you do; or nonsense.
        let real = |a: f64| (90.0 - a).rem_euclid(360.0);
        let fly = |shown: &dyn Fn(f64) -> f64, ways: &[f64]| {
            let (mut n, mut t, mut p) = (start(0.0).0, 1_000, P);
            for w in ways {
                for _ in 0..2 {
                    n.fix(p, "", "Space (Stanton)", false, t);
                    n.set_fix_heading(Some(shown(*w)));
                    n.after_fix();
                    p = mix(p, 1.0, Pos { x: w.to_radians().cos(), y: w.to_radians().sin(), z: 0.1 }, 3_000.0);
                    t += 12_000;
                }
                // A turn before the next: too long ago to count.
                t += 200_000;
            }
            n
        };
        let to = Pos { x: 1.0, y: 0.0, z: 0.0 };
        let n = fly(&real, &[10.0, 80.0, 200.0]);
        assert_eq!(n.saved.space_compass.len(), 3);
        assert!((n.space_heading(to).unwrap() - 90.0).abs() < 1e-6);
        assert!(n.aim_view().unwrap()["heading_to"].as_f64().is_some());
        assert_eq!(fly(&real, &[10.0, 80.0]).space_heading(to), None);
        assert_eq!(fly(&real, &[10.0, 15.0, 20.0]).space_heading(to), None, "all the same way");
        assert_eq!(fly(&|_| 0.0, &[10.0, 80.0, 200.0]).space_heading(to), None);
        assert_eq!(fly(&|a| a * 0.4 + 20.0, &[10.0, 80.0, 200.0]).space_heading(to), None);
    }

    #[test]
    fn long_times_read_well() {
        for (h, w) in [(0.01, "36 seconds"), (0.5, "30 minutes"), (1.0, "60 minutes"), (2.0, "2 hours"), (5.52, "5 hours 31 minutes"), (24.0, "1 day"), (30.0, "1 day 6 hours"), (24.0 * 16.0, "2 weeks 2 days"), (310_446.2, "35 years 22 weeks")] {
            assert_eq!(time_words(h * 3600.0), w);
        }
        assert_eq!(crate::copilot::duration_words(90_000.0), "1 day 1 hour");
    }
}
