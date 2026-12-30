//! What VerseLink takes of this PC while the player really tests the radio, written down as a short text that
//! they can read and send themselves. It is measured every two seconds until they stop it. The text has numbers
//! of the PC and of VerseLink alone: no names, no words, nothing from the game. It leaves the PC only if the
//! player copies it.

use super::*;
use crate::pcload::{Load, Meter};
use std::{fmt::Write as _, time::Instant};

const EVERY: Duration = Duration::from_secs(2);
/// Forgotten: it ends by itself.
const LONGEST: Duration = Duration::from_secs(20 * 60);

#[derive(Default)]
pub(super) struct Test {
    run: std::sync::Mutex<Run>,
}

#[derive(Default)]
struct Run {
    since: Option<Instant>,
    /// Counts the starts: a measurement of an older one stops.
    n: u64,
    page: Page,
    took: Vec<Load>,
    text: String,
}

/// How the page draws, as it tells itself.
#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(default)]
pub(in crate::server) struct Page {
    on: bool,
    perf: bool,
    still: bool,
    width: u32,
    height: u32,
    waves: Waves,
}

/// The moving waves of the Roleplay look: how many pictures, over how many milliseconds of speech.
#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(default)]
struct Waves {
    n: f64,
    ms: f64,
    light: f64,
}

fn view(app: &App) -> Value {
    let r = app.radio.testrun.run.lock().unwrap();
    json!({ "on": r.since.is_some(), "seconds": r.since.map(|t| t.elapsed().as_secs()), "text": r.text })
}

pub(in crate::server) async fn info(State(app): State<St>) -> Json<Value> {
    Json(view(&app))
}

pub(in crate::server) async fn act(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let p: Page = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    if p.on {
        start(&app, p);
    } else {
        app.radio.testrun.run.lock().unwrap().page.waves = p.waves;
        stop(&app, None).await;
    }
    Json(view(&app)).into_response()
}

fn start(app: &St, page: Page) {
    let n = {
        let mut r = app.radio.testrun.run.lock().unwrap();
        *r = Run { since: Some(Instant::now()), n: r.n + 1, page: Page { waves: Waves::default(), ..page }, ..Default::default() };
        r.n
    };
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let mut meter = Some(Meter::new());
        let mut tick = tokio::time::interval(EVERY);
        loop {
            tick.tick().await;
            let Some(mut m) = meter.take() else { break };
            let Ok((m, l)) = tokio::task::spawn_blocking(move || { let l = m.read(); (m, l) }).await else { break };
            meter = Some(m);
            let Some(app) = weak.upgrade() else { break };
            let long = {
                let mut r = app.radio.testrun.run.lock().unwrap();
                if r.n != n || r.since.is_none() {
                    break;
                }
                // The first look has no processor yet.
                if l.cpu.is_some() {
                    r.took.push(l);
                }
                r.since.is_some_and(|t| t.elapsed() > LONGEST)
            };
            if long {
                stop(&app, Some(n)).await;
                break;
            }
        }
    });
}

async fn stop(app: &St, only: Option<u64>) {
    let (squad, relay) = match &*app.squad.lock().await {
        Squad::None => ("none".to_owned(), "off"),
        Squad::Host(h) => (format!("hosting, {} connected", h.state().members.iter().filter(|m| !m.is_host && !m.away).count()), if h.relay().is_some() { "on" } else { "off" }),
        Squad::Member(_) => ("squadmate".to_owned(), "not known"),
    };
    let bot = app.radio.bot.lock().await.as_ref().is_some_and(Bot::on);
    let s = app.radio.settings();
    let words = format!(
        "Squad: {squad}. Relay: {relay}. Discord bot: {}. Voices go to: {}.\nSpeech recogniser: {}. Voice: {}. Local AI: {}.\nOverlays over the game: {}.",
        if bot { "in a channel" } else { "off" },
        match s.out { Out::Me => "only me", Out::App => "the squad in VerseLink", Out::Both => "the squad in VerseLink and Discord", Out::Mic => "Discord, as me", Out::Squad => "Discord, by the bot" },
        app.listen.active().map_or("none", |m| m.name),
        if !voices(app) { "none" } else if s.voicing.engine == Engine::Kokoro { "Kokoro" } else { "own voice server" },
        if roleplay::ai_ready(app) { "on" } else { "off" },
        overlays(&app.ingame.lock().unwrap()),
    );
    let mut r = app.radio.testrun.run.lock().unwrap();
    if only.is_some_and(|n| n != r.n) {
        return;
    }
    let Some(since) = r.since.take() else { return };
    r.text = report(&r.took, since.elapsed().as_secs(), &words, r.page, &asked::waits(app, since));
}

/// Which overlays are over the game, called as on the Overlays page.
fn overlays(v: &Value) -> String {
    let names: Vec<&str> = v["items"].as_array().into_iter().flatten().filter_map(|i| i["w"].as_str()).map(|w| match w {
        "stats" => "Session stats",
        "perf" => "Performance",
        "ship" => "Ship",
        "body" => "Body scan",
        "trip" => "Quantum trip",
        "copilot" => "Animated copilot",
        "compass" => "Waypoint compass",
        "ball" => "Space compass",
        "aim" => "Space aim",
        "globe" => "Planet globe",
        "terrain" => "Live terrain",
        "marks" => "Quick marks list",
        "mapper" => "Streak and mapping alerts",
        "radio" => "Radio speakers",
        "hail" => "Support hails",
        "roleplay" => "Roleplay cards",
        "alerts" => "Alert ticker",
        _ => "another one",
    }).collect();
    match (v["enabled"] == true, names.is_empty()) {
        (true, false) => names.join(", "),
        (false, false) => format!("off (chosen: {})", names.join(", ")),
        _ => "none".into(),
    }
}

/// Average and highest.
fn both(l: impl Iterator<Item = f64> + Clone) -> (f64, f64) {
    let n = l.clone().count().max(1) as f64;
    (l.clone().sum::<f64>() / n, l.fold(0.0, f64::max))
}

fn report(took: &[Load], seconds: u64, words: &str, page: Page, waits: &[(f64, f64)]) -> String {
    let Some(end) = took.last() else { return "Nothing was measured. Let it run for at least ten seconds.".into() };
    let mut t = String::new();
    let pct = |(a, h): (f64, f64)| format!("{a:.1} % on average, {h:.1} % at most");
    let gb = |(a, h): (f64, f64)| format!("{:.2} GB on average, {:.2} GB at most", a / 1024.0, h / 1024.0);
    let _ = writeln!(t, "VerseLink {} load test, {}:{:02} min, {}", env!("CARGO_PKG_VERSION"), seconds / 60, seconds % 60, std::env::consts::OS);
    let _ = writeln!(t, "PC: {} processor threads, {:.0} GB memory", end.hosting["cores"], end.ram_total / 1024.0);
    let _ = writeln!(t, "{words}");
    let _ = writeln!(t, "Page: {} x {}, Performance Mode {}, animations {}", page.width, page.height, if page.perf { "on" } else { "off" }, if page.still { "off" } else { "on" });
    if page.waves.ms > 500.0 {
        let _ = writeln!(t, "Waves while somebody spoke: {:.0} pictures a second, {}", page.waves.n * 1000.0 / page.waves.ms, match page.waves.light { 0.0 => "full", l if l < page.waves.n => "first full, then light", _ => "light" });
    }
    let _ = writeln!(t, "\nAll of VerseLink");
    let _ = writeln!(t, "  Processor: {}", pct(both(took.iter().filter_map(|l| l.cpu.map(|c| c.own)))));
    let _ = writeln!(t, "  Memory: {}", gb(both(took.iter().map(|l| l.ram.own))));
    if end.gpu.is_some() {
        let _ = writeln!(t, "  Graphics card: {}", pct(both(took.iter().filter_map(|l| l.gpu.map(|c| c.own)))));
        let _ = writeln!(t, "  Graphics memory: {}", gb(both(took.iter().filter_map(|l| l.vram.map(|c| c.own)))));
    }
    let _ = writeln!(t, "Everything else on the PC");
    let _ = writeln!(t, "  Processor: {}", pct(both(took.iter().filter_map(|l| l.cpu.map(|c| c.rest)))));
    let _ = writeln!(t, "  Memory: {}", gb(both(took.iter().map(|l| l.ram.rest))));
    if end.gpu.is_some() {
        let _ = writeln!(t, "  Graphics card: {}", pct(both(took.iter().filter_map(|l| l.gpu.map(|c| c.rest)))));
    }
    let _ = writeln!(t, "\nVerseLink by program");
    for (id, name) in [("main", "VerseLink itself"), ("window", "Window and overlays"), ("ai", "Local AI engine"), ("other", "Helpers")] {
        let of = || took.iter().filter_map(move |l| l.programs.iter().find(|p| p.id == id));
        if of().next().is_some() {
            let _ = write!(t, "  {name}: processor {}, memory {}", pct(both(of().filter_map(|p| p.cpu))), gb(both(of().map(|p| p.ram))));
            if of().any(|p| p.gpu.is_some()) {
                let _ = write!(t, ", graphics card {}", pct(both(of().filter_map(|p| p.gpu))));
            }
            t.push('\n');
        }
    }
    let _ = writeln!(t, "\nJobs of the radio and the squad");
    for (i, name) in ["Squad line", "Discord bot", "Understanding speech", "Station's and calls' voice"].into_iter().enumerate() {
        let of = |l: &Load, k: &str| l.hosting["parts"][i][k].as_f64().unwrap_or(0.0);
        // Counted since the session began: only what came during the test.
        let times = (of(end, "times") - took.first().map_or(0.0, |f| of(f, "times"))).max(0.0);
        let _ = write!(t, "  {name}: {}", pct(both(took.iter().map(|l| of(l, "cpu")))));
        if i > 1 {
            let _ = write!(t, ", {times:.0} times, {:.1} s of processor time each, model {:.0} MB", of(end, "each"), of(end, "ram"));
        }
        t.push('\n');
    }
    let _ = writeln!(t, "\nThe station's answers to a voice: {}", if waits.is_empty() { "none" } else { "" });
    for (u, all) in waits.iter().rev().take(12).rev() {
        let _ = writeln!(t, "  understood after {u:.1} s, spoke after {all:.1} s");
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcload::{Part, Program};

    #[test]
    fn the_report_tells_averages_and_peaks() {
        let l = |own: f64, times: u32| Load {
            cpu: Some(Part { own, rest: 40.0 }),
            ram: Part { own: 1024.0, rest: 2048.0 },
            ram_total: 32_768.0,
            programs: vec![Program { id: "main", cpu: Some(own), ram: 1024.0, ..Default::default() }],
            hosting: json!({ "cores": 16.0, "parts": [{ "cpu": 0.1 }, {}, { "cpu": own, "times": times, "each": 0.8, "ram": 940 }, {}] }),
            ..Default::default()
        };
        let t = report(&[l(2.0, 3), l(10.0, 8)], 75, "Squad: none.", Page { perf: true, waves: Waves { n: 40.0, ms: 2000.0, light: 40.0 }, ..Default::default() }, &[(0.4, 2.25)]);
        for x in ["1:15 min", "Processor: 6.0 % on average, 10.0 % at most", "Understanding speech: 6.0 % on average, 10.0 % at most, 5 times", "Performance Mode on", "20 pictures a second, light", "understood after 0.4 s, spoke after 2."] {
            assert!(t.contains(x), "{x}\n{t}");
        }
        let o = |on: bool| overlays(&json!({ "enabled": on, "items": [{ "w": "radio" }, { "w": "hail" }] }));
        assert_eq!((o(true).as_str(), o(false).as_str(), overlays(&json!({})).as_str()), ("Radio speakers, Support hails", "off (chosen: Radio speakers, Support hails)", "none"));
        assert!(!t.contains("Graphics card") && report(&[], 1, "", Page::default(), &[]).contains("Nothing was measured"));
    }
}
