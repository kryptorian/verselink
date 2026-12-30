//! Asteroid fields and nebulas in the shape the player gives them: round dabs on the map of a star system,
//! seen from above, painted by hand on the Exploration page or set where they typed `/showlocation` and
//! said that the field is around them. Kept in fields.json beside the spots, on this PC only.
use std::collections::BTreeMap;

use super::*;

/// What a field can be; "" takes paint off again.
const KINDS: &[&str] = &["asteroids", "nebula"];
/// Dabs per star system; steps to undo.
const DABS: usize = 5_000;
const UNDO: usize = 30;

/// A round dab: X, Y and radius in metres, what is there, and who mapped it (empty: the player).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Dab(f64, f64, f64, String, #[serde(default)] String);

impl Dab {
    fn read(v: &Value) -> Option<Self> {
        let num = |i: usize| v[i].as_f64().filter(|n| n.is_finite());
        let kind = v[3].as_str().filter(|k| k.is_empty() || KINDS.contains(k))?;
        let (x, y, r) = (num(0)?, num(1)?, num(2)?);
        (x.abs() <= 1e13 && y.abs() <= 1e13 && (1.0..=1e11).contains(&r)).then(|| Self(x.round(), y.round(), r.round(), kind.to_owned(), clean_by(v[4].as_str().unwrap_or(""))))
    }

    fn apart(&self, o: &Self) -> f64 {
        (self.0 - o.0).hypot(self.1 - o.1)
    }
}

/// The fields of one star system from a list file, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct SharedField {
    pub system: String,
    dabs: Vec<Dab>,
}

impl SharedField {
    pub fn file(&self) -> Value {
        json!({ "system": self.system, "dabs": self.dabs })
    }

    pub fn read(v: &Value) -> Option<Self> {
        let system = share::clean_body(v["system"].as_str()?, true);
        let dabs: Vec<Dab> = v["dabs"].as_array().filter(|d| d.len() <= DABS)?.iter().filter_map(Dab::read).collect();
        (!system.is_empty() && !dabs.is_empty()).then_some(Self { system, dabs })
    }

    /// Who mapped what nobody is named for yet.
    pub fn credit(&mut self, by: &str) {
        self.dabs.iter_mut().filter(|d| d.4.is_empty()).for_each(|d| d.4 = by.to_owned());
    }

    pub fn count(&self) -> usize {
        self.dabs.iter().filter(|d| !d.3.is_empty()).count()
    }

    pub fn by(&self) -> Vec<String> {
        names(self.dabs.iter().map(|d| &d.4))
    }
}

/// Each name once, in the order they come.
pub(super) fn names<'a>(all: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in all.filter(|n| !n.is_empty()) {
        if !out.contains(n) && out.len() < 20 {
            out.push(n.clone());
        }
    }
    out
}

#[derive(Default)]
pub(super) struct Fields {
    maps: BTreeMap<String, Vec<Dab>>,
    undo: Vec<(String, Vec<Dab>)>,
}

impl Nav {
    fn fields_path(&self) -> Option<PathBuf> {
        self.path.as_ref().map(|p| p.with_file_name("fields.json"))
    }

    pub(super) fn load_fields(&mut self) {
        self.fields.maps = self.fields_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // What friends' files brought up to 0.4.168: only spots are shared now.
        let count = |m: &BTreeMap<String, Vec<Dab>>| m.values().map(Vec::len).sum::<usize>();
        let was = count(&self.fields.maps);
        self.fields.maps.values_mut().for_each(|d| d.retain(|d| d.4.is_empty()));
        if count(&self.fields.maps) < was {
            self.store_fields();
        }
    }

    fn store_fields(&self) {
        if let (Some(p), Ok(b)) = (self.fields_path(), serde_json::to_vec(&self.fields.maps)) {
            let _ = std::fs::write(p, b);
        }
    }

    fn remember_field(&mut self, space: &str, was: Vec<Dab>) {
        self.fields.undo.push((space.to_owned(), was));
        if self.fields.undo.len() > UNDO {
            self.fields.undo.remove(0);
        }
        self.store_fields();
    }

    /// Paints one stroke on the map of a star system. `dabs`: [x, y, radius, kind] each, "" takes paint off.
    pub fn paint_field(&mut self, space: &str, dabs: &Value) -> Result<(), String> {
        if !is_space(space) {
            return Err("Paint fields on the map of space.".into());
        }
        let new: Vec<Dab> = dabs.as_array().into_iter().flatten().take(2_000).filter_map(Dab::read).collect();
        if new.is_empty() {
            return Err("Nothing to paint.".into());
        }
        let was = self.fields.maps.get(space).cloned().unwrap_or_default();
        let mut own = was.clone();
        for d in new {
            // What lies wholly under it is gone, so a map painted over and over stays small.
            own.retain(|o| o.apart(&d) + o.2 > d.2);
            if !d.3.is_empty() || own.iter().any(|o| o.apart(&d) < o.2 + d.2) {
                own.push(d);
            }
        }
        if own.len() > DABS {
            return Err(format!("This map is full ({DABS} dabs): paint big fields with a bigger brush."));
        }
        self.fields.maps.insert(space.to_owned(), own);
        self.remember_field(space, was);
        Ok(())
    }

    /// Takes the last stroke on this map back.
    pub fn unpaint_field(&mut self, space: &str) -> Result<(), String> {
        let i = self.fields.undo.iter().rposition(|(b, _)| b == space).ok_or("Nothing to undo.")?;
        let (_, was) = self.fields.undo.remove(i);
        self.fields.maps.insert(space.to_owned(), was);
        self.store_fields();
        Ok(())
    }

    /// Takes all fields off this map; that can be undone too.
    pub fn clear_fields(&mut self, space: &str) {
        if let Some(was) = self.fields.maps.remove(space).filter(|m| !m.is_empty()) {
            self.remember_field(space, was);
        }
    }

    /// The fields of a star system for a list file, under the name the player typed for it.
    pub fn share_field(&self, space: &str, name: &str) -> Result<SharedField, String> {
        let system = share::clean_body(name, true);
        if system.is_empty() {
            return Err("Type which star system the fields are in.".into());
        }
        let dabs = self.fields.maps.get(space).filter(|d| !d.is_empty()).cloned().ok_or("No fields on that map yet.")?;
        Ok(SharedField { system, dabs })
    }

    /// Puts a friend's fields under the player's own; Undo on that map takes them off. How many were new.
    pub fn import_field(&mut self, s: &SharedField) -> usize {
        let space = space_in(&s.system);
        let was = self.fields.maps.get(&space).cloned().unwrap_or_default();
        let here = |d: &Dab| was.iter().any(|o| (o.0, o.1, o.2, &o.3) == (d.0, d.1, d.2, &d.3));
        let named = |d: &Dab| if d.4.is_empty() { Dab { 4: share::FRIEND.into(), ..d.clone() } } else { d.clone() };
        let mut all: Vec<Dab> = s.dabs.iter().filter(|d| !here(d)).take(DABS.saturating_sub(was.len())).map(named).collect();
        let n = all.len();
        if n > 0 {
            all.extend(was.iter().cloned());
            self.fields.maps.insert(space.clone(), all);
            self.remember_field(&space, was);
        }
        n
    }

    /// Names on the fields, each as often as it comes.
    pub(super) fn field_painters(&self) -> impl Iterator<Item = &String> {
        self.fields.maps.values().flatten().map(|d| &d.4)
    }

    pub(super) fn forget_field_painter(&mut self, name: &str) -> usize {
        let count = |f: &Fields| f.maps.values().map(Vec::len).sum::<usize>();
        let was = count(&self.fields);
        self.fields.maps.values_mut().for_each(|d| d.retain(|d| d.4 != name));
        self.fields.undo.retain(|(_, d)| d.iter().all(|d| d.4 != name));
        self.store_fields();
        was - count(&self.fields)
    }

    /// Only one person's fields, for `Nav::only`.
    pub(super) fn fields_by(&self, who: &str) -> Fields {
        Fields { maps: self.fields.maps.iter().map(|(s, d)| (s.clone(), d.iter().filter(|d| d.4 == who).cloned().collect())).collect(), undo: if who.is_empty() { self.fields.undo.clone() } else { Vec::new() } }
    }

    /// How many fields each star system has, for the share dialog.
    pub(super) fn field_counts(&self) -> Value {
        json!(self.fields.maps.iter().map(|(s, d)| (s, d.iter().filter(|d| !d.3.is_empty()).count())).filter(|(_, n)| *n > 0).collect::<BTreeMap<_, _>>())
    }

    /// For the page: { dabs, undo, by }.
    pub(super) fn fields_view(&self, space: &str) -> Value {
        json!({ "dabs": self.fields.maps.get(space).map(Vec::as_slice).unwrap_or_default(), "undo": self.fields.undo.iter().any(|(b, _)| b == space), "by": names(self.fields.maps.get(space).into_iter().flatten().map(|d| &d.4)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "Space (Stanton)";
    fn count(n: &Nav) -> usize {
        n.explored(S)["paint"]["dabs"].as_array().unwrap().len()
    }

    #[test]
    fn grows_covers_erases_and_undoes() {
        let mut n = Nav::load(None);
        n.paint_field(S, &json!([[1.9e10, -2e9, 1e5, "asteroids"], [1.9e10 + 7e4, -2e9, 1e5, "asteroids"]])).unwrap();
        assert_eq!(count(&n), 2);
        // Bigger over both: one is left. Rubbed out at its edge: the eraser stays on top.
        n.paint_field(S, &json!([[1.9e10, -2e9, 1e6, "nebula"]])).unwrap();
        assert_eq!(count(&n), 1);
        n.paint_field(S, &json!([[1.9e10 + 1e6, -2e9, 1e5, ""]])).unwrap();
        assert_eq!(count(&n), 2);
        n.unpaint_field(S).unwrap();
        n.unpaint_field(S).unwrap();
        assert_eq!(count(&n), 2);
        // Off beside everything: nothing to keep. All off, and back.
        n.paint_field(S, &json!([[0.0, 0.0, 1e5, ""]])).unwrap();
        assert_eq!(count(&n), 2);
        n.clear_fields(S);
        assert_eq!(count(&n), 0);
        n.unpaint_field(S).unwrap();
        assert_eq!(count(&n), 2);
    }

    #[test]
    fn refuses_what_is_no_field_and_keeps_maps_apart() {
        let mut n = Nav::load(None);
        for bad in [json!([[0.0, 0.0, 1e5, "water"]]), json!([[1e14, 0.0, 1e5, "nebula"]]), json!([[0.0, 0.0, 0.0, "nebula"]]), json!("x")] {
            assert!(n.paint_field(S, &bad).is_err());
        }
        assert!(n.paint_field("Daymar", &json!([[0.0, 0.0, 1e5, "nebula"]])).is_err());
        n.paint_field("Space (Pyro)", &json!([[0.0, 0.0, 1e5, "nebula"]])).unwrap();
        assert_eq!(count(&n), 0);
        assert!(n.unpaint_field(S).is_err());
    }
}
