//! Session recap: a summary of one play session, built from the player's own frames and saved
//! on this PC only (sessions folder in the app's data folder). Nothing here is sent anywhere,
//! except to the player's own local AI when they ask for a written summary.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A new session starts after this long without frames.
const GAP: Duration = Duration::from_secs(30 * 60);
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// Sessions kept on disk; older ones are deleted.
pub const KEEP: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Jump {
    pub from: String,
    pub to: String,
    pub distance_km: f64,
    pub seconds: f64,
    pub at_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractRecord {
    pub title: String,
    pub giver: String,
    pub objectives_completed: u32,
    pub objectives_total: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Perf {
    pub samples: u32,
    pub fps_avg: f64,
    pub fps_min: Option<f64>,
    pub server_fps_avg: f64,
    pub ping_avg: f64,
    pub ping_max: Option<f64>,
    pub server_hitches: u32,
    pub vram_max_mb: u32,
}

impl Perf {
    fn add(&mut self, d: &Value) {
        let f = |p: &str| d.pointer(p).and_then(Value::as_f64);
        let Some(fps) = f("/fps") else { return };
        self.samples += 1;
        let k = self.samples as f64;
        self.fps_avg += (fps - self.fps_avg) / k;
        self.fps_min = Some(self.fps_min.map_or(fps, |m: f64| m.min(fps)));
        if let Some(sfps) = f("/server/fps") {
            self.server_fps_avg += (sfps - self.server_fps_avg) / k;
        }
        if let Some(p) = f("/network/ping_ms") {
            self.ping_avg += (p - self.ping_avg) / k;
            self.ping_max = Some(self.ping_max.map_or(p, |m: f64| m.max(p)));
        }
        if let Some(v) = f("/vram/used_mb") {
            self.vram_max_mb = self.vram_max_mb.max(v as u32);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    pub id: String,
    pub started_ms: i64,
    pub ended_ms: i64,
    pub player: String,
    pub uec_start: Option<i64>,
    pub uec_end: Option<i64>,
    pub seconds_seated: f64,
    pub seconds_on_foot: f64,
    pub seconds_quantum: f64,
    pub ships: Vec<String>,
    pub places: Vec<String>,
    pub jumps: Vec<Jump>,
    pub hit_episodes: u32,
    pub missile_warnings: u32,
    pub lowest_hull: Option<f64>,
    pub deaths: u32,
    pub downed: u32,
    pub respawns: u32,
    /// Flight distance outside quantum, estimated from speed over time (the telemetry has no positions).
    pub flight_km: f64,
    pub quantum_km: f64,
    /// Objectives completed across tracked contracts, counted as they tick up.
    pub objectives_done: u32,
    /// Performance, when Game Telemetry Debug Info is on: averages and extremes over the session.
    pub perf: Perf,
    pub contracts: BTreeMap<String, ContractRecord>,
    /// Highest flight speed seen outside quantum, m/s.
    pub top_speed_ms: f64,
    /// Targets counted by contract objectives such as "Eliminate 3/5 hostiles" (the game doesn't
    /// report kills themselves, only this objective progress).
    pub contract_kills: u32,
    /// Kills the player called out by voice or with the button (kills.rs).
    pub called_kills: u32,
}

/// One session in the lifetime stats: just the numbers, kept on this PC (stats.json) even after
/// the full recap is deleted, for the Stats page's totals, records and charts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Summary {
    pub id: String,
    pub started_ms: i64,
    pub ended_ms: i64,
    pub seconds_seated: f64,
    pub seconds_on_foot: f64,
    pub seconds_quantum: f64,
    pub flight_km: f64,
    pub quantum_km: f64,
    pub jumps: u32,
    pub longest_jump_km: f64,
    pub deaths: u32,
    pub downed: u32,
    pub respawns: u32,
    pub hit_episodes: u32,
    pub missile_warnings: u32,
    pub objectives_done: u32,
    pub contract_kills: u32,
    pub called_kills: u32,
    pub contracts: u32,
    pub uec_start: Option<i64>,
    pub uec_end: Option<i64>,
    pub top_speed_ms: f64,
    pub ships: Vec<String>,
    pub places: u32,
    pub fps_avg: Option<f64>,
}

impl Summary {
    pub fn of(s: &Session) -> Self {
        Self {
            id: s.id.clone(),
            started_ms: s.started_ms,
            ended_ms: s.ended_ms,
            seconds_seated: s.seconds_seated.round(),
            seconds_on_foot: s.seconds_on_foot.round(),
            seconds_quantum: s.seconds_quantum.round(),
            flight_km: (s.flight_km * 10.0).round() / 10.0,
            quantum_km: s.quantum_km.round(),
            jumps: s.jumps.len() as u32,
            longest_jump_km: s.jumps.iter().map(|j| j.distance_km).fold(0.0, f64::max),
            deaths: s.deaths,
            downed: s.downed,
            respawns: s.respawns,
            hit_episodes: s.hit_episodes,
            missile_warnings: s.missile_warnings,
            objectives_done: s.objectives_done,
            contract_kills: s.contract_kills,
            called_kills: s.called_kills,
            contracts: s.contracts.len() as u32,
            uec_start: s.uec_start,
            uec_end: s.uec_end,
            top_speed_ms: s.top_speed_ms.round(),
            ships: s.ships.clone(),
            places: s.places.len() as u32,
            fps_avg: (s.perf.samples > 0).then(|| s.perf.fps_avg.round()),
        }
    }
}

/// All sessions' numbers, by session id. Saved next to the sessions folder as stats.json.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lifetime {
    pub sessions: BTreeMap<String, Summary>,
}

impl Lifetime {
    fn path(sessions_dir: &Path) -> PathBuf {
        sessions_dir.parent().unwrap_or(sessions_dir).join("stats.json")
    }

    /// Loads the stats; the first time, starts them from the recaps already saved.
    pub fn load(sessions_dir: &Path) -> Self {
        match std::fs::read(Self::path(sessions_dir)) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
            Err(_) => {
                let mut l = Self::default();
                for s in list(sessions_dir) {
                    l.sessions.insert(s.id.clone(), Summary::of(&s));
                }
                l
            }
        }
    }

    pub fn save(&self, sessions_dir: &Path) {
        if let Some(d) = Self::path(sessions_dir).parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(b) = serde_json::to_vec(self) {
            let _ = std::fs::write(Self::path(sessions_dir), b);
        }
    }
}

impl Session {
    pub fn uec_change(&self) -> Option<i64> {
        Some(self.uec_end? - self.uec_start?)
    }

    /// The facts as plain text, for the local AI.
    pub fn facts(&self) -> String {
        let mins = ((self.ended_ms - self.started_ms) as f64 / 60_000.0).round();
        let mut l = vec![format!("Session length: {mins} minutes.")];
        if !self.ships.is_empty() {
            l.push(format!("Ships flown: {}.", self.ships.join(", ")));
        }
        if !self.places.is_empty() {
            l.push(format!("Places visited in order: {}.", self.places.join(", ")));
        }
        for j in &self.jumps {
            l.push(format!("Quantum jump from {} to {}, {:.0} km, {:.0} s.", j.from, j.to, j.distance_km, j.seconds));
        }
        if let Some(d) = self.uec_change() {
            l.push(format!("aUEC change: {d:+}."));
        }
        l.push(format!("Came under fire {} times, {} missile warnings, lowest hull {}.", self.hit_episodes, self.missile_warnings, self.lowest_hull.map(|h| format!("{:.0}%", h * 100.0)).unwrap_or("n/a".into())));
        l.push(format!("Downed {} times, died {} times.", self.downed, self.deaths));
        l.push(format!("Flew about {:.0} km outside quantum and {:.0} km in quantum.", self.flight_km, self.quantum_km));
        if self.objectives_done > 0 {
            l.push(format!("Completed {} contract objectives.", self.objectives_done));
        }
        if self.called_kills > 0 {
            l.push(format!("The player called out {} kills.", self.called_kills));
        }
        for c in self.contracts.values() {
            l.push(format!("Contract: {} for {} ({} of {} objectives done).", c.title, if c.giver.is_empty() { "unknown" } else { &c.giver }, c.objectives_completed, c.objectives_total));
        }
        l.join("\n")
    }
}

pub fn summary_prompt(s: &Session) -> String {
    format!(
        "Write a short, lively recap of this Star Citizen play session in the voice of the ship's copilot, \
         4 to 6 sentences, second person, no markdown or lists. Use only these facts and don't invent any:\n\n{}",
        s.facts()
    )
}

fn str_at<'a>(f: &'a Value, p: &str) -> &'a str {
    f.pointer(p).and_then(Value::as_str).unwrap_or("")
}
fn warn(state: &str) -> bool {
    state.contains("MINOR") || state.contains("MAJOR")
}

/// Builds the current session from frames and saves it now and then.
pub struct Recorder {
    dir: Option<PathBuf>,
    pub current: Option<Session>,
    last_frame_at: Option<Instant>,
    last_save: Option<Instant>,
    dirty: bool,
    in_hit: bool,
    in_misl: bool,
    qt: Option<(String, String, f64, Instant, i64)>, // from, to, start distance m, started, wall ms
    last_debug: i64,
    last_hitches: Option<u32>,
    /// Kill-counting objective seen last: (contract and objective wording, count).
    kill: Option<(String, u32)>,
    life: Option<Lifetime>,
    /// Deaths come from the SDK's life-event counter (live game), not from frame events, which
    /// are lost whenever a frame is skipped. Deaths reported before the next frame wait here.
    deaths_from_counter: bool,
    pending_deaths: u32,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Recorder {
    /// `dir` is where sessions are saved; `None` keeps them in memory only.
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir, current: None, last_frame_at: None, last_save: None, dirty: false, in_hit: false, in_misl: false, qt: None, last_debug: 0, last_hitches: None, kill: None, life: None, deaths_from_counter: false, pending_deaths: 0 }
    }

    /// Deaths counted by the game connection's life-event counter. From now on frame events no
    /// longer count deaths, so none are counted twice.
    pub fn add_deaths(&mut self, n: u32) {
        self.deaths_from_counter = true;
        if n == 0 {
            return;
        }
        match self.current.as_mut() {
            Some(s) => {
                s.deaths += n;
                self.dirty = true;
            }
            None => self.pending_deaths += n,
        }
    }

    pub fn absorb(&mut self, f: &Value, now: Instant) {
        let dt = match self.last_frame_at {
            Some(t) if now.duration_since(t) < GAP => now.duration_since(t).as_secs_f64().min(5.0),
            Some(_) => {
                self.finish();
                0.0
            }
            None => 0.0,
        };
        self.last_frame_at = Some(now);
        let wall = now_ms();
        let s = self.current.get_or_insert_with(|| Session { id: format!("{wall}"), started_ms: wall, ..Default::default() });
        s.ended_ms = wall;
        self.dirty = true;
        s.deaths += std::mem::take(&mut self.pending_deaths);

        let player = str_at(f, "/actor/state/player_name");
        if !player.is_empty() {
            s.player = player.to_owned();
        }
        if let Some(uec) = f.pointer("/actor/state/uec_balance").and_then(Value::as_i64) {
            s.uec_start.get_or_insert(uec);
            s.uec_end = Some(uec);
        }
        let place = crate::copilot::place(f);
        if !place.is_empty() && s.places.last() != Some(&place) && !s.places.iter().rev().take(3).any(|p| *p == place) {
            s.places.push(place.clone());
        }
        for e in f.pointer("/events/events").and_then(Value::as_array).into_iter().flatten() {
            match str_at(e, "/type") {
                "GAME_EVENT_TYPE_ACTOR_DEAD" if !self.deaths_from_counter => s.deaths += 1,
                "GAME_EVENT_TYPE_ACTOR_DOWNED" => s.downed += 1,
                "GAME_EVENT_TYPE_ACTOR_RESPAWN" => s.respawns += 1,
                _ => {}
            }
        }
        if let Some(d) = f.pointer("/actor/state/tracked_contract/details") {
            let id = str_at(d, "/contract_id");
            let title = str_at(d, "/title");
            if !title.is_empty() {
                let key = if id.is_empty() { title.to_owned() } else { id.to_owned() };
                let done = d.get("objectives_completed").and_then(Value::as_u64).unwrap_or(0) as u32;
                if let Some((stem, n, _)) = crate::copilot::kill_counter(str_at(d, "/current_objective/text")) {
                    let k = format!("{key}|{stem}");
                    if let Some((pk, pn)) = &self.kill {
                        if *pk == k && n > *pn {
                            s.contract_kills += n - pn;
                        }
                    }
                    self.kill = Some((k, n));
                }
                if let Some(prev) = s.contracts.get(&key) {
                    s.objectives_done += done.saturating_sub(prev.objectives_completed);
                }
                s.contracts.insert(
                    key,
                    ContractRecord {
                        title: title.to_owned(),
                        giver: str_at(d, "/giver_name").to_owned(),
                        objectives_completed: d.get("objectives_completed").and_then(Value::as_u64).unwrap_or(0) as u32,
                        objectives_total: d.get("objectives_total").and_then(Value::as_u64).unwrap_or(0) as u32,
                    },
                );
            }
        }

        let seated = str_at(f, "/actor/state/locomotion") == "ACTOR_LOCOMOTION_STATE_SEATED";
        let v = f.pointer("/vehicle/state");
        let in_qt = v.is_some_and(|v| str_at(v, "/quantum_travel/state") == "QUANTUM_TRAVEL_STATE_TRAVELING");
        if in_qt {
            s.seconds_quantum += dt;
        } else if seated {
            s.seconds_seated += dt;
        } else {
            s.seconds_on_foot += dt;
        }
        // Debug info arrives about once a second; count each refresh once.
        if let Some(d) = f.pointer("/game/debug") {
            let stamp = d.get("universe_time_unix_ms").and_then(Value::as_i64).unwrap_or(0);
            if stamp != self.last_debug {
                self.last_debug = stamp;
                s.perf.add(d);
                let h = d.pointer("/server/hitch_count").and_then(Value::as_u64).unwrap_or(0) as u32;
                // The game's counter runs since it started: count only what happens during the session.
                if let Some(prev) = self.last_hitches {
                    s.perf.server_hitches += h.saturating_sub(prev);
                }
                self.last_hitches = Some(h);
            }
        }
        if !in_qt {
            if let Some(speed) = v.and_then(|v| v.pointer("/flight/instruments/speed")).and_then(Value::as_f64) {
                // A single odd reading (respawn, teleport) shouldn't become a record.
                if dt > 0.0 && speed < 3000.0 {
                    s.top_speed_ms = s.top_speed_ms.max(speed);
                }
                s.flight_km += speed * dt / 1000.0;
            }
        }
        if let Some(v) = v {
            let name = str_at(v, "/name");
            if !name.is_empty() && !s.ships.iter().any(|x| x == name) {
                s.ships.push(name.to_owned());
            }
            if let Some(h) = v.get("health").and_then(Value::as_f64) {
                s.lowest_hull = Some(s.lowest_hull.map_or(h, |m: f64| m.min(h)));
            }
            let hit = warn(str_at(v, "/annunciators/hit"));
            if hit && !self.in_hit {
                s.hit_episodes += 1;
            }
            self.in_hit = hit;
            let misl = warn(str_at(v, "/annunciators/misl"));
            if misl && !self.in_misl {
                s.missile_warnings += 1;
            }
            self.in_misl = misl;
        }
        // Quantum jumps: from the place before the jump to the destination, with the distance at the start.
        match (&mut self.qt, in_qt) {
            (None, true) => {
                let v = v.unwrap();
                let to = str_at(v, "/quantum_travel/destination/display_name").to_owned();
                let dist = v.pointer("/quantum_travel/remaining_distance_m").and_then(Value::as_f64).unwrap_or(0.0);
                let from = s.places.iter().rev().find(|p| **p != to).cloned().unwrap_or_default();
                self.qt = Some((from, to, dist, now, wall));
            }
            (Some(q), true) => {
                if q.2 == 0.0 {
                    q.2 = v.and_then(|v| v.pointer("/quantum_travel/remaining_distance_m")).and_then(Value::as_f64).unwrap_or(0.0);
                }
            }
            (Some(_), false) => {
                let (from, to, dist, started, at) = self.qt.take().unwrap();
                s.quantum_km += (dist / 1000.0).round();
                s.jumps.push(Jump { from, to, distance_km: (dist / 1000.0).round(), seconds: now.duration_since(started).as_secs_f64().round(), at_ms: at });
            }
            (None, false) => {}
        }

        if self.last_save.is_none_or(|t| now.duration_since(t) >= SAVE_EVERY) {
            self.save();
            self.last_save = Some(now);
        }
    }

    pub fn save(&mut self) {
        let (Some(dir), Some(s)) = (&self.dir, &self.current) else { return };
        if !self.dirty {
            return;
        }
        if std::fs::create_dir_all(dir).is_ok() {
            if let Ok(text) = serde_json::to_vec_pretty(s) {
                let _ = std::fs::write(dir.join(format!("{}.json", s.id)), text);
            }
        }
        self.dirty = false;
        prune(dir);
        let dir = dir.clone();
        let sum = Summary::of(s);
        let life = self.life.get_or_insert_with(|| Lifetime::load(&dir));
        life.sessions.insert(sum.id.clone(), sum);
        life.save(&dir);
    }

    /// Every session's numbers (the current one up to now), oldest first.
    pub fn lifetime(&mut self) -> Vec<Summary> {
        let Some(dir) = self.dir.clone() else { return self.current.iter().map(Summary::of).collect() };
        let life = self.life.get_or_insert_with(|| Lifetime::load(&dir));
        let mut all = life.sessions.clone();
        if let Some(s) = &self.current {
            all.insert(s.id.clone(), Summary::of(s));
        }
        let mut v: Vec<Summary> = all.into_values().collect();
        v.sort_by_key(|s| s.started_ms);
        v
    }

    /// Clears the lifetime stats (the saved recaps stay). The current session starts them again.
    pub fn reset_lifetime(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        let life = Lifetime::default();
        life.save(&dir);
        self.life = Some(life);
    }

    fn finish(&mut self) {
        self.save();
        self.current = None;
        self.qt = None;
        self.in_hit = false;
        self.in_misl = false;
    }
}

fn prune(dir: &Path) {
    let mut files = list_files(dir);
    if files.len() > KEEP {
        files.sort();
        for f in &files[..files.len() - KEEP] {
            let _ = std::fs::remove_file(f);
        }
    }
}

fn list_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect())
        .unwrap_or_default()
}

/// Saved sessions, newest first.
pub fn list(dir: &Path) -> Vec<Session> {
    let mut out: Vec<Session> = list_files(dir).iter().filter_map(|p| serde_json::from_slice(&std::fs::read(p).ok()?).ok()).collect();
    out.sort_by(|a, b| b.started_ms.cmp(&a.started_ms));
    out
}

/// Ids are the start time in milliseconds: digits only, so they can't name another file.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

pub fn delete(dir: &Path, id: &str) -> bool {
    valid_id(id) && std::fs::remove_file(dir.join(format!("{id}.json"))).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{Journey, MockShip};

    #[test]
    fn a_mock_journey_makes_a_sensible_recap() {
        let dir = std::env::temp_dir().join(format!("scdash-recap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut r = Recorder::new(Some(dir.clone()));
        let j = Journey::new();
        let ship = MockShip::default();
        let t0 = Instant::now();
        let mut ms = 0.0;
        while ms < j.trip_ms() {
            r.absorb(&j.frame_at(ms, 0, &ship), t0 + Duration::from_millis(ms as u64));
            ms += 200.0;
        }
        r.save();
        let s = r.current.clone().unwrap();
        assert!(s.jumps.iter().any(|j| j.to == "Daymar" && j.distance_km > 0.0), "{:?}", s.jumps);
        assert!(s.places.contains(&"Kudre Ore".to_owned()), "{:?}", s.places);
        assert_eq!(s.hit_episodes, 1);
        assert!(s.lowest_hull.unwrap() < 0.8);
        assert_eq!(s.ships, vec!["Drake Cutlass Black".to_owned()]);
        assert!(s.contracts.len() == 1);
        assert!(s.seconds_quantum > 30.0);
        assert!(s.flight_km > 1.0 && s.quantum_km > 1000.0, "{} {}", s.flight_km, s.quantum_km);
        assert!(s.perf.samples > 100 && s.perf.fps_avg > 30.0, "{:?}", s.perf);
        assert!(summary_prompt(&s).contains("Daymar"));

        let saved = list(&dir);
        assert_eq!(saved.len(), 1);
        assert!(!delete(&dir, "../etc"));
        assert!(delete(&dir, &s.id));
        assert!(list(&dir).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn lifetime_stats_outlive_recaps() {
        let root = std::env::temp_dir().join(format!("scdash-life-{}-{}", std::process::id(), rand::random::<u32>()));
        let dir = root.join("sessions");
        let mut r = Recorder::new(Some(dir.clone()));
        r.current = Some(Session { id: "1000".into(), started_ms: 1000, ended_ms: 61_000, flight_km: 12.0, top_speed_ms: 220.4, contract_kills: 2, ..Default::default() });
        r.dirty = true;
        r.save();
        // Saving again updates the same entry instead of adding one.
        r.current.as_mut().unwrap().ended_ms = 121_000;
        r.dirty = true;
        r.save();
        assert!(delete(&dir, "1000"));
        let life = Lifetime::load(&dir);
        assert_eq!(life.sessions.len(), 1);
        let s = &life.sessions["1000"];
        assert_eq!((s.ended_ms, s.contract_kills, s.top_speed_ms), (121_000, 2, 220.0));
        r.reset_lifetime();
        assert!(Lifetime::load(&dir).sessions.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }
}
