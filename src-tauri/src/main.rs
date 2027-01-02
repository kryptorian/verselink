//! VerseLink desktop app: starts the local dashboard server (Rust, in this process)
//! and shows it in a window. Telemetry stays on this PC; the passphrase is kept in memory, and saved
//! (encrypted for this user's account) only if the player ticks Remember.
//!
//! The copilot speaks through the Windows voices. Voice commands use push-to-talk: pressing the
//! key listens for ONE phrase from the fixed list, which sends at most one documented action
//! (SDK licence §4: a deliberate player input). Nothing listens while the key isn't pressed.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};

use scdash_core::{copilot::PHRASES, start, Mode, Options, Running};
use tauri::{
    menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, Wry,
};
#[cfg(not(target_os = "linux"))]
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[cfg(target_os = "linux")]
mod linux_commands;
#[cfg(target_os = "linux")]
mod linux_overlay;
#[cfg(windows)]
mod radio_mic;

struct Server(Arc<Running>);

/// The hotkey that unlocks and locks the overlays over the game, as registered now.
/// (On Linux the push-to-talk key watcher sees this key too.)
#[cfg(not(target_os = "linux"))]
#[derive(Default)]
struct IngameKey {
    now: std::sync::Mutex<Option<(String, Shortcut)>>,
    /// When Windows last told us about it (see `overlay_key_backup`).
    seen: std::sync::Mutex<Option<std::time::Instant>>,
}

/// Push-to-talk: the key press asks the listening thread for one phrase.
struct Voice {
    listen: mpsc::Sender<()>,
    busy: Arc<AtomicBool>,
    since: std::sync::Mutex<std::time::Instant>,
    running: Arc<Running>,
}

impl Voice {
    /// One press (key, mouse button or the Copilot page's "Listen now"): listen for one phrase.
    /// A press while still listening is ignored, unless the last one got stuck.
    fn press(&self, from: &str) {
        self.running.ptt("pressed", from);
        let mut since = self.since.lock().unwrap();
        if self.busy.swap(true, Ordering::SeqCst) && since.elapsed() < std::time::Duration::from_secs(15) {
            self.running.ptt("busy", "Still listening to the last press");
            return;
        }
        *since = std::time::Instant::now();
        let _ = self.listen.send(());
    }
}

/// A short tone (16-bit mono WAV) for the listening cues.
fn tone(freq: f32, ms: u32) -> Vec<u8> {
    let rate = 22050u32;
    let n = rate * ms / 1000;
    let mut pcm = Vec::with_capacity(n as usize * 2);
    for i in 0..n {
        let t = i as f32 / rate as f32;
        let fade = (i.min(n - i) as f32 / (rate as f32 * 0.01)).min(1.0);
        let v = (t * freq * std::f32::consts::TAU).sin() * 0.25 * fade;
        pcm.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
    }
    let mut w = Vec::with_capacity(44 + pcm.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(&pcm);
    w
}

fn options() -> Options {
    let mut o = Options::default();
    // Developer switches: SCDASH_MOCK=1 or --mock for the demo journey, SC_TELEMETRY_PASSPHRASE to skip the prompt.
    if std::env::var_os("SCDASH_MOCK").is_some() || std::env::args().any(|a| a == "--mock") {
        o.mode = Mode::Mock;
    }
    if let Ok(game) = std::env::var("SC_TELEMETRY_GAME") {
        o.game = game;
    }
    o.passphrase = std::env::var("SC_TELEMETRY_PASSPHRASE").ok();
    o
}

/// Speaks every copilot line (alerts, voice replies, AI answers): with the neural voice when it's
/// chosen and downloaded, otherwise with the Windows voices. Lines are made one sentence at a
/// time, so the first sentence plays while the next is being made.
fn start_speech(running: Arc<Running>, hush: Arc<AtomicBool>) {
    let speaker = scdash_winvoice::Speaker::new();
    let neural = running.neural_voice();
    let mut events = running.subscribe();
    let settings = running.settings_handle();
    // Pages (and the overlay) wait for the "speech" event sent below before showing a line, so
    // text and animation start with the sound.
    running.set_voiced(true);
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(ev) if ev.kind == "say" => {
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&ev.data) else { continue };
                    let Some(text) = v["text"].as_str().map(str::to_owned) else { continue };
                    let id = v["id"].as_u64().unwrap_or(0);
                    let s = settings();
                    // Windows plays everything into the cable that Discord listens to: the copilot reads the
                    // player's own ship data, so it only shows its lines until that is put right.
                    if hush.load(Ordering::Relaxed) {
                        let ms = (500 + text.chars().count() * 65) as u32;
                        running.speech_started(id, &text, ms, &[], true);
                        continue;
                    }
                    // Marks the moment a sentence starts playing, with its length and loudness.
                    let started = |sentence: String, ms: u32, levels: Vec<f32>, last: bool| -> scdash_winvoice::OnStart {
                        let r = running.clone();
                        Box::new(move || r.speech_started(id, &sentence, ms, &levels, last))
                    };
                    if s.voice_engine != "neural" || !neural.ready() {
                        // Windows voice: length unknown, so estimate it from the text.
                        let ms = (500 + text.chars().count() * 65) as u32;
                        speaker.say_then(&text, started(text.clone(), ms, Vec::new(), true));
                        continue;
                    }
                    let parts = scdash_core::voice::sentences(&text);
                    let n = parts.len();
                    for (i, sentence) in parts.into_iter().enumerate() {
                        let v = neural.clone();
                        let (voice, speed) = (s.neural_voice.clone(), s.voice_speed);
                        let line = sentence.clone();
                        let last = i + 1 == n;
                        match tauri::async_runtime::spawn_blocking(move || v.render(&line, &voice, speed)).await {
                            Ok(Ok(wav)) => {
                                let (ms, levels) = scdash_core::voice::wav_levels(&wav);
                                speaker.play_wav_then(wav.as_ref().clone(), started(sentence, ms, levels, last));
                            }
                            Ok(Err(e)) => {
                                eprintln!("[speech] {e}");
                                let ms = (500 + sentence.chars().count() * 65) as u32;
                                speaker.say_then(&sentence, started(sentence.clone(), ms, Vec::new(), last));
                            }
                            Err(_) => {
                                let ms = (500 + sentence.chars().count() * 65) as u32;
                                speaker.say_then(&sentence, started(sentence.clone(), ms, Vec::new(), last));
                            }
                        }
                    }
                }
                Ok(ev) if ev.kind == "radio_mouth" => talk_on_radio(running.clone(), None),
                Ok(ev) if ev.kind == "radio_call_mic" => call_mic(running.clone()),
                // A radio call that only the player hears (radio.rs).
                Ok(ev) if ev.kind == "radio_play" => {
                    while let Some(wav) = running.radio_sound() {
                        // Or Discord would hear what is only for the squad in VerseLink.
                        if hush.load(Ordering::Relaxed) {
                            continue;
                        }
                        speaker.play_wav_then(wav, Box::new(|| {}));
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });
}

/// The other's voice in a private call (radio/private.rs), played while they speak. The sound output is open only then.
fn play_calls(running: Arc<Running>, hush: Arc<AtomicBool>) {
    tauri::async_runtime::spawn(async move {
        let (tx, rx) = mpsc::channel::<scdash_core::Heard>();
        let r = running.clone();
        // The output belongs to one thread.
        let _ = std::thread::Builder::new().name("radio-call".into()).spawn(move || {
            let mut out: Option<scdash_winvoice::stream::Player> = None;
            // If the sound output doesn't open, or never asks for sound, the voice goes the way every other call goes.
            let (mut since, mut slowly, mut kept) = (std::time::Instant::now(), false, Vec::<f32>::new());
            loop {
                let h = match rx.recv_timeout(std::time::Duration::from_secs(4)) {
                    Ok(h) => h,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        (out, slowly) = (None, false);
                        if !kept.is_empty() {
                            r.radio_call_slowly(&std::mem::take(&mut kept));
                        }
                        continue;
                    }
                    Err(_) => break,
                };
                if !slowly && out.as_ref().is_none_or(|o| o.lost()) {
                    out = scdash_winvoice::stream::Player::open(scdash_core::radiofx::TALK_RATE).map_err(|e| eprintln!("[call] {e}")).ok();
                    (since, slowly) = (std::time::Instant::now(), out.is_none());
                }
                if let Some(o) = &out {
                    o.put(&h.sound, h.last);
                    if o.runs() {
                        kept.clear();
                        continue;
                    }
                    // Until it runs, what came is kept for the other way.
                    slowly = since.elapsed() > std::time::Duration::from_millis(1200);
                }
                kept.extend(&h.sound);
                if slowly {
                    if out.take().is_some() {
                        eprintln!("[call] the sound output never started");
                    }
                    if h.last || kept.len() > scdash_core::radiofx::TALK_RATE as usize * 3 / 2 {
                        r.radio_call_slowly(&std::mem::take(&mut kept));
                    }
                }
            }
        });
        loop {
            let h = running.radio_call_sound().await;
            // Windows plays everything into the cable that Discord listens to: what is private stays silent until that is put right.
            if !hush.load(Ordering::Relaxed) && tx.send(h).is_err() {
                break;
            }
        }
    });
}

/// After an update is installed: save the recap, then start the new version and quit this one.
fn on_restart(app: &AppHandle, running: Arc<Running>) {
    let mut events = running.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(ev) if ev.kind == "restart" => {
                    running.stop().await;
                    // The new version may start now without asking about this one.
                    scdash_core::single::release();
                    // The AppImage starts again by its own file, now the new version.
                    #[cfg(target_os = "linux")]
                    if let Some(file) = scdash_core::update::appimage() {
                        if let Err(e) = scdash_core::update::start_after_exit(&file) {
                            eprintln!("[update] Couldn't start the new version: {e}");
                        }
                        app.exit(0);
                        break;
                    }
                    app.restart();
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });
}

/// The listening thread: listens once per key press, with the built-in recogniser (Moonshine,
/// once downloaded) or the Windows recognizer. Either way only the fixed phrase list is matched.
/// Every step is reported (badge on every page, tray, Copilot page) and a tone marks the start
/// and end of listening.
fn start_listener(running: Arc<Running>) -> Arc<Voice> {
    let (tx, rx) = mpsc::channel::<()>();
    let busy = Arc::new(AtomicBool::new(false));
    let busy2 = busy.clone();
    let rt = running.clone();
    start_kill_listener(running.clone(), busy.clone());
    std::thread::Builder::new()
        .name("speech-in".into())
        .spawn(move || {
            let running = rt;
            let cue = scdash_winvoice::Speaker::new();
            let (up, down) = (tone(880.0, 90), tone(560.0, 90));
            // Commands plus the answers to "did you mean" (one, two, three, cancel).
            let phrases: Vec<&str> = PHRASES.iter().map(|(p, _)| *p).chain(scdash_core::listen::CHOICES.iter().map(|(c, _)| *c)).collect();
            let builtin = running.listener();
            let mut windows: Option<Result<scdash_winvoice::Listener, String>> = None;
            for () in rx {
                let use_builtin = (running.settings().listen_engine == "builtin" || cfg!(target_os = "linux")) && builtin.ready();
                if use_builtin {
                    let b = builtin.clone();
                    std::thread::spawn(move || b.warm());
                }
                cue.play_wav(up.clone());
                // Let the start tone finish before the microphone opens, so it isn't heard as speech.
                std::thread::sleep(std::time::Duration::from_millis(350));
                let (choosing, naming, far) = (running.choosing(), running.naming(), running.asks_distance());
                let attempt: Result<scdash_core::VoiceAttempt, String> = if use_builtin {
                    // With the local AI allowed to answer, a press may also be a question.
                    let talk = running.talk();
                    let teach = running.teaching();
                    if let Some(p) = &teach {
                        running.ptt("listening", &format!("Say: {p}"));
                        let r = scdash_winvoice::record_phrase(4.0, 6.0).and_then(|r| builtin.teach(p, &scdash_tts_resample(&r)));
                        cue.play_wav(down.clone());
                        running.taught(p, r);
                        busy2.store(false, Ordering::SeqCst);
                        continue;
                    }
                    running.ptt("listening", if far && !choosing { "Say how many kilometres away it is" } else if naming && !choosing { "Say the name of the spot, or no" } else if choosing { "Say a command, or the number of an option" } else if talk { "Say a command or ask a question" } else { "Built-in recogniser: say one command" });
                    scdash_winvoice::record_phrase(4.0, if talk { 12.0 } else { 6.0 }).and_then(|r| {
                        cue.play_wav(down.clone());
                        not_silent(&r)?;
                        running.ptt("thinking", &format!("Heard sound on {}", r.mic));
                        let audio = scdash_tts_resample(&r);
                        builtin.hear_detail(&audio, choosing || naming, talk).map(|h| scdash_core::VoiceAttempt {
                            engine: "built-in".into(),
                            heard: h.heard,
                            top: h.top.into_iter().map(|(p, s)| (p, Some(s))).collect(),
                            had_speech: h.had_speech,
                            said: h.said,
                        })
                    })
                } else {
                    running.ptt("listening", if cfg!(windows) { "Windows speech: say one command" } else { "One moment" });
                    let l = windows.get_or_insert_with(|| scdash_winvoice::Listener::new(&phrases));
                    let r = match l {
                        Ok(l) => l.listen(),
                        Err(e) => Err(e.clone()),
                    };
                    cue.play_wav(down.clone());
                    r.map(|r| scdash_core::VoiceAttempt {
                        engine: "Windows speech".into(),
                        heard: r.text,
                        top: r.alternates.into_iter().map(|p| (p, None)).collect(),
                        had_speech: r.had_speech,
                        said: None,
                    })
                };
                let rt = running.clone();
                tauri::async_runtime::block_on(async move {
                    match attempt {
                        Ok(a) => rt.voice_attempt(a).await,
                        Err(e) => {
                            eprintln!("[voice] {e}");
                            rt.ptt("error", &e);
                            rt.say(&e);
                        }
                    }
                });
                busy2.store(false, Ordering::SeqCst);
            }
        })
        .expect("listening thread");
    Arc::new(Voice { listen: tx, busy, since: std::sync::Mutex::new(std::time::Instant::now()), running })
}

/// Keeps the microphone open for the player's kill words, only while that is wanted (switched on, and a contract is
/// tracked or a squad session is open). What isn't one of the words is dropped at once. Push-to-talk goes first.
fn start_kill_listener(running: Arc<Running>, busy: Arc<AtomicBool>) {
    let listen = running.listener();
    let run = move || loop {
        if !running.kills_wanted() {
            running.kill_mic("off", "");
            std::thread::sleep(std::time::Duration::from_secs(1));
            continue;
        }
        let mut ear: Option<scdash_core::kills::Ear> = None;
        let r = scdash_winvoice::listen_open(&|| running.kills_wanted(), &mut |sound, rate| {
            running.kill_mic("on", "");
            ear.get_or_insert_with(|| scdash_core::kills::Ear::new(rate)).feed(sound, |speech| {
                if busy.load(Ordering::SeqCst) {
                    return;
                }
                let ms = speech.len() as i64 * 1000 / rate.max(1) as i64;
                match listen.words(&scdash_core::listen::to_16k(&speech, rate, 1)) {
                    Ok(Some(said)) => tauri::async_runtime::block_on(running.overheard(&said, ms)),
                    Ok(None) => {}
                    Err(e) => eprintln!("[kills] {e}"),
                }
            });
        });
        if let Err(e) = r {
            running.kill_mic("error", &e);
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
    };
    std::thread::Builder::new().name("kill-words".into()).spawn(run).expect("kill words thread");
}

/// Follows the "always on top" setting while the app runs.
fn keep_on_top(app: &AppHandle, running: Arc<Running>) {
    let mut events = running.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(ev) if ev.kind == "window" => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.set_always_on_top(running.always_on_top());
                    }
                }
                // Asked from the command line (Linux): some desktops have no tray.
                Ok(ev) if ev.kind == "window_show" => show_window(&app),
                Ok(ev) if ev.kind == "window_quit" => app.exit(0),
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });
}

/// Overlays over the game, for players with one monitor: each chosen OBS overlay in its own
/// see-through, borderless, always-on-top window. Locked, the windows ignore the mouse (clicks go
/// to the game) and never take focus. "Move overlays" opens the arranging screen over them.
/// They are ordinary windows of this app: nothing touches the game itself. They show over the game
/// in Borderless (windowed) mode, not in exclusive Fullscreen.
#[cfg(not(target_os = "linux"))]
fn sync_ingame(app: &AppHandle, running: &Arc<Running>, port: u16) {
    let v = running.ingame();
    // Only while overlays are on, so the keys stay free for other programs otherwise.
    set_ingame_key(app, running, if v["enabled"] == true { v["hotkey"].as_str().unwrap_or("Ctrl+Shift+O") } else { "" });
    let enabled = v["enabled"] == true;
    let editing = v["editing"] == true;
    let items = v["items"].as_array().cloned().unwrap_or_default();
    let wanted: Vec<String> = if enabled { items.iter().filter_map(|i| i["w"].as_str()).map(|w| format!("ov-{w}")).collect() } else { Vec::new() };
    for (label, w) in app.webview_windows() {
        if label.starts_with("ov-") && !wanted.contains(&label) {
            let _ = w.destroy();
        }
    }
    if !enabled {
        return;
    }
    for it in items {
        let Some(name) = it["w"].as_str() else { continue };
        let label = format!("ov-{name}");
        let query = it["query"].as_str().unwrap_or("");
        // "localhost" (not 127.0.0.1): the overlay windows get their own set of connections, so
        // they don't use up the 6 the dashboard window may open to the app.
        let url = format!("http://localhost:{port}/overlay/view.html?{query}{}ingame=1", if query.is_empty() { "" } else { "&" });
        let (x, y) = (it["x"].as_f64().unwrap_or(40.0), it["y"].as_f64().unwrap_or(120.0));
        let (width, height) = (it["width"].as_f64().unwrap_or(620.0), it["height"].as_f64().unwrap_or(200.0));
        let w = match app.get_webview_window(&label) {
            Some(w) => {
                if w.url().map(|u| u.as_str() != url).unwrap_or(true) {
                    if let Ok(u) = url.parse() {
                        let _ = w.navigate(u);
                    }
                }
                if !editing {
                    let k = screen_scale(app, x + width / 2.0, y + height / 2.0);
                    let _ = w.set_position(tauri::PhysicalPosition::new((x * k).round() as i32, (y * k).round() as i32));
                    let _ = w.set_size(tauri::PhysicalSize::new((width * k).round() as u32, (height * k).round() as u32));
                }
                w
            }
            None => {
                let Ok(u) = url.parse() else { continue };
                let built = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(u))
                    .title(format!("SC overlay: {name}"))
                    .transparent(true)
                    .decorations(false)
                    .shadow(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .focused(false)
                    .resizable(false)
                    .position(x, y)
                    .inner_size(width, height)
                    .min_inner_size(60.0, 30.0)
                    .disable_drag_drop_handler()
                    .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                    .build();
                match built {
                    Ok(w) => w,
                    Err(e) => {
                        eprintln!("[overlay] couldn't open {label}: {e}");
                        continue;
                    }
                }
            }
        };
        let _ = w.set_ignore_cursor_events(true);
        let _ = w.set_always_on_top(true);
        let key = serde_json::to_string(v["hotkey"].as_str().unwrap_or("")).unwrap_or_default();
        let _ = w.eval(format!("window.scdashIngame && window.scdashIngame({editing}, {key}, {})", it["scale"].as_f64().unwrap_or(0.0)));
    }
    if editing {
        open_board(app, running, port);
    } else {
        close_board(app);
    }
}

/// How many screen pixels one of ours is on the screen that has this place.
#[cfg(not(target_os = "linux"))]
fn screen_scale(app: &AppHandle, x: f64, y: f64) -> f64 {
    let all = app.available_monitors().unwrap_or_default();
    let on = all.iter().find(|m| on_screen(m, x, y)).map(|m| m.scale_factor());
    on.or_else(|| Some(app.primary_monitor().ok()??.scale_factor())).unwrap_or(1.0)
}

/// The screens in the numbers the overlays are saved in, the main one first.
#[cfg(not(target_os = "linux"))]
fn screens(app: &AppHandle) -> Vec<[f64; 4]> {
    let main = app.primary_monitor().ok().flatten().map(|m| *m.position());
    let mut all = app.available_monitors().unwrap_or_default();
    all.sort_by_key(|m| Some(*m.position()) != main);
    all.iter().map(|m| (m.scale_factor(), m.position(), m.size())).filter(|(_, _, s)| s.width > 0 && s.height > 0).map(|(k, p, s)| [p.x as f64 / k, p.y as f64 / k, s.width as f64 / k, s.height as f64 / k]).collect()
}

/// A game can switch the screen to another resolution when it starts or ends: the overlays follow.
#[cfg(not(target_os = "linux"))]
fn watch_screens(app: AppHandle, running: Arc<Running>) {
    std::thread::spawn(move || {
        let mut last = Vec::new();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let (a, r) = (app.clone(), running.clone());
            let (tell, told) = std::sync::mpsc::channel();
            let was = last.clone();
            let asked = app.run_on_main_thread(move || {
                let now = screens(&a);
                if !was.is_empty() && now != was {
                    // The arranging screen has the old size. It opens again with the new one.
                    if let Some(board) = a.get_webview_window("board") {
                        let _ = board.destroy();
                    }
                }
                r.ingame_screens(now.clone());
                let _ = tell.send(now);
            });
            if asked.is_err() {
                return;
            }
            match told.recv() {
                Ok(now) => last = now,
                Err(_) => return,
            }
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn on_screen(m: &tauri::Monitor, x: f64, y: f64) -> bool {
    let (k, p, s) = (m.scale_factor(), m.position(), m.size());
    let (px, py) = (x * k - p.x as f64, y * k - p.y as f64);
    px >= 0.0 && py >= 0.0 && px < s.width as f64 && py < s.height as f64
}

/// The arranging screen (web/overlay/board.html): one window over the whole screen that shows every
/// overlay at its real size and takes the mouse, so the pointer is free everywhere.
#[cfg(not(target_os = "linux"))]
fn open_board(app: &AppHandle, running: &Running, port: u16) {
    if app.get_webview_window("board").is_some() {
        return;
    }
    let items = running.ingame()["items"].as_array().cloned().unwrap_or_default();
    // The screen with most of the overlays.
    let count = |m: &tauri::Monitor| {
        let n = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0);
        items.iter().filter(|i| on_screen(m, n(&i["x"]) + n(&i["width"]) / 2.0, n(&i["y"]) + n(&i["height"]) / 2.0)).count()
    };
    let best = app.available_monitors().unwrap_or_default().into_iter().max_by_key(|m| count(m)).filter(|m| count(m) > 0);
    let Some(m) = best.or_else(|| app.primary_monitor().ok().flatten()) else { return };
    let (k, at, size) = (m.scale_factor(), *m.position(), *m.size());
    let (x, y) = (at.x as f64 / k, at.y as f64 / k);
    let Ok(url) = format!("http://localhost:{port}/overlay/board.html?x={x}&y={y}").parse() else { return };
    let built = WebviewWindowBuilder::new(app, "board", WebviewUrl::External(url))
        .title("Arrange overlays")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        // `front` puts it in front: tauri's own way can press a key to do that, which the game would get.
        .focused(false)
        .resizable(false)
        .position(x, y)
        .inner_size(size.width as f64 / k, size.height as f64 / k)
        .disable_drag_drop_handler()
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build();
    match built {
        Ok(w) => {
            let _ = w.set_position(at);
            let _ = w.set_size(size);
            #[cfg(windows)]
            if let Ok(h) = w.hwnd() {
                let freed = scdash_winvoice::front::take(h.0 as isize);
                running.ingame_hotkey_error((!freed).then(|| "Last time Windows kept the game in front, so the mouse stayed in the game. If the game runs as administrator, start VerseLink as administrator too.".into()));
            }
        }
        Err(e) => {
            eprintln!("[overlay] couldn't open the arranging screen: {e}");
            running.ingame_set_editing(false);
        }
    }
}

/// Puts the game back in front, then closes the arranging screen.
#[cfg(not(target_os = "linux"))]
fn close_board(app: &AppHandle) {
    let Some(board) = app.get_webview_window("board") else { return };
    #[cfg(windows)]
    {
        let mut windows = overlay_windows(app);
        windows.extend(board.hwnd().ok().map(|h| h.0 as isize));
        scdash_winvoice::front::give_back(&windows);
    }
    let _ = board.destroy();
}

/// The window handles of the overlays over the game.
#[cfg(windows)]
fn overlay_windows(app: &AppHandle) -> Vec<isize> {
    app.webview_windows().iter().filter(|(label, _)| label.starts_with("ov-")).filter_map(|(_, w)| Some(w.hwnd().ok()?.0 as isize)).collect()
}

/// The overlay hotkey was pressed: opens the arranging screen and frees the mouse from the game, or
/// closes it, which gives the game the mouse back.
#[cfg(not(target_os = "linux"))]
fn overlay_key_pressed(app: &AppHandle) {
    let Some(server) = app.try_state::<Server>() else { return };
    toggle_moving(&server.0);
    // Windows allows this best right now, and the arranging screen takes a moment to open.
    #[cfg(windows)]
    if server.0.ingame()["editing"] == true {
        if let Some(handle) = overlay_windows(app).first() {
            scdash_winvoice::front::take(*handle);
        }
    }
}

#[cfg(target_os = "linux")]
fn sync_ingame(_app: &AppHandle, running: &Arc<Running>, port: u16) {
    linux_overlay::sync(running, port);
}

/// (Re)registers the overlay hotkey when the player picks another one.
#[cfg(not(target_os = "linux"))]
fn set_ingame_key(app: &AppHandle, running: &Running, key: &str) {
    let Some(state) = app.try_state::<IngameKey>() else { return };
    let mut cur = state.now.lock().unwrap();
    if cur.as_ref().is_some_and(|(k, _)| k == key) {
        return;
    }
    if let Some((_, old)) = cur.take() {
        let _ = app.global_shortcut().unregister(old);
    }
    if key.is_empty() {
        running.ingame_hotkey_error(None);
        return;
    }
    match key.parse::<Shortcut>() {
        Ok(sc) => match app.global_shortcut().register(sc) {
            Ok(()) => {
                *cur = Some((key.to_owned(), sc));
                running.ingame_hotkey_error(None);
            }
            Err(e) => {
                eprintln!("[overlay] hotkey {key}: {e}");
                running.ingame_hotkey_error(Some(format!("{key} is used by another program too, so it may not free the mouse. Pick another.")));
            }
        },
        Err(_) => running.ingame_hotkey_error(Some(format!("{key} isn't a key combination I know. Pick another."))),
    }
}

/// Keeps the overlay windows in step with the Overlays page and the tray menu.
fn follow_ingame(app: &AppHandle, running: Arc<Running>) {
    let port = running.addr.port();
    #[cfg(not(target_os = "linux"))]
    {
        running.ingame_screens(screens(app));
        watch_screens(app.clone(), running.clone());
    }
    sync_ingame(app, &running, port);
    let mut events = running.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(ev) if ev.kind == "ingame" => {
                    let (a, r) = (app.clone(), running.clone());
                    let _ = app.run_on_main_thread(move || sync_ingame(&a, &r, port));
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });
}

/// The Copilot page's "Listen now" button: the same as one key press.
fn on_listen_button(running: Arc<Running>, voice: Arc<Voice>) {
    let mut events = running.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(ev) if ev.kind == "ptt_press" => voice.press("Listen now button"),
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });
}

/// Unlocks the overlays over the game for moving, or locks them again.
fn toggle_moving(running: &Running) {
    let ig = running.ingame();
    if ig["enabled"] == true && (ig["editing"] == true || ig["items"].as_array().is_some_and(|a| !a.is_empty())) {
        running.ingame_set_editing(ig["editing"] != true);
    }
}

/// The key watcher saw the overlay hotkey too. Normally Windows tells us about it as a hotkey at the
/// same moment; if the game or another program keeps that from us, this press does the same.
#[cfg(not(target_os = "linux"))]
fn overlay_key_backup(app: AppHandle) {
    let pressed = std::time::Instant::now();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        // A little earlier counts too: the two can arrive in either order.
        let early = std::time::Duration::from_millis(100);
        let a = app.clone();
        // Asked on the main thread, where the hotkey arrives, so a busy moment can't make it count twice.
        let _ = app.run_on_main_thread(move || {
            let told = a.try_state::<IngameKey>().is_some_and(|k| k.seen.lock().unwrap().is_some_and(|t| t + early >= pressed));
            if !told {
                overlay_key_pressed(&a);
            }
        });
    });
}

/// Watches the push-to-talk key. On Windows a keyboard and mouse watcher sees the key even while
/// the game has focus, doesn't take it from the game or clash with other programs' hotkeys, and
/// follows a key change on the Copilot page at once. If it can't start, a normal hotkey is used.
fn watch_push_to_talk(app: &AppHandle, running: Arc<Running>, voice: Arc<Voice>) {
    let key = running.settings().voice_key;
    if scdash_winvoice::KeySpec::parse(&key).is_none() {
        running.ptt_setup("", Some(format!("Push-to-talk key {key} isn't a key I know. Pick another on the Copilot page.")));
    }
    running.on_press_keys(Arc::new(|k: &str| scdash_winvoice::press_shortcut(k)));
    let (r, v) = (running.clone(), voice.clone());
    #[cfg(not(target_os = "linux"))]
    let a = app.clone();
    match scdash_winvoice::watch_keys(move |p| {
        // A key of the squad never wakes the copilot too.
        let hit = |spec: &str| scdash_winvoice::KeySpec::parse(spec).is_some_and(|k| k.matches(&p));
        if let Some(name) = p.name() {
            r.radio_saw(&name, hit);
        }
        if hit(&r.settings().voice_key) && r.radio_key(hit).is_none() && r.radio_extra_key(hit).is_none() {
            v.press("Push-to-talk key");
        }
        // The player saved a video with their own recorder: save the same minute here.
        if scdash_winvoice::KeySpec::parse(&r.replay_key()).is_some_and(|k| k.matches(&p)) {
            let r = r.clone();
            tauri::async_runtime::spawn(async move { r.replay_key_pressed().await });
        }
        // The player's own keys for marks on our map. The game sees the key too; we never press one.
        if let Some(k) = r.mark_key(|spec| scdash_winvoice::KeySpec::parse(spec).is_some_and(|k| k.matches(&p))) {
            let r = r.clone();
            tauri::async_runtime::spawn(async move { r.mark_pressed(k).await });
        }
        // A radio call (experimental): one press says one line. The game gets no press from it.
        if let Some(id) = r.radio_key(|spec| scdash_winvoice::KeySpec::parse(spec).is_some_and(|k| k.matches(&p))) {
            let r = r.clone();
            tauri::async_runtime::spawn(async move { r.radio_pressed(id).await });
        }
        match r.radio_extra_key(|spec| scdash_winvoice::KeySpec::parse(spec).is_some_and(|k| k.matches(&p))) {
            Some(scdash_core::RadioKey::Hail(a)) => {
                let r = r.clone();
                tauri::async_runtime::spawn(async move { r.radio_hail(a).await });
            }
            Some(scdash_core::RadioKey::Direct) => {
                let r = r.clone();
                tauri::async_runtime::spawn(async move { r.radio_direct().await });
            }
            Some(scdash_core::RadioKey::Kill) => r.radio_kill(),
            Some(scdash_core::RadioKey::Card) => {
                let r = r.clone();
                tauri::async_runtime::spawn(async move { r.radio_card().await });
            }
            Some(scdash_core::RadioKey::Scene(id)) => {
                let r = r.clone();
                tauri::async_runtime::spawn(async move { r.radio_scene(id).await });
            }
            Some(scdash_core::RadioKey::Order(id)) => {
                let r = r.clone();
                tauri::async_runtime::spawn(async move { r.radio_order(id).await });
            }
            Some(scdash_core::RadioKey::Landing) => {
                let r = r.clone();
                tauri::async_runtime::spawn(async move { r.radio_landing().await });
            }
            Some(scdash_core::RadioKey::Place) => r.radio_switch_place(),
            Some(scdash_core::RadioKey::Talk(_)) => talk_on_radio(r.clone(), Some(p.vk)),
            None => {}
        }
        #[cfg(target_os = "linux")]
        if scdash_winvoice::KeySpec::parse(r.ingame()["hotkey"].as_str().unwrap_or("Ctrl+Shift+O")).is_some_and(|k| k.matches(&p)) {
            toggle_moving(&r);
        }
        #[cfg(not(target_os = "linux"))]
        if r.ingame()["enabled"] == true && scdash_winvoice::KeySpec::parse(r.ingame()["hotkey"].as_str().unwrap_or("Ctrl+Shift+O")).is_some_and(|k| k.matches(&p)) {
            overlay_key_backup(a.clone());
        }
    }) {
        Ok(()) => {
            if scdash_winvoice::KeySpec::parse(&key).is_some() {
                running.ptt_setup("keyboard watcher", None);
            }
            return;
        }
        Err(e) => eprintln!("[voice] {e}"),
    }
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        running.ptt_setup("", Some("Keys can't be watched here (no X11 or XWayland). In your desktop's keyboard shortcuts, set a key to run: sc-telemetry-dashboard --talk".into()));
        running.ingame_hotkey_error(Some("Keys can't be watched here. In your desktop's keyboard shortcuts, set a key to run: sc-telemetry-dashboard --move-overlays".into()));
    }
    #[cfg(not(target_os = "linux"))]
    match key.parse::<Shortcut>() {
        Ok(sc) => match app.global_shortcut().register(sc) {
            Ok(()) => running.ptt_setup("hotkey", None),
            Err(e) => {
                eprintln!("[voice] {e}");
                let msg = format!("Push-to-talk key {key} is taken by another program. Pick another on the Copilot page.");
                running.ptt_setup("hotkey", Some(msg.clone()));
                running.say(&msg);
            }
        },
        Err(_) => {
            let msg = format!("Push-to-talk key {key} isn't a key I know. Pick another on the Copilot page.");
            running.ptt_setup("", Some(msg.clone()));
            running.say(&msg);
        }
    }
}

/// The microphone of a direct call, open until the call ends or the player mutes it. What is said there is kept nowhere.
fn call_mic(running: Arc<Running>) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::SeqCst) {
        return;
    }
    let started = std::thread::Builder::new().name("call-mic".into()).spawn(move || {
        loop {
            if !running.radio_call_open() {
                OPEN.store(false, Ordering::SeqCst);
                // Muted and opened again at this very moment: then it goes on.
                if !running.radio_call_open() || OPEN.swap(true, Ordering::SeqCst) {
                    break;
                }
            }
            let r = &running;
            let heard = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scdash_winvoice::listen_picked(&r.radio_mic().input, &|| r.radio_call_open(), &mut |sound, rate, mic| r.radio_call_hears(sound, rate, mic))));
            if let Err(e) = heard.unwrap_or_else(|_| Err("The microphone stopped working.".into())) {
                running.radio_call_deaf(&e);
            }
        }
    });
    if started.is_err() {
        OPEN.store(false, Ordering::SeqCst);
    }
}

/// The player's own voice for the radio: the microphone is open only while they hold their key, or the button on the Squad page.
fn talk_on_radio(running: Arc<Running>, vk: Option<u32>) {
    use std::sync::atomic::AtomicU64;
    /// The number of the message now, 0 for none, when it began, and whether its microphone hears.
    static NOW: std::sync::Mutex<Option<(u64, std::time::Instant, bool)>> = std::sync::Mutex::new(None);
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = || NOW.lock().unwrap_or_else(|e| e.into_inner());
    // In a direct call with an open microphone the other hears the player already.
    if running.radio_call_open() {
        return;
    }
    let longest = if running.radio_in_call() { 120.0 } else { 20.0 };
    let id = LAST.fetch_add(1, Ordering::SeqCst) + 1;
    {
        let mut n = now();
        // One at a time. But a microphone that never opens, or never ends, must not keep the key dead for good.
        if n.is_some_and(|(_, at, open)| at.elapsed().as_secs_f32() < if open { 130.0 } else { 4.0 }) {
            return;
        }
        *n = Some((id, std::time::Instant::now(), false));
    }
    let started = std::thread::Builder::new().name("radio-talk".into()).spawn(move || {
        let r = running.clone();
        let mine = || now().is_some_and(|n| n.0 == id);
        r.radio_talking(serde_json::json!({ "phase": "opening" }));
        let recorded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scdash_winvoice::record_while(
            &r.radio_mic().input,
            &|| mine() && vk.map_or_else(|| r.radio_mouth(), |vk| scdash_winvoice::held(vk).unwrap_or(false)),
            longest,
            &mut |mic| {
                if let Some(n) = now().as_mut().filter(|n| n.0 == id) {
                    n.2 = true;
                }
                r.radio_blip(false);
                r.radio_talking(serde_json::json!({ "phase": "open", "mic": mic }));
            },
            &mut |sound, rate| r.radio_talk_level(sound, rate),
        )));
        // A later press took over.
        if !mine() {
            return;
        }
        *now() = None;
        let sound = recorded.unwrap_or_else(|_| Err("Your microphone stopped. Press the key again.".into()));
        let sound = sound.map(|s| scdash_core::Spoken { samples: s.samples, rate: s.rate, mic: s.mic });
        tauri::async_runtime::spawn(async move { running.radio_talk(sound).await });
    });
    if started.is_err() {
        *now() = None;
    }
}

/// An error that says what to check, when the microphone sent nothing at all.
fn not_silent(r: &scdash_winvoice::Recording) -> Result<(), String> {
    if r.peak() >= 0.002 {
        return Ok(());
    }
    Err(format!(
        "The microphone ({}) sent only silence. {}",
        r.mic,
        if cfg!(windows) {
            "In Windows Settings, Privacy and security, Microphone, allow desktop apps to use it, and check it isn't muted or the wrong default device."
        } else {
            "Check in your sound settings that it isn't muted or the wrong default device."
        }
    ))
}

fn scdash_tts_resample(r: &scdash_winvoice::Recording) -> Vec<f32> {
    scdash_core::listen::to_16k(&r.samples, r.rate, r.channels)
}

/// Opens a link in the player's normal browser.
fn open_in_browser(url: &str) {
    #[cfg(target_os = "linux")]
    {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        scdash_core::system_libraries(&mut c);
        if let Ok(mut child) = c.spawn() {
            std::thread::spawn(move || child.wait());
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = tauri_plugin_opener::open_url(url, None::<&str>);
}

/// Brings the dashboard window back from the tray.
fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        // Awake again before it is seen (see the close button below).
        #[cfg(windows)]
        let _ = AsRef::<tauri::Webview>::as_ref(&w).show();
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// The tray menu: status lines (display only), then Open and Quit.
type TrayChecks = (CheckMenuItem<Wry>, CheckMenuItem<Wry>, CheckMenuItem<Wry>);

fn tray_menu(app: &AppHandle, lines: &[String], running: &Running) -> tauri::Result<(Menu<Wry>, Vec<MenuItem<Wry>>, TrayChecks)> {
    let on_top = running.always_on_top();
    let ig = running.ingame();
    let info: Vec<MenuItem<Wry>> = lines.iter().enumerate().map(|(i, l)| MenuItem::with_id(app, format!("info{i}"), l, false, None::<&str>)).collect::<Result<_, _>>()?;
    let sep = PredefinedMenuItem::separator(app)?;
    let open = MenuItem::with_id(app, "open", "Open dashboard", true, None::<&str>)?;
    let updates = MenuItem::with_id(app, "about", "Version and updates", true, None::<&str>)?;
    let top = CheckMenuItem::with_id(app, "ontop", "Always on top", true, on_top, None::<&str>)?;
    let ov = CheckMenuItem::with_id(app, "ingame", "Overlays over the game", true, ig["enabled"] == true, None::<&str>)?;
    let mv = CheckMenuItem::with_id(app, "ingame-move", "Move overlays (unlock)", ig["enabled"] == true, ig["editing"] == true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit VerseLink", true, None::<&str>)?;
    let mut items: Vec<&dyn IsMenuItem<Wry>> = info.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect();
    items.extend([&sep as &dyn IsMenuItem<Wry>, &open, &top, &ov, &mv, &updates, &sep2, &quit]);
    Ok((Menu::with_items(app, &items)?, info, (top, ov, mv)))
}

/// Tray icon by the clock: status in the tooltip and menu, refreshed every few seconds.
fn start_tray(app: &AppHandle, running: Arc<Running>, base: String) -> tauri::Result<()> {
    let lines = running.tray_lines();
    let (menu, info, top) = tray_menu(app, &lines, &running)?;
    let base2 = base.clone();
    let running2 = running.clone();
    let tray: TrayIcon<Wry> = TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("app icon"))
        .tooltip("VerseLink")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, ev| match ev.id().as_ref() {
            "open" => show_window(app),
            "ontop" => running2.set_always_on_top(!running2.always_on_top()),
            "ingame" => running2.ingame_set_enabled(running2.ingame()["enabled"] != true),
            "ingame-move" => running2.ingame_set_editing(running2.ingame()["editing"] != true),
            "about" => {
                if let Some(w) = app.get_webview_window("main") {
                    if let Ok(u) = format!("{base2}/about/#update").parse() {
                        let _ = w.navigate(u);
                    }
                }
                show_window(app);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_window(tray.app_handle());
            }
        })
        .build(app)?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut shown = lines;
        let mut info = info;
        let mut top = top;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            let _ = top.0.set_checked(running.always_on_top());
            let ig = running.ingame();
            let _ = top.1.set_checked(ig["enabled"] == true);
            let _ = top.2.set_checked(ig["editing"] == true);
            let _ = top.2.set_enabled(ig["enabled"] == true);
            let lines = running.tray_lines();
            if lines == shown {
                continue;
            }
            // Windows keeps tooltips under 128 characters.
            let tip: String = format!("VerseLink\n{}", lines.join("\n")).chars().take(127).collect();
            let _ = tray.set_tooltip(Some(&tip));
            if lines.len() == shown.len() {
                for (item, text) in info.iter().zip(&lines) {
                    let _ = item.set_text(text);
                }
            } else if let Ok((menu, items, t)) = tray_menu(&app, &lines, &running) {
                let _ = tray.set_menu(Some(menu));
                info = items;
                top = t;
            }
            shown = lines;
        }
    });
    Ok(())
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        linux_commands::run();
        linux_overlay::choose_backend();
    }
    // Two copies would talk over each other and overwrite each other's saved files.
    if !scdash_core::single::only_copy(&options().data_dir) {
        return;
    }
    let builder = tauri::Builder::default();
    #[cfg(not(target_os = "linux"))]
    let builder = builder
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    // The overlay hotkey: unlock the overlays over the game for moving, or lock them.
                    let is_overlay_key = app.try_state::<IngameKey>().is_some_and(|k| k.now.lock().unwrap().as_ref().is_some_and(|(_, sc)| sc == shortcut));
                    if is_overlay_key {
                        if let Some(k) = app.try_state::<IngameKey>() {
                            *k.seen.lock().unwrap() = Some(std::time::Instant::now());
                        }
                        overlay_key_pressed(app);
                        return;
                    }
                    if let Some(v) = app.try_state::<Arc<Voice>>() {
                        // One press, one phrase.
                        v.press("Push-to-talk hotkey");
                    }
                })
                .build(),
        );
    builder
        .setup(|app| {
            let opts = options();
            let opts_dir = opts.data_dir.clone();
            // The player's port, so bookmarks and OBS sources keep working; a spare one if it is taken
            // (for example by the command-line version).
            let running = tauri::async_runtime::block_on(start(Options { any_port: true, ..opts }))?;
            let running = Arc::new(running);
            scdash_core::single::serving(&opts_dir, running.addr.port());
            let url = format!("http://127.0.0.1:{}/dashboard/", running.addr.port());
            let hush = Arc::new(AtomicBool::new(false));
            start_speech(running.clone(), hush.clone());
            play_calls(running.clone(), hush.clone());
            #[cfg(windows)]
            radio_mic::start(running.clone(), hush);
            #[cfg(not(windows))]
            drop(hush);
            let voice = start_listener(running.clone());
            #[cfg(target_os = "linux")]
            running.set_recorder(Box::new(|seconds| {
                let r = scdash_winvoice::record_phrase(seconds, seconds)?;
                not_silent(&r)?;
                Ok(scdash_tts_resample(&r))
            }));
            app.manage(voice.clone());
            on_listen_button(running.clone(), voice.clone());
            watch_push_to_talk(app.handle(), running.clone(), voice);
            start_tray(app.handle(), running.clone(), format!("http://127.0.0.1:{}", running.addr.port()))?;
            on_restart(app.handle(), running.clone());
            // Always on top: saved setting, changed from any page's pin button or the tray menu.
            let on_top = running.window_attach();
            let running_top = running.clone();
            app.manage(Server(running));
            #[cfg(not(target_os = "linux"))]
            app.manage(IngameKey::default());
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.parse()?))
                .title(format!("VerseLink v{}", env!("CARGO_PKG_VERSION")))
                .inner_size(1440.0, 920.0)
                .min_inner_size(1000.0, 640.0)
                // Let the pages handle dragging themselves (Dashboard panels).
                .disable_drag_drop_handler()
                // Links to other sites (donation page, docs) open in the normal browser.
                .on_navigation(|url| {
                    let local = matches!(url.host_str(), Some("127.0.0.1") | Some("localhost"));
                    if !local && (url.scheme() == "https" || url.scheme() == "http") {
                        open_in_browser(url.as_str());
                    }
                    local
                })
                // Links that ask for a new window (Spectrum, donation page): the normal browser,
                // so the player signs in on the real site, never inside this app.
                .on_new_window(|url, _features| {
                    if url.scheme() == "https" || url.scheme() == "http" {
                        open_in_browser(url.as_str());
                    }
                    tauri::webview::NewWindowResponse::Deny
                })
                .always_on_top(on_top)
                .build()?;
            keep_on_top(app.handle(), running_top.clone());
            follow_ingame(app.handle(), running_top);
            Ok(())
        })
        // Closing the window keeps the app in the tray (alerts and voice keep working);
        // Quit in the tray menu ends it.
        .on_window_event(|window, event| {
            if let Some(name) = window.label().strip_prefix("ov-") {
                // Closing an overlay window takes that overlay off the game.
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if let Some(s) = window.try_state::<Server>() {
                        s.0.ingame_remove(name);
                    }
                }
                return;
            }
            // Alt+F4 on the arranging screen: the same as Done.
            if window.label() == "board" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if let Some(s) = window.try_state::<Server>() {
                        s.0.ingame_set_editing(false);
                    }
                }
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                // Hiding the window alone leaves WebView2 drawing the page. Told that it is hidden, the page
                // stops drawing and takes one frame a second (web/common.js). Music plays on.
                #[cfg(windows)]
                if let Some(w) = window.app_handle().get_webview_window(window.label()) {
                    let _ = AsRef::<tauri::Webview>::as_ref(&w).hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("couldn't start the app")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // Save the session recap, stop the game connection and any squad session we host.
                let r = app.state::<Server>().0.clone();
                tauri::async_runtime::block_on(async move { r.stop().await });
            }
        });
}
