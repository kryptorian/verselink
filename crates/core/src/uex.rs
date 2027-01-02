//! Trade data from UEX (uexcorp.space, community-run): commodity prices, terminals and trade
//! routes. Only what the player picks or types on the Trade page is asked for; nothing from the
//! game's telemetry (location, ship, cargo) is ever sent (SDK licence §5).
//!
//! Requests go through this app (not straight from the page) so answers are cached for 30 minutes
//! (UEX updates hourly) and only a short list of read-only UEX resources can be asked for.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde_json::Value;

pub const BASE: &str = "https://api.uexcorp.uk/2.0";

/// Resource -> (allowed query parameters, cache time).
fn allowed(resource: &str) -> Option<(&'static [&'static str], Duration)> {
    const H: u64 = 3600;
    Some(match resource {
        "commodities" => (&[], Duration::from_secs(H)),
        "star_systems" => (&[], Duration::from_secs(12 * H)),
        "planets" => (&[], Duration::from_secs(12 * H)),
        "moons" => (&[], Duration::from_secs(12 * H)),
        "terminals" => (&["id_star_system", "type"], Duration::from_secs(12 * H)),
        // Everything at once: no single place or commodity is asked for (trade.rs searches it on this PC).
        "commodities_prices_all" => (&[], Duration::from_secs(H / 2)),
        "vehicles" => (&[], Duration::from_secs(12 * H)),
        "orbits_distances" => (&["id_star_system"], Duration::from_secs(12 * H)),
        "commodities_prices" => (&["id_commodity", "id_terminal"], Duration::from_secs(H / 2)),
        "commodities_routes" => (&["id_commodity", "id_terminal_origin", "id_terminal_destination", "id_planet_origin", "investment"], Duration::from_secs(H / 2)),
        _ => return None,
    })
}

pub struct Uex {
    base: String,
    client: reqwest::Client,
    cache: Mutex<HashMap<String, (Instant, Duration, Value)>>,
}

impl Default for Uex {
    fn default() -> Self {
        Self::new()
    }
}

impl Uex {
    pub fn new() -> Self {
        // SCDASH_UEX_BASE: for tests only (a local stand-in server).
        let base = std::env::var("SCDASH_UEX_BASE").unwrap_or_else(|_| BASE.to_owned());
        let client = reqwest::Client::builder().timeout(Duration::from_secs(20)).user_agent(concat!("VerseLink/", env!("CARGO_PKG_VERSION"))).build().unwrap_or_default();
        Self { base, client, cache: Mutex::new(HashMap::new()) }
    }

    /// One UEX resource, with only the allowed parameters (numbers only, so nothing else can be
    /// slipped in). Answers `data` as UEX gives it.
    pub async fn get(&self, resource: &str, query: &HashMap<String, String>) -> Result<Value, String> {
        let (params, ttl) = allowed(resource).ok_or("Unknown trade data")?;
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (k, v) in query {
            if !params.contains(&k.as_str()) {
                continue;
            }
            let ok = !v.is_empty() && v.len() <= 40 && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b',' || c == b'_' || c == b' ');
            if ok {
                pairs.push((k.clone(), v.clone()));
            }
        }
        pairs.sort();
        let key = format!("{resource}?{}", pairs.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&"));
        if let Some((at, ttl, v)) = self.cache.lock().unwrap().get(&key) {
            if at.elapsed() < *ttl {
                return Ok(v.clone());
            }
        }
        let url = format!("{}/{resource}", self.base.trim_end_matches('/'));
        let res = self.client.get(&url).query(&pairs).send().await.map_err(|e| {
            if e.is_timeout() {
                "UEX didn't answer in time. Try again in a moment.".to_owned()
            } else {
                "Can't reach UEX (uexcorp.space). Check your internet connection.".to_owned()
            }
        })?;
        let status = res.status();
        let body: Value = res.json().await.map_err(|_| format!("UEX sent an answer I can't read (HTTP {status})."))?;
        if body["status"] != "ok" {
            let why = body["status"].as_str().unwrap_or("error").replace('_', " ");
            return Err(format!("UEX said: {why}."));
        }
        let data = body["data"].clone();
        let mut c = self.cache.lock().unwrap();
        if c.len() > 300 {
            c.retain(|_, (at, ttl, _)| at.elapsed() < *ttl);
        }
        c.insert(key, (Instant::now(), ttl, data.clone()));
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_resources() {
        assert!(allowed("commodities_prices").is_some());
        assert!(allowed("user").is_none());
        assert!(allowed("../x").is_none());
    }
}
