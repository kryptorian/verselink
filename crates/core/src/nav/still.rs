//! Standing still on a turning planet. The ground there moves at up to a few hundred metres a second in the game's
//! numbers, so a position whose time is half a second off lands a few hundred metres away, though the ship never
//! moved. A ship that stands still keeps its height, its distance from the planet's axis and its heading: then the
//! new position is the old one, and its time is put right. The same place again hours later tells how fast the
//! planet turns, far finer than the calibration's few minutes.

use super::*;

/// Heights and distances from the axis this close are the same place.
const SAME_M: f64 = 2.0;
/// A position's time may be this far off: how often the clipboard is looked at, and the game's own delay.
const LATE_S: f64 = 1.5;
/// Slower than this is standing still: docked ships can show a little speed.
const PARKED_MS: f64 = 2.0;
/// The time between a calibration's first and last position where it isn't known: at least this.
const SPAN_S: f64 = 240.0;
/// A finer turning speed needs a wait this many times longer than before, and at most this many times: beyond that a
/// whole range of speeds would fit.
const FINER: std::ops::RangeInclusive<f64> = 3.0..=40.0;

pub(super) fn parked(frame: &Value, speed: f64) -> bool {
    speed < PARKED_MS || frame.pointer("/vehicle/state/flight/state/is_landed").and_then(Value::as_bool) == Some(true)
}

/// From one angle to another, the short way.
fn turn(from: f64, to: f64) -> f64 {
    (to - from + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

impl Nav {
    /// Call with a new fix that has its heading, before anything is worked out from it.
    pub(super) fn stood_still(&mut self) {
        if self.calib.is_some() {
            return;
        }
        let Some(f) = self.fixes.last().cloned().filter(|f| !body_local(f.pos)) else { return };
        let Some((name, spin)) = self.spin_named(f.pos, f.body_key()).map(|(n, s)| (n.to_owned(), *s)) else { return };
        let at = |p: Pos| ((p.x - spin.cx).hypot(p.y - spin.cy), (p.y - spin.cy).atan2(p.x - spin.cx));
        let (r, a) = at(f.pos);
        if spin.omega == 0.0 || r < 1_000.0 {
            return;
        }
        // The same height and distance from the axis: the same place, or one due east or west of it.
        let same = |o: &Fix| o.at_ms < f.at_ms && !body_local(o.pos) && (o.pos.z - f.pos.z).abs() <= SAME_M && (at(o.pos).0 - r).abs() <= SAME_M;
        // How far the turn between the two is from what the calibration says, in seconds of turning.
        let off = |o: &Fix| turn(spin.omega * (f.at_ms - o.at_ms) as f64 / 1000.0, a - at(o.pos).1) / spin.omega;

        let span = spin.span_s.max(SPAN_S);
        let seen = self.track.iter().filter(|o| same(o)).map(|o| ((f.at_ms - o.at_ms) as f64 / 1000.0, off(o)));
        if let Some((wait, late)) = seen.filter(|(wait, late)| FINER.contains(&(wait / span)) && late.abs() <= LATE_S * wait / span).max_by(|x, y| x.0.total_cmp(&y.0)) {
            let s = Spin { omega: spin.omega * (1.0 + late / wait), span_s: wait, ..spin };
            self.saved.calib_log.push(format!("{name}: at the same place again after {:.1} h, {late:.1} s off: one turn takes {:.4} h, not {:.4} h", wait / 3600.0, s.period_h(), spin.period_h()));
            let n = self.saved.calib_log.len();
            self.saved.calib_log.drain(..n.saturating_sub(5));
            self.saved.spins.insert(name, s);
            self.store();
            return;
        }
        // In the same ship with the very same heading: it never moved.
        let Some(o) = self.fixes.iter().rev().nth(1).filter(|o| same(o)) else { return };
        let late = off(o);
        if o.heading.zip(f.heading).is_none_or(|(x, y)| (x - y).abs() > 0.01) || late.abs() > LATE_S {
            return;
        }
        let t = f.at_ms + (late * 1000.0).round() as i64;
        for l in [self.fixes.last_mut(), self.trail.last_mut()].into_iter().flatten().filter(|l| l.at_ms == f.at_ms) {
            l.at_ms = t;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f64 = 7.0374e-4;
    fn nyx(omega: f64) -> Nav {
        let mut n = Nav::load(None);
        n.saved.spins.insert("Nyx I".into(), Spin { cx: 6469339222.1, cy: -3794425465.0, omega, t_ref_ms: 0, at_ms: 0, r_m: 1e6, span_s: 0.0 });
        n
    }
    /// A position typed at `t`, noticed `late` ms after it.
    fn typed(n: &mut Nav, l: Pos, t: i64, late: i64, heading: Option<f64>) -> Pos {
        let p = Spin { omega: W, ..n.saved.spins["Nyx I"] }.to_system(l, t);
        n.fix(p, "", "Nyx I", true, t + late);
        n.set_fix_heading(heading);
        n.after_fix();
        let f = n.fixes.last().unwrap();
        n.local(f.pos, f.at_ms, "Nyx I").unwrap()
    }

    #[test]
    fn docked_you_stay_where_you_are() {
        let l = Pos { x: 9.9e5, y: 6e4, z: -145_435.6 };
        let mut n = nyx(W);
        let a = typed(&mut n, l, 1_000_000, 100, Some(176.46));
        let b = typed(&mut n, l, 1_350_000, 700, Some(176.46));
        assert!(b.sub(a).len() < 2.0, "{} m", b.sub(a).len());
        // Turned round, or moved along: that counts.
        let c = typed(&mut n, l, 1_400_000, 700, Some(90.0));
        assert!(c.sub(a).len() > 300.0);
        let d = typed(&mut n, Pos { z: l.z + 30.0, ..l }, 1_500_000, 100, Some(90.0));
        assert!((d.z - a.z - 30.0).abs() < 0.1);
        // The numbers the player sent: 300 m apart, and the ship never moved.
        let mut n = nyx(W);
        n.saved.spins.get_mut("Nyx I").unwrap().t_ref_ms = 1797850304661;
        for (x, y, z, t) in [(6468710926.379, -3793658022.592, -145435.647, 1798210183880), (6468542368.713, -3793834914.151, -145435.646, 1798210534407)] {
            n.fix(Pos { x, y, z }, "", "Nyx I", true, t);
            n.set_fix_heading(Some(176.46087646484375));
            n.after_fix();
        }
        let at: Vec<Pos> = n.fixes.iter().map(|f| n.local(f.pos, f.at_ms, "Nyx I").unwrap()).collect();
        assert!(at[1].sub(at[0]).len() < 3.0, "{} m", at[1].sub(at[0]).len());
    }

    #[test]
    fn the_same_place_hours_later_tells_the_turning_speed() {
        let l = Pos { x: 9.9e5, y: 6e4, z: -145_435.6 };
        let h = 3_600_000;
        let mut n = nyx(W * 1.001);
        typed(&mut n, l, h, 0, None);
        // Somewhere else in between says nothing.
        typed(&mut n, Pos { x: 9.8e5, ..l }, h + h / 2, 0, None);
        assert_eq!(n.saved.spins["Nyx I"].omega, W * 1.001);
        typed(&mut n, l, 2 * h, 400, None);
        let one = n.saved.spins["Nyx I"];
        assert!((one.omega / W - 1.0).abs() < 1.5e-4 && one.span_s > 3500.0, "{}", one.omega / W);
        // A day later it gets finer still; a planet that jumped to another angle is left alone.
        typed(&mut n, l, 25 * h, 400, None);
        assert!((n.saved.spins["Nyx I"].omega / W - 1.0).abs() < 1e-5);
        let mut n = nyx(W);
        typed(&mut n, l, h, 0, None);
        typed(&mut n, Pos { x: 6e4, y: 9.9e5, z: l.z }, 2 * h, 0, None);
        assert_eq!(n.saved.spins["Nyx I"].omega, W);
    }

    #[test]
    fn a_little_speed_at_the_dock_moves_nobody() {
        let f = |landed: bool| json!({ "vehicle": { "state": { "flight": { "state": { "is_landed": landed } } } } });
        assert!(parked(&f(false), 0.7) && parked(&f(true), 40.0) && !parked(&f(false), 15.0));
    }
}
