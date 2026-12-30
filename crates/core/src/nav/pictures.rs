//! Pictures of a place: the player's own screenshots on the map. The game's screenshot key makes them; the
//! app finds the new file and gives it the position of the `/showlocation` typed around the same time. Icons
//! and the description come from the player or from the AI on this PC (pins.rs), never from telemetry.
use super::*;

/// A screenshot belongs to a `/showlocation` at most this long before or after it.
const NEAR_MS: i64 = 3 * 60 * 1000;
/// What can be in a picture: the page has the drawings and names (web/trip/pictures.js).
pub const ICONS: &[&str] = &["leafy", "pines", "palms", "grass", "swamp", "water", "peak", "bare", "snow", "sand", "rock", "cave", "asteroids", "gas", "station", "wreck", "planet"];
const ABOUT: usize = 400;

/// The part of a picture that shows: the middle as fractions of the picture, and how much closer than the
/// biggest 16:9 piece. The usual one leaves out the edges, where the chat and the helmet display are.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cut(pub f64, pub f64, pub f64);

impl Default for Cut {
    fn default() -> Self {
        Self(0.5, 0.47, 1.4)
    }
}

impl Cut {
    pub const WHOLE: Self = Self(0.5, 0.5, 1.0);

    pub fn read(v: &Value) -> Option<Self> {
        let n = |i: usize| v[i].as_f64().filter(|n| n.is_finite());
        Some(Self(n(0)?.clamp(0.0, 1.0), n(1)?.clamp(0.0, 1.0), n(2)?.clamp(1.0, 6.0)))
    }

    /// Left, top, width and height in a picture of `w` x `h` pixels, never past its edge.
    pub fn pixels(self, w: u32, h: u32) -> (u32, u32, u32, u32) {
        let (fw, fh) = (f64::from(w), f64::from(h));
        let cw = (fw.min(fh * 16.0 / 9.0) / self.2).max(1.0);
        let ch = (cw * 9.0 / 16.0).max(1.0);
        let at = |mid: f64, all: f64, part: f64| (mid * all - part / 2.0).clamp(0.0, (all - part).max(0.0));
        (at(self.0, fw, cw) as u32, at(self.1, fh, ch) as u32, (cw as u32).clamp(1, w), (ch as u32).clamp(1, h))
    }
}

/// What a spot's picture shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// Of ICONS: said by the player, or the AI was sure.
    #[serde(default)]
    pub icons: Vec<String>,
    /// The AI wasn't sure: the player is asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maybe: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<Cut>,
    /// The picture came from a friend.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub friend: bool,
}

impl Look {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Known icons only, each once, in the usual order.
    pub fn clean_icons(v: &Value) -> Vec<String> {
        let has = |k: &str| v.as_array().is_some_and(|a| a.iter().any(|x| x == k));
        ICONS.iter().filter(|k| has(k)).map(|k| (*k).to_owned()).collect()
    }

    pub fn clean_about(t: &str) -> String {
        t.chars().map(|c| if c.is_control() { ' ' } else { c }).take(ABOUT).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

impl Nav {
    /// The `/showlocation` nearest in time to a screenshot.
    fn fix_at(&self, shot_ms: i64) -> Option<&Fix> {
        let i = self.track.partition_point(|f| f.at_ms < shot_ms);
        let near = self.track[i.saturating_sub(1)..].iter().take(2);
        near.filter(|f| (f.at_ms - shot_ms).abs() <= NEAR_MS).min_by_key(|f| (f.at_ms - shot_ms).abs())
    }

    /// For the pages: where a screenshot was taken, and the spot it already belongs to.
    pub fn picture_view(&self, shot: &str, shot_ms: i64) -> (Value, Value) {
        let fix = self.fix_at(shot_ms).map_or(Value::Null, |f| json!({ "at_ms": f.at_ms, "body": f.body_key(), "pos": f.pos, "local": self.shown(f.at()) }));
        let spot = self.saved.bookmarks.iter().find(|b| b.shot == shot).map_or(Value::Null, |b| json!({ "id": b.id, "name": b.name, "icons": b.look.icons }));
        (fix, spot)
    }

    pub fn spot_name(&self, id: u64) -> Option<String> {
        self.saved.bookmarks.iter().find(|b| b.id == id).map(|b| b.name.clone())
    }

    /// Puts a screenshot on the map: at `at` (planet, latitude, longitude) if the player clicked there, else at
    /// its `/showlocation`. A spot saved from that same position gets the picture instead of a second pin.
    pub fn put_picture(&mut self, shot: &str, shot_ms: i64, at: Option<(&str, f64, f64)>, now_ms: i64) -> Result<u64, String> {
        if let Some(b) = self.saved.bookmarks.iter().find(|b| b.shot == shot) {
            return Err(format!("This picture is on the map already: {}.", b.name));
        }
        let n = self.saved.bookmarks.iter().filter_map(|b| b.name.strip_prefix("Picture ")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
        let id = if let Some((body, lat, lon)) = at {
            self.pin_at(body, lat, lon, now_ms)?
        } else {
            let f = self.fix_at(shot_ms).ok_or("No /showlocation around the time of this picture. Pick its place on the map.")?.clone();
            if let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.saved_ms == f.at_ms && b.pos == f.pos && b.shot.is_empty()) {
                b.shot = shot.to_owned();
                let id = b.id;
                self.store();
                return Ok(id);
            }
            if self.saved.bookmarks.len() >= MAX_BOOKMARKS {
                return Err(format!("You have {MAX_BOOKMARKS} bookmarks; delete some first."));
            }
            self.saved.next_id += 1;
            let id = self.saved.next_id;
            self.saved.bookmarks.push(Bookmark { id, name: String::new(), pos: f.pos, place: f.place, surface: f.surface, saved_ms: f.at_ms, kind: "place".into(), ore: String::new(), body: f.body, path: f.path, qt: Some(false), note: String::new(), shot: String::new(), found: String::new(), near: false, area: 0.0, pin: false, look: Look::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new() });
            id
        };
        if let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.id == id) {
            (b.name, b.shot) = (format!("Picture {n}"), shot.to_owned());
        }
        self.store();
        Ok(id)
    }

    /// Changes what a spot's picture shows; what `v` leaves out stays.
    pub fn set_look(&mut self, id: u64, v: &Value) -> Result<(), String> {
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id).ok_or("No such bookmark.")?;
        if v["icons"].is_array() {
            b.look.icons = Look::clean_icons(&v["icons"]);
        }
        if v["maybe"].is_array() {
            b.look.maybe = Look::clean_icons(&v["maybe"]);
        }
        let Look { icons, maybe, .. } = &mut b.look;
        maybe.retain(|k| !icons.contains(k));
        if let Some(t) = v["about"].as_str() {
            b.look.about = Look::clean_about(t);
        }
        if let Some(c) = Cut::read(&v["cut"]) {
            b.look.cut = Some(c);
        }
        self.store();
        Ok(())
    }

    /// A spot's screenshot as the Gallery names it, and the part of it that shows.
    pub fn picture(&self, id: u64) -> Option<(String, Cut)> {
        self.saved.bookmarks.iter().find(|b| b.id == id && !b.shot.is_empty()).map(|b| (b.shot.clone(), b.look.cut.unwrap_or_default()))
    }

    /// Whether a spot is a point in space, where other things can be in a picture.
    pub fn in_space(&self, id: u64) -> bool {
        self.saved.bookmarks.iter().any(|b| b.id == id && is_space(b.body_key()))
    }

    pub fn look(&self, id: u64) -> Option<Look> {
        self.saved.bookmarks.iter().find(|b| b.id == id).map(|b| b.look.clone())
    }

    /// Gives an imported spot the friend's picture, already saved in the Gallery, and what they said about it.
    pub fn friend_picture(&mut self, id: u64, shot: Option<String>, icons: &Value, about: &str) {
        let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.id == id) else { return };
        b.look = Look { icons: Look::clean_icons(icons), about: Look::clean_about(about), friend: true, cut: shot.is_some().then_some(Cut::WHOLE), maybe: Vec::new() };
        b.shot = shot.unwrap_or_default();
        self.store();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screenshot_gets_the_nearest_position() {
        let mut n = Nav::load(None);
        let p = |x: f64| Pos { x, y: 2e10, z: 5.0 };
        for (x, t) in [(1e10, 1_000_000), (2e10, 1_200_000), (3e10, 9_000_000)] {
            n.fix(p(x), "", "Daymar", true, t);
            n.after_fix();
        }
        assert!(n.put_picture("shots/a.jpg", 5_000_000, None, 0).is_err());
        let id = n.put_picture("shots/a.jpg", 1_150_000, None, 0).unwrap();
        assert_eq!((n.saved.bookmarks[0].pos, n.saved.bookmarks[0].name.as_str()), (p(2e10), "Picture 1"));
        assert!(n.put_picture("shots/a.jpg", 1_150_000, None, 0).is_err());
        assert_eq!(n.picture_view("shots/a.jpg", 1_150_000).1["id"], id);
        assert!(n.picture_view("shots/b.jpg", 5_000_000).0.is_null());
        // A spot saved at that position takes the picture.
        n.fix(p(3e10), "", "Daymar", true, 9_000_000);
        let own = n.save("My hill", "place", "").unwrap().id;
        assert_eq!(n.put_picture("shots/c.jpg", 9_010_000, None, 0), Ok(own));
        assert_eq!(n.saved.bookmarks.len(), 2);
    }

    #[test]
    fn only_known_icons_and_cuts_inside_the_picture() {
        let mut n = Nav::load(None);
        n.fix(Pos { x: 1.0, y: 2.0, z: 3.0 }, "", "Daymar", true, 1_000);
        let id = n.save("A", "place", "").unwrap().id;
        n.set_look(id, &json!({ "icons": ["water", "<b>", "leafy"], "maybe": ["water", "rock"], "about": "Two\nlines", "cut": [2.0, 0.5, 99.0] })).unwrap();
        let l = n.look(id).unwrap();
        assert_eq!((l.icons, l.maybe, l.about.as_str(), l.cut), (vec!["leafy".into(), "water".into()], vec!["rock".to_owned()], "Two lines", Some(Cut(1.0, 0.5, 6.0))));
        for (w, h) in [(1920, 1080), (3440, 1440), (900, 1600), (1, 1)] {
            for c in [Cut::default(), Cut::WHOLE, Cut(1.0, 1.0, 6.0), Cut(0.0, 0.0, 1.0)] {
                let (x, y, cw, ch) = c.pixels(w, h);
                assert!(x + cw <= w && y + ch <= h && cw > 0 && ch > 0, "{w}x{h} {c:?}: {x} {y} {cw} {ch}");
            }
        }
        // Another screenshot: what was said about the old one goes.
        n.set_details(id, None, Some("shots/new.jpg")).unwrap();
        assert!(n.look(id).unwrap().about.is_empty());
    }
}
