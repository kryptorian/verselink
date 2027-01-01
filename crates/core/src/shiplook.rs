//! "Match my ship": the player links a look (one of the themes, or their own colour) to a ship or to
//! every ship of a maker, and the app and its overlays wear it while the player is in that ship.
//! On foot it wears the theme the player picked for that (Settings), the original look at first.
//! Saved in data_dir/ship-looks.json. The telemetry doesn't say what colour a cockpit is, so the
//! player picks it.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

/// "default" is the original look; "own" is the original look in the player's colour.
const LOOKS: [&str; 6] = ["default", "glass", "amber", "carbon", "nebula", "own"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    /// A ship ("Drake Cutlass Black") or, with `maker`, the first word(s) of a maker's name ("Drake").
    pub name: String,
    #[serde(default)]
    pub maker: bool,
    pub theme: String,
    /// "#rrggbb", only for "own".
    #[serde(default)]
    pub colour: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShipLooks {
    pub on: bool,
    pub links: Vec<Link>,
    /// The theme while on foot (Settings > On foot), "same" for no change.
    #[serde(default = "original")]
    pub foot: String,
}

fn original() -> String {
    "default".into()
}

impl Default for ShipLooks {
    fn default() -> Self {
        Self { on: true, links: Vec::new(), foot: original() }
    }
}

fn plain(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The same ship, with or without its maker in front ("Cutlass Black", "Drake Cutlass Black").
pub fn same_ship(a: &str, b: &str) -> bool {
    let (a, b) = (plain(a), plain(b));
    !a.is_empty() && !b.is_empty() && (a == b || a.ends_with(&format!(" {b}")) || b.ends_with(&format!(" {a}")))
}

fn made_by(maker: &str, ship: &str, manufacturer: &str) -> bool {
    let m = plain(maker);
    !m.is_empty() && [plain(manufacturer), plain(ship)].iter().any(|x| *x == m || x.starts_with(&format!("{m} ")))
}

impl ShipLooks {
    const FILE: &str = "ship-looks.json";

    pub fn load(dir: &Path) -> Self {
        let saved = std::fs::read(dir.join(Self::FILE)).ok().and_then(|b| serde_json::from_slice::<Self>(&b).ok());
        saved.filter(Self::valid).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(Self::FILE), serde_json::to_vec_pretty(self)?)
    }

    pub fn valid(&self) -> bool {
        (self.foot == "same" || (self.foot != "own" && LOOKS.contains(&self.foot.as_str())))
            && self.links.len() <= 500
            && self.links.iter().all(|l| {
                let colour_ok = match (l.theme.as_str(), l.colour.as_deref()) {
                    ("own", Some(c)) => c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()),
                    ("own", None) => false,
                    (_, c) => c.is_none(),
                };
                LOOKS.contains(&l.theme.as_str()) && colour_ok && !l.name.trim().is_empty() && l.name.len() <= 100
            })
    }

    /// The look for a ship: its own link first, then its maker's.
    pub fn find(&self, ship: &str, manufacturer: &str) -> Option<&Link> {
        if !self.on {
            return None;
        }
        let exact = |l: &&Link| !l.maker && plain(&l.name) == plain(ship);
        self.links.iter().find(exact)
            .or_else(|| self.links.iter().find(|l| !l.maker && same_ship(&l.name, ship)))
            .or_else(|| self.links.iter().find(|l| l.maker && made_by(&l.name, ship, manufacturer)))
    }
}

/// What to wear: the theme picked for on foot, else the ship's own look, else the usual theme.
pub fn worn(looks: &ShipLooks, ship: Option<&(String, String)>, on_foot: bool) -> Value {
    if on_foot && looks.foot != "same" {
        return json!({ "ship": null, "theme": looks.foot, "colour": null, "foot": true });
    }
    view(ship.map(|s| s.0.as_str()), ship.and_then(|(n, m)| looks.find(n, m)))
}

/// Walking or floating (EVA), also inside a ship; false in a seat and None outside the game.
/// The same rule as the Dashboard's Flight / On foot switch (seeMode in dash.js).
pub fn on_foot(frame: &Value) -> Option<bool> {
    let walking = matches!(frame.pointer("/actor/state/locomotion").and_then(Value::as_str), Some("ACTOR_LOCOMOTION_STATE_ON_FOOT" | "ACTOR_LOCOMOTION_STATE_EVA"));
    let has = |p: &str, v: &str| frame.pointer(p).and_then(Value::as_str) == Some(v);
    // The game may leave the ship out for a turret gunner.
    let gunner = has("/actor/state/crew_role", "ACTOR_CREW_ROLE_GUNNER") || has("/actor/state/operator_mode", "ACTOR_OPERATOR_MODE_TURRET");
    if !walking && (gunner || frame.pointer("/vehicle/state").is_some_and(|s| !s.is_null())) {
        return Some(false);
    }
    let in_game = frame.pointer("/game/state").and_then(Value::as_str) == Some("GAME_STATE_IN_GAME") || frame.get("actor").is_some_and(|a| !a.is_null());
    in_game.then_some(true)
}

/// The look worn right now, with the ship it is for. All null: the player's usual theme.
pub fn view(ship: Option<&str>, link: Option<&Link>) -> Value {
    json!({ "ship": ship, "theme": link.map(|l| &l.theme), "colour": link.and_then(|l| l.colour.as_ref()) })
}

/// Ship name and maker out of a telemetry frame, None when not in a ship.
pub fn ship_of(frame: &Value) -> Option<(String, String)> {
    let st = frame.pointer("/vehicle/state")?;
    let s = |k: &str| st[k].as_str().unwrap_or("").to_owned();
    Some((s("name"), s("manufacturer"))).filter(|(n, _)| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gunner_is_not_on_foot() {
        let f = |loc: &str, role: &str| json!({ "actor": { "state": { "locomotion": loc, "crew_role": role } } });
        assert_eq!(on_foot(&f("ACTOR_LOCOMOTION_STATE_SEATED", "ACTOR_CREW_ROLE_GUNNER")), Some(false));
        assert_eq!(on_foot(&f("ACTOR_LOCOMOTION_STATE_ON_FOOT", "ACTOR_CREW_ROLE_UNSPECIFIED")), Some(true));
    }

    fn link(name: &str, maker: bool, theme: &str, colour: Option<&str>) -> Link {
        Link { name: name.into(), maker, theme: theme.into(), colour: colour.map(Into::into) }
    }

    #[test]
    fn a_ship_link_beats_its_maker_and_names_match_loosely() {
        let mut l = ShipLooks { foot: original(), on: true, links: vec![link("Drake", true, "amber", None), link("Drake Cutlass Black", false, "own", Some("#ff8800")), link("Aegis Sabre", false, "glass", None)] };
        assert!(l.valid());
        assert_eq!(l.find("Drake Cutlass Black", "Drake Interplanetary").unwrap().theme, "own");
        assert_eq!(l.find("Cutlass Black", "Drake Interplanetary").unwrap().theme, "own");
        assert_eq!(l.find("Drake Cutter", "Drake Interplanetary").unwrap().theme, "amber");
        assert_eq!(l.find("Cutter", "Drake Interplanetary").unwrap().theme, "amber");
        assert!(l.find("Aegis Sabre Comet", "Aegis Dynamics").is_none());
        assert!(l.find("RSI Aurora", "Roberts Space Industries").is_none());
        l.on = false;
        assert!(l.find("Drake Cutter", "Drake Interplanetary").is_none());
    }

    #[test]
    fn on_foot_wears_the_theme_picked_for_it() {
        let ship = ("Drake Cutter".to_owned(), "Drake Interplanetary".to_owned());
        let mut l = ShipLooks { links: vec![link("Drake", true, "amber", None)], ..Default::default() };
        assert_eq!(worn(&l, Some(&ship), false)["theme"], "amber");
        assert_eq!(worn(&l, Some(&ship), true)["theme"], "default"); // walking about in the ship
        assert_eq!(worn(&l, None, true)["theme"], "default");
        assert!(worn(&l, None, false)["theme"].is_null());
        l.on = false; // ship looks off doesn't turn this off
        assert_eq!(worn(&l, None, true)["theme"], "default");
        l.on = true;
        l.foot = "nebula".into();
        assert_eq!(worn(&l, Some(&ship), true)["theme"], "nebula");
        assert_eq!(worn(&l, Some(&ship), false)["theme"], "amber");
        assert!(l.valid());
        for bad in ["own", "pink", ""] {
            assert!(!ShipLooks { foot: bad.into(), ..l.clone() }.valid());
        }
        l.foot = "same".into();
        assert!(l.valid());
        assert_eq!(worn(&l, Some(&ship), true)["theme"], "amber");
        assert!(worn(&l, None, true)["theme"].is_null());
        // Saved before 0.4.98.
        assert!(serde_json::from_str::<ShipLooks>(r#"{"on":false,"links":[]}"#).unwrap().foot == "default");
    }

    #[test]
    fn on_foot_comes_from_the_telemetry() {
        let f = |loc: &str, veh: Value| json!({ "game": { "state": "GAME_STATE_IN_GAME" }, "actor": { "state": { "locomotion": loc } }, "vehicle": veh });
        let ship = json!({ "state": { "name": "Drake Cutter" } });
        assert_eq!(on_foot(&f("ACTOR_LOCOMOTION_STATE_SEATED", ship.clone())), Some(false));
        assert_eq!(on_foot(&f("ACTOR_LOCOMOTION_STATE_ON_FOOT", ship)), Some(true));
        assert_eq!(on_foot(&f("ACTOR_LOCOMOTION_STATE_EVA", Value::Null)), Some(true));
        assert_eq!(on_foot(&json!({ "game": { "state": "GAME_STATE_MAIN_MENU" } })), None);
    }

    #[test]
    fn bad_links_are_refused_and_a_damaged_file_is_ignored() {
        for l in [link("X", false, "pink", None), link("X", false, "own", None), link("X", false, "own", Some("red")), link("X", false, "own", Some("#ff88é")), link("X", false, "glass", Some("#ff8800")), link(" ", false, "glass", None)] {
            assert!(!ShipLooks { foot: original(), on: true, links: vec![l.clone()] }.valid(), "{l:?}");
        }
        let dir = std::env::temp_dir().join(format!("scdash-shiplook-{}", std::process::id()));
        let l = ShipLooks { foot: "glass".into(), on: false, links: vec![link("Aegis", true, "own", Some("#00ff88"))] };
        l.save(&dir).unwrap();
        assert_eq!(ShipLooks::load(&dir), l);
        std::fs::write(dir.join(ShipLooks::FILE), b"{").unwrap();
        assert_eq!(ShipLooks::load(&dir), ShipLooks::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
