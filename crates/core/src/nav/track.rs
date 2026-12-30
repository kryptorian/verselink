//! Where you went: every position you took with `/showlocation`, kept on this PC (track.json), shown
//! per play session together with the recap's places and quantum jumps. Never shared or sent.
use super::*;

/// Positions kept; the oldest go first.
const KEEP: usize = 3000;
/// The recent way on the map: this far back, at most this many fixes.
const RECENT_MS: i64 = 3 * 3600 * 1000;
const RECENT: usize = 60;
/// Positions further apart in time than this belong to different sessions (as in recap.rs).
const GAP_MS: i64 = 30 * 60 * 1000;
/// "Near" a saved spot.
const NEAR_M: f64 = 1_000.0;

impl Nav {
    fn track_path(&self) -> Option<PathBuf> {
        self.path.as_ref().map(|p| p.with_file_name("track.json"))
    }

    pub(super) fn load_track(path: &std::path::Path) -> Vec<Fix> {
        std::fs::read(path.with_file_name("track.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn store_track(&self) {
        if let (Some(p), Ok(b)) = (self.track_path(), serde_json::to_vec(&self.track)) {
            let _ = std::fs::write(p, b);
        }
    }

    /// Once a new fix has its names and heading: keeps it, and moves the trip on if you arrived.
    /// The same position read twice counts once.
    pub fn after_fix(&mut self) {
        self.trip_msg = None;
        self.stood_still();
        self.aim_fix();
        self.space_compass_fix();
        let Some(f) = self.fixes.last().cloned() else { return };
        if self.track.last().is_some_and(|l| l.at_ms == f.at_ms) {
            return;
        }
        self.track.push(f);
        if self.track.len() > KEEP {
            self.track.drain(..self.track.len() - KEEP);
        }
        self.store_track();
        if self.calib.is_none() {
            self.trip_msg = self.arrive();
        }
    }

    /// What to say after a fix: a new place on the map, arrived on the trip, else the way to the waypoint.
    pub fn fix_words(&self) -> Option<String> {
        let way = self.trip_msg.clone().or_else(|| self.aim_words()).or_else(|| self.guidance().map(|g| g.words()));
        match (&self.explore.news, way) {
            (Some(n), Some(w)) => Some(format!("{n} {w}")),
            (n, w) => n.clone().or(w),
        }
    }

    fn point(&self, f: &Fix) -> Value {
        json!({ "at_ms": f.at_ms, "place": f.place, "body_key": f.body_key(), "local": self.shown(f.at()), "frame": self.frame_of(f.pos, f.body_key()) })
    }

    pub(super) fn recent_view(&self, now_ms: i64) -> Vec<Value> {
        let from = self.track.len().saturating_sub(RECENT);
        self.track[from..].iter().filter(|f| now_ms - f.at_ms <= RECENT_MS).map(|f| self.point(f)).collect()
    }

    fn near_spot(&self, f: &Fix) -> Option<&str> {
        self.saved
            .bookmarks
            .iter()
            .filter(|b| b.body_key() == f.body_key())
            .filter_map(|b| Some((self.apart(f.at(), b.at())?, b)))
            .filter(|(d, _)| *d <= NEAR_M)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, b)| b.name.as_str())
    }

    /// Past sessions, newest first: the recap's places and jumps with the positions taken then.
    /// Positions from a time without a recap make sessions of their own.
    pub fn history(&self, recaps: &[crate::recap::Session]) -> Value {
        let mut left: Vec<&Fix> = self.track.iter().collect();
        let show = |l: &[&Fix]| -> Vec<Value> {
            l.iter()
                .map(|f| {
                    let mut v = self.point(f);
                    v["near"] = json!(self.near_spot(f));
                    v
                })
                .collect()
        };
        let mut out: Vec<(i64, Value)> = Vec::new();
        for s in recaps {
            let (mine, rest): (Vec<&Fix>, Vec<&Fix>) = left.into_iter().partition(|f| f.at_ms >= s.started_ms && f.at_ms <= s.ended_ms + 60_000);
            left = rest;
            if mine.is_empty() && s.places.is_empty() && s.jumps.is_empty() {
                continue;
            }
            out.push((s.started_ms, json!({
                "started_ms": s.started_ms, "ended_ms": s.ended_ms, "ships": s.ships, "places": s.places, "jumps": s.jumps,
                "flight_km": s.flight_km, "quantum_km": s.quantum_km, "points": show(&mine),
            })));
        }
        for g in left.chunk_by(|a, b| b.at_ms - a.at_ms <= GAP_MS) {
            let (a, z) = (g[0].at_ms, g[g.len() - 1].at_ms);
            out.push((a, json!({ "started_ms": a, "ended_ms": z, "ships": [], "places": [], "jumps": [], "flight_km": 0.0, "quantum_km": 0.0, "points": show(g) })));
        }
        out.sort_by_key(|(t, _)| -t);
        json!({ "sessions": out.into_iter().map(|(_, v)| v).collect::<Vec<_>>(), "positions": self.track.len() })
    }

    /// Forgets the positions taken in this time (None: all of them) and the ground they uncovered. Saved spots stay.
    pub fn forget_track(&mut self, span: Option<(i64, i64)>) -> usize {
        let n = self.track.len();
        match span {
            Some((a, z)) => self.track.retain(|f| f.at_ms < a || f.at_ms > z),
            None => self.track.clear(),
        }
        self.store_track();
        self.cover_span(span);
        n - self.track.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_positions_per_session() {
        let dir = std::env::temp_dir().join(format!("scdash-track-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bookmarks.json");
        let mut n = Nav::load(Some(file.clone()));
        let h = 3_600_000;
        let p = |x: f64| Pos { x: 295_000.0, y: x, z: 0.0 };
        for (x, t) in [(0.0, h), (500.0, h + 60_000), (9_000.0, 5 * h), (9_100.0, 5 * h + 1_000)] {
            n.fix(p(x), "Shubin", "Daymar", true, t);
            n.after_fix();
            n.after_fix(); // read twice: once in the history
        }
        n.save("Cave", "cave", "").unwrap();
        let mut n = Nav::load(Some(file));
        assert_eq!(n.track.len(), 4);
        assert_eq!(n.recent_view(5 * h + 2_000).len(), 2);
        let recap = crate::recap::Session { id: "1".into(), started_ms: h - 1_000, ended_ms: h + 90_000, places: vec!["Shubin".into()], ..Default::default() };
        let v = n.history(&[recap]);
        let s = v["sessions"].as_array().unwrap();
        assert_eq!((s.len(), s[0]["points"].as_array().unwrap().len(), s[1]["places"][0].as_str()), (2, 2, Some("Shubin")));
        assert_eq!((s[0]["points"][1]["near"].as_str(), s[1]["points"][0]["near"].as_str()), (Some("Cave"), None));
        assert!(s[0]["points"][0]["local"].is_object());
        assert_eq!(n.forget_track(Some((h, h + 60_000))), 2);
        assert_eq!(n.forget_track(None), 2);
        assert_eq!(n.saved.bookmarks.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
