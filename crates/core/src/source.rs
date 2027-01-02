//! Where frames come from: the live game (official SDK client), the scripted mock journey, or a
//! replay of a recording. Every source publishes JSON frames and status to the [`Hub`].

use std::{
    collections::HashMap,
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};

use sc_telemetry_client::{
    list_triggerable_actions, stream, trigger_game_action, ClientError, ConnectionStatus, GameTask, Link, Passphrase,
};
use serde_json::{json, Value};
use tokio::{sync::broadcast, task::JoinHandle};

use crate::{json::frame_to_json, mock};

/// One message for the browser: an SSE event name and its JSON text.
#[derive(Clone, Debug)]
pub struct Event {
    pub kind: &'static str,
    pub data: Arc<str>,
}

/// Fans frames and status out to every open page, and keeps the newest of each for new pages.
pub struct Hub {
    tx: broadcast::Sender<Event>,
    alerts: Mutex<crate::copilot::Alerts>,
    pub settings: RwLock<crate::copilot::CopilotSettings>,
    pub recap: Mutex<crate::recap::Recorder>,
    pub blackbox: Mutex<crate::blackbox::Recorder>,
    pub shiplog: Mutex<crate::shiplog::Log>,
    watch: Mutex<crate::flightcheck::Watch>,
    /// Kills the player calls out (kills.rs).
    pub kills: Mutex<crate::kills::Kills>,
    started: Instant,
    last_frame: RwLock<Option<Arc<str>>>,
    status: RwLock<Value>,
    mode: &'static str,
    recorder: Option<Mutex<Recorder>>,
    /// Set by the desktop app while it speaks copilot lines aloud: pages then wait for the
    /// "speech" event (sent when the sound really starts) before showing and animating a line.
    pub voiced: std::sync::atomic::AtomicBool,
    say_seq: std::sync::atomic::AtomicU64,
}

impl Hub {
    pub fn new(mode: &'static str, record: Option<PathBuf>, settings: crate::copilot::CopilotSettings, sessions: Option<PathBuf>) -> Result<Arc<Self>, String> {
        let recorder = match record {
            Some(p) => Some(Mutex::new(Recorder::open(p)?)),
            None => None,
        };
        let (tx, _) = broadcast::channel(256);
        // Next to the sessions folder. Playing back a recording adds nothing to the player's own logs.
        let beside = |name: &str| sessions.as_ref().and_then(|s| s.parent()).filter(|_| mode != "replay").map(|d| d.join(name));
        let blackbox = Mutex::new(crate::blackbox::Recorder::new(beside("blackbox"), mode != "live"));
        // The demo's invented money and flights never mix with the real ones.
        let shiplog = Mutex::new(crate::shiplog::Log::new(beside(if mode == "live" { "shiplog.json" } else { "shiplog-demo.json" })));
        let kills = Mutex::new(crate::kills::Kills::load(beside(if mode == "live" { "kills.json" } else { "kills-demo.json" })));
        Ok(Arc::new(Self {
            tx,
            alerts: Mutex::new(Default::default()),
            settings: RwLock::new(settings),
            recap: Mutex::new(crate::recap::Recorder::new(sessions)),
            blackbox,
            shiplog,
            watch: Mutex::new(Default::default()),
            kills,
            started: Instant::now(),
            last_frame: RwLock::new(None), status: RwLock::new(json!({ "state": "starting", "message": "", "mode": mode })), mode, recorder, voiced: Default::default(), say_seq: Default::default() }))
    }

    pub fn frame(&self, frame: &Value) {
        if let Some(r) = &self.recorder {
            r.lock().unwrap().write(frame);
        }
        let text: Arc<str> = Arc::from(frame.to_string());
        *self.last_frame.write().unwrap() = Some(text.clone());
        let _ = self.tx.send(Event { kind: "frame", data: text });
        // Spoken alerts: they only speak, they never press anything.
        let alerts = self.settings.read().unwrap().alerts.clone();
        let contract = self.kills.lock().unwrap().absorb(frame);
        if contract {
            self.kills_changed();
        }
        let lines = self.alerts.lock().unwrap().absorb(frame, &alerts, Instant::now());
        for line in lines {
            self.say(&line, "alert");
        }
        self.recap.lock().unwrap().absorb(frame, Instant::now());
        self.blackbox.lock().unwrap().absorb(frame, self.clock(), now_ms());
        self.shiplog.lock().unwrap().absorb(frame, now_ms());
        let (lines, view) = self.watch.lock().unwrap().absorb(frame, &alerts, self.clock());
        for line in lines {
            self.say(&line, "alert");
        }
        if let Some(v) = view {
            self.send("flight", &v);
        }
    }

    /// Tells the pages about the count of kills.
    pub fn kills_changed(&self) {
        let v = self.kills.lock().unwrap().view(self.settings.read().unwrap().voice_show);
        self.send("kills", &v);
    }

    /// One more kill, from the player's words or the button: in the numbers of this session and on the replay.
    /// False: the game's own count of it was cheered just now.
    pub fn killed(&self, row: u32) -> bool {
        if let Some(s) = self.recap.lock().unwrap().current.as_mut() {
            s.called_kills += 1;
        }
        self.kills.lock().unwrap().note(now_ms(), row);
        self.blackbox.lock().unwrap().kill(self.clock(), row);
        self.kills_changed();
        self.alerts.lock().unwrap().kill_called(Instant::now())
    }

    /// Milliseconds since the app started: never jumps when the PC's clock is set.
    pub fn clock(&self) -> i64 {
        self.started.elapsed().as_millis() as i64
    }

    /// Pre-flight check, G-force and lag as the pages show them.
    pub fn flight_view(&self) -> Value {
        self.watch.lock().unwrap().view()
    }

    /// Deaths from the SDK's life-event counter, which also counts those in skipped frames.
    fn deaths(&self, times: u32) {
        self.recap.lock().unwrap().add_deaths(times);
        self.shiplog.lock().unwrap().died(times, now_ms());
        if times > 0 {
            self.kills.lock().unwrap().died();
            self.kills_changed();
            self.send("died", &json!(times));
            self.blackbox.lock().unwrap().trigger(crate::blackbox::Kind::Dead, self.clock(), now_ms());
        }
    }

    /// Something for the copilot to say: speech in the desktop app and pages that opted in, and the overlay.
    pub fn say(&self, text: &str, kind: &str) {
        println!("[copilot] {text}");
        use std::sync::atomic::Ordering;
        let id = self.say_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let v = json!({ "id": id, "text": text, "kind": kind, "at": now_ms(), "voiced": self.voiced.load(Ordering::Relaxed) });
        let _ = self.tx.send(Event { kind: "say", data: Arc::from(v.to_string()) });
    }

    /// Something about the squad for this player alone. The station says it (radio/news.rs), never the copilot.
    pub fn squad(&self, text: &str) {
        println!("[radio] {text}");
        self.send("squad_say", &json!({ "text": text, "at": now_ms() }));
    }

    pub fn send(&self, kind: &'static str, data: &Value) {
        let _ = self.tx.send(Event { kind, data: Arc::from(data.to_string()) });
    }

    pub fn last_frame_value(&self) -> Option<Value> {
        self.last_frame().and_then(|t| serde_json::from_str(&t).ok())
    }

    pub fn set_status(&self, state: &str, message: impl Into<String>) {
        let message = message.into();
        let v = json!({ "state": state, "message": message, "mode": self.mode });
        let changed = *self.status.read().unwrap() != v;
        if !changed {
            return;
        }
        println!("[{state}] {message}");
        *self.status.write().unwrap() = v.clone();
        // The game is gone: its last frame says nothing about now (pages opened later would show it).
        if matches!(state, "retrying" | "need_passphrase") {
            *self.last_frame.write().unwrap() = None;
        }
        let _ = self.tx.send(Event { kind: "status", data: Arc::from(v.to_string()) });
    }

    pub fn status(&self) -> Value {
        self.status.read().unwrap().clone()
    }

    pub fn last_frame(&self) -> Option<Arc<str>> {
        self.last_frame.read().unwrap().clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.tx.subscribe()
    }
}

/// Appends `{t, frame}` JSON lines, readable by `--replay`.
pub struct Recorder {
    out: std::io::BufWriter<std::fs::File>,
    t0: Instant,
    last_flush: Instant,
}

impl Recorder {
    fn open(path: PathBuf) -> Result<Self, String> {
        let f = std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| format!("Can't write {}: {e}", path.display()))?;
        Ok(Self { out: std::io::BufWriter::new(f), t0: Instant::now(), last_flush: Instant::now() })
    }

    fn write(&mut self, frame: &Value) {
        let line = json!({ "t": self.t0.elapsed().as_millis() as u64, "frame": frame });
        let _ = writeln!(self.out, "{line}");
        if self.last_flush.elapsed() > Duration::from_secs(1) {
            let _ = self.out.flush();
            self.last_flush = Instant::now();
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.out.flush();
    }
}

/// The result of one press, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ActionResult {
    pub status: String,
    pub message: String,
}

impl ActionResult {
    fn new(status: &str, message: impl Into<String>) -> Self {
        Self { status: status.into(), message: message.into() }
    }
}

pub enum Source {
    Live(LiveSource),
    Mock(MockSource),
    Replay(ReplaySource),
}

impl Source {
    pub fn mode(&self) -> &'static str {
        match self {
            Source::Live(_) => "live",
            Source::Mock(_) => "mock",
            Source::Replay(_) => "replay",
        }
    }

    pub async fn list_actions(&self) -> Result<Vec<Value>, String> {
        match self {
            Source::Live(s) => s.list_actions().await,
            Source::Mock(_) => Ok(mock::ACTIONS.iter().map(|(a, c)| json!({ "action_name": a, "category": c, "holdable": false })).collect()),
            Source::Replay(_) => Ok(vec![]),
        }
    }

    /// One press of a game action. Only ever called from a button the player pressed.
    pub async fn trigger(&self, action: &str) -> ActionResult {
        match self {
            Source::Live(s) => s.trigger(action).await,
            Source::Mock(s) => s.trigger(action),
            Source::Replay(_) => ActionResult::new("failed", "Replays can't trigger game actions"),
        }
    }

    pub fn stop(&self) {
        match self {
            Source::Live(s) => s.stop(),
            Source::Mock(s) => s.task.abort(),
            Source::Replay(s) => s.task.abort(),
        }
    }
}

// ---------------------------------------------------------------- live game

struct LiveTask {
    game: GameTask,
    forward: JoinHandle<()>,
    channel: tokio::sync::watch::Receiver<Option<Link>>,
}

/// The live game, through the official SDK client. The passphrase is kept in memory only.
pub struct LiveSource {
    addr: String,
    hub: Arc<Hub>,
    task: Mutex<Option<LiveTask>>,
}

impl LiveSource {
    pub fn start(addr: String, passphrase: Option<String>, hub: Arc<Hub>) -> Self {
        let s = Self { addr, hub, task: Mutex::new(None) };
        match passphrase.as_deref().map(Passphrase::parse) {
            Some(Ok(Some(p))) => s.spawn(p, false),
            _ => s.hub.set_status("need_passphrase", "Paste the Game Telemetry Passphrase from the game's options."),
        }
        s
    }

    /// Uses a new passphrase: stops the old connection and dials again.
    pub fn set_passphrase(&self, pasted: &str) -> Result<(), String> {
        let p = Passphrase::parse(pasted).map_err(|e| e.to_string())?.ok_or("Paste the passphrase first.")?;
        self.spawn(p, true);
        Ok(())
    }

    fn spawn(&self, passphrase: Passphrase, after_rejection: bool) {
        let mut slot = self.task.lock().unwrap();
        if let Some(old) = slot.take() {
            old.game.abort();
            old.forward.abort();
        }
        let (senders, rx) = stream::channels();
        let game = stream::spawn(
            stream::Dial { addr: self.addr.clone(), passphrase: Some(passphrase), after_rejection, fast_until: Some(tokio::time::Instant::now() + Duration::from_secs(60)) },
            senders,
        );
        let channel = rx.channel.clone();
        let forward = tokio::spawn(forward(rx, self.hub.clone(), self.addr.clone()));
        *slot = Some(LiveTask { game, forward, channel });
    }

    fn link(&self) -> Option<Link> {
        self.task.lock().unwrap().as_ref().and_then(|t| t.channel.borrow().clone())
    }

    async fn list_actions(&self) -> Result<Vec<Value>, String> {
        let link = self.link().ok_or("Not connected to the game.")?;
        let actions = list_triggerable_actions(&link).await.map_err(describe)?;
        Ok(actions.into_iter().map(|a| json!({ "action_name": a.action_name, "category": a.category, "holdable": a.holdable })).collect())
    }

    async fn trigger(&self, action: &str) -> ActionResult {
        let Some(link) = self.link() else { return ActionResult::new("error", "Not connected to the game.") };
        match trigger_game_action(&link, action, None).await {
            Ok(st) => {
                let name = st.as_str_name().trim_start_matches("TRIGGER_GAME_ACTION_STATUS_").to_ascii_lowercase();
                ActionResult::new(&name, "")
            }
            Err(e) => ActionResult::new("error", describe(e)),
        }
    }

    fn stop(&self) {
        if let Some(t) = self.task.lock().unwrap().take() {
            t.game.abort();
            t.forward.abort();
        }
    }
}

fn describe(e: ClientError) -> String {
    match e {
        ClientError::Rpc(s) => s.message().to_owned(),
        other => other.to_string(),
    }
}

/// Copies the SDK's watch channels to the hub: each new frame as JSON, and the connection status.
async fn forward(mut rx: stream::Receivers, hub: Arc<Hub>, addr: String) {
    let mut connected_once = false;
    // Deaths: a frame's events are lost if a newer frame replaces it before we read it, so
    // deaths come from the SDK's life-event counter, which counts every one.
    let mut life_seq = rx.life.borrow_and_update().seq;
    hub.deaths(0);
    loop {
        let status = rx.status.borrow_and_update().clone();
        match status {
            ConnectionStatus::Connected => {
                connected_once = true;
                hub.set_status("live", format!("Streaming from {addr}"));
            }
            ConnectionStatus::Connecting => hub.set_status("connecting", format!("Connecting to {addr}")),
            ConnectionStatus::Unauthenticated => hub.set_status("need_passphrase", "The game rejected the passphrase. Copy it again from the game's options."),
            ConnectionStatus::Disconnected { last_error } => {
                let why = if connected_once { "Lost the game connection".to_owned() } else { "Game not reachable (is Star Citizen running with Game Telemetry on?)".to_owned() };
                let detail = last_error.map(|e| format!(" ({e})")).unwrap_or_default();
                hub.set_status("retrying", format!("{why}{detail}. Retrying."));
            }
            ConnectionStatus::Stale => {}
        }
        tokio::select! {
            r = rx.frames.changed() => {
                if r.is_err() { return; }
                let frame = rx.frames.borrow_and_update().clone();
                if let Some(f) = frame {
                    hub.frame(&frame_to_json(&f));
                }
            }
            r = rx.status.changed() => {
                if r.is_err() { return; }
            }
            r = rx.life.changed() => {
                if r.is_err() { return; }
                let life = *rx.life.borrow_and_update();
                let n = deaths_between(life_seq, &life);
                life_seq = life.seq;
                hub.deaths(n);
            }
        }
    }
}

/// Deaths among the life events since `prev_seq`. The counter mixes deaths with spawns and
/// respawns and keeps only the newest kind, so it assumes they alternate (die, respawn, die...).
fn deaths_between(prev_seq: u64, life: &stream::LifeEvents) -> u32 {
    let delta = life.seq.wrapping_sub(prev_seq).min(1000) as u32;
    if delta == 0 {
        return 0;
    }
    match life.last {
        Some(stream::LifeEvent::Died) => delta.div_ceil(2),
        _ => delta / 2,
    }
}

#[cfg(test)]
mod life_tests {
    use super::*;
    fn l(seq: u64, died: bool) -> stream::LifeEvents {
        stream::LifeEvents { seq, last: Some(if died { stream::LifeEvent::Died } else { stream::LifeEvent::Revived }) }
    }
    #[test]
    fn deaths_from_life_counter() {
        assert_eq!(deaths_between(0, &l(1, false)), 0); // spawned in
        assert_eq!(deaths_between(1, &l(2, true)), 1); // died
        assert_eq!(deaths_between(2, &l(3, false)), 0); // respawned
        assert_eq!(deaths_between(3, &l(5, false)), 1); // died and respawned between reads
        assert_eq!(deaths_between(5, &l(8, true)), 2); // died, respawned, died
        assert_eq!(deaths_between(8, &l(8, true)), 0);
    }
}

// ---------------------------------------------------------------- mock journey

#[derive(Default)]
struct MockState {
    ship: mock::MockShip,
    last_frame: Option<Value>,
    last_press: HashMap<String, Instant>,
}

pub struct MockSource {
    state: Arc<Mutex<MockState>>,
    task: JoinHandle<()>,
}

impl MockSource {
    pub fn start(hub: Arc<Hub>, speed: f64, start_s: f64) -> Self {
        let state = Arc::new(Mutex::new(MockState::default()));
        let journey = mock::Journey::new();
        hub.set_status("mock", format!("Mock journey ({}s loop, x{speed})", (journey.duration_ms / 1000.0).round()));
        let task = tokio::spawn({
            let state = state.clone();
            async move {
                let started = now_ms();
                let mut sim = (start_s * 1000.0).rem_euclid(journey.duration_ms);
                let mut seq: u64 = 1;
                let mut tick = tokio::time::interval(Duration::from_millis(50));
                loop {
                    tick.tick().await;
                    sim = (sim + 50.0 * speed) % journey.duration_ms;
                    let mut frame = {
                        let st = state.lock().unwrap();
                        journey.frame_at(sim, now_ms(), &st.ship)
                    };
                    frame["header"] = json!({ "sequence": seq, "game_time_unix_ms": started + sim as i64 });
                    seq += 1;
                    state.lock().unwrap().last_frame = Some(frame.clone());
                    hub.frame(&frame);
                }
            }
        });
        Self { state, task }
    }

    fn trigger(&self, action: &str) -> ActionResult {
        let mut st = self.state.lock().unwrap();
        if !mock::ACTIONS.iter().any(|(a, _)| *a == action) {
            return ActionResult::new("unknown_action", "");
        }
        if !action.starts_with("emote_") && st.last_frame.as_ref().and_then(|f| f.get("vehicle")).is_none() {
            return ActionResult::new("filtered", "Not in a vehicle");
        }
        if st.last_press.get(action).is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
            return ActionResult::new("rate_limited", "");
        }
        st.last_press.insert(action.to_owned(), Instant::now());
        let current = st.last_frame.clone();
        st.ship.press(action, current.as_ref());
        ActionResult::new("ok", "")
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

// ---------------------------------------------------------------- replay

/// Reads a recording: JSON lines from `--record` (`{t, frame}` per line, or bare frames), or an SDK
/// capture file (length-delimited frames with no timestamps: 50 ms apart).
pub fn read_recording(bytes: &[u8]) -> Result<Vec<(u64, Value)>, String> {
    let looks_json = matches!(bytes.first(), Some(b'{' | b'['));
    if looks_json {
        let text = std::str::from_utf8(bytes).map_err(|_| "The recording isn't UTF-8 text.".to_owned())?;
        let mut out = Vec::new();
        for (i, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
            let rec: Value = serde_json::from_str(line).map_err(|e| format!("Line {}: {e}", i + 1))?;
            match rec.get("frame") {
                Some(f) => out.push((rec.get("t").and_then(Value::as_u64).unwrap_or(i as u64 * 50), f.clone())),
                None => out.push((i as u64 * 50, rec)),
            }
        }
        return Ok(out);
    }
    Ok(crate::json::read_capture(bytes)?.into_iter().enumerate().map(|(i, f)| (i as u64 * 50, f)).collect())
}

pub struct ReplaySource {
    task: JoinHandle<()>,
}

impl ReplaySource {
    pub fn start(file: PathBuf, hub: Arc<Hub>, speed: f64, looping: bool) -> Self {
        let task = tokio::spawn(async move {
            let records = match std::fs::read(&file).map_err(|e| e.to_string()).and_then(|b| read_recording(&b)) {
                Ok(r) if !r.is_empty() => r,
                Ok(_) => return hub.set_status("error", format!("No frames in {}", file.display())),
                Err(e) => return hub.set_status("error", format!("Can't read {}: {e}", file.display())),
            };
            hub.set_status("replay", format!("Replaying {} frames from {} (x{speed}{})", records.len(), file.display(), if looping { ", looping" } else { "" }));
            let t0 = records[0].0;
            loop {
                let base = Instant::now();
                for (t, frame) in &records {
                    let due = Duration::from_secs_f64((t.saturating_sub(t0)) as f64 / 1000.0 / speed.max(0.01));
                    if let Some(wait) = due.checked_sub(base.elapsed()) {
                        tokio::time::sleep(wait).await;
                    }
                    hub.frame(frame);
                }
                if !looping {
                    hub.set_status("ended", "Replay finished.");
                    return;
                }
            }
        });
        Self { task }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recordings_in_both_json_shapes_are_read() {
        let r = read_recording(b"{\"t\":0,\"frame\":{\"game\":{}}}\n{\"t\":70,\"frame\":{\"game\":{}}}\n").unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].0, 70);
        let r = read_recording(b"{\"game\":{}}\n\n{\"game\":{}}\n").unwrap();
        assert_eq!(r[1].0, 50);
    }

    #[test]
    fn capture_files_are_read() {
        let j = mock::Journey::new();
        let ship = mock::MockShip::default();
        let mut buf = Vec::new();
        for ms in [0.0, 1000.0, 2000.0] {
            let bytes = crate::json::json_to_frame_bytes(&j.frame_at(ms, 0, &ship)).unwrap();
            prost::encoding::encode_varint(bytes.len() as u64, &mut buf);
            buf.extend_from_slice(&bytes);
        }
        let r = read_recording(&buf).unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!(r[2].0, 100);
        assert!(r[0].1.get("actor").is_some());
    }

    #[tokio::test]
    async fn mock_presses_follow_the_rules() {
        let hub = Hub::new("mock", None, Default::default(), None).unwrap();
        let m = MockSource::start(hub.clone(), 1.0, 25.0); // 25 s in: seated in the ship
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(m.trigger("v_self_destruct").status, "unknown_action");
        assert_eq!(m.trigger("v_lights").status, "ok");
        assert_eq!(m.trigger("v_lights").status, "rate_limited");
        m.task.abort();
        assert!(hub.last_frame().is_some());
    }
}
