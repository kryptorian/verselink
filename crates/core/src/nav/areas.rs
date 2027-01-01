//! Areas between corners the player marks: ground nobody has flown over yet, estimated from the heights at the
//! corners and whatever was measured around. Real heights take its place where the player flies.
use super::heights::{flat, ll, on_ball, weighed, Placed};
use super::*;

/// Corners of one area, and areas on one planet.
const CORNERS: std::ops::RangeInclusive<usize> = 3..=12;
const AREAS: usize = 12;
/// How big an area may be, corner to corner; smaller than the least there is nothing to estimate.
const SIZE_M: std::ops::RangeInclusive<f64> = 500.0..=400_000.0;
/// Points across an area, and how close they lie at most.
const ACROSS: f64 = 14.0;
const CLOSE_M: f64 = 250.0;
/// A height measured this near a corner is the corner's.
const AT_M: f64 = 500.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Corner {
    pos: Pos,
    t: i64,
    /// On the game's scale: as the spot there says, or as the player typed it. What was measured there counts first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    h: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Area {
    id: i64,
    corners: Vec<Corner>,
}

/// An area as it lies on the planet now, flat around its middle: metres east and north.
pub(super) struct Plan {
    pub(super) middle: (f64, f64),
    r: f64,
    /// Around the area, each with its height if anything tells it.
    corners: Vec<((f64, f64), Option<f64>)>,
    size: f64,
}

impl Plan {
    /// Flat ground around a place (latitude, longitude) of a planet with this radius.
    pub(super) fn around(middle: (f64, f64), r: f64) -> Self {
        Self { middle, r, corners: Vec::new(), size: 0.0 }
    }

    fn new(at: &[(Pos, Option<f64>)], r: f64) -> Self {
        let sum = at.iter().fold(Pos { x: 0.0, y: 0.0, z: 0.0 }, |s, (p, _)| { let l = p.len().max(1.0); Pos { x: s.x + p.x / l, y: s.y + p.y / l, z: s.z + p.z / l } });
        let mut plan = Self { middle: ll(sum), r, corners: Vec::new(), size: 0.0 };
        plan.corners = at.iter().map(|(p, h)| (plan.flat(ll(*p)), *h)).collect();
        // In the order they lie around the middle, so the sides never cross whatever the order of the clicks.
        plan.corners.sort_by(|a, b| a.0.1.atan2(a.0.0).total_cmp(&b.0.1.atan2(b.0.0)));
        plan.size = plan.corners.iter().flat_map(|a| plan.corners.iter().map(move |b| (a.0.0 - b.0.0).hypot(a.0.1 - b.0.1))).fold(0.0, f64::max);
        plan
    }

    /// Equal distances from the middle: right for areas far smaller than the planet.
    pub(super) fn flat(&self, (a, o): (f64, f64)) -> (f64, f64) {
        let (a0, d) = (self.middle.0, o - self.middle.1);
        let c = (a0.sin() * a.sin() + a0.cos() * a.cos() * d.cos()).clamp(-1.0, 1.0).acos();
        let k = if c < 1e-9 { self.r } else { self.r * c / c.sin() };
        (k * a.cos() * d.sin(), k * (a0.cos() * a.sin() - a0.sin() * a.cos() * d.cos()))
    }

    pub(super) fn back(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let c = x.hypot(y) / self.r;
        if c < 1e-12 {
            return self.middle;
        }
        let (a0, k) = (self.middle.0, c.sin() / (c * self.r));
        ((c.cos() * a0.sin() + y * k * a0.cos()).clamp(-1.0, 1.0).asin(), self.middle.1 + (x * k).atan2(a0.cos() * c.cos() - y * k * a0.sin()))
    }

    fn inside(&self, (x, y): (f64, f64)) -> bool {
        let n = self.corners.len();
        (0..n).filter(|&i| { let (a, b) = (self.corners[i].0, self.corners[(i + 1) % n].0); (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 }).count() % 2 == 1
    }

    fn step(&self) -> f64 {
        (self.size / ACROSS).max(CLOSE_M)
    }

    /// Estimated heights: [latitude, longitude, metres], and the part of the area measured already (0-1).
    /// `known`: heights measured in it and around.
    fn fill(&self, known: &[((f64, f64), f64)]) -> (Vec<[f64; 3]>, f64) {
        let mut from: Vec<((f64, f64), f64)> = self.corners.iter().filter_map(|(p, h)| Some((*p, (*h)?))).collect();
        if from.is_empty() && known.is_empty() {
            return Default::default();
        }
        from.extend(known);
        let (step, half) = (self.step(), (self.size / self.step()).ceil() as i32);
        let far = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
        let guess = |p: (f64, f64)| weighed(from.iter().map(|(q, h)| (far(p, *q) + step * 0.3, *h)));
        let (mut out, mut all, mut done) = (Vec::new(), 0, 0);
        let mut put = |p: (f64, f64), counts: bool| {
            // Flown over: the real heights say it better.
            let measured = known.iter().any(|(q, _)| far(p, *q) < step.max(1_000.0));
            all += usize::from(counts);
            done += usize::from(counts && measured);
            if let Some(h) = guess(p).filter(|_| !measured) {
                let (a, o) = self.back(p);
                out.push([a, o, h.round()]);
            }
        };
        for (p, _) in &self.corners {
            put(*p, false);
        }
        for i in -half..=half {
            for j in -half..=half {
                let p = (f64::from(i) * step, f64::from(j) * step);
                if self.inside(p) {
                    put(p, true);
                }
            }
        }
        (out, if all > 0 { done as f64 / all as f64 } else { 0.0 })
    }
}

impl Nav {
    fn corner_height(all: &[Placed], at: Pos, h: Option<f64>) -> Option<f64> {
        weighed(all.iter().filter(|p| p.ground).map(|p| (flat(at, p.at), p.h)).filter(|(d, _)| *d < AT_M)).or(h)
    }

    /// Corners as the page sends them: [{ id }] a spot, or [{ lat, lon, h? }] a click with the height typed.
    fn read_corners(&self, body: &str, list: &Value, now_ms: i64) -> Result<Vec<Corner>, String> {
        let spin = self.saved.spins.get(body).ok_or(format!("Calibrate {body} first."))?;
        let list = list.as_array().map(Vec::as_slice).unwrap_or_default();
        if list.len() > *CORNERS.end() {
            return Err(format!("{} corners at most.", CORNERS.end()));
        }
        let zero = self.zero(body);
        list.iter().map(|v| {
            let typed = v["h"].as_f64().filter(|h| heights::SPAN.contains(h)).map(|h| h + zero);
            if let Some(id) = v["id"].as_u64() {
                let b = self.saved.bookmarks.iter().find(|b| b.id == id && b.body_key() == body).ok_or("That spot is gone.")?;
                let at = self.local(b.pos, b.saved_ms, body).ok_or("That spot isn't on this planet.")?;
                // Taken on the ground, so it says how high that is; a pin or "about here" doesn't.
                let own = (!b.pin && !b.near && !b.flown).then(|| self.above_sea(body, at)).flatten().filter(|h| heights::SPAN.contains(h));
                return Ok(Corner { pos: b.pos, t: b.saved_ms, h: typed.or(own) });
            }
            let (lat, lon) = v["lat"].as_f64().zip(v["lon"].as_f64()).filter(|(a, o)| a.abs() <= 1.571 && o.is_finite()).ok_or("No such place.")?;
            Ok(Corner { pos: spin.to_system(on_ball(lat, lon, spin.r_m), now_ms), t: now_ms, h: typed })
        }).collect()
    }

    /// The height of each corner so far, for the page to show and ask for the missing ones.
    pub fn corners(&self, body: &str, list: &Value, now_ms: i64) -> Result<Value, String> {
        let (all, zero) = (self.placed(body).0, self.zero(body));
        Ok(json!(self.read_corners(body, list, now_ms)?.iter().map(|c| self.local(c.pos, c.t, body).and_then(|at| Self::corner_height(&all, at, c.h)).map(|h| (h - zero).round())).collect::<Vec<_>>()))
    }

    /// Fills the ground between the corners with an estimate.
    pub fn estimate(&mut self, body: &str, list: &Value, now_ms: i64) -> Result<String, String> {
        let corners = self.read_corners(body, list, now_ms)?;
        if corners.len() < *CORNERS.start() {
            return Err("Mark at least three corners.".into());
        }
        if self.explore.areas(body).len() >= AREAS {
            return Err(format!("{AREAS} estimated areas on one planet at most: take one off first."));
        }
        let area = Area { id: now_ms, corners };
        let plan = self.plan(body, &area).ok_or(format!("Calibrate {body} first."))?;
        if !SIZE_M.contains(&plan.size) {
            return Err(if plan.size < *SIZE_M.start() { "These corners are too close together: 500 m apart at least." } else { "That's too big: 400 km across at most." }.into());
        }
        // All in a line: nothing between them.
        let twice: f64 = (0..plan.corners.len()).map(|i| { let (a, b) = (plan.corners[i].0, plan.corners[(i + 1) % plan.corners.len()].0); a.0 * b.1 - b.0 * a.1 }).sum();
        if twice.abs() < plan.size * plan.size * 0.02 {
            return Err("These corners lie in a line: put one to the side.".into());
        }
        let blind = plan.corners.iter().filter(|c| c.1.is_none()).count();
        if blind == plan.corners.len() {
            return Err("No corner has a height yet: type one, or fly low over a corner.".into());
        }
        self.explore.areas_mut(body).push(area);
        self.explore_changed();
        Ok(format!("Estimated the ground between {} corners, about {:.0} km across. Fly low over it to measure the real heights.{}", plan.corners.len(), (plan.size / 1000.0).max(1.0), match blind { 0 => String::new(), 1 => " One corner had no height, so it goes by the others.".into(), n => format!(" {n} corners had no height, so they go by the others.") }))
    }

    pub fn drop_estimate(&mut self, body: &str, id: i64) -> Result<String, String> {
        let list = self.explore.areas_mut(body);
        let n = list.len();
        list.retain(|a| a.id != id);
        if list.len() == n {
            return Err("That area is gone.".into());
        }
        self.explore_changed();
        Ok("Took the estimate off. Heights you measured there stay.".into())
    }

    fn plan(&self, body: &str, a: &Area) -> Option<Plan> {
        let (all, r) = (self.placed(body).0, self.saved.spins.get(body)?.r_m);
        let at: Option<Vec<_>> = a.corners.iter().map(|c| { let p = self.local(c.pos, c.t, body)?; Some((p, Self::corner_height(&all, p, c.h))) }).collect();
        at.map(|at| Plan::new(&at, r))
    }

    /// For the map: the estimated heights, and the areas with their corners in order.
    pub(super) fn areas_view(&self, body: &str) -> (Vec<[f64; 3]>, Vec<Value>) {
        let list = self.explore.areas(body);
        if list.is_empty() {
            return Default::default();
        }
        let (all, zero) = (self.placed(body).0, self.zero(body));
        let mut guess = Vec::new();
        let areas = list.iter().filter_map(|a| {
            let plan = self.plan(body, a)?;
            let known: Vec<_> = all.iter().filter(|p| p.ground && flat(p.at, on_ball(plan.middle.0, plan.middle.1, plan.r)) < plan.size * 1.5).map(|p| (plan.flat(ll(p.at)), p.h)).collect();
            let (points, done) = plan.fill(&known);
            guess.extend(points.into_iter().map(|[a, o, h]| [a, o, h - zero]));
            let corners: Vec<_> = plan.corners.iter().map(|(p, h)| { let (a, o) = plan.back(*p); json!([a, o, h.map(|h| (h - zero).round())]) }).collect();
            Some(json!({ "id": a.id, "corners": corners, "size": plan.size.round(), "step": plan.step().round(), "done": (done * 100.0).round() / 100.0 }))
        }).collect();
        (guess, areas)
    }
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
    const K: f64 = 1.0 / 295e3;

    #[test]
    fn fills_the_ground_between_corners_until_someone_flies_there() {
        let mut n = nav();
        let at = |x: f64, y: f64, h: Value| json!({ "lat": 0.3 + y * K, "lon": 1.0 + x * K / 0.3f64.cos(), "h": h });
        let list = json!([at(0.0, 0.0, json!(100)), at(20e3, 20e3, json!(900)), at(20e3, 0.0, json!(300)), at(0.0, 20e3, json!(null))]);
        assert_eq!(n.corners("Daymar", &list, T).unwrap(), json!([100.0, 900.0, 300.0, null]));
        assert!(n.estimate("Daymar", &json!([list[0], list[1]]), T).is_err());
        assert!(n.estimate("Daymar", &json!([at(0.0, 0.0, json!(1)), at(5e3, 5e3, json!(1)), at(9e3, 9e3, json!(1))]), T).is_err());
        assert!(n.estimate("Daymar", &json!([list[3], at(9e3, 0.0, json!(null)), at(0.0, 0.0, json!(null))]), T).is_err());
        assert!(n.estimate("Ita", &list, T).is_err());
        n.estimate("Daymar", &list, T).unwrap();
        // The corners lie around the area though the clicks crossed it.
        let v = n.heights_view("Daymar");
        let guess: Vec<[f64; 3]> = serde_json::from_value(v["guess"].clone()).unwrap();
        assert!((80..200).contains(&guess.len()), "{}", guess.len());
        assert!(guess.iter().all(|g| (100.0..=900.0).contains(&g[2])));
        assert!(v["ground"].as_array().unwrap().is_empty() && v["areas"][0]["done"] == 0.0);
        // Near a corner about as high as it, and later in the day at the same place.
        let near = |g: &[[f64; 3]], x: f64, y: f64| g.iter().min_by(|a, b| { let d = |g: &[f64; 3]| ((g[0] - 0.3) / K - y).hypot((g[1] - 1.0) / K * 0.3f64.cos() - x); d(a).total_cmp(&d(b)) }).unwrap()[2];
        assert!(near(&guess, 19.5e3, 19.5e3) > 750.0 && near(&guess, 500.0, 500.0) < 250.0);
        // Flown over: measured ground there, no estimate, and the rest goes by it too.
        let spin = n.saved.spins["Daymar"].clone();
        for i in 0..20 {
            let l = on_ball(0.3 + 10e3 * K, 1.0 + f64::from(i) * 1e3 * K / 0.3f64.cos(), 295e3 + 900.0);
            let t = T + 60_000 + i64::from(i);
            n.height_below("Daymar", &json!({ "vehicle": { "state": { "flight": { "instruments": { "altitude": 2_500.0, "radar_altitude": 500.0 } } } } }), spin.to_system(l, t), t);
        }
        let v = n.heights_view("Daymar");
        let left: Vec<[f64; 3]> = serde_json::from_value(v["guess"].clone()).unwrap();
        assert!(v["ground"].as_array().unwrap().len() > 5, "{}", v["ground"]);
        assert!(left.len() < guess.len() && v["areas"][0]["done"].as_f64().unwrap() > 0.05, "{} {}", left.len(), v["areas"]);
        assert!(near(&left, 10e3, 7e3) > near(&guess, 10e3, 7e3) + 200.0);
        let id = v["areas"][0]["id"].as_i64().unwrap();
        n.drop_estimate("Daymar", id).unwrap();
        assert!(n.heights_view("Daymar")["guess"].as_array().unwrap().is_empty() && n.drop_estimate("Daymar", id).is_err());
    }
}
