//! Ship logbook and earnings: hours, jumps, deaths and aUEC for each ship and contract, added up
//! from the player's own telemetry and kept on this PC only (shiplog.json).
//!
//! The game reports the balance, not why it changed. Money is counted for a contract when it comes
//! in just as that contract finishes; everything else is "other income" (sales, trades, gifts).
//! The ship credited is the one flown now, or the last one flown in the past 30 minutes.

use std::{
    collections::BTreeMap,
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const GAP_MS: i64 = 30 * 60_000;
const SAVE_MS: i64 = 30_000;
/// A finished contract pays within this time.
const PAID_MS: i64 = 90_000;
const RECENT: usize = 200;
const BLOCKS: usize = 2000;
pub const ON_FOOT: &str = "On foot";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShipLine {
    /// Seconds sitting in this ship.
    pub seconds: f64,
    /// Seconds this ship is credited for (in it, or on foot after leaving it): for aUEC per hour.
    pub credited: f64,
    pub jumps: u32,
    pub quantum_km: f64,
    pub flight_km: f64,
    pub deaths: u32,
    pub downed: u32,
    pub top_speed: f64,
    pub earned: i64,
    pub spent: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ContractLine {
    /// Seconds this contract was the tracked one.
    pub seconds: f64,
    pub earned: i64,
    pub paid: u32,
}

/// One play session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Block {
    pub started_ms: i64,
    pub ended_ms: i64,
    pub seconds: f64,
    pub earned: i64,
    pub spent: i64,
    pub ships: BTreeMap<String, ShipLine>,
    pub contracts: BTreeMap<String, ContractLine>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Entry {
    pub at_ms: i64,
    pub amount: i64,
    pub ship: String,
    /// Empty = not from a contract, as far as the app can tell.
    pub contract: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub blocks: Vec<Block>,
    pub recent: Vec<Entry>,
}

#[derive(Default)]
pub struct Log {
    path: Option<PathBuf>,
    book: Book,
    last: Option<i64>,
    saved: i64,
    open: bool,
    player: String,
    balance: Option<i64>,
    ship: Option<(String, i64)>,
    /// Tracked contract: id, title, whether all its objectives are done.
    contract: Option<(String, String, bool)>,
    /// The contract that finished last, and when.
    finished: Option<(String, i64)>,
    in_quantum: bool,
    jump_m: f64,
    counter_deaths: bool,
}

fn n(f: &Value, p: &str) -> Option<f64> {
    f.pointer(p).and_then(Value::as_f64).filter(|v| v.is_finite())
}
fn s<'a>(f: &'a Value, p: &str) -> &'a str {
    f.pointer(p).and_then(Value::as_str).unwrap_or("")
}

impl Log {
    pub fn new(path: Option<PathBuf>) -> Self {
        let book = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, book, ..Default::default() }
    }

    fn credited(&self, now: i64) -> String {
        self.ship.as_ref().filter(|(_, t)| now - t <= GAP_MS).map(|(s, _)| s.clone()).unwrap_or_else(|| ON_FOOT.into())
    }

    /// Deaths from the SDK's counter (live game); from then on the frames' own events don't count.
    pub fn died(&mut self, times: u32, now: i64) {
        self.counter_deaths = true;
        if times > 0 && self.open {
            let ship = self.credit_death(now);
            if let Some(b) = self.book.blocks.last_mut() {
                b.ships.entry(ship).or_default().deaths += times;
            }
        }
    }

    /// A death belongs to a ship only when in it, or in it a few seconds ago (it blew up).
    fn credit_death(&self, now: i64) -> String {
        self.ship.as_ref().filter(|(_, t)| now - t <= 10_000).map(|(s, _)| s.clone()).unwrap_or_else(|| ON_FOOT.into())
    }

    /// `now` is the wall clock in ms.
    pub fn absorb(&mut self, f: &Value, now: i64) {
        // Menus and loading screens have no player: no time, and no balance to compare with.
        if f.get("actor").is_none() {
            return;
        }
        let gap = self.last.map_or(i64::MAX, |t| now - t);
        self.last = Some(now);
        if !self.open || !(-1_000..GAP_MS).contains(&gap) {
            self.save(now);
            self.book.blocks.push(Block { started_ms: now, ended_ms: now, ..Default::default() });
            if self.book.blocks.len() > BLOCKS {
                self.book.blocks.remove(0);
            }
            self.open = true;
            self.balance = None;
            self.ship = None;
            self.contract = None;
            self.finished = None;
            self.in_quantum = false;
        }
        let dt = if gap < GAP_MS { (gap.max(0) as f64 / 1000.0).min(5.0) } else { 0.0 };

        let player = s(f, "/actor/state/player_name");
        if !player.is_empty() && player != self.player {
            if !self.player.is_empty() {
                self.balance = None;
            }
            self.player = player.to_owned();
        }

        // ---- the ship
        let v = f.pointer("/vehicle/state");
        let name = v.map(|v| s(v, "/name")).filter(|n| !n.is_empty()).map(str::to_owned);
        if let Some(name) = &name {
            self.ship = Some((name.clone(), now));
        }
        let credited = self.credited(now);
        let death_ship = self.credit_death(now);

        // ---- the contract: details come once per change, the revision in every frame
        match f.pointer("/actor/state/tracked_contract") {
            Some(c) => {
                if let Some(d) = c.get("details") {
                    let (id, title) = (s(d, "/contract_id").to_owned(), s(d, "/title").to_owned());
                    let (done, total) = (n(d, "/objectives_completed").unwrap_or(0.0), n(d, "/objectives_total").unwrap_or(0.0));
                    let complete = total > 0.0 && done >= total;
                    if let Some((old_id, old, was)) = &self.contract {
                        // Finished, or replaced by another one after its last step.
                        if (complete && !was && *old == title && *old_id == id) || (*was && *old != title) {
                            self.finished = Some((old.clone(), now));
                        }
                    }
                    self.contract = (!title.is_empty()).then_some((id, title, complete));
                }
            }
            None => {
                // Gone: finished, or dropped. If money comes in now, it was finished.
                if let Some((_, title, _)) = self.contract.take() {
                    self.finished = Some((title, now));
                }
            }
        }

        // ---- money
        let mut change = 0;
        if let Some(b) = f.pointer("/actor/state/uec_balance").and_then(Value::as_i64).filter(|b| *b > 0) {
            // 0 also means "not loaded yet", so it is skipped.
            change = self.balance.map_or(0, |old| b - old);
            self.balance = Some(b);
        }
        let paid_by = self.finished.as_ref().filter(|(_, t)| change > 0 && now - t <= PAID_MS).map(|(c, _)| c.clone());

        let traveling = v.is_some_and(|v| s(v, "/quantum_travel/state") == "QUANTUM_TRAVEL_STATE_TRAVELING");
        let b = self.book.blocks.last_mut().expect("a block is open");
        b.ended_ms = now;
        b.seconds += dt;
        b.ships.entry(credited.clone()).or_default().credited += dt;
        if let (Some(name), Some(v)) = (&name, v) {
            let l = b.ships.entry(name.clone()).or_default();
            l.seconds += dt;
            if traveling {
                self.jump_m = self.jump_m.max(n(v, "/quantum_travel/remaining_distance_m").unwrap_or(0.0));
                if !self.in_quantum {
                    l.jumps += 1;
                }
            } else if let Some(speed) = n(v, "/flight/instruments/speed").filter(|x| (0.0..3000.0).contains(x)) {
                l.flight_km += speed * dt / 1000.0;
                // One odd reading right after a jump or a respawn is no record.
                if dt > 0.0 && !self.in_quantum {
                    l.top_speed = l.top_speed.max(speed.round());
                }
            }
        }
        if self.in_quantum && !traveling {
            b.ships.entry(credited.clone()).or_default().quantum_km += (self.jump_m / 1000.0).round();
            self.jump_m = 0.0;
        }
        self.in_quantum = traveling;
        for e in f.pointer("/events/events").and_then(Value::as_array).into_iter().flatten() {
            match s(e, "/type") {
                "GAME_EVENT_TYPE_ACTOR_DEAD" if !self.counter_deaths => b.ships.entry(death_ship.clone()).or_default().deaths += 1,
                "GAME_EVENT_TYPE_ACTOR_DOWNED" => b.ships.entry(death_ship.clone()).or_default().downed += 1,
                _ => {}
            }
        }
        if let Some((_, title, _)) = &self.contract {
            b.contracts.entry(title.clone()).or_default().seconds += dt;
        }
        if change != 0 {
            let l = b.ships.entry(credited.clone()).or_default();
            if change > 0 {
                b.earned += change;
                l.earned += change;
            } else {
                b.spent -= change;
                l.spent -= change;
            }
            if let Some(c) = &paid_by {
                let l = b.contracts.entry(c.clone()).or_default();
                l.earned += change;
                l.paid += 1;
                self.finished = None;
            }
            self.book.recent.push(Entry { at_ms: now, amount: change, ship: credited, contract: paid_by.unwrap_or_default() });
            let over = self.book.recent.len().saturating_sub(RECENT);
            self.book.recent.drain(..over);
        }
        if now - self.saved >= SAVE_MS {
            self.save(now);
        }
    }

    pub fn save(&mut self, now: i64) {
        self.saved = now;
        if !self.open {
            return;
        }
        let Some(p) = &self.path else { return };
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        // Written aside first, so a crash in the middle never loses the logbook.
        let tmp = p.with_extension("tmp");
        if let Ok(b) = serde_json::to_vec(&self.book) {
            let _ = std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, p));
        }
    }

    /// Everything, for the Stats page and the Dashboard, which add up the period the player picks.
    pub fn view(&self) -> Value {
        json!({ "blocks": self.book.blocks, "recent": self.book.recent, "live": self.open })
    }

    /// The current session only, for the small Dashboard panel.
    pub fn now(&self) -> Value {
        json!({ "blocks": self.book.blocks.last().filter(|_| self.open).into_iter().collect::<Vec<_>>(), "recent": self.book.recent.iter().rev().take(1).collect::<Vec<_>>(), "live": self.open })
    }

    pub fn reset(&mut self) {
        self.book = Book::default();
        if let Some(p) = &self.path {
            let _ = std::fs::remove_file(p);
        }
        self.open = false;
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(uec: i64, ship: Option<&str>, contract: Option<(&str, u32, u32)>) -> Value {
        let mut v = json!({ "actor": { "state": { "player_name": "P", "uec_balance": uec } } });
        if let Some(n) = ship {
            v["vehicle"] = json!({ "state": { "name": n, "flight": { "instruments": { "speed": 100.0 } } } });
        }
        if let Some((t, a, b)) = contract {
            v["actor"]["state"]["tracked_contract"] = json!({ "revision": 1, "details": { "contract_id": "c", "title": t, "objectives_completed": a, "objectives_total": b } });
        }
        v
    }

    #[test]
    fn money_goes_to_the_contract_and_the_ship() {
        let mut l = Log::new(None);
        let mut t = 0;
        let mut go = |l: &mut Log, v: Value, secs: i64| for _ in 0..secs { l.absorb(&v, t); t += 1000; };
        go(&mut l, f(0, None, None), 5); // not loaded yet
        go(&mut l, f(10_000, Some("Cutlass"), Some(("Haul", 0, 2))), 600);
        go(&mut l, f(10_000, None, Some(("Haul", 2, 2))), 5);
        go(&mut l, f(55_000, None, None), 100); // paid 45,000 on foot
        go(&mut l, f(54_000, None, None), 200); // bought something
        go(&mut l, f(60_000, Some("Cutlass"), None), 5); // sold something
        let b = &l.book.blocks[0];
        assert_eq!((l.book.blocks.len(), b.earned, b.spent), (1, 51_000, 1_000));
        assert_eq!((b.contracts["Haul"].earned, b.contracts["Haul"].paid), (45_000, 1));
        assert!((b.contracts["Haul"].seconds - 605.0).abs() < 2.0);
        let c = &b.ships["Cutlass"];
        assert_eq!((c.earned, c.spent), (51_000, 1_000));
        assert!((c.seconds - 605.0).abs() < 2.0 && (c.credited - 910.0).abs() < 2.0, "{c:?}");
        assert_eq!(l.book.recent.iter().map(|e| (e.amount, e.contract.as_str())).collect::<Vec<_>>(), [(45_000, "Haul"), (-1_000, ""), (6_000, "")]);
    }

    #[test]
    fn jumps_deaths_gaps_and_the_file() {
        let p = std::env::temp_dir().join(format!("scdash-log-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let mut l = Log::new(Some(p.clone()));
        let mut q = f(1000, Some("Titan"), None);
        q["vehicle"]["state"]["quantum_travel"] = json!({ "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "remaining_distance_m": 5.0e9 });
        for i in 0..10 {
            l.absorb(&q, i * 1000);
        }
        l.absorb(&f(1000, Some("Titan"), None), 10_000);
        let mut dead = f(1000, None, None);
        dead["events"] = json!({ "events": [{ "type": "GAME_EVENT_TYPE_ACTOR_DEAD" }] });
        l.absorb(&dead, 12_000);
        // Dying on foot much later isn't the ship's.
        l.absorb(&dead, 60_000);
        // The live game's counter takes over from the events: never both.
        l.died(0, 61_000);
        l.absorb(&dead, 62_000);
        l.died(1, 62_000);
        {
            let b = &l.book.blocks[0];
            assert_eq!((b.ships["Titan"].jumps, b.ships["Titan"].quantum_km, b.ships["Titan"].deaths), (1, 5_000_000.0, 1));
            assert_eq!(b.ships[ON_FOOT].deaths, 2);
        }
        // An hour later: a new session, and what changed in between isn't income.
        l.absorb(&f(900_000, None, None), 3_700_000);
        assert_eq!((l.book.blocks.len(), l.book.blocks[1].earned), (2, 0));
        l.save(0);
        let l = Log::new(Some(p.clone()));
        assert_eq!(l.view()["blocks"].as_array().unwrap().len(), 2);
        let _ = std::fs::remove_file(&p);
    }
}
