//! Keeps the player's microphone and their radio calls going into the virtual cable while the
//! player has that switched on (Squad radio page), and says on the page how it is doing.
//! Only `Running::radio_over_mic` is ever added to the microphone: calls the player triggered.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use scdash_core::Running;
use scdash_winvoice::mixmic::{devices, Device, MixMic};
use serde_json::{json, Value};

/// How often the sound devices are looked at while it matters.
const LOOK: Duration = Duration::from_secs(4);

pub fn start(running: Arc<Running>, hush: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new().name("radio-mic".into()).spawn(move || watch(&running, &hush));
}

fn list<'a>(l: impl Iterator<Item = &'a Device>) -> Vec<Value> {
    l.map(|d| json!({ "id": d.id, "name": d.name })).collect()
}

fn watch(running: &Running, hush: &AtomicBool) {
    let mut now: Option<(MixMic, Device, Device)> = None;
    let mut looked: Option<Instant> = None;
    let mut was = running.radio_mic();
    running.set_radio_mic(json!({ "phase": "off" }));
    loop {
        // Calls only wait here when the cable is running, so checking often costs nothing otherwise.
        std::thread::sleep(Duration::from_millis(if now.is_some() { 60 } else { 400 }));
        if let Some((m, ..)) = &now {
            while let Some(c) = running.radio_over_mic() {
                m.play(&c.sound, c.rate, c.level);
            }
        } else {
            // Nothing old is said once the cable is back.
            while running.radio_over_mic().is_some() {}
        }
        let want = running.radio_mic();
        let picked = (want.on, &want.input, &want.output) != (was.on, &was.input, &was.output);
        let lost = now.as_ref().is_some_and(|(m, ..)| m.lost());
        if !want.on && now.take().is_some() {
            looked = None;
            running.set_radio_mic(json!({ "phase": "off" }));
        }
        if !want.on && !running.radio_looked() {
            hush.store(false, Ordering::Relaxed);
            was = want;
            continue;
        }
        if !picked && !lost && looked.is_some_and(|t| t.elapsed() < LOOK) {
            continue;
        }
        (looked, was) = (Some(Instant::now()), want.clone());
        if lost {
            now = None;
        }

        let d = devices();
        let cable = d.cable(&want.output).cloned();
        let mic = cable.as_ref().and_then(|c| d.mic(&want.input, c)).cloned();
        let all_in = cable.as_ref().is_some_and(|c| d.all_goes_in(c));
        hush.store(all_in, Ordering::Relaxed);
        let mut error = String::new();
        if want.on {
            match (&mic, &cable) {
                (Some(m), Some(c)) => {
                    if now.as_ref().is_none_or(|(_, a, b)| (a, b) != (m, c)) {
                        now = None;
                        match MixMic::start(m, c) {
                            Ok(x) => now = Some((x, m.clone(), c.clone())),
                            Err(e) => error = e,
                        }
                    }
                }
                (_, None) => (now, error) = (None, "The virtual cable isn't on this PC. Install it, or pick it from the list.".into()),
                (None, _) => (now, error) = (None, "Your microphone isn't there. Plug it in, or pick it from the list.".into()),
            }
        }
        let phase = if now.is_some() { "on" } else if want.on { "error" } else { "off" };
        running.set_radio_mic(json!({
            "phase": phase, "error": error, "allIn": all_in,
            "mic": mic.as_ref().map(|m| &m.name), "cable": cable.as_ref().map(|c| &c.name),
            "mics": list(d.mics.iter().filter(|m| cable.as_ref().is_none_or(|c| !m.same_cable(c)))),
            "cables": list(d.outputs.iter().filter(|o| o.cable())),
        }));
    }
}
