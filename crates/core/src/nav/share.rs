//! Sharing one saved spot with a friend, as a link, a code or a QR code the player passes on
//! themselves. It holds only the `/showlocation` numbers, when they were taken, the type (and ore),
//! the name and planet the player typed for it, and who mapped it if they typed that: nothing from the telemetry feed, and nothing is
//! sent by the app. The link points at the friend's own running app (127.0.0.1), which shows the
//! spot and asks before saving it.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

use super::*;

/// A friend whose name nobody typed.
pub(super) const FRIEND: &str = "A friend";
const MARK: &str = "VD1-";
/// On the mark of somebody who asked for support. Left over from a crash, it goes at the next start.
pub(super) const HAIL_NOTE: &str = "Asked for support on the squad radio. This mark goes away when that is over.";
pub(super) const PILOT_NOTE: &str = "A squadmate shares this position. The mark goes away when they stop.";
/// The app's own address on every PC (Options::port).
const LINK: &str = "http://127.0.0.1:8642/trip/#spot=";

/// A spot from someone else's code, checked and cleaned.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shared {
    pub pos: Pos,
    pub saved_ms: i64,
    pub kind: String,
    pub name: String,
    pub body: String,
    pub ore: String,
    /// A fixed point in space; `body` is then its star system.
    pub space: bool,
    /// Who mapped it, as typed; empty: not said.
    pub by: String,
    /// Others who marked the same place, and when they took it.
    pub also: Vec<(String, i64)>,
}

fn cm(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The same type this near counts as a spot you have already (the player asked for more than 50 m).
const DUPLICATE_M: f64 = 200.0;
/// Names on one place, beside the first.
const ALSO: usize = 10;

impl Shared {
    fn body_key(&self) -> String {
        if self.space { space_in(&self.body) } else { self.body.clone() }
    }

    fn same(&self, b: &Bookmark) -> bool {
        b.saved_ms == self.saved_ms && (cm(b.pos.x), cm(b.pos.y), cm(b.pos.z)) == (cm(self.pos.x), cm(self.pos.y), cm(self.pos.z))
    }

    fn fields(&self) -> Value {
        let p = self.pos;
        let mut v = vec![json!(cm(p.x)), json!(cm(p.y)), json!(cm(p.z)), json!(self.saved_ms), json!(self.kind), json!(self.name), json!(self.body), json!(self.ore)];
        if self.space || !self.by.is_empty() || !self.also.is_empty() {
            v.push(json!(self.space as u8));
        }
        // Versions before 0.4.168 skip this.
        if !self.by.is_empty() || !self.also.is_empty() {
            v.push(json!(self.by));
        }
        if !self.also.is_empty() {
            v.push(json!(self.also));
        }
        Value::Array(v)
    }

    pub fn code(&self) -> String {
        format!("{MARK}{}", URL_SAFE_NO_PAD.encode(self.fields().to_string()))
    }

    pub fn link(&self) -> String {
        format!("{LINK}{}", self.code())
    }

    /// Reads a link, a code, or a message with one in it.
    pub fn read(text: &str) -> Result<Self, String> {
        let bad = || "That isn't a VerseLink spot. Copy the whole link or code.".to_owned();
        let rest = &text[text.find(MARK).ok_or_else(bad)? + MARK.len()..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(rest.len());
        if end > 2000 {
            return Err(bad());
        }
        URL_SAFE_NO_PAD.decode(&rest[..end]).ok().and_then(|b| serde_json::from_slice(&b).ok()).and_then(|v| Self::from_fields(&v)).ok_or_else(bad)
    }

    fn from_fields(v: &Value) -> Option<Self> {
        let num = |i: usize| v[i].as_f64().filter(|n| n.is_finite() && n.abs() <= 1e14);
        let text = |i: usize| v[i].as_str().unwrap_or("");
        let kind = clean_kind(text(4));
        let space = v[8].as_i64() == Some(1);
        Some(Self {
            pos: Pos { x: num(0)?, y: num(1)?, z: num(2)? },
            saved_ms: v[3].as_i64().filter(|t| *t > 0)?,
            name: clean_name(text(5))?,
            body: clean_body(text(6), space),
            space,
            by: clean_by(text(9)),
            also: v[10].as_array().into_iter().flatten().take(ALSO).filter_map(|a| Some((clean_by(a[0].as_str()?), a[1].as_i64()?))).filter(|a| !a.0.is_empty()).collect(),
            ore: if kind == "mining" { clean_ore(text(7)) } else { String::new() },
            kind,
        })
    }
}

pub(super) fn clean_body(b: &str, space: bool) -> String {
    let b = clean_name(b).unwrap_or_default().chars().take(40).collect::<String>();
    if space {
        return system_name(&b).to_owned();
    }
    if is_system_name(&b) || is_space(&b) {
        return String::new();
    }
    // "daymar" is Daymar, so both land under one planet.
    JUMP_ALT_M.iter().map(|(n, _)| *n).find(|n| n.eq_ignore_ascii_case(&b)).map(str::to_owned).unwrap_or(b)
}

/// A list of spots in one file; the same details per spot as in a code.
const LIST: &str = "spots";

/// Pictures in one file, and how long one can be (base64).
pub const PICTURES: usize = 100;
const PICTURE_B64: usize = 600_000;

/// A spot's picture in a list file: which spot, the cut JPEG (base64), icons and the description.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SharedPicture {
    pub spot: usize,
    pub jpg: String,
    pub icons: Vec<String>,
    pub about: String,
}

impl SharedPicture {
    pub fn read(v: &Value) -> Option<Self> {
        let jpg = v["jpg"].as_str().unwrap_or("");
        let fits = jpg.len() <= PICTURE_B64 && jpg.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
        fits.then(|| Some(Self { spot: v["spot"].as_u64()? as usize, jpg: jpg.to_owned(), icons: Look::clean_icons(&v["icons"]), about: Look::clean_about(v["about"].as_str().unwrap_or("")) }))?
    }
}

pub fn write_list(spots: &[Shared], maps: &[SharedMap], fields: &[SharedField], pictures: &[SharedPicture]) -> String {
    let rows: Vec<Value> = spots.iter().map(Shared::fields).collect();
    let mut v = json!({ "versedeck": LIST, "v": 1, "spots": rows });
    if !maps.is_empty() {
        // Versions before 0.4.124 read the spots and skip this.
        v["ground"] = maps.iter().map(SharedMap::file).collect();
    }
    if !fields.is_empty() {
        // Before 0.4.168 this.
        v["fields"] = fields.iter().map(SharedField::file).collect();
    }
    if !pictures.is_empty() {
        // And those before 0.4.138 this.
        v["pictures"] = json!(pictures);
    }
    v.to_string()
}

/// The same list as text to paste in a chat: packed, so no chat program changes a sign in it.
const TEXT: &str = "VL1-";
/// The most a list can hold once unpacked.
const LIST_MAX: u64 = 32 << 20;

pub fn list_text(file: &str) -> String {
    use std::io::Write;
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    let packed = z.write_all(file.as_bytes()).and_then(|_| z.finish()).unwrap_or_default();
    format!("{TEXT}{}", URL_SAFE_NO_PAD.encode(packed))
}

/// The list in a file, in packed text, or in a message with either in it. Line breaks a chat put in don't matter.
fn list_json(text: &str) -> Option<Value> {
    use std::io::Read;
    if let Some(i) = text.find(TEXT).filter(|i| !text[..*i].contains('{')) {
        let code: String = text[i + TEXT.len()..].chars().filter(|c| !c.is_whitespace()).take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
        // Words behind the code are skipped, except where they end in the middle of a byte.
        return (0..4).find_map(|cut| {
            let c = code.get(..code.len().checked_sub(cut)?)?;
            let mut out = String::new();
            flate2::read::DeflateDecoder::new(URL_SAFE_NO_PAD.decode(c).ok()?.as_slice()).take(LIST_MAX).read_to_string(&mut out).ok()?;
            serde_json::from_str(&out).ok()
        });
    }
    let (from, to) = (text.find('{')?, text.rfind('}')?);
    serde_json::from_str(text.get(from..=to)?).ok()
}

/// What is in a list file.
#[derive(Debug, Default)]
pub struct List {
    pub spots: Vec<Shared>,
    /// How many entries were damaged.
    pub bad: usize,
    pub maps: Vec<SharedMap>,
    pub fields: Vec<SharedField>,
    pub pictures: Vec<SharedPicture>,
}

pub fn read_list(text: &str) -> Result<List, String> {
    let v = list_json(text).ok_or("That isn't a VerseLink map. Copy the whole text, or pick the file.")?;
    let rows = v["spots"].as_array().filter(|_| v["versedeck"] == LIST).ok_or("That isn't a VerseLink map.")?;
    if rows.len() > MAX_BOOKMARKS {
        return Err(format!("This list has {} spots; {MAX_BOOKMARKS} at most.", rows.len()));
    }
    let read: Vec<Option<Shared>> = rows.iter().map(Shared::from_fields).collect();
    // A damaged spot is left out, so the pictures of those after it move up.
    let place = |i: usize| read.get(i)?.is_some().then(|| read[..i].iter().flatten().count());
    let pictures = v["pictures"].as_array().map(Vec::as_slice).unwrap_or_default();
    let pictures = pictures.iter().take(PICTURES).filter_map(SharedPicture::read).filter_map(|p| Some(SharedPicture { spot: place(p.spot)?, ..p })).collect();
    let good: Vec<Shared> = read.into_iter().flatten().collect();
    let ground = v["ground"].as_array().map(Vec::as_slice).unwrap_or_default();
    let maps: Vec<SharedMap> = ground.iter().take(50).filter_map(SharedMap::read).collect();
    let space = v["fields"].as_array().map(Vec::as_slice).unwrap_or_default();
    let fields: Vec<SharedField> = space.iter().take(20).filter_map(SharedField::read).collect();
    let bad = rows.len() - good.len() + ground.len() - maps.len() + space.len() - fields.len();
    Ok(List { spots: good, bad, maps, fields, pictures })
}

/// The text of the first QR code in a picture that holds a spot (a data URL from the page).
pub fn read_qr(data_url: &str) -> Result<Shared, String> {
    let b64 = data_url.split_once(";base64,").ok_or("That isn't a picture.")?.1;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|_| "That isn't a picture.")?;
    let img = image::load_from_memory(&bytes).map_err(|_| "Can't read this picture. Use a PNG, JPG or WebP file.")?;
    // Big pictures (a screenshot of a whole screen) also at half size, small codes at double.
    let (w, h) = (img.width(), img.height());
    let mut sizes = vec![1.0];
    if w.max(h) > 1200 { sizes.push(0.5) } else { sizes.push(2.0) }
    for k in sizes {
        let g = if k == 1.0 { img.to_luma8() } else { img.resize((w as f64 * k) as u32, (h as f64 * k) as u32, image::imageops::FilterType::Triangle).to_luma8() };
        let mut p = rqrr::PreparedImage::prepare_from_greyscale(g.width() as usize, g.height() as usize, |x, y| g.get_pixel(x as u32, y as u32)[0]);
        for grid in p.detect_grids() {
            if let Some(s) = grid.decode().ok().and_then(|(_, t)| Shared::read(&t).ok()) {
                return Ok(s);
            }
        }
    }
    Err("No VerseLink QR code found in this picture.".into())
}

impl Nav {
    /// A saved spot ready to share. The name and planet are what the player typed for it.
    pub fn share(&self, id: u64, name: &str, body: &str) -> Result<Shared, String> {
        let b = self.saved.bookmarks.iter().find(|b| b.id == id).ok_or("No such bookmark.")?;
        if b.note == PILOT_NOTE {
            return Err("That is a squadmate's position. They shared it with this squad only.".into());
        }
        if b.note == HAIL_NOTE {
            return Err("That is the position of somebody who asked for support. It stays with those who come.".into());
        }
        if b.flown {
            return Err(format!("{} is only about there, worked out from your ship's way, and that stays on this PC. Type /showlocation at the place, press “I'm there now” in the list, then share it.", b.name));
        }
        Ok(Shared { pos: if b.pin { self.pin_to_share(b) } else { b.pos }, saved_ms: b.saved_ms, kind: b.kind.clone(), name: clean_name(name).ok_or("Give it a name first.")?, body: clean_body(body, is_space(b.body_key())), space: is_space(b.body_key()), ore: b.ore.clone(), by: b.by.clone(), also: b.also.clone() })
    }

    /// The planet or moon that somebody names in their words, "" for none.
    pub fn body_named_in(&self, words: &str) -> String {
        let plain = |t: &str| format!(" {} ", t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
        let said = plain(words);
        let known = JUMP_ALT_M.iter().map(|(n, _)| *n).chain(self.saved.spins.keys().map(String::as_str)).chain(self.saved.kinds.iter().filter(|(_, k)| is_globe(k)).map(|(n, _)| n.as_str()));
        known.filter(|n| said.contains(&plain(n))).max_by_key(|n| n.len()).unwrap_or("").to_owned()
    }

    /// The planets and moons this PC knows by name, for the player to pick from.
    pub fn body_names(&self) -> Vec<String> {
        let mut l: Vec<String> = JUMP_ALT_M.iter().map(|(n, _)| (*n).to_owned()).chain(self.saved.spins.keys().cloned()).filter(|n| !is_space(n)).collect();
        l.sort_by_key(|n| n.to_lowercase());
        l.dedup();
        l
    }

    /// Where the planets and moons are that the player calibrated, with their star system, for a map.
    pub fn globes(&self) -> Vec<Value> {
        let system = |n: &str| JUMP_ALT_M.iter().position(|j| j.0 == n).map_or("", |i| if i < 14 { "Stanton" } else if i < 31 { "Pyro" } else { "" });
        self.saved.spins.iter().filter(|(_, s)| s.cx.hypot(s.cy) > LOCAL_MAX_M).map(|(n, s)| json!({ "name": n, "system": system(n), "x": s.cx, "y": s.cy })).collect()
    }

    /// A mark at the position of somebody who asked for support, for as long as the player is on the way.
    /// `on`: the planet or moon they named themselves. Where it is comes from the numbers and this PC's map.
    pub fn hail_spot(&mut self, name: &str, on: &str, pos: Pos, at_ms: i64) -> Result<u64, String> {
        self.lent_spot(&format!("{name} needs support"), HAIL_NOTE, on, pos, at_ms)
    }

    /// A mark at the position that a squadmate shares, for as long as they share it.
    pub fn pilot_spot(&mut self, name: &str, on: &str, pos: Pos, at_ms: i64) -> Result<u64, String> {
        self.lent_spot(name, PILOT_NOTE, on, pos, at_ms)
    }

    fn lent_spot(&mut self, label: &str, note: &str, on: &str, pos: Pos, at_ms: i64) -> Result<u64, String> {
        let low = self.spin_named(pos, "").filter(|(_, s)| !body_local(pos) && Pos { x: pos.x - s.cx, y: pos.y - s.cy, z: pos.z }.len() < s.r_m * 1.05).map(|(n, _)| n.to_owned());
        let body = low.or_else(|| body_local(pos).then(|| clean_body(on, false)));
        let s = Shared { pos, saved_ms: at_ms, kind: "other".into(), name: clean_name(label).unwrap_or_else(|| "Support".into()), space: body.is_none(), body: body.unwrap_or_default(), ore: String::new(), by: String::new(), also: Vec::new() };
        let id = self.import(std::slice::from_ref(&s))?.0.first().ok_or("It is on the map already.")?.id;
        if let Some(b) = self.saved.bookmarks.iter_mut().find(|b| b.id == id) {
            (b.by, b.note) = (String::new(), note.into());
        }
        self.store();
        Ok(id)
    }

    /// The numbers are from the middle of a planet or moon, and nobody said which.
    pub fn hail_lost(&self, id: u64) -> bool {
        self.saved.bookmarks.iter().any(|b| b.id == id && body_local(b.pos) && b.body.is_empty())
    }

    /// How far two typed positions of one star system are apart, each with when it was typed and the planet or
    /// moon it is on ("" when nobody said), and whether that is only about right. None: this PC's map can't tell.
    pub fn between(&self, a: (Pos, i64, &str), b: (Pos, i64, &str)) -> Option<(f64, bool)> {
        let at = |p: (Pos, i64, &str)| (body_local(p.0), p.2.to_lowercase());
        let (la, lb) = (at(a), at(b));
        if la.0 && lb.0 && (la.1.is_empty() || lb.1.is_empty()) {
            return None;
        }
        // The names as this PC writes them.
        let known = |on: &str| self.body_named_in(on);
        let (na, nb) = (known(a.2), known(b.2));
        let (na, nb) = (if na.is_empty() { a.2 } else { &na }, if nb.is_empty() { b.2 } else { &nb });
        if let Some(m) = self.apart(At { pos: a.0, t: a.1, body: na, system: "" }, At { pos: b.0, t: b.1, body: nb, system: "" }) {
            return Some((m, false));
        }
        // From space or another planet: to the planet's middle, which this PC knows once it is calibrated.
        let middle = |p: Pos, on: &str| if body_local(p) { self.saved.spins.get(on).map(|s| Pos { x: s.cx, y: s.cy, z: 0.0 }) } else { Some(p) };
        Some((middle(a.0, na)?.sub(middle(b.0, nb)?).len(), true))
    }

    /// Saves friends' spots (after the player said yes), all in one go: the ones saved, and how
    /// many were left out because they are here already, to the centimetre and the millisecond.
    pub fn import(&mut self, list: &[Shared]) -> Result<(Vec<Bookmark>, usize), String> {
        let mut new: Vec<Bookmark> = Vec::new();
        let mut had = 0;
        for s in list {
            if self.saved.bookmarks.iter().chain(&new).any(|b| s.same(b)) {
                had += 1;
                continue;
            }
            self.saved.next_id += 1;
            let body = s.body_key();
            new.push(Bookmark {
                blocks: Vec::new(),
                id: self.saved.next_id, name: s.name.clone(), pos: s.pos, place: String::new(), surface: !s.space && !body.is_empty(), saved_ms: s.saved_ms,
                kind: s.kind.clone(), ore: s.ore.clone(), body, path: Vec::new(), qt: None, note: "Shared with you.".into(), shot: String::new(), found: String::new(), near: false, area: 0.0, pin: false, look: Default::default(), flown: false, by: if s.by.is_empty() { FRIEND.into() } else { s.by.clone() }, also: s.also.clone(),
            });
        }
        let room = MAX_BOOKMARKS.saturating_sub(self.saved.bookmarks.len());
        if new.len() > room {
            return Err(format!("There's room for {room} more spots ({MAX_BOOKMARKS} at most). Pick fewer, or delete some first."));
        }
        self.saved.bookmarks.extend(new.iter().cloned());
        self.store();
        Ok((new, had))
    }

    /// The same place marked by someone else too: their names go on the spot the player has. How many places.
    /// `me`: the name the player shares under, which needs no mention here.
    pub fn mark_also(&mut self, list: &[Shared], me: &str) -> usize {
        let mut n = 0;
        for s in list {
            let Some(i) = self.saved.bookmarks.iter().position(|b| !s.same(b) && self.same_place(s, b)) else { continue };
            let b = &mut self.saved.bookmarks[i];
            let first = (if s.by.is_empty() { FRIEND.to_owned() } else { s.by.clone() }, s.saved_ms);
            let had = b.also.len();
            for a in [first].into_iter().chain(s.also.iter().cloned()) {
                if a.0 != me && a.0 != b.by && b.also.len() < ALSO && b.also.iter().all(|x| x.0 != a.0) {
                    b.also.push(a);
                }
            }
            n += (b.also.len() > had) as usize;
        }
        self.store();
        n
    }

    fn same_place(&self, s: &Shared, b: &Bookmark) -> bool {
        let key = s.body_key();
        s.same(b) || b.kind == s.kind && self.close(At { pos: s.pos, t: s.saved_ms, body: &key, system: system_of(&key, &[]) }, b.at())
    }

    fn close(&self, a: At, b: At) -> bool {
        let (fa, fb) = (self.frame_of(a.pos, a.body), self.frame_of(b.pos, b.body));
        !fa.is_empty() && fa == fb && self.apart(a, b).is_some_and(|d| d <= DUPLICATE_M)
    }

    /// Everyone whose places are on this map beside the player, by name.
    pub(super) fn people(&self) -> Vec<String> {
        let spots = self.saved.bookmarks.iter().flat_map(|b| [&b.by].into_iter().chain(b.also.iter().map(|a| &a.0)));
        let mut all = fields::names(spots.chain(self.painters()).chain(self.field_painters()));
        all.sort_by_key(|n| n.to_lowercase());
        all
    }

    /// Takes everything a friend mapped off again. A place someone else marked too stays theirs.
    pub fn forget_person(&mut self, name: &str) -> Result<String, String> {
        if !self.people().iter().any(|p| p == name) {
            return Err("Nobody with that name on your map.".into());
        }
        let mut gone = Vec::new();
        for b in &mut self.saved.bookmarks {
            b.also.retain(|a| a.0 != name);
            if b.by == name {
                if b.also.is_empty() { gone.push(b.id) } else { b.by = b.also.remove(0).0 }
            }
        }
        gone.iter().for_each(|id| self.delete(*id));
        self.store();
        self.forget_painter(name);
        self.forget_field_painter(name);
        Ok(format!("Took {name}'s {} spot{} off your map.", gone.len(), if gone.len() == 1 { "" } else { "s" }))
    }

    /// What to send along with a spot: its icons and description, and which picture. The app adds the pixels.
    pub fn share_look(&self, id: u64) -> Option<(Look, Option<(String, Cut)>)> {
        self.look(id).map(|l| (l, self.picture(id)))
    }

    /// Whether a friend's spot can go on the map yet (in space, or its planet is calibrated here).
    pub fn placeable(&self, s: &Shared) -> bool {
        s.space || self.local(s.pos, s.saved_ms, &s.body).is_some()
    }

    /// For each spot of a list, the name of one you have already: the same type within DUPLICATE_M,
    /// or an exact copy. Spots on a planet that isn't calibrated can only be found as exact copies.
    /// Two of the same in the list itself count too.
    pub fn duplicates(&self, list: &[Shared]) -> Vec<Option<String>> {
        let keys: Vec<String> = list.iter().map(Shared::body_key).collect();
        let at = |i: usize| At { pos: list[i].pos, t: list[i].saved_ms, body: &keys[i], system: system_of(&keys[i], &[]) };
        let mut out: Vec<Option<String>> = Vec::with_capacity(list.len());
        for (i, s) in list.iter().enumerate() {
            let mine = self.saved.bookmarks.iter().find(|b| self.same_place(s, b)).map(|b| b.name.clone());
            // Only against the ones that stay: a spot next to a skipped one is still new.
            let twice = || (0..i).filter(|&j| out[j].is_none()).find(|&j| (list[j].pos == s.pos && list[j].saved_ms == s.saved_ms) || (list[j].kind == s.kind && self.close(at(i), at(j)))).map(|j| list[j].name.clone());
            let have = mine.or_else(twice);
            out.push(have);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot() -> (Nav, u64) {
        let mut n = Nav::load(None);
        n.fix(Pos { x: -18930539477.345909, y: -2610440212.648087, z: -9310.137 }, "Shubin SAL-2", "Daymar", true, 1_798_000_000_000).path = vec!["Stanton [x]".into(), "Daymar [Stanton2b]".into()];
        let id = n.save("", "mining", "Gold").unwrap().id;
        (n, id)
    }

    #[test]
    fn shares_only_what_was_typed() {
        let (n, id) = spot();
        assert!(n.share(id, " ", "").is_err());
        let s = n.share(id, "Häuser <b>", "").unwrap();
        let raw = String::from_utf8(URL_SAFE_NO_PAD.decode(&s.code()[4..]).unwrap()).unwrap();
        assert_eq!(raw, r#"[-18930539477.35,-2610440212.65,-9310.14,1798000000000,"mining","Häuser <b>","","Gold"]"#);
        let got = Shared::read(&format!("look here: {} nice", s.link())).unwrap();
        assert_eq!((got.name.as_str(), got.ore.as_str(), got.body.as_str()), ("Häuser <b>", "Gold", ""));
        let (mut friend, _) = (Nav::load(None), ());
        let b = friend.import(&[got.clone()]).unwrap().0.remove(0);
        assert_eq!((b.kind.as_str(), b.body_key()), ("mining", ""));
        assert_eq!(friend.import(&[got.clone(), got]).unwrap().1, 2);
    }

    #[test]
    fn rejects_damaged_codes() {
        for t in ["", "hello", "VD1-", "VD1-!!!", "VD1-e30", &format!("{MARK}{}", URL_SAFE_NO_PAD.encode(r#"[1e300,2,3,4,"cave","x","",""]"#)), &format!("{MARK}{}", "A".repeat(5000))] {
            assert!(Shared::read(t).is_err(), "{t}");
        }
        assert!(read_qr("data:image/png;base64,aGVsbG8=").is_err());
    }

    #[test]
    fn reads_its_own_qr_code() {
        let (n, id) = spot();
        let s = n.share(id, "Gold ridge", "Daymar").unwrap();
        let code = qrcode::QrCode::new(s.link()).unwrap();
        let w = code.width();
        // As a screenshot: the code small in a bigger dark picture.
        let (px, off, size) = (4, 90, (w as u32 + 8) * 4 + 300);
        let colors = code.to_colors();
        let img = image::RgbImage::from_fn(size, size, |x, y| {
            let (cx, cy) = ((x as i64 - off) / px - 4, (y as i64 - off) / px - 4);
            let inside = x as i64 >= off && y as i64 >= off && cx < w as i64 + 4 && cy < w as i64 + 4;
            let dark = cx >= 0 && cy >= 0 && cx < w as i64 && cy < w as i64 && colors[cy as usize * w + cx as usize] == qrcode::Color::Dark;
            image::Rgb(if inside && !dark { [255; 3] } else { [10; 3] })
        });
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner()));
        let got = read_qr(&url).unwrap();
        assert_eq!((got.name.as_str(), got.body.as_str()), ("Gold ridge", "Daymar"));
        assert!((got.pos.x - s.pos.x).abs() < 0.01);
    }

    #[test]
    fn lists_skip_what_you_have() {
        // A calibrated moon that turns: the same cave saved an hour apart has other star-system numbers.
        let spin = Spin { cx: 1e10, cy: 2e10, omega: 7e-4, t_ref_ms: 0, at_ms: 0, r_m: 295_000.0, span_s: 0.0 };
        let on = |m: f64, t: i64| spin.to_system(Pos { x: 295_000.0, y: m, z: 0.0 }, t);
        let mk = |pos: Pos, t: i64, kind: &str, name: &str, space: bool| Shared { pos, saved_ms: t, kind: kind.into(), name: name.into(), body: if space { "Stanton" } else { "daymar" }.into(), ore: String::new(), space, by: String::new(), also: Vec::new() };
        let (h, sp) = (3_600_000, Pos { x: 3e10, y: 0.0, z: 5e6 });
        let mut me = Nav::load(None);
        me.saved.spins.insert("Daymar".into(), spin);
        me.fix(on(0.0, h), "Kudre", "Daymar", true, h);
        me.save("My cave", "cave", "").unwrap();
        me.fix(sp, "", "Space (Stanton)", false, h);
        me.save("My wreck", "wreck", "").unwrap();
        let list = [
            mk(on(150.0, 2 * h), 2 * h, "cave", "Near", false),
            mk(on(250.0, 2 * h), 2 * h, "cave", "Far enough", false),
            mk(on(10.0, 2 * h), 2 * h, "mining", "Other type", false),
            mk(Pos { z: sp.z + 199.0, ..sp }, 9 * h, "wreck", "Same wreck", true),
            mk(Pos { z: sp.z + 201.0, ..sp }, 9 * h, "wreck", "Next wreck", true),
            mk(on(300.0, 3 * h), 3 * h, "cave", "Again", false),
        ];
        let file = write_list(&list, &[], &[], &[SharedPicture { spot: 2, jpg: "AAAA".into(), icons: vec!["cave".into()], about: "Dark".into() }]);
        let List { spots: got, bad, pictures: pics, .. } = read_list(&file).unwrap();
        assert_eq!((pics.len(), pics[0].spot, pics[0].icons[0].as_str()), (1, 2, "cave"));
        assert_eq!((got.len(), bad, got[0].body.as_str()), (6, 0, "Daymar"));
        let d = me.duplicates(&got);
        assert_eq!(d.iter().map(|x| x.as_deref()).collect::<Vec<_>>(), [Some("My cave"), None, None, Some("My wreck"), None, Some("Far enough")]);
        // The same cave marked by a friend: both names, hers not twice, and mine never on my own.
        let mut ann = got[0].clone();
        (ann.by, ann.also) = ("Ann".into(), vec![("Bob".into(), 5), ("Me".into(), 6)]);
        assert_eq!((me.mark_also(&[ann.clone()], "Me"), me.mark_also(&[ann], "Me")), (1, 0));
        assert_eq!(me.saved.bookmarks[0].also.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["Ann", "Bob"]);
        let code = me.share(me.saved.bookmarks[0].id, "Cave", "Daymar").unwrap();
        assert_eq!(Shared::read(&code.code()).unwrap().also, code.also);
        me.forget_person("Ann").unwrap();
        assert_eq!((me.people(), me.saved.bookmarks.len()), (vec!["Bob".to_owned()], 2));
        // Not calibrated: only exact copies.
        let mut friend = Nav::load(None);
        friend.import(&got[..1]).unwrap();
        assert_eq!(friend.duplicates(&got).iter().filter(|x| x.is_some()).count(), 2);
        assert_eq!(friend.import(&got).unwrap().0.len(), 5);
        // Damaged rows are left out, other files refused.
        let List { spots: g, bad: b, pictures: p, .. } = read_list(r#"{"versedeck":"spots","v":1,"spots":[[1,2],"x",[1,2,3,4,"cave","ok","",""],null],"pictures":[{"spot":2,"jpg":"QQ=="},{"spot":0,"jpg":"QQ=="},{"spot":2,"jpg":"<svg>"},{"spot":99,"jpg":""},7]}"#).unwrap();
        assert_eq!((g.len(), b, p.len(), p[0].spot), (1, 3, 1, 0));
        for t in ["", "[]", "{}", r#"{"versedeck":"other","spots":[]}"#] {
            assert!(read_list(t).is_err());
        }
    }

    #[test]
    fn a_map_as_text_says_who_mapped_what() {
        let (mut n, id) = spot();
        let mut s = n.share(id, "Gold ridge", "Daymar").unwrap();
        s.by = clean_by("  Ann\n of the Black, first of her name and more ");
        assert_eq!(s.by, "Ann of the Black, first of her");
        assert_eq!(Shared::read(&s.code()).unwrap().by, s.by);
        n.paint_field("Space (Nyx)", &json!([[1e9, 2e9, 1e7, "asteroids"]])).unwrap();
        let mut field = n.share_field("Space (Nyx)", "nyx").unwrap();
        field.credit("Ann");
        let file = write_list(&[s.clone()], &[], &[field], &[]);
        let text = list_text(&file);
        let broken = text.as_bytes().chunks(60).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("\n");
        for t in [file.clone(), format!("My map: {text}"), broken, format!("{text} have fun"), format!("```json\n{file}\n```")] {
            let l = read_list(&t).unwrap();
            assert_eq!((l.spots.len(), l.fields.len(), l.bad), (1, 1, 0), "{t}");
        }
        // The name stays with the spot, also when the friend passes it on under their own.
        let l = read_list(&text).unwrap();
        let mut f = Nav::load(None);
        let b = f.import(&l.spots).unwrap().0.remove(0);
        assert_eq!(b.by, s.by);
        assert_eq!(f.share(b.id, "Gold ridge", "Daymar").unwrap().by, s.by);
        // Fields go under the friend's own, once.
        f.paint_field("Space (Nyx)", &json!([[1e9, 2e9, 1e6, "nebula"]])).unwrap();
        assert_eq!((f.import_field(&l.fields[0]), f.import_field(&l.fields[0])), (1, 0));
        let dabs = f.explored("Space (Nyx)")["paint"]["dabs"].clone();
        assert_eq!((dabs[0][3].as_str(), dabs[0][4].as_str(), dabs[1][3].as_str(), dabs[2].is_null()), (Some("asteroids"), Some("Ann"), Some("nebula"), true));
        for t in ["VL1-", "VL1-AAAA", "VL1-!!", &text[..text.len() / 2]] {
            assert!(read_list(t).is_err(), "{t}");
        }
    }

    #[test]
    fn markers_in_space() {
        let frame = |system: &str, alt: Value| json!({ "actor": { "state": { "location": { "hierarchy": [{ "display_name": system, "id": "x" }, { "display_name": "Crusader", "id": "OOC_Stanton_2_Crusader" }] } } }, "vehicle": { "state": { "flight": { "instruments": { "speed": 100.0, "altitude": alt } } } } });
        assert_eq!(whereabouts(Some(&frame("Stanton", Value::Null))), "Space (Stanton)");
        assert_eq!(whereabouts(Some(&frame("Stanton", json!(900.0)))), "Crusader");
        assert_eq!(whereabouts(None), "");
        let mut n = Nav::load(None);
        // Close to a calibrated planet, but in space: it doesn't turn with it.
        n.saved.spins.insert("Crusader".into(), Spin { cx: 1e10, cy: 0.0, omega: 7e-4, t_ref_ms: 0, at_ms: 0, r_m: 7e6, span_s: 0.0 });
        let p = |x: f64, y: f64| Pos { x: 1e10 + x, y, z: 1e7 };
        n.fix(p(0.0, 0.0), "", "Space (Stanton)", false, 1_000);
        let b = n.save("Rock", "other", "").unwrap();
        assert!(!b.surface);
        n.set_target(Some(b.id)).unwrap();
        n.fix(p(50_000.0, 0.0), "", "Space (Stanton)", false, 3_600_000);
        n.fix(p(40_000.0, 0.0), "", "Space (Stanton)", false, 3_620_000);
        let g = n.guidance().unwrap();
        assert!((g.distance_m - 40_000.0).abs() < 1.0 && g.off_deg.unwrap() < 0.1 && (g.eta_s.unwrap() - 80.0).abs() < 0.1 && g.bearing_deg.is_none(), "{g:?}");
        let v = n.view(3_620_000);
        assert_eq!((v["fix"]["frame"].as_str(), v["bookmarks"][0]["space"].as_bool(), v["bookmarks"][0]["local"]["y"].as_f64()), (Some("Space (Stanton)"), Some(true), Some(0.0)));
        // Another star system: nothing to compare.
        n.fix(p(40_000.0, 0.0), "", "Space (Pyro)", false, 4_000_000);
        n.fix(p(41_000.0, 0.0), "", "Space (Pyro)", false, 4_100_000);
        assert!(n.guidance().unwrap().frames_differ);
        // Shared: the star system is what the player typed; and back to a planet spot by hand.
        let s = n.share(b.id, "Rock", "stanton").unwrap();
        let got = Shared::read(&s.code()).unwrap();
        assert_eq!((got.space, got.body.as_str()), (true, "Stanton"));
        assert_eq!(Nav::load(None).import(&[got]).unwrap().0[0].body, "Space (Stanton)");
        n.set_space(b.id, false).unwrap();
        assert_eq!(n.saved.bookmarks[0].body, "");
        n.set_space(b.id, true).unwrap();
        assert!(is_space(&n.saved.bookmarks[0].body));
        assert!(n.start_calibration("Space (Stanton)").is_err());
    }
}
