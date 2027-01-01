//! Landing near a mission's objective. Such a spot is called after the type of objective ("Delivery objective"), not
//! after the mission, and the app asks what the ground is like there instead of what place it is. The game gives no
//! position of an objective: the app knows one by a quantum jump to the mission's own marker, or the player says so.
use super::*;

/// That long after the jump, and that far from it, the player is still about the objective.
const ABOUT_MS: i64 = 30 * 60 * 1000;
const ABOUT_M: f64 = 100_000.0;
/// This close to a spot of the map it is the same place.
const SAME_M: f64 = 1_000.0;

/// What the ground can be: its key, name, and the pictures it gives a spot (pictures.rs).
pub const GROUNDS: [(&str, &str, &[&str]); 8] = [
    ("water", "Water", &["water"]),
    ("beach", "Beach", &["water", "sand"]),
    ("sand", "Sand", &["sand"]),
    ("rock", "Rock", &["rock"]),
    ("grass", "Grass", &["grass"]),
    ("forest", "Forest", &["leafy"]),
    ("snow", "Snow", &["snow"]),
    ("cave", "Cave", &["cave"]),
];

/// Types of objective by the words in its text, the surest first. A word with "-" counts from its start.
const TYPES: [(&str, &[&str]); 10] = [
    ("Delivery", &["deliver-", "drop-off", "dropoff", "haul-", "courier", "cargo", "scu"]),
    ("Bounty", &["bounty", "fugitive", "wanted"]),
    ("Rescue", &["rescue-", "medical", "extract-", "evacuat-"]),
    ("Defence", &["defend-", "defen-", "protect-", "escort-", "guard-"]),
    ("Combat", &["eliminat-", "kill-", "neutrali-", "destroy-", "hostile-", "clear", "attack-", "defeat-"]),
    ("Mining", &["mine", "mining", "ore"]),
    ("Salvage", &["salvag-", "scrap-"]),
    ("Repair", &["repair-", "restor-", "fix", "maintenance", "reboot-", "refuel-"]),
    ("Pickup", &["collect-", "retriev-", "recover-", "pick", "pickup", "gather-", "steal-"]),
    ("Search", &["search-", "investigat-", "locate", "find", "scan-", "explor-", "inspect-", "missing"]),
];

#[derive(Debug)]
pub(super) struct Objective {
    /// Its type; "" if the text doesn't tell.
    what: String,
    title: String,
    since: i64,
    flown_m: f64,
    /// The player said so: a position from before counts too.
    by_hand: bool,
    spot: Option<u64>,
    ground: Option<usize>,
    /// The question was answered, or turned down.
    asked: bool,
}

/// What to ask after a landing at an objective.
#[derive(Debug, PartialEq)]
pub struct AskGround {
    /// "Delivery objective"
    pub name: String,
    pub title: String,
    /// The spot is on the map, or can be: the app knows where it is.
    pub known: bool,
}

/// "Deliver 3/5 boxes" is a delivery; "" if no word tells.
pub(super) fn type_of(objective: &str, title: &str) -> &'static str {
    [objective, title].into_iter().find_map(|text| {
        let low = text.to_lowercase();
        let words: Vec<&str> = low.split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).collect();
        let has = |k: &str| k.strip_suffix('-').map_or_else(|| words.contains(&k), |k| words.iter().any(|w| w.starts_with(k)));
        TYPES.iter().find(|(_, list)| list.iter().any(|k| has(k))).map(|t| t.0)
    }).unwrap_or("")
}

fn called(what: &str) -> String {
    if what.is_empty() { "Mission objective".into() } else { format!("{what} objective") }
}

/// On the ground: the ship has landed, or the player is out of it.
fn grounded(frame: Option<&Value>) -> bool {
    frame.is_some_and(|f| match f.pointer("/vehicle/state") {
        Some(s) => s.pointer("/flight/state/is_landed") == Some(&Value::Bool(true)),
        None => f.get("actor").is_some(),
    })
}

impl Nav {
    /// A jump ended at the mission's marker.
    pub(super) fn at_objective(&mut self, now_ms: i64) -> Option<String> {
        let (title, text) = self.tracked()?;
        let o = Objective { what: type_of(text, title).into(), title: title.to_owned(), since: now_ms, flown_m: 0.0, by_hand: false, spot: None, ground: None, asked: false };
        let name = called(&o.what);
        self.explore.objective = Some(o);
        Some(name)
    }

    /// Flown on from it, for so long and so far.
    pub(super) fn leave_objective(&mut self, m: f64, now_ms: i64) {
        if let Some(o) = &mut self.explore.objective {
            o.flown_m += m;
            if o.flown_m > ABOUT_M || now_ms - o.since > ABOUT_MS {
                self.explore.objective = None;
            }
        }
    }

    /// The player went on to something else meanwhile, such as on foot.
    fn old_objective(&mut self, now_ms: i64) {
        self.leave_objective(0.0, now_ms);
    }

    /// "My mission objective": the player says that it is here.
    pub fn objective_here(&mut self, frame: Option<&Value>, now_ms: i64) -> Result<String, String> {
        let (title, text) = self.tracked().map_or((String::new(), String::new()), |(t, o)| (t.to_owned(), o.to_owned()));
        let mut o = Objective { what: type_of(&text, &title).into(), title, since: now_ms, flown_m: 0.0, by_hand: true, spot: None, ground: None, asked: false };
        if self.spot_now(frame, now_ms).is_ok() {
            o.spot = Some(self.objective_spot(&o, frame, now_ms)?);
        }
        let said = match o.spot {
            Some(id) => format!("Saved {}.", self.spot_name(id).unwrap_or_default()),
            None => "Type /showlocation to put it on your map.".to_owned(),
        };
        self.explore.objective = Some(o);
        Ok(said)
    }

    /// Whether to ask about the ground: landed on a planet near the objective, and nobody said yet.
    pub fn ask_ground(&self, frame: Option<&Value>, now_ms: i64) -> Option<AskGround> {
        let o = self.explore.objective.as_ref().filter(|o| !o.asked && o.ground.is_none() && now_ms - o.since <= ABOUT_MS)?;
        let planet = body(frame);
        if !grounded(frame) || planet.is_empty() || self.marks_space(frame) {
            return None;
        }
        // At a place with a name of its own on the map already there is nothing to ask.
        let near = self.spot_here(frame, now_ms);
        if near.is_some_and(|b| Some(b.id) != o.spot && (!b.near || !b.look.icons.is_empty())) {
            return None;
        }
        Some(AskGround { name: called(&o.what), title: o.title.clone(), known: o.spot.is_some() || self.typed_there(o, frame, now_ms) })
    }

    /// The position of the player counts for it: taken since they came.
    fn typed_there(&self, o: &Objective, frame: Option<&Value>, now_ms: i64) -> bool {
        self.fixes.last().is_some_and(|f| (o.by_hand || f.at_ms >= o.since) && f.body_key() == body(frame)) && self.spot_now(frame, now_ms).is_ok()
    }

    /// The spot of the map closest to the player, if they are at it.
    fn spot_here(&self, frame: Option<&Value>, now_ms: i64) -> Option<&Bookmark> {
        let f = self.fixes.last()?;
        let (pos, t, _) = self.spot_now(frame, now_ms).ok()?;
        self.spot_at(At { pos, t, body: f.body_key(), system: system_of(&f.body, &f.path) }, SAME_M, |_| true)
    }

    fn spot_at(&self, here: At, within: f64, is: impl Fn(&Bookmark) -> bool) -> Option<&Bookmark> {
        let all = self.saved.bookmarks.iter().filter(|b| b.body_key() == here.body && is(b));
        all.filter_map(|b| Some((self.apart(here, b.at())?, b))).filter(|x| x.0 < within).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }

    /// Puts the objective on the map where the player is; a spot that is there already is it.
    fn objective_spot(&mut self, o: &Objective, frame: Option<&Value>, now_ms: i64) -> Result<u64, String> {
        if let Some(id) = self.spot_here(frame, now_ms).map(|b| b.id) {
            self.note_mission(id, &o.title);
            return Ok(id);
        }
        let name = called(&o.what);
        let name = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") }).find(|n| !self.saved.bookmarks.iter().any(|b| b.name == *n)).unwrap_or(name);
        let b = self.save_here(&name, "mission", "", frame, now_ms)?;
        self.note_mission(b.id, &o.title);
        Ok(b.id)
    }

    fn note_mission(&mut self, id: u64, title: &str) {
        if let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.id == id && b.note.is_empty() && !title.is_empty()) {
            b.note = format!("Mission: {title}");
        }
        self.store();
    }

    /// The player doesn't say: not asked again here.
    pub fn no_ground(&mut self) {
        if let Some(o) = &mut self.explore.objective {
            o.asked = true;
        }
    }

    /// "Terrain sand": what the ground is like at the objective, or else at the spot the player is at.
    pub fn set_ground(&mut self, key: &str, frame: Option<&Value>, now_ms: i64) -> Result<String, String> {
        let g = GROUNDS.iter().position(|g| g.0 == key).ok_or("Unknown kind of ground.")?;
        let label = GROUNDS[g].1.to_lowercase();
        self.old_objective(now_ms);
        // One that is settled stays as it is: it's about where the player is now.
        let Some(mut o) = self.explore.objective.take_if(|o| !o.asked || o.spot.is_none()) else {
            let id = self.spot_here(frame, now_ms).map(|b| b.id).ok_or("There is no spot here yet. Save one first, then say what the ground is like.")?;
            self.ground_of(id, g, frame, now_ms);
            return Ok(format!("{} at {}.", GROUNDS[g].1, self.spot_name(id).unwrap_or_default()));
        };
        (o.ground, o.asked) = (Some(g), true);
        let spot = match o.spot.filter(|id| self.saved.bookmarks.iter().any(|b| b.id == *id)) {
            Some(id) => Ok(Some(id)),
            None if self.typed_there(&o, frame, now_ms) => self.objective_spot(&o, frame, now_ms).map(Some),
            None => Ok(None),
        };
        let out = match spot {
            Ok(Some(id)) => {
                o.spot = Some(id);
                self.ground_of(id, g, frame, now_ms);
                Ok(format!("Saved {}, ground: {label}.", self.spot_name(id).unwrap_or_default()))
            }
            Ok(None) => Ok(format!("Got it, {label}. Type /showlocation and it goes on your map.")),
            Err(e) => Err(e),
        };
        self.explore.objective = Some(o);
        out
    }

    /// The pictures of that ground on the spot; water and a beach also go on the planet's map.
    fn ground_of(&mut self, id: u64, g: usize, frame: Option<&Value>, now_ms: i64) {
        let (key, _, icons) = GROUNDS[g];
        if let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.id == id) {
            b.look.icons.retain(|i| !GROUNDS.iter().any(|g| g.2.contains(&i.as_str())));
            b.look.icons.extend(icons.iter().map(|i| (*i).to_owned()));
            b.look.icons = Look::clean_icons(&json!(b.look.icons));
        }
        self.store();
        // Where that can't be worked out, the pictures say it.
        let _ = match key {
            "water" => self.water_here(frame, true, now_ms),
            "beach" => self.at_beach(self.ship_way(frame).unwrap_or(f64::NAN), true, now_ms),
            _ => return,
        };
    }

    /// A new position: the objective goes on the map, with the ground if the player said it before. `own` is a place
    /// with its own name that this position belongs to.
    pub(super) fn objective_fix(&mut self, own: bool, frame: Option<&Value>, now_ms: i64) {
        self.old_objective(now_ms);
        let Some(mut o) = self.explore.objective.take() else { return };
        let down = grounded(frame);
        let old = o.spot.and_then(|id| self.saved.bookmarks.iter().find(|b| b.id == id)).cloned();
        let new = match &old {
            // So far it was where the jump ended: where you land is better.
            Some(b) if b.near && b.kind == "mission" && down && self.spot_here(frame, now_ms).is_none_or(|n| n.id == b.id) => {
                let f = self.fixes.last().cloned();
                if let Some((f, b)) = f.zip(self.saved.bookmarks.iter_mut().find(|x| x.id == b.id)) {
                    (b.pos, b.saved_ms, b.body, b.path, b.surface, b.near, b.flown, b.qt) = (f.pos, f.at_ms, f.body, f.path, f.surface, false, false, None);
                }
                self.store();
                self.explore.news = Some(format!("{} is now where you landed.", b.name));
                None
            }
            Some(_) => None,
            // That place's spot is it.
            None if own => self.spot_here(frame, now_ms).map(|b| b.id),
            None => self.new_objective(&o, down, frame, now_ms),
        };
        if new.is_some() {
            o.spot = new;
            if let Some((id, g)) = new.zip(o.ground) {
                self.ground_of(id, g, frame, now_ms);
            }
        }
        self.explore.objective = Some(o);
    }

    /// The objective's own spot, put on the map by the app: where the jump ended, or where the player landed.
    fn new_objective(&mut self, o: &Objective, down: bool, frame: Option<&Value>, now_ms: i64) -> Option<u64> {
        if let Some(b) = self.spot_here(frame, now_ms) {
            return Some(b.id);
        }
        // The player doesn't want places from the app, or took this one off.
        if o.ground.is_none() && (self.saved.found_off || self.saved.found_hidden.contains(&o.title)) {
            return None;
        }
        if !down {
            // From an earlier visit: another jump ends somewhere else, the objective is the same.
            let f = self.fixes.last()?;
            if let Some(b) = self.spot_at(f.at(), mission::SAME_M, |b| b.found == o.title) {
                return b.near.then_some(b.id);
            }
        }
        let id = self.objective_spot(o, frame, now_ms).ok()?;
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id)?;
        b.found = o.title.clone();
        if !down {
            (b.near, b.qt) = (true, Some(true));
        }
        let name = b.name.clone();
        self.explore.news = Some(format!("New on your map: {name}{}.", if down { "" } else { ", about here" }));
        self.explore.pictured.insert(id);
        self.explore.bare = Some((id, name));
        self.store();
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_798_000_000_000;
    const SPIN: Spin = Spin { cx: 1e10, cy: 0.0, omega: 1e-4, t_ref_ms: T, at_ms: T, r_m: 295e3, span_s: 0.0 };

    fn ship(down: bool, objective: &str) -> Value {
        json!({ "actor": { "state": { "location": { "hierarchy": [{ "display_name": "Stanton", "id": "StantonStar" }, { "display_name": "Daymar", "id": "Stanton2b" }] },
                "tracked_contract": { "details": { "contract_id": "c", "title": "Lost crew", "current_objective": { "text": objective }, "objectives_completed": 0, "objectives_total": 3 } } } },
            "vehicle": { "state": { "name": "Cutlass", "quantum_travel": { "state": "QUANTUM_TRAVEL_STATE_IDLE" },
                "flight": { "state": { "is_landed": down }, "instruments": { "speed": if down { 0.0 } else { 100.0 }, "heading": 90.0, "altitude": 5.0, "radar_altitude": 5.0 } } } } })
    }

    /// On Daymar, at the mission's marker since T.
    fn there(objective: &str) -> Nav {
        let mut n = Nav::load(None);
        n.saved.spins.insert("Daymar".into(), SPIN);
        n.witness(&ship(false, objective), T);
        n.at_objective(T).unwrap();
        n
    }

    fn fix(n: &mut Nav, east_m: f64, f: &Value, t: i64) {
        let a = east_m / 295e3;
        n.fix(SPIN.to_system(Pos { x: 295e3 * a.cos(), y: 295e3 * a.sin(), z: 0.0 }, t), "", "Daymar", true, t);
        n.after_fix();
        n.explore_fix(Some(f));
    }

    #[test]
    fn the_type_of_an_objective() {
        for (objective, title, want) in [
            ("Deliver 3/5 boxes to Area18", "", "Delivery"),
            ("Eliminate hostiles 0/5", "", "Combat"),
            ("Go to the marked location", "Clear the wreck", "Combat"),
            ("Retrieve the black box", "", "Pickup"),
            ("Salvage the wreck", "", "Salvage"),
            ("Investigate the cave for clues", "", "Search"),
            ("Repair the comm array", "", "Repair"),
            ("Explore more", "", "Search"),
            ("Geh zum Ziel", "Auftrag", ""),
            ("", "", ""),
        ] {
            assert_eq!(type_of(objective, title), want, "{objective} / {title}");
        }
    }

    #[test]
    fn landing_first_then_the_position() {
        let mut n = there("Deliver 0/3 boxes");
        let (air, down) = (ship(false, "Deliver 0/3 boxes"), ship(true, "Deliver 0/3 boxes"));
        assert_eq!(n.ask_ground(Some(&air), T + 1_000), None);
        assert_eq!(n.ask_ground(Some(&down), T + 1_000), Some(AskGround { name: "Delivery objective".into(), title: "Lost crew".into(), known: false }));
        assert!(n.set_ground("sand", Some(&down), T + 2_000).unwrap().contains("/showlocation"));
        assert!(n.ask_ground(Some(&down), T + 3_000).is_none() && n.saved.bookmarks.is_empty());
        fix(&mut n, 0.0, &down, T + 4_000);
        let b = &n.saved.bookmarks[0];
        assert_eq!((b.name.as_str(), b.kind.as_str(), b.note.as_str(), b.near), ("Delivery objective", "mission", "Mission: Lost crew", false));
        assert_eq!(b.look.icons, ["sand"]);
        // Typed again there: still one spot.
        fix(&mut n, 200.0, &down, T + 60_000);
        assert_eq!(n.saved.bookmarks.len(), 1);
    }

    #[test]
    fn the_position_first_then_landing() {
        let mut n = there("Find the crew");
        let (air, down) = (ship(false, "Find the crew"), ship(true, "Find the crew"));
        fix(&mut n, 0.0, &air, T + 4_000);
        assert!(n.saved.bookmarks[0].near && n.saved.bookmarks[0].qt == Some(true));
        // Landed 8 km on: the spot goes where you are, and the ground is asked.
        fix(&mut n, 8_000.0, &down, T + 90_000);
        assert!(n.saved.bookmarks.len() == 1 && !n.saved.bookmarks[0].near);
        assert!(n.ask_ground(Some(&down), T + 91_000).is_some_and(|g| g.known));
        assert_eq!(n.set_ground("beach", Some(&down), T + 92_000).unwrap(), "Saved Search objective, ground: beach.");
        assert_eq!(n.saved.bookmarks[0].look.icons, ["water", "sand"]);
        assert!(!n.painted("Daymar")["dabs"].as_array().unwrap().is_empty());
        // Much later it's over.
        n.leave_objective(ABOUT_M + 1.0, T + 100_000);
        assert!(n.explore.objective.is_none());
    }

    #[test]
    fn not_asked_twice_and_not_at_a_named_place() {
        let down = ship(true, "Deliver 0/3 boxes");
        let mut n = there("Deliver 0/3 boxes");
        n.no_ground();
        assert_eq!(n.ask_ground(Some(&down), T + 1_000), None);
        // Still saved by its type at the next position, just without the ground.
        fix(&mut n, 0.0, &down, T + 2_000);
        assert!(n.saved.bookmarks[0].name == "Delivery objective" && n.saved.bookmarks[0].look.icons.is_empty());
        // Landed right at a spot of your own: that one is it, and nothing new comes.
        let mut n = there("Deliver 0/3 boxes");
        n.explore.objective = None;
        fix(&mut n, 0.0, &down, T);
        n.save("My base", "base", "").unwrap();
        n.at_objective(T).unwrap();
        fix(&mut n, 300.0, &down, T + 2_000);
        assert_eq!(n.saved.bookmarks.len(), 1);
    }

    #[test]
    fn said_by_hand() {
        let down = ship(true, "Mine 0/20 SCU of ore");
        let mut n = there("Mine 0/20 SCU of ore");
        n.explore.objective = None;
        assert!(n.objective_here(Some(&down), T).unwrap().contains("/showlocation"));
        assert!(n.ask_ground(Some(&down), T).is_some_and(|g| !g.known));
        fix(&mut n, 0.0, &down, T + 1_000);
        assert_eq!(n.saved.bookmarks[0].kind, "mission");
        n.explore.objective = None;
        // The ground of any spot you are at can be said later.
        assert!(n.set_ground("rock", Some(&down), T + 2_000).unwrap().starts_with("Rock at "));
        assert_eq!(n.saved.bookmarks[0].look.icons, ["rock"]);
        fix(&mut n, 50_000.0, &down, T + 60_000);
        assert!(n.set_ground("rock", Some(&down), T + 61_000).is_err());
    }
}
