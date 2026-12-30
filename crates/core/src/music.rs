//! The player's own music: lists of files on this PC, and when each one plays (low flying, quantum travel, on foot).
//! The files stay where they are and are only read to play them here; the lists are kept in data_dir/music.json.
//! A page plays them (web/music.js); this decides which list it is now, from the game's telemetry.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const LISTS: usize = 20;
const FILES: usize = 1_000;
/// How deep a folder is looked through.
const DEEP: usize = 4;
/// Has to be so this long before its music starts.
const START_MS: i64 = 1_500;
/// No telemetry for this long: the game is closed.
const GONE_MS: i64 = 5_000;
/// Near misses in a row that count as a streak.
const STREAK: u64 = 3;
/// Flying low: under this height over the ground, faster than that.
const LOW_M: f64 = 300.0;
const LOW_MS: f64 = 40.0;
const KINDS: [(&str, &str); 9] =
    [("mp3", "audio/mpeg"), ("m4a", "audio/mp4"), ("aac", "audio/aac"), ("ogg", "audio/ogg"), ("oga", "audio/ogg"), ("opus", "audio/ogg"), ("flac", "audio/flac"), ("wav", "audio/wav"), ("weba", "audio/webm")];

/// The same for the window to pick files.
pub const ENDINGS: &str = "*.mp3;*.m4a;*.aac;*.ogg;*.oga;*.opus;*.flac;*.wav;*.weba";

/// When a list plays: its name, and how long it plays on after that ends (so the music doesn't come and go). Of
/// those that are so now, the first with a list wins.
const WHEN: [(&str, i64); 10] =
    [("streak", 0), ("fight", 30_000), ("quantum", 3_000), ("low", 10_000), ("work", 15_000), ("foot", 5_000), ("ground", 5_000), ("ship", 5_000), ("always", 0), ("never", 0)];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct List {
    id: u64,
    name: String,
    when: String,
    shuffle: bool,
    files: Vec<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Plays by itself. Off until the player turns it on.
    on: bool,
    volume: u8,
    next_id: u64,
    lists: Vec<List>,
}

impl Default for Saved {
    fn default() -> Self {
        Self { on: false, volume: 40, next_id: 1, lists: Vec::new() }
    }
}

#[derive(Default)]
pub struct Music {
    path: PathBuf,
    saved: Saved,
    /// Since when each is so without a break, and when it last was.
    since: HashMap<&'static str, (i64, i64)>,
    seen_ms: i64,
    /// What should play: the list, and why.
    now: Option<(u64, &'static str)>,
}

fn kind(p: &Path) -> Option<&'static str> {
    let e = p.extension()?.to_str()?.to_ascii_lowercase();
    KINDS.iter().find(|k| k.0 == e).map(|k| k.1)
}

/// The music in a folder and the folders in it, by name.
fn found_in(dir: &Path, deep: usize, out: &mut Vec<PathBuf>) {
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for p in all {
        if out.len() >= FILES {
            return;
        }
        if p.is_dir() {
            if deep > 1 {
                found_in(&p, deep - 1, out);
            }
        } else if kind(&p).is_some() {
            out.push(p);
        }
    }
}

/// What is so in this frame.
fn so_now(f: &Value, streak: u64) -> Vec<&'static str> {
    let s = |p: &str| f.pointer(p).and_then(Value::as_str).unwrap_or("");
    let mut out = vec!["always"];
    let Some(ship) = f.pointer("/vehicle/state") else {
        if f.pointer("/actor/state").is_some_and(|a| !a.is_null()) {
            out.push("foot");
        }
        return out;
    };
    let n = |k: &str| ship.pointer(&format!("/flight/instruments/{k}")).and_then(Value::as_f64);
    let warn = |k: &str| s(&format!("/vehicle/state/annunciators/{k}")).contains("FLASHING");
    out.push(if s("/vehicle/state/type") == "VEHICLE_TYPE_GROUND" || s("/vehicle/state/type") == "VEHICLE_TYPE_GRAVLEV" { "ground" } else { "ship" });
    if streak >= STREAK {
        out.push("streak");
    }
    if warn("hit") || warn("misl") {
        out.push("fight");
    }
    if s("/vehicle/state/quantum_travel/state") == "QUANTUM_TRAVEL_STATE_TRAVELING" {
        out.push("quantum");
    } else if out.contains(&"ship") && n("altitude").is_some() && n("radar_altitude").is_some_and(|m| (0.0..LOW_M).contains(&m)) && n("speed").is_some_and(|v| v > LOW_MS) {
        out.push("low");
    }
    if matches!(s("/actor/state/operator_mode"), "ACTOR_OPERATOR_MODE_MINING" | "ACTOR_OPERATOR_MODE_SALVAGE") {
        out.push("work");
    }
    out
}

impl Music {
    pub fn load(path: PathBuf) -> Self {
        let saved = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, saved, ..Self::default() }
    }

    fn store(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(&self.saved) {
            let _ = std::fs::write(&self.path, b);
        }
    }

    /// Call with every frame of the game. True when something else should play now.
    pub fn step(&mut self, frame: &Value, streak: u64, now: i64) -> bool {
        self.seen_ms = now;
        for w in so_now(frame, streak) {
            let e = self.since.entry(w).or_insert((now, now));
            e.1 = now;
        }
        self.since.retain(|w, (from, last)| {
            let hold = WHEN.iter().find(|x| x.0 == *w).map_or(0, |x| x.1);
            // What never got going needs no time to end.
            now - *last <= if *last - *from >= START_MS { hold } else { 0 }
        });
        self.pick(now)
    }

    /// Call about once a second: the game may be closed.
    pub fn tick(&mut self, now: i64) -> bool {
        if now - self.seen_ms <= GONE_MS || self.since.is_empty() {
            return false;
        }
        self.since.clear();
        self.pick(now)
    }

    fn pick(&mut self, now: i64) -> bool {
        let new = self.saved.on.then(|| {
            WHEN.iter().filter(|(w, _)| self.since.get(w).is_some_and(|(from, _)| now - from >= START_MS)).find_map(|&(w, _)| {
                let all: Vec<u64> = self.saved.lists.iter().filter(|l| l.when == w && !l.files.is_empty()).map(|l| l.id).collect();
                // One that is playing for this goes on; else any of them.
                let id = self.now.filter(|n| n.1 == w && all.contains(&n.0)).map(|n| n.0).or_else(|| (!all.is_empty()).then(|| all[now.unsigned_abs() as usize % all.len()]));
                id.map(|id| (id, w))
            })
        }).flatten();
        std::mem::replace(&mut self.now, new) != new
    }

    pub fn view(&self) -> Value {
        let name = |p: &PathBuf| p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        json!({
            "on": self.saved.on, "volume": self.saved.volume, "live": !self.since.is_empty(),
            "now": self.now.map(|(id, when)| json!({ "list": id, "when": when })),
            "lists": self.saved.lists.iter().map(|l| json!({ "id": l.id, "name": l.name, "when": l.when, "shuffle": l.shuffle, "files": l.files.iter().map(name).collect::<Vec<_>>() })).collect::<Vec<_>>(),
        })
    }

    /// The file behind a number of a list, and what it is.
    pub fn file(&self, list: u64, i: usize) -> Option<(PathBuf, &'static str)> {
        let p = self.saved.lists.iter().find(|l| l.id == list)?.files.get(i)?;
        Some((p.clone(), kind(p)?))
    }

    fn list(&mut self, id: &Value) -> Result<&mut List, String> {
        let id = id.as_u64().unwrap_or(0);
        self.saved.lists.iter_mut().find(|l| l.id == id).ok_or_else(|| "That playlist is gone.".to_owned())
    }

    /// What the page asks for, except picking files (`add`).
    pub fn change(&mut self, action: &str, v: &Value, now: i64) -> Result<(), String> {
        let name = v["name"].as_str().map(|n| n.trim().chars().take(40).collect::<String>()).filter(|n| !n.is_empty());
        let when = v["when"].as_str().and_then(|w| WHEN.iter().find(|x| x.0 == w)).map(|x| x.0.to_owned());
        match action {
            "settings" => {
                if let Some(on) = v["on"].as_bool() {
                    self.saved.on = on;
                }
                if let Some(n) = v["volume"].as_u64() {
                    self.saved.volume = n.min(100) as u8;
                }
            }
            "new" => {
                if self.saved.lists.len() >= LISTS {
                    return Err(format!("{LISTS} playlists at most: remove one first."));
                }
                let id = self.saved.next_id;
                self.saved.next_id += 1;
                self.saved.lists.push(List { id, name: name.unwrap_or_else(|| format!("Playlist {id}")), when: when.unwrap_or_else(|| "low".into()), shuffle: true, files: Vec::new() });
            }
            "edit" => {
                let l = self.list(&v["id"])?;
                l.name = name.unwrap_or_else(|| l.name.clone());
                l.when = when.unwrap_or_else(|| l.when.clone());
                l.shuffle = v["shuffle"].as_bool().unwrap_or(l.shuffle);
            }
            "remove" => {
                let id = self.list(&v["id"])?.id;
                self.saved.lists.retain(|l| l.id != id);
            }
            "drop" => {
                let l = self.list(&v["id"])?;
                let i = v["file"].as_u64().unwrap_or(u64::MAX) as usize;
                if i < l.files.len() {
                    l.files.remove(i);
                }
            }
            _ => return Err("Unknown action.".into()),
        }
        self.store();
        self.pick(now);
        Ok(())
    }

    /// Puts files, or all the music in a folder, on a list. How many are new on it.
    pub fn add(&mut self, id: &Value, paths: Vec<PathBuf>, now: i64) -> Result<usize, String> {
        let l = self.list(id)?;
        let (mut all, before) = (Vec::new(), l.files.len());
        for p in paths {
            if p.is_dir() {
                found_in(&p, DEEP, &mut all);
            } else if p.is_file() && kind(&p).is_some() {
                all.push(p);
            }
        }
        if all.is_empty() {
            return Err("No music found there. It plays MP3, M4A, AAC, OGG, Opus, FLAC and WAV files.".into());
        }
        for p in all {
            if l.files.len() < FILES && !l.files.contains(&p) {
                l.files.push(p);
            }
        }
        let n = l.files.len() - before;
        self.store();
        self.pick(now);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ship(speed: f64, radar: f64, qt: bool) -> Value {
        json!({ "actor": { "state": {} }, "vehicle": { "state": { "type": "VEHICLE_TYPE_SPACESHIP", "quantum_travel": { "state": if qt { "QUANTUM_TRAVEL_STATE_TRAVELING" } else { "QUANTUM_TRAVEL_STATE_IDLE" } }, "flight": { "instruments": { "speed": speed, "altitude": radar + 900.0, "radar_altitude": radar } } } } })
    }

    #[test]
    fn your_lists_play_when_you_said() {
        let dir = std::env::temp_dir().join(format!("scdash-music-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("album")).unwrap();
        for f in ["b.MP3", "a.flac", "cover.jpg", "album/c.ogg"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let mut m = Music::load(dir.join("music.json"));
        let mut t = 1_000_000;
        for (name, when) in [("Low", "low"), ("Jump", "quantum"), ("Rest", "ship"), ("Empty", "streak")] {
            m.change("new", &json!({ "name": name, "when": when }), t).unwrap();
        }
        assert_eq!(m.add(&json!(1), vec![dir.clone()], t), Ok(3));
        assert_eq!(m.add(&json!(1), vec![dir.join("a.flac")], t), Ok(0), "once is enough");
        assert!(m.add(&json!(2), vec![dir.join("cover.jpg")], t).is_err() && m.add(&json!(9), vec![dir.clone()], t).is_err());
        m.add(&json!(2), vec![dir.join("a.flac")], t).unwrap();
        m.add(&json!(3), vec![dir.join("b.MP3")], t).unwrap();
        assert_eq!(m.file(1, 2), Some((dir.join("b.MP3"), "audio/mpeg")));
        assert_eq!(m.file(1, 3), None);

        fn run(m: &mut Music, t: &mut i64, f: &Value, streak: u64, s: i64) -> Option<(u64, &'static str)> {
            for _ in 0..s * 10 {
                *t += 100;
                m.step(f, streak, *t);
            }
            m.now
        }
        assert_eq!(run(&mut m, &mut t, &ship(200.0, 50.0, false), 0, 3), None, "off until turned on");
        m.change("settings", &json!({ "on": true, "volume": 250 }), t).unwrap();
        assert_eq!(m.now, Some((1, "low")));
        assert_eq!(run(&mut m, &mut t, &ship(200.0, 50.0, false), 4, 3), Some((1, "low")), "an empty list never plays");
        // A little higher for a moment: the music stays. For longer: the ship's own list.
        assert_eq!(run(&mut m, &mut t, &ship(200.0, 900.0, false), 0, 5), Some((1, "low")));
        assert_eq!(run(&mut m, &mut t, &ship(200.0, 900.0, false), 0, 7), Some((3, "ship")));
        assert_eq!(run(&mut m, &mut t, &ship(9e7, 0.0, true), 0, 1), Some((3, "ship")));
        assert_eq!(run(&mut m, &mut t, &ship(9e7, 0.0, true), 0, 1), Some((2, "quantum")));
        // On foot there is no list; the game closed: nothing.
        assert_eq!(run(&mut m, &mut t, &json!({ "actor": { "state": {} }, "vehicle": null }), 0, 7), None);
        run(&mut m, &mut t, &ship(0.0, 0.0, false), 0, 3);
        assert!(!m.tick(t + 1_000) && m.now.is_some());
        assert!(m.tick(t + 6_000) && m.now.is_none());

        let m2 = Music::load(dir.join("music.json"));
        assert_eq!((m2.saved.on, m2.saved.volume, m2.saved.lists.len(), m2.saved.lists[0].files.len()), (true, 100, 4, 3));
        assert!(!m2.view().to_string().contains(&*dir.to_string_lossy()), "pages get names, not where the files are");
        m.change("drop", &json!({ "id": 1, "file": 0 }), t).unwrap();
        m.change("remove", &json!({ "id": 2 }), t).unwrap();
        assert_eq!((m.saved.lists.len(), m.saved.lists[0].files.len()), (3, 2));
        assert!(dir.join("a.flac").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
