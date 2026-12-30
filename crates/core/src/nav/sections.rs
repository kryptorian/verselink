//! What the player has mapped, counted: the area uncovered, by section of each planet or moon, and what is on
//! the map. The points for it (mapper.rs) come from this alone, so a map from before counts too.
use super::heights::ll;
use super::*;

/// A planet in 26 sections: a cap at each pole, and three bands of eight.
pub const SECTIONS: usize = 26;
const CAP: f64 = 60.0;
const BAND: f64 = 20.0;

fn section(p: Pos) -> usize {
    let (a, o) = ll(p);
    let (a, o) = (a.to_degrees(), o.to_degrees().rem_euclid(360.0));
    if a.abs() > CAP {
        return if a > 0.0 { 0 } else { 25 };
    }
    let band = if a > BAND { 0 } else if a >= -BAND { 1 } else { 2 };
    1 + band * 8 + ((o / 45.0) as usize).min(7)
}

pub fn section_name(i: usize) -> String {
    match i {
        0 => "North cap".into(),
        25 => "South cap".into(),
        _ => format!("{} {}", ["North", "Middle", "South"][(i - 1) / 8], (i - 1) % 8 + 1),
    }
}

/// The part of the whole planet a section is.
fn part(i: usize) -> f64 {
    let s = |d: f64| d.to_radians().sin();
    match i {
        0 | 25 => (1.0 - s(CAP)) / 2.0,
        9..=16 => s(BAND) / 8.0,
        _ => (s(CAP) - s(BAND)) / 16.0,
    }
}

/// What is mapped of one planet or moon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub body: String,
    pub area_m2: f64,
    /// The part of each section that is uncovered, 0 to 1.
    pub sections: Vec<f64>,
    pub heights: usize,
    /// Your own spots there.
    pub places: usize,
}

/// The area of round pieces that overlap, by section: points in each piece, each counting less the more pieces it is in.
fn covered(seen: &[(Pos, f64)]) -> (f64, Vec<f64>) {
    const IN: usize = 24;
    let mut out = vec![0.0; SECTIONS];
    // By height over the equator: only pieces about as high can overlap.
    let mut list: Vec<(Pos, f64, f64)> = seen.iter().map(|(p, r)| { let l = p.len().max(1.0); (Pos { x: p.x / l, y: p.y / l, z: p.z / l }, (r / l).min(1.5), l) }).collect();
    list.sort_by(|a, b| a.0.z.total_cmp(&b.0.z));
    let most = list.iter().map(|p| p.1).fold(0.0, f64::max);
    for (c, a, l) in &list {
        let (la, lo) = ll(*c);
        let (east, north) = (Pos { x: -lo.sin(), y: lo.cos(), z: 0.0 }, Pos { x: -la.sin() * lo.cos(), y: -la.sin() * lo.sin(), z: la.cos() });
        let area = 2.0 * std::f64::consts::PI * (1.0 - a.cos()) * l * l;
        for i in 0..IN {
            // Spread evenly over the piece.
            let (d, t) = ((1.0 - (i as f64 + 0.5) / IN as f64 * (1.0 - a.cos())).acos(), i as f64 * 2.399_963);
            let (e, n) = (d.sin() * t.cos(), d.sin() * t.sin());
            let p = Pos { x: c.x * d.cos() + east.x * e + north.x * n, y: c.y * d.cos() + east.y * e + north.y * n, z: c.z * d.cos() + north.z * n };
            let from = list.partition_point(|q| q.0.z < p.z - most);
            let over = list[from..].iter().take_while(|q| q.0.z <= p.z + most).filter(|(q, b, _)| q.x * p.x + q.y * p.y + q.z * p.z >= b.cos() - 1e-12).count().max(1);
            out[section(p)] += area / IN as f64 / over as f64;
        }
    }
    (out.iter().sum(), out)
}

impl Nav {
    /// Planets and moons with something on your map.
    pub fn mapped_bodies(&self) -> Vec<String> {
        self.explore.mapped_ground().map(|(b, _)| b.clone()).collect()
    }

    /// What changes when there is more to count.
    pub fn tally_key(&self, body: &str) -> (usize, usize, usize, bool) {
        (self.explore.mapped_ground().find(|(b, _)| *b == body).map_or(0, |(_, n)| n), self.explore.heights(body).len(), self.saved.bookmarks.iter().filter(|b| b.by.is_empty() && b.body_key() == body).count(), self.saved.spins.contains_key(body))
    }

    pub fn tally(&self, body: &str) -> Tally {
        let seen = self.own_ground(body);
        let r = seen.first().map_or(1.0, |(p, _)| p.len().max(1.0));
        let (area_m2, by) = covered(&seen);
        let all = 4.0 * std::f64::consts::PI * r * r;
        let (_, heights, places, _) = self.tally_key(body);
        Tally { body: body.to_owned(), area_m2, sections: by.iter().enumerate().map(|(i, a)| (a / (all * part(i))).min(1.0)).collect(), heights, places }
    }
}

#[cfg(test)]
mod tests {
    use super::super::heights::on_ball;
    use super::*;

    #[test]
    fn counts_overlapping_ground_once() {
        const R: f64 = 300e3;
        assert!(((0..SECTIONS).map(part).sum::<f64>() - 1.0).abs() < 1e-9);
        let one = std::f64::consts::PI * 1e8;
        let at = |a: f64, o: f64| (on_ball(a, o, R), 10e3);
        let area = |l: &[(Pos, f64)]| covered(l).0 / one;
        assert!((area(&[at(0.1, 0.1)]) - 1.0).abs() < 0.01);
        assert!((area(&[at(0.1, 0.1), at(0.1, 0.1), at(0.1, 0.4)]) - 2.0).abs() < 0.01);
        // Half over each other: 1.61 of one.
        let two = area(&[at(0.0, 0.1), at(0.0, 0.1 + 10e3 / R)]);
        assert!((two - 1.609).abs() < 0.12, "{two}");
        let by = covered(&[at(1.4, 0.1), at(0.1, 0.1), at(-0.7, 6.2)]).1;
        assert!(by[0] > 0.0 && by[9] > 0.0 && by[24] > 0.0 && by.iter().filter(|a| **a > 0.0).count() == 3, "{by:?}");
        assert_eq!((section_name(0), section_name(9), section_name(24)), ("North cap".into(), "Middle 1".into(), "South 8".into()));
        // The whole planet, and it stays quick with as many pieces as the map keeps.
        let whole: Vec<_> = (0..3000).map(|i| { let z = 1.0 - (2 * i + 1) as f64 / 3000.0; (on_ball(z.asin(), i as f64 * 2.399_963, R), 25e3) }).collect();
        let (all, by) = covered(&whole);
        assert!((all / (4.0 * std::f64::consts::PI * R * R) - 1.0).abs() < 0.01 && by.iter().enumerate().all(|(i, a)| (a / (4.0 * std::f64::consts::PI * R * R * part(i)) - 1.0).abs() < 0.06));
    }
}
