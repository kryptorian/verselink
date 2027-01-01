//! Quick marks (nav/quick.rs) without leaving the game: the list over the game that "map terrain" opens,
//! and the player's own keys for the marks. A key only ever marks our own map; the game gets no press from it.
use super::*;
use crate::nav::{objective::AskGround, quick::{Mark, BASE_HERE, GROUND, SPACE, TERRAIN}};
use std::collections::{BTreeMap, BTreeSet};

/// The list closes by itself after this long; the numbers count as long too.
const OPEN_MS: i64 = PENDING_FOR.as_millis() as i64;
/// While the player sets a key, no key marks anything: at most this long.
const HOLD_MS: i64 = 20_000;
/// How long a saved spot waits for its picture, and how long the player can still take that back.
const PHOTO_MS: i64 = 600_000;
const TAKEN_MS: i64 = 60_000;
const PHOTO_EVERY: std::time::Duration = std::time::Duration::from_millis(1500);
/// Opens the list; the others beside the marks that can have a key.
const LIST: &str = "map terrain";
const MORE: [(&str, &str); 4] = [("find the marker", "Find a marker"), (LIST, "The list"), ("undo mark", "Undo"), ("stop filling", "Stop filling")];
/// What picks from the open list, with a number from 1 to 9 behind it.
const PICKS: [&str; 5] = ["Alt+", "Ctrl+", "Shift+", "Numpad", ""];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Keys {
    /// Phrase to key, such as "Ctrl+F5".
    keys: BTreeMap<String, String>,
    pick: String,
    /// The player doesn't want to be asked after landing.
    no_landing: bool,
    /// Nor for a picture of a place they come to that has none.
    no_picture: bool,
    /// Nor what a spot saved by voice or key is called.
    no_name: bool,
    /// Places (planet and name) where they said there is nothing to mark.
    nothing: BTreeSet<String>,
}

/// A position typed this long after a landing still is about it.
const LANDED_MS: i64 = 900_000;
/// The last answers after a landing: nothing to mark; near an objective, something else than it.
const NONE: Mark = (NOTHING, "Nothing here", "stop");
const ELSE: Mark = (LIST, "Something else is here", "place");
pub(super) const NOTHING: &str = "cancel";
/// In the air this long before a landing counts, and on the ground this long before the app asks.
const FLOWN_MS: i64 = 15_000;
const DOWN_MS: i64 = 2_000;

/// Follows the ship from frame to frame until it has landed.
#[derive(Default)]
pub(super) struct Lander {
    up: Option<i64>,
    flown: bool,
    down: Option<i64>,
}

impl Lander {
    /// True once for every landing after a flight.
    pub(super) fn step(&mut self, landed: Option<bool>, now: i64) -> bool {
        // Out of the seat right after landing: still landed.
        match landed.or(self.down.map(|_| true)) {
            Some(false) => {
                self.down = None;
                self.flown |= now - *self.up.get_or_insert(now) >= FLOWN_MS;
                false
            }
            Some(true) => {
                self.up = None;
                let asks = self.flown && now - *self.down.get_or_insert(now) >= DOWN_MS;
                self.flown &= !asks;
                asks
            }
            None => false,
        }
    }
}

struct Now {
    keys: Keys,
    /// The list as shown, and until when.
    list: Vec<Mark>,
    space: bool,
    until: i64,
    hold: i64,
    photo: Option<Photo>,
    /// Landed at this place (planet and name) and asked about it, until `until`; whether the app knows where that is.
    landed: Option<(String, bool)>,
    /// When the ship last landed, until a base near it was asked about.
    down: i64,
    /// The base they may have landed at, as it is called.
    base: Option<String>,
    /// Near a mission's objective: what it is called. The question is what the ground is like.
    ground: Option<String>,
    /// Counts the questions, so that one that a mark led to stays on after it.
    asked: u32,
}

/// The spot just saved: the next screenshot the player takes with the game's own key goes on it.
#[derive(Clone)]
struct Photo {
    id: u64,
    name: String,
    since: i64,
    until: i64,
    /// Whether the app knows where the game puts its screenshots.
    folder: bool,
    /// Once it is there.
    shot: Option<String>,
}

pub(super) struct Marks(std::sync::Mutex<Now>);

/// What a key press asks for.
#[derive(Debug, PartialEq)]
pub enum MarkKey {
    Say(String),
    Pick(usize),
}

pub(super) fn known(phrase: &str) -> bool {
    GROUND.iter().chain(SPACE).map(|m| m.0).chain(MORE.iter().map(|m| m.0)).any(|p| p == phrase)
}

/// The key itself and what is held with it.
fn parts(key: &str) -> (String, Vec<String>) {
    let mut all: Vec<String> = key.split('+').map(|p| p.trim().to_lowercase()).collect();
    let last = all.pop().unwrap_or_default();
    all.sort();
    (last, all)
}

/// One press would set off both.
pub(super) fn clash(a: &str, b: &str) -> bool {
    let ((a, held_a), (b, held_b)) = (parts(a), parts(b));
    a == b && (held_a.iter().all(|k| held_b.contains(k)) || held_b.iter().all(|k| held_a.contains(k)))
}

/// Not a key used for typing or flying by itself.
pub(super) fn usable(key: &str) -> bool {
    let (last, held) = parts(key);
    valid_key(key) && !last.is_empty() && held.iter().all(|k| ["ctrl", "alt", "shift"].contains(&k.as_str()))
        && (!held.is_empty() || last.starts_with("numpad") || last.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok()))
}

impl Marks {
    pub(super) fn load(dir: &std::path::Path) -> Self {
        let mut keys: Keys = std::fs::read(dir.join("marks.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        keys.keys.retain(|p, k| known(p) && usable(k));
        if !PICKS.contains(&keys.pick.as_str()) || keys.pick.is_empty() {
            keys.pick = PICKS[0].into();
        }
        Self(std::sync::Mutex::new(Now { keys, list: Vec::new(), space: false, until: 0, hold: 0, photo: None, landed: None, down: 0, base: None, ground: None, asked: 0 }))
    }

    /// The mark that this key would set off too.
    pub(super) fn uses(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().keys.keys.iter().find(|(_, k)| clash(k, key)).map(|(p, _)| p.clone())
    }

    /// What a press means; `hit` tells whether it is the key written so. The one with the most keys held wins.
    fn key(&self, now: i64, hit: impl Fn(&str) -> bool) -> Option<MarkKey> {
        let s = self.0.lock().unwrap();
        if now < s.hold {
            return None;
        }
        if now < s.until {
            if let Some(n) = (1..=s.list.len()).find(|n| hit(&format!("{}{n}", s.keys.pick))) {
                return Some(MarkKey::Pick(n));
            }
        }
        s.keys.keys.iter().filter(|(_, k)| hit(k)).max_by_key(|(_, k)| k.matches('+').count()).map(|(p, _)| MarkKey::Say(p.clone()))
    }

    fn view(&self, now: i64) -> Value {
        let s = self.0.lock().unwrap();
        let row = |m: &Mark| json!({ "phrase": m.0, "label": s.base.as_ref().filter(|_| m.0 == BASE_HERE.0).map_or(m.1.to_owned(), |b| format!("{b} is here")), "icon": m.2, "key": s.keys.keys.get(m.0) });
        let open = now < s.until;
        let photo = s.photo.as_ref().filter(|p| now < p.until).map(|p| json!({ "id": p.id, "name": p.name, "left_ms": p.until - now, "folder": p.folder, "taken": p.shot.is_some() }));
        json!({
            "photo": photo, "open": open, "landed": open && s.landed.is_some(), "base": s.base.as_ref().filter(|_| open), "ask_name": !s.keys.no_name, "objective": s.ground.as_ref().filter(|_| open), "ask_landing": !s.keys.no_landing, "ask_picture": !s.keys.no_picture, "left_ms": if open { s.until - now } else { 0 }, "space_now": s.space, "list": if open { s.list.iter().map(row).collect() } else { Vec::new() },
            "ground": GROUND.iter().map(row).collect::<Vec<_>>(), "space": SPACE.iter().map(row).collect::<Vec<_>>(),
            "more": MORE.iter().map(|(p, l)| row(&(*p, *l, *p))).collect::<Vec<_>>(), "pick": s.keys.pick,
        })
    }
}

/// "Map terrain": shows the list over the game, or takes it away again.
pub(super) fn open(app: &App) -> String {
    let now = wall_ms();
    let (was, known) = {
        let mut s = app.marks.0.lock().unwrap();
        // "Yes" after a landing.
        let asked = s.landed.take();
        if s.ground.take().is_some() {
            app.nav.lock().unwrap().no_ground();
        }
        (asked.is_none() && now < s.until, asked.is_none_or(|a| a.1))
    };
    if was {
        close(app, None);
        return "Closed the list.".into();
    }
    if !over_the_game(app) {
        return "Overlays over the game are off. Turn them on on the Overlays page to see the list there.".into();
    }
    let frame = app.hub.last_frame_value();
    let (space, list) = {
        let nav = app.nav.lock().unwrap();
        let space = nav.marks_space(frame.as_ref());
        (space, nav.quick_marks(space).into_iter().take(NUMBERS.len()).collect::<Vec<_>>())
    };
    *app.voice_meant.lock().unwrap() = String::new();
    *app.voice_pending.lock().unwrap() = Some((list.iter().map(|m| m.0.to_owned()).collect(), std::time::Instant::now()));
    {
        let mut s = app.marks.0.lock().unwrap();
        (s.list, s.space, s.until, s.base) = (list, space, now + OPEN_MS, None);
    }
    app.hub.send("marks", &app.marks.view(now));
    if known { "What is here? Say its number." } else { "Type /showlocation in the chat first, then say what is here." }.into()
}

/// The ship landed: asks what is here, or near a mission's objective what the ground is like.
pub(super) fn landed(app: &App, frame: &Value) {
    let now = wall_ms();
    let (ground, place, list, rough) = {
        let nav = app.nav.lock().unwrap();
        (nav.ask_ground(Some(frame), now), nav.landed_at(Some(frame), now), nav.landed_marks(), nav.base_rough(Some(frame), now))
    };
    if let Some(g) = ground {
        if !app.marks.0.lock().unwrap().keys.no_landing {
            let q = ask_ground(app, g);
            app.hub.say(&format!("You landed. {q}"), "voice");
        }
        return;
    }
    app.marks.0.lock().unwrap().down = now;
    if let Some(q) = base_off(app, Some(frame)) {
        app.hub.say(&q, "voice");
        return;
    }
    if let Some(b) = rough {
        if !app.marks.0.lock().unwrap().keys.no_landing {
            app.hub.say(&format!("You landed at {b}. Type /showlocation in the chat, and it goes exactly there on your map."), "voice");
        }
        return;
    }
    let Some((known, name)) = place else { return };
    let place = format!("{}/{name}", crate::nav::body(Some(frame)));
    {
        let s = app.marks.0.lock().unwrap();
        if s.keys.no_landing || (!name.is_empty() && s.keys.nothing.contains(&place)) || now < s.until {
            return;
        }
    }
    app.marks.0.lock().unwrap().base = None;
    ask(app, list.into_iter().chain([NONE]).collect(), (place, known), None, json!({ "place": name, "known": known }));
    let first = if known { "" } else { " Type /showlocation in the chat," };
    app.hub.say(&format!("You landed.{first} {} Say a number, or no.", if known { "What is here?" } else { "then tell me what is here." }), "voice");
}

/// Not long after a landing, a way off a base on the map: asks whether that base is here, and returns the words.
/// Each base is asked about until the player has answered.
pub(super) fn base_off(app: &App, frame: Option<&Value>) -> Option<String> {
    let now = wall_ms();
    let ((_, name, far), body, list) = {
        let nav = app.nav.lock().unwrap();
        (nav.base_off(frame, now)?, nav.fix_body(), nav.landed_marks())
    };
    let place = format!("{body}/{name}");
    {
        let mut s = app.marks.0.lock().unwrap();
        if s.keys.no_landing || now - s.down > LANDED_MS || s.keys.nothing.contains(&place) {
            return None;
        }
        (s.base, s.down) = (Some(name.clone()), 0);
    }
    let list = [BASE_HERE].into_iter().chain(list).take(NUMBERS.len() - 1).chain([NONE]).collect();
    let away = crate::nav::distance_words(far);
    ask(app, list, (place, true), None, json!({ "base": name, "away": away, "known": true }));
    Some(format!("You are {away} from {name} on your map. Is {name} here? Say one to move it here, another number, or no."))
}

/// The question about the ground at a mission's objective; returns its words.
fn ask_ground(app: &App, g: AskGround) -> String {
    let list = TERRAIN.iter().copied().chain([ELSE]).collect();
    let place = format!("{}/", crate::nav::body(app.hub.last_frame_value().as_ref()));
    ask(app, list, (place, g.known), Some(g.name.clone()), json!({ "ground": g.name, "title": g.title, "known": g.known }));
    format!("This is near your {}. What is the ground like here? Say a number.", lower(&g.name))
}

fn lower(t: &str) -> String {
    t[..1].to_lowercase() + &t[1..]
}

/// A position came in, or the player marked their objective: if its ground isn't known yet, asks for it now and
/// returns the words.
pub(super) fn ground(app: &App) -> Option<String> {
    let frame = app.hub.last_frame_value();
    let g = app.nav.lock().unwrap().ask_ground(frame.as_ref(), wall_ms())?;
    Some(ask_ground(app, g))
}

/// Whether the question after a landing is open.
pub(super) fn landing(app: &App) -> bool {
    let s = app.marks.0.lock().unwrap();
    s.landed.is_some() && wall_ms() < s.until
}

/// How many questions there were so far.
pub(super) fn asked(app: &App) -> u32 {
    app.marks.0.lock().unwrap().asked
}

fn ask(app: &App, list: Vec<Mark>, landed: (String, bool), ground: Option<String>, about: Value) {
    let now = wall_ms();
    over_the_game(app);
    *app.voice_meant.lock().unwrap() = String::new();
    *app.voice_pending.lock().unwrap() = Some((list.iter().map(|m| m.0.to_owned()).collect(), std::time::Instant::now()));
    {
        let mut s = app.marks.0.lock().unwrap();
        (s.list, s.space, s.until, s.landed, s.ground) = (list, false, now + OPEN_MS, Some(landed), ground);
        s.asked += 1;
    }
    let mut v = app.marks.view(now);
    v["ask"] = about;
    app.hub.send("marks", &v);
}

/// The answer from a page: nothing here; "never" stops asking after landings.
pub(super) fn landed_answer(app: &App, never: bool) -> String {
    if never {
        let mut s = app.marks.0.lock().unwrap();
        s.keys.no_landing = true;
        save(app, &s.keys);
    }
    nothing_here(app);
    close(app, None);
    if never { "I won't ask after landings any more. The switch is in Quick marks." } else { "Nothing here, then." }.into()
}

/// Nothing to mark where the player landed: not asked again there, if the place has a name.
pub(super) fn nothing_here(app: &App) {
    let mut s = app.marks.0.lock().unwrap();
    if s.ground.take().is_some() {
        drop(s);
        app.nav.lock().unwrap().no_ground();
        return;
    }
    if let Some((place, _)) = s.landed.take().filter(|p| !p.0.ends_with('/')) {
        s.keys.nothing.insert(place);
        save(app, &s.keys);
    }
}

fn save(app: &App, keys: &Keys) -> bool {
    let _ = std::fs::create_dir_all(&app.data_dir);
    std::fs::write(app.data_dir.join("marks.json"), serde_json::to_vec_pretty(keys).unwrap_or_default()).is_ok()
}

/// Puts the list's window over the game, if the player has overlays there.
fn over_the_game(app: &App) -> bool {
    let mut v = app.ingame.lock().unwrap();
    if v["enabled"] != true {
        return false;
    }
    let Some(items) = v["items"].as_array_mut() else { return false };
    if !items.iter().any(|i| i["w"] == "marks") {
        let mut it = json!({ "w": "marks", "query": "w=marks", "x": 60, "y": 220, "width": 420, "height": 520 });
        layouts::mark(&mut it, None, &app.screens.lock().unwrap());
        items.push(it);
        save_ingame(app, &v);
        let out = v.clone();
        drop(v);
        app.hub.send("ingame", &layouts::fit(app, &out));
    }
    true
}

/// Takes the list away; `reply` is what came of the pick, shown for a moment.
pub(super) fn close(app: &App, reply: Option<(&str, bool)>) {
    let now = wall_ms();
    {
        let mut s = app.marks.0.lock().unwrap();
        if now >= s.until {
            return;
        }
        s.until = 0;
        (s.landed, s.ground, s.base) = (None, None, None);
    }
    *app.voice_pending.lock().unwrap() = None;
    tell(app, reply);
}

/// Shows words of the app over the game for a while.
pub(super) fn card(app: &App, title: &str, text: &str) {
    over_the_game(app);
    let mut v = app.marks.view(wall_ms());
    v["reply"] = json!({ "title": title, "text": text, "ok": true, "plain": true });
    app.hub.send("marks", &v);
}

/// Whether the player wants to be asked what a saved spot is called.
pub(super) fn wants_name(app: &App) -> bool {
    !app.marks.0.lock().unwrap().keys.no_name
}

/// The base stands where the player said: no more questions about that one.
pub(super) fn base_set(app: &App, name: &str) {
    let mut s = app.marks.0.lock().unwrap();
    if let Some((place, _)) = s.landed.take().filter(|p| p.0.ends_with(&format!("/{name}"))) {
        s.keys.nothing.insert(place);
        save(app, &s.keys);
    }
}

fn tell(app: &App, reply: Option<(&str, bool)>) {
    let mut v = app.marks.view(wall_ms());
    if let Some((text, ok)) = reply {
        v["reply"] = json!({ "text": text, "ok": ok });
    }
    app.hub.send("marks", &v);
}

/// A spot was saved where the player is: its picture can come now.
pub(super) fn await_photo(app: &App, id: u64, name: &str) {
    let now = wall_ms();
    app.marks.0.lock().unwrap().photo = Some(Photo { id, name: name.to_owned(), since: now, until: now + PHOTO_MS, folder: shots_dir(app).is_some(), shot: None });
    app.hub.send("marks", &app.marks.view(now));
}

/// The player came to a place without a picture: their next screenshot goes on it. `arrived`: straight from a
/// jump, so it is said now; else the answer to the position just typed comes first.
pub(super) fn no_picture(app: &App, id: u64, name: &str, arrived: bool) {
    let now = wall_ms();
    let folder = shots_dir(app).is_some();
    {
        let mut s = app.marks.0.lock().unwrap();
        // Another spot waits for its picture.
        if s.keys.no_picture || !folder || s.photo.as_ref().is_some_and(|p| p.shot.is_none() && now < p.until) {
            return;
        }
        s.photo = Some(Photo { id, name: name.to_owned(), since: now, until: now + PHOTO_MS, folder, shot: None });
    }
    over_the_game(app);
    let mut v = app.marks.view(now);
    v["reply"] = json!({ "title": "New screenshot?", "text": format!("There is no picture of {name} yet."), "ok": true });
    app.hub.send("marks", &v);
    let (hub, line) = (app.hub.clone(), format!("There is no picture of {name} yet. Take a screenshot when you like, it goes on your map."));
    tokio::spawn(async move {
        if !arrived {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        }
        hub.say(&line, "voice");
    });
}

/// The spot just saved, for the page that marked it: it asks for a name.
pub(super) fn saved_now(app: &App) -> Value {
    app.marks.view(wall_ms())["photo"].clone()
}

pub(super) fn renamed(app: &App, id: u64) {
    let name = app.nav.lock().unwrap().spot_name(id);
    if let (Some(p), Some(n)) = (app.marks.0.lock().unwrap().photo.as_mut().filter(|p| p.id == id), name) {
        p.name = n;
    } else {
        return;
    }
    app.hub.send("marks", &app.marks.view(wall_ms()));
}

/// A mark was taken back: no picture for a spot that isn't there any more.
pub(super) fn spot_gone(app: &App) {
    let Some(id) = app.marks.0.lock().unwrap().photo.as_ref().map(|p| p.id) else { return };
    if app.nav.lock().unwrap().spot_name(id).is_none() {
        app.marks.0.lock().unwrap().photo = None;
        app.hub.send("marks", &app.marks.view(wall_ms()));
    }
}

/// Waits for the screenshots of saved spots, as long as the app runs.
pub(super) async fn photos(app: std::sync::Weak<App>) {
    loop {
        tokio::time::sleep(PHOTO_EVERY).await;
        let Some(app) = app.upgrade() else { break };
        let now = wall_ms();
        let Some(p) = app.marks.0.lock().unwrap().photo.clone().filter(|p| p.shot.is_none() && now < p.until) else { continue };
        let a = app.clone();
        let shots = tokio::task::spawn_blocking(move || shots_dir(&a).map(|d| crate::gallery::list(&d, "shots")).unwrap_or_default()).await.unwrap_or_default();
        // The first one after the mark; a second old, so the game is done writing it.
        let Some(i) = shots.iter().rev().find(|i| i.modified_ms >= p.since && now - i.modified_ms > 1000) else { continue };
        let shot = format!("shots/{}", i.name);
        let done = pins::attach(&app, p.id, &shot);
        {
            let mut s = app.marks.0.lock().unwrap();
            // Another spot was marked meanwhile.
            if s.photo.as_ref().is_none_or(|n| n.id != p.id) {
                continue;
            }
            s.photo = done.is_ok().then(|| Photo { until: now + TAKEN_MS, shot: Some(shot), ..p.clone() });
        }
        app.hub.send("nav", &app.nav.lock().unwrap().view(now));
        match done {
            Ok(()) => tell(&app, Some((&format!("Your screenshot is on {}.", p.name), true))),
            Err(_) => tell(&app, None),
        }
    }
}

impl Running {
    /// What a key press means for the marks; `hit` tells whether it is the key written so.
    pub fn mark_key(&self, hit: impl Fn(&str) -> bool) -> Option<MarkKey> {
        self.app.marks.key(wall_ms(), hit)
    }

    /// One press, one mark on our map.
    pub async fn mark_pressed(&self, k: MarkKey) {
        pressed(&self.app, k).await;
    }
}

async fn pressed(app: &St, k: MarkKey) {
    let phrase = match k {
        MarkKey::Say(p) => p,
        MarkKey::Pick(n) => match app.marks.0.lock().unwrap().list.get(n - 1) {
            Some(m) => m.0.to_owned(),
            None => return,
        },
    };
    if phrase == NOTHING {
        nothing_here(app);
        close(app, Some(("Nothing here, then.", true)));
        return;
    }
    let was_open = wall_ms() < app.marks.0.lock().unwrap().until;
    let r = voice_command(app, &phrase).await;
    // Without the list open the answer still shows over the game.
    if !was_open && phrase != LIST {
        tell(app, r["reply"].as_str().map(|t| (t, r["ok"] == true)));
    }
}

pub(super) async fn info(State(app): State<St>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>) -> Json<Value> {
    let mut v = app.marks.view(wall_ms());
    v["can_set"] = json!(tablet.is_none());
    Json(v)
}

/// The player's keys, on this PC only: "key" {phrase, key} (empty: none), "pick" {with}, "hold" {on} while a key is being picked.
pub(super) async fn action(State(app): State<St>, Path(action): Path<String>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap, body: Bytes) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    let voice = app.hub.settings.read().unwrap().voice_key.clone();
    let replay = app.replay_key.lock().unwrap().clone();
    let overlays = app.ingame.lock().unwrap()["hotkey"].as_str().unwrap_or(DEFAULT_INGAME_KEY).to_owned();
    let mut s = app.marks.0.lock().unwrap();
    match action.as_str() {
        // No picture for this spot, or not that one.
        "photo" => {
            let gone = s.photo.take();
            drop(s);
            if let Some(p) = gone.filter(|p| p.shot.is_some()) {
                let _ = app.nav.lock().unwrap().set_details(p.id, None, Some(""));
                app.hub.send("nav", &app.nav.lock().unwrap().view(wall_ms()));
            }
            let v = app.marks.view(wall_ms());
            app.hub.send("marks", &v);
            return Json(v).into_response();
        }
        "landing" => s.keys.no_landing = b["on"] != true,
        "name" => s.keys.no_name = b["on"] != true,
        "picture" => s.keys.no_picture = b["on"] != true,
        "hold" => {
            s.hold = if b["on"] == true { wall_ms() + HOLD_MS } else { 0 };
            return Json(json!({ "ok": true })).into_response();
        }
        "key" => {
            let (phrase, key) = (b["phrase"].as_str().unwrap_or(""), b["key"].as_str().unwrap_or("").trim());
            if !known(phrase) {
                return error(StatusCode::BAD_REQUEST, "Unknown mark");
            }
            if key.is_empty() {
                s.keys.keys.remove(phrase);
            } else {
                if !usable(key) {
                    return error(StatusCode::BAD_REQUEST, "Use Ctrl, Alt or Shift with a key, an F key or a number pad key.");
                }
                let taken = [("push-to-talk", &voice), ("the replay key", &replay), ("moving the overlays", &overlays)];
                if let Some((what, _)) = taken.iter().find(|(_, k)| clash(k, key)) {
                    return error(StatusCode::CONFLICT, &format!("{key} is used for {what} already."));
                }
                if (1..=9).any(|n| clash_same(&format!("{}{n}", s.keys.pick), key)) {
                    return error(StatusCode::CONFLICT, &format!("{key} picks from the list already."));
                }
                if let Some((p, _)) = s.keys.keys.iter().find(|(p, k)| *p != phrase && clash_same(k, key)) {
                    return error(StatusCode::CONFLICT, &format!("{key} is used for \u{201c}{p}\u{201d} already."));
                }
                s.keys.keys.insert(phrase.to_owned(), key.to_owned());
            }
        }
        "pick" => {
            let with = b["with"].as_str().unwrap_or("");
            if !PICKS.contains(&with) {
                return error(StatusCode::BAD_REQUEST, "Unknown keys");
            }
            if let Some((p, k)) = s.keys.keys.iter().find(|(_, k)| (1..=9).any(|n| clash_same(&format!("{with}{n}"), k))) {
                return error(StatusCode::CONFLICT, &format!("{k} is used for \u{201c}{p}\u{201d} already."));
            }
            s.keys.pick = with.to_owned();
        }
        _ => return error(StatusCode::NOT_FOUND, "Unknown action"),
    }
    s.hold = 0;
    let saved = save(&app, &s.keys);
    drop(s);
    if !saved {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the keys.");
    }
    let v = app.marks.view(wall_ms());
    app.hub.send("marks", &v);
    Json(v).into_response()
}

/// The very same keys.
fn clash_same(a: &str, b: &str) -> bool {
    parts(a) == parts(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landing_asks_once() {
        let mut l = Lander::default();
        let asks = |l: &mut Lander, landed, from: i64, to: i64| (from..to).step_by(500).filter(|t| l.step(landed, *t)).count();
        assert_eq!(asks(&mut l, Some(true), 0, 60_000), 0, "still where the app started");
        assert_eq!(asks(&mut l, Some(false), 60_000, 70_000), 0);
        assert_eq!(asks(&mut l, Some(true), 70_000, 80_000), 0, "only hopped");
        assert_eq!(asks(&mut l, Some(false), 80_000, 100_000), 0);
        assert_eq!(asks(&mut l, Some(true), 100_000, 101_000), 0);
        assert_eq!(asks(&mut l, Some(false), 101_000, 102_000), 0, "a bounce");
        assert_eq!(asks(&mut l, Some(true), 102_000, 200_000), 1);
        assert_eq!(asks(&mut l, None, 200_000, 300_000) + asks(&mut l, Some(true), 300_000, 400_000), 0);
        asks(&mut l, Some(false), 400_000, 420_000);
        assert_eq!(asks(&mut l, Some(true), 420_000, 421_000) + asks(&mut l, None, 421_000, 440_000), 1, "got up at once");
    }

    #[test]
    fn keys_for_marks() {
        for (k, ok) in [("Ctrl+M", true), ("F7", true), ("Numpad3", true), ("Alt+Shift+4", true), ("W", false), ("5", false), ("", false), ("Ctrl+", false), ("Home", false), ("Super+W", false)] {
            assert_eq!(usable(k), ok, "{k}");
        }
        assert!(clash("F9", "Ctrl+F9") && clash("Ctrl+Shift+O", "Shift+Ctrl+o") && !clash("Ctrl+O", "Alt+O") && !clash("F9", "F8"));
        assert!(!clash_same("F9", "Ctrl+F9"));
        let m = Marks::load(std::path::Path::new("/nowhere"));
        {
            let mut s = m.0.lock().unwrap();
            s.keys.keys.insert("save cave".into(), "F7".into());
            s.keys.keys.insert("map terrain".into(), "Ctrl+F7".into());
            s.list = GROUND[..9].to_vec();
            s.until = 100;
        }
        // Ctrl+F7 pressed: F7 alone would match too.
        assert_eq!(m.key(200, |k| k == "F7" || k == "Ctrl+F7"), Some(MarkKey::Say("map terrain".into())));
        assert_eq!(m.key(200, |k| k == "Alt+3"), None);
        assert_eq!(m.key(50, |k| k == "Alt+3"), Some(MarkKey::Pick(3)));
        m.0.lock().unwrap().hold = 300;
        assert_eq!(m.key(200, |k| k == "F7"), None);
    }
}
