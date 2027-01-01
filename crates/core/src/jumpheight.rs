//! "High enough to jump": said once when you climb past the height the quantum drive needs over a planet or moon.
//! Whether another planet or moon stands in the way of a jump, the game doesn't say, so this is only about height.

use serde_json::Value;

use crate::{approach::Line, limits::Limits};

/// Said again only after you were this much lower, so flying around at that height stays quiet.
const LOWER: f64 = 0.8;

#[derive(Default)]
pub struct JumpHeight {
    /// The planet or moon you were low over since the last time.
    low: Option<String>,
    said: Option<i64>,
}

impl JumpHeight {
    /// `body`: the planet or moon you're at; `need`: the height over sea level its quantum drive needs, when known.
    pub fn step(&mut self, f: &Value, body: &str, need: Option<f64>, now_ms: i64, limits: &Limits) -> Option<Line> {
        let ship = f.pointer("/vehicle/state");
        let state = ship.and_then(|s| s.pointer("/quantum_travel/state")).and_then(Value::as_str);
        let alt = ship.and_then(|s| s.pointer("/flight/instruments/altitude")).and_then(Value::as_f64);
        let (Some(state), Some(alt), Some(need), false) = (state, alt, need, body.is_empty()) else {
            self.low = None;
            return None;
        };
        if state == "QUANTUM_TRAVEL_STATE_TRAVELING" {
            self.low = None;
            return None;
        }
        if alt < need * LOWER {
            self.low = Some(body.to_owned());
        }
        if alt < need || self.low.as_deref() != Some(body) {
            return None;
        }
        self.low = None;
        if self.said.is_some_and(|t| now_ms - t < limits.ms("jump_gap")) {
            return None;
        }
        self.said = Some(now_ms);
        let drive = if state == "QUANTUM_TRAVEL_STATE_OFF" { "The quantum drive is off." } else { "" };
        Some(("jump_height", vec![("drive", drive.to_owned())]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn speaks_once_per_climb() {
        let (mut j, lim) = (JumpHeight::default(), Limits::default());
        let mut at = |alt: f64, state: &str, s: i64| {
            let f = json!({ "vehicle": { "state": { "flight": { "instruments": { "altitude": alt } }, "quantum_travel": { "state": format!("QUANTUM_TRAVEL_STATE_{state}") } } } });
            j.step(&f, "Nyx I", Some(8_900.0), s * 1000, &lim).map(|l| l.1[0].1.clone())
        };
        assert_eq!(at(2_000.0, "IDLE", 0), None);
        assert_eq!(at(8_890.0, "IDLE", 60), None);
        assert_eq!(at(8_905.0, "IDLE", 61), Some(String::new()));
        assert_eq!(at(8_500.0, "IDLE", 70), None);
        assert_eq!(at(9_500.0, "IDLE", 300), None, "only a bit lower in between");
        assert_eq!(at(1_000.0, "IDLE", 400), None);
        assert_eq!(at(9_000.0, "OFF", 500), Some("The quantum drive is off.".into()));
        assert_eq!(at(1_000.0, "IDLE", 510), None);
        assert_eq!(at(9_000.0, "IDLE", 520), None, "too soon after the last time");
        // Down from space or out of a jump: you know that you're high.
        at(1_000.0, "IDLE", 900);
        at(9_100.0, "TRAVELING", 1_000);
        assert_eq!(at(50_000.0, "IDLE", 1_001), None);
    }

    #[test]
    fn quiet_without_a_drive_or_a_known_height() {
        let (mut j, lim) = (JumpHeight::default(), Limits::default());
        for alt in [100.0, 20_000.0] {
            let f = json!({ "vehicle": { "state": { "flight": { "instruments": { "altitude": alt } } } } });
            assert!(j.step(&f, "Nyx I", Some(8_900.0), 0, &lim).is_none());
            let f = json!({ "vehicle": { "state": { "flight": { "instruments": { "altitude": alt } }, "quantum_travel": { "state": "QUANTUM_TRAVEL_STATE_IDLE" } } } });
            assert!(j.step(&f, "Nyx II", None, 0, &lim).is_none());
        }
    }
}
