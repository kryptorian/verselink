//! Turns telemetry frames into the JSON the web pages read: proto field names (snake_case),
//! enum names as strings, 64-bit numbers as numbers, unset optional fields left out.
use std::sync::OnceLock;

use prost::Message;
use prost_reflect::{DescriptorPool, DynamicMessage, MessageDescriptor, SerializeOptions};
use sc_telemetry_proto::v1::TelemetryStreamResponse;
use serde_json::Value;

static FRAME: OnceLock<MessageDescriptor> = OnceLock::new();

fn frame_descriptor() -> &'static MessageDescriptor {
    FRAME.get_or_init(|| {
        let pool = DescriptorPool::decode(&include_bytes!(concat!(env!("OUT_DIR"), "/telemetry.fds"))[..])
            .expect("embedded descriptor set is valid");
        pool.get_message_by_name("sc.game.telemetry.v1.TelemetryStreamResponse")
            .expect("TelemetryStreamResponse is in the schema")
    })
}

/// Encoded `TelemetryStreamResponse` bytes to JSON.
pub fn frame_bytes_to_json(bytes: &[u8]) -> Result<Value, prost::DecodeError> {
    let msg = DynamicMessage::decode(frame_descriptor().clone(), bytes)?;
    let opts = SerializeOptions::new()
        .use_proto_field_name(true)
        .skip_default_fields(false)
        .stringify_64_bit_integers(false);
    let mut v = msg
        .serialize_with_options(serde_json::value::Serializer, &opts)
        .expect("a dynamic message always serializes");
    drop_no_reading(&mut v);
    drop_unfilled_text(&mut v);
    Ok(v)
}

/// The game sometimes sends a contract's text before filling in its numbers ("Waves Defeated: %ls").
/// The number is nowhere else in the telemetry, so the text is shown without it.
fn drop_unfilled_text(v: &mut Value) {
    let Some(d) = v.pointer_mut("/actor/state/tracked_contract/details") else { return };
    for p in ["/title", "/giver_name", "/current_objective/text"] {
        if let Some(Value::String(s)) = d.pointer_mut(p) {
            if let Some(clean) = without_placeholders(s) {
                *s = clean;
            }
        }
    }
}

/// The length of a printf placeholder (%s, %ls, %d, %lld, %.1f, %02d) at the start of `s`.
fn placeholder_len(s: &str) -> Option<usize> {
    let rest = s.strip_prefix('%')?;
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | '#'));
    let rest = rest.trim_start_matches(['l', 'h', 'z', 'I']);
    let rest = rest.strip_prefix(['s', 'S', 'd', 'i', 'u', 'f', 'g', 'x', 'X', 'c'])?;
    (!rest.starts_with(char::is_alphanumeric)).then(|| s.len() - rest.len())
}

/// "Waves Defeated: %ls" -> "Waves Defeated", "Defeat %ls/%ls enemies" -> "Defeat enemies".
/// `None` when there is nothing to take out. A real percentage ("50%", "50%s") stays.
fn without_placeholders(text: &str) -> Option<String> {
    const GAP: char = '\u{0}';
    let mut out = String::with_capacity(text.len());
    let mut found = false;
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        match placeholder_len(&text[i..]) {
            Some(n) if !out.ends_with(|p: char| p.is_ascii_digit()) => {
                out.push(GAP);
                found = true;
                i += n;
            }
            _ => {
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    if !found {
        return None;
    }
    // The slash of a count goes with its missing number, and so do brackets with nothing else in them.
    for (from, to) in [(" / ", "/"), ("\0/", "\0"), ("/\0", "\0"), ("(\0)", "\0"), ("[\0]", "\0"), ("\0", " ")] {
        out = out.replace(from, to);
    }
    let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(words.trim_matches([' ', ':', '-', '\u{2013}', ',', '/']).to_owned())
}

/// Away from a planet the game sends the largest number there is (3.4e38) as the height above the
/// ground. That means "no reading", so it is left out like any other missing value.
fn drop_no_reading(v: &mut Value) {
    let none = |v: &Value| v.as_f64().is_some_and(|x| x.abs() > 1e30);
    match v {
        Value::Object(o) => {
            o.retain(|_, v| !none(v));
            o.values_mut().for_each(drop_no_reading);
        }
        Value::Array(a) => a.iter_mut().for_each(|v| if none(v) { *v = Value::Null } else { drop_no_reading(v) }),
        _ => {}
    }
}

/// A frame from the SDK client to JSON.
pub fn frame_to_json(frame: &TelemetryStreamResponse) -> Value {
    frame_bytes_to_json(&frame.encode_to_vec()).expect("a frame we just encoded decodes")
}

/// Reads an SDK capture file: varint-length-delimited `TelemetryStreamResponse` records.
pub fn read_capture(bytes: &[u8]) -> Result<Vec<Value>, String> {
    let mut buf = bytes;
    let mut out = Vec::new();
    while !buf.is_empty() {
        let len = prost::encoding::decode_varint(&mut buf).map_err(|e| e.to_string())? as usize;
        if len > buf.len() {
            return Err("truncated capture record".into());
        }
        out.push(frame_bytes_to_json(&buf[..len]).map_err(|e| e.to_string())?);
        buf = &buf[len..];
    }
    Ok(out)
}

/// JSON (in the shape above) back to an encoded frame. Used by tests and to write capture files.
pub fn json_to_frame_bytes(value: &Value) -> Result<Vec<u8>, String> {
    let msg = DynamicMessage::deserialize(frame_descriptor().clone(), value.clone()).map_err(|e| e.to_string())?;
    Ok(msg.encode_to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn no_ground_below_is_no_reading() {
        let f = |up: f64| json!({ "vehicle": { "state": { "flight": { "instruments": { "speed": 4.0, "radar_altitude": up } } } } });
        let read = |up: f64| frame_bytes_to_json(&json_to_frame_bytes(&f(up)).unwrap()).unwrap()["vehicle"]["state"]["flight"]["instruments"].clone();
        let (space, low) = (read(f64::from(f32::MAX)), read(120.0));
        assert!(space.get("radar_altitude").is_none());
        assert_eq!((space["speed"].as_f64(), low["radar_altitude"].as_f64()), (Some(4.0), Some(120.0)));
    }

    #[test]
    fn contract_text_without_the_games_unfilled_numbers() {
        for (sent, shown) in [
            ("Waves Defeated: %ls", "Waves Defeated"),
            ("Waves Defeated: %ls/%ls", "Waves Defeated"),
            ("Waves Defeated: %d / %d", "Waves Defeated"),
            ("Waves Defeated: 1/%ls", "Waves Defeated: 1"),
            ("Defeat %ls enemies", "Defeat enemies"),
            ("Clear the area (%ls)", "Clear the area"),
            ("Temps restant : %.1f", "Temps restant"),
            ("%ls", ""),
            // These are fine as they are.
            ("Waves Defeated: 1/3", "Waves Defeated: 1/3"),
            ("Deliver 12/32 SCU to Área 18: Dock - B", "Deliver 12/32 SCU to Área 18: Dock - B"),
            ("Get the reactor to 50% sure", "Get the reactor to 50% sure"),
            ("Keep 50%s or more", "Keep 50%s or more"),
            ("Scan 100%", "Scan 100%"),
        ] {
            let f = json!({ "actor": { "state": { "tracked_contract": { "revision": 1, "details": { "title": "Terminate: %ls", "current_objective": { "text": sent } } } } } });
            let d = frame_bytes_to_json(&json_to_frame_bytes(&f).unwrap()).unwrap()["actor"]["state"]["tracked_contract"]["details"].clone();
            assert_eq!((d["title"].as_str(), d["current_objective"]["text"].as_str()), (Some("Terminate"), Some(shown)), "{sent}");
        }
    }
}
