//! What happened where: missions and objectives finished, attacks and deaths, each kept with the place the
//! game names, the quantum destination you came to, or your last position. The map shows them at your spots.
//! Kept in deeds.json beside the spots; it comes from telemetry, so it never goes into anything shared.
use super::*;
use crate::copilot::kill_counter;

/// The newest are kept.
const DEEDS: usize = 3_000;
/// Flown further than this you are no longer at that place.
const STAY_M: f64 = 50_000.0;
/// A position typed this soon after still says where it was.
const LATE_MS: i64 = 30 * 60 * 1000;
/// A finished mission pays within this time.
const PAID_MS: i64 = 15_000;
/// One attack, until it has been quiet this long.
const CALM_MS: i64 = 60_000;
/// How far around a spot things count for it: on a planet, and in space.
const NEAR_GROUND_M: f64 = 5_000.0;
const NEAR_SPACE_M: f64 = 100_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum What {
    Mission,
    Objective,
    /// Counted by an objective like "Eliminate hostiles 3/5": the game has no other count.
    Kill,
    Attack,
    Downed,
    Death,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Deed {
    t: i64,
    what: What,
    /// The place's name, if the game gives one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    place: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    system: String,
    /// The planet or space of `pos`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pos: Option<Pos>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    mission: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    text: String,
    /// How many at once.
    #[serde(default = "one")]
    n: u32,
    /// Metres flown when it happened, for a position that comes later.
    #[serde(skip)]
    flown: f64,
}

fn one() -> u32 {
    1
}

struct Tracked {
    id: String,
    title: String,
    done: u64,
    complete: bool,
    objective: String,
}

#[derive(Default)]
pub(super) struct Deeds {
    list: Vec<Deed>,
    last_ms: i64,
    /// Metres flown since the start; a quantum jump counts as very many.
    flown: f64,
    /// The quantum destination you came to, and `flown` then.
    came_to: Option<(String, f64)>,
    /// The last position seen here, and `flown` then.
    fix: (i64, f64),
    mission: Option<Tracked>,
    /// A mission that went away: finished if money comes in now.
    gone: Option<Deed>,
    balance: Option<i64>,
    hit_ms: Option<i64>,
    hp: Vec<(i64, f64)>,
}

impl Nav {
    /// The tracked mission: its title and what to do now.
    pub(super) fn tracked(&self) -> Option<(&str, &str)> {
        self.deeds.mission.as_ref().map(|m| (m.title.as_str(), m.objective.as_str()))
    }

    /// Something a mission counted. Without a name from the game, the objective's own text says where.
    fn mission_deed(&mut self, what: What, objective: &str, frame: &Value, now_ms: i64) -> Deed {
        let mut d = self.deed(what, Some(frame), now_ms);
        if d.place.is_empty() {
            if let Some(p) = self.place_in(objective, "") {
                self.mission_took_you(&p, now_ms);
                d.place = p;
            }
        }
        d
    }

    fn deeds_path(&self) -> Option<PathBuf> {
        self.path.as_ref().map(|p| p.with_file_name("deeds.json"))
    }

    pub(super) fn load_deeds(&mut self) {
        self.deeds.list = self.deeds_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // They have a place already, or never will.
        self.deeds.list.iter_mut().for_each(|d| d.flown = f64::NEG_INFINITY);
    }

    fn store_deeds(&self) {
        if let (Some(p), Ok(b)) = (self.deeds_path(), serde_json::to_vec(&self.deeds.list)) {
            let _ = std::fs::write(p, b);
        }
    }

    /// Something that happens now, where you are as far as the app knows.
    fn deed(&self, what: What, frame: Option<&Value>, now_ms: i64) -> Deed {
        let d = &self.deeds;
        let named = self.place_here(frame).or_else(|| d.came_to.as_ref().filter(|(_, at)| d.flown - at < STAY_M).map(|(n, _)| n.clone()));
        let (body, pos) = match (self.over_now(now_ms), self.fixes.last()) {
            (Some(over), _) => over,
            (None, Some(f)) if d.fix.0 == f.at_ms && d.flown - d.fix.1 < STAY_M => (f.body_key().to_owned(), Some(self.moved_with(f, now_ms))),
            _ => Default::default(),
        };
        let system = frame.and_then(|f| f.pointer("/actor/state/location/hierarchy/0/display_name")).and_then(Value::as_str).map(|s| system_name(s).to_owned()).unwrap_or_default();
        Deed { t: now_ms, what, place: named.unwrap_or_default(), system, body, pos, mission: String::new(), text: String::new(), n: 1, flown: d.flown }
    }

    /// Your last position as it is now: the ground it was taken on has turned since.
    fn moved_with(&self, f: &Fix, now_ms: i64) -> Pos {
        if body_local(f.pos) || is_space(f.body_key()) {
            return f.pos;
        }
        match self.spin_for(f.pos, f.body_key()) {
            Some(s) => s.to_system(s.to_body(f.pos, f.at_ms), now_ms),
            None => f.pos,
        }
    }

    fn remember_deed(&mut self, d: Deed) {
        self.deeds.list.push(d);
        let over = self.deeds.list.len().saturating_sub(DEEDS);
        self.deeds.list.drain(..over);
        self.store_deeds();
    }

    /// You died that many times (the game's own counter).
    pub fn died(&mut self, times: u32, now_ms: i64) {
        let d = Deed { n: times, ..self.deed(What::Death, None, now_ms) };
        self.remember_deed(d);
        // You wake up somewhere else.
        self.deeds.flown += 1e12;
        self.deeds.hp.clear();
        self.galaxy_lost();
    }

    /// Call with every frame of the real game, after `explore_step`. True: something new to show.
    pub fn witness(&mut self, frame: &Value, now_ms: i64) -> bool {
        let jumped = self.galaxy_step(frame, now_ms);
        // Menus and loading screens have no player.
        if frame.get("actor").is_none() {
            self.deeds.balance = None;
            return false;
        }
        let ship = frame.pointer("/vehicle/state");
        let gap = now_ms - std::mem::replace(&mut self.deeds.last_ms, now_ms);
        let v = ship.and_then(|s| s.pointer("/flight/instruments/speed")).and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
        self.deeds.flown += v * gap.clamp(0, 2_000) as f64 / 1000.0;
        if self.jumping() {
            self.deeds.flown += 1e12;
        }
        if let Some(name) = self.arrived_at(now_ms) {
            self.deeds.came_to = Some((name, self.deeds.flown));
        }
        let mut new = self.place_late(now_ms) | jumped;

        let mut found = self.mission_step(frame, now_ms);
        // ---- attacked: the ship's own light; on foot the game has none, so health lost at once
        let mut hit = ship.and_then(|s| s.pointer("/annunciators/hit")).and_then(Value::as_str).is_some_and(|h| h.contains("MINOR") || h.contains("MAJOR"));
        let health = |k: &str| frame.pointer(&format!("/actor/vitals/health{k}")).and_then(Value::as_f64);
        let hp = health("").or_else(|| Some(health("/current")? / health("/max").filter(|m| *m > 0.0)?));
        match hp.filter(|h| *h > 0.0 && ship.is_none()) {
            Some(h) => {
                self.deeds.hp.retain(|(t, _)| now_ms - t <= 1_000);
                let top = self.deeds.hp.iter().map(|x| x.1).fold(h, f64::max);
                self.deeds.hp.push((now_ms, h));
                hit |= top - h >= 0.04;
            }
            None => self.deeds.hp.clear(),
        }
        if hit && self.deeds.hit_ms.replace(now_ms).is_none_or(|t| now_ms - t >= CALM_MS) {
            found.push(self.deed(What::Attack, Some(frame), now_ms));
        }
        for e in frame.pointer("/events/events").and_then(Value::as_array).into_iter().flatten() {
            if e["type"] == "GAME_EVENT_TYPE_ACTOR_DOWNED" {
                found.push(self.deed(What::Downed, Some(frame), now_ms));
            }
        }
        new |= !found.is_empty();
        for d in found {
            self.remember_deed(d);
        }
        new
    }

    /// The tracked mission: objectives done, and the mission itself.
    fn mission_step(&mut self, frame: &Value, now_ms: i64) -> Vec<Deed> {
        let mut out = Vec::new();
        let was = self.deeds.mission.take();
        let left = |n: &Self, m: Tracked| (!m.complete).then(|| {
            let mut d = n.deed(What::Mission, Some(frame), now_ms);
            if d.place.is_empty() {
                d.place = n.place_in(&m.objective, "").unwrap_or_default();
            }
            Deed { mission: m.title, ..d }
        });
        match frame.pointer("/actor/state/tracked_contract") {
            None => {
                if let Some(m) = was {
                    self.deeds.gone = left(self, m).or(self.deeds.gone.take());
                }
            }
            // Its details come only when they change.
            Some(c) => match c.get("details") {
                None => self.deeds.mission = was,
                Some(d) => {
                    let text = |p: &str| d.pointer(p).and_then(Value::as_str).unwrap_or("").to_owned();
                    let count = |k: &str| d[k].as_u64().unwrap_or(0);
                    let (done, total) = (count("objectives_completed"), count("objectives_total"));
                    let mut m = Tracked { id: text("/contract_id"), title: text("/title"), done, complete: total > 0 && done >= total, objective: text("/current_objective/text") };
                    match was {
                        Some(w) if w.title == m.title && w.id == m.id => {
                            let (old, now) = (kill_counter(&w.objective), kill_counter(&m.objective));
                            let kills = match (&old, &now) {
                                (Some(a), Some(b)) if a.0 == b.0 => b.1.saturating_sub(a.1),
                                // The last one: the objective is done and the next one shows.
                                (Some(a), _) if m.done > w.done => a.2.saturating_sub(a.1),
                                _ => 0,
                            };
                            if kills > 0 {
                                out.push(Deed { mission: m.title.clone(), n: kills, ..self.mission_deed(What::Kill, &w.objective, frame, now_ms) });
                            }
                            if m.done > w.done {
                                out.push(Deed { mission: m.title.clone(), text: w.objective.clone(), n: (m.done - w.done) as u32, ..self.mission_deed(What::Objective, &w.objective, frame, now_ms) });
                            }
                            if m.complete && !w.complete {
                                out.push(Deed { mission: m.title.clone(), ..self.mission_deed(What::Mission, &w.objective, frame, now_ms) });
                            }
                            // Told once, also if one more objective shows up at the end.
                            m.complete |= w.complete;
                        }
                        Some(w) => self.deeds.gone = left(self, w).or(self.deeds.gone.take()),
                        None => {}
                    }
                    self.deeds.mission = (!m.title.is_empty()).then_some(m);
                }
            },
        }
        // 0 also means "not loaded yet".
        if let Some(b) = frame.pointer("/actor/state/uec_balance").and_then(Value::as_i64).filter(|b| *b > 0) {
            if self.deeds.balance.replace(b).is_some_and(|old| b > old) {
                out.extend(self.deeds.gone.take().filter(|g| now_ms - g.t <= PAID_MS));
            }
        }
        out
    }

    /// A new position also says where the things just before it happened.
    fn place_late(&mut self, now_ms: i64) -> bool {
        let Some(f) = self.fixes.last().filter(|f| f.at_ms != self.deeds.fix.0).cloned() else { return false };
        let flown = self.deeds.flown;
        self.deeds.fix = (f.at_ms, flown);
        let mut new = false;
        for d in self.deeds.list.iter_mut().rev().take_while(|d| now_ms - d.t <= LATE_MS) {
            if d.pos.is_none() && flown - d.flown < STAY_M {
                // As if it was taken then: on a planet this counts with its time.
                (d.body, d.pos, d.t) = (f.body_key().to_owned(), Some(f.pos), f.at_ms);
                new = true;
            }
        }
        if new {
            self.store_deeds();
        }
        new
    }

    /// Whether this happened at that spot: by the place's name, or close enough.
    fn deed_at(&self, d: &Deed, b: &Bookmark, at: Option<Pos>, spot: Option<Pos>) -> bool {
        if !d.place.is_empty() && b.is_named(&d.place) && (d.system.is_empty() || b.system().is_empty() || d.system == b.system()) {
            return true;
        }
        let (Some(a), Some(s)) = (at, spot) else { return false };
        let reach = match b.kind.as_str() {
            "asteroids" | "nebula" if b.area > 0.0 => b.area,
            "asteroids" => 1e6,
            "nebula" => 1e7,
            _ if is_space(&d.body) => NEAR_SPACE_M,
            _ => NEAR_GROUND_M,
        };
        d.body == b.body_key() && a.sub(s).len() < reach
    }

    fn deed_pos(&self, d: &Deed) -> Option<Pos> {
        d.pos.and_then(|p| self.shown(At { pos: p, t: d.t, body: &d.body, system: &d.system }))
    }

    /// For the map, spot by spot: { missions: [[title, times]], objectives, last, kills, attacks, attack_ms, downed,
    /// deaths, death_ms }, or null where nothing happened.
    pub(super) fn deeds_view(&self) -> Vec<Value> {
        let all: Vec<(&Deed, Option<Pos>)> = self.deeds.list.iter().map(|d| (d, self.deed_pos(d))).collect();
        self.saved.bookmarks.iter().map(|b| {
            let spot = self.shown(b.at());
            let here: Vec<&Deed> = all.iter().filter(|(d, at)| self.deed_at(d, b, *at, spot)).map(|(d, _)| *d).collect();
            if here.is_empty() {
                return Value::Null;
            }
            let of = |w: What| here.iter().filter(move |d| d.what == w);
            let count = |w: What| of(w).map(|d| d.n).sum::<u32>();
            let last = |w: What| of(w).map(|d| d.t).max();
            // The newest first.
            let mut missions: Vec<(&str, u32)> = Vec::new();
            for d in of(What::Mission).rev() {
                match missions.iter_mut().find(|m| m.0 == d.mission) {
                    Some(m) => m.1 += d.n,
                    None => missions.push((&d.mission, d.n)),
                }
            }
            json!({
                "missions": missions, "objectives": count(What::Objective), "last": of(What::Objective).rev().map(|d| if d.text.is_empty() { &d.mission } else { &d.text }).next(),
                "kills": count(What::Kill), "attacks": count(What::Attack), "attack_ms": last(What::Attack), "downed": count(What::Downed), "deaths": count(What::Death), "death_ms": last(What::Death),
            })
        }).collect()
    }

    /// Forgets what happened at this spot.
    pub fn forget_deeds(&mut self, id: u64) -> Result<(), String> {
        let b = self.saved.bookmarks.iter().find(|b| b.id == id).cloned().ok_or("That spot is gone.")?;
        let spot = self.shown(b.at());
        let keep: Vec<Deed> = self.deeds.list.iter().filter(|d| !self.deed_at(d, &b, self.deed_pos(d), spot)).cloned().collect();
        self.deeds.list = keep;
        self.store_deeds();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_798_000_000_000;
    fn frame(done: u32, balance: i64, extra: Value) -> Value {
        let mut f = json!({
            "actor": { "state": { "uec_balance": balance, "location": { "hierarchy": [{ "display_name": "Pyro", "id": "PyroSolarSystem" }] },
                "tracked_contract": { "details": { "contract_id": "c", "title": "Clear the wreck", "objectives_completed": done, "objectives_total": 2, "current_objective": { "text": format!("Step {done}") } } } } },
            "vehicle": { "state": { "name": "Cutlass Black", "annunciators": { "hit": "OFF" }, "flight": { "instruments": { "speed": 10.0 } } } }
        });
        for (k, v) in extra.as_object().into_iter().flatten() {
            *f.pointer_mut(k).unwrap() = v.clone();
        }
        f
    }
    fn spot(n: &mut Nav, id: u64, name: &str, x: f64) {
        n.saved.bookmarks.push(Bookmark { id, name: name.into(), pos: Pos { x, y: 0.0, z: 0.0 }, place: String::new(), surface: false, saved_ms: T, kind: "wreck".into(), ore: String::new(), body: "Space (Pyro)".into(), path: vec!["Pyro".into()], qt: None, note: String::new(), shot: String::new(), found: String::new(), near: false, area: 0.0, pin: false, look: Default::default(), flown: false, by: String::new(), also: Vec::new(), blocks: Vec::new() });
    }
    fn fix(n: &mut Nav, x: f64, t: i64) {
        n.fixes = vec![Fix { pos: Pos { x, y: 0.0, z: 0.0 }, at_ms: t, place: String::new(), surface: false, body: "Space (Pyro)".into(), path: vec!["Pyro".into()], heading: None }];
    }

    #[test]
    fn missions_attacks_and_deaths_stay_at_their_place() {
        let mut n = Nav::load(None);
        spot(&mut n, 1, "Old wreck", 5e9);
        spot(&mut n, 2, "Far away", 6e9);
        fix(&mut n, 5e9 + 2e4, T);
        assert!(!n.witness(&frame(0, 100, json!({})), T + 1_000));
        assert!(n.witness(&frame(1, 100, json!({})), T + 2_000));
        // Hit for a while: one attack.
        for i in 0..5 {
            assert_eq!(n.witness(&frame(1, 100, json!({ "/vehicle/state/annunciators/hit": "ANNUNCIATOR_STATE_MAJOR" })), T + 3_000 + i * 1_000), i == 0);
        }
        assert!(n.witness(&frame(2, 100, json!({})), T + 9_000));
        // The same mission going away afterwards isn't a second one.
        let mut none = frame(2, 5_000, json!({}));
        none["actor"]["state"].as_object_mut().unwrap().remove("tracked_contract");
        assert!(!n.witness(&none, T + 10_000));
        n.died(1, T + 11_000);
        let v = n.deeds_view();
        assert_eq!(v[1], Value::Null);
        assert_eq!((v[0]["missions"].clone(), v[0]["objectives"].clone(), v[0]["last"].clone()), (json!([["Clear the wreck", 1]]), json!(2), json!("Step 1")));
        assert_eq!((v[0]["attacks"].clone(), v[0]["deaths"].clone(), v[0]["death_ms"].clone()), (json!(1), json!(1), json!(T + 11_000)));
        // Awake somewhere else: that no longer counts there.
        n.witness(&frame(1, 100, json!({ "/vehicle/state/annunciators/hit": "ANNUNCIATOR_STATE_MAJOR" })), T + 200_000);
        assert_eq!(n.deeds_view()[0]["attacks"], 1);
        n.forget_deeds(1).unwrap();
        assert_eq!(n.deeds_view()[0], Value::Null);
    }

    #[test]
    fn a_mission_that_vanishes_counts_only_with_its_pay_and_a_later_position_places_it() {
        let mut n = Nav::load(None);
        spot(&mut n, 1, "Old wreck", 5e9);
        let mut none = frame(1, 100, json!({}));
        none["actor"]["state"].as_object_mut().unwrap().remove("tracked_contract");
        n.witness(&frame(1, 100, json!({})), T);
        // Dropped: nothing comes in.
        assert!(!n.witness(&none, T + 1_000));
        n.witness(&frame(1, 100, json!({})), T + 60_000);
        assert!(!n.witness(&none, T + 61_000));
        none["actor"]["state"]["uec_balance"] = json!(9_000);
        assert!(n.witness(&none, T + 62_000));
        assert_eq!(n.deeds_view()[0], Value::Null);
        fix(&mut n, 5e9, T + 90_000);
        assert!(n.witness(&none, T + 91_000));
        assert_eq!(n.deeds_view()[0]["missions"], json!([["Clear the wreck", 1]]));
    }

    #[test]
    fn kills_as_far_as_an_objective_counts_them() {
        let mut n = Nav::load(None);
        spot(&mut n, 1, "Old wreck", 5e9);
        fix(&mut n, 5e9, T);
        let step = |done: u32, text: &str| frame(done, 100, json!({ "/actor/state/tracked_contract/details/current_objective/text": text }));
        for (i, f) in [step(0, "Eliminate 1/4 hostiles"), step(0, "Eliminate 3/4 hostiles"), step(1, "Leave the area")].iter().enumerate() {
            n.witness(f, T + 1_000 + i as i64);
        }
        assert_eq!((n.deeds_view()[0]["kills"].clone(), n.deeds_view()[0]["objectives"].clone()), (json!(3), json!(1)));
    }

    #[test]
    fn by_the_name_of_the_place_too() {
        let mut n = Nav::load(None);
        spot(&mut n, 1, "Ruin Station", 5e9);
        let mut f = frame(0, 100, json!({}));
        f["actor"]["state"]["location"]["hierarchy"].as_array_mut().unwrap().push(json!({ "display_name": "Ruin Station", "id": "x_station" }));
        n.witness(&f, T);
        f["vehicle"]["state"]["annunciators"]["hit"] = json!("ANNUNCIATOR_STATE_MINOR");
        assert!(n.witness(&f, T + 1_000));
        assert_eq!(n.deeds_view()[0]["attacks"], 1);
    }
}
