//! The planets and moons of each star system, for the command screen's map: which system they are in, their
//! order from the star, and where a planet stands when that is known. Names and order as everybody sees them on
//! the game's star map; Stanton's places rounded to 10,000 km, as players measured them with /showlocation.
//! Where Pyro's and Nyx's planets stand isn't in here: the map draws those in their order until the player
//! has calibrated them.

use super::*;

struct Planet {
    name: &'static str,
    also: &'static str,
    system: &'static str,
    /// In million km from the star.
    at: Option<(f64, f64)>,
    moons: &'static [&'static str],
}
const fn p(name: &'static str, also: &'static str, system: &'static str, at: Option<(f64, f64)>, moons: &'static [&'static str]) -> Planet {
    Planet { name, also, system, at, moons }
}
const PLANETS: [Planet; 13] = [
    p("Hurston", "Stanton I", "Stanton", Some((12.85, 0.0)), &["Arial", "Aberdeen", "Magda", "Ita"]),
    p("Crusader", "Stanton II", "Stanton", Some((-18.96, -2.66)), &["Cellin", "Daymar", "Yela"]),
    p("ArcCorp", "Stanton III", "Stanton", Some((18.59, -22.15)), &["Lyria", "Wala"]),
    p("microTech", "Stanton IV", "Stanton", Some((22.46, 37.19)), &["Calliope", "Clio", "Euterpe"]),
    p("Pyro I", "", "Pyro", None, &[]),
    p("Monox", "Pyro II", "Pyro", None, &[]),
    p("Bloom", "Pyro III", "Pyro", None, &[]),
    p("Pyro V", "", "Pyro", None, &["Ignis", "Vatra", "Adir", "Fairo", "Fuego", "Vuur", "Pyro IV"]),
    p("Terminus", "Pyro VI", "Pyro", None, &[]),
    p("Nyx I", "", "Nyx", None, &[]),
    p("Nyx II", "", "Nyx", None, &[]),
    p("Delamar", "", "Nyx", None, &[]),
    p("Nyx III", "", "Nyx", None, &[]),
];

/// The planet with that name, or the one that this moon goes around.
fn planet(name: &str) -> Option<&'static Planet> {
    let is = |n: &&str| !n.is_empty() && n.eq_ignore_ascii_case(name.trim());
    PLANETS.iter().find(|p| is(&p.name) || is(&p.also) || p.moons.iter().any(|m| is(&m)))
}

/// The star system of a planet or moon, "" when it isn't in the list.
pub fn system_of_body(name: &str) -> &'static str {
    planet(name).map_or("", |p| p.system)
}

/// The planets by name, for the player to pick from and to understand what they say.
pub(super) fn names<'a>() -> impl Iterator<Item = &'a str> {
    PLANETS.iter().map(|p| p.name)
}

impl Nav {
    fn measured(&self, name: &str) -> Option<(f64, f64)> {
        self.saved.spins.iter().find(|(n, s)| n.eq_ignore_ascii_case(name) && s.cx.hypot(s.cy) > LOCAL_MAX_M).map(|(_, s)| (s.cx, s.cy))
    }

    /// Where a planet or moon is, and whether that is only its planet's place.
    pub(super) fn stands(&self, name: &str) -> Option<(Pos, bool)> {
        let xy = |(x, y)| Pos { x, y, z: 0.0 };
        if let Some(c) = self.measured(name) {
            return Some((xy(c), false));
        }
        let p = planet(name)?;
        [p.name, p.also].iter().find_map(|n| self.measured(n)).or_else(|| p.at.map(|(x, y)| (x * 1e9, y * 1e9))).map(|c| (xy(c), true))
    }

    /// Both on or around the same planet: the planet's place tells nothing about how far apart they are.
    pub(super) fn one_planet(a: &str, b: &str) -> bool {
        a.eq_ignore_ascii_case(b) || planet(a).zip(planet(b)).is_some_and(|(a, b)| std::ptr::eq(a, b))
    }

    /// Every planet with its star system and its place, null where nobody knows it, and the moons at their planet.
    pub fn globes(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for p in &PLANETS {
            let at = |n: &str| self.stands(n).map_or((Value::Null, Value::Null), |(p, _)| (json!(p.x), json!(p.y)));
            let (x, y) = at(p.name);
            out.push(json!({ "name": p.name, "also": p.also, "system": p.system, "x": x, "y": y }));
            for m in p.moons {
                let (x, y) = at(m);
                out.push(json!({ "name": m, "of": p.name, "system": p.system, "x": x, "y": y }));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_known_body_has_its_system() {
        for (n, _) in JUMP_ALT_M {
            assert!(!system_of_body(n).is_empty(), "{n}");
        }
        assert_eq!((system_of_body("Euterpe"), system_of_body("pyro ii"), system_of_body("Nyx I"), system_of_body("Levski")), ("Stanton", "Pyro", "Nyx", ""));
    }

    #[test]
    fn places_are_known_or_left_open() {
        let dir = std::env::temp_dir().join(format!("scdash-planets-{}", std::process::id()));
        let n = Nav::load(Some(dir.join("nav.json")));
        let g = n.globes();
        let of = |name: &str| g.iter().find(|v| v["name"] == name).unwrap().clone();
        assert_eq!((of("Daymar")["x"].as_f64(), of("Daymar")["of"].as_str()), (Some(-18.96e9), Some("Crusader")));
        assert!(of("Bloom")["x"].is_null() && of("Bloom")["system"] == "Pyro");
        // From space to somebody on a moon nobody calibrated: about the way to its planet.
        let (space, ground) = (Pos { x: 12.85e9, y: 1e8, z: 0.0 }, Pos { x: 1e5, y: 2e5, z: 1e5 });
        let (m, about) = n.between((space, 0, ""), (ground, 0, "Daymar")).unwrap();
        assert!(about && (31e9..33e9).contains(&m), "{m}");
        assert!(n.between((ground, 0, "Yela"), (ground, 0, "Daymar")).is_none());
        assert!(n.between((space, 0, ""), (ground, 0, "Bloom")).is_none());
    }
}
