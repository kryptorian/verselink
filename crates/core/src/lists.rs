//! The player's own lists, kept on this PC: refinery jobs (with a spoken alert when one is done)
//! and the blueprints they're hunting. Typed by the player; nothing comes from telemetry and
//! nothing is sent anywhere.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

/// The lists the pages may keep, with how many entries each may hold.
pub fn limit(kind: &str) -> Option<usize> {
    match kind {
        "refinery" => Some(60),
        "blueprints" => Some(600),
        _ => None,
    }
}

pub fn path(data_dir: &Path, kind: &str) -> PathBuf {
    data_dir.join(format!("{kind}.json"))
}

pub fn read(data_dir: &Path, kind: &str) -> Vec<Value> {
    std::fs::read(path(data_dir, kind)).ok().and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok()).unwrap_or_default()
}

pub fn write(data_dir: &Path, kind: &str, items: &[Value]) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    std::fs::write(path(data_dir, kind), serde_json::to_vec_pretty(items).unwrap_or_default())
}

/// Keeps only plain entries: short text, numbers and true/false, no nesting.
pub fn clean(kind: &str, items: &Value) -> Result<Vec<Value>, String> {
    let max = limit(kind).ok_or("Unknown list")?;
    let arr = items.as_array().ok_or("Bad list")?;
    if arr.len() > max {
        return Err(format!("At most {max} entries."));
    }
    let mut out = Vec::with_capacity(arr.len());
    for it in arr {
        let obj = it.as_object().ok_or("Bad entry")?;
        let mut m = Map::new();
        for (k, v) in obj.iter().take(16) {
            if k.len() > 24 || !k.bytes().all(|c| c.is_ascii_alphanumeric()) {
                continue;
            }
            let ok = match v {
                Value::String(s) => s.chars().count() <= 300,
                Value::Number(_) | Value::Bool(_) | Value::Null => true,
                _ => false,
            };
            if ok {
                m.insert(k.clone(), v.clone());
            }
        }
        out.push(Value::Object(m));
    }
    Ok(out)
}

/// Refinery jobs that just finished: marks them as announced and returns what to say.
pub fn due_refinery(data_dir: &Path, now_ms: i64) -> Vec<String> {
    let mut items = read(data_dir, "refinery");
    let mut said = Vec::new();
    for it in items.iter_mut() {
        let ready = it["readyAt"].as_i64().unwrap_or(i64::MAX);
        if ready <= now_ms && it["alerted"] != true {
            it["alerted"] = json!(true);
            let station = it["station"].as_str().unwrap_or("").trim();
            let ores = it["ores"].as_str().unwrap_or("").trim();
            let at = if station.is_empty() { String::new() } else { format!(" at {station}") };
            let what = if ores.is_empty() { String::new() } else { format!(": {ores}") };
            said.push(format!("Refinery job{at} is ready{what}."));
        }
    }
    if !said.is_empty() {
        let _ = write(data_dir, "refinery", &items);
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_and_announces_once() {
        let dir = std::env::temp_dir().join(format!("scdash-lists-{}-{}", std::process::id(), rand::random::<u32>()));
        let items = clean("refinery", &json!([{ "id": "a", "station": "ARC-L1", "ores": "Quantanium 12 SCU", "readyAt": 1000, "x": { "nested": 1 } }])).unwrap();
        assert!(items[0].get("x").is_none());
        write(&dir, "refinery", &items).unwrap();
        assert_eq!(due_refinery(&dir, 500), Vec::<String>::new());
        assert_eq!(due_refinery(&dir, 2000), vec!["Refinery job at ARC-L1 is ready: Quantanium 12 SCU.".to_owned()]);
        assert!(due_refinery(&dir, 3000).is_empty());
        assert!(clean("other", &json!([])).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
