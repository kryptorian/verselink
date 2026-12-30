//! The galaxy view's own notes: jumps the player made between star systems, and the systems and lines they
//! added by hand. Kept in galaxy.json beside the spots, on this PC only; the jumps come from telemetry, so
//! they never go into anything shared.
use std::collections::BTreeMap;

use super::*;

/// Jump routes everybody can fly: facts about the game, typed in here by hand. Nothing is taken from a star map.
const ROUTES: [(&str, &str); 3] = [("Stanton", "Pyro"), ("Stanton", "Nyx"), ("Pyro", "Nyx")];
const STARS: usize = 60;
const LINES: usize = 200;
/// The game may name no place while you are in the tunnel. After longer than this it wasn't one jump.
const TUNNEL_MS: i64 = 5 * 60 * 1000;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Notes {
    /// Star systems the player added.
    stars: Vec<String>,
    /// Lines the player added, each pair in the order of the alphabet.
    lines: Vec<(String, String)>,
    /// How often they jumped between two systems: "Nyx|Pyro".
    jumps: BTreeMap<String, u32>,
    /// Where a saved jump point leads, if the player said so.
    leads: BTreeMap<u64, String>,
}

#[derive(Default)]
pub(super) struct Galaxy {
    notes: Notes,
    /// The star system you were last seen in with a ship, and when.
    seen: Option<(String, i64)>,
}

fn pair(a: &str, b: &str) -> (String, String) {
    if a < b { (a.into(), b.into()) } else { (b.into(), a.into()) }
}

/// A star system's name as the player typed it: "pyro" is Pyro.
fn star(name: &str) -> Result<String, String> {
    let n: String = clean_name(name).ok_or("Type the name of a star system.")?.chars().filter(|c| !"|()".contains(*c)).take(30).collect();
    let n = system_name(&n).trim().to_owned();
    if n.is_empty() { Err("Type the name of a star system.".into()) } else { Ok(n) }
}

/// The star system the game names first, if it is one.
fn system_in(frame: &Value) -> Option<String> {
    let top = frame.pointer("/actor/state/location/hierarchy/0")?;
    let name = system_name(top["display_name"].as_str()?);
    (is_system_name(name) || top["id"].as_str()?.to_lowercase().contains("solarsystem")).then(|| name.to_owned()).filter(|n| !n.is_empty())
}

impl Nav {
    fn galaxy_path(&self) -> Option<PathBuf> {
        self.path.as_ref().map(|p| p.with_file_name("galaxy.json"))
    }

    pub(super) fn load_galaxy(&mut self) {
        self.galaxy.notes = self.galaxy_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    }

    fn store_galaxy(&self) {
        if let (Some(p), Ok(b)) = (self.galaxy_path(), serde_json::to_vec(&self.galaxy.notes)) {
            let _ = std::fs::write(p, b);
        }
    }

    /// Notices a jump: the star system's name changes while you fly. True: there is a new one to show.
    pub(super) fn galaxy_step(&mut self, frame: &Value, now_ms: i64) -> bool {
        // In a menu, or on foot (you may wake up anywhere): the next system is only where you start from.
        if frame.get("actor").is_none() || frame.pointer("/vehicle/state").is_none_or(Value::is_null) {
            self.galaxy.seen = None;
            return false;
        }
        let Some(now) = system_in(frame) else { return false };
        let was = self.galaxy.seen.replace((now.clone(), now_ms));
        let Some((from, _)) = was.filter(|(s, t)| *s != now && now_ms - t <= TUNNEL_MS) else { return false };
        let (a, b) = pair(&from, &now);
        *self.galaxy.notes.jumps.entry(format!("{a}|{b}")).or_default() += 1;
        self.store_galaxy();
        true
    }

    /// You died: where you wake up is no jump.
    pub(super) fn galaxy_lost(&mut self) {
        self.galaxy.seen = None;
    }

    /// Adds a star system and, with `b`, a line between the two.
    pub fn galaxy_add(&mut self, a: &str, b: &str) -> Result<String, String> {
        let a = star(a)?;
        let b = if b.trim().is_empty() { None } else { Some(star(b)?) };
        if b.as_ref() == Some(&a) {
            return Err("A line needs two different star systems.".into());
        }
        let n = &mut self.galaxy.notes;
        let line = b.as_ref().map(|b| pair(&a, b));
        if line.as_ref().is_some_and(|l| n.lines.contains(l) || ROUTES.iter().any(|(x, y)| pair(x, y) == *l)) {
            return Err("This line is on the map already.".into());
        }
        let new: Vec<String> = [Some(a.clone()), b].into_iter().flatten().filter(|s| !n.stars.contains(s) && !ROUTES.iter().any(|(x, y)| x == s || y == s)).collect();
        if new.is_empty() && line.is_none() {
            return Err(format!("{a} is on the map already."));
        }
        if n.stars.len() + new.len() > STARS || n.lines.len() >= LINES {
            return Err("The galaxy map is full.".into());
        }
        n.stars.extend(new);
        let said = match line {
            Some(l) => {
                let s = format!("Line drawn: {} to {}.", l.0, l.1);
                n.lines.push(l);
                s
            }
            None => format!("{a} is on the galaxy map."),
        };
        self.store_galaxy();
        Ok(said)
    }

    /// Takes a line you added away, or without `b` a star system with its lines.
    pub fn galaxy_remove(&mut self, a: &str, b: &str) -> Result<(), String> {
        let n = &mut self.galaxy.notes;
        let was = (n.stars.len(), n.lines.len());
        if b.is_empty() {
            n.stars.retain(|s| s != a);
            n.lines.retain(|(x, y)| x != a && y != a);
        } else {
            n.lines.retain(|l| *l != pair(a, b));
        }
        if was == (n.stars.len(), n.lines.len()) {
            return Err("You didn't add that one.".into());
        }
        self.store_galaxy();
        Ok(())
    }

    /// Says where a saved jump point leads.
    pub fn galaxy_lead(&mut self, id: u64, to: &str) -> Result<String, String> {
        let to = star(to)?;
        if !self.saved.bookmarks.iter().any(|b| b.id == id && b.kind == "gate") {
            return Err("That isn't a jump point.".into());
        }
        self.galaxy.notes.leads.insert(id, to.clone());
        self.store_galaxy();
        Ok(format!("It leads to {to}."))
    }

    /// For the page: { routes, stars, lines, jumps, leads, here }.
    pub(super) fn galaxy_view(&self) -> Value {
        let n = &self.galaxy.notes;
        json!({ "routes": ROUTES, "stars": n.stars, "lines": n.lines, "jumps": n.jumps, "leads": n.leads, "here": self.galaxy.seen.as_ref().map(|s| &s.0) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(system: &str, ship: bool) -> Value {
        json!({ "actor": { "state": { "location": { "hierarchy": [{ "id": format!("{system}SolarSystem"), "display_name": format!("{system} System") }] } } }, "vehicle": { "state": if ship { json!({}) } else { Value::Null } } })
    }

    #[test]
    fn counts_jumps_only_in_a_ship() {
        let mut n = Nav::load(None);
        assert!(!n.galaxy_step(&frame("Stanton", true), 0));
        // Nothing named in the tunnel, then out in Pyro.
        assert!(!n.galaxy_step(&json!({ "actor": {}, "vehicle": { "state": {} } }), 1_000));
        assert!(n.galaxy_step(&frame("Pyro", true), 60_000));
        assert!(!n.galaxy_step(&frame("Pyro", true), 61_000));
        assert!(n.galaxy_step(&frame("Stanton", true), 90_000));
        assert_eq!(n.galaxy_view()["jumps"], json!({ "Pyro|Stanton": 2 }));
        // Woken up elsewhere, on foot, from the menu, or far too late: no jump.
        n.galaxy_lost();
        assert!(!n.galaxy_step(&frame("Nyx", true), 91_000));
        n.galaxy_step(&frame("Nyx", false), 92_000);
        assert!(!n.galaxy_step(&frame("Pyro", true), 93_000));
        n.galaxy_step(&json!({}), 94_000);
        assert!(!n.galaxy_step(&frame("Nyx", true), 95_000));
        assert!(!n.galaxy_step(&frame("Pyro", true), 95_000 + TUNNEL_MS + 1));
        assert_eq!(n.galaxy_view()["jumps"], json!({ "Pyro|Stanton": 2 }));
        // A place on the ground named first is no star system.
        assert_eq!(system_in(&json!({ "actor": { "state": { "location": { "hierarchy": [{ "id": "x", "display_name": "Area18" }] } } } })), None);
    }

    #[test]
    fn adds_and_removes_lines() {
        let mut n = Nav::load(None);
        assert!(n.galaxy_add("pyro", "Stanton").is_err());
        assert!(n.galaxy_add("Nyx", "nyx system").is_err());
        assert!(n.galaxy_add("  ", "").is_err());
        n.galaxy_add("castra", "Nyx").unwrap();
        assert!(n.galaxy_add("Nyx", "Castra").is_err());
        n.galaxy_add("My|Star", "").unwrap();
        let v = n.galaxy_view();
        assert_eq!((v["stars"].clone(), v["lines"].clone()), (json!(["Castra", "MyStar"]), json!([["Castra", "Nyx"]])));
        assert!(n.galaxy_remove("Stanton", "Pyro").is_err());
        n.galaxy_remove("Castra", "").unwrap();
        assert_eq!(n.galaxy_view()["lines"], json!([]));
        assert!(n.galaxy_lead(1, "Pyro").is_err());
    }
}
