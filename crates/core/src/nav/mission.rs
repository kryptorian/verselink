//! The place a mission sends you to. The game gives the title of the tracked mission and its current objective as
//! text ("Deliver 12/32 SCU of Medical Supplies to Ruin Station"), no position and no list of places: the name is
//! read out of that text. The position comes from the player's next `/showlocation`, as for every place (explore.rs).
use super::*;

/// What comes before a place's name, the surest first.
const BEFORE: [&str; 11] = ["to", "at", "inside", "in", "near", "around", "outside", "on", "above", "from", "for"];
/// "Report to Clovus Darneely": a person.
const PERSON: [&str; 7] = ["talk", "speak", "report", "back", "listen", "introduce", "message"];
/// Small words inside a name, such as "Port of Olisar".
const INSIDE: [&str; 5] = ["of", "the", "de", "and", "&"];
/// A quantum marker with only such words in its name says nothing about the place.
const PLAIN: [&str; 18] = ["mission", "objective", "contract", "marker", "location", "destination", "waypoint", "target", "point", "area", "site", "zone", "unknown", "the", "of", "search", "beacon", "tracked"];
/// The same mission at another place this far off is another place.
pub(super) const SAME_M: f64 = 100_000.0;

/// Whether the game's marker has no name of its own.
pub(super) fn unnamed(marker: &str) -> bool {
    marker.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).all(|w| PLAIN.contains(&w) || w.bytes().all(|b| b.is_ascii_digit()))
}

/// The names in a text that come after a word like "to" or "at", the surest first.
fn names(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let big = |w: &str| w.trim_start_matches(|c: char| !c.is_alphanumeric()).chars().next().is_some_and(char::is_uppercase);
    let ends = |w: &str| w.ends_with([',', '.', ';', ':', '!', '?', ')', ']']);
    let mut out: Vec<(usize, String)> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let Some(rank) = BEFORE.iter().position(|b| *b == bare(w)) else { continue };
        if i > 0 && PERSON.contains(&bare(words[i - 1]).as_str()) {
            continue;
        }
        let mut at = i + 1;
        if words.get(at).is_some_and(|w| w.eq_ignore_ascii_case("the")) && words.get(at + 1).is_some_and(|w| big(w)) {
            at += 1;
        }
        let mut name: Vec<&str> = Vec::new();
        while let Some(w) = words.get(at).filter(|_| name.len() < 6) {
            let number = !name.is_empty() && w.starts_with(|c: char| c.is_ascii_digit());
            let joins = !name.is_empty() && INSIDE.contains(w) && words[at + 1..].iter().find(|w| !INSIDE.contains(w)).is_some_and(|w| big(w));
            if !(big(w) || number || joins) {
                break;
            }
            name.push(w);
            at += 1;
            if ends(w) {
                break;
            }
        }
        let name = name.join(" ").trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
        if name.chars().count() >= 3 {
            out.push((rank, name));
        }
    }
    out.sort_by_key(|(r, _)| *r);
    out.into_iter().map(|(_, n)| n).collect()
}

impl Nav {
    /// The place in a mission's objective, or in its title.
    pub(super) fn place_in(&self, objective: &str, title: &str) -> Option<String> {
        [objective, title].into_iter().find_map(|text| {
            names(text).into_iter().find(|n| self.is_place(n) && !unnamed(n)).or_else(|| {
                // In any language: a place the app has heard of already.
                let low = text.to_lowercase();
                let whole = |n: &str| low.match_indices(&n.to_lowercase()).any(|(i, m)| !low[..i].ends_with(char::is_alphanumeric) && !low[i + m.len()..].starts_with(char::is_alphanumeric));
                self.saved.qt_seen.iter().filter(|n| n.chars().count() >= 4 && !unnamed(n) && self.is_place(n) && whole(n)).max_by_key(|n| n.len()).cloned()
            })
        })
    }

    /// What to call the place a jump to a marker without a name ended at: the mission's place, or else the mission
    /// itself (true).
    pub(super) fn mission_place(&self) -> Option<(String, bool)> {
        let (title, objective) = self.tracked()?;
        self.place_in(objective, title).map(|n| (n, false)).or_else(|| clean_name(title).map(|t| (t, true)))
    }

    /// The name for a spot called after a mission: None if that spot is on the map, "Title 2" for another place.
    pub(super) fn mission_name(&self, title: &str, f: &Fix) -> Option<String> {
        let here = self.shown(At { pos: f.pos, t: f.at_ms, body: &f.body, system: system_of(&f.body, &f.path) });
        let mut n = 1;
        loop {
            let name = if n == 1 { title.to_owned() } else { format!("{title} {n}") };
            let Some(b) = self.saved.bookmarks.iter().find(|b| b.found == name) else { return Some(name) };
            if b.body_key() == f.body_key() && here.zip(self.shown(b.at())).is_some_and(|(a, c)| a.sub(c).len() < SAME_M) {
                return None;
            }
            n += 1;
        }
    }

    /// A place reached that is on the map without a picture: its spot, once each time the app runs.
    pub(super) fn bare_spot(&mut self, name: &str) -> Option<(u64, String)> {
        let b = self.saved.bookmarks.iter().find(|b| b.found.eq_ignore_ascii_case(name)).or_else(|| self.saved.bookmarks.iter().find(|b| b.name.eq_ignore_ascii_case(name)))?;
        let out = (b.id, b.name.clone());
        (b.shot.is_empty() && self.explore.pictured.insert(b.id)).then_some(out)
    }

    /// The spot the last position put on the map or made exact, if it has no picture yet.
    pub fn take_bare(&mut self) -> Option<(u64, String)> {
        self.explore.bare.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_place_in_a_mission() {
        let mut n = Nav::load(None);
        n.saved.qt_seen.push("Kudre Ore".into());
        for (objective, title, want) in [
            ("Deliver 12/32 SCU of Medical Supplies to Ruin Station", "", Some("Ruin Station")),
            ("Deliver 3/5 boxes to Area18", "", Some("Area18")),
            ("Take the package from HDMS-Edmond to Shubin Mining Facility SAL-2.", "", Some("Shubin Mining Facility SAL-2")),
            ("Eliminate hostiles at Jumptown on Yela 2/6", "", Some("Jumptown")),
            ("Collect the crates", "Hauling: Lorville to Ruin Station", Some("Ruin Station")),
            ("Go to the Port of Olisar", "", Some("Port of Olisar")),
            ("Report to Clovus Darneely", "Bounty", None),
            ("Go to the marked location", "Clear the wreck", None),
            ("Travel to Hurston", "", None),
            ("Travel to Stanton", "", None),
            ("Go to Mission Area 2", "", None),
            ("Fliege zur Kudre Ore und lande", "", Some("Kudre Ore")),
            ("", "", None),
        ] {
            assert_eq!(n.place_in(objective, title).as_deref(), want, "{objective} / {title}");
        }
        assert!(unnamed("") && unnamed("Mission Objective") && unnamed("Search Area 3") && !unnamed("Kudre Ore") && !unnamed("OM-1"));
    }
}
