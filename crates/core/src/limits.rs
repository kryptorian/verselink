//! When an alert speaks: the values it reacts to, how long, and how often. The player can change
//! each one on the Copilot page. Only the changed ones are saved.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub struct Limit {
    pub id: &'static str,
    /// The alert switch it belongs to (a field of AlertSettings).
    pub group: &'static str,
    /// The words before the number, and after it.
    pub label: &'static str,
    pub unit: &'static str,
    pub standard: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

const fn l(id: &'static str, group: &'static str, label: &'static str, unit: &'static str, standard: f64, (min, max, step): (f64, f64, f64)) -> Limit {
    Limit { id, group, label, unit, standard, min, max, step }
}

const PERCENT: (f64, f64, f64) = (1.0, 95.0, 1.0);

pub const LIMITS: &[Limit] = &[
    l("hit_calm", "combat", "A new hit is news again after a calm of", "seconds", 45.0, (5.0, 900.0, 5.0)),
    l("missile_gap", "combat", "Missile warning at most once every", "seconds", 15.0, (0.0, 300.0, 5.0)),
    l("health_low", "vitals", "Health critical under", "%", 30.0, PERCENT),
    l("oxygen_low", "vitals", "Oxygen low under", "%", 30.0, PERCENT),
    l("food_low", "vitals", "Food low under", "%", 15.0, PERCENT),
    l("water_low", "vitals", "Water low under", "%", 15.0, PERCENT),
    l("heal_under", "vitals", "\"Heal yourself\" when health is under", "%", 85.0, PERCENT),
    l("heal_after", "vitals", "and hasn't dropped for", "seconds", 12.0, (2.0, 120.0, 1.0)),
    l("helmet_gap", "helmet", "Helmet reminder at most once every", "seconds", 30.0, (10.0, 900.0, 5.0)),
    l("air_cold", "air", "Warn of cold under", "°C", -10.0, (-200.0, 20.0, 1.0)),
    l("air_hot", "air", "Warn of heat over", "°C", 45.0, (20.0, 300.0, 1.0)),
    l("fuel_low", "preflight", "Fuel isn't right under", "%", 25.0, PERCENT),
    l("hull_takeoff", "preflight", "Hull isn't right under", "%", 70.0, PERCENT),
    l("supplies_low", "preflight", "Food and water aren't right under", "%", 25.0, PERCENT),
    l("gear_speed", "preflight", "Landing gear still down over", "m/s", 150.0, (10.0, 1500.0, 10.0)),
    l("repair_under", "service", "Repair when the hull is under", "%", 85.0, PERCENT),
    l("restock_under", "service", "Restock decoys and noise under this share of the most seen on this ship", "%", 50.0, PERCENT),
    l("service_gap", "service", "at most once every", "minutes", 5.0, (0.0, 240.0, 1.0)),
    l("g", "gforce", "Blackout warning at", "G", 9.0, (2.0, 30.0, 0.5)),
    l("g_hold", "gforce", "held for", "seconds", 3.0, (0.0, 30.0, 0.5)),
    l("g_gap", "gforce", "at most once every", "minutes", 2.0, (0.0, 60.0, 0.5)),
    l("hull_low", "ship", "Hull low under", "%", 50.0, PERCENT),
    l("hull_critical", "ship", "Hull critical under", "%", 25.0, PERCENT),
    l("shield_low", "shieldAlerts", "One shield side low under", "%", 25.0, PERCENT),
    l("shields_low", "shieldAlerts", "All shields together low under", "%", 40.0, PERCENT),
    l("shield_back", "shieldAlerts", "\"Back up\" when every side is over", "%", 75.0, PERCENT),
    l("shield_gap", "shieldAlerts", "Wait between two \"low\" warnings", "seconds", 8.0, (0.0, 300.0, 1.0)),
    l("quantum_soon", "quantum", "Tell me before arrival (0 = never)", "seconds", 30.0, (0.0, 600.0, 5.0)),
    l("jump_gap", "jumpHeight", "At most once every", "minutes", 1.0, (0.0, 60.0, 0.5)),
    l("cut_notice", "approach", "\"Nearing\" this long before", "seconds", 12.0, (5.0, 120.0, 1.0)),
    l("cut_lead", "approach", "\"Cut engines now\" ahead of the marker by", "seconds", 2.0, (0.0, 60.0, 0.5)),
    l("cut_miss", "approach", "In quantum, only when the jump passes within", "km", 20_000.0, (100.0, 10_000_000.0, 100.0)),
    l("lag_hold", "lag", "Speak when the lag has lasted", "minutes", 5.0, (0.0, 60.0, 0.5)),
    l("lag_again", "lag", "While it goes on, say it again every (0 = only once)", "minutes", 15.0, (0.0, 240.0, 1.0)),
    l("server_fps", "lag", "The server is slow under (30 is normal)", "updates a second", 10.0, (1.0, 29.0, 1.0)),
    l("ping", "lag", "The connection is slow over a ping of", "ms", 220.0, (40.0, 2000.0, 10.0)),
    l("packet_loss", "lag", "or a packet loss over", "%", 3.0, (0.5, 50.0, 0.5)),
    l("objectives", "cheers", "Sum up finished objectives after every (1 = each one)", "objectives", 3.0, (1.0, 50.0, 1.0)),
    l("objectives_time", "cheers", "or when this much time has passed (0 = never)", "minutes", 0.0, (0.0, 600.0, 5.0)),
    l("contracts", "cheers", "Report finished contracts after every (1 = each one)", "contracts", 1.0, (1.0, 50.0, 1.0)),
    l("kills", "cheers", "Cheer after every (1 = each one)", "kills", 1.0, (1.0, 50.0, 1.0)),
    l("kill_praise", "killWords", "Praise after every (1 = each one)", "kills", 1.0, (1.0, 50.0, 1.0)),
    l("kill_gap", "killWords", "Two kills are at least this far apart", "seconds", 3.0, (0.5, 30.0, 0.5)),
    l("kill_chain", "killWords", "In a row when the next one comes within", "seconds", 90.0, (5.0, 900.0, 5.0)),
    l("clip_offer", "killWords", "Offer to save a clip after every (0 = never)", "kills", 3.0, (0.0, 50.0, 1.0)),
    l("payment", "cheers", "Payments from", "aUEC", 500.0, (1.0, 10_000_000.0, 1.0)),
];

fn find(id: &str) -> Option<&'static Limit> {
    LIMITS.iter().find(|x| x.id == id)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Limits(pub BTreeMap<String, f64>);

impl Limits {
    pub fn get(&self, id: &str) -> f64 {
        let l = find(id).unwrap_or_else(|| panic!("no limit {id}"));
        self.0.get(id).copied().filter(|v| v.is_finite()).unwrap_or(l.standard).clamp(l.min, l.max)
    }
    /// A percentage as a share of 1.
    pub fn share(&self, id: &str) -> f64 {
        self.get(id) / 100.0
    }
    pub fn count(&self, id: &str) -> u32 {
        self.get(id).round() as u32
    }
    /// Seconds or minutes, in milliseconds.
    pub fn ms(&self, id: &str) -> i64 {
        let unit = if find(id).is_some_and(|l| l.unit == "minutes") { 60_000.0 } else { 1000.0 };
        (self.get(id) * unit) as i64
    }
    pub fn time(&self, id: &str) -> std::time::Duration {
        std::time::Duration::from_millis(self.ms(id).max(0) as u64)
    }

    /// What may be saved: known ones inside their range, and nothing that equals the standard.
    pub fn cleaned(&self) -> Result<Limits, String> {
        let mut out = BTreeMap::new();
        for (id, v) in &self.0 {
            let Some(l) = find(id) else { continue };
            if !(l.min..=l.max).contains(v) {
                return Err(format!("{}: {} to {} {}.", l.label, l.min, l.max, l.unit));
            }
            if *v != l.standard {
                out.insert(id.clone(), *v);
            }
        }
        Ok(Limits(out))
    }
}

/// The list the Copilot page edits.
pub fn catalog() -> Value {
    LIMITS.iter().map(|l| json!({ "id": l.id, "group": l.group, "label": l.label, "unit": l.unit, "standard": l.standard, "min": l.min, "max": l.max, "step": l.step })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standards_fit_and_only_changes_are_saved() {
        for l in LIMITS {
            assert!((l.min..=l.max).contains(&l.standard), "{}", l.id);
            assert_eq!(LIMITS.iter().filter(|x| x.id == l.id).count(), 1, "{}", l.id);
        }
        let set = |v: &[(&str, f64)]| Limits(v.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect());
        let c = set(&[("g", 11.0), ("g_hold", 3.0), ("made_up", 1.0)]).cleaned().unwrap();
        assert_eq!(c, set(&[("g", 11.0)]));
        assert_eq!((c.get("g"), c.get("g_hold"), c.ms("lag_hold"), c.ms("g_hold"), c.share("hull_low")), (11.0, 3.0, 300_000, 3_000, 0.5));
        assert!(set(&[("g", 99.0)]).cleaned().unwrap_err().contains("2 to 30 G"));
    }
}
