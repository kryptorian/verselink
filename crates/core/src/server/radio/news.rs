//! What only this player has to know about their squad: who comes, a call that didn't go out, a direct
//! call that starts. The station tells them on this PC, in its own voice. The copilot has no part in it.

use super::*;

/// More than this waiting would be old news.
const BEHIND: usize = 5;

/// For as long as the app runs.
pub(in crate::server) fn begin(app: &St) {
    let (weak, mut events) = (Arc::downgrade(app), app.hub.subscribe());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    // Taken from the stream right away: speaking takes long, and the stream drops what is left behind.
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(ev) if ev.kind == "squad_say" => {
                    if let Some(t) = serde_json::from_str::<Value>(&ev.data).ok().and_then(|v| v["text"].as_str().map(str::to_owned)) {
                        let _ = tx.send(t);
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                _ => {}
            }
        }
    });
    tokio::spawn(async move {
        while let Some(text) = rx.recv().await {
            let Some(app) = weak.upgrade() else { break };
            let s = app.radio.settings();
            if !s.app.news || rx.len() > BEHIND {
                continue;
            }
            let c = Sent { callsign: asked::called(&app), text: crate::radio::tidy(&text, 300), voice: s.station.voice.clone(), speed: 1.0, effect: s.effect, fx: s.places.station(), ..Default::default() };
            let long = match if voices(&app) { plain_sound(&app, &c).await } else { Err(String::new()) } {
                Ok((sound, rate)) => {
                    let k = s.app.volume as f32;
                    play_here(&app, &sound.iter().map(|x| x * k).collect::<Vec<_>>(), rate, Duration::ZERO);
                    face(&app, &c, true, &sound, rate, Duration::ZERO, false);
                    seconds(&sound, rate)
                }
                // Without the voices it can still be read over the game.
                Err(_) => {
                    let ms = c.text.len() * 65;
                    faces::show(&app, &c.callsign, &c.look, json!({ "station": true, "text": c.text, "ms": ms, "after": 0, "step": 40, "levels": [] }));
                    Duration::from_millis(ms as u64)
                }
            };
            drop(app);
            tokio::time::sleep(long + Duration::from_millis(300)).await;
        }
    });
}
