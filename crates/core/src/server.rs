//! The local dashboard server: the web pages, the live frame stream (Server-Sent Events), game
//! control presses, squad sessions and Discord posts. It listens on 127.0.0.1 by default.

use std::{
    convert::Infallible,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{header, HeaderMap, StatusCode, Uri},
    response::{
        sse::{Event as SseEvent, KeepAlive, Sse},
        IntoResponse, Redirect, Response,
    },
    routing::{get, post},
    Json, Router,
};
use futures_util::{stream, Stream, StreamExt};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;
use tokio_stream::wrappers::{errors::BroadcastStreamRecvError, BroadcastStream};

use crate::{
    org::{self, Discord, StatusInput},
    source::{Hub, LiveSource, MockSource, ReplaySource, Source},
    squad::{SquadHost, SquadMember, SQUAD_PORT},
};

#[derive(RustEmbed)]
#[folder = "../../web"]
struct Web;

#[derive(Debug, Clone)]
pub enum Mode {
    Live,
    Mock,
    Replay(PathBuf),
}

#[derive(Debug, Clone)]
pub struct Options {
    pub mode: Mode,
    pub port: u16,
    /// The desktop app: the port the player picked for OBS (else 8642) instead of `port`, or a spare one if that is taken.
    pub any_port: bool,
    pub host: IpAddr,
    pub game: String,
    pub speed: f64,
    /// Mock mode: seconds into the journey to start at.
    pub start_s: f64,
    pub looping: bool,
    pub record: Option<PathBuf>,
    pub passphrase: Option<String>,
    pub config_path: PathBuf,
    /// Where session recaps are saved (on this PC only).
    pub data_dir: PathBuf,
    /// Where updates are installed; `None` = the folder of the running program.
    pub install_dir: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Live,
            port: obs::USUAL_PORT,
            any_port: false,
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            game: "127.0.0.1:2942".into(),
            speed: 1.0,
            start_s: 0.0,
            looping: true,
            record: None,
            passphrase: None,
            config_path: org::default_config_path(),
            data_dir: dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("sc-telemetry-dashboard"),
            install_dir: None,
        }
    }
}

enum Squad {
    None,
    Host(SquadHost),
    Member(SquadMember),
}

mod hail_place;
mod marks;
mod naming;
mod roleplay;
mod scenes;
mod trade;
mod footage;
mod layouts;
mod montage;
mod obs;
mod pins;
mod radio;
pub use marks::MarkKey;
pub use radio::{private::Heard, RadioKey, Spoken};

/// Presses a shortcut such as "Ctrl+Shift+S" once, in the desktop app.
pub type PressKeys = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

pub type MicRecorder = Box<dyn Fn(f32) -> Result<Vec<f32>, String> + Send + Sync>;

struct App {
    press_keys: std::sync::Mutex<Option<PressKeys>>,
    footage: crate::footage::Footage,
    /// From the settings, so the key watcher doesn't read the file at every key press.
    replay_key: std::sync::Mutex<String>,
    hub: Arc<Hub>,
    sessions: PathBuf,
    source: Source,
    discord: Discord,
    squad: Mutex<Squad>,
    update: std::sync::Mutex<UpdateState>,
    install_dir: Option<PathBuf>,
    /// Linux: the AppImage file this runs from, which an update replaces.
    appimage: Option<PathBuf>,
    /// The remembered passphrase (encrypted for the account of this user), if the player chose that.
    secret_path: PathBuf,
    data_dir: PathBuf,
    voice: Arc<crate::voice::Voice>,
    listen: Arc<crate::listen::Listen>,
    ai: Arc<crate::ai::Ai>,
    /// Pictures the AI still has to look at (server/pins.rs).
    looking: std::sync::Mutex<pins::Queue>,
    /// Own pictures for the squad radio, and squadmates'.
    portraits: crate::portraits::Portraits,
    /// The words the options on offer are for, to remember them once the player picks.
    voice_meant: std::sync::Mutex<String>,
    /// The phrase the player is teaching their voice for, set by the Copilot page.
    teaching: std::sync::Mutex<Option<(String, std::time::Instant)>>,
    /// Boost turned the fast power plan on by itself (auto mode), so it also turns it off.
    boost_auto_on: std::sync::atomic::AtomicBool,
    /// Push-to-talk as the desktop app reports it: how the key is watched, the last state
    /// (pressed, listening, thinking, heard, nothing, error) and when. Shown on the Copilot page.
    ptt: std::sync::Mutex<Value>,
    /// "Did you mean" options waiting for a new press (and when they were offered).
    voice_pending: std::sync::Mutex<Option<(Vec<String>, std::time::Instant)>>,
    marks: marks::Marks,
    naming: std::sync::Mutex<Option<naming::Naming>>,
    /// The last voice tries, for the voice log on the Copilot page.
    voice_log: std::sync::Mutex<std::collections::VecDeque<Value>>,
    /// Desktop window options: {desktop, alwaysOnTop}. Saved in data_dir/window.json.
    window: std::sync::Mutex<Value>,
    /// Records from the microphone for this many seconds (16 kHz mono), given by the desktop app.
    recorder: std::sync::OnceLock<MicRecorder>,
    /// Tablet access (off by default): a second door for paired devices on the home network.
    tablet: Arc<crate::tablet::Tablet>,
    /// Overlays shown over the game in their own see-through windows (desktop app):
    /// {enabled, editing, items:[{w, query, x, y, width, height}]}. Saved in data_dir/ingame.json.
    ingame: std::sync::Mutex<Value>,
    /// The overlays' colour theme. OBS and the overlay windows can't see the app's own setting
    /// (it lives in the app window's storage), so it is kept here too, in data_dir/overlay-theme.json.
    overlay_theme: std::sync::Mutex<OverlayTheme>,
    /// The fixed links for OBS: their port, and what each overlay shows.
    obs: obs::Obs,
    /// The screens over which the overlays can lie, the main one first (layouts.rs).
    screens: std::sync::Mutex<Vec<layouts::Screen>>,
    /// Where the player sits: a ship's name, layouts::FOOT, or "" outside the game.
    seat: std::sync::Mutex<String>,
    /// Looks linked to ships (shiplook.rs), and the one worn now: {ship, theme, colour}.
    ship_looks: std::sync::Mutex<crate::shiplook::ShipLooks>,
    ship_look: std::sync::Mutex<Value>,
    /// Flight (false) or On foot (true) pressed on the Dashboard, until the next change of seat.
    foot_pick: std::sync::Mutex<Option<bool>>,
    /// Trade data from UEX, asked for only with what the player picks on the Trade page.
    uex: crate::uex::Uex,
    /// What is on board, prices, and the copilot's part in trading (server/trade.rs).
    trade: trade::Desk,
    /// Location bookmarks and the fly-back guide (nav.rs), saved in data_dir/bookmarks.json.
    nav: std::sync::Mutex<crate::nav::Nav>,
    /// Points and titles for mapping and low flying (mapper.rs), saved in data_dir/mapper.json.
    mapper: std::sync::Mutex<crate::mapper::Mapper>,
    /// Roleplay cards: what was shown and said (roleplay.rs).
    roleplay: std::sync::Mutex<crate::roleplay::Desk>,
    /// What the player's character says and does on foot (scenes.rs).
    scenes: scenes::Scenes,
    /// Radio calls and the player's Discord bot (radio.rs), saved in data_dir/radio.json.
    radio: radio::Radio,
    /// The player's own music and when it plays (music.rs), saved in data_dir/music.json.
    music: std::sync::Mutex<crate::music::Music>,
}

/// One push-to-talk try as the recogniser heard it.
#[derive(Debug, Clone, Default)]
pub struct VoiceAttempt {
    /// "built-in" or "Windows speech".
    pub engine: String,
    /// The phrase, when one clearly won.
    pub heard: Option<String>,
    /// The closest phrases, best first, with the built-in recogniser's score when there is one.
    pub top: Vec<(String, Option<f32>)>,
    pub had_speech: bool,
    /// What was said, word for word (only while the local AI may answer questions).
    pub said: Option<String>,
}

/// How long "did you mean" options wait for the answer.
const PENDING_FOR: Duration = Duration::from_secs(30);
/// Closest phrases this far below the accept score are too unlike anything to offer.
const SUGGEST_FLOOR: f32 = crate::listen::SUGGEST_FLOOR;
const NUMBERS: [&str; 9] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];

#[derive(Default, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateState {
    url: String,
    latest: Option<crate::update::Manifest>,
    available: bool,
    checked_ms: i64,
    error: Option<String>,
    /// A newer release on GitHub came without the app's file.
    note: Option<String>,
    /// "checking", "downloading", "installing", "restarting" while busy.
    busy: Option<&'static str>,
}

type St = Arc<App>;

/// A running dashboard.
pub struct Running {
    pub addr: SocketAddr,
    app: St,
    task: tokio::task::JoinHandle<()>,
}

impl Running {
    /// One voice command the player spoke (or typed): at most one action, and a spoken reply.
    pub async fn voice(&self, text: &str) -> Value {
        voice_command(&self.app, text).await
    }

    /// How the desktop app presses the player's recorder shortcut. Used only when the player
    /// presses "Save the last minute" or says it.
    pub fn on_press_keys(&self, f: PressKeys) {
        *self.app.press_keys.lock().unwrap() = Some(f);
    }

    /// The recorder's "save replay" shortcut the player set ("" = none).
    pub fn replay_key(&self) -> String {
        self.app.replay_key.lock().unwrap().clone()
    }

    /// The player pressed that shortcut: save the black box for the same minute.
    pub async fn replay_key_pressed(&self) {
        self.app.footage.key_at.store(wall_ms(), std::sync::atomic::Ordering::Relaxed);
        if let Err((_, e)) = save_replay(&self.app, By::Key).await {
            println!("[blackbox] shortcut: {e}");
        }
    }

    /// Copilot lines and other events, for the desktop app's speech output.
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<crate::source::Event> {
        self.app.hub.subscribe()
    }

    /// The desktop app speaks copilot lines aloud (pages wait for "speech" events).
    pub fn set_voiced(&self, on: bool) {
        self.app.hub.voiced.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// A sentence of copilot line `id` has just started playing: `ms` long, with its loudness every
    /// 40 ms (0..1) when known. `last` marks the line's final sentence.
    pub fn speech_started(&self, id: u64, sentence: &str, ms: u32, levels: &[f32], last: bool) {
        self.app.hub.kills.lock().unwrap().speaking(sentence, self.app.hub.clock(), ms as i64);
        let levels: Vec<f64> = levels.iter().map(|l| (*l as f64 * 100.0).round() / 100.0).collect();
        self.app.hub.send("speech", &json!({ "id": id, "text": sentence, "ms": ms, "levels": levels, "step": 40, "last": last }));
    }

    /// How the desktop app watches the push-to-talk key ("keyboard hook" or "hotkey"), or why it can't.
    pub fn ptt_setup(&self, method: &str, error: Option<String>) {
        let mut p = self.app.ptt.lock().unwrap();
        p["method"] = json!(method);
        p["setupError"] = json!(error);
        let v = p.clone();
        drop(p);
        self.app.hub.send("ptt", &v);
    }

    /// Push-to-talk progress, shown on every page (badge), in the tray and on the Copilot page.
    pub fn ptt(&self, state: &str, detail: &str) {
        let now = chrono_ms();
        let mut p = self.app.ptt.lock().unwrap();
        p["state"] = json!(state);
        p["detail"] = json!(detail);
        p["atMs"] = json!(now);
        if state == "pressed" {
            p["lastPressMs"] = json!(now);
        }
        let v = p.clone();
        drop(p);
        self.app.hub.send("ptt", &v);
    }

    /// The desktop app's microphone, for the test on the Copilot page.
    pub fn set_recorder(&self, record: MicRecorder) {
        let _ = self.app.recorder.set(record);
    }

    /// The desktop app says it is there (so pages offer window options) and reads "always on top".
    pub fn window_attach(&self) -> bool {
        let mut w = self.app.window.lock().unwrap();
        w["desktop"] = json!(true);
        w["alwaysOnTop"].as_bool().unwrap_or(false)
    }

    /// Always on top, from the tray menu (pages and the window follow through the "window" event).
    pub fn set_always_on_top(&self, on: bool) {
        set_window_on_top(&self.app, on);
    }

    /// Overlays over the game: {enabled, editing, items:[{w, query, x, y, width, height}]}.
    /// The desktop app opens one see-through window per item; "ingame" events say when it changed.
    pub fn ingame(&self) -> Value {
        let v = self.app.ingame.lock().unwrap().clone();
        layouts::fit(&self.app, &v)
    }

    /// The screens there are now, [x, y, width, height] in the numbers the overlays use, the main one first. The
    /// overlays follow with an "ingame" event when the resolution changes. True: they changed.
    pub fn ingame_screens(&self, now: Vec<[f64; 4]>) -> bool {
        layouts::screens(&self.app, now)
    }

    /// Where the player put an overlay window (logical pixels), saved when they lock them.
    pub fn ingame_place(&self, w: &str, x: f64, y: f64, width: f64, height: f64) {
        let mut v = self.app.ingame.lock().unwrap();
        if let Some(it) = v["items"].as_array_mut().and_then(|a| a.iter_mut().find(|i| i["w"] == w)) {
            it["x"] = json!(x.round());
            it["y"] = json!(y.round());
            it["width"] = json!(width.round().max(60.0));
            it["height"] = json!(height.round().max(30.0));
            layouts::mark(it, None, &self.app.screens.lock().unwrap());
        }
        save_ingame(&self.app, &v);
    }

    /// The player closed an overlay window while moving them: take it off the game.
    pub fn ingame_remove(&self, w: &str) {
        let mut v = self.app.ingame.lock().unwrap();
        if let Some(a) = v["items"].as_array_mut() {
            a.retain(|i| i["w"] != w);
        }
        save_ingame(&self.app, &v);
        let out = v.clone();
        drop(v);
        self.app.hub.send("ingame", &layouts::fit(&self.app, &out));
    }

    /// Lock or unlock from the tray menu (same as the Overlays page buttons).
    pub fn ingame_set_editing(&self, on: bool) {
        let mut v = self.app.ingame.lock().unwrap();
        v["editing"] = json!(on);
        let out = v.clone();
        drop(v);
        self.app.hub.send("ingame", &layouts::fit(&self.app, &out));
    }

    /// The desktop app couldn't use the overlay hotkey (taken by another program, or unknown).
    pub fn ingame_hotkey_error(&self, msg: Option<String>) {
        let mut v = self.app.ingame.lock().unwrap();
        if v["hotkeyError"].as_str() == msg.as_deref() {
            return;
        }
        v["hotkeyError"] = json!(msg);
        let out = v.clone();
        drop(v);
        self.app.hub.send("ingame", &layouts::fit(&self.app, &out));
    }

    pub fn ingame_set_enabled(&self, on: bool) {
        let mut v = self.app.ingame.lock().unwrap();
        v["enabled"] = json!(on);
        if !on {
            v["editing"] = json!(false);
        }
        save_ingame(&self.app, &v);
        let out = v.clone();
        drop(v);
        self.app.hub.send("ingame", &layouts::fit(&self.app, &out));
    }

    pub fn always_on_top(&self) -> bool {
        self.app.window.lock().unwrap()["alwaysOnTop"].as_bool().unwrap_or(false)
    }

    /// Whether a push-to-talk press may be a question for the local AI.
    pub fn talk(&self) -> bool {
        talks(&self.app)
    }

    /// The phrase being taught. Asked before listening: a recording made for teaching must never
    /// reach `voice_attempt`, so that it can't press anything.
    pub fn teaching(&self) -> Option<String> {
        self.app.teaching.lock().unwrap().as_ref().filter(|(_, t)| t.elapsed() < Duration::from_secs(30)).map(|(p, _)| p.clone())
    }

    /// What came of a recording made for teaching.
    pub fn taught(&self, phrase: &str, r: Result<crate::listen::Taught, String>) {
        set_ptt(&self.app, "taught", phrase);
        let v = match r {
            Ok(t) => json!(t),
            Err(e) => json!({ "phrase": phrase, "said": "", "result": "error", "why": e }),
        };
        self.app.hub.send("taught", &v);
    }

    /// Whether "did you mean" options are waiting for an answer.
    pub fn choosing(&self) -> bool {
        pending_options(&self.app).is_some()
    }

    /// Whether the app asked what a spot is called, so any words count.
    pub fn naming(&self) -> bool {
        naming::open(&self.app)
    }

    /// Whether the app asked how far a marker is: numbers count, whatever they are.
    pub fn asks_distance(&self) -> bool {
        self.app.nav.lock().unwrap().finder_waits(wall_ms())
    }

    /// One push-to-talk try: runs the phrase if one was heard clearly (or picks a "did you mean"
    /// option when the player says its number), otherwise offers the closest phrases and waits
    /// for a NEW press. Nothing is sent to the game until the player picks.
    pub async fn voice_attempt(&self, a: VoiceAttempt) {
        voice_attempt(&self.app, a).await;
    }

    /// Whether the microphone should be open for the player's kill words: switched on, the recogniser is there, and a
    /// contract is tracked or a squad session is open in a running game (or the player wants it always).
    pub fn kills_wanted(&self) -> bool {
        kills_wanted(&self.app).is_ok()
    }

    /// How that microphone is doing: "on", "error" or "off".
    pub fn kill_mic(&self, state: &'static str, why: &str) {
        let why = if state == "off" { kills_wanted(&self.app).err().unwrap_or_default() } else { why };
        if self.app.hub.kills.lock().unwrap().set_mic(state, why) {
            self.app.hub.kills_changed();
        }
    }

    /// Words the open microphone caught, `ms` long. Only the player's kill words and "save clip" do anything.
    pub async fn overheard(&self, said: &str, ms: i64) {
        overheard(&self.app, said, ms).await;
    }

    /// Something for the copilot to say (also shown in the log and the overlay).
    pub fn say(&self, text: &str) {
        self.app.hub.say(text, "voice");
    }

    /// Short status lines for the desktop app's tray menu and tooltip: connection, ship, place,
    /// and this session's time and deaths. Display only.
    pub fn tray_lines(&self) -> Vec<String> {
        use crate::copilot::{answer, Query};
        let hub = &self.app.hub;
        let st = hub.status();
        let ptt = self.app.ptt.lock().unwrap().clone();
        let fresh = chrono_ms() - ptt["atMs"].as_i64().unwrap_or(0) < 8000;
        let mut lines = Vec::new();
        match ptt["state"].as_str() {
            Some("listening") if fresh => lines.push("Listening… say one command".to_owned()),
            Some("heard") if fresh => lines.push(format!("Heard: {}", ptt["detail"].as_str().unwrap_or(""))),
            Some("error") if fresh => lines.push(format!("Voice: {}", ptt["detail"].as_str().unwrap_or(""))),
            _ => {}
        }
        if hub.kills.lock().unwrap().listening() {
            lines.push("Listening for your kill words".to_owned());
        }
        lines.push(match st["state"].as_str() {
            Some("live") => "Game: connected".to_owned(),
            Some("mock") => "Demo data (mock)".to_owned(),
            Some("need_passphrase") => "Game: needs passphrase".to_owned(),
            Some("connecting") | Some("retrying") | Some("starting") => "Game: waiting for Star Citizen".to_owned(),
            _ => format!("Game: {}", st["message"].as_str().filter(|m| !m.is_empty()).unwrap_or("not connected")),
        });
        let frame = hub.last_frame_value();
        if let Some(f) = frame.as_ref() {
            if f.pointer("/vehicle/state").is_some() {
                let name = f.pointer("/vehicle/state/name").and_then(Value::as_str).unwrap_or("Ship");
                lines.push(format!("{name}: {}", answer(Query::Status, Some(f)).trim_end_matches('.')));
            } else {
                lines.push("On foot".to_owned());
            }
            let place = answer(Query::Location, Some(f));
            if !place.is_empty() {
                lines.push(place.trim_end_matches('.').to_owned());
            }
        }
        if let Some(s) = hub.recap.lock().unwrap().current.as_ref() {
            let mins = ((s.ended_ms - s.started_ms).max(0) / 60_000) as i64;
            lines.push(format!("Session {}h {:02}m, deaths {}", mins / 60, mins % 60, s.deaths));
        }
        if let Some(m) = self.app.update.lock().unwrap().latest.as_ref().filter(|m| crate::update::newer(&m.version, crate::update::CURRENT)) {
            lines.push(format!("Update available: v{}", m.version.trim_start_matches('v')));
        }
        lines.iter().map(|l| if l.chars().count() > 60 { format!("{}…", l.chars().take(59).collect::<String>()) } else { l.clone() }).collect()
    }

    /// The built-in command recogniser, for the desktop app's push-to-talk.
    pub fn listener(&self) -> Arc<crate::listen::Listen> {
        self.app.listen.clone()
    }

    /// The neural voice, for the desktop app's speaker.
    pub fn neural_voice(&self) -> Arc<crate::voice::Voice> {
        self.app.voice.clone()
    }

    /// Reads the current copilot settings whenever called (for long-running tasks).
    pub fn settings_handle(&self) -> impl Fn() -> crate::copilot::CopilotSettings + Send + Sync + 'static {
        let hub = self.app.hub.clone();
        move || hub.settings.read().unwrap().clone()
    }

    pub fn settings(&self) -> crate::copilot::CopilotSettings {
        self.app.hub.settings.read().unwrap().clone()
    }

    pub async fn stop(&self) {
        if self.app.boost_auto_on.swap(false, std::sync::atomic::Ordering::SeqCst) {
            let _ = crate::boost::boost_off(&self.app.data_dir.join("boost.json"));
        }
        self.app.hub.recap.lock().unwrap().save();
        self.app.hub.shiplog.lock().unwrap().save(wall_ms());
        blackbox_tick(&self.app, true);
        self.app.ai.stop();
        self.app.source.stop();
        self.app.radio.stop().await;
        // Tell the host, or the player stays in the squad as "Away". The program waits only a moment for that.
        if let Squad::Member(m) = std::mem::replace(&mut *self.app.squad.lock().await, Squad::None) {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), m.leave()).await;
        }
        self.app.tablet.shutdown();
        self.app.obs.stop();
        self.task.abort();
    }

    /// Waits until the server ends (it normally runs until the process exits).
    pub async fn wait(self) {
        let _ = self.task.await;
    }
}

/// Starts the source and the web server. Must be called inside a tokio runtime.
pub async fn start(opts: Options) -> Result<Running, String> {
    let mode = match opts.mode {
        Mode::Live => "live",
        Mode::Mock => "mock",
        Mode::Replay(_) => "replay",
    };
    let sessions = opts.data_dir.join("sessions");
    let settings = org::read_config(&opts.config_path).copilot;
    let hub = Hub::new(mode, opts.record.clone(), settings, Some(sessions.clone()))?;
    let bb = org::read_config(&opts.config_path).blackbox;
    hub.blackbox.lock().unwrap().set(bb.on, bb.damage);
    hub.blackbox.lock().unwrap().auto = crate::blackbox::Auto::named(&bb.auto);
    let listener = obs::bind(&opts).await?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let secret_path = opts.data_dir.join("passphrase.bin");
    let passphrase = match opts.passphrase.clone() {
        Some(p) => Some(p),
        None => {
            let p = secret_path.clone();
            tokio::task::spawn_blocking(move || crate::secret::load(&p)).await.ok().flatten()
        }
    };
    let source = match opts.mode {
        Mode::Live => Source::Live(LiveSource::start(opts.game.clone(), passphrase, hub.clone())),
        Mode::Mock => Source::Mock(MockSource::start(hub.clone(), opts.speed, opts.start_s)),
        Mode::Replay(file) => Source::Replay(ReplaySource::start(file, hub.clone(), opts.speed, opts.looping)),
    };
    let update_url = org::read_config(&opts.config_path).update_url;
    // Linux: an AppImage replaces its own file; a package is the package manager's.
    let appimage = if cfg!(target_os = "linux") && opts.install_dir.is_none() { crate::update::appimage() } else { None };
    if let Some(f) = appimage.as_ref() {
        crate::update::cleanup_appimage(f);
    }
    let install_dir = opts.install_dir.clone().or_else(|| if cfg!(target_os = "linux") { None } else { crate::update::program_dir() });
    if let Some(d) = install_dir.as_ref() {
        crate::update::cleanup(d);
    }
    let listen_model = hub.settings.read().unwrap().listen_model.clone();
    let ai = crate::ai::Ai::new(opts.data_dir.join("ai"), hub.clone());
    let app = Arc::new(App {
        hub,
        sessions,
        source,
        discord: Discord::new(opts.config_path.clone()),
        squad: Mutex::new(Squad::None),
        update: std::sync::Mutex::new(UpdateState { url: update_url, ..Default::default() }),
        install_dir,
        appimage,
        secret_path,
        data_dir: opts.data_dir.clone(),
        voice: crate::voice::Voice::new(opts.data_dir.join("voice")),
        listen: {
            let l = crate::listen::Listen::new(opts.data_dir.join("listen"));
            l.choose(&listen_model);
            l
        },
        ai,
        voice_meant: Default::default(),
        teaching: std::sync::Mutex::new(None),
        looking: Default::default(),
        portraits: crate::portraits::Portraits::load(&opts.data_dir),
        boost_auto_on: std::sync::atomic::AtomicBool::new(false),
        voice_pending: std::sync::Mutex::new(None),
        marks: marks::Marks::load(&opts.data_dir),
        naming: Default::default(),
        voice_log: std::sync::Mutex::new(std::collections::VecDeque::new()),
        ptt: std::sync::Mutex::new(json!({ "method": "", "setupError": null, "state": "idle", "detail": "", "atMs": 0, "lastPressMs": 0 })),
        recorder: std::sync::OnceLock::new(),
        window: std::sync::Mutex::new(json!({
            "desktop": false,
            "os": std::env::consts::OS,
            "alwaysOnTop": std::fs::read(opts.data_dir.join("window.json")).ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .and_then(|v| v["alwaysOnTop"].as_bool()).unwrap_or(false),
        })),
        tablet: crate::tablet::Tablet::new(&opts.data_dir),
        uex: crate::uex::Uex::new(),
        trade: trade::Desk::load(&opts.data_dir),
        nav: std::sync::Mutex::new(crate::nav::Nav::load(Some(opts.data_dir.join("bookmarks.json")))),
        scenes: scenes::Scenes::load(&opts.data_dir),
        roleplay: std::sync::Mutex::new(crate::roleplay::Desk::with(crate::roleplay::Own::load(&opts.data_dir.join(roleplay::OWN_FILE)))),
        radio: radio::Radio::load(&opts.data_dir),
        mapper: std::sync::Mutex::new(crate::mapper::Mapper::load(opts.data_dir.join("mapper.json"))),
        music: std::sync::Mutex::new(crate::music::Music::load(opts.data_dir.join("music.json"))),
        overlay_theme: std::sync::Mutex::new(OverlayTheme::load(&opts.data_dir)),
        obs: obs::Obs::load(&opts.data_dir),
        screens: Default::default(),
        seat: Default::default(),
        press_keys: Default::default(),
        footage: crate::footage::Footage::new(&opts.data_dir),
        replay_key: std::sync::Mutex::new(bb.replay_key.clone()),
        ship_looks: std::sync::Mutex::new(crate::shiplook::ShipLooks::load(&opts.data_dir)),
        ship_look: std::sync::Mutex::new(crate::shiplook::view(None, None)),
        foot_pick: std::sync::Mutex::new(None),
        ingame: std::sync::Mutex::new({
            let mut v = std::fs::read(opts.data_dir.join("ingame.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or(json!({}));
            if !v.is_object() {
                v = json!({});
            }
            v["enabled"] = json!(v["enabled"].as_bool().unwrap_or(false));
            // Always start locked: click-through, so they never get in the way of the game.
            v["editing"] = json!(false);
            for i in v["items"].as_array_mut().into_iter().flatten() {
                streak_window(i);
            }
            if !v["items"].is_array() {
                v["items"] = json!([]);
            }
            layouts::tidy(&mut v);
            if !v["hotkey"].is_string() {
                v["hotkey"] = json!(DEFAULT_INGAME_KEY);
            }
            v["hotkeyError"] = Value::Null;
            v
        }),
    });
    // Check for a new version at start and every 6 hours, if an update address is set.
    let weak = Arc::downgrade(&app);
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        loop {
            let Some(app) = weak.upgrade() else { break };
            if !app.update.lock().unwrap().url.is_empty() {
                check_update(&app).await;
            }
            drop(app);
            tokio::time::sleep(std::time::Duration::from_secs(6 * 3600)).await;
        }
    });
    tokio::spawn(follow_look(Arc::downgrade(&app)));
    radio::faces::begin(&app);
    radio::hails::begin(&app);
    radio::news::begin(&app);
    radio::landing::begin(&app);
    trade::begin(&app);
    // Locations, opt-in: watch the clipboard for the game's /showlocation line. Only text that is
    // exactly that ("Coordinates: x:.. y:.. z:..") is used; anything else on the clipboard is
    // ignored and never kept, logged or sent. Nothing is done in the game.
    let weak = Arc::downgrade(&app);
    tokio::spawn(async move {
        let mut last: Option<String> = None;
        let mut primed = false;
        let (mut seen, mut tries) = (None, 0);
        loop {
            // Often: the ground of a turning planet moves hundreds of metres in a second, so the time of a position counts.
            tokio::time::sleep(std::time::Duration::from_millis(if cfg!(windows) { 100 } else { 300 })).await;
            let Some(app) = weak.upgrade() else { break };
            let (at, count) = (wall_ms(), clipboard_count());
            note_copy(count, at);
            // Also while the player's own call for support is open: that is how those who come find them.
            let (auto, hail) = ({ let n = app.nav.lock().unwrap(); n.auto() || n.finding(at) }, radio::hails::wants_spot(&app) || radio::command::sharing(&app));
            if !auto && !hail {
                primed = false;
                continue;
            }
            if primed && count.is_some() && count == seen {
                continue;
            }
            // No text on the clipboard (an image, or empty) counts as "nothing yet".
            let got = tokio::task::spawn_blocking(read_clipboard).await;
            // Another program may be holding it right after the copy: look again, for up to a second.
            tries = if matches!(got, Ok(Ok(_))) || tries >= 10 { 0 } else { tries + 1 };
            if tries == 0 {
                seen = count;
            }
            let text = match got {
                Ok(Ok(t)) if t.len() <= 300 && crate::nav::parse(&t).is_some() => Some(t),
                _ => None,
            };
            // What's already on the clipboard when watching starts is old: not a new fix.
            if !primed {
                primed = true;
                last = text;
                continue;
            }
            let Some(text) = text else { continue };
            // Copied again at the same place: new for a call, where the count tells it.
            if let Some(pos) = crate::nav::parse(&text).filter(|_| hail && (count.is_some() || last.as_deref() != Some(text.as_str()))) {
                let app = app.clone();
                tokio::spawn(async move { radio::command::typed(&app, pos, at).await });
            }
            if last.as_deref() == Some(text.as_str()) {
                continue;
            }
            last = Some(text.clone());
            if !auto {
                continue;
            }
            if nav_fix(&app, &text, Some(at)).await.is_ok() {
                let calib = app.nav.lock().unwrap().take_calib_msg();
                match calib {
                    // Calibrating: say how it's going instead of asking about the spot.
                    Some((_, line)) => {
                        let view = app.nav.lock().unwrap().view(wall_ms());
                        app.hub.send("nav", &view);
                        app.hub.say(&line, "voice");
                    }
                    // They need support, not a question about the spot.
                    None if hail => app.hub.send("nav", &app.nav.lock().unwrap().view(wall_ms())),
                    None => nav_ask(&app),
                }
            }
        }
    });
    // Calibration: the copilot says when to type the next /showlocation (pages show a countdown).
    let weak = Arc::downgrade(&app);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let Some(app) = weak.upgrade() else { break };
            // From the real game only: learn how the air thins and where quantum trips start (for the climb advice).
            if app.hub.status()["state"] == "live" {
                if let Some(f) = app.hub.last_frame_value() {
                    let mut nav = app.nav.lock().unwrap();
                    if nav.observe(&f, wall_ms()) {
                        let view = nav.view(wall_ms());
                        drop(nav);
                        app.hub.send("nav", &view);
                    }
                }
            }
            // The game closed: its music ends.
            let mut music = app.music.lock().unwrap();
            if music.tick(wall_ms()) {
                app.hub.send("music", &music.view());
            }
            drop(music);
            let due = app.nav.lock().unwrap().calib_due(wall_ms());
            if let Some(line) = due {
                let view = app.nav.lock().unwrap().view(wall_ms());
                app.hub.send("nav", &view);
                app.hub.say(&line, "voice");
            }
        }
    });
    // Black box: save a recording once its last seconds are in, and tell the pages.
    let weak = Arc::downgrade(&app);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let Some(app) = weak.upgrade() else { break };
            blackbox_tick(&app, false);
        }
    });
    tokio::spawn(marks::photos(Arc::downgrade(&app)));
    roleplay::watch(&app);
    footage::watch(&app);
    // The mapper game: points as the map grows, and for flying low and fast. From the real game only.
    let (weak, mut events) = (Arc::downgrade(&app), app.hub.subscribe());
    tokio::spawn(async move {
        let (mut counted, mut sent, mut lander) = (0, 0, marks::Lander::default());
        loop {
            let ev = match events.recv().await {
                Ok(ev) if ev.kind == "frame" || ev.kind == "died" => ev,
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let Some(app) = weak.upgrade() else { break };
            if !from_game(&app) {
                continue;
            }
            let (now, mut m) = (wall_ms(), app.mapper.lock().unwrap());
            if ev.kind == "died" {
                if let Some(end) = m.died() {
                    let mut view = m.view(now);
                    view["news"] = json!([end.json()]);
                    app.hub.send("mapper", &view);
                }
                continue;
            }
            let Ok(f) = serde_json::from_str::<Value>(&ev.data) else { continue };
            if lander.step(f.pointer("/vehicle/state/flight/state/is_landed").and_then(Value::as_bool), now) {
                marks::landed(&app, &f);
            }
            let mut news = m.step(&f, now);
            let mut music = app.music.lock().unwrap();
            if music.step(&f, m.in_a_row(now), now) {
                app.hub.send("music", &music.view());
            }
            drop(music);
            if (now - counted).abs() >= 5_000 {
                counted = now;
                news.extend(m.count(&app.nav.lock().unwrap(), now));
            }
            if !news.is_empty() || (now - sent).abs() >= 2_000 {
                sent = now;
                let mut view = m.view(now);
                view["news"] = news.iter().map(crate::mapper::News::json).collect();
                app.hub.send("mapper", &view);
            }
            let line: Vec<&str> = news.iter().filter_map(|n| n.say.as_deref()).filter(|_| m.calls()).collect();
            if !line.is_empty() {
                app.hub.say(&line.join(" "), "alert");
            }
        }
    });
    // A marker in space ahead: "nearing", a countdown and "cut engines now". Only words.
    let (weak, mut events) = (Arc::downgrade(&app), app.hub.subscribe());
    tokio::spawn(async move {
        let mut approach = crate::approach::Approach::default();
        let mut jump_height = crate::jumpheight::JumpHeight::default();
        let mut sky_sent = 0;
        let (mut uncovered, mut told) = (false, 0);
        loop {
            let ev = match events.recv().await {
                Ok(ev) if ev.kind == "frame" || ev.kind == "died" => ev,
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let Some(app) = weak.upgrade() else { break };
            let alerts = app.hub.settings.read().unwrap().alerts.clone();
            let Ok(f) = serde_json::from_str::<Value>(&ev.data) else { continue };
            // Kept with the place it happened at, for the map.
            if ev.kind == "died" {
                if app.hub.status()["state"] == "live" {
                    let mut nav = app.nav.lock().unwrap();
                    nav.died(f.as_u64().unwrap_or(1) as u32, wall_ms());
                    let view = nav.view(wall_ms());
                    drop(nav);
                    app.hub.send("nav", &view);
                }
                continue;
            }
            // The map of space moves you on between two /showlocation (web/navview.js).
            {
                let (mut nav, now) = (app.nav.lock().unwrap(), wall_ms());
                if nav.sky_step(&f, now) && (now - sky_sent).abs() >= 400 {
                    sky_sent = now;
                    if let Some(v) = nav.sky_view(now) {
                        app.hub.send("sky", &v);
                    }
                }
            }
            // New places and uncovered ground, from the real game only.
            if from_game(&app) {
                let now = wall_ms();
                let (step, view, survey) = {
                    let mut nav = app.nav.lock().unwrap();
                    let step = nav.explore_step(&f, now);
                    let survey = nav.survey_step(&f, now);
                    let new = nav.witness(&f, now);
                    (step, new.then(|| nav.view(now)), survey)
                };
                if let Some(v) = view {
                    app.hub.send("nav", &v);
                }
                if let Some(n) = survey {
                    surveyed(&app, n);
                }
                if let Some(line) = step.ask.filter(|_| alerts.quantum).and_then(|p| alerts.wording.line("new_place", &[("place", p.as_str())])) {
                    app.hub.say(&line, "alert");
                }
                if let Some((id, name)) = &step.bare {
                    marks::no_picture(&app, *id, name, true);
                }
                if let Some(line) = &step.say {
                    app.hub.say(line, "voice");
                    let view = app.nav.lock().unwrap().view(now);
                    app.hub.send("nav", &view);
                }
                uncovered |= step.uncovered;
                if uncovered && (now - told).abs() >= 3_000 {
                    (uncovered, told) = (false, now);
                    app.hub.send("explored", &json!({}));
                }
            }
            let name = |k: &str| f.pointer(&format!("/vehicle/state/quantum_travel/destination/{k}")).and_then(Value::as_str).unwrap_or("");
            let way = app.nav.lock().unwrap().marker_way(&[name("display_name"), name("id")]).filter(|_| alerts.approach);
            let body = crate::nav::body(Some(&f));
            let need = app.nav.lock().unwrap().jump_height(&body);
            let high = jump_height.step(&f, &body, need, app.hub.clock(), &alerts.limits).filter(|_| alerts.jump_height);
            for (id, vars) in approach.step(&f, way.as_ref(), app.hub.clock(), &alerts.limits).into_iter().chain(high) {
                let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
                if let Some(line) = alerts.wording.line(id, &vars) {
                    app.hub.say(&line, "alert");
                }
            }
        }
    });
    // Refinery jobs: the copilot says when one is done (also while no page is open).
    let weak = Arc::downgrade(&app);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            let Some(app) = weak.upgrade() else { break };
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
            let said = crate::lists::due_refinery(&app.data_dir, now);
            for line in &said {
                app.hub.say(line, "alert");
            }
            if !said.is_empty() {
                app.hub.send("lists", &json!({ "kind": "refinery" }));
            }
        }
    });
    // Boost auto mode: fast power plan while the game is connected, old plan back afterwards.
    let weak = Arc::downgrade(&app);
    tokio::spawn(async move {
        use std::sync::atomic::Ordering;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            let Some(app) = weak.upgrade() else { break };
            let path = app.data_dir.join("boost.json");
            let auto = crate::boost::read_state(&path).auto;
            let live = app.hub.status()["state"].as_str() == Some("live");
            let on = app.boost_auto_on.load(Ordering::SeqCst);
            if auto && live && !on {
                let p = path.clone();
                if let Ok(Ok(name)) = tokio::task::spawn_blocking(move || crate::boost::boost_on(&p)).await {
                    app.boost_auto_on.store(true, Ordering::SeqCst);
                    println!("[boost] game connected: power plan {name}");
                }
            } else if on && (!live || !auto) {
                let p = path.clone();
                let _ = tokio::task::spawn_blocking(move || crate::boost::boost_off(&p)).await;
                app.boost_auto_on.store(false, Ordering::SeqCst);
                println!("[boost] power plan restored");
            }
        }
    });
    let router = router(app.clone());
    // Tablet access stays on between starts if the player turned it on.
    if app.tablet.enabled() {
        if let Err(e) = app.tablet.start(self::router(app.clone())).await {
            println!("[tablet] {e}");
        }
    }
    if !opts.host.is_loopback() {
        println!("Warning: the dashboard is reachable from your network. Use this only on a network you trust.");
    }
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    obs::begin(&app, addr, opts.any_port);
    Ok(Running { addr, app, task })
}

fn router(app: St) -> Router {
    Router::new()
        .route("/api/stream", get(stream_events))
        .route("/api/status", get(|State(a): State<St>| async move { Json(a.hub.status()) }))
        .route("/api/passphrase", post(set_passphrase).get(passphrase_info))
        .route("/api/passphrase/forget", post(forget_passphrase))
        .route("/api/actions", get(list_actions))
        .route("/api/action", post(press))
        .route("/api/squad", get(|State(a): State<St>| async move { Json(squad_view(&a, &*a.squad.lock().await)) }))
        .route("/api/squad/{action}", post(squad_action))
        .route("/api/copilot", get(copilot_info))
        .route("/api/copilot/{action}", post(copilot_action))
        .route("/api/ai", get(ai_info))
        .route("/api/ai/{action}", post(ai_action))
        .route("/api/voice", get(|State(a): State<St>| async move { Json(a.voice.status()) }))
        .route("/api/voice/{action}", post(voice_action))
        .route("/api/boost", get(boost_info))
        .route("/api/boost/pc", get(boost_pc))
        .route("/api/boost/apps", get(|| async { Json(tokio::task::spawn_blocking(crate::boost::heavy_apps).await.unwrap_or_default()) }))
        .route("/api/boost/{action}", post(boost_action))
        .route("/api/ptt", get(ptt_info))
        .route("/api/voice-log", get(voice_log_get))
        .route("/api/voice-log/pick", post(voice_pick))
        .route("/api/ptt/press", post(ptt_press))
        .route("/api/window", get(|State(a): State<St>| async move { Json(a.window.lock().unwrap().clone()) }).post(window_set))
        .route("/api/listen", get(|State(a): State<St>| async move { Json(a.listen.status()) }))
        .route("/api/listen/{action}", post(listen_action).layer(DefaultBodyLimit::max(2 * 1024 * 1024)))
        .route("/api/gallery", get(gallery_info))
        .route("/api/gallery/{kind}/{src}/{name}", get(gallery_file))
        .route("/api/gallery/{action}", post(gallery_action).layer(DefaultBodyLimit::max(60 * 1024 * 1024)))
        .route("/api/background", get(background_file))
        .route("/api/blackbox", get(blackbox_info))
        .route("/api/blackbox/example", get(|| async { match tokio::task::spawn_blocking(crate::blackbox::example).await.ok().flatten() { Some(b) => Json(b).into_response(), None => error(StatusCode::NOT_FOUND, "Not found") } }))
        .route("/api/blackbox/item/{id}", get(blackbox_get))
        .route("/api/blackbox/clips/{id}", get(blackbox_clips))
        .route("/api/blackbox/video/{clip}", get(blackbox_video))
        .route("/api/blackbox/{action}", post(blackbox_action))
        .route("/api/flight", get(|State(a): State<St>| async move { Json(a.hub.flight_view()) }))
        .route("/api/shiplog", get(|State(a): State<St>| async move { Json(a.hub.shiplog.lock().unwrap().view()) }))
        .route("/api/shiplog/now", get(|State(a): State<St>| async move { Json(a.hub.shiplog.lock().unwrap().now()) }))
        .route("/api/shiplog/reset", post(shiplog_reset))
        .route("/api/background/info", get(|State(a): State<St>| async move { Json(org::read_config(&a.discord.config_path).background) }))
        .route("/api/layouts", get(|State(a): State<St>| async move { Json(org::read_config(&a.discord.config_path).dashboard) }))
        .route("/api/layouts/{action}", post(layouts_action))
        .route("/api/update", get(|State(a): State<St>| async move { Json(update_view(&a)) }))
        .route("/api/update/{action}", post(update_action))
        .route("/api/session", get(|State(a): State<St>| async move { Json(a.hub.recap.lock().unwrap().current.clone()) }))
        .route("/api/recap", get(recap_list))
        .route("/api/stats", get(|State(a): State<St>| async move { Json(json!({ "sessions": a.hub.recap.lock().unwrap().lifetime() })) }))
        .route("/api/stats/reset", post(stats_reset))
        .route("/api/recap/{id}", get(recap_get))
        .route("/api/recap/{id}/{action}", post(recap_action))
        .route("/api/positions", get(radio::position::info).post(radio::position::set))
        .route("/api/org", get(org_info))
        .route("/api/org/{action}", post(org_action))
        .route("/api/client", get(client_info))
        .route("/api/uex/{resource}", get(uex_get))
        .route("/api/trade", get(trade::info))
        .route("/api/trade/{what}", get(trade::get_list).post(trade::act))
        .route("/api/lists/{kind}", get(list_get).post(list_set))
        .merge(pins::routes())
        .route("/api/nav", get(nav_get))
        .route("/api/nav/history", get(nav_history))
        .route("/api/nav/explored", get(nav_explored))
        .route("/api/nav/around", get(nav_around))
        .route("/api/nav/paint", post(nav_paint).layer(DefaultBodyLimit::max(256 * 1024)))
        .route("/api/nav/share", post(nav_share))
        .route("/api/nav/corners", post(nav_corners))
        .route("/api/nav/survey_now", get(|State(a): State<St>| async move { Json(a.nav.lock().unwrap().survey_view(wall_ms())) }))
        .route("/api/nav/list_write", post(nav_list_write).layer(DefaultBodyLimit::max(1024 * 1024)))
        .route("/api/nav/list_read", post(nav_list_read).layer(DefaultBodyLimit::max(32 * 1024 * 1024)))
        .route("/api/nav/list_import", post(nav_list_import).layer(DefaultBodyLimit::max(32 * 1024 * 1024)))
        .route("/api/nav/shared", post(nav_shared).layer(DefaultBodyLimit::max(30 * 1024 * 1024)))
        .route("/api/nav/{action}", post(nav_post))
        .route("/api/ingame", get(|State(a): State<St>| async move { { let v = a.ingame.lock().unwrap().clone(); Json(layouts::fit(&a, &v)) } }))
        .route("/api/music", get(|State(a): State<St>| async move { Json(a.music.lock().unwrap().view()) }))
        .route("/api/footage", get(footage::list))
        .route("/api/footage/save", post(footage::save).layer(DefaultBodyLimit::disable()))
        .route("/api/footage/{action}", post(footage::act))
        .route("/api/montage", get(montage::list))
        .route("/api/montage/save", post(montage::save).layer(DefaultBodyLimit::disable()))
        .route("/api/montage/open", post(montage::open))
        .route("/api/montage/file/{name}", get(montage::file))
        .route("/api/kills", get(|State(a): State<St>| async move { Json(kills_view(&a)) }))
        .route("/api/kills/{action}", post(kills_do))
        .route("/api/music/{action}", post(music_do))
        .route("/api/music/file/{list}/{file}", get(music_file))
        .route("/api/roleplay", get(roleplay::info).post(roleplay::act))
        .route("/api/scenes", get(scenes::info).post(scenes::act).layer(DefaultBodyLimit::max(1024 * 1024)))
        .route("/api/command", get(radio::command::info))
        .route("/api/command/load", get(radio::command::load))
        .route("/api/command/test", get(radio::testrun::info).post(radio::testrun::act))
        .route("/api/command/{action}", post(radio::command::act))
        .route("/api/radio", get(radio::info))
        .route("/api/radio/{action}", post(radio::act).layer(DefaultBodyLimit::max(1024 * 1024)))
        .route("/api/radio/picture/{name}", get(radio::faces::picture))
        .route("/api/mapper", get(mapper_get).post(mapper_set))
        .route("/api/marks", get(marks::info))
        .route("/api/naming", get(naming::info))
        .route("/api/marker", get(marker_get))
        .route("/api/marks/{action}", post(marks::action))
        .route("/api/ingame/{action}", post(ingame_action).layer(DefaultBodyLimit::max(64 * 1024)))
        .route("/api/obs", get(obs::info))
        .route("/api/obs/{action}", post(obs::act).layer(DefaultBodyLimit::max(1024 * 1024)))
        .route("/api/cockpit", get(layouts::picture).post(layouts::picture_set).layer(DefaultBodyLimit::max(16 * 1024 * 1024)))
        .route("/obs/{w}", get(obs::page))
        .route("/obs/scene", get(|| obs::scene(None)))
        .route("/obs/scene/{id}", get(|p: Path<u32>| obs::scene(Some(p))))
        .route("/api/overlay-theme", get(|State(a): State<St>| async move { Json(overlay_view(&a)) }).post(overlay_theme_set))
        .route("/api/ship-look", get(|State(a): State<St>| async move { Json(a.ship_look.lock().unwrap().clone()) }))
        .route("/api/foot-look", post(foot_pick_set))
        .route("/api/ship-looks", get(|State(a): State<St>| async move { Json(json!(*a.ship_looks.lock().unwrap())) }).post(ship_looks_set))
        .route("/api/tablet", get(tablet_info))
        .route("/api/tablet/qr", get(tablet_qr))
        .route("/api/tablet/{action}", post(tablet_action))
        .fallback(static_file)
        .layer(DefaultBodyLimit::max(4096))
        .with_state(app)
}

/// Text on the clipboard: read only when the player asks (a button or a voice phrase).
fn read_clipboard() -> Result<String, String> {
    let mut c = arboard::Clipboard::new().map_err(|e| format!("Couldn't open the clipboard: {e}"))?;
    c.get_text().map_err(|_| "The clipboard has no text. Type /showlocation in the game chat first.".to_owned())
}

/// Goes up whenever something is copied, without reading it. None: this system doesn't say.
fn clipboard_count() -> Option<u32> {
    #[cfg(windows)]
    // SAFETY: takes nothing and only returns a number (0: no access).
    return Some(unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }).filter(|n| *n != 0);
    #[cfg(not(windows))]
    None
}

/// The last copy seen on the clipboard: its number, and when.
static COPIED: std::sync::Mutex<(Option<u32>, i64)> = std::sync::Mutex::new((None, 0));

/// Call often: keeps when something was copied (0 at the start, when it is older than the app).
fn note_copy(count: Option<u32>, now_ms: i64) {
    let mut c = COPIED.lock().unwrap();
    if c.0 != count {
        *c = (count, if c.0.is_none() { 0 } else { now_ms });
    }
}

/// When what is on the clipboard now was copied, if that was in the last few minutes.
fn copied_ms() -> Option<i64> {
    let (seen, at) = *COPIED.lock().unwrap();
    (seen.is_some() && seen == clipboard_count() && at > 0 && wall_ms() - at <= 5 * 60_000).then_some(at)
}

fn wall_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Takes a position fix from `text`, or from the clipboard when `text` is empty. `at`: when it was copied, if known.
async fn nav_fix(app: &App, text: &str, at: Option<i64>) -> Result<(), String> {
    let at = at.or_else(|| text.trim().is_empty().then(copied_ms).flatten());
    let text = if text.trim().is_empty() {
        tokio::task::spawn_blocking(read_clipboard).await.map_err(|_| "Clipboard error".to_owned())??
    } else {
        text.to_owned()
    };
    let pos = crate::nav::parse(&text).ok_or("That isn't a position. In the game, type /showlocation in chat (it copies your position), then try again.")?;
    let frame = app.hub.last_frame_value();
    let place = frame.as_ref().map(crate::copilot::place).unwrap_or_default();
    let surface = crate::nav::near_body(frame.as_ref());
    let heading = frame.as_ref().and_then(|f| f.pointer("/vehicle/state/flight/instruments/heading")).and_then(Value::as_f64);
    let live = from_game(app);
    let mut nav = app.nav.lock().unwrap();
    let body = nav.body_at(pos, frame.as_ref());
    nav.fix(pos, &place, &body, surface, at.unwrap_or_else(wall_ms)).path = crate::nav::path(frame.as_ref());
    nav.set_fix_heading(heading);
    nav.after_fix();
    // From the real game only, so a demo leaves no places or ground on the map.
    if live {
        nav.explore_fix(frame.as_ref());
        if let Some((id, name)) = nav.take_bare() {
            drop(nav);
            marks::no_picture(app, id, &name, false);
        }
    }
    Ok(())
}

/// Something happened in the mapping mission: points, a card on the overlay, a line, and the pages look again.
fn surveyed(app: &App, n: crate::nav::SurveyNews) {
    if n.points > 0 {
        let now = wall_ms();
        let mut m = app.mapper.lock().unwrap();
        let card = m.survey(n.title, n.text, n.points, now);
        let mut view = m.view(now);
        drop(m);
        view["news"] = json!([card.json()]);
        app.hub.send("mapper", &view);
        let view = app.nav.lock().unwrap().view(now);
        app.hub.send("nav", &view);
        app.hub.send("explored", &json!({}));
    }
    if let Some(line) = n.say {
        app.hub.say(&line, "voice");
    }
}

/// The frames come from the real game, not from the demo (our browser tests say so themselves).
fn from_game(app: &App) -> bool {
    app.hub.status()["state"] == "live" || (cfg!(debug_assertions) && std::env::var_os("VERSELINK_TEST_LIVE").is_some())
}

/// A position typed just now that the app hasn't taken yet comes first.
async fn fresh_fix(app: &App) {
    let copied = tokio::task::spawn_blocking(read_clipboard).await.ok().and_then(Result::ok).unwrap_or_default();
    let new = crate::nav::parse(&copied).is_some_and(|p| { let nav = app.nav.lock().unwrap(); !nav.has_fix(p) || nav.fix_old(wall_ms()) });
    if new {
        let _ = nav_fix(app, &copied, copied_ms()).await;
    }
}

/// What a spoken location command does here, and the type of spot it saves.
fn nav_action(n: crate::copilot::NavCmd) -> (&'static str, &'static str) {
    use crate::copilot::NavCmd;
    match n {
        NavCmd::Save(k) => ("save_here", k),
        NavCmd::Terrain(k) => ("ground", k),
        NavCmd::Beach => ("beach", ""),
        NavCmd::Marks => ("marks", ""),
        NavCmd::UndoMark => ("undo_mark", ""),
        NavCmd::BaseHere => ("move_here", ""),
        NavCmd::Marker => ("marker", ""),
        NavCmd::Mapping => ("mapping", ""),
        NavCmd::Update => ("fix", ""),
        NavCmd::Next => ("next", ""),
        NavCmd::Previous => ("previous", ""),
        NavCmd::Calibrate => ("calibrate", ""),
        NavCmd::TripStart => ("trip_start", ""),
        NavCmd::TripEnd => ("trip_end", ""),
        NavCmd::StopNext => ("stop_next", ""),
        NavCmd::Aim => ("aim_reset", ""),
        NavCmd::Water => ("water", ""),
        NavCmd::FillStop => ("fill_stop", ""),
        NavCmd::Land => ("land", ""),
        NavCmd::Island => ("island", ""),
        NavCmd::StopPrevious => ("stop_previous", ""),
    }
}

/// One location command (page button or voice). Returns (ok, line to show or say).
async fn nav_do(app: &App, action: &str, v: &Value) -> (bool, String) {
    let text = v["text"].as_str().unwrap_or("");
    let id = v["id"].as_u64();
    let r: Result<String, String> = match action {
        "fix" => match nav_fix(app, text, None).await {
            Ok(()) => {
                let mut nav = app.nav.lock().unwrap();
                if let Some(said) = nav.finder_fix(wall_ms()) {
                    drop(nav);
                    finder_changed(app, Some(&said));
                    return (true, said);
                }
                let (calib, line) = match nav.take_calib_msg() {
                    Some((_, line)) => (true, line),
                    None => (false, nav.fix_words().unwrap_or_else(|| "Position updated.".into())),
                };
                drop(nav);
                Ok(match marks::ground(app).or_else(|| marks::base_off(app, app.hub.last_frame_value().as_ref())).filter(|_| !calib) {
                    Some(q) => format!("{line} {q}"),
                    None => line,
                })
            }
            Err(e) => Err(e),
        },
        "calibrate" => {
            let frame = app.hub.last_frame_value();
            let mut nav = app.nav.lock().unwrap();
            let body = v["body"].as_str().map(str::to_owned).filter(|b| !b.is_empty()).unwrap_or_else(|| crate::nav::body(frame.as_ref()));
            nav.start_calibration(&body).map(|()| format!("Calibrating {body}. Land or stand still, then type /showlocation three times, about a minute apart."))
        }
        "forget_spin" => {
            app.nav.lock().unwrap().forget_spin(v["body"].as_str().unwrap_or(""));
            Ok("Calibration forgotten.".into())
        }
        "mark" => app.nav.lock().unwrap().mark(v["name"].as_str().unwrap_or(""), v["kind"].as_str().unwrap_or("")),
        "not_a_body" => {
            let b = v["body"].as_str().unwrap_or("").to_owned();
            let n = app.nav.lock().unwrap().not_a_body(&b);
            Ok(format!("Removed {b} from the planet list ({n} spot{} kept in the list).", if n == 1 { "" } else { "s" }))
        }
        "compass_check" => match v["helmet"].as_f64() {
            Some(h) => app.nav.lock().unwrap().compass_check(h),
            None => Err("Enter the number your helmet compass showed while you walked.".into()),
        },
        "compass_reset" => {
            app.nav.lock().unwrap().compass_reset();
            Ok("Compass back to the app's own numbers.".into())
        }
        "calibrate_cancel" => {
            app.nav.lock().unwrap().cancel_calibration();
            Ok("Calibration stopped.".into())
        }
        "auto" => {
            let on = v["on"].as_bool().unwrap_or(false);
            app.nav.lock().unwrap().set_auto(on);
            Ok(if on { "Watching for /showlocation: type it in game chat and the app takes the position.".into() } else { "Stopped watching the clipboard.".into() })
        }
        // From the "What is this spot?" pop-up: saves the fix already taken, without reading again.
        "save" if v["keep"].as_bool() == Some(true) => nav_save(app, v),
        "save" => match nav_fix(app, text, None).await {
            Ok(()) => nav_save(app, v),
            Err(e) => Err(e),
        },
        // By voice or from the Dashboard: where the player is now, also a while after /showlocation.
        // The objective of the tracked mission: then it's the ground that matters, not the sort of place.
        "save_here" if v["kind"] == "mission" && v["name"].as_str().unwrap_or("").is_empty() => {
            fresh_fix(app).await;
            let frame = app.hub.last_frame_value();
            let r = app.nav.lock().unwrap().objective_here(frame.as_ref(), wall_ms());
            r.map(|said| marks::ground(app).map_or(said.clone(), |q| format!("{said} {q}")))
        }
        "save_here" => {
            fresh_fix(app).await;
            nav_save(app, v)
        }
        "undo_mark" => {
            let r = app.nav.lock().unwrap().undo_mark();
            marks::spot_gone(app);
            app.hub.send("explored", &json!({}));
            r
        }
        "marks" => Ok(marks::open(app)),
        "landed" => Ok(marks::landed_answer(app, v["never"] == true)),
        // What the ground is like at a mission's objective, or at the spot the player is at.
        "ground" => {
            fresh_fix(app).await;
            let frame = app.hub.last_frame_value();
            let r = app.nav.lock().unwrap().set_ground(v["kind"].as_str().unwrap_or(""), frame.as_ref(), wall_ms());
            app.hub.send("explored", &json!({}));
            r
        }
        "mapping" => Ok(app.mapper.lock().unwrap().words()),
        "target" => {
            let mut nav = app.nav.lock().unwrap();
            nav.set_target(id).map(|()| match nav.target() {
                Some(b) => format!("Heading for {}.", b.name),
                None => "No waypoint.".into(),
            })
        }
        // On a trip these go through its stops; "stop_*" only ever do.
        "next" | "previous" if app.nav.lock().unwrap().on_trip() => app.nav.lock().unwrap().trip_step(if action == "next" { 1 } else { -1 }),
        "aim_reset" => {
            app.nav.lock().unwrap().aim_reset();
            Ok("Let's find your direction. Fly straight ahead and type show location, twice, ten seconds apart.".into())
        }
        "stop_next" | "stop_previous" => app.nav.lock().unwrap().trip_step(if action == "stop_next" { 1 } else { -1 }),
        "trip_add" => {
            let ids: Vec<u64> = v["ids"].as_array().into_iter().flatten().filter_map(Value::as_u64).chain(id).collect();
            app.nav.lock().unwrap().trip_add(&ids)
        }
        "trip_remove" => {
            app.nav.lock().unwrap().trip_remove(id.unwrap_or(0));
            Ok("Taken off the trip.".into())
        }
        "trip_move" => app.nav.lock().unwrap().trip_move(id.unwrap_or(0), v["by"].as_i64().unwrap_or(0)).map(|()| "Order changed.".into()),
        "trip_order" => {
            app.nav.lock().unwrap().trip_order();
            Ok("Put in a short order.".into())
        }
        "trip_set" => {
            app.nav.lock().unwrap().trip_set(v["looping"].as_bool(), v["radius_m"].as_f64());
            Ok("Changed.".into())
        }
        "trip_start" => app.nav.lock().unwrap().trip_start(),
        "trip_resume" => app.nav.lock().unwrap().trip_resume(),
        "trip_end" => app.nav.lock().unwrap().trip_end(),
        "trip_clear" => {
            app.nav.lock().unwrap().trip_clear();
            Ok("Trip cleared.".into())
        }
        "blocks" => app.nav.lock().unwrap().set_blocks(id.unwrap_or(0), &v["blocks"]),
        "details" => app.nav.lock().unwrap().set_details(id.unwrap_or(0), v["note"].as_str(), v["shot"].as_str()).map(|()| "Saved.".into()),
        // A friend's spot from a link or code: saved only here, after the page asked the player.
        "import" => crate::nav::Shared::read(v["code"].as_str().unwrap_or("")).and_then(|s| {
            let mut nav = app.nav.lock().unwrap();
            let Some(b) = nav.import(std::slice::from_ref(&s))?.0.pop() else { return Err("You already have this spot.".into()) };
            Ok(if nav.placeable(&s) || s.body.is_empty() { format!("Saved {}.", b.name) } else { format!("Saved {}. Calibrate {} once (Exploration page) and it goes on the map.", b.name, s.body) })
        }),
        "forget_person" => {
            let r = app.nav.lock().unwrap().forget_person(v["name"].as_str().unwrap_or(""));
            app.hub.send("explored", &json!({}));
            r
        }
        "forget_track" => {
            let span = v["from_ms"].as_i64().zip(v["to_ms"].as_i64());
            if span.is_none() && v["all"].as_bool() != Some(true) {
                Err("Which positions?".into())
            } else {
                let n = app.nav.lock().unwrap().forget_track(span);
                Ok(format!("Forgot {n} position{}.", if n == 1 { "" } else { "s" }))
            }
        }
        "next" | "previous" => app.nav.lock().unwrap().step_target(if action == "next" { 1 } else { -1 }).map(|n| format!("Waypoint: {n}.")).ok_or_else(|| "No saved locations yet.".to_owned()),
        "rename" => {
            let r = app.nav.lock().unwrap().rename(id.unwrap_or(0), v["name"].as_str().unwrap_or(""));
            marks::renamed(app, id.unwrap_or(0));
            naming::done(app, id.unwrap_or(0));
            r.map(|()| "Renamed.".into())
        }
        "kind" => app.nav.lock().unwrap().set_kind(id.unwrap_or(0), v["kind"].as_str().unwrap_or(""), v["ore"].as_str().unwrap_or("")).map(|()| "Changed.".into()),
        "area" => app.nav.lock().unwrap().set_area(id.unwrap_or(0), v["m"].as_f64().unwrap_or(0.0)).map(|()| "Changed.".into()),
        "jump" => {
            let on = v["on"].as_bool().unwrap_or(false);
            app.nav.lock().unwrap().set_jump(id.unwrap_or(0), on).map(|()| if on { "Marked as a quantum destination.".into() } else { "Not a quantum destination.".into() })
        }
        "space" => {
            let on = v["on"].as_bool().unwrap_or(false);
            app.nav.lock().unwrap().set_space(id.unwrap_or(0), on).map(|()| if on { "Marked as a point in space.".into() } else { "Marked as a spot on a planet or moon.".into() })
        }
        "found" => {
            let on = v["on"].as_bool().unwrap_or(true);
            app.nav.lock().unwrap().set_found(on);
            Ok(if on { "Places you reach go on the map by themselves.".into() } else { "Places no longer go on the map by themselves.".into() })
        }
        "found_unhide" => {
            app.nav.lock().unwrap().unhide_found();
            Ok("They come back the next time you're there.".into())
        }
        "galaxy" => {
            let (a, b) = (v["a"].as_str().unwrap_or(""), v["b"].as_str().unwrap_or(""));
            let mut nav = app.nav.lock().unwrap();
            match v["do"].as_str() {
                Some("remove") => nav.galaxy_remove(a, b).map(|()| "Taken off the galaxy map.".into()),
                Some("lead") => nav.galaxy_lead(id.unwrap_or(0), a),
                _ => nav.galaxy_add(a, b),
            }
        }
        "forget_deeds" => app.nav.lock().unwrap().forget_deeds(id.unwrap_or(0)).map(|()| "Forgotten.".into()),
        "move_here" => {
            fresh_fix(app).await;
            let frame = app.hub.last_frame_value();
            let mut nav = app.nav.lock().unwrap();
            let r = nav.move_here(id, frame.as_ref(), wall_ms());
            let name = r.as_ref().ok().and_then(|(id, _)| nav.spot_name(*id));
            drop(nav);
            if let Some(n) = name {
                marks::base_set(app, &n);
            }
            r.map(|(_, said)| said)
        }
        "marker" => {
            let said = app.nav.lock().unwrap().finder_start(wall_ms());
            finder_changed(app, Some(&said));
            Ok(said)
        }
        "marker_stop" => {
            app.nav.lock().unwrap().finder_stop();
            finder_changed(app, None);
            Ok("Stopped looking for the marker.".into())
        }
        "marker_far" => match crate::nav::distance_in(text) {
            Some(m) => marker_far(app, m),
            None => Err("Type the distance as a number of kilometres, such as 12.4.".into()),
        },
        "move_to" => app.nav.lock().unwrap().move_to(id.unwrap_or(0), v["lat"].as_f64().unwrap_or(f64::NAN), v["lon"].as_f64().unwrap_or(f64::NAN), wall_ms()),
        "clear_spots" => {
            let ids: Vec<u64> = v["ids"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
            let r = app.nav.lock().unwrap().clear_spots(&ids, v["blocks"] == true);
            marks::spot_gone(app);
            r
        }
        "target_body" => app.nav.lock().unwrap().target_body(v["body"].as_str().unwrap_or(""), v["space"].as_str().unwrap_or(""), v["kind"].as_str().unwrap_or(""), wall_ms()),
        "pin" => app.nav.lock().unwrap().drop_pin(v["body"].as_str().unwrap_or(""), v["lat"].as_f64().unwrap_or(f64::NAN), v["lon"].as_f64().unwrap_or(f64::NAN), wall_ms()),
        "sea" => app.nav.lock().unwrap().at_sea(wall_ms()),
        "water" | "land" | "island" | "beach" => {
            fresh_fix(app).await;
            let frame = app.hub.last_frame_value();
            let r = {
                let mut nav = app.nav.lock().unwrap();
                match (action, v["lat"].as_f64().zip(v["lon"].as_f64())) {
                    ("water", _) => nav.water_here(frame.as_ref(), v["t"].is_i64(), wall_ms()),
                    ("land" | "island", _) => nav.land_here(frame.as_ref(), action == "island", wall_ms()),
                    // The water the player clicked, else the way their ship points.
                    (_, Some((lat, lon))) => nav.beach_facing(lat, lon, wall_ms()),
                    _ => {
                        let way = v["bearing"].as_f64().or_else(|| nav.ship_way(frame.as_ref()));
                        nav.at_beach(way.unwrap_or(f64::NAN), true, wall_ms())
                    }
                }
            };
            app.hub.send("explored", &json!({}));
            r
        }
        "fill_stop" => app.nav.lock().unwrap().fill_stop(),
        "solid" => {
            let r = app.nav.lock().unwrap().solid(v["body"].as_str().unwrap_or(""), v["t"].as_i64().unwrap_or(0));
            app.hub.send("explored", &json!({}));
            r
        }
        "cave_walk" => app.nav.lock().unwrap().cave_walk(v["on"] == true, wall_ms()),
        "cave" => app.nav.lock().unwrap().cave(v["body"].as_str().unwrap_or(""), v["t"].as_i64().unwrap_or(0), v["yes"] == true),
        "estimate" | "drop_estimate" => {
            let (mut nav, body) = (app.nav.lock().unwrap(), v["body"].as_str().unwrap_or(""));
            let r = if action == "estimate" { nav.estimate(body, &v["corners"], wall_ms()) } else { nav.drop_estimate(body, v["id"].as_i64().unwrap_or(0)) };
            app.hub.send("explored", &json!({}));
            r
        }
        // The mapping mission (nav/survey.rs).
        "survey_start" => {
            let num = |k: &str| v[k].as_f64().unwrap_or(f64::NAN);
            app.nav.lock().unwrap().survey_start(v["body"].as_str().unwrap_or(""), num("lat"), num("lon"), num("size"), v["lines"].as_u64().unwrap_or(0) as usize, wall_ms())
        }
        "survey_end" => { app.nav.lock().unwrap().survey_end(); Ok("Mission ended. What you put on the map stays.".into()) }
        "survey" => {
            let r = app.nav.lock().unwrap().survey_do(v, wall_ms());
            r.map(|(line, news)| {
                if let Some(n) = news {
                    surveyed(app, n);
                }
                line
            })
        }
        "drop_height" => app.nav.lock().unwrap().drop_height(v["body"].as_str().unwrap_or("")),
        "cover" => {
            app.nav.lock().unwrap().cover(v["body"].as_str().unwrap_or(""));
            Ok("Covered again.".into())
        }
        "delete" => {
            app.nav.lock().unwrap().delete(id.unwrap_or(0));
            naming::done(app, id.unwrap_or(0));
            Ok("Deleted.".into())
        }
        _ => Err("Unknown action".into()),
    };
    let view = app.nav.lock().unwrap().view(wall_ms());
    app.hub.send("nav", &view);
    match r {
        Ok(s) => (true, s),
        Err(e) => (false, e),
    }
}

/// Saves the newest fix. `jump` says whether it's a quantum destination (left out: the app goes by
/// where you've quantum travelled to). Kind "jump" (voice) is a location marked as one.
fn nav_save(app: &App, v: &Value) -> Result<String, String> {
    let s = |k: &str| v[k].as_str().unwrap_or("");
    let jump = (s("kind") == "jump").then_some(true).or(v["jump"].as_bool());
    let space = s("kind") == "space" || v["space"].as_bool() == Some(true);
    let kind = match s("kind") { "jump" => "place", "space" => "other", k => k };
    let frame = app.hub.last_frame_value();
    let mut nav = app.nav.lock().unwrap();
    let b = if v["here"] == true { nav.save_here(s("name"), kind, s("ore"), frame.as_ref(), wall_ms())? } else { nav.save(s("name"), kind, s("ore"))? };
    if let Some(on) = jump {
        nav.set_jump(b.id, on)?;
    }
    if space {
        nav.set_space(b.id, true)?;
    }
    let in_space = space || crate::nav::is_space(&b.body);
    let is_jump = jump.unwrap_or_else(|| nav.is_jump(&b));
    drop(nav);
    if v["here"] == true {
        marks::await_photo(app, b.id, &b.name);
    }
    Ok(format!("Saved {}{}{} as {}{}.", if b.flown { "about here: " } else { "" }, kind_words(&b.kind), if in_space { " in space" } else { "" }, b.name, if is_jump { ", a quantum destination" } else { "" }))
}

/// The pages and the card over the game follow the search for a marker.
fn finder_changed(app: &App, said: Option<&str>) {
    let v = app.nav.lock().unwrap().finder_view(wall_ms());
    if let Some(s) = said {
        marks::card(app, match v["step"].as_u64() { Some(3) => "How far is it?", Some(4) => "Waypoint set", _ => "Find a marker" }, s);
    }
    app.hub.send("marker", &v);
}

/// The distance to the marker, said or typed.
fn marker_far(app: &App, m: f64) -> Result<String, String> {
    let r = app.nav.lock().unwrap().finder_far(m, wall_ms());
    let said = match &r {
        Ok((_, s)) | Err(s) => s.clone(),
    };
    finder_changed(app, Some(&said));
    r.map(|(_, s)| s)
}

async fn marker_get(State(app): State<St>) -> Json<Value> {
    Json(app.nav.lock().unwrap().finder_view(wall_ms()))
}

/// Words said while the distance to a marker is asked for; the line that answers them.
fn marker_said(app: &App, said: &str) -> Option<String> {
    if !app.nav.lock().unwrap().finder_waits(wall_ms()) {
        return None;
    }
    let line = marker_far(app, crate::nav::distance_in(said)?).unwrap_or_else(|e| e);
    app.hub.send("nav", &app.nav.lock().unwrap().view(wall_ms()));
    app.hub.say(&line, "voice");
    Some(line)
}

/// A new position came in by itself: show the "What is this spot?" pop-up, and say the way to
/// the waypoint if one is set, else ask.
fn nav_ask(app: &App) {
    // The line to a marker of the game.
    let said = app.nav.lock().unwrap().finder_fix(wall_ms());
    if let Some(said) = said {
        app.hub.send("nav", &app.nav.lock().unwrap().view(wall_ms()));
        finder_changed(app, Some(&said));
        app.hub.say(&said, "voice");
        return;
    }
    let (view, words) = {
        let nav = app.nav.lock().unwrap();
        (nav.view(wall_ms()), nav.fix_words())
    };
    app.hub.send("nav", &view);
    // At a mission's objective: what the ground is like.
    if let Some(q) = marks::ground(app).or_else(|| marks::base_off(app, app.hub.last_frame_value().as_ref())) {
        app.hub.say(&words.map_or(q.clone(), |w| format!("{w} {q}")), "voice");
        return;
    }
    // Heading for a waypoint: just say the way (no pop-up at every update while you walk).
    if words.is_none() {
        app.hub.send("nav_ask", &json!({ "fix": view["fix"], "guidance": words }));
    }
    match words {
        Some(w) => app.hub.say(&w, "voice"),
        None => app.hub.say("Position taken. What is this spot? Say save location, save quantum destination, save base, save cave, save mining spot or save enemy, or pick any type on screen.", "voice"),
    }
}

fn kind_words(k: &str) -> &'static str {
    match k {
        "cave" => "cave",
        "mining" => "mining spot",
        "station" => "station",
        "rockstation" => "asteroid station",
        "asteroids" => "asteroid area",
        "planet" => "planet",
        "moon" => "moon",
        "nebula" => "nebula",
        "gate" => "jump point",
        "city" => "city",
        "wreck" => "wreck",
        "base" => "base",
        "camp" => "camp",
        "secret" => "secret location",
        "favourite" => "favourite",
        "enemy" => "enemy location",
        "mission" => "mission objective",
        "other" => "spot",
        _ => "location",
    }
}

async fn nav_get(State(app): State<St>) -> Json<Value> {
    Json(app.nav.lock().unwrap().view(wall_ms()))
}

#[derive(Deserialize)]
struct AroundAsk {
    #[serde(default)]
    before: i64,
}

/// The heights around the ship for the live terrain overlay.
async fn nav_around(State(app): State<St>, axum::extract::Query(q): axum::extract::Query<AroundAsk>) -> Json<Value> {
    let ship = app.hub.last_frame_value();
    Json(app.nav.lock().unwrap().around(ship.as_ref(), q.before, wall_ms()))
}

/// With who mapped it, unless a friend did and is named already.
fn credited(mut s: crate::nav::Shared, by: &str) -> crate::nav::Shared {
    if s.by.is_empty() {
        s.by = crate::nav::clean_by(by);
    }
    s
}

/// Points, titles and numbers of the mapper game, all of this PC.
async fn mapper_get(State(app): State<St>) -> Json<Value> {
    Json(app.mapper.lock().unwrap().view(wall_ms()))
}

async fn mapper_set(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    let view = {
        let mut m = app.mapper.lock().unwrap();
        m.set(&v, wall_ms());
        let mut view = m.view(wall_ms());
        // The Overlays page's button: the overlay plays an example.
        if v["demo"] == true {
            view["demo"] = json!(true);
        }
        view
    };
    app.hub.send("mapper", &view);
    Json(view).into_response()
}

/// Playlists of the player's own files. The windows to pick from are the PC's own.
async fn music_do(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let picked = match action.as_str() {
        "files" => Some(tokio::task::spawn_blocking(|| crate::clips::pick_files("Music", crate::music::ENDINGS)).await),
        "folder" => Some(tokio::task::spawn_blocking(|| crate::clips::pick_folder().map(|p| p.into_iter().collect())).await),
        "path" => Some(Ok(Ok(vec![PathBuf::from(v["path"].as_str().unwrap_or("").trim().trim_matches('"'))]))),
        _ => None,
    };
    let done = match picked {
        None => app.music.lock().unwrap().change(&action, &v, wall_ms()).map(|()| None),
        Some(Ok(Ok(paths))) if paths.is_empty() => Ok(None),
        // A folder can be big or on a slow disk.
        Some(Ok(Ok(paths))) => {
            let app = app.clone();
            tokio::task::spawn_blocking(move || app.music.lock().unwrap().add(&v["id"], paths, wall_ms()).map(Some)).await.unwrap_or_else(|_| Err("Couldn't look there.".into()))
        }
        Some(Ok(Err(e))) => Err(e),
        Some(Err(_)) => Err("Couldn't open the window to pick from.".into()),
    };
    match done {
        Ok(added) => {
            let mut view = app.music.lock().unwrap().view();
            app.hub.send("music", &view);
            view["added"] = json!(added);
            Json(view).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

async fn music_file(State(app): State<St>, Path((list, file)): Path<(u64, usize)>, headers: HeaderMap) -> Response {
    let found = app.music.lock().unwrap().file(list, file);
    match found {
        Some((p, kind)) => send_file(&p, kind, &headers).await,
        None => error(StatusCode::NOT_FOUND, "That file is gone."),
    }
}

/// How high the corners of an area are that the player is marking, null where nothing tells it.
async fn nav_corners(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    match app.nav.lock().unwrap().corners(v["body"].as_str().unwrap_or(""), &v["corners"], wall_ms()) {
        Ok(h) => Json(json!({ "ok": true, "heights": h })).into_response(),
        Err(e) => Json(json!({ "ok": false, "error": e })).into_response(),
    }
}

/// A saved spot as a link, code and QR picture, with the name and planet the player typed.
async fn nav_share(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    let s = |k: &str| v[k].as_str().unwrap_or("");
    if let Err(e) = radio::position::allowed(&app) {
        return error(StatusCode::FORBIDDEN, e);
    }
    let shared = app.nav.lock().unwrap().share(v["id"].as_u64().unwrap_or(0), s("name"), s("body")).map(|x| credited(x, s("by")));
    match shared {
        Ok(x) => Json(json!({ "ok": true, "link": x.link(), "code": x.code(), "qr": crate::tablet::qr_svg(&x.link()) })).into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

/// Looks at a friend's link, code or QR picture; saves nothing (that is the "import" action).
async fn nav_shared(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    let read = match v["image"].as_str() {
        Some(i) => {
            let i = i.to_owned();
            tokio::task::spawn_blocking(move || crate::nav::read_qr(&i)).await.unwrap_or_else(|_| Err("Can't read this picture.".into()))
        }
        None => crate::nav::Shared::read(v["code"].as_str().unwrap_or("")),
    };
    match read {
        Ok(x) => {
            let placed = app.nav.lock().unwrap().placeable(&x);
            Json(json!({ "ok": true, "spot": x, "code": x.code(), "placed": placed })).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

/// The picked spots as one list file, with the names and planets the player typed.
async fn nav_list_write(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    if let Err(e) = radio::position::allowed(&app) {
        return error(StatusCode::FORBIDDEN, e);
    }
    let rows = v["spots"].as_array().map(Vec::as_slice).unwrap_or_default();
    let by = crate::nav::clean_by(v["by"].as_str().unwrap_or(""));
    let list = {
        let nav = app.nav.lock().unwrap();
        let list: Result<Vec<_>, String> = rows.iter().map(|s| nav.share(s["id"].as_u64().unwrap_or(0), s["name"].as_str().unwrap_or(""), s["body"].as_str().unwrap_or("")).map(|x| credited(x, &by))).collect();
        list
    };
    // Spots alone: each player maps the ground themselves.
    let l = match list {
        Ok(l) if l.is_empty() => return error(StatusCode::BAD_REQUEST, "Pick at least one spot."),
        Ok(l) => l,
        Err(e) => return error(StatusCode::BAD_REQUEST, e),
    };
    // Only pictures the player ticked.
    let ids: Vec<(usize, u64)> = rows.iter().enumerate().filter(|(_, s)| s["picture"] == true).filter_map(|(i, s)| Some((i, s["id"].as_u64()?))).collect();
    if ids.len() > crate::nav::PICTURES {
        return error(StatusCode::BAD_REQUEST, format!("{} pictures at most in one file.", crate::nav::PICTURES));
    }
    let a = app.clone();
    let pictures: Vec<_> = tokio::task::spawn_blocking(move || ids.iter().filter_map(|(i, id)| pins::to_share(&a, *i, *id)).collect()).await.unwrap_or_default();
    Json(json!({ "ok": true, "count": l.len(), "file": crate::nav::write_list(&l, &[], &[], &pictures), "text": crate::nav::list_text(&crate::nav::write_list(&l, &[], &[], &[])), "pictures": pictures.len() })).into_response()
}

/// Looks at a friend's list file; saves nothing.
async fn nav_list_read(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    match crate::nav::read_list(v["text"].as_str().unwrap_or("")) {
        Ok(crate::nav::List { spots: l, bad, maps, fields, pictures }) => {
            let nav = app.nav.lock().unwrap();
            let have = nav.duplicates(&l);
            let rows: Vec<Value> = l.iter().zip(have).map(|(s, h)| json!({ "spot": s, "code": s.code(), "placed": nav.placeable(s), "have": h })).collect();
            // Files from 0.4.168 and before can hold painted ground too: that isn't taken in.
            let more = !maps.is_empty() || !fields.is_empty();
            Json(json!({ "ok": true, "spots": rows, "bad": bad, "more": more, "pictures": pictures })).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

/// Saves the spots the player ticked in a friend's list.
async fn nav_list_import(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    let list: Vec<_> = v["codes"].as_array().into_iter().flatten().filter_map(|c| crate::nav::Shared::read(c.as_str()?).ok()).collect();
    let r = {
        let mut nav = app.nav.lock().unwrap();
        let r = nav.import(&list);
        // The ones they have already get the other names.
        let also: Vec<_> = v["also"].as_array().into_iter().flatten().filter_map(|c| crate::nav::Shared::read(c.as_str()?).ok()).collect();
        let named = nav.mark_also(&also, v["me"].as_str().unwrap_or(""));
        r.map(|(new, had)| (new, had, named))
    };
    match r {
        Ok((new, had, named)) => {
            let (a, spots, pictures) = (app.clone(), new.clone(), v["pictures"].clone());
            let _ = tokio::task::spawn_blocking(move || pins::take_in(&a, &spots, &pictures)).await;
            app.hub.send("nav", &app.nav.lock().unwrap().view(wall_ms()));
            app.hub.send("explored", &json!({}));
            let n = new.len();
            Json(json!({ "ok": true, "message": format!("{}{}", if n == 0 && named > 0 { String::new() } else { format!("Saved {n} spot{}.", if n == 1 { "" } else { "s" }) }, if named > 0 { format!(" Added names to {named} place{} you both marked.", if named == 1 { "" } else { "s" }) } else if had > 0 { format!(" {had} you already had.") } else { String::new() }) })).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

/// Paints on a planet: { body, dabs }, { body, undo }, { body, clear } or { body, world }. Answers with its map.
async fn nav_paint(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    let planet = v["body"].as_str().unwrap_or("");
    let (r, map, view) = {
        let mut nav = app.nav.lock().unwrap();
        let r = if crate::nav::is_space(planet) {
            if v["undo"] == true {
                nav.unpaint_field(planet)
            } else if v["clear"] == true {
                nav.clear_fields(planet);
                Ok(())
            } else {
                nav.paint_field(planet, &v["dabs"])
            }
        } else if v["undo"] == true {
            nav.unpaint(planet)
        } else if v["clear"] == true {
            nav.clear_paint(planet);
            Ok(())
        } else if let Some(w) = v["world"].as_str() {
            nav.set_world(planet, w)
        } else {
            nav.paint(planet, &v["dabs"], wall_ms())
        };
        (r, nav.explored(planet), nav.view(wall_ms()))
    };
    app.hub.send("nav", &view);
    match r {
        Ok(()) => Json(json!({ "ok": true, "explored": map })).into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

/// The uncovered part of one planet's map, or of the map of space.
async fn nav_explored(State(app): State<St>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Json<Value> {
    let (nav, body) = (app.nav.lock().unwrap(), q.get("body").map_or("", String::as_str));
    // "who": one person's map, "me" for the player's own; else everyone's together.
    Json(match q.get("who").map(String::as_str) {
        Some("me") => nav.explored_by(body, ""),
        Some(w) => nav.explored_by(body, w.strip_prefix("by:").unwrap_or(w)),
        None => nav.explored(body),
    })
}

/// Where the player went in past sessions: the saved recaps plus the positions they took.
async fn nav_history(State(app): State<St>) -> Json<Value> {
    app.hub.recap.lock().unwrap().save();
    let a = app.clone();
    tokio::task::spawn_blocking(move || {
        let recaps = crate::recap::list(&a.sessions);
        Json(a.nav.lock().unwrap().history(&recaps))
    })
    .await
    .unwrap_or_else(|_| Json(json!({ "sessions": [], "positions": 0 })))
}

async fn nav_post(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    // A quick mark on the Dashboard: the same as saying its words.
    let quick = action == "mark";
    let (action, v) = match (action.as_str(), v["phrase"].as_str().filter(|p| marks::known(p)).and_then(crate::copilot::parse)) {
        ("mark", Some(crate::copilot::Command::Nav(n))) => {
            let (a, kind) = nav_action(n);
            (a.to_owned(), json!({ "kind": kind, "here": true }))
        }
        _ => (action, v),
    };
    let asked = marks::asked(&app);
    let answer = quick || (matches!(action.as_str(), "save_here" | "ground" | "move_here") && marks::landing(&app));
    let (ok, line) = nav_do(&app, &action, &v).await;
    if answer && action != "marks" && asked == marks::asked(&app) {
        marks::close(&app, Some((&line, ok)));
    }
    let mut view = app.nav.lock().unwrap().view(wall_ms());
    view["ok"] = json!(ok);
    view["message"] = json!(line);
    if quick && ok && action == "save_here" {
        view["photo"] = marks::saved_now(&app);
    }
    Json(view).into_response()
}

/// The player's own lists (refinery jobs, blueprints), kept on this PC.
async fn list_get(State(app): State<St>, Path(kind): Path<String>) -> Response {
    if crate::lists::limit(&kind).is_none() {
        return error(StatusCode::NOT_FOUND, "Unknown list");
    }
    Json(json!({ "items": crate::lists::read(&app.data_dir, &kind) })).into_response()
}

async fn list_set(State(app): State<St>, Path(kind): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return error(StatusCode::BAD_REQUEST, "Bad request"),
    };
    let items = match crate::lists::clean(&kind, &v["items"]) {
        Ok(i) => i,
        Err(e) => return error(StatusCode::BAD_REQUEST, e),
    };
    if let Err(e) = crate::lists::write(&app.data_dir, &kind, &items) {
        return error(StatusCode::INTERNAL_SERVER_ERROR, format!("Couldn't save: {e}"));
    }
    app.hub.send("lists", &json!({ "kind": kind }));
    Json(json!({ "items": items })).into_response()
}

/// Trade data from UEX (see uex.rs): only the resources and parameters the Trade page uses.
async fn uex_get(State(app): State<St>, Path(resource): Path<String>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Response {
    match app.uex.get(&resource, &q).await {
        Ok(data) => Json(json!({ "data": data })).into_response(),
        Err(e) => error(StatusCode::BAD_GATEWAY, e),
    }
}

/// Who is asking: this PC, or a paired tablet (and, on the PC, whether tablet access is on).
async fn client_info(State(app): State<St>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>) -> Json<Value> {
    if tablet.is_some() {
        return Json(json!({ "tablet": true }));
    }
    let v = app.tablet.view();
    let online = v["devices"].as_array().map_or(0, |d| d.iter().filter(|d| d["online"] == true).count());
    Json(json!({ "tablet": false, "tabletOn": v["running"], "tabletsOnline": online }))
}

async fn tablet_info(State(app): State<St>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>) -> Response {
    if tablet.is_some() {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    Json(app.tablet.view()).into_response()
}

/// The QR code for the chosen address (?i=0 is the best one), with the pairing code in it.
async fn tablet_qr(State(app): State<St>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Response {
    if tablet.is_some() || app.tablet.running_port().is_none() {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let i: usize = q.get("i").and_then(|v| v.parse().ok()).unwrap_or(0);
    let urls = app.tablet.urls();
    let Some(url) = urls.get(i).or(urls.first()).and_then(|u| u["pairUrl"].as_str()) else { return error(StatusCode::NOT_FOUND, "No home-network address") };
    match crate::tablet::qr_svg(url) {
        Some(svg) => ([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "no-store")], svg).into_response(),
        None => error(StatusCode::INTERNAL_SERVER_ERROR, "QR code failed"),
    }
}

/// Tablet access settings, from the app on this PC only: on, off, new-code, port, remove.
async fn tablet_action(State(app): State<St>, Path(action): Path<String>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap, body: Bytes) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: Value = if body.is_empty() { json!({}) } else { serde_json::from_slice(&body).unwrap_or(json!({})) };
    let message = match action.as_str() {
        "on" => match app.tablet.start(router(app.clone())).await {
            Ok(port) => format!("Tablet access is on (port {port}). Pair a tablet with the QR code or the code."),
            Err(e) => return error(StatusCode::CONFLICT, e),
        },
        "off" => {
            app.tablet.stop();
            "Tablet access is off. Paired devices stay paired for next time.".to_owned()
        }
        "new-code" => {
            app.tablet.new_code();
            "New pairing code made.".to_owned()
        }
        "port" => {
            let port = b["port"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(0);
            if let Err(e) = app.tablet.set_port(port) {
                return error(StatusCode::BAD_REQUEST, e);
            }
            if app.tablet.running_port().is_some() {
                if let Err(e) = app.tablet.start(router(app.clone())).await {
                    return error(StatusCode::CONFLICT, e);
                }
            }
            format!("Port {port} saved.")
        }
        "remove" => {
            let id = b["id"].as_str().unwrap_or("");
            if id.is_empty() {
                return error(StatusCode::BAD_REQUEST, "Which device?");
            }
            app.tablet.remove(id);
            if id == "all" { "All devices removed.".to_owned() } else { "Device removed.".to_owned() }
        }
        _ => return error(StatusCode::NOT_FOUND, "Unknown action"),
    };
    let mut v = app.tablet.view();
    v["message"] = json!(message);
    Json(v).into_response()
}

fn error(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({ "error": msg.into() }))).into_response()
}

/// Requests that change something must come from this dashboard: a JSON body (which forces a CORS
/// preflight that this server never answers) and, when the browser sends one, a same-origin Origin.
fn from_this_page(headers: &HeaderMap) -> bool {
    let json_body = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/json"));
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    let same_origin = match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        None => true,
        Some(o) => reqwest::Url::parse(o).ok().is_some_and(|u| {
            let h = match (u.host_str(), u.port()) {
                (Some(h), Some(p)) => format!("{h}:{p}"),
                (Some(h), None) => h.to_owned(),
                _ => String::new(),
            };
            !h.is_empty() && h.eq_ignore_ascii_case(host)
        }),
    };
    json_body && same_origin
}

fn parse<T: for<'de> Deserialize<'de>>(body: &Bytes) -> Result<T, Response> {
    serde_json::from_slice(body).map_err(|_| error(StatusCode::BAD_REQUEST, "Bad request"))
}

async fn stream_events(State(app): State<St>) -> Sse<impl Stream<Item = Result<SseEvent, Infallible>>> {
    let mut first = vec![Ok(SseEvent::default().event("status").data(app.hub.status().to_string()))];
    if let Some(f) = app.hub.last_frame() {
        first.push(Ok(SseEvent::default().event("frame").data(&*f)));
    }
    first.push(Ok(SseEvent::default().event("overlaytheme").data(overlay_view(&app).to_string())));
    first.push(Ok(SseEvent::default().event("obs").data(obs::view(&app).to_string())));
    first.push(Ok(SseEvent::default().event("shiplook").data(app.ship_look.lock().unwrap().to_string())));
    let live = BroadcastStream::new(app.hub.subscribe()).filter_map(|r| async move {
        match r {
            Ok(ev) => Some(Ok(SseEvent::default().event(ev.kind).data(&*ev.data))),
            Err(BroadcastStreamRecvError::Lagged(_)) => None, // a slow page skips frames; the next one is complete
        }
    });
    Sse::new(stream::iter(first).chain(live)).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping"))
}

async fn set_passphrase(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let Source::Live(live) = &app.source else { return error(StatusCode::CONFLICT, "Not in live mode") };
    #[derive(Deserialize)]
    struct B {
        passphrase: String,
        #[serde(default)]
        remember: bool,
    }
    let b: B = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    // Kept in memory, never logged. Saved only if the player ticked Remember, and then only
    // encrypted for their account on this PC (SDK: never store it in clear text).
    match live.set_passphrase(&b.passphrase) {
        Ok(()) => {
            if b.remember {
                let (path, pass) = (app.secret_path.clone(), b.passphrase.trim().to_string());
                let saved = tokio::task::spawn_blocking(move || crate::secret::save(&path, &pass)).await;
                if let Err(e) = saved.unwrap_or_else(|e| Err(e.to_string())) {
                    return error(StatusCode::BAD_REQUEST, format!("Connecting, but {e}"));
                }
            } else {
                crate::secret::forget(&app.secret_path);
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

async fn passphrase_info(State(app): State<St>) -> Json<Value> {
    Json(json!({ "canRemember": crate::secret::available(), "saved": app.secret_path.exists() }))
}

async fn forget_passphrase(State(app): State<St>, headers: HeaderMap) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    crate::secret::forget(&app.secret_path);
    Json(json!({ "saved": false })).into_response()
}

async fn list_actions(State(app): State<St>) -> Json<Value> {
    match app.source.list_actions().await {
        Ok(actions) => Json(json!({ "actions": actions })),
        Err(e) => Json(json!({ "actions": [], "error": e })),
    }
}

/// One button press from the page. Each press sends exactly one documented action; nothing here
/// ever presses on its own, repeats, or chains presses (SDK licence §4).
async fn press(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    #[derive(Deserialize)]
    struct B {
        action: String,
    }
    let b: B = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let ok_name = !b.action.is_empty() && b.action.len() <= 64 && b.action.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
    if !ok_name {
        return Json(json!({ "status": "error", "message": "bad action" })).into_response();
    }
    let r = app.source.trigger(&b.action).await;
    println!("[action] {} -> {}", b.action, r.status);
    Json(r).into_response()
}

fn squad_view(app: &App, s: &Squad) -> Value {
    match s {
        Squad::None => json!({ "role": "none", "defaultPort": SQUAD_PORT, "networks": crate::squad::guard::networks(), "relay": org::read_config(&app.discord.config_path).relay_url }),
        Squad::Host(h) => {
            let st = h.state();
            json!({ "role": "host", "code": h.code(), "port": h.port, "addresses": h.addresses(), "door": h.door(), "invite": h.relay().map(|r| r.0), "line": h.relay().map(|r| r.1), "selfId": h.self_id, "name": st.name, "version": st.version, "members": st.members })
        }
        Squad::Member(m) => {
            let (st, err) = m.view();
            let mut v = json!({ "role": "member", "host": m.base, "relayed": m.relayed(), "selfId": m.id, "error": err, "members": [] });
            if let Some(st) = st {
                v["name"] = json!(st.name);
                v["version"] = json!(st.version);
                v["members"] = json!(st.members);
            }
            v
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SquadBody {
    name: String,
    handle: String,
    port: Option<u16>,
    /// The networks to host on; none given: Tailscale only.
    listen: Option<Vec<String>>,
    /// Whether the host lets each one in; not given: yes.
    ask: Option<bool>,
    /// Host through our relay. With this and no networks given, no port is opened.
    relay: bool,
    url: String,
    key: String,
    locked: Option<bool>,
    yes: bool,
    address: String,
    code: String,
    id: String,
    #[serde(flatten)]
    status: Value,
}

/// Saves the relay's address once it has let us in. Empty: no relay.
async fn set_relay(app: &St, url: &str, key: &str) -> Result<(), String> {
    let (url, key) = (url.trim(), key.trim());
    let url = if url.is_empty() { String::new() } else { crate::squad::relay::tidy_base(url)? };
    if key.len() > 200 {
        return Err("That key is too long.".into());
    }
    if !url.is_empty() {
        crate::squad::relay::test(&url, key).await?;
    }
    let mut cfg = org::read_config(&app.discord.config_path);
    (cfg.relay_key, cfg.relay_url) = (if url.is_empty() { String::new() } else { key.to_owned() }, url);
    org::write_config(&app.discord.config_path, &cfg)
}

async fn squad_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: SquadBody = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    if action == "relay" {
        return match set_relay(&app, &b.url, &b.key).await {
            Ok(()) => Json(squad_view(&app, &*app.squad.lock().await)).into_response(),
            Err(e) => error(StatusCode::BAD_REQUEST, e),
        };
    }
    let mut squad = app.squad.lock().await;
    let result: Result<(), String> = async {
        match action.as_str() {
            "host" => {
                if !matches!(*squad, Squad::None) {
                    return Err("Leave the current session first.".into());
                }
                let cfg = org::read_config(&app.discord.config_path);
                if b.relay && cfg.relay_url.is_empty() {
                    return Err("Set up the relay first.".into());
                }
                let on = match b.listen.as_deref() {
                    None | Some([]) if b.relay => vec![],
                    l => crate::squad::guard::pick(l, &crate::squad::guard::networks())?,
                };
                let h = SquadHost::start(&b.name, &b.handle, &on, b.port.unwrap_or(SQUAD_PORT), b.ask != Some(false), b.relay.then_some((cfg.relay_url.as_str(), cfg.relay_key.as_str()))).await?;
                let hub = app.hub.clone();
                h.on_knock(Arc::new(move |who| {
                    hub.say(&format!("{who} wants to join your squad. Press Let in on the Squad page."), "voice");
                    hub.send("radio", &json!({})); // the Dashboard's Squad panel shows them at once
                }));
                println!("[squad] hosting{}{}", if h.port > 0 { format!(" on port {}", h.port) } else { String::new() }, if b.relay { " through the relay" } else { "" });
                h.on_radio(radio::from_squad(&app));
                h.on_talk(radio::talk_from_squad(&app));
                h.on_hail(radio::hails::from_squad(&app));
                h.on_voice(radio::inapp::from_squad(&app));
                h.on_live(radio::private::from_squad(&app));
                *squad = Squad::Host(h);
                radio::in_a_squad(&app);
            }
            "join" => {
                if !matches!(*squad, Squad::None) {
                    return Err("Leave the current session first.".into());
                }
                let m = SquadMember::join_from(&crate::squad::pc_secret(&app.data_dir), &b.address, &b.code, &b.handle).await?;
                println!("[squad] joined {}", m.base);
                radio::faces::follow(&app, m.id.clone(), m.radio_link());
                *squad = Squad::Member(m);
                radio::in_a_squad(&app);
            }
            "leave" => match std::mem::replace(&mut *squad, Squad::None) {
                Squad::Host(h) => h.stop(),
                Squad::Member(m) => m.leave().await,
                Squad::None => {}
            },
            "status" => {
                let input: StatusInput = serde_json::from_value(b.status.clone()).map_err(|_| "Bad request".to_owned())?;
                match &*squad {
                    Squad::None => return Err("You're not in a session.".into()),
                    Squad::Host(h) => h.set_own_status(&input)?,
                    Squad::Member(m) => m.set_status(&input).await?,
                }
            }
            "kick" => match &*squad {
                Squad::Host(h) => {
                    h.kick(&b.id);
                }
                _ => return Err("Only the host can remove people.".into()),
            },
            "admit" | "door" | "code" => match &*squad {
                Squad::Host(h) if action == "admit" => {
                    if !h.answer(&b.id, b.yes) {
                        return Err("They aren't waiting any more.".into());
                    }
                }
                Squad::Host(h) if action == "door" => h.set_door(b.ask, b.locked),
                Squad::Host(h) => h.renew_code(),
                _ => return Err("Only the host can do that.".into()),
            },
            _ => return Err("Unknown squad action".into()),
        }
        Ok(())
    }
    .await;
    let view = squad_view(&app, &squad);
    drop(squad);
    if action == "leave" {
        radio::hails::left(&app);
    }
    if action == "host" {
        radio::squad_started(&app).await;
    }
    match result {
        Ok(()) => Json(view).into_response(),
        // The page asks again until the host has answered.
        Err(e) if e == crate::squad::WAITING => error(StatusCode::TOO_EARLY, e),
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

async fn org_info(State(app): State<St>) -> Json<Value> {
    Json(json!({ "configured": app.discord.configured(), "activities": org::ACTIVITIES, "lookingFor": org::LOOKING_FOR, "conditions": org::CONDITIONS }))
}

async fn org_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    match action.as_str() {
        "webhook" => {
            #[derive(Deserialize, Default)]
            #[serde(default)]
            struct B {
                url: String,
            }
            let b: B = match parse(&body) {
                Ok(b) => b,
                Err(r) => return r,
            };
            match org::set_webhook(&app.discord.config_path, &b.url) {
                Ok(()) => Json(json!({ "ok": true })).into_response(),
                Err(e) => error(StatusCode::BAD_REQUEST, e),
            }
        }
        "post" => {
            let input: StatusInput = match parse(&body) {
                Ok(b) => b,
                Err(r) => return r,
            };
            match app.discord.post(&input).await {
                Ok(()) => {
                    println!("[org] status posted to Discord");
                    Json(json!({ "ok": true })).into_response()
                }
                Err(e) => error(StatusCode::BAD_REQUEST, e),
            }
        }
        _ => error(StatusCode::NOT_FOUND, "Not found"),
    }
}

// ---------------------------------------------------------------- copilot

async fn voice_command(app: &St, text: &str) -> Value {
    use crate::copilot::{already, answer, confirmation, current_state, parse, refusal, Command};
    use crate::meaning::resolve;
    let heard = text.chars().take(120).collect::<String>();
    let frame = app.hub.last_frame_value();
    let asked = marks::asked(app);
    let (reply, ok, action) = match resolve(&heard) {
        None => ("Sorry, I didn't catch that.".to_owned(), false, None),
        Some(Command::Query(q)) => (answer(q, frame.as_ref()), true, None),
        Some(Command::Replay) => match save_replay(app, By::Voice).await {
            Ok(v) if v["video"].is_string() || v["key"]["sent"] == true => ("Saved the last minute, with your video.".into(), true, None),
            Ok(_) if matches!(org::read_config(&app.discord.config_path).blackbox.recorder.as_str(), "nvidia" | "amd" | "gamebar") => {
                let k = app.replay_key.lock().unwrap().clone();
                (format!("Saved the last minute. Press {} to keep the video.", if k.is_empty() { "your replay key".into() } else { crate::clips::spoken(&k) }), true, None)
            }
            Ok(_) => ("Saved the last minute.".into(), true, None),
            Err((_, e)) => (e, false, None),
        },
        Some(Command::Radio(what)) => match roleplay::ask(app, what).await {
            Ok(()) => ("Done, see the card.".into(), true, None),
            Err(e) => (e, false, None),
        },
        Some(Command::Nav(n)) => {
            let (action, kind) = nav_action(n);
            let (ok, line) = nav_do(app, action, &json!({ "kind": kind, "here": true })).await;
            (line, ok, None)
        }
        // A switch that must end up on or off, but the game doesn't show which it is: pressing it
        // could do the opposite.
        Some(Command::Action { action, label, want: Some(_) })
            if parse(&heard).is_none() && frame.as_ref().is_some_and(|f| f.pointer("/vehicle/state").is_some() && current_state(action, f).is_none()) =>
        {
            (format!("I can't see whether {} is on or off, so I left it.", label.to_lowercase()), false, None)
        }
        Some(Command::Action { action, label, want }) => match already(action, label, want, frame.as_ref()) {
            Some(r) => (r, true, None),
            None => {
                let before = frame.as_ref().and_then(|f| current_state(action, f));
                // The one press this phrase asks for. Nothing else is ever sent.
                let r = app.source.trigger(action).await;
                println!("[voice] {action} -> {}", r.status);
                if r.status == "ok" {
                    tokio::time::sleep(Duration::from_millis(800)).await;
                    (confirmation(action, label, before, app.hub.last_frame_value().as_ref()), true, Some(action))
                } else {
                    (refusal(&r.status, label, &r.message), false, Some(action))
                }
            }
        },
    };
    // A roleplay card comes up without a word: the player is about to speak.
    if !(ok && matches!(resolve(&heard), Some(Command::Radio(_)))) {
        app.hub.say(&reply, "voice");
    }
    // A question that came up with it stays on.
    if asked == marks::asked(app) && !matches!(resolve(&heard), Some(Command::Nav(crate::copilot::NavCmd::Marks))) {
        marks::close(app, Some((&reply, ok)));
    }
    if let Some(Command::Nav(n)) = resolve(&heard).filter(|_| ok) {
        match n {
            crate::copilot::NavCmd::Save(_) => {
                if let Some(id) = marks::saved_now(app)["id"].as_u64() {
                    naming::ask(app, id);
                }
            }
            crate::copilot::NavCmd::UndoMark => naming::drop_it(app),
            _ => {}
        }
    }
    let v = json!({ "heard": heard, "reply": reply, "ok": ok, "action": action });
    app.hub.send("voice", &v);
    v
}

async fn copilot_info(State(app): State<St>) -> Json<Value> {
    use crate::copilot::{Command, PHRASES};
    let phrases: Vec<Value> = PHRASES
        .iter()
        .map(|(p, c)| match c {
            Command::Action { label, .. } => json!({ "phrase": p, "kind": "action", "label": label }),
            Command::Query(_) => json!({ "phrase": p, "kind": "question" }),
            Command::Replay => json!({ "phrase": p, "kind": "question" }),
            Command::Radio(_) => json!({ "phrase": p, "kind": "roleplay" }),
            Command::Nav(_) => json!({ "phrase": p, "kind": "location", "label": "Location bookmarks (after /showlocation)" }),
        })
        .collect();
    Json(json!({ "settings": *app.hub.settings.read().unwrap(), "phrases": phrases, "messages": crate::messages::catalog(), "limits": crate::limits::catalog() }))
}

fn chrono_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 40 && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '+')
}

async fn boost_info(State(app): State<St>) -> Json<Value> {
    let path = app.data_dir.join("boost.json");
    let v = tokio::task::spawn_blocking(move || {
        let st = crate::boost::read_state(&path);
        let plans = crate::boost::plans();
        let power = match &plans {
            Ok(list) => json!({
                "available": true,
                "plans": list,
                "active": list.iter().find(|p| p.active),
                "fast": crate::boost::fast_plan(list),
                "saved": st.saved_plan.as_ref().and_then(|g| list.iter().find(|p| &p.guid == g)),
            }),
            Err(e) => json!({ "available": false, "error": e }),
        };
        let shader = crate::boost::shader_info(crate::boost::shader_dir().as_deref());
        json!({ "power": power, "auto": st.auto, "checks": crate::boost::checks(), "shader": shader, "gameRunning": crate::boost::game_running() })
    })
    .await
    .unwrap_or_default();
    Json(v)
}

/// The game's version folders: the usual places, and next to the screenshots folder set on the Gallery page.
fn game_folders(app: &App) -> Vec<std::path::PathBuf> {
    let mut v = crate::gallery::detect_game_folders();
    let set = org::read_config(&app.discord.config_path).gallery_folder;
    if let Some(p) = std::path::Path::new(&set).parent().filter(|p| p.join("Bin64").is_dir()) {
        if !v.iter().any(|x| x == p) {
            v.insert(0, p.to_path_buf());
        }
    }
    v
}

/// This PC's parts and the game settings that suit them.
async fn boost_pc(State(app): State<St>) -> Json<Value> {
    use crate::boostpc as pc;
    let v = tokio::task::spawn_blocking(move || {
        let folders = game_folders(&app);
        let p = pc::detect(folders.first().map(|f| f.as_path()));
        let exes = pc::game_exes(&folders);
        let saved = !crate::boost::read_state(&app.data_dir.join("boost.json")).saved_gpu.is_empty();
        json!({
            "pc": p, "gpu": p.main_gpu(), "settings": pc::game_settings(&p), "driver": pc::driver_settings(&p), "notes": pc::pc_notes(&p),
            // Only matters with more than one graphics card (most laptops).
            "choice": { "offer": p.gpus.len() > 1, "found": !exes.is_empty(), "high": pc::gpu_choice(&exes), "saved": saved },
        })
    })
    .await
    .unwrap_or_default();
    Json(v)
}

/// Boost actions; each one is a single press by the player.
async fn boost_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let body: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let path = app.data_dir.join("boost.json");
    let app2 = app.clone();
    let r: Result<Value, String> = tokio::task::spawn_blocking(move || match action.as_str() {
        "power-on" => crate::boost::boost_on(&path).map(|n| json!({ "message": format!("Power plan: {n}. Press Restore to put your old plan back.") })),
        "power-off" => {
            app2.boost_auto_on.store(false, std::sync::atomic::Ordering::SeqCst);
            crate::boost::boost_off(&path).map(|n| json!({ "message": match n { Some(n) => format!("Power plan back to {n}."), None => "Nothing to restore.".to_owned() } }))
        }
        "auto" => {
            let mut st = crate::boost::read_state(&path);
            st.auto = body.get("on").and_then(Value::as_bool).unwrap_or(false);
            crate::boost::write_state(&path, &st).map(|_| json!({ "message": if st.auto { "The fast power plan will switch on while the game is connected." } else { "Auto power plan off." } }))
        }
        "close" => {
            let pid = body.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
            let started = body.get("started").and_then(Value::as_u64).unwrap_or(0);
            let name = body.get("name").and_then(Value::as_str).unwrap_or("");
            let force = body.get("force").and_then(Value::as_bool).unwrap_or(false);
            crate::boost::close_app(pid, name, started, force).map(|m| json!({ "message": m }))
        }
        "settings" => crate::boost::open_settings(body.get("page").and_then(Value::as_str).unwrap_or("")).map(|_| json!({ "message": "Opened Windows Settings." })),
        "gpu-on" => crate::boostpc::gpu_choice_on(&path, &crate::boostpc::game_exes(&game_folders(&app2))).map(|_| json!({ "message": "Windows will give Star Citizen your fast graphics card from its next start." })),
        "gpu-off" => crate::boostpc::gpu_choice_off(&path).map(|did| json!({ "message": if did { "Graphics choice put back as it was." } else { "Nothing to restore." } })),
        "clear-shaders" => match crate::boost::shader_dir() {
            Some(d) => crate::boost::clear_shaders(&d, crate::boost::game_running()).map(|mb| json!({ "message": format!("Cleared {mb} MB. The game rebuilds its shaders on the next start (the first load is slower).") })),
            None => Err("There's no shader cache to clear.".into()),
        },
        _ => Err("Not found".into()),
    })
    .await
    .unwrap_or_else(|_| Err("Failed.".into()));
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

/// Built-in recogniser: download or remove the model, or the Copilot page's mic test, which
/// only says which phrase was heard and never sends an action.
fn pending_options(app: &App) -> Option<Vec<String>> {
    let mut p = app.voice_pending.lock().unwrap();
    match &*p {
        Some((opts, at)) if at.elapsed() < PENDING_FOR => Some(opts.clone()),
        Some(_) => {
            *p = None;
            None
        }
        None => None,
    }
}

fn log_voice(app: &App, mut entry: Value) {
    entry["atMs"] = json!(chrono_ms());
    let mut log = app.voice_log.lock().unwrap();
    log.push_front(entry.clone());
    log.truncate(40);
    drop(log);
    app.hub.send("voice_log", &entry);
}

fn set_ptt(app: &App, state: &str, detail: &str) {
    let mut p = app.ptt.lock().unwrap();
    p["state"] = json!(state);
    p["detail"] = json!(detail);
    p["atMs"] = json!(chrono_ms());
    let v = p.clone();
    drop(p);
    app.hub.send("ptt", &v);
}

/// Asks the AI the player chose. The answer is text to show and speak, never a command.
async fn ask_local(app: &App, s: &crate::copilot::CopilotSettings, p: crate::ai::Prompt) -> Result<String, String> {
    if s.ai_engine != "builtin" {
        let prompt = if p.system.is_empty() { p.user } else { format!("{}\n\nPilot: {}", p.system, p.user) };
        return crate::copilot::ask_ai(s, &prompt, p.schema).await;
    }
    let last = std::sync::Mutex::new(std::time::Instant::now());
    app.ai
        .ask(s, &p, |text| {
            let mut last = last.lock().unwrap();
            if p.schema.is_none() && last.elapsed().as_millis() >= 100 {
                *last = std::time::Instant::now();
                app.hub.send("ai_text", &json!({ "text": text }));
            }
        })
        .await
}

/// A question about the player's own ship and state, answered out loud.
async fn ask_copilot(app: &App, s: &crate::copilot::CopilotSettings, question: &str) -> Result<String, String> {
    let a = ask_text(app, s, question).await?;
    app.hub.say(&a, "ai");
    Ok(a)
}

/// The same, only in writing.
async fn ask_text(app: &App, s: &crate::copilot::CopilotSettings, question: &str) -> Result<String, String> {
    let system = format!("{}\nMapping of planets: {}{}", crate::copilot::ask_system(app.hub.last_frame_value().as_ref()), app.mapper.lock().unwrap().words(), trade::briefing(app));
    ask_local(app, s, crate::ai::Prompt { system, user: crate::copilot::ask_question(question), max_tokens: 160, loose: false, schema: None }).await
}

/// Whether push-to-talk may be a question: switched on, and there is an AI to ask.
fn talks(app: &App) -> bool {
    let s = app.hub.settings.read().unwrap();
    s.ai_talk && (s.ai_engine == "ollama" || app.ai.installed(&s.ai_local))
}

/// The built-in AI, with how much memory this PC has, to show its share.
async fn ai_info(State(app): State<St>) -> Json<Value> {
    static PC: tokio::sync::OnceCell<Value> = tokio::sync::OnceCell::const_new();
    let pc = PC
        .get_or_init(|| async {
            let pc = tokio::task::spawn_blocking(|| crate::boostpc::detect(None)).await.ok();
            json!({ "ramMb": pc.as_ref().map(|p| p.ram_mb), "vramMb": pc.as_ref().and_then(|p| p.main_gpu()).map(|g| g.vram_mb) })
        })
        .await;
    let mut v = app.ai.status();
    v["pc"] = pc.clone();
    Json(v)
}

async fn ai_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let body: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let model = || crate::ai::model(body["model"].as_str().unwrap_or(""));
    let eyes = body["model"] == "eyes";
    let settings = app.hub.settings.read().unwrap().clone();
    let r = match action.as_str() {
        "download" if eyes => app.ai.get_eyes().then_some(()).ok_or("A download is already running.".to_owned()),
        "remove" if eyes => app.ai.remove_eyes().await,
        "download" => match model() {
            Some(m) => app.ai.get(m).then_some(()).ok_or("A download is already running.".to_owned()),
            None => Err("Pick a model from the list.".into()),
        },
        "cancel" => {
            app.ai.cancel();
            Ok(())
        }
        "remove" => match model() {
            Some(m) => app.ai.remove(m).await,
            None => Err("Pick a model from the list.".into()),
        },
        "load" => app.ai.load(&settings).await,
        "unload" => {
            app.ai.unload().await;
            Ok(())
        }
        _ => return error(StatusCode::NOT_FOUND, "Not found"),
    };
    match r {
        Ok(()) => ai_info(State(app)).await.into_response(),
        Err(e) => error(StatusCode::CONFLICT, e),
    }
}

fn kills_wanted(app: &App) -> Result<(), &'static str> {
    let s = app.hub.settings.read().unwrap();
    let (on, always, calls) = (s.alerts.kill_words, s.kill_always, !s.kill_calls.is_empty());
    drop(s);
    if !on {
        return Err("");
    }
    if !calls {
        return Err("The list of words is empty.");
    }
    if !app.listen.ready() {
        return Err("The built-in recogniser isn't downloaded yet.");
    }
    if always {
        return Ok(());
    }
    if !matches!(app.hub.status()["state"].as_str(), Some("live" | "mock")) {
        return Err("Waiting for the game.");
    }
    if app.hub.kills.lock().unwrap().on_contract() || radio::in_squad(app) { Ok(()) } else { Err("Waiting for a tracked contract or a squad session.") }
}

fn kills_view(app: &App) -> Value {
    let show = app.hub.settings.read().unwrap().voice_show;
    app.hub.kills.lock().unwrap().view(show)
}

async fn overheard(app: &Arc<App>, said: &str, ms: i64) {
    use crate::kills::Heard;
    let s = app.hub.settings.read().unwrap().clone();
    if !s.alerts.kill_words {
        return;
    }
    let (now, lim) = (app.hub.clock(), &s.alerts.limits);
    let what = app.hub.kills.lock().unwrap().hear(said, &s.kill_calls, now - ms, now, lim.ms("kill_gap"), lim.ms("kill_chain"));
    match what {
        Heard::Nothing => app.hub.kills_changed(),
        Heard::Clip => {
            app.hub.kills_changed();
            voice_command(app, "save the last minute").await;
        }
        Heard::Kill { n, row, total } => cheer(app, &s, n, row, total),
    }
}

/// The player got `n` kills, told aloud or with a key.
fn cheer(app: &Arc<App>, s: &crate::copilot::CopilotSettings, n: u32, row: u32, total: u32) {
    let lim = &s.alerts.limits;
    let mut line = Vec::new();
    let fresh = (0..n).rev().fold(true, |_, i| app.hub.killed(row.saturating_sub(i).max(1)));
    if fresh && total % lim.count("kill_praise") == 0 {
        line.extend(s.alerts.wording.line("kill_called", &[]));
    }
    let every = lim.get("clip_offer") as u32;
    if every > 0 && total % every == 0 {
        line.extend(clip_how(app).and_then(|how| s.alerts.wording.line("clip_offer", &[("how", &how)])));
    }
    if !line.is_empty() {
        // It belongs to the squad: the station says it, on this PC only. Without its voice, the copilot does.
        if radio::speaks(app) { app.hub.squad(&line.join(" ")) } else { app.hub.say(&line.join(" "), "alert") }
    }
}

/// What the player does to keep a video: say it, if the app may press the recorder's shortcut during the game, or press it.
fn clip_how(app: &App) -> Option<String> {
    let b = org::read_config(&app.discord.config_path).blackbox;
    if !b.on || b.recorder == "off" {
        return None;
    }
    Some(if b.press_key && crate::clips::unused(&b.replay_key) {
        "say save clip".into()
    } else if b.replay_key.is_empty() && b.recorder == "amd" {
        // AMD Software's own standard.
        "press Control Shift S".into()
    } else if b.replay_key.is_empty() {
        "press your recorder's replay key".into()
    } else {
        format!("press {}", crate::clips::spoken(&b.replay_key))
    })
}

/// The buttons beside the count: one more, or one less.
async fn kills_do(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    match action.as_str() {
        "add" => {
            let chain = app.hub.settings.read().unwrap().alerts.limits.ms("kill_chain");
            let added = app.hub.kills.lock().unwrap().add(app.hub.clock(), chain);
            if let crate::kills::Heard::Kill { row, .. } = added {
                app.hub.killed(row);
            }
        }
        "undo" => {
            let undone = app.hub.kills.lock().unwrap().undo();
            if undone {
                if let Some(s) = app.hub.recap.lock().unwrap().current.as_mut() {
                    s.called_kills = s.called_kills.saturating_sub(1);
                }
                app.hub.blackbox.lock().unwrap().no_kill();
                app.hub.kills_changed();
            }
        }
        _ => return error(StatusCode::NOT_FOUND, "Not found"),
    }
    Json(kills_view(&app)).into_response()
}

async fn voice_attempt(app: &Arc<App>, a: VoiceAttempt) {
    // Called out after push-to-talk: counts as well.
    let s = app.hub.settings.read().unwrap().clone();
    if let Some(said) = a.said.as_deref().filter(|w| s.alerts.kill_words && a.heard.is_none() && crate::kills::counted(w, &s.kill_calls) > 0) {
        set_ptt(app, "heard", said);
        overheard(app, said, 0).await;
        return;
    }
    let top: Vec<Value> = a.top.iter().map(|(p, s)| json!({ "phrase": p, "score": s.map(|x| (x as f64 * 100.0).round() / 100.0) })).collect();
    let mut entry = json!({ "engine": a.engine, "heard": a.heard, "top": top, "speech": a.had_speech });
    let show = app.hub.settings.read().unwrap().voice_show;
    let words = a.said.as_deref().map(str::trim).filter(|s| show && !s.is_empty());
    if let Some(w) = words {
        entry["said"] = json!(w);
    }
    let pending = pending_options(app);
    // How far the marker is.
    if let Some(w) = a.said.as_deref().filter(|_| pending.is_none()) {
        if marker_said(app, w).is_some() {
            set_ptt(app, "heard", w);
            entry["result"] = json!("heard");
            log_voice(app, entry);
            return;
        }
    }
    // Whether the position just typed may go to those who come.
    if let Some(w) = a.said.as_deref().or(a.heard.as_deref()).filter(|_| pending.is_none()) {
        if radio::position::said(app, w, true).await {
            set_ptt(app, "heard", w);
            entry["result"] = json!("heard");
            log_voice(app, entry);
            return;
        }
    }
    // The name of the spot just saved.
    if let Some(w) = a.said.as_deref().filter(|_| pending.is_none() && naming::open(app)) {
        if naming::said(app, w).is_some() {
            set_ptt(app, "heard", w);
            entry["result"] = json!("heard");
            log_voice(app, entry);
            return;
        }
    }
    // A scene of the player's character, or their yes to one that is on a card.
    if let Some(w) = a.said.as_deref().or(a.heard.as_deref()).filter(|_| pending.is_none()) {
        if scenes::said(app, w).await {
            set_ptt(app, "heard", w);
            entry["result"] = json!("heard");
            log_voice(app, entry);
            return;
        }
    }
    // Cargo, prices and runs: the app knows the answer by itself.
    if let Some(w) = a.said.as_deref().filter(|w| pending.is_none() && trade::wants(app, w)) {
        if let Some(line) = trade::said(app, w).await {
            set_ptt(app, "answered", &line);
            app.hub.say(&line, "voice");
            entry["result"] = json!("heard");
            log_voice(app, entry);
            return;
        }
    }
    // Words the player taught or confirmed are clear, even if they sound like a question.
    let known = |q: &str| a.heard.is_some() && crate::listen::match_said(q, true, &app.listen.learned()).is_some();
    if let Some(q) = a.said.as_deref().filter(|q| talks(app) && !known(q) && crate::copilot::is_question(q, a.heard.as_deref())) {
        // "It's too dark in here", "could you make it brighter": may be a command in other words.
        if (crate::meaning::is_request(q) || !crate::copilot::asks(q)) && !crate::meaning::forbids(q) {
            set_ptt(app, "sorting", q);
            let (app, q) = (app.clone(), q.to_owned());
            tokio::spawn(async move { ask_which(&app, &q, entry, Vec::new(), true).await });
            return;
        }
        entry["result"] = json!("asked");
        log_voice(app, entry);
        *app.voice_pending.lock().unwrap() = None;
        set_ptt(app, "asking", q);
        // Commands keep working while the AI thinks.
        let (app, q) = (app.clone(), q.to_owned());
        tokio::spawn(async move {
            let s = app.hub.settings.read().unwrap().clone();
            answer_aloud(&app, &s, &q).await;
        });
        return;
    }
    match a.heard.as_deref() {
        Some(w) if NUMBERS.contains(&w) => {
            let n = NUMBERS.iter().position(|x| *x == w).unwrap() + 1;
            entry["result"] = json!("picked");
            entry["pick"] = json!(n);
            log_voice(app, entry);
            choose(app, n, pending).await;
        }
        // One option: yes is enough. Several: which one?
        Some("yes") => {
            entry["result"] = json!("picked");
            let several = pending.as_ref().is_some_and(|p| p.len() > 1);
            if several {
                entry["result"] = json!("nothing");
            } else {
                entry["pick"] = json!(1);
            }
            log_voice(app, entry);
            if several {
                set_ptt(app, "nothing", "Say the number of the one you mean");
                app.hub.say("Which one? Say its number.", "voice");
            } else {
                choose(app, 1, pending).await;
            }
        }
        Some("cancel") => {
            *app.voice_pending.lock().unwrap() = None;
            entry["result"] = json!("cancelled");
            log_voice(app, entry);
            marks::nothing_here(app);
            marks::close(app, None);
            set_ptt(app, "nothing", "Cancelled");
            app.hub.say(if pending.is_some() { "Cancelled." } else { "Nothing to cancel." }, "voice");
        }
        Some(phrase) => {
            *app.voice_pending.lock().unwrap() = None;
            entry["result"] = json!("heard");
            set_ptt(app, "heard", &match words {
                Some(w) if crate::copilot::normalize(w) != phrase => format!("{phrase} (you said \u{201c}{w}\u{201d})"),
                _ => phrase.to_owned(),
            });
            // Logged with what came of it.
            let r = voice_command(app, phrase).await;
            for k in ["reply", "ok", "action"] {
                entry[k] = r[k].clone();
            }
            log_voice(app, entry);
        }
        None => {
            // Not clear: press nothing, and offer the closest commands. First by the words...
            let said = a.said.as_deref().unwrap_or("");
            let mut opts = crate::meaning::maybe(said);
            // ... then by the sound (not the number words), if close enough.
            for (p, s) in &a.top {
                let is_choice = crate::listen::CHOICES.iter().any(|(c, _)| c == p);
                let near = match (s, a.top.first().and_then(|t| t.1)) {
                    (Some(s), Some(best)) => *s >= SUGGEST_FLOOR && best - *s <= 1.6,
                    _ => true,
                };
                let same = |o: &String| o == p || crate::meaning::resolve(o) == crate::meaning::resolve(p);
                if !is_choice && near && !opts.iter().any(same) {
                    opts.push(p.clone());
                }
            }
            opts.truncate(crate::meaning::OFFER);
            // The local AI knows all commands and may tell which are meant.
            if talks(app) && said.split_whitespace().count() > 1 && !crate::meaning::forbids(said) {
                set_ptt(app, "sorting", said);
                let (app, said) = (app.clone(), said.to_owned());
                tokio::spawn(async move { ask_which(&app, &said, entry, opts, false).await });
                return;
            }
            offer(app, entry, opts, said, a.had_speech);
        }
    }
}

/// Lets the AI pick from the list of commands. It never presses anything: a command that would is
/// offered, and only the player's yes sends it.
async fn ask_which(app: &Arc<App>, said: &str, mut entry: Value, near: Vec<String>, question: bool) {
    let s = app.hub.settings.read().unwrap().clone();
    let p = crate::ai::Prompt { system: crate::meaning::ai_system(), user: crate::copilot::ask_question(said), max_tokens: 60, loose: false, schema: Some(crate::meaning::ai_schema()) };
    let picked = match ask_local(app, &s, p).await {
        Ok(a) => crate::meaning::ai_choice(&a),
        Err(e) => {
            println!("[ai] {e}");
            Vec::new()
        }
    };
    entry["ai"] = json!(!picked.is_empty());
    match picked.as_slice() {
        // Only tells something: no need to ask.
        [one] if matches!(crate::meaning::resolve(one), Some(crate::copilot::Command::Query(_))) => {
            set_ptt(app, "heard", one);
            let r = voice_command(app, one).await;
            entry["result"] = json!("heard");
            entry["heard"] = json!(one);
            for k in ["reply", "ok"] {
                entry[k] = r[k].clone();
            }
            log_voice(app, entry);
        }
        [] if question => {
            entry["result"] = json!("asked");
            log_voice(app, entry);
            answer_aloud(app, &s, said).await;
        }
        [] => offer(app, entry, near, said, true),
        _ => offer(app, entry, picked, said, true),
    }
}

async fn answer_aloud(app: &App, s: &crate::copilot::CopilotSettings, q: &str) {
    set_ptt(app, "asking", q);
    match ask_copilot(app, s, q).await {
        Ok(text) => set_ptt(app, "answered", &text),
        Err(e) => {
            set_ptt(app, "error", &e);
            app.hub.say("The local AI didn't answer. The reason is on the Copilot page.", "voice");
        }
    }
}

/// Shows and says what may have been meant, and waits for the player to pick.
fn offer(app: &App, mut entry: Value, names: Vec<String>, said: &str, had_speech: bool) {
    let show = app.hub.settings.read().unwrap().voice_show;
    if names.is_empty() {
        entry["result"] = json!("nothing");
        log_voice(app, entry);
        set_ptt(app, "nothing", &if show && !said.trim().is_empty() {
            format!("You said \u{201c}{}\u{201d}", said.trim())
        } else if had_speech {
            "Nothing close to a command".into()
        } else {
            "No speech heard".into()
        });
        app.hub.say("Didn't catch that.", "voice");
        return;
    }
    entry["result"] = json!("suggested");
    entry["options"] = json!(names);
    entry["about"] = json!(names.iter().map(|p| crate::meaning::about(p)).collect::<Vec<_>>());
    log_voice(app, entry);
    let spoken: Vec<String> = names.iter().enumerate().map(|(i, p)| format!("{}, {p}", NUMBERS[i])).collect();
    let question = if names.len() == 1 {
        format!("Did you mean {}? Press push-to-talk and say yes.", names[0])
    } else {
        format!("Did you mean {}? Press push-to-talk and say the number.", spoken.join(", or "))
    };
    set_ptt(app, "suggest", &names.iter().enumerate().map(|(i, p)| format!("{} {p}", i + 1)).collect::<Vec<_>>().join(" \u{b7} "));
    *app.voice_meant.lock().unwrap() = said.trim().to_owned();
    *app.voice_pending.lock().unwrap() = Some((names, std::time::Instant::now()));
    app.hub.say(&question, "voice");
}

/// The player picked option n (by saying its number after a new press, or clicking it).
async fn choose(app: &St, n: usize, pending: Option<Vec<String>>) {
    let Some(opts) = pending else {
        set_ptt(app, "nothing", "Nothing to choose from");
        app.hub.say("Nothing to choose from.", "voice");
        return;
    };
    let Some(phrase) = opts.get(n - 1).cloned() else {
        set_ptt(app, "nothing", "No option with that number");
        app.hub.say(&format!("There's no option {}.", NUMBERS[n - 1]), "voice");
        return;
    };
    *app.voice_pending.lock().unwrap() = None;
    if phrase == marks::NOTHING {
        marks::nothing_here(app);
        marks::close(app, None);
        set_ptt(app, "nothing", "Nothing here");
        return;
    }
    set_ptt(app, "heard", &phrase);
    let said = std::mem::take(&mut *app.voice_meant.lock().unwrap());
    // Lights on or off for the same words: they don't tell which, so ask again next time.
    if !opts.iter().any(|o| *o != phrase && crate::meaning::opposite(o, &phrase)) {
        app.listen.remember(&phrase, &said);
    }
    voice_command(app, &phrase).await;
}

async fn voice_log_get(State(app): State<St>) -> Json<Value> {
    let log: Vec<Value> = app.voice_log.lock().unwrap().iter().cloned().collect();
    Json(json!({ "log": log, "pending": pending_options(&app) }))
}

/// Clicking a "did you mean" option on the Copilot page: one click, one pick.
async fn voice_pick(State(app): State<St>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let origin_ok = match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        Some(o) => headers.get(header::HOST).and_then(|v| v.to_str().ok()).is_some_and(|h| o == format!("http://{h}")),
        None => false,
    };
    if !origin_ok {
        return error(StatusCode::FORBIDDEN, "Not allowed");
    }
    let n = body["n"].as_u64().unwrap_or(0) as usize;
    if !(1..=NUMBERS.len()).contains(&n) {
        return error(StatusCode::BAD_REQUEST, "Pick a number from the list");
    }
    let pending = pending_options(&app);
    log_voice(&app, json!({ "engine": "click", "result": "picked", "pick": n }));
    choose(&app, n, pending).await;
    Json(json!({ "ok": true })).into_response()
}

async fn ptt_info(State(app): State<St>) -> Json<Value> {
    let mut v = app.ptt.lock().unwrap().clone();
    let s = app.hub.settings.read().unwrap().clone();
    v["key"] = json!(s.voice_key);
    v["engine"] = json!(if (s.listen_engine == "builtin" || cfg!(target_os = "linux")) && app.listen.ready() { "builtin" } else if cfg!(target_os = "linux") { "none" } else { "windows" });
    v["model"] = json!(app.listen.active().map(|m| m.name));
    v["builtinReady"] = json!(app.listen.ready());
    v["desktop"] = json!(!v["method"].as_str().unwrap_or("").is_empty() || v["setupError"].is_string());
    Json(v)
}

/// "Listen now" on the Copilot page: the same as pressing the push-to-talk key once.
async fn ptt_press(State(app): State<St>, headers: HeaderMap) -> Response {
    let origin_ok = match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        Some(o) => headers.get(header::HOST).and_then(|v| v.to_str().ok()).is_some_and(|h| o == format!("http://{h}")),
        None => false,
    };
    if !origin_ok {
        return error(StatusCode::FORBIDDEN, "Not allowed");
    }
    app.hub.send("ptt_press", &json!({}));
    Json(json!({ "ok": true })).into_response()
}

/// Unlocks the overlays over the game for moving, and locks them again.
pub const DEFAULT_INGAME_KEY: &str = "Ctrl+Shift+O";

/// Up to 0.4.183 the mapper overlay was a small box of numbers. Its window grows for the streak alerts, around the
/// same middle. Only the old one says which numbers to show.
fn streak_window(item: &mut Value) {
    let query = item["query"].as_str().unwrap_or("").to_owned();
    if item["w"] != "mapper" || !query.contains("&show=") {
        return;
    }
    let num = |k: &str| item[k].as_f64().unwrap_or(0.0);
    let x = (num("x") + num("width") / 2.0 - 550.0).max(0.0);
    let keep: Vec<&str> = query.split('&').filter(|p| !p.starts_with("show=") && !p.starts_with("layout=")).collect();
    item["query"] = json!(keep.join("&"));
    (item["x"], item["width"], item["height"]) = (json!(x), json!(1100.0), json!(410.0));
}

fn save_ingame(app: &App, v: &Value) {
    let mut keep = v.clone();
    layouts::keep(&mut keep);
    keep["editing"] = json!(false);
    keep["hotkeyError"] = Value::Null;
    let _ = std::fs::create_dir_all(&app.data_dir);
    let _ = std::fs::write(app.data_dir.join("ingame.json"), serde_json::to_vec_pretty(&keep).unwrap_or_default());
}

/// Overlays over the game, from the Overlays page (this PC only):
/// enable {on}, add {w, query, width, height}, remove {w}, edit {on}.
async fn ingame_action(State(app): State<St>, Path(action): Path<String>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap, body: Bytes) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    let mut v = app.ingame.lock().unwrap();
    match action.as_str() {
        "enable" => {
            let on = b["on"].as_bool().unwrap_or(false);
            v["enabled"] = json!(on);
            if !on {
                v["editing"] = json!(false);
            }
        }
        // The arranging screen: where the overlays are now {items: [{w, x, y, width, height, scale}]}.
        // The windows follow when it closes. `scale`: how big the overlay is drawn, if it has one size.
        "place" => {
            for p in b["items"].as_array().into_iter().flatten().take(40) {
                let Some(it) = v["items"].as_array_mut().and_then(|a| a.iter_mut().find(|i| i["w"] == p["w"])) else { continue };
                for (key, least, most) in [("x", -20_000.0, 20_000.0), ("y", -20_000.0, 20_000.0), ("width", 60.0, 7680.0), ("height", 30.0, 4320.0), ("scale", 0.1, 3.0)] {
                    if let Some(n) = p[key].as_f64().filter(|n| n.is_finite()) {
                        it[key] = json!((n.clamp(least, most) * 1000.0).round() / 1000.0);
                    }
                }
                layouts::mark(it, layouts::screen_of(&b["on"]), &app.screens.lock().unwrap());
            }
            save_ingame(&app, &v);
            return Json(json!({ "ok": true })).into_response();
        }
        // Places of its own for a ship: see layouts::set.
        "layout" => {
            if let Err(e) = layouts::set(&app, &mut v, &b) {
                return error(StatusCode::BAD_REQUEST, e);
            }
        }
        "edit" => v["editing"] = json!(b["on"].as_bool().unwrap_or(false)),
        "hotkey" => {
            let key = b["key"].as_str().unwrap_or("").trim();
            let key = if key.is_empty() { DEFAULT_INGAME_KEY } else { key };
            if key.len() > 40 || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+') {
                return error(StatusCode::BAD_REQUEST, "That isn't a key combination I know.");
            }
            v["hotkey"] = json!(key);
            v["hotkeyError"] = Value::Null;
        }
        "add" | "remove" => {
            let w = b["w"].as_str().unwrap_or("");
            if !obs::OVERLAYS.contains(&w) {
                return error(StatusCode::BAD_REQUEST, "Unknown overlay");
            }
            let query = b["query"].as_str().unwrap_or("");
            if !obs::clean(query) {
                return error(StatusCode::BAD_REQUEST, "Bad overlay options");
            }
            let items = v["items"].as_array_mut().unwrap();
            let old = items.iter().position(|i| i["w"] == w);
            if action == "remove" {
                if let Some(i) = old {
                    items.remove(i);
                }
            } else {
                let width = b["width"].as_f64().unwrap_or(620.0).clamp(60.0, 3840.0);
                let height = b["height"].as_f64().unwrap_or(200.0).clamp(30.0, 2160.0);
                match old {
                    Some(i) => {
                        items[i]["query"] = json!(query);
                        let k = items[i]["scale"].as_f64().unwrap_or(1.0);
                        items[i]["width"] = json!((width * k).round());
                        items[i]["height"] = json!((height * k).round());
                    }
                    None => {
                        let n = items.len() as f64;
                        let at = |k: &str, usual: f64| b[k].as_f64().filter(|v| v.is_finite()).map_or(usual, |v| v.clamp(0.0, 10_000.0));
                        let mut it = json!({ "w": w, "query": query, "x": at("x", 40.0), "y": at("y", 120.0 + n * 90.0), "width": width, "height": height });
                        layouts::mark(&mut it, None, &app.screens.lock().unwrap());
                        items.push(it);
                    }
                }
                v["enabled"] = json!(true);
            }
        }
        _ => return error(StatusCode::NOT_FOUND, "Unknown action"),
    }
    save_ingame(&app, &v);
    let out = v.clone();
    drop(v);
    let out = layouts::fit(&app, &out);
    app.hub.send("ingame", &out);
    Json(out).into_response()
}

/// Themes an overlay can have. "default" is the original look; web/theme.js has the same names.
const OVERLAY_THEMES: [&str; 5] = ["default", "glass", "amber", "carbon", "nebula"];

/// The theme the app uses, and the player's own pick for the overlays ("app" = follow the app).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct OverlayTheme {
    app: String,
    pick: String,
    /// Performance Mode: the overlays use their light versions (web/theme.js, web/overlay/view.js).
    #[serde(default)]
    light: bool,
}

impl OverlayTheme {
    const FILE: &str = "overlay-theme.json";

    fn load(dir: &std::path::Path) -> Self {
        let saved = std::fs::read(dir.join(Self::FILE)).ok().and_then(|b| serde_json::from_slice::<Self>(&b).ok());
        saved.filter(Self::valid).unwrap_or(Self { app: "default".into(), pick: "app".into(), light: false })
    }

    fn valid(&self) -> bool {
        OVERLAY_THEMES.contains(&self.app.as_str()) && (self.pick == "app" || OVERLAY_THEMES.contains(&self.pick.as_str()))
    }

    fn view(&self) -> Value {
        json!({ "app": self.app, "pick": self.pick, "theme": if self.pick == "app" { &self.app } else { &self.pick }, "light": self.light })
    }
}

#[derive(Deserialize)]
struct OverlayThemeChange {
    app: Option<String>,
    pick: Option<String>,
    light: Option<bool>,
}

/// What the overlays wear. Following the app includes the look linked to the ship you're in.
fn overlay_view(app: &App) -> Value {
    let mut v = app.overlay_theme.lock().unwrap().view();
    v["colour"] = Value::Null;
    if v["pick"] == "app" {
        let look = app.ship_look.lock().unwrap();
        if let Some(t) = look["theme"].as_str() {
            v["theme"] = json!(if t == "own" { "default" } else { t });
            v["colour"] = look["colour"].clone();
        }
    }
    v
}

/// Where the player is, as far as the look goes.
#[derive(Clone, PartialEq, Default)]
struct Place {
    /// Name and maker.
    ship: Option<(String, String)>,
    /// None outside the game.
    on_foot: Option<bool>,
}

/// Puts on the look for `place` and tells every page and overlay when it changed.
fn wear_look(app: &App, place: &Place) {
    let on_foot = app.foot_pick.lock().unwrap().or(place.on_foot).unwrap_or(false);
    let new = crate::shiplook::worn(&app.ship_looks.lock().unwrap(), place.ship.as_ref(), on_foot);
    let mut now = app.ship_look.lock().unwrap();
    if *now == new {
        return;
    }
    *now = new.clone();
    drop(now);
    app.hub.send("shiplook", &new);
    app.hub.send("overlaytheme", &overlay_view(app));
}

fn current_place(app: &App) -> Place {
    let playing = matches!(app.hub.status()["state"].as_str(), Some("live" | "mock" | "replay"));
    let Some(f) = app.hub.last_frame_value().filter(|_| playing) else { return Place::default() };
    Place { ship: crate::shiplook::ship_of(&f), on_foot: crate::shiplook::on_foot(&f) }
}

/// Follows the ship and the seat. A new ship counts at once and a changed seat after 2 seconds, with
/// the Dashboard's layout. Leaving the game counts after 4, so a short gap in the data doesn't flash
/// the whole app.
async fn follow_look(app: std::sync::Weak<App>) {
    let mut settled = Place::default();
    let mut seen = (Place::default(), std::time::Instant::now());
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let Some(app) = app.upgrade() else { break };
        let now = current_place(&app);
        if now != seen.0 {
            seen = (now.clone(), std::time::Instant::now());
        }
        let wait = match now.on_foot {
            None => 4000,
            Some(false) if settled.on_foot != Some(true) => 0,
            Some(_) => 2000,
        };
        if now != settled && seen.1.elapsed() >= Duration::from_millis(wait) {
            // Flight or On foot pressed by hand lasts until the next real change of seat.
            if now.on_foot.is_some() && now.on_foot != settled.on_foot {
                *app.foot_pick.lock().unwrap() = None;
            }
            settled = now;
            layouts::sit(&app, &settled);
        }
        layouts::follow(&app);
        wear_look(&app, &settled);
    }
}

#[derive(Deserialize)]
struct FootPick {
    /// true: On foot was pressed, false: Flight, null: follow the game again.
    foot: Option<bool>,
}

/// Flight or On foot pressed on the Dashboard (this PC only): the look goes along with the layout.
async fn foot_pick_set(State(app): State<St>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap, body: Bytes) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: FootPick = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let before = std::mem::replace(&mut *app.foot_pick.lock().unwrap(), b.foot);
    if before != b.foot {
        wear_look(&app, &current_place(&app));
    }
    Json(app.ship_look.lock().unwrap().clone()).into_response()
}

/// A change to the saved looks; what is left out stays as it is.
#[derive(Deserialize)]
struct ShipLooksChange {
    on: Option<bool>,
    links: Option<Vec<crate::shiplook::Link>>,
    foot: Option<String>,
}

/// Saves the looks linked to ships {on, links} and the one on foot {foot} (this PC only), and puts the right one on at once.
async fn ship_looks_set(State(app): State<St>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap, body: Bytes) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: ShipLooksChange = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let mut new = app.ship_looks.lock().unwrap().clone();
    new.on = b.on.unwrap_or(new.on);
    new.links = b.links.unwrap_or(new.links);
    new.foot = b.foot.unwrap_or(new.foot);
    if !new.valid() {
        return error(StatusCode::BAD_REQUEST, "Unknown look or colour");
    }
    if let Err(e) = new.save(&app.data_dir) {
        return error(StatusCode::INTERNAL_SERVER_ERROR, &format!("Couldn't save: {e}"));
    }
    *app.ship_looks.lock().unwrap() = new.clone();
    wear_look(&app, &current_place(&app));
    Json(json!(new)).into_response()
}

/// The app's theme changed {app}, the player picked one for the overlays {pick}, or switched Performance
/// Mode {light} (this PC only).
async fn overlay_theme_set(State(app): State<St>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap, body: Bytes) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: OverlayThemeChange = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let mut t = app.overlay_theme.lock().unwrap();
    let new = OverlayTheme { app: b.app.unwrap_or_else(|| t.app.clone()), pick: b.pick.unwrap_or_else(|| t.pick.clone()), light: b.light.unwrap_or(t.light) };
    if !new.valid() {
        return error(StatusCode::BAD_REQUEST, "Unknown theme");
    }
    *t = new;
    let _ = std::fs::create_dir_all(&app.data_dir);
    let _ = std::fs::write(app.data_dir.join(OverlayTheme::FILE), serde_json::to_vec_pretty(&*t).unwrap_or_default());
    drop(t);
    let out = overlay_view(&app);
    app.hub.send("overlaytheme", &out);
    Json(out).into_response()
}

fn set_window_on_top(app: &App, on: bool) {
    let mut w = app.window.lock().unwrap();
    w["alwaysOnTop"] = json!(on);
    let v = w.clone();
    drop(w);
    let _ = std::fs::create_dir_all(&app.data_dir);
    let _ = std::fs::write(app.data_dir.join("window.json"), json!({ "alwaysOnTop": on }).to_string());
    app.hub.send("window", &v);
}

/// Window options from a page (same-origin only): {"alwaysOnTop": bool}.
async fn window_set(State(app): State<St>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let origin_ok = match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        Some(o) => headers.get(header::HOST).and_then(|v| v.to_str().ok()).is_some_and(|h| o == format!("http://{h}")),
        None => false,
    };
    if !origin_ok {
        return error(StatusCode::FORBIDDEN, "Not allowed");
    }
    // From a second start or the command line on Linux, where some desktops have no tray.
    for (ask, event) in [("show", "window_show"), ("quit", "window_quit")] {
        if body[ask] == true {
            if app.window.lock().unwrap()["desktop"] != true {
                return error(StatusCode::CONFLICT, "Not the desktop app");
            }
            app.hub.send(event, &json!({}));
            return Json(json!({})).into_response();
        }
    }
    let Some(on) = body["alwaysOnTop"].as_bool() else { return error(StatusCode::BAD_REQUEST, "alwaysOnTop must be true or false") };
    set_window_on_top(&app, on);
    Json(app.window.lock().unwrap().clone()).into_response()
}

fn known_phrase(p: &str) -> Option<&'static str> {
    crate::copilot::PHRASES.iter().find(|(x, _)| *x == p).map(|(x, _)| *x)
}

async fn listen_action(State(app): State<St>, Path(action): Path<String>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>, headers: HeaderMap, body: Bytes) -> Response {
    let ct_ok = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/octet-stream"));
    let origin_ok = match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        Some(o) => headers.get(header::HOST).and_then(|v| v.to_str().ok()).is_some_and(|h| o == format!("http://{h}")),
        None => false,
    };
    match action.as_str() {
        "hear" if ct_ok && origin_ok => {
            let audio = crate::listen::f32_body(&body);
            if audio.len() > crate::listen::RATE as usize * 12 {
                return error(StatusCode::PAYLOAD_TOO_LARGE, "Keep it under 12 seconds.");
            }
            if !app.listen.ready() {
                return error(StatusCode::SERVICE_UNAVAILABLE, "The speech model isn't ready.");
            }
            let l = app.listen.clone();
            let t = std::time::Instant::now();
            // ?teach=phrase: remember how this sounds, instead of testing it.
            if let Some(p) = q.get("teach") {
                let Some(p) = known_phrase(p) else { return error(StatusCode::BAD_REQUEST, "Not a command.") };
                return match tokio::task::spawn_blocking(move || l.teach(p, &audio)).await {
                    Ok(Ok(t)) => Json(json!(t)).into_response(),
                    Ok(Err(e)) => error(StatusCode::SERVICE_UNAVAILABLE, e),
                    Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Recognition failed."),
                };
            }
            let talk = talks(&app);
            match tokio::task::spawn_blocking(move || l.hear_detail(&audio, false, talk)).await {
                Ok(Ok(h)) => {
                    let question = h.said.as_deref().filter(|q| crate::copilot::is_question(q, h.heard.as_deref()));
                    Json(json!({ "heard": h.heard.as_ref().filter(|_| question.is_none()), "question": question, "said": h.said, "top": h.top, "score": h.heard.as_ref().and(h.top.first()).map(|t| t.1), "ms": t.elapsed().as_millis() as u64 })).into_response()
                }
                Ok(Err(e)) => error(StatusCode::SERVICE_UNAVAILABLE, e),
                Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Recognition failed."),
            }
        }
        "hear" => error(StatusCode::FORBIDDEN, "Forbidden"),
        _ if !from_this_page(&headers) => error(StatusCode::FORBIDDEN, "Forbidden"),
        // The microphone test on Linux, where the app's window can't record. This PC's pages only.
        "record" if tablet.is_some() => error(StatusCode::FORBIDDEN, "Forbidden"),
        "record" => {
            if app.recorder.get().is_none() {
                return error(StatusCode::SERVICE_UNAVAILABLE, "Recording needs the desktop app.");
            }
            let seconds = q.get("seconds").and_then(|s| s.parse::<f32>().ok()).filter(|s| s.is_finite()).unwrap_or(3.5).clamp(1.0, 10.0);
            match tokio::task::spawn_blocking(move || app.recorder.get().map(|r| r(seconds))).await {
                Ok(Some(Ok(audio))) => {
                    let bytes: Vec<u8> = audio.iter().flat_map(|x| x.to_le_bytes()).collect();
                    ([(header::CONTENT_TYPE, "application/octet-stream")], bytes).into_response()
                }
                Ok(Some(Err(e))) => error(StatusCode::SERVICE_UNAVAILABLE, e),
                _ => error(StatusCode::INTERNAL_SERVER_ERROR, "Recording failed."),
            }
        }
        "download" => {
            app.listen.start_download();
            Json(app.listen.status()).into_response()
        }
        // The next push-to-talk press (within 30 s) is for teaching this phrase. No phrase: done.
        "teach" => {
            let phrase = q.get("phrase").and_then(|p| known_phrase(p));
            if phrase.is_some() && (!app.listen.ready() || (app.hub.settings.read().unwrap().listen_engine != "builtin" && !cfg!(target_os = "linux"))) {
                return error(StatusCode::CONFLICT, "This needs the built-in recogniser: download it and choose it above.");
            }
            *app.teaching.lock().unwrap() = phrase.map(|p| (p.to_owned(), std::time::Instant::now()));
            Json(json!({ "ok": true })).into_response()
        }
        "forget" => match app.listen.forget(q.get("phrase").map(String::as_str)) {
            Ok(()) => Json(app.listen.status()).into_response(),
            Err(e) => error(StatusCode::CONFLICT, e),
        },
        "remove" => match app.listen.remove() {
            Ok(()) => Json(app.listen.status()).into_response(),
            Err(e) => error(StatusCode::CONFLICT, e),
        },
        _ => error(StatusCode::NOT_FOUND, "Not found"),
    }
}

/// Neural voice: download or remove the model, or speak a line as WAV (for the browser and overlays).
async fn voice_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    match action.as_str() {
        "download" => {
            app.voice.start_download();
            Json(app.voice.status()).into_response()
        }
        "remove" => match app.voice.remove() {
            Ok(()) => Json(app.voice.status()).into_response(),
            Err(e) => error(StatusCode::CONFLICT, e),
        },
        "say" => {
            let body: Value = match parse(&body) {
                Ok(b) => b,
                Err(r) => return r,
            };
            let text = body.get("text").and_then(Value::as_str).unwrap_or("").trim().to_owned();
            if text.is_empty() || text.chars().count() > crate::voice::MAX_TEXT {
                return error(StatusCode::BAD_REQUEST, "Nothing to say.");
            }
            let s = app.hub.settings.read().unwrap().clone();
            // Copilot lines (no voice given) follow the player's engine choice; previews always work.
            if body.get("voice").is_none() && s.voice_engine != "neural" {
                return error(StatusCode::CONFLICT, "The neural voice is turned off.");
            }
            let voice = body.get("voice").and_then(Value::as_str).filter(|v| crate::voice::is_voice(v)).unwrap_or(&s.neural_voice).to_owned();
            let speed = body.get("speed").and_then(Value::as_f64).filter(|v| (0.5..=2.0).contains(v)).unwrap_or(s.voice_speed);
            if !app.voice.ready() {
                return error(StatusCode::SERVICE_UNAVAILABLE, "The neural voice isn't ready.");
            }
            let v = app.voice.clone();
            match tokio::task::spawn_blocking(move || v.render(&text, &voice, speed)).await {
                Ok(Ok(wav)) => ([(header::CONTENT_TYPE, "audio/wav"), (header::CACHE_CONTROL, "no-store")], wav.as_ref().clone()).into_response(),
                Ok(Err(e)) => error(StatusCode::SERVICE_UNAVAILABLE, e),
                Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Speech failed."),
            }
        }
        _ => error(StatusCode::NOT_FOUND, "Not found"),
    }
}

async fn copilot_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let body: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let text = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or("").trim().to_owned();
    match action.as_str() {
        "settings" => {
            let mut new: crate::copilot::CopilotSettings = match serde_json::from_value(body.clone()) {
                Ok(s) => s,
                Err(_) => return error(StatusCode::BAD_REQUEST, "Bad request"),
            };
            if let Err(e) = crate::copilot::check_ai_url(&new.ai_url).await {
                return error(StatusCode::BAD_REQUEST, e);
            }
            match new.alerts.wording.cleaned() {
                Ok(w) => new.alerts.wording = w,
                Err(e) => return error(StatusCode::BAD_REQUEST, e),
            }
            if new.ai_model.is_empty() || new.ai_model.len() > 80 || new.ai_model.chars().any(char::is_whitespace) {
                return error(StatusCode::BAD_REQUEST, "Enter a model name, like llama3.2");
            }
            if !matches!(new.ai_engine.as_str(), "builtin" | "ollama") || !matches!(new.ai_device.as_str(), "cpu" | "gpu") || crate::ai::model(&new.ai_local).is_none() {
                return error(StatusCode::BAD_REQUEST, "Pick a model from the list.");
            }
            if !valid_key(&new.voice_key) {
                return error(StatusCode::BAD_REQUEST, "Push-to-talk key: a key like F9 or Ctrl+Shift+V.");
            }
            // One press would wake the copilot and call the squad.
            if new.voice_key != app.hub.settings.read().unwrap().voice_key {
                if let Some(what) = radio::uses(&app, &new.voice_key) {
                    return error(StatusCode::BAD_REQUEST, format!("{} is already the key for {what} on the Squad page.", new.voice_key));
                }
            }
            if !matches!(new.voice_engine.as_str(), "neural" | "windows") || !matches!(new.listen_engine.as_str(), "builtin" | "windows") || crate::listen::model(&new.listen_model).is_none() || !crate::voice::is_voice(&new.neural_voice) || !(0.5..=2.0).contains(&new.voice_speed) {
                return error(StatusCode::BAD_REQUEST, "Pick a voice from the list and a speed between 0.5 and 2.");
            }
            match crate::kills::cleaned(&new.kill_calls) {
                Ok(l) => new.kill_calls = l,
                Err(e) => return error(StatusCode::BAD_REQUEST, e),
            }
            match new.roleplay.clone().cleaned() {
                Ok(r) => new.roleplay = r,
                Err(e) => return error(StatusCode::BAD_REQUEST, e),
            }
            match new.alerts.limits.cleaned() {
                Ok(l) => new.alerts.limits = l,
                Err(e) => return error(StatusCode::BAD_REQUEST, e),
            }
            let mut cfg = org::read_config(&app.discord.config_path);
            cfg.copilot = new.clone();
            if let Err(e) = org::write_config(&app.discord.config_path, &cfg) {
                return error(StatusCode::INTERNAL_SERVER_ERROR, e);
            }
            app.listen.choose(&new.listen_model);
            *app.hub.settings.write().unwrap() = new;
            roleplay::describe(&app, false);
            app.hub.kills_changed();
            Json(json!({ "ok": true })).into_response()
        }
        "voice" => {
            // Typed: a command or question from the list, or else a question for the AI.
            let said = text("text");
            if let Some(reply) = Some(()).filter(|()| pending_options(&app).is_none()).and_then(|()| marker_said(&app, &said).or_else(|| naming::said(&app, &said))) {
                return Json(json!({ "ok": true, "heard": said, "reply": reply, "action": null })).into_response();
            }
            if pending_options(&app).is_none() && scenes::said(&app, &said).await {
                return Json(json!({ "ok": true, "heard": said, "reply": "", "action": null })).into_response();
            }
            if pending_options(&app).is_none() && trade::wants(&app, &said) {
                if let Some(reply) = trade::said(&app, &said).await {
                    app.hub.say(&reply, "voice");
                    return Json(json!({ "ok": true, "heard": said, "reply": reply, "action": null })).into_response();
                }
            }
            let known = crate::listen::match_said(&said, false, &app.listen.learned());
            if let Some(p) = known.filter(|_| crate::meaning::resolve(&said).is_none()) {
                return Json(voice_command(&app, &p).await).into_response();
            }
            if crate::meaning::resolve(&said).is_none() && !(talks(&app) && crate::copilot::is_question(&said, None) && crate::copilot::asks(&said) && !crate::meaning::is_request(&said)) {
                // Not clear: the same as when it is spoken. The options come as tiles.
                let a = VoiceAttempt { engine: "typed".into(), heard: None, had_speech: true, said: Some(said.clone()), ..Default::default() };
                let offers = talks(&app) || !crate::meaning::maybe(&said).is_empty();
                voice_attempt(&app, a).await;
                return Json(json!({ "ok": false, "heard": said, "reply": if offers { "Not sure. Pick from what I may have understood." } else { "Sorry, I didn't catch that." }, "action": null })).into_response();
            }
            if talks(&app) && crate::copilot::is_question(&said, None) {
                let s = app.hub.settings.read().unwrap().clone();
                return match ask_copilot(&app, &s, &said).await {
                    Ok(a) => Json(json!({ "ok": true, "heard": said, "reply": a, "action": null })).into_response(),
                    Err(e) => error(StatusCode::BAD_GATEWAY, e),
                };
            }
            Json(voice_command(&app, &said).await).into_response()
        }
        "test" => {
            // One of the player's own messages, tried out with example values.
            let line = match crate::messages::MESSAGES.iter().find(|m| m.id == text("id")) {
                Some(m) => {
                    let own = crate::messages::Wording { texts: [(m.id.to_owned(), text("text"))].into(), ..Default::default() };
                    match own.cleaned() {
                        Ok(w) => w.line(m.id, m.vars).unwrap_or_default(),
                        Err(e) => return error(StatusCode::BAD_REQUEST, e),
                    }
                }
                None => "Copilot online. Voice check.".to_owned(),
            };
            app.hub.say(&line, "test");
            Json(json!({ "ok": true })).into_response()
        }
        "ask" => {
            let q = text("question");
            if q.is_empty() {
                return error(StatusCode::BAD_REQUEST, "Ask a question first.");
            }
            let settings = app.hub.settings.read().unwrap().clone();
            match ask_copilot(&app, &settings, &q).await {
                Ok(a) => Json(json!({ "answer": a })).into_response(),
                Err(e) => error(StatusCode::BAD_GATEWAY, e),
            }
        }
        _ => error(StatusCode::NOT_FOUND, "Not found"),
    }
}

// ---------------------------------------------------------------- gallery

fn shots_dir(app: &App) -> Option<PathBuf> {
    let set = org::read_config(&app.discord.config_path).gallery_folder;
    if !set.is_empty() {
        return Some(PathBuf::from(set));
    }
    crate::gallery::detect_screenshot_folders().into_iter().next()
}

fn gallery_dir(app: &App, src: &str) -> Option<PathBuf> {
    match src {
        "shots" => shots_dir(app),
        "saved" => Some(app.data_dir.join("gallery")),
        _ => None,
    }
}

/// The file for (src, name), only if it is an image directly in that folder.
fn gallery_path(app: &App, src: &str, name: &str) -> Option<PathBuf> {
    if !crate::gallery::valid_name(name) {
        return None;
    }
    let p = gallery_dir(app, src)?.join(name);
    p.is_file().then_some(p)
}

async fn gallery_info(State(app): State<St>) -> Json<Value> {
    let a = app.clone();
    tokio::task::spawn_blocking(move || {
        let cfg = org::read_config(&a.discord.config_path);
        let shots = shots_dir(&a);
        let mut items = shots.as_ref().map(|d| crate::gallery::list(d, "shots")).unwrap_or_default();
        items.extend(crate::gallery::list(&a.data_dir.join("gallery"), "saved"));
        items.sort_by(|x, y| y.modified_ms.cmp(&x.modified_ms));
        let nav = a.nav.lock().unwrap();
        let items: Vec<Value> = items
            .iter()
            .map(|i| {
                let mut v = json!(i);
                (v["fix"], v["spot"]) = nav.picture_view(&format!("{}/{}", i.src, i.name), i.modified_ms);
                v
            })
            .collect();
        drop(nav);
        Json(json!({
            "folder": shots.map(|d| d.display().to_string()),
            "folderSet": !cfg.gallery_folder.is_empty(),
            "detected": crate::gallery::detect_screenshot_folders().iter().map(|d| d.display().to_string()).collect::<Vec<_>>(),
            "items": items,
            "background": cfg.background,
        }))
    })
    .await
    .unwrap_or_else(|_| Json(json!({ "items": [] })))
}

async fn gallery_file(State(app): State<St>, Path((kind, src, name)): Path<(String, String, String)>) -> Response {
    let Some(path) = gallery_path(&app, &src, &name) else { return error(StatusCode::NOT_FOUND, "Not found") };
    let ct = crate::gallery::content_type(&name);
    let thumbs = app.data_dir.join("thumbs");
    let result = tokio::task::spawn_blocking(move || match kind.as_str() {
        "file" => std::fs::read(&path).map(|b| (b, ct)).map_err(|e| e.to_string()),
        "thumb" => crate::gallery::thumbnail(&path, &thumbs, &format!("{src}/{name}")).map(|b| (b, "image/jpeg")),
        _ => Err("Not found".into()),
    })
    .await;
    match result {
        Ok(Ok((bytes, ct))) => ([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "private, max-age=300")], bytes).into_response(),
        Ok(Err(e)) => error(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Error"),
    }
}

async fn background_file(State(app): State<St>) -> Response {
    let Some(bg) = org::read_config(&app.discord.config_path).background else { return error(StatusCode::NOT_FOUND, "No background") };
    let Some(path) = gallery_path(&app, &bg.src, &bg.name) else { return error(StatusCode::NOT_FOUND, "No background") };
    match tokio::fs::read(&path).await {
        Ok(b) => ([(header::CONTENT_TYPE, crate::gallery::content_type(&bg.name)), (header::CACHE_CONTROL, "no-cache")], b).into_response(),
        Err(_) => error(StatusCode::NOT_FOUND, "No background"),
    }
}

async fn gallery_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let body: Value = match serde_json::from_slice(&body) {
        Ok(b) => b,
        Err(_) => return error(StatusCode::BAD_REQUEST, "Bad request"),
    };
    let text = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or("").trim().to_owned();
    let mut cfg = org::read_config(&app.discord.config_path);
    match action.as_str() {
        "folder" => {
            let folder = text("folder");
            if !folder.is_empty() && !std::path::Path::new(&folder).is_dir() {
                return error(StatusCode::BAD_REQUEST, "That folder doesn't exist.");
            }
            cfg.gallery_folder = folder;
        }
        "save" => {
            let data = text("data");
            let base = text("name");
            let dir = app.data_dir.join("gallery");
            return match tokio::task::spawn_blocking(move || crate::gallery::save_data_url(&dir, &data, &base)).await {
                Ok(Ok(name)) => Json(json!({ "src": "saved", "name": name })).into_response(),
                Ok(Err(e)) => error(StatusCode::BAD_REQUEST, e),
                Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Error"),
            };
        }
        "delete" => {
            // Only images saved in the app; the game's screenshots are never deleted from here.
            let name = text("name");
            let Some(p) = gallery_path(&app, "saved", &name) else { return error(StatusCode::NOT_FOUND, "Not found") };
            if let Err(e) = std::fs::remove_file(p) {
                return error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
            }
            if cfg.background.as_ref().is_some_and(|b| b.src == "saved" && b.name == name) {
                cfg.background = None;
            } else {
                return Json(json!({ "ok": true })).into_response();
            }
        }
        "background" => {
            if body.get("clear").and_then(Value::as_bool) == Some(true) {
                cfg.background = None;
            } else {
                let mut bg = cfg.background.clone().unwrap_or(crate::gallery::Background { dim: 0.55, auto_dim: true, blur: 2.0, ..Default::default() });
                if body.get("name").is_some() {
                    let (src, name) = (text("src"), text("name"));
                    if gallery_path(&app, &src, &name).is_none() {
                        return error(StatusCode::NOT_FOUND, "That image is gone.");
                    }
                    bg.src = src;
                    bg.name = name;
                    bg.auto_dim = true;
                }
                if bg.name.is_empty() {
                    return error(StatusCode::BAD_REQUEST, "Pick an image first.");
                }
                if let Some(d) = body.get("dim").and_then(Value::as_f64) {
                    bg.dim = d.clamp(0.0, 0.9);
                    bg.auto_dim = false;
                }
                if let Some(a) = body.get("autoDim").and_then(Value::as_bool) {
                    bg.auto_dim = a;
                }
                if let Some(b) = body.get("blur").and_then(Value::as_f64) {
                    bg.blur = b.clamp(0.0, 20.0);
                }
                cfg.background = Some(bg);
            }
        }
        _ => return error(StatusCode::NOT_FOUND, "Not found"),
    }
    if let Err(e) = org::write_config(&app.discord.config_path, &cfg) {
        return error(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(json!({ "ok": true, "background": cfg.background, "folder": cfg.gallery_folder })).into_response()
}

// ---------------------------------------------------------------- black box

fn blackbox_dir(app: &App) -> PathBuf {
    app.data_dir.join("blackbox")
}

/// Every recording, newest first: the saved ones, and those that wait for the player's answer.
fn blackbox_all(app: &App) -> Vec<crate::blackbox::BlackBox> {
    let mut v: Vec<_> = app.hub.blackbox.lock().unwrap().waiting().cloned().collect();
    v.extend(crate::blackbox::list(&blackbox_dir(app)));
    v.sort_by_key(|b| -b.at_ms);
    v
}

fn blackbox_one(app: &App, id: &str) -> Option<crate::blackbox::BlackBox> {
    let waiting = app.hub.blackbox.lock().unwrap().waiting().find(|b| b.id == id).cloned();
    waiting.or_else(|| crate::blackbox::load(&blackbox_dir(app), id))
}

fn blackbox_tick(app: &App, flush: bool) -> Option<String> {
    let b = {
        let mut r = app.hub.blackbox.lock().unwrap();
        r.tick(app.hub.clock(), flush)?
    };
    let set = org::read_config(&app.discord.config_path).blackbox;
    let mut v = b.summary();
    v["after"] = json!(set.after);
    v["recorder"] = json!(set.recorder);
    app.hub.send("blackbox", &v);
    // A reminder only: the app never presses the recorder's key.
    if !flush && set.remind && b.kind != crate::blackbox::Kind::Manual && matches!(set.recorder.as_str(), "nvidia" | "amd" | "gamebar") {
        let how = clip_how(app).unwrap_or_else(|| "press your replay key".into());
        app.hub.say(&format!("Black box {}. {}{} now to keep the video.", if b.unsaved { "ready" } else { "saved" }, how[..1].to_uppercase(), &how[1..]), "alert");
    }
    Some(b.id)
}

fn clips_now(app: &App, set: &crate::clips::Settings) -> Vec<crate::clips::Clip> {
    app.footage.all(set)
}

type SaveError = (StatusCode, String);

/// How the player saved the last minute. The replay says it, so a save by accident can be traced.
#[derive(Clone, Copy, PartialEq)]
enum By {
    Button,
    Voice,
    Key,
}

/// "Save the last minute": from the Gallery, by voice, or because the player pressed their
/// recorder's own shortcut. Answers {ok, id, video, key, already}.
/// * With the shortcut set, the app presses it once, so the recorder saves the same minute.
/// * Without it, a video the player saved in the last minutes is taken, and the replay is cut to
///   the moment that video ends.
async fn save_replay(app: &St, by: By) -> Result<Value, SaveError> {
    let by_key = by == By::Key;
    let set = org::read_config(&app.discord.config_path).blackbox;
    {
        let mut r = app.hub.blackbox.lock().unwrap();
        if !r.recording() {
            return Err((StatusCode::BAD_REQUEST, if r.on { "Nothing to save yet: the game isn't sending." } else { "Turn the black box on first." }.into()));
        }
        // The app's own press of the shortcut comes back through the key watcher.
        let now = app.hub.clock();
        if by_key && r.by_hand.is_some_and(|t| now - t < 5_000) {
            return Err((StatusCode::CONFLICT, "Just saved.".into()));
        }
        r.by_hand = Some(now);
    }
    let mut key = Value::Null;
    if !by_key && set.press_key && !set.replay_key.is_empty() && set.recorder != "off" {
        let press = app.press_keys.lock().unwrap().clone();
        let k = set.replay_key.clone();
        let r = match press {
            Some(f) => tokio::task::spawn_blocking(move || f(&k)).await.unwrap_or_else(|_| Err("The shortcut wasn't pressed.".into())),
            None => Err("Only the VerseLink program can press the shortcut, not a browser.".into()),
        };
        if let Err(e) = &r {
            println!("[blackbox] shortcut: {e}");
        }
        key = json!({ "sent": r.is_ok(), "error": r.err() });
    }
    let mut clip = None;
    let dir = blackbox_dir(app);
    // Something just happened and waits for an answer: this is the answer.
    let asked = app.hub.blackbox.lock().unwrap().waiting().next().filter(|b| wall_ms() - b.at_ms < crate::blackbox::BEFORE_MS).map(|b| b.id.clone());
    if let Some(id) = asked {
        app.hub.blackbox.lock().unwrap().save_waiting(&id).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
        app.hub.send("footage", &json!({ "saved": id }));
        return Ok(json!({ "ok": true, "id": id, "key": key }));
    }
    if by_key {
        // Pressed right after a death: that replay is about this minute, and the video goes with it.
        let d = dir.clone();
        let newest = tokio::task::spawn_blocking(move || crate::blackbox::list(&d).first().map(|b| (b.id.clone(), b.at_ms))).await.ok().flatten();
        if let Some((id, _)) = newest.filter(|(_, at)| wall_ms() - at < crate::blackbox::BEFORE_MS) {
            return Ok(json!({ "ok": true, "id": id, "already": true }));
        }
    } else if key["sent"] != true {
        // A video that is being written right now gets a few seconds to finish.
        for _ in 0..8 {
            let (s, d, a) = (set.clone(), dir.clone(), app.clone());
            let found = tokio::task::spawn_blocking(move || {
                let c = crate::clips::just_saved(&clips_now(&a, &s), wall_ms())?;
                let owner = crate::blackbox::list(&d).into_iter().find(|b| b.clip == c.id || (b.clip.is_empty() && c.covers(b.at_ms))).map(|b| b.id);
                Some((c.being_written(), c, owner))
            })
            .await
            .ok()
            .flatten();
            match found {
                Some((true, ..)) => tokio::time::sleep(Duration::from_secs(1)).await,
                // Already with a replay, saved a moment ago: show that one instead of a second one.
                Some((_, c, Some(id))) if wall_ms() - c.end_ms < 90_000 => return Ok(json!({ "ok": true, "id": id, "video": c.name, "already": true, "key": key })),
                Some((_, c, None)) => {
                    clip = Some(c);
                    break;
                }
                _ => break,
            }
        }
    }
    {
        let mut r = app.hub.blackbox.lock().unwrap();
        let (now, wall) = (app.hub.clock(), wall_ms());
        let ago = clip.as_ref().map_or(0, |c| (wall - c.end_ms).max(0));
        if !r.save_last(now, wall, ago) {
            r.save_last(now, wall, 0);
        }
    }
    // Not when a death is being saved right now: that one comes by itself in a few seconds.
    let Some(id) = blackbox_tick(app, false) else {
        return Err((StatusCode::CONFLICT, "A recording is being saved right now. It shows up here in a few seconds.".into()));
    };
    if let Some(mut b) = crate::blackbox::load(&dir, &id) {
        // A death that finished at this very moment keeps its own story.
        if b.kind == crate::blackbox::Kind::Manual {
            b.cause = match by {
                By::Button => "You pressed “Save the last minute” in the Gallery.".into(),
                By::Voice => "You said “save the last minute”.".into(),
                By::Key => format!("You pressed your recorder's shortcut, {}.", set.replay_key),
            };
        }
        if let Some(c) = &clip {
            b.clip = c.id.clone();
        }
        crate::blackbox::save(&dir, &b).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    }
    Ok(json!({ "ok": true, "id": id, "video": clip.map(|c| c.name), "key": key }))
}

async fn blackbox_info(State(app): State<St>) -> Json<Value> {
    let recording = app.hub.blackbox.lock().unwrap().recording();
    tokio::task::spawn_blocking(move || {
        let cfg = org::read_config(&app.discord.config_path);
        let (set, voice_key) = (cfg.blackbox, cfg.copilot.voice_key);
        let places = crate::clips::Places::now();
        let folders = crate::clips::folders(&set, &places);
        let clips = clips_now(&app, &set);
        let items: Vec<Value> = blackbox_all(&app)
            .iter()
            .map(|b| {
                let mut v = b.summary();
                v["video"] = json!(clip_for(&app, b, &clips).map(|c| c.name));
                v
            })
            .collect();
        let folders: Vec<Value> = folders
            .iter()
            .map(|p| {
                let from = if !set.folder.is_empty() && *p == std::path::Path::new(&set.folder) { "you" } else if Some(p) == places.amd.as_ref() { "amd" } else { "usual" };
                json!({ "path": p.display().to_string(), "from": from })
            })
            .collect();
        Json(json!({
            "settings": set, "items": items, "folders": folders, "recording": recording, "keep": crate::blackbox::KEEP,
            "dir": blackbox_dir(&app).display().to_string(), "newest": clips.iter().find(|c| c.from_recorder()), "videos": clips.len(),
            "voiceKey": voice_key, "canPick": cfg!(windows),
        }))
    })
    .await
    .unwrap_or_else(|_| Json(json!({ "items": [] })))
}

async fn blackbox_get(State(app): State<St>, Path(id): Path<String>) -> Response {
    match tokio::task::spawn_blocking(move || blackbox_one(&app, &id)).await.ok().flatten() {
        Some(b) => Json(b).into_response(),
        None => error(StatusCode::NOT_FOUND, "That recording is gone."),
    }
}

/// The video for a recording: the one the player linked, or the one that covers the moment.
fn clip_for(app: &App, b: &crate::blackbox::BlackBox, clips: &[crate::clips::Clip]) -> Option<crate::clips::Clip> {
    match b.clip.as_str() {
        "none" => None,
        "" => crate::clips::best(clips, b.at_ms, b.kind == crate::blackbox::Kind::Manual),
        id => app.footage.find(id, clips).map(crate::clips::Clip::measured).map(|c| if b.kind == crate::blackbox::Kind::Manual { c.saved_at(b.at_ms) } else { c }),
    }
}

async fn blackbox_clips(State(app): State<St>, Path(id): Path<String>) -> Response {
    let found = tokio::task::spawn_blocking(move || {
        let b = blackbox_one(&app, &id)?;
        let set = org::read_config(&app.discord.config_path).blackbox;
        let clips = clips_now(&app, &set);
        let clip = clip_for(&app, &b, &clips);
        let folders: Vec<String> = crate::clips::folders(&set, &crate::clips::Places::now()).iter().map(|p| p.display().to_string()).collect();
        Some(json!({ "exact": clip.as_ref().is_some_and(|c| c.off(b.at_ms) == 0), "clip": clip, "folders": folders, "pressKey": if set.press_key { set.replay_key.as_str() } else { "" }, "linked": b.clip, "recent": clips.iter().take(30).collect::<Vec<_>>(), "recorder": set.recorder }))
    })
    .await
    .ok()
    .flatten();
    found.map(|v| Json(v).into_response()).unwrap_or_else(|| error(StatusCode::NOT_FOUND, "That recording is gone."))
}

async fn find_clip(app: &St, id: String) -> Option<crate::clips::Clip> {
    let app = app.clone();
    tokio::task::spawn_blocking(move || app.footage.find(&id, &clips_now(&app, &org::read_config(&app.discord.config_path).blackbox)).cloned()).await.ok().flatten()
}

/// Plays a found video, piece by piece, so jumping around in a big file is quick.
async fn blackbox_video(State(app): State<St>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    match find_clip(&app, id).await {
        Some(clip) => send_file(&clip.path, crate::clips::content_type(&clip.name), &headers).await,
        None => error(StatusCode::NOT_FOUND, "That file is gone."),
    }
}

/// A file of the player's, or the part of it that was asked for.
async fn send_file(path: &std::path::Path, kind: &str, headers: &HeaderMap) -> Response {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let gone = || error(StatusCode::NOT_FOUND, "That file is gone.");
    let Ok(mut file) = tokio::fs::File::open(path).await else { return gone() };
    let len = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let asked = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (first, last) = match asked {
        None => (0, len.saturating_sub(1)),
        Some(h) => match crate::clips::range(h, len) {
            Some(r) => r,
            None => return (StatusCode::RANGE_NOT_SATISFIABLE, [(header::CONTENT_RANGE, format!("bytes */{len}"))]).into_response(),
        },
    };
    let size = if len == 0 { 0 } else { last - first + 1 };
    if file.seek(std::io::SeekFrom::Start(first)).await.is_err() {
        return gone();
    }
    let body = stream::unfold((file, size), |(mut file, left)| async move {
        if left == 0 {
            return None;
        }
        let mut buf = vec![0u8; left.min(256 * 1024) as usize];
        match file.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(Bytes::from(buf)), (file, left - n as u64)))
            }
            Err(e) => Some((Err(e), (file, 0))),
        }
    });
    let mut r = Response::new(axum::body::Body::from_stream(body));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, kind.parse().unwrap());
    h.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    h.insert(header::CONTENT_LENGTH, size.into());
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    if asked.is_some() {
        h.insert(header::CONTENT_RANGE, format!("bytes {first}-{last}/{len}").parse().unwrap());
        *r.status_mut() = StatusCode::PARTIAL_CONTENT;
    }
    r
}

async fn blackbox_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let body: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let text = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or("").trim().to_owned();
    let done = || Json(json!({ "ok": true })).into_response();
    let dir = blackbox_dir(&app);
    let gone = || error(StatusCode::NOT_FOUND, "That recording is gone.");
    match action.as_str() {
        "settings" => {
            let mut cfg = org::read_config(&app.discord.config_path);
            let mut new = serde_json::to_value(&cfg.blackbox).unwrap();
            for (k, v) in body.as_object().into_iter().flatten() {
                new[k] = v.clone();
            }
            let Ok(mut new) = serde_json::from_value::<crate::clips::Settings>(new) else { return error(StatusCode::BAD_REQUEST, "Bad request") };
            if let Err(e) = new.check().and_then(|_| footage::usable(&cfg.blackbox, &mut new)) {
                return error(StatusCode::BAD_REQUEST, e);
            }
            {
                let mut r = app.hub.blackbox.lock().unwrap();
                r.set(new.on, new.damage);
                r.auto = crate::blackbox::Auto::named(&new.auto);
            }
            *app.replay_key.lock().unwrap() = new.replay_key.clone();
            cfg.blackbox = new;
            match org::write_config(&app.discord.config_path, &cfg) {
                Ok(()) => done(),
                Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
            }
        }
        // Save the last minute now.
        "save" => match save_replay(&app, By::Button).await {
            Ok(v) => Json(v).into_response(),
            Err((code, e)) => error(code, e),
        },
        // Windows' own folder window, for the video folder.
        "choose" => match tokio::task::spawn_blocking(crate::clips::pick_folder).await.unwrap_or_else(|_| Err("Couldn't open the folder window.".into())) {
            Ok(None) => done(),
            Ok(Some(p)) => {
                let mut cfg = org::read_config(&app.discord.config_path);
                if text("which") == "library" {
                    cfg.blackbox.library = p.display().to_string();
                } else {
                    cfg.blackbox.folder = p.display().to_string();
                }
                match org::write_config(&app.discord.config_path, &cfg) {
                    Ok(()) => done(),
                    Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
                }
            }
            Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
        },
        // Shows one of the folders named on the page: "replays", or a video folder by its number.
        "opendir" => {
            let p = match body.get("which").and_then(Value::as_u64) {
                Some(i) => {
                    let set = org::read_config(&app.discord.config_path).blackbox;
                    tokio::task::spawn_blocking(move || crate::clips::folders(&set, &crate::clips::Places::now()).into_iter().nth(i as usize)).await.ok().flatten()
                }
                None => std::fs::create_dir_all(&dir).ok().map(|_| dir),
            };
            match p.ok_or_else(|| "That folder is gone.".to_owned()).and_then(|p| crate::clips::open(&p, false)) {
                Ok(()) => done(),
                Err(e) => error(StatusCode::NOT_FOUND, e),
            }
        }
        // For setting the shortcut up: presses it once in a few seconds, while the player's recorder waits for a key.
        "presskey" => {
            let k = org::read_config(&app.discord.config_path).blackbox.replay_key;
            if !crate::clips::unused(&k) {
                return error(StatusCode::BAD_REQUEST, "Choose F13 or higher first.");
            }
            let press = app.press_keys.lock().unwrap().clone();
            let Some(press) = press else { return error(StatusCode::CONFLICT, "Only the VerseLink program can press it, not a browser.") };
            tokio::time::sleep(Duration::from_secs(5)).await;
            match tokio::task::spawn_blocking(move || press(&k)).await.unwrap_or_else(|_| Err("It wasn't pressed.".into())) {
                Ok(()) => done(),
                Err(e) => error(StatusCode::CONFLICT, e),
            }
        }
        "delete" => {
            let id = text("id");
            if app.hub.blackbox.lock().unwrap().forget(&id) || crate::blackbox::delete(&dir, &id) { done() } else { gone() }
        }
        // One that waited for the player's answer. Saved already is fine too.
        "savethis" => {
            let id = text("id");
            let r = app.hub.blackbox.lock().unwrap().save_waiting(&id);
            match r {
                Ok(true) => {
                    app.hub.send("footage", &json!({ "saved": id }));
                    done()
                }
                Ok(false) if crate::blackbox::load(&dir, &id).is_some() => done(),
                Ok(false) => gone(),
                Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
            }
        }
        "keep" | "link" => {
            let Some(mut b) = blackbox_one(&app, &text("id")) else { return gone() };
            if action == "keep" {
                b.keep = body.get("keep").and_then(Value::as_bool).unwrap_or(true);
            } else {
                let c = text("clip");
                if !c.is_empty() && c != "none" && find_clip(&app, c.clone()).await.is_none() {
                    return error(StatusCode::NOT_FOUND, "That video is gone.");
                }
                b.clip = c;
            }
            // Not saved yet: remembered with it, in memory.
            if let Some(w) = app.hub.blackbox.lock().unwrap().waiting_mut(&b.id) {
                *w = b;
                return done();
            }
            match crate::blackbox::save(&dir, &b) {
                Ok(()) => done(),
                Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
            }
        }
        "open" | "folder" => {
            let Some(c) = find_clip(&app, text("clip")).await else { return error(StatusCode::NOT_FOUND, "That video is gone.") };
            match crate::clips::open(&c.path, action == "folder") {
                Ok(()) => done(),
                Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
            }
        }
        _ => error(StatusCode::NOT_FOUND, "Not found"),
    }
}

async fn shiplog_reset(State(app): State<St>, headers: HeaderMap) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    app.hub.shiplog.lock().unwrap().reset();
    Json(json!({ "ok": true })).into_response()
}

// ---------------------------------------------------------------- dashboard layouts

/// Save, switch or delete a Dashboard layout profile (kept in config.json on this PC).
async fn layouts_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let body: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let name = body.get("name").and_then(Value::as_str).unwrap_or("").trim().to_owned();
    if !org::valid_profile_name(&name) {
        return error(StatusCode::BAD_REQUEST, "Give the profile a name (up to 40 characters).");
    }
    let mut cfg = org::read_config(&app.discord.config_path);
    let d = &mut cfg.dashboard;
    match action.as_str() {
        "save" => {
            let layout: org::DashboardLayout = match body.get("layout").cloned().map(serde_json::from_value) {
                Some(Ok(l)) => l,
                _ => return error(StatusCode::BAD_REQUEST, "Bad request"),
            };
            if !layout.valid() {
                return error(StatusCode::BAD_REQUEST, "Bad request");
            }
            if !d.profiles.contains_key(&name) && d.profiles.len() >= 20 {
                return error(StatusCode::BAD_REQUEST, "You have 20 profiles already. Delete one first.");
            }
            d.profiles.insert(name.clone(), layout);
            d.active = name;
        }
        "use" => {
            if !d.profiles.contains_key(&name) {
                return error(StatusCode::NOT_FOUND, "No profile with that name.");
            }
            d.active = name;
        }
        "delete" => {
            d.profiles.remove(&name);
            if d.active == name {
                d.active = d.profiles.keys().next().cloned().unwrap_or_default();
            }
        }
        _ => return error(StatusCode::NOT_FOUND, "Not found"),
    }
    if let Err(e) = org::write_config(&app.discord.config_path, &cfg) {
        return error(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    Json(cfg.dashboard).into_response()
}

// ---------------------------------------------------------------- updates

fn update_view(app: &App) -> Value {
    let u = app.update.lock().unwrap().clone();
    let folder = update_folder(app);
    json!({
        "current": crate::update::CURRENT, "state": u, "installDir": app.appimage.as_ref().or(app.install_dir.as_ref()).map(|d| d.display().to_string()),
        "canInstall": can_install(app), "appimage": app.appimage.is_some(),
        "folder": folder.as_ref().map(|d| d.display().to_string()),
        "folderSet": !org::read_config(&app.discord.config_path).update_folder.is_empty(),
    })
}

fn can_install(app: &App) -> bool {
    app.appimage.is_some() || app.install_dir.is_some()
}

const NO_INSTALL: &str = if cfg!(target_os = "linux") { "This copy was installed as a package. Install the new version's package the same way." } else { "Can't tell where the app is installed." };

/// Where to look for downloaded app zips: the folder the player set, or Downloads.
fn update_folder(app: &App) -> Option<PathBuf> {
    let set = org::read_config(&app.discord.config_path).update_folder;
    if set.is_empty() { crate::update::downloads_dir() } else { Some(PathBuf::from(set)) }
}

/// Installs a package and asks the app to restart into it.
async fn install_and_restart(app: &St, bytes: Vec<u8>, version: String) -> Response {
    let (appimage, dir, v) = (app.appimage.clone(), app.install_dir.clone(), version.clone());
    app.update.lock().unwrap().busy = Some("installing");
    let result = tokio::task::spawn_blocking(move || match (appimage, dir) {
        (Some(file), _) => crate::update::install_appimage(&bytes, &v, &file),
        (None, Some(dir)) => crate::update::install(&bytes, &dir),
        _ => Err(NO_INSTALL.to_owned()),
    })
    .await.map_err(|e| e.to_string()).and_then(|r| r);
    let files = match result {
        Ok(f) => f,
        Err(e) => {
            let mut u = app.update.lock().unwrap();
            u.busy = None;
            u.error = Some(e.clone());
            return error(StatusCode::BAD_GATEWAY, e);
        }
    };
    app.update.lock().unwrap().busy = Some("restarting");
    app.hub.say(&format!("Update to version {} installed. Restarting.", version.trim_start_matches('v')), "voice");
    let hub = app.hub.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        hub.send("restart", &json!({}));
    });
    Json(json!({ "ok": true, "version": version, "files": files })).into_response()
}

async fn check_update(app: &App) {
    let url = {
        let mut u = app.update.lock().unwrap();
        if u.busy.is_some() {
            return;
        }
        u.busy = Some("checking");
        u.url.clone()
    };
    let result = crate::update::fetch_manifest(&url, app.appimage.is_some()).await;
    let mut u = app.update.lock().unwrap();
    u.busy = None;
    u.checked_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    u.note = None;
    match result {
        // The Windows version and the AppImage each have their own file with the newest version.
        Ok((m, _)) if app.appimage.is_some() && !m.url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase().ends_with(".appimage") => {
            u.available = false;
            u.error = Some("That address is for the Windows version. For the AppImage use the GitHub repository link or its latest-linux.json.".into());
        }
        Ok((m, empty)) => {
            u.available = crate::update::newer(&m.version, crate::update::CURRENT);
            // Also for the version that runs here: whoever posted it sees that nobody else can get it.
            u.note = empty.filter(|v| !crate::update::newer(crate::update::CURRENT, v)).map(|v| crate::update::no_file(&v));
            u.latest = Some(m);
            u.error = None;
        }
        Err(e) => {
            u.available = false;
            u.error = Some(e);
        }
    }
}

async fn update_action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let body: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    match action.as_str() {
        "settings" => {
            let url = crate::update::tidy_url(body.get("url").and_then(Value::as_str).unwrap_or(""));
            if !url.is_empty() {
                if url.len() > 500 {
                    return error(StatusCode::BAD_REQUEST, "That address is too long.");
                }
                if let Err(e) = crate::update::check_url(&url).await {
                    return error(StatusCode::BAD_REQUEST, e);
                }
            }
            let mut cfg = org::read_config(&app.discord.config_path);
            cfg.update_url = url.clone();
            if let Err(e) = org::write_config(&app.discord.config_path, &cfg) {
                return error(StatusCode::INTERNAL_SERVER_ERROR, e);
            }
            *app.update.lock().unwrap() = UpdateState { url: url.clone(), ..Default::default() };
            if !url.is_empty() {
                check_update(&app).await;
            }
            Json(update_view(&app)).into_response()
        }
        "check" => {
            if app.update.lock().unwrap().url.is_empty() {
                return error(StatusCode::BAD_REQUEST, "Set the update address first.");
            }
            check_update(&app).await;
            Json(update_view(&app)).into_response()
        }
        "install" => {
            // Only on the player's press, and only the version they were shown.
            let want = body.get("version").and_then(Value::as_str).unwrap_or("").to_owned();
            let m = {
                let mut u = app.update.lock().unwrap();
                let Some(m) = u.latest.clone().filter(|m| u.available && m.version == want) else {
                    return error(StatusCode::CONFLICT, "Check for updates first.");
                };
                if !can_install(&app) {
                    return error(StatusCode::CONFLICT, NO_INSTALL);
                }
                if u.busy.is_some() {
                    return error(StatusCode::CONFLICT, "Already busy. Wait a moment.");
                }
                u.busy = Some("downloading");
                m
            };
            let fail = |e: String| {
                let mut u = app.update.lock().unwrap();
                u.busy = None;
                u.error = Some(e.clone());
                error(StatusCode::BAD_GATEWAY, e)
            };
            let bytes = match crate::update::download(&m).await {
                Ok(b) => b,
                Err(e) => return fail(e),
            };
            install_and_restart(&app, bytes, m.version.clone()).await
        }
        "folder" => {
            let folder = body.get("folder").and_then(Value::as_str).unwrap_or("").trim().to_owned();
            if !folder.is_empty() && !std::path::Path::new(&folder).is_dir() {
                return error(StatusCode::BAD_REQUEST, "That folder doesn't exist.");
            }
            let mut cfg = org::read_config(&app.discord.config_path);
            cfg.update_folder = folder;
            if let Err(e) = org::write_config(&app.discord.config_path, &cfg) {
                return error(StatusCode::INTERNAL_SERVER_ERROR, e);
            }
            Json(update_view(&app)).into_response()
        }
        "local" => {
            // List the app zips in the folder; with "name" and "version", install that one.
            let Some(folder) = update_folder(&app) else { return error(StatusCode::NOT_FOUND, "No Downloads folder found. Set a folder.") };
            if !can_install(&app) {
                return error(StatusCode::CONFLICT, NO_INSTALL);
            }
            let (f2, appimage) = (folder.clone(), app.appimage.is_some());
            let found = tokio::task::spawn_blocking(move || if appimage { crate::update::local_appimages(&f2) } else { crate::update::local_packages(&f2) }).await.unwrap_or_default();
            let name = body.get("name").and_then(Value::as_str).unwrap_or("");
            if name.is_empty() {
                return Json(json!({ "folder": folder.display().to_string(), "packages": found })).into_response();
            }
            let want = body.get("version").and_then(Value::as_str).unwrap_or("");
            // Only a file from the list just shown, by its plain name.
            let Some(p) = found.into_iter().find(|p| p.name == name && p.version == want) else {
                return error(StatusCode::CONFLICT, "That file changed or is gone. Look again.");
            };
            {
                let mut u = app.update.lock().unwrap();
                if u.busy.is_some() {
                    return error(StatusCode::CONFLICT, "Already busy. Wait a moment.");
                }
                u.busy = Some("installing");
            }
            let bytes = match std::fs::read(folder.join(&p.name)) {
                Ok(b) if appimage || crate::update::zip_version(&b).as_deref() == Some(want) => b, // an AppImage is checked when it is installed
                _ => {
                    app.update.lock().unwrap().busy = None;
                    return error(StatusCode::CONFLICT, "That file changed or is gone. Look again.");
                }
            };
            install_and_restart(&app, bytes, p.version).await
        }
        _ => error(StatusCode::NOT_FOUND, "Not found"),
    }
}

// ---------------------------------------------------------------- recap

async fn stats_reset(State(app): State<St>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    app.hub.recap.lock().unwrap().reset_lifetime();
    Json(json!({ "ok": true })).into_response()
}

fn find_session(app: &App, id: &str) -> Option<crate::recap::Session> {
    if let Some(cur) = app.hub.recap.lock().unwrap().current.clone().filter(|s| s.id == id) {
        return Some(cur);
    }
    if !crate::recap::valid_id(id) {
        return None;
    }
    std::fs::read(app.sessions.join(format!("{id}.json"))).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

async fn recap_list(State(app): State<St>) -> Json<Value> {
    app.hub.recap.lock().unwrap().save();
    let current = app.hub.recap.lock().unwrap().current.as_ref().map(|s| s.id.clone());
    let sessions: Vec<Value> = crate::recap::list(&app.sessions)
        .into_iter()
        .map(|s| json!({ "id": s.id, "startedMs": s.started_ms, "endedMs": s.ended_ms, "jumps": s.jumps.len(), "ships": s.ships, "uecChange": s.uec_change() }))
        .collect();
    Json(json!({ "current": current, "sessions": sessions, "folder": app.sessions.display().to_string(), "keep": crate::recap::KEEP }))
}

async fn recap_get(State(app): State<St>, Path(id): Path<String>) -> Response {
    match find_session(&app, &id) {
        Some(s) => Json(s).into_response(),
        None => error(StatusCode::NOT_FOUND, "No such session."),
    }
}

async fn recap_action(State(app): State<St>, Path((id, action)): Path<(String, String)>, headers: HeaderMap) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    match action.as_str() {
        "summary" => {
            let Some(s) = find_session(&app, &id) else { return error(StatusCode::NOT_FOUND, "No such session.") };
            let settings = app.hub.settings.read().unwrap().clone();
            match ask_local(&app, &settings, crate::ai::Prompt { system: String::new(), user: crate::recap::summary_prompt(&s), max_tokens: 400, loose: false, schema: None }).await {
                Ok(text) => Json(json!({ "summary": text })).into_response(),
                Err(e) => error(StatusCode::BAD_GATEWAY, e),
            }
        }
        "delete" => {
            let is_current = app.hub.recap.lock().unwrap().current.as_ref().is_some_and(|s| s.id == id);
            if is_current {
                return error(StatusCode::BAD_REQUEST, "That's the session you're playing now.");
            }
            if crate::recap::delete(&app.sessions, &id) {
                Json(json!({ "ok": true })).into_response()
            } else {
                error(StatusCode::NOT_FOUND, "No such session.")
            }
        }
        _ => error(StatusCode::NOT_FOUND, "Not found"),
    }
}

async fn static_file(uri: Uri) -> Response {
    let path = uri.path();
    if path == "/" {
        return Redirect::to("/dashboard/").into_response();
    }
    let mut rel = path.trim_start_matches('/').to_owned();
    if rel.is_empty() || rel.ends_with('/') {
        rel.push_str("index.html");
    }
    // A folder without its slash: redirect so relative links in the page resolve.
    if Web::get(&rel).is_none() && Web::get(&format!("{rel}/index.html")).is_some() {
        return Redirect::to(&format!("/{rel}/")).into_response();
    }
    match Web::get(&rel) {
        Some(file) => {
            let mime = mime_guess::from_path(&rel).first_or_octet_stream();
            ([(header::CONTENT_TYPE, mime.as_ref().to_owned()), (header::CACHE_CONTROL, "no-store".to_owned()), (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'self'".to_owned())], file.data.into_owned()).into_response()
        }
        None => (StatusCode::NOT_FOUND, "Not found").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn mock_server() -> (Running, String) {
        let dir = std::env::temp_dir().join(format!("scdash-srv-{}-{}", std::process::id(), rand::random::<u32>()));
        let r = start(Options { mode: Mode::Mock, port: 0, speed: 1.0, start_s: 25.0, config_path: dir.join("config.json"), data_dir: dir.clone(), ..Default::default() }).await.unwrap();
        let base = format!("http://{}", r.addr);
        (r, base)
    }

    fn post(c: &reqwest::Client, url: String, body: Value) -> reqwest::RequestBuilder {
        c.post(url).json(&body)
    }

    #[test]
    fn the_old_box_of_mapper_numbers_becomes_the_streak_window() {
        let mut i = json!({ "w": "mapper", "query": "w=mapper&layout=line&show=area%2Clow&theme=glass", "x": 900.0, "y": 30.0, "width": 620.0, "height": 294.0 });
        streak_window(&mut i);
        let once = i.clone();
        assert_eq!(i, json!({ "w": "mapper", "query": "w=mapper&theme=glass", "x": 660.0, "y": 30.0, "width": 1100.0, "height": 410.0 }));
        streak_window(&mut i);
        assert_eq!(i, once);
        let mut stats = json!({ "w": "stats", "query": "w=stats&show=time", "x": 1.0, "width": 5.0 });
        let same = stats.clone();
        streak_window(&mut stats);
        assert_eq!(stats, same);
    }

    #[tokio::test]
    async fn a_place_without_a_picture_asks_for_one() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let send = async |path: &str, b: Value| -> u16 { post(&c, format!("{base}/api/{path}"), b).send().await.unwrap().status().as_u16() };
        let marks = async || -> Value { c.get(format!("{base}/api/marks")).send().await.unwrap().json().await.unwrap() };
        assert_eq!(send("nav/save", json!({ "text": "Coordinates: x:295000.5 y:0.0 z:10.0", "name": "Kudre Ore" })).await, 200);
        let id = r.app.nav.lock().unwrap().view(0)["bookmarks"][0]["id"].as_u64().unwrap();
        // Without the game's folder there is nothing to wait for.
        marks::no_picture(&r.app, id, "Kudre Ore", true);
        assert_eq!((marks().await["photo"].clone(), marks().await["ask_picture"].clone()), (Value::Null, json!(true)));
        let shots = r.app.data_dir.join("ScreenShots");
        std::fs::create_dir_all(&shots).unwrap();
        send("gallery/folder", json!({ "folder": shots.display().to_string() })).await;
        assert_eq!(send("marks/picture", json!({ "on": false })).await, 200);
        marks::no_picture(&r.app, id, "Kudre Ore", true);
        assert_eq!(marks().await["photo"], Value::Null);
        send("marks/picture", json!({ "on": true })).await;
        let mut said = r.app.hub.subscribe();
        marks::no_picture(&r.app, id, "Kudre Ore", true);
        assert_eq!(marks().await["photo"]["name"], "Kudre Ore");
        let line = async { loop { let e = said.recv().await.unwrap(); if e.kind == "say" { break e.data.to_string(); } } };
        assert!(tokio::time::timeout(std::time::Duration::from_secs(3), line).await.unwrap().contains("no picture of Kudre Ore"));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        image::RgbImage::from_pixel(320, 180, image::Rgb([40, 90, 60])).save(shots.join("ScreenShot-2.jpg")).unwrap();
        for _ in 0..60 {
            if marks().await["photo"]["taken"] == true {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(r.app.nav.lock().unwrap().view(0)["bookmarks"][0]["shot"], "shots/ScreenShot-2.jpg");
    }

    #[tokio::test]
    async fn pictures_of_places() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let send = async |path: &str, b: Value| -> (u16, Value) {
            let r = post(&c, format!("{base}/api/{path}"), b).send().await.unwrap();
            (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
        };
        let info = async || -> Value { c.get(format!("{base}/api/pins")).send().await.unwrap().json().await.unwrap() };
        while r.app.hub.last_frame_value().is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let shots = r.app.data_dir.join("ScreenShots");
        std::fs::create_dir_all(&shots).unwrap();
        send("gallery/folder", json!({ "folder": shots.display().to_string() })).await;
        assert_eq!(info().await["new"], Value::Null);
        // A new screenshot, before and after a /showlocation.
        image::RgbImage::from_pixel(1600, 900, image::Rgb([40, 90, 60])).save(shots.join("ScreenShot-1.jpg")).unwrap();
        let v = info().await;
        assert_eq!((v["new"]["shot"].as_str(), v["new"]["fix"].is_null()), (Some("shots/ScreenShot-1.jpg"), true), "{v}");
        assert_eq!(send("pins/put", json!({ "shot": "shots/ScreenShot-1.jpg" })).await.0, 400);
        send("nav/fix", json!({ "text": "Coordinates: x:295000.5 y:0.0 z:10.0" })).await;
        assert_eq!(info().await["new"]["fix"]["pos"]["x"], json!(295000.5));
        assert_eq!(send("pins/put", json!({ "shot": "shots/../config.json" })).await.0, 400);
        let (s, v) = send("pins/put", json!({ "shot": "shots/ScreenShot-1.jpg" })).await;
        assert_eq!(s, 200, "{v}");
        let id = v["id"].as_u64().unwrap();
        assert_eq!(info().await["new"]["spot"]["id"].as_u64(), Some(id));
        assert_eq!(send("pins/put", json!({ "shot": "shots/ScreenShot-1.jpg" })).await.0, 400);
        let g: Value = c.get(format!("{base}/api/gallery")).send().await.unwrap().json().await.unwrap();
        assert_eq!((g["items"][0]["spot"]["id"].as_u64(), g["items"][0]["fix"]["pos"]["x"].as_f64()), (Some(id), Some(295000.5)));
        let p = c.get(format!("{base}/api/pins/picture/{id}")).send().await.unwrap();
        assert_eq!(image::load_from_memory(&p.bytes().await.unwrap()).unwrap().width(), crate::gallery::PIN_W);
        assert_eq!(c.get(format!("{base}/api/pins/picture/999")).send().await.unwrap().status(), 404);
        // Icons, and what the AI and Discord need first.
        assert_eq!(send("pins/look", json!({ "id": id, "icons": ["pines", "nonsense"], "about": "Pines by a lake" })).await.0, 200);
        assert!(send("pins/describe", json!({ "id": id })).await.1["error"].as_str().unwrap().contains("Gemma"));
        assert_eq!(send("pins/webhook", json!({ "url": "https://example.com/hook" })).await.0, 400);
        assert_eq!(send("pins/discord", json!({ "id": id, "name": "Lake", "image": "x" })).await.0, 400);
        // A file for a friend: the picture in it, but no name of a file or folder.
        let (_, f) = send("nav/list_write", json!({ "spots": [{ "id": id, "name": "Lake", "body": "", "picture": true }] })).await;
        let file = f["file"].as_str().unwrap();
        assert!(!file.contains("ScreenShot"));
        let (_, l) = send("nav/list_read", json!({ "text": file })).await;
        assert_eq!((l["pictures"][0]["icons"].clone(), l["pictures"][0]["about"].as_str()), (json!(["pines"]), Some("Pines by a lake")), "{l}");
        let (_, f) = send("nav/list_write", json!({ "spots": [{ "id": id, "name": "Lake", "body": "", "picture": false }] })).await;
        assert!(!f["file"].as_str().unwrap().contains("Pines"));
        r.stop().await;
    }

    /// Each ship its own places, over the game and in OBS: they follow the seat, and are still there after a restart.
    #[tokio::test(flavor = "multi_thread")]
    async fn overlays_fit_the_screen() {
        let dir = std::env::temp_dir().join(format!("scdash-fit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Saved for a wide screen by a version that didn't write the screen down.
        std::fs::write(dir.join("ingame.json"), r#"{"enabled":true,"items":[{"w":"perf","query":"w=perf","x":3040,"y":1350,"width":400,"height":90,"scale":1.2}]}"#).unwrap();
        let r = start(Options { mode: Mode::Live, port: 0, game: "127.0.0.1:9".into(), config_path: dir.join("config.json"), data_dir: dir.clone(), ..Default::default() }).await.unwrap();
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let base = format!("http://{}", r.addr);
        let at = |r: &Running| { let i = r.ingame()["items"][0].clone(); ["x", "y", "width", "height", "scale"].map(|k| i[k].as_f64().unwrap_or(0.0)) };
        let (wide, small) = ([0.0, 0.0, 3440.0, 1440.0], [0.0, 0.0, 1760.0, 990.0]);
        let first = [3040.0, 1350.0, 400.0, 90.0, 1.2];
        assert!(r.ingame_screens(vec![wide]));
        assert!(!r.ingame_screens(vec![wide]));
        assert_eq!(at(&r), first);
        // The game switches to a smaller resolution: still in the corner, as large a part of the screen. And back again.
        assert!(r.ingame_screens(vec![small]));
        assert_eq!(at(&r), [1555.0, 944.0, 205.0, 46.0, 0.614]);
        r.ingame_screens(vec![wide]);
        assert_eq!(at(&r), first);
        // From a full HD scene, while the big screen is there: a third bigger, in its middle and at the top.
        let scene = json!({ "key": "", "on": [0, 0, 1920, 1080], "items": [{ "w": "perf", "query": "w=perf", "x": 660, "y": 0, "width": 600, "height": 60, "scale": 0.9 }] });
        assert_eq!(post(&c, format!("{base}/api/ingame/layout"), scene).send().await.unwrap().status(), 200);
        assert_eq!(at(&r), [1320.0, 0.0, 800.0, 80.0, 1.2]);
        r.ingame_screens(vec![small]);
        assert_eq!(at(&r), [605.0, 0.0, 550.0, 55.0, 0.825]);
        // Moved there: that counts for the small screen, and the big one follows. A second screen keeps its own.
        let put = |x: i32, on: [f64; 4]| post(&c, format!("{base}/api/ingame/place"), json!({ "on": on, "items": [{ "w": "perf", "x": x, "y": 0, "width": 550, "height": 55, "scale": 0.825 }] })).send();
        put(1210, small).await.unwrap();
        r.ingame_screens(vec![wide]);
        assert_eq!(at(&r)[0], 2640.0);
        // A window's spare room may reach past the right edge.
        put(3000, wide).await.unwrap();
        r.ingame_screens(vec![small]);
        assert_eq!(at(&r)[0], 1535.0);
        r.ingame_screens(vec![wide]);
        let second = |x: f64| [x, 0.0, 1920.0, 1080.0];
        r.ingame_screens(vec![wide, second(3440.0)]);
        put(3500, second(3440.0)).await.unwrap();
        r.ingame_screens(vec![small, second(1760.0)]);
        assert_eq!(at(&r)[0], 1820.0);
        r.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn oversized_ship_places_come_from_the_scene_again() {
        let dir = std::env::temp_dir().join(format!("scdash-refit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // What 0.4.264 made of the scene, and 0.4.266 marked while the game ran: the ship's box is off the screen.
        let on = json!([0.0, 0.0, 1760.0, 990.0]);
        let big = json!([{ "w": "perf", "query": "w=perf", "x": 25, "y": 0, "width": 1800, "height": 80, "scale": 1.86, "on": on }, { "w": "ship", "query": "w=ship", "x": 2700, "y": 20, "width": 700, "height": 90, "scale": 1.86 }]);
        let fine = json!([{ "w": "perf", "query": "w=perf", "x": 50, "y": 60, "width": 500, "height": 50, "scale": 0.7, "on": on }]);
        let ingame = json!({ "enabled": true, "items": fine, "layouts": { "": fine, "RSI Constellation": big, "RSI Aurora MR": fine } });
        std::fs::write(dir.join("ingame.json"), ingame.to_string()).unwrap();
        let of = |w: &str, x: i32| json!({ "w": w, "query": format!("w={w}"), "x": x, "y": 0, "width": 960, "height": 48, "scale": 0.96 });
        let scene = json!({ "id": 1, "name": "Main", "width": 1920, "height": 1080, "items": [], "ships": [{ "ship": "RSI Constellation", "items": [of("perf", 0), of("ship", 960)] }, { "ship": "RSI Aurora MR", "items": [of("perf", 900)] }] });
        std::fs::write(dir.join("obs.json"), json!({ "port": 8642, "items": {}, "scenes": [scene] }).to_string()).unwrap();
        let r = start(Options { mode: Mode::Live, port: 0, game: "127.0.0.1:9".into(), config_path: dir.join("config.json"), data_dir: dir.clone(), ..Default::default() }).await.unwrap();
        r.ingame_screens(vec![[0.0, 0.0, 1760.0, 990.0]]);
        let at = |r: &Running| r.ingame()["items"].as_array().unwrap().iter().map(|i| ["x", "width", "scale"].map(|k| i[k].as_f64().unwrap())).collect::<Vec<_>>();
        layouts::sit(&r.app, &Place { ship: Some(("RSI Constellation".into(), String::new())), on_foot: Some(false) });
        assert_eq!(at(&r), [[0.0, 880.0, 0.88], [880.0, 880.0, 0.88]]);
        layouts::sit(&r.app, &Place { ship: Some(("RSI Aurora MR".into(), String::new())), on_foot: Some(false) });
        assert_eq!(at(&r), [[50.0, 500.0, 0.7]], "these were fine");
        r.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn overlays_follow_the_ship() {
        let dir = std::env::temp_dir().join(format!("scdash-seat-{}-{}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        // Saved by a version without layouts.
        std::fs::write(dir.join("ingame.json"), r#"{"enabled":true,"items":[{"w":"perf","query":"w=perf","x":5,"y":5,"width":600,"height":90}]}"#).unwrap();
        let opts = || Options { mode: Mode::Live, port: 0, game: "127.0.0.1:9".into(), config_path: dir.join("config.json"), data_dir: dir.clone(), ..Default::default() };
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let r = start(opts()).await.unwrap();
        let base = format!("http://{}", r.addr);
        let send = async |path: &str, b: Value| post(&c, format!("{base}/api/{path}"), b).send().await.unwrap().status().as_u16();
        let at = |ship: &str, foot: bool| Place { ship: (!ship.is_empty()).then(|| (ship.to_owned(), String::new())), on_foot: Some(foot) };
        let over = |r: &Running| { let v = r.ingame(); (v["profile"].as_str().unwrap().to_owned(), v["items"].as_array().unwrap().iter().map(|i| (i["w"].as_str().unwrap().to_owned(), i["x"].as_f64().unwrap())).collect::<Vec<_>>()) };
        let item = |w: &str, x: i32| json!({ "w": w, "query": format!("w={w}"), "x": x, "y": 20, "width": 400, "height": 90 });
        let usual = vec![("perf".to_owned(), 5.0)];
        layouts::sit(&r.app, &at("Drake Cutlass Black", false));
        assert_eq!(over(&r), (String::new(), usual.clone()), "no places of its own yet");
        // A copy of the usual ones first; moving there leaves the usual ones alone.
        assert_eq!(send("ingame/layout", json!({ "key": "Drake Cutlass Black" })).await, 200);
        assert_eq!(send("ingame/place", json!({ "items": [item("perf", 300)] })).await, 200);
        assert_eq!(over(&r), ("Drake Cutlass Black".into(), vec![("perf".into(), 300.0)]));
        // From the editor, for a ship the player isn't in: nothing moves now.
        assert_eq!(send("ingame/layout", json!({ "key": "RSI Aurora MR", "items": [item("ship", 70), item("other", 1)] })).await, 200);
        assert_eq!(over(&r).0, "Drake Cutlass Black");
        for bad in [json!({ "key": "@other" }), json!({ "key": "", "remove": true })] {
            assert_eq!(send("ingame/layout", bad).await, 400);
        }
        // The maker's name may be missing.
        layouts::sit(&r.app, &at("Aurora MR", false));
        assert_eq!(over(&r), ("RSI Aurora MR".into(), vec![("ship".into(), 70.0)]));
        layouts::sit(&r.app, &Place { ship: None, on_foot: Some(false) });
        assert_eq!(over(&r).0, "RSI Aurora MR", "a gunner's ship may be left out");
        // Nothing jumps away while the player arranges.
        r.ingame_set_editing(true);
        layouts::sit(&r.app, &at("", true));
        assert_eq!(over(&r).0, "RSI Aurora MR");
        r.ingame_set_editing(false);
        layouts::follow(&r.app);
        assert_eq!(over(&r), (String::new(), usual.clone()));
        // OBS scenes.
        let scene = json!({ "id": 1, "name": "Live", "width": 1920, "height": 1080, "items": [item("perf", 1)], "ships": [{ "ship": "Drake Cutlass Black", "items": [item("ship", 2), item("ship", 3)] }, { "ship": "@foot", "items": [] }, { "ship": "@x", "items": [] }] });
        assert_eq!(send("obs/scene", scene).await, 200);
        let shown = || { let v = obs::view(&r.app); (v["scenes"][0]["shown"].as_str().unwrap().to_owned(), v["scenes"][0]["ships"].as_array().unwrap().len()) };
        assert_eq!(shown(), ("@foot".into(), 2));
        layouts::sit(&r.app, &at("Cutlass Black", false));
        assert_eq!(shown().0, "Drake Cutlass Black");
        layouts::sit(&r.app, &at("Anvil Carrack", false));
        assert_eq!(shown().0, "");
        // Cockpit pictures.
        let pic = format!("{base}/api/cockpit?ship=Drake%20Cutlass%20Black");
        let mut jpg = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(8, 8).write_to(&mut jpg, image::ImageFormat::Jpeg).unwrap();
        let data = format!("data:image/jpeg;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, jpg.into_inner()));
        assert_eq!(c.get(&pic).send().await.unwrap().status(), 404);
        assert_eq!(post(&c, pic.clone(), json!({ "data": "data:image/jpeg;base64,PGh0bWw+" })).send().await.unwrap().status(), 400);
        assert_eq!(post(&c, pic.clone(), json!({ "data": data })).send().await.unwrap().status(), 200);
        assert_eq!(c.get(&pic).send().await.unwrap().headers()["content-type"], "image/jpeg");
        assert_eq!(post(&c, pic.clone(), json!({ "remove": true })).send().await.unwrap().status(), 200);
        assert_eq!(c.get(&pic).send().await.unwrap().status(), 404);
        // Taken away again: the usual places there too. The other ship's are still there after a restart.
        layouts::sit(&r.app, &at("Aurora MR", false));
        assert_eq!(send("ingame/layout", json!({ "key": "RSI Aurora MR", "remove": true })).await, 200);
        assert_eq!(over(&r), (String::new(), usual.clone()));
        layouts::sit(&r.app, &at("Drake Cutlass Black", false));
        r.ingame_set_enabled(true);
        r.stop().await;
        drop(r);
        let r = start(opts()).await.unwrap();
        assert_eq!(over(&r), (String::new(), usual));
        layouts::sit(&r.app, &at("Drake Cutlass Black", false));
        assert_eq!(over(&r), ("Drake Cutlass Black".into(), vec![("perf".into(), 300.0)]));
        assert_eq!(obs::view(&r.app)["scenes"][0]["shown"], "Drake Cutlass Black");
        r.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The OBS links: the same port after a restart, also when it was taken for a while, and options that stay out of the link.
    #[tokio::test]
    async fn obs_links_stay_the_same() {
        let dir = std::env::temp_dir().join(format!("scdash-obs-{}-{}", std::process::id(), rand::random::<u32>()));
        let free = || std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let (port, taken) = (free(), std::net::TcpListener::bind("127.0.0.1:0").unwrap());
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let opts = || Options { mode: Mode::Mock, port: 0, config_path: dir.join("config.json"), data_dir: dir.clone(), ..Default::default() };
        let r = start(opts()).await.unwrap();
        let base = format!("http://{}", r.addr);
        let send = async |action: &str, b: Value| post(&c, format!("{base}/api/obs/{action}"), b).send().await.unwrap().status().as_u16();
        assert_eq!(send("options", json!({ "w": "ship", "query": "w=ship&box=0" })).await, 200);
        for bad in [json!({ "w": "ship", "query": "w=ship</script>" }), json!({ "w": "ship", "query": "w=perf" }), json!({ "w": "other", "query": "w=other" })] {
            assert_eq!(send("options", bad).await, 400);
        }
        assert_eq!(send("port", json!({ "port": taken.local_addr().unwrap().port() })).await, 409, "another program has it");
        assert_eq!(send("port", json!({ "port": 80 })).await, 400);
        assert_eq!(send("port", json!({ "port": port })).await, 200);
        let page = async || c.get(format!("http://127.0.0.1:{port}/obs/ship")).send().await.ok()?.text().await.ok();
        assert!(page().await.unwrap().contains(r#""query":"w=ship&box=0""#), "answers there at once");
        // A scene: kept with its places, without what isn't an overlay, and with a number of its own.
        let module = |w: &str, query: &str| json!({ "w": w, "query": query, "x": 10.5, "y": 20, "width": 400, "height": 90, "scale": 9 });
        assert_eq!(send("scene", json!({ "id": 1, "name": "Live", "width": 2560, "height": 1440, "items": [module("ship", "w=ship"), module("ship", "w=ship"), module("other", "w=other"), module("perf", "w=ship")] })).await, 200);
        assert_eq!((send("scene", json!({ "id": 7, "name": "x" })).await, send("scene-remove", json!({ "id": 1 })).await, send("scene-new", json!({ "name": " ", "like": 1 })).await), (404, 200, 200));
        let v: Value = c.get(format!("{base}/api/obs")).send().await.unwrap().json().await.unwrap();
        assert_eq!((v["scenes"][0]["items"].as_array().unwrap().len(), v["scenes"][0]["items"][0]["scale"].as_f64(), v["scenes"][0]["width"].as_u64()), (1, Some(3.0), Some(2560)), "{v}");
        assert_eq!((v["scenes"][1]["id"].as_u64(), v["scenes"][1]["name"].as_str(), &v["scenes"][1]["items"]), (Some(2), Some("Scene 2"), &v["scenes"][0]["items"]));
        assert!(c.get(format!("{base}/obs/scene/2")).send().await.unwrap().text().await.unwrap().contains(r#"scdashScene = {"id":2"#));
        assert!(c.get(format!("{base}/obs/scene")).send().await.unwrap().text().await.unwrap().contains(r#"scdashScene = {"id":1"#));
        assert_eq!(c.get(format!("{base}/obs/nothing")).send().await.unwrap().status(), 404);
        r.stop().await;
        drop(r);
        // The next start, as the desktop app: straight on that port, with the same options.
        let r = start(Options { any_port: true, ..opts() }).await.unwrap();
        assert_eq!(r.addr.port(), port);
        assert!(page().await.unwrap().contains("box=0"));
        assert_eq!(obs::view(&r.app)["scenes"][0]["name"], "Live");
        r.stop().await;
        drop(r);
        // Another program has it: the app starts elsewhere, and the links work again once it is free.
        let other = loop {
            if let Ok(l) = std::net::TcpListener::bind(("127.0.0.1", port)) { break l; }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let r = start(Options { any_port: true, ..opts() }).await.unwrap();
        assert_ne!(r.addr.port(), port);
        let info: Value = c.get(format!("http://{}/api/obs", r.addr)).send().await.unwrap().json().await.unwrap();
        assert_eq!((info["port"].as_u64(), info["open"].as_bool()), (Some(port as u64), Some(false)));
        drop(other);
        for _ in 0..80 {
            if page().await.is_some() { break; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(page().await.is_some(), "the links came back by themselves");
        r.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The arranging screen saves places and sizes; other options of an overlay keep its size.
    #[tokio::test]
    async fn arranged_overlays_are_saved() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let send = async |action: &str, b: Value| -> u16 { post(&c, format!("{base}/api/ingame/{action}"), b).send().await.unwrap().status().as_u16() };
        assert_eq!(send("add", json!({ "w": "ship", "query": "w=ship", "width": 300, "height": 200 })).await, 200);
        send("edit", json!({ "on": true })).await;
        let place = json!({ "items": [{ "w": "ship", "x": -9.0, "y": 50.5, "width": 460.0, "height": 1e9, "scale": 1.5 }, { "w": "globe", "x": 1.0 }, { "w": "ship", "x": "no", "scale": null }] });
        assert_eq!(send("place", place).await, 200);
        let saved: Value = serde_json::from_slice(&std::fs::read(r.app.data_dir.join("ingame.json")).unwrap()).unwrap();
        assert_eq!(saved["items"], json!([{ "w": "ship", "query": "w=ship", "x": -9.0, "y": 50.5, "width": 460.0, "height": 4320.0, "scale": 1.5 }]));
        assert_eq!((saved["editing"].clone(), r.ingame()["editing"].clone()), (json!(false), json!(true)));
        send("add", json!({ "w": "ship", "query": "w=ship&box=0", "width": 400, "height": 100 })).await;
        assert_eq!(r.ingame()["items"][0], json!({ "w": "ship", "query": "w=ship&box=0", "x": -9.0, "y": 50.5, "width": 600.0, "height": 150.0, "scale": 1.5 }));
    }

    #[tokio::test]
    async fn trips_details_and_sharing() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let nav = async |a: &str, b: Value| -> (u16, Value) {
            let r = post(&c, format!("{base}/api/nav/{a}"), b).send().await.unwrap();
            (r.status().as_u16(), r.json().await.unwrap())
        };
        // The planet's name comes from the first telemetry frame.
        while r.app.hub.last_frame_value().is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let at = |y: i32| format!("Coordinates: x:295000.5 y:{y}.0 z:10.0");
        let mut ids = vec![];
        for (y, n) in [(0, "A"), (9_000, "B"), (4_000, "C")] {
            let (_, v) = nav("save", json!({ "text": at(y), "name": n })).await;
            ids.push(v["bookmarks"].as_array().unwrap().last().unwrap()["id"].as_u64().unwrap());
        }
        nav("trip_add", json!({ "ids": ids })).await;
        nav("fix", json!({ "text": at(-2_000) })).await;
        let (_, v) = nav("trip_start", json!({})).await;
        assert_eq!((v["trip"]["stops"].clone(), v["target"].as_u64()), (json!([ids[0], ids[2], ids[1]]), Some(ids[0])), "{v}");
        let (_, v) = nav("fix", json!({ "text": at(-50) })).await;
        assert!(v["message"].as_str().unwrap().starts_with("Arrived at A. Stop 2 of 3: C"), "{v}");
        // "Next waypoint" by voice follows the trip.
        let v: Value = post(&c, format!("{base}/api/nav/next"), json!({})).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["target"].as_u64(), Some(ids[1]));
        // Notes and screenshots: only names from the Gallery.
        assert_eq!(nav("details", json!({ "id": ids[0], "note": "By the ridge", "shot": "shots/../x.jpg" })).await.1["ok"], json!(false));
        let (_, v) = nav("details", json!({ "id": ids[0], "note": "By the ridge", "shot": "shots/x.jpg" })).await;
        assert_eq!((v["bookmarks"][0]["note"].as_str(), v["bookmarks"][0]["shot"].as_str()), (Some("By the ridge"), Some("shots/x.jpg")));
        // Sharing: the note and the game's own place names stay here.
        assert_eq!(nav("share", json!({ "id": ids[0], "name": "" })).await.0, 400);
        let (_, s) = nav("share", json!({ "id": ids[0], "name": "Ridge", "body": "Daymar" })).await;
        let link = s["link"].as_str().unwrap();
        assert!(link.starts_with("http://127.0.0.1:8642/trip/#spot=VD1-") && s["qr"].as_str().unwrap().contains("<svg"));
        let (_, got) = nav("shared", json!({ "code": link })).await;
        assert_eq!(got["spot"], json!({ "pos": { "x": 295000.5, "y": 0.0, "z": 10.0 }, "saved_ms": got["spot"]["saved_ms"], "kind": "place", "name": "Ridge", "body": "Daymar", "ore": "", "space": false, "by": "", "also": [] }));
        // A list: marks what is here already.
        let (_, f) = nav("list_write", json!({ "spots": [{ "id": ids[0], "name": "Ridge", "body": "Daymar" }, { "id": ids[1], "name": "B", "body": "" }] })).await;
        let (_, l) = nav("list_read", json!({ "text": f["file"] })).await;
        assert_eq!((l["spots"].as_array().unwrap().len(), l["spots"][0]["have"].as_str()), (2, Some("A")));
        let (_, m) = nav("list_import", json!({ "codes": [l["spots"][0]["code"]] })).await;
        assert_eq!(m["message"], json!("Saved 0 spots. 1 you already had."));
        // Looking saves nothing; another site can't look or save.
        assert_eq!(c.get(format!("{base}/api/nav")).send().await.unwrap().json::<Value>().await.unwrap()["bookmarks"].as_array().unwrap().len(), 3);
        assert_eq!(post(&c, format!("{base}/api/nav/import"), json!({ "code": link })).header("origin", "http://evil.example").send().await.unwrap().status(), 403);
        // Clearing the history needs saying so.
        assert_eq!(nav("forget_track", json!({})).await.1["ok"], json!(false));
        let h: Value = c.get(format!("{base}/api/nav/history")).send().await.unwrap().json().await.unwrap();
        assert_eq!(h["positions"], json!(5));
        r.stop().await;
    }

    #[tokio::test]
    async fn gallery_and_background() {
        use base64::Engine;
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let shots = std::env::temp_dir().join(format!("scdash-shots-{}-{}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&shots).unwrap();
        image::RgbImage::from_fn(1280, 720, |x, _| image::Rgb([(x % 256) as u8, 40, 90])).save(shots.join("ScreenShot-1.jpg")).unwrap();
        assert_eq!(post(&c, format!("{base}/api/gallery/folder"), json!({ "folder": "/no/such" })).send().await.unwrap().status(), 400);
        post(&c, format!("{base}/api/gallery/folder"), json!({ "folder": shots.display().to_string() })).send().await.unwrap();
        let v: Value = c.get(format!("{base}/api/gallery")).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["items"][0]["name"], "ScreenShot-1.jpg", "{v}");
        let t = c.get(format!("{base}/api/gallery/thumb/shots/ScreenShot-1.jpg")).send().await.unwrap();
        assert_eq!(t.headers()["content-type"], "image/jpeg");
        assert!(image::load_from_memory(&t.bytes().await.unwrap()).unwrap().width() <= crate::gallery::THUMB_W);
        assert_eq!(c.get(format!("{base}/api/gallery/file/shots/..%2Fx.jpg")).send().await.unwrap().status(), 404);
        // Save an edited copy (bigger than the usual 4 KB body limit).
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_fn(300, 300, |x, y| image::Rgb([x as u8, y as u8, (x ^ y) as u8])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let data = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner()));
        assert!(data.len() > 4096);
        let v: Value = post(&c, format!("{base}/api/gallery/save"), json!({ "name": "ScreenShot-1.jpg", "data": data })).send().await.unwrap().json().await.unwrap();
        let saved = v["name"].as_str().unwrap().to_owned();
        // Background from it, with dim and blur kept in range.
        let v: Value = post(&c, format!("{base}/api/gallery/background"), json!({ "src": "saved", "name": saved, "dim": 2.0, "blur": 5 })).send().await.unwrap().json().await.unwrap();
        assert_eq!((&v["background"]["dim"], &v["background"]["autoDim"]), (&json!(0.9), &json!(false)));
        let v: Value = post(&c, format!("{base}/api/gallery/background"), json!({ "autoDim": true })).send().await.unwrap().json().await.unwrap();
        assert_eq!((&v["background"]["dim"], &v["background"]["autoDim"]), (&json!(0.9), &json!(true)));
        // A background saved before 0.4.89 gets auto dim.
        assert!(serde_json::from_value::<crate::gallery::Background>(json!({ "src": "saved", "name": "a.png", "dim": 0.2, "blur": 2 })).unwrap().auto_dim);
        let b = c.get(format!("{base}/api/background")).send().await.unwrap();
        assert_eq!(b.headers()["content-type"], "image/png");
        // Game screenshots can't be deleted from here; saved ones can, and the background goes with it.
        assert_eq!(post(&c, format!("{base}/api/gallery/delete"), json!({ "name": "ScreenShot-1.jpg" })).send().await.unwrap().status(), 404);
        post(&c, format!("{base}/api/gallery/delete"), json!({ "name": saved })).send().await.unwrap();
        assert_eq!(c.get(format!("{base}/api/background")).send().await.unwrap().status(), 404);
        assert!(shots.join("ScreenShot-1.jpg").exists());
        r.stop().await;
        let _ = std::fs::remove_dir_all(&shots);
    }

    #[tokio::test]
    async fn did_you_mean_waits_for_a_new_pick() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let mut events = r.subscribe();
        let unsure = |top: Vec<(&str, f32)>| crate::VoiceAttempt { engine: "built-in".into(), heard: None, top: top.into_iter().map(|(p, s)| (p.to_owned(), Some(s))).collect(), had_speech: true, said: None };
        // Unsure: offers the two close commands (not the number word), sends nothing.
        r.voice_attempt(unsure(vec![("gear down", -3.8), ("one", -4.0), ("gear up", -4.3), ("lights", -6.5)])).await;
        assert!(r.choosing());
        let log: Value = c.get(format!("{base}/api/voice-log")).send().await.unwrap().json().await.unwrap();
        assert_eq!(log["log"][0]["result"], "suggested");
        assert_eq!(log["log"][0]["options"], json!(["gear down", "gear up"]));
        assert_eq!(log["log"][0]["top"][0]["score"], -3.8);
        assert_eq!(log["pending"], json!(["gear down", "gear up"]));
        let mut said = Vec::new();
        for _ in 0..200 {
            match tokio::time::timeout(Duration::from_millis(200), events.recv()).await {
                Ok(Ok(ev)) if ev.kind == "say" => { said.push(ev.data.to_string()); break; }
                Ok(_) => continue,
                Err(_) => break,
            }
        }
        assert!(said.iter().any(|s| s.contains("Did you mean gear down, or two, gear up") || s.contains("one, gear down, or two, gear up")), "{said:?}");
        // A new press saying "two" picks option 2, once.
        r.voice_attempt(crate::VoiceAttempt { engine: "built-in".into(), heard: Some("two".into()), ..Default::default() }).await;
        assert!(!r.choosing());
        let log: Value = c.get(format!("{base}/api/voice-log")).send().await.unwrap().json().await.unwrap();
        assert_eq!(log["log"][0]["pick"], 2);
        // Nothing left to pick: a number does nothing.
        r.voice_attempt(crate::VoiceAttempt { engine: "built-in".into(), heard: Some("one".into()), ..Default::default() }).await;
        assert!(!r.choosing());
        // Far from everything: just "didn't catch that".
        r.voice_attempt(unsure(vec![("lights", -7.0), ("eta", -7.2)])).await;
        assert!(!r.choosing());
        let log: Value = c.get(format!("{base}/api/voice-log")).send().await.unwrap().json().await.unwrap();
        assert_eq!(log["log"][0]["result"], "nothing");
        // Clicking an option needs the page's origin, and something to pick.
        r.voice_attempt(unsure(vec![("lights", -3.9), ("eta", -4.1)])).await;
        let bad = post(&c, format!("{base}/api/voice-log/pick"), json!({ "n": 1 })).send().await.unwrap();
        assert_eq!(bad.status(), 403);
        let ok = post(&c, format!("{base}/api/voice-log/pick"), json!({ "n": 1 })).header("origin", base.clone()).send().await.unwrap();
        assert!(ok.status().is_success());
        assert!(!r.choosing());
    }

    #[tokio::test]
    async fn always_on_top_is_saved_and_sent_to_the_window() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let v: Value = c.get(format!("{base}/api/window")).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["desktop"], false);
        assert!(!r.window_attach());
        // The microphone test: the desktop app records, and only for this app's own pages.
        let rec = |origin: &str| post(&c, format!("{base}/api/listen/record?seconds=99"), json!({})).header("origin", origin.to_owned()).send();
        assert_eq!(rec(&base).await.unwrap().status(), 503);
        r.set_recorder(Box::new(|s| Ok(vec![s, 0.5])));
        assert_eq!(rec("http://example.com").await.unwrap().status(), 403);
        assert_eq!(rec(&base).await.unwrap().bytes().await.unwrap()[..], [10f32.to_le_bytes(), 0.5f32.to_le_bytes()].concat());
        let mut events = r.subscribe();
        let bad = post(&c, format!("{base}/api/window"), json!({ "alwaysOnTop": true })).send().await.unwrap();
        assert_eq!(bad.status(), 403);
        let v: Value = post(&c, format!("{base}/api/window"), json!({ "alwaysOnTop": true })).header("origin", base.clone()).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["alwaysOnTop"], true);
        assert_eq!(v["desktop"], true);
        assert!(r.always_on_top());
        let mut saw = false;
        for _ in 0..200 {
            match tokio::time::timeout(std::time::Duration::from_secs(2), events.recv()).await {
                Ok(Ok(ev)) if ev.kind == "window" => { saw = true; break; }
                Ok(_) => continue,
                Err(_) => break,
            }
        }
        assert!(saw);
        r.set_always_on_top(false);
        assert!(!r.always_on_top());
    }

    #[tokio::test]
    async fn push_to_talk_status_and_listen_button() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let v: Value = c.get(format!("{base}/api/ptt")).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["key"], "F9");
        assert_eq!(v["desktop"], false);
        r.ptt_setup("keyboard watcher", None);
        let mut events = r.subscribe();
        r.ptt("pressed", "Push-to-talk key");
        let v: Value = c.get(format!("{base}/api/ptt")).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["desktop"], true);
        assert_eq!(v["state"], "pressed");
        assert!(v["lastPressMs"].as_i64().unwrap() > 0);
        // "Listen now" needs the page's own origin, and only passes the press on.
        let bad = c.post(format!("{base}/api/ptt/press")).send().await.unwrap();
        assert_eq!(bad.status(), 403);
        let ok = post(&c, format!("{base}/api/ptt/press"), json!({})).header("origin", base.clone()).send().await.unwrap();
        assert!(ok.status().is_success());
        let mut saw = false;
        for _ in 0..20 {
            match tokio::time::timeout(std::time::Duration::from_secs(2), events.recv()).await {
                Ok(Ok(ev)) if ev.kind == "ptt_press" => { saw = true; break; }
                Ok(_) => continue,
                Err(_) => break,
            }
        }
        assert!(saw);
        r.ptt("listening", "say one command");
        assert!(r.tray_lines()[0].starts_with("Listening"));
    }

    #[tokio::test]
    async fn dashboard_layout_profiles() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let v: Value = c.get(format!("{base}/api/layouts")).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["active"], "");
        let layout = json!({ "order": ["ship", "trip", "vitals"], "collapsed": ["trip"], "hidden": ["squad"], "wide": ["ship"], "sizes": { "ship": { "cols": 3, "h": 420 } }, "pos": { "ship": { "x": 5, "y": 37, "w": 13, "h": 44 } } });
        let v: Value = post(&c, format!("{base}/api/layouts/save"), json!({ "name": "Combat", "layout": layout })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["active"], "Combat");
        assert_eq!(v["profiles"]["Combat"]["order"][0], "ship");
        assert_eq!(v["profiles"]["Combat"]["sizes"]["ship"]["h"], 420);
        assert_eq!(v["profiles"]["Combat"]["pos"]["ship"]["x"], 5);
        let bad = post(&c, format!("{base}/api/layouts/save"), json!({ "name": "X", "layout": { "pos": { "ship": { "x": 20, "y": 0, "w": 8, "h": 10 } } } })).send().await.unwrap();
        assert_eq!(bad.status(), 400, "wider than the grid");
        let ctl = json!({ "name": "Combat", "layout": { "order": ["ship"], "controls": [{ "title": "My flight", "items": ["v_lights", "v_ifcs_toggle_esp"] }] } });
        let v: Value = post(&c, format!("{base}/api/layouts/save"), ctl).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["profiles"]["Combat"]["controls"][0]["items"][1], "v_ifcs_toggle_esp");
        let v: Value = post(&c, format!("{base}/api/layouts/save"), json!({ "name": "Combat", "layout": { "arrange": [{ "id": "ship", "size": "large" }, { "id": "squad", "size": "hidden" }] } })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["profiles"]["Combat"]["arrange"][0]["size"], "large");
        let bad = post(&c, format!("{base}/api/layouts/save"), json!({ "name": "X", "layout": { "arrange": [{ "id": "ship", "size": "huge" }] } })).send().await.unwrap();
        assert_eq!(bad.status(), 400);
        let bad = post(&c, format!("{base}/api/layouts/save"), json!({ "name": "X", "layout": { "controls": [{ "title": "x", "items": ["v_lights; rm"] }] } })).send().await.unwrap();
        assert_eq!(bad.status(), 400, "action ids are plain words");
        let bad = post(&c, format!("{base}/api/layouts/save"), json!({ "name": "X", "layout": { "controls": [{ "title": "a\nb", "items": [] }] } })).send().await.unwrap();
        assert_eq!(bad.status(), 400, "no control characters in group names");
        let bad = post(&c, format!("{base}/api/layouts/save"), json!({ "name": "X", "layout": { "sizes": { "ship": { "cols": 9, "h": 1 } } } })).send().await.unwrap();
        assert_eq!(bad.status(), 400);
        post(&c, format!("{base}/api/layouts/save"), json!({ "name": "Hauling", "layout": { "order": ["trip"] } })).send().await.unwrap();
        let v: Value = post(&c, format!("{base}/api/layouts/use"), json!({ "name": "Combat" })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["active"], "Combat");
        // Bad ids and names are refused; the active profile moves on when deleted.
        let bad = post(&c, format!("{base}/api/layouts/save"), json!({ "name": "X", "layout": { "order": ["<script>"] } })).send().await.unwrap();
        assert_eq!(bad.status(), 400);
        assert_eq!(post(&c, format!("{base}/api/layouts/save"), json!({ "name": " ", "layout": {} })).send().await.unwrap().status(), 400);
        let v: Value = post(&c, format!("{base}/api/layouts/delete"), json!({ "name": "Combat" })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["active"], "Hauling");
        assert!(v["profiles"].get("Combat").is_none());
        r.stop().await;
    }

    #[tokio::test]
    async fn remember_passphrase_only_where_it_can_be_encrypted() {
        let dir = std::env::temp_dir().join(format!("scdash-pass-{}-{}", std::process::id(), rand::random::<u32>()));
        let r = start(Options { mode: Mode::Live, port: 0, game: "127.0.0.1:9".into(), config_path: dir.join("config.json"), data_dir: dir.clone(), ..Default::default() }).await.unwrap();
        let base = format!("http://{}", r.addr);
        let c = reqwest::Client::new();
        let v: Value = c.get(format!("{base}/api/passphrase")).send().await.unwrap().json().await.unwrap();
        let can = crate::secret::available();
        assert_eq!(v["canRemember"], can);
        assert!(can || !cfg!(windows));
        assert_eq!(v["saved"], false);
        let resp = post(&c, format!("{base}/api/passphrase"), json!({ "passphrase": "abc-123", "remember": false })).send().await.unwrap();
        assert_eq!(resp.status(), 204);
        assert!(!dir.join("passphrase.bin").exists());
        let resp = post(&c, format!("{base}/api/passphrase"), json!({ "passphrase": "abc-123", "remember": true })).send().await.unwrap();
        if can {
            assert_eq!(resp.status(), 204);
            let kept = std::fs::read(dir.join("passphrase.bin")).unwrap();
            assert!(!kept.windows(7).any(|w| w == b"abc-123"));
            assert_eq!(crate::secret::load(&dir.join("passphrase.bin")).as_deref(), Some("abc-123"));
        } else {
            assert_eq!(resp.status(), 400);
            assert!(!dir.join("passphrase.bin").exists());
        }
        post(&c, format!("{base}/api/passphrase/forget"), json!({})).send().await.unwrap();
        assert!(!dir.join("passphrase.bin").exists());
        r.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn app_busy_reset(r: &Running) {
        r.app.update.lock().unwrap().busy = None;
    }

    #[test]
    fn overlay_theme_follows_the_app_until_picked() {
        let dir = std::env::temp_dir().join(format!("scdash-ovtheme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut t = OverlayTheme::load(&dir);
        assert_eq!(t.view()["theme"], "default");
        t.app = "amber".into();
        assert_eq!(t.view()["theme"], "amber");
        t.pick = "default".into();
        assert_eq!(t.view()["theme"], "default");
        assert_eq!(t.view()["light"], false);
        t.light = true;
        assert_eq!(t.view()["light"], true);
        std::fs::write(dir.join(OverlayTheme::FILE), serde_json::to_vec(&t).unwrap()).unwrap();
        assert_eq!(OverlayTheme::load(&dir), t);
        // Saved before Performance Mode existed.
        std::fs::write(dir.join(OverlayTheme::FILE), br#"{"app":"amber","pick":"app"}"#).unwrap();
        assert_eq!(OverlayTheme::load(&dir).view(), json!({ "app": "amber", "pick": "app", "theme": "amber", "light": false }));
        // A damaged or unknown setting falls back to following the original look.
        std::fs::write(dir.join(OverlayTheme::FILE), br#"{"app":"x","pick":"app"}"#).unwrap();
        assert_eq!(OverlayTheme::load(&dir).view()["theme"], "default");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn update_check_install_and_restart() {
        use std::io::Write;
        // A zip with a "new version" and a latest.json, served on this PC.
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("SC-Telemetry-Dashboard/app.exe", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"new build").unwrap();
            z.finish().unwrap();
        }
        let zip_bytes = buf.into_inner();
        let stub = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let sbase = format!("http://{}", stub.local_addr().unwrap());
        let manifest = crate::update::make_manifest(&zip_bytes, "99.0.0", &format!("{sbase}/pkg.zip"), "Faster ships");
        let mj = serde_json::to_string(&manifest).unwrap();
        let zb = zip_bytes.clone();
        let router = Router::new().route("/latest.json", get(move || async move { mj })).route("/pkg.zip", get(move || async move { zb }));
        tokio::spawn(async move { axum::serve(stub, router).await.unwrap() });

        let dir = std::env::temp_dir().join(format!("scdash-upd-srv-{}-{}", std::process::id(), rand::random::<u32>()));
        let install = dir.join("app");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("app.exe"), b"old build").unwrap();
        let r = start(Options { mode: Mode::Mock, port: 0, start_s: 25.0, config_path: dir.join("config.json"), data_dir: dir.clone(), install_dir: Some(install.clone()), ..Default::default() }).await.unwrap();
        let base = format!("http://{}", r.addr);
        let c = reqwest::Client::new();
        let mut events = r.subscribe();

        let v: Value = c.get(format!("{base}/api/update")).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["current"], crate::update::CURRENT);
        assert_eq!(v["state"]["available"], false);
        // Internet http addresses are refused; this PC is fine.
        assert_eq!(post(&c, format!("{base}/api/update/settings"), json!({ "url": "http://8.8.8.8/latest.json" })).send().await.unwrap().status(), 400);
        let v: Value = post(&c, format!("{base}/api/update/settings"), json!({ "url": format!("{sbase}/latest.json") })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["state"]["available"], true, "{v}");
        assert_eq!(v["state"]["latest"]["notes"], "Faster ships");
        assert!(r.tray_lines().iter().any(|l| l == "Update available: v99.0.0"));
        assert!(org::read_config(&dir.join("config.json")).update_url.ends_with("/latest.json"));
        // Install only the version that was shown.
        assert_eq!(post(&c, format!("{base}/api/update/install"), json!({ "version": "1.0.0" })).send().await.unwrap().status(), 409);
        let v: Value = post(&c, format!("{base}/api/update/install"), json!({ "version": "99.0.0" })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(std::fs::read(install.join("app.exe")).unwrap(), b"new build");
        assert_eq!(std::fs::read(install.join("app.exe.old")).unwrap(), b"old build");
        // A zip in the chosen folder is listed and can be installed.
        let dl = dir.join("dl");
        std::fs::create_dir_all(&dl).unwrap();
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("SC-Telemetry-Dashboard/app.exe", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"local build").unwrap();
            z.start_file("SC-Telemetry-Dashboard/version.txt", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"99.2.0").unwrap();
            z.finish().unwrap();
        }
        std::fs::write(dl.join("SC-Telemetry-Dashboard-windows-portable.zip"), buf.into_inner()).unwrap();
        assert_eq!(post(&c, format!("{base}/api/update/folder"), json!({ "folder": "/no/such/folder" })).send().await.unwrap().status(), 400);
        post(&c, format!("{base}/api/update/folder"), json!({ "folder": dl.display().to_string() })).send().await.unwrap();
        let v: Value = post(&c, format!("{base}/api/update/local"), json!({})).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["packages"][0]["version"], "99.2.0", "{v}");
        assert_eq!(post(&c, format!("{base}/api/update/local"), json!({ "name": "../x.zip", "version": "99.2.0" })).send().await.unwrap().status(), 409);
        let restart = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Ok(ev) = events.recv().await {
                    if ev.kind == "restart" {
                        break;
                    }
                }
            }
        })
        .await;
        assert!(restart.is_ok(), "no restart event");
        // (A real app restarts here; the test server keeps going.)
        app_busy_reset(&r);
        let v: Value = post(&c, format!("{base}/api/update/local"), json!({ "name": "SC-Telemetry-Dashboard-windows-portable.zip", "version": "99.2.0" })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(std::fs::read(install.join("app.exe")).unwrap(), b"local build");
        r.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn pages_stream_and_buttons() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
        assert_eq!(c.get(format!("{base}/")).send().await.unwrap().headers()["location"], "/dashboard/");
        let page = c.get(format!("{base}/engineering/")).send().await.unwrap();
        assert_eq!(page.status(), 200);
        assert!(page.headers()["content-type"].to_str().unwrap().starts_with("text/html"));
        assert_eq!(c.get(format!("{base}/../Cargo.toml")).send().await.unwrap().status(), 404);

        // The stream sends status, then frames.
        tokio::time::sleep(Duration::from_millis(300)).await;
        let mut s = c.get(format!("{base}/api/stream")).send().await.unwrap();
        let mut text = String::new();
        while !text.contains("event: frame") {
            text.push_str(&String::from_utf8_lossy(&s.chunk().await.unwrap().unwrap()));
        }
        assert!(text.starts_with("event: status"));

        let actions: Value = c.get(format!("{base}/api/actions")).send().await.unwrap().json().await.unwrap();
        assert!(actions["actions"].as_array().unwrap().len() > 30);

        // A press needs a JSON body from this page.
        let plain = c.post(format!("{base}/api/action")).body("action=v_lights").send().await.unwrap();
        assert_eq!(plain.status(), 403);
        let cross = post(&c, format!("{base}/api/action"), json!({ "action": "v_lights" })).header("origin", "http://evil.example").send().await.unwrap();
        assert_eq!(cross.status(), 403);
        let ok: Value = post(&c, format!("{base}/api/action"), json!({ "action": "v_lights" })).header("origin", base.clone()).send().await.unwrap().json().await.unwrap();
        assert_eq!(ok["status"], "ok");
        let bad: Value = post(&c, format!("{base}/api/action"), json!({ "action": "V LIGHTS;" })).send().await.unwrap().json().await.unwrap();
        assert_eq!(bad["status"], "error");
        // The passphrase is only for live mode.
        assert_eq!(post(&c, format!("{base}/api/passphrase"), json!({ "passphrase": "x" })).send().await.unwrap().status(), 409);
        r.stop().await;
    }

    #[tokio::test]
    async fn black_box_from_saving_to_video() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let get = |p: &str| {
            let u = format!("{base}/api/blackbox{p}");
            let c = c.clone();
            async move { c.get(u).send().await.unwrap() }
        };
        let act = |a: &str, b: Value| post(&c, format!("{base}/api/blackbox/{a}"), b).send();
        assert!(get("/example").await.json::<Value>().await.unwrap()["samples"].as_array().unwrap().len() > 300);
        // A video folder of our own, with a clip that ends just after the moment.
        let dir = std::env::temp_dir().join(format!("scdash-clips-{}", rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(act("settings", json!({ "folder": dir.display().to_string(), "recorder": "amd" })).await.unwrap().status().is_success());
        assert!(!act("settings", json!({ "recorder": "obs" })).await.unwrap().status().is_success());
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let id = act("save", json!({})).await.unwrap().json::<Value>().await.unwrap()["id"].as_str().unwrap().to_owned();
        std::fs::write(dir.join("Replay.mp4"), (0..100u8).collect::<Vec<_>>()).unwrap();
        let v: Value = get("").await.json().await.unwrap();
        assert_eq!((v["items"][0]["id"].as_str(), v["items"][0]["kind"].as_str(), v["settings"]["recorder"].as_str()), (Some(id.as_str()), Some("manual"), Some("amd")));
        assert!(!get(&format!("/item/{id}")).await.json::<Value>().await.unwrap()["samples"].as_array().unwrap().is_empty());
        let clips: Value = get(&format!("/clips/{id}")).await.json().await.unwrap();
        let clip = clips["recent"][0]["id"].as_str().unwrap().to_owned();
        assert!(act("link", json!({ "id": id, "clip": clip })).await.unwrap().status().is_success());
        assert_eq!(get(&format!("/clips/{id}")).await.json::<Value>().await.unwrap()["clip"]["name"], "Replay.mp4");
        let part = c.get(format!("{base}/api/blackbox/video/{clip}")).header("range", "bytes=10-19").send().await.unwrap();
        assert_eq!((part.status().as_u16(), part.headers()["content-range"].to_str().unwrap().to_owned()), (206, "bytes 10-19/100".to_owned()));
        assert_eq!(part.bytes().await.unwrap().to_vec(), (10..20u8).collect::<Vec<_>>());
        assert_eq!(get("/item/..%2F..%2Fconfig").await.status(), 404);
        // Saved with the recorder half a minute ago, then in the app: the replay gets that video.
        let clip = dir.join("Star Citizen_replay.mp4");
        std::fs::write(&clip, [0u8; 50]).unwrap();
        std::fs::File::options().write(true).open(&clip).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(30)).unwrap();
        std::fs::remove_file(dir.join("Replay.mp4")).unwrap();
        let v: Value = act("save", json!({})).await.unwrap().json().await.unwrap();
        assert_eq!(v["video"], "Star Citizen_replay.mp4");
        let own = v["id"].as_str().unwrap().to_owned();
        assert_eq!(get(&format!("/clips/{own}")).await.json::<Value>().await.unwrap()["clip"]["name"], "Star Citizen_replay.mp4");
        // Again: that minute is saved already.
        let v: Value = act("save", json!({})).await.unwrap().json().await.unwrap();
        assert_eq!((v["id"].as_str(), v["already"].as_bool()), (Some(own.as_str()), Some(true)));
        // With the shortcut set, the app presses it once and makes a new replay.
        assert!(!act("settings", json!({ "replayKey": "S" })).await.unwrap().status().is_success());
        assert!(act("settings", json!({ "replayKey": "Ctrl+Shift+S" })).await.unwrap().status().is_success());
        assert_eq!(r.replay_key(), "Ctrl+Shift+S");
        let pressed = Arc::new(std::sync::Mutex::new(vec![]));
        let p2 = pressed.clone();
        r.on_press_keys(Arc::new(move |k: &str| { p2.lock().unwrap().push(k.to_owned()); Ok(()) }));
        let v: Value = act("save", json!({})).await.unwrap().json().await.unwrap();
        assert_eq!((v["key"]["sent"].as_bool(), pressed.lock().unwrap().as_slice()), (Some(true), &["Ctrl+Shift+S".to_owned()][..]));
        let new = v["id"].as_str().unwrap().to_owned();
        assert_ne!(new, own);
        // The key watcher sees the app's own press: nothing is saved twice, and the key isn't pressed again.
        r.replay_key_pressed().await;
        assert_eq!((get("").await.json::<Value>().await.unwrap()["items"].as_array().unwrap().len(), pressed.lock().unwrap().len()), (3, 1));
        for x in [own, new] {
            assert!(act("delete", json!({ "id": x })).await.unwrap().status().is_success());
        }
        r.app.hub.blackbox.lock().unwrap().by_hand = None;
        // Pressed by the player: it saves, without pressing anything itself.
        assert!(act("delete", json!({ "id": id })).await.unwrap().status().is_success());
        r.replay_key_pressed().await;
        let v: Value = get("").await.json().await.unwrap();
        assert_eq!((v["items"].as_array().unwrap().len(), pressed.lock().unwrap().len()), (1, 1));
        assert_eq!(v["items"][0]["cause"], "You pressed your recorder's shortcut, Ctrl+Shift+S.");
        let id = v["items"][0]["id"].as_str().unwrap().to_owned();
        assert_eq!(get("/video/nothing").await.status(), 404);
        assert!(act("delete", json!({ "id": id })).await.unwrap().status().is_success());
        assert_eq!(get("").await.json::<Value>().await.unwrap()["items"], json!([]));
        assert!(c.get(format!("{base}/api/flight")).send().await.unwrap().json::<Value>().await.unwrap()["checks"].is_array());
        r.stop().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn spoken_questions_go_to_the_ai_and_never_press_anything() {
        let (r, _) = mock_server().await;
        // A stand-in for the local AI whose answer names a command.
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let answer = Arc::new(std::sync::Mutex::new("Gear down.".to_owned()));
        let a2 = answer.clone();
        tokio::spawn(async move {
            let ai = Router::new().route("/api/generate", axum::routing::post(move || async move { Json(json!({ "response": *a2.lock().unwrap() })) }));
            let _ = axum::serve(l, ai).await;
        });
        let said = |s: &str, heard: Option<&str>| crate::VoiceAttempt { engine: "built-in".into(), heard: heard.map(str::to_owned), had_speech: true, said: Some(s.into()), ..Default::default() };
        let mut events = r.subscribe();
        let mut wait = async |kind: &str, has: &str| {
            for _ in 0..400 {
                match tokio::time::timeout(Duration::from_secs(5), events.recv()).await {
                    Ok(Ok(ev)) if ev.kind == kind && ev.data.contains(has) => return ev.data.to_string(),
                    Err(_) => break,
                    _ => {}
                }
            }
            panic!("no {kind} with {has}");
        };
        tokio::time::sleep(Duration::from_millis(300)).await;
        // Switched off: the same words are only checked against the phrases.
        assert!(!r.talk());
        let lights = || r.app.hub.last_frame_value().unwrap().pointer("/vehicle/state/lights_enabled").cloned();
        let before = lights();
        r.voice_attempt(said("Should I put the lights on now?", None)).await;
        wait("say", "Did you mean lights on").await;
        assert_eq!(lights(), before, "offered, not pressed");
        r.voice_attempt(said("No.", Some("cancel"))).await;
        r.voice_attempt(said("What a lovely morning", None)).await;
        wait("say", "Didn't catch that").await;
        {
            let mut s = r.app.hub.settings.write().unwrap();
            s.ai_url = url;
            s.ai_talk = true;
        }
        assert!(r.talk());
        let gear = || r.app.hub.last_frame_value().unwrap().pointer("/vehicle/state/flight/state/gear").cloned();
        let before = gear();
        r.voice_attempt(said("Should I put the lights on now?", Some("lights on"))).await;
        wait("voice_log", "asked").await;
        wait("say", r#""kind":"ai""#).await;
        wait("ptt", "answered").await;
        assert_eq!(gear(), before, "an answer is never a command");
        // In other words: the AI may only name a command, and it is offered, not pressed.
        let before = lights();
        *answer.lock().unwrap() = json!({ "commands": ["lights on", "self destruct"] }).to_string();
        r.voice_attempt(said("It's far too dark out there.", None)).await;
        let log = wait("voice_log", "suggested").await;
        assert!(log.contains("lights on") && !log.contains("self destruct"), "{log}");
        wait("say", "say yes").await;
        assert_eq!(lights(), before, "nothing before the player's yes");
        r.voice_attempt(said("Yes.", Some("yes"))).await;
        wait("say", "Lights on").await;
        // Those words are remembered now.
        assert_eq!(crate::listen::match_said("It's far too dark out there!", false, &r.app.listen.learned()).as_deref(), Some("lights on"));
        r.app.listen.forget(None).unwrap();
        // Not to do something is never a command.
        r.voice_attempt(said("Don't lower the gear", None)).await;
        wait("say", r#""kind":"ai""#).await;
        // Commands still work.
        r.voice_attempt(said("Status report.", Some("status report"))).await;
        wait("say", "Hull").await;
        let log: Value = serde_json::from_str(&wait("voice_log", "Status report.").await).unwrap();
        assert!(log["reply"].as_str().unwrap().starts_with("Hull"), "{log}");
        // The words can be left out of the log.
        r.app.hub.settings.write().unwrap().voice_show = false;
        r.voice_attempt(said("Status report.", Some("status report"))).await;
        let log = wait("voice_log", "status report").await;
        assert!(!log.contains("Status report."), "{log}");
        r.stop().await;
    }

    #[tokio::test]
    async fn voice_commands_copilot_and_recap() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let mut events = r.subscribe();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let tray = r.tray_lines();
        assert_eq!(tray[0], "Demo data (mock)", "{tray:?}");
        assert!(tray.iter().any(|l| l.starts_with("Drake Cutlass Black: Hull")), "{tray:?}");
        assert!(tray.iter().any(|l| l.starts_with("Session ")), "{tray:?}");
        let v: Value = post(&c, format!("{base}/api/copilot/voice"), json!({ "text": "Copilot, lights on" })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["reply"], "Lights on.", "{v}");
        assert_eq!(v["action"], "v_lights");
        let v: Value = post(&c, format!("{base}/api/copilot/voice"), json!({ "text": "lights on" })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["reply"], "Lights already on.", "{v}");
        assert!(v["action"].is_null(), "no second press when the state is already there");
        let v: Value = post(&c, format!("{base}/api/copilot/voice"), json!({ "text": "status report" })).send().await.unwrap().json().await.unwrap();
        assert!(v["reply"].as_str().unwrap().starts_with("Hull"), "{v}");
        let v: Value = post(&c, format!("{base}/api/copilot/voice"), json!({ "text": "self destruct" })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["ok"], false);
        // Roleplay cards: off until switched on, then the card comes and nothing is spoken over it.
        let v: Value = post(&c, format!("{base}/api/copilot/voice"), json!({ "text": "report card" })).send().await.unwrap().json().await.unwrap();
        assert!(v["ok"] == false && v["reply"].as_str().unwrap().contains("Roleplay mode is off"), "{v}");
        r.app.hub.settings.write().unwrap().roleplay = crate::roleplay::Settings { on: true, callsign: "Talon two".into(), reports_to: "Talon lead".into(), ..Default::default() };
        let v: Value = post(&c, format!("{base}/api/copilot/voice"), json!({ "text": "report card" })).send().await.unwrap().json().await.unwrap();
        assert!(v["ok"] == true && v["action"].is_null(), "{v}");
        assert_eq!(post(&c, format!("{base}/api/roleplay"), json!({ "show": "another" })).send().await.unwrap().status(), 200);
        assert_eq!(post(&c, format!("{base}/api/roleplay"), json!({ "show": "missiles" })).send().await.unwrap().status(), 400);
        // The replies are spoken.
        let (mut said, mut cards) = (vec![], vec![]);
        while let Ok(ev) = events.try_recv() {
            if ev.kind == "say" {
                said.push(ev.data.to_string());
            } else if ev.kind == "roleplay" {
                cards.push(ev.data.to_string());
            }
        }
        assert!(said.iter().any(|s| s.contains("Lights on.")), "{said:?}");
        assert!(!said.iter().any(|s| s.contains("see the card")), "{said:?}");
        assert!(cards.len() >= 2 && cards.iter().any(|c| c.contains("Talon lead, Talon two. Hull ")), "{cards:?}");

        let info: Value = c.get(format!("{base}/api/copilot")).send().await.unwrap().json().await.unwrap();
        assert!(info["phrases"].as_array().unwrap().len() > 30);
        let mut settings = info["settings"].clone();
        settings["aiUrl"] = json!("https://api.openai.com");
        assert_eq!(post(&c, format!("{base}/api/copilot/settings"), settings.clone()).send().await.unwrap().status(), 400);
        settings["aiUrl"] = json!("http://192.168.1.50:11434");
        settings["alerts"]["contracts"] = json!(true);
        assert_eq!(post(&c, format!("{base}/api/copilot/settings"), settings).send().await.unwrap().status(), 200);
        assert!(r.settings().alerts.contracts);
        assert_eq!(r.settings().ai_url, "http://192.168.1.50:11434");

        let list: Value = c.get(format!("{base}/api/recap")).send().await.unwrap().json().await.unwrap();
        let id = list["current"].as_str().unwrap().to_owned();
        let s: Value = c.get(format!("{base}/api/recap/{id}")).send().await.unwrap().json().await.unwrap();
        assert_eq!(s["ships"][0], "Drake Cutlass Black");
        assert_eq!(post(&c, format!("{base}/api/recap/{id}/delete"), json!({})).send().await.unwrap().status(), 400);
        assert_eq!(c.get(format!("{base}/api/recap/..%2Fconfig")).send().await.unwrap().status(), 404);
        r.stop().await;
    }

    #[tokio::test]
    async fn squad_and_org_endpoints() {
        let (r, base) = mock_server().await;
        let c = reqwest::Client::new();
        let org: Value = c.get(format!("{base}/api/org")).send().await.unwrap().json().await.unwrap();
        assert_eq!(org["configured"], false);
        assert!(org["conditions"].as_array().unwrap().iter().any(|c| c == "Need medic"));
        let bad = post(&c, format!("{base}/api/org/webhook"), json!({ "url": "https://example.com/x" })).send().await.unwrap();
        assert_eq!(bad.status(), 400);
        let none = post(&c, format!("{base}/api/org/post"), json!({ "name": "A", "activity": "Mining" })).send().await.unwrap();
        assert_eq!(none.status(), 400);

        let v: Value = post(&c, format!("{base}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty", "port": 0, "listen": ["127.0.0.1"], "ask": false })).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["role"], "host");
        assert_eq!(v["code"].as_str().unwrap().len(), 8);
        let v: Value = post(&c, format!("{base}/api/squad/status"), json!({ "activity": "Salvage", "condition": "OK", "meetAt": "Port Olisar" }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(v["members"][0]["activity"], "Salvage");
        assert_eq!(v["members"][0]["meetAt"], "Port Olisar");
        let again = post(&c, format!("{base}/api/squad/host"), json!({ "name": "Wing", "handle": "Hosty" })).send().await.unwrap();
        assert_eq!(again.status(), 400);
        let v: Value = post(&c, format!("{base}/api/squad/leave"), json!({})).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["role"], "none");
        r.stop().await;
    }
}
