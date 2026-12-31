//! Squad session: one player hosts, others join, and everyone sees each other's TYPED status.
//! Only what a player types or picks (handle, activity, condition, note, looking for, meet at) is
//! ever sent, and the picture they chose for the radio, if they share it. Telemetry never leaves the player's PC (SDK licence §5), so nothing here reads it.
//!
//! The host runs a separate HTTP server (default port 8643) that serves only the squad endpoints.
//! The dashboard itself, telemetry and game controls stay on the local-only port.

use crate::hostcost::{self, Job};
use std::{
    collections::{HashMap, VecDeque},
    net::IpAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rand::Rng;
use sha2::{Digest, Sha256};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::{sync::oneshot, task::JoinHandle};

use crate::{
    org::{clip, Status, StatusInput},
    portraits,
    radio::{Look, Sent},
};

pub mod guard;
pub mod relay;
use guard::{Door, Doors, Entry, Pace, Peer};

/// Told when somebody new waits to be let in.
pub type OnKnock = Arc<dyn Fn(String) + Send + Sync>;
/// How a waiting player's answer looks (also to older versions, which show the text).
pub const WAITING: &str = "Waiting for the host to let you in. If nothing happens, press Join again.";

/// What the host does with a squadmate's radio call (server/radio.rs).
pub type OnRadio = Arc<dyn Fn(String, Sent) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>> + Send + Sync>;

/// The same for their own voice (one channel at radiofx::TALK_RATE).
pub type OnTalk = Arc<dyn Fn(String, Sent, Vec<f32>) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>> + Send + Sync>;
/// A message in a squadmate's voice (clip.rs) for everybody in the session: their id, handle, and what goes with it.
pub type OnVoice = Arc<dyn Fn(String, String, Sent, Vec<u8>) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>> + Send + Sync>;
/// A piece of a squadmate's voice (live.rs) in a private call. False: they are in none.
pub type OnLive = Arc<dyn Fn(&str, Vec<u8>) -> bool + Send + Sync>;
/// What the host does when a squadmate (their id and handle) asks for support, answers such a call, or looks at them (hail.rs).
pub type OnHail = Arc<dyn Fn(String, String, Value) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + Send>> + Send + Sync>;
/// The longest own-voice call, and what goes with it.
const TALK_MAX: usize = crate::radiofx::TALK_LONGEST_S * crate::radiofx::TALK_RATE as usize * 2 + 4096;

pub const SQUAD_PORT: u16 = 8643;
const MAX_MEMBERS: usize = 32;
/// They ask every three seconds, so after a minute without a word they show as away.
const AWAY: Duration = Duration::from_secs(60);
/// And after this long they are out. They can join again.
const GONE: Duration = Duration::from_secs(15 * 60);
/// An entry with the same name that is silent for this long is the same player's old one, for versions that don't say
/// which PC they are.
const SILENT: Duration = Duration::from_secs(20);
const STATUS_GAP: Duration = Duration::from_secs(2);
const RADIO_GAP: Duration = Duration::from_secs(2);
/// Between two messages in somebody's voice.
const VOICE_GAP: Duration = Duration::from_millis(1_500);
/// Pieces of a private call that wait for somebody whose line is slow.
const PIECES: usize = 25;
/// Voices in one answer, and how old they may be.
const VOICES: usize = 600_000;
const LATE: Duration = Duration::from_secs(20);
/// The longest line in front of a voice.
const HEAD: usize = 4096;
/// How long the host holds a squadmate's question for who speaks next.
const HOLD: Duration = Duration::from_secs(20);
/// Speakers remembered for squadmates whose next question is on its way.
const HEARD: usize = 16;
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn random_hex(bytes: usize) -> String {
    let mut rng = rand::rng();
    (0..bytes).map(|_| format!("{:02x}", rng.random::<u8>())).collect()
}

/// This PC's own secret, made once. It never leaves the PC.
pub fn pc_secret(dir: &std::path::Path) -> String {
    let file = dir.join("squad-pc");
    if let Some(s) = std::fs::read_to_string(&file).ok().filter(|s| s.len() == 64) {
        return s;
    }
    let s = random_hex(32);
    let _ = std::fs::write(&file, &s);
    s
}

pub fn new_code() -> String {
    let mut rng = rand::rng();
    (0..8).map(|_| CODE_ALPHABET[rng.random_range(0..CODE_ALPHABET.len())] as char).collect()
}

struct Member {
    id: String,
    /// Which PC this is, known only here: a hash that is different in every session. Empty from versions before 0.4.250.
    pc: String,
    handle: String,
    is_host: bool,
    status: Status,
    updated_at: i64,
    last_seen: Instant,
    last_post: Option<Instant>,
    last_call: Option<Instant>,
    look: Option<Look>,
    last_look: Option<Instant>,
    last_voice: Option<Instant>,
    /// What they want to hear in VerseLink itself.
    wants: Wants,
}

/// Which voices a squadmate's VerseLink plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Wants {
    #[default]
    Nothing,
    /// What is said in VerseLink.
    App,
    /// Also what the host's bot says on Discord, because they aren't in the channel.
    All,
}

impl Wants {
    fn of(n: u8) -> Self {
        match n {
            0 => Self::Nothing,
            1 => Self::App,
            _ => Self::All,
        }
    }
}

/// A member as others see it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicMember {
    pub id: String,
    pub handle: String,
    pub is_host: bool,
    #[serde(flatten)]
    pub status: Status,
    pub updated_at: i64,
    pub away: bool,
    /// Their picture on the radio, as far as they share it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SquadState {
    pub name: String,
    pub version: u64,
    pub members: Vec<PublicMember>,
    /// The host's Discord bot takes the squad's radio calls now.
    #[serde(default)]
    pub radio: bool,
    /// The bot also answers calls that a squadmate said over their own microphone.
    #[serde(default)]
    pub station: bool,
    /// The host passes on voices to be heard in VerseLink itself.
    #[serde(default)]
    pub voice: bool,
    /// The host's station understands what is said to it in VerseLink, and answers there.
    #[serde(default)]
    pub hears: bool,
}

struct HostInner {
    hears: bool,
    radio: bool,
    station: bool,
    on_radio: Option<OnRadio>,
    on_talk: Option<OnTalk>,
    on_hail: Option<OnHail>,
    on_voice: Option<OnVoice>,
    on_live: Option<OnLive>,
    /// Pieces of voices in private calls, by the one they are for, and how many there were.
    live: HashMap<String, VecDeque<(u64, Vec<u8>)>>,
    live_n: u64,
    on_knock: Option<OnKnock>,
    door: Door,
    name: String,
    code: String,
    members: HashMap<String, Member>, // token -> member
    self_token: String,
    version: u64,
    /// Shared pictures by name, as they came. Only in memory.
    pictures: HashMap<String, Arc<Vec<u8>>>,
    /// Who spoke on the radio lately, numbered.
    heard: VecDeque<(u64, Value, Instant)>,
    heard_n: u64,
    news: Arc<tokio::sync::Notify>,
}

impl HostInner {
    /// Takes out what is left of a player who joins again: the same PC, or the same name from an entry that is silent.
    fn replace(&mut self, handle: &str, pc: &str) {
        let me = self.self_token.clone();
        self.members.retain(|t, m| {
            let same = if pc.is_empty() || m.pc.is_empty() { m.handle.to_lowercase() == handle.to_lowercase() && m.last_seen.elapsed() > SILENT } else { m.pc == pc };
            *t == me || !same
        });
    }

    fn add(&mut self, handle: &str, pc: &str, is_host: bool) -> Result<(String, String), String> {
        let (handle, pc) = (clip(handle, 40), clip(pc, 64));
        if handle.is_empty() {
            return Err("Type your name first.".into());
        }
        self.replace(&handle, &pc);
        if self.members.len() >= MAX_MEMBERS {
            return Err("The session is full.".into());
        }
        let token = random_hex(24);
        let id = random_hex(6);
        self.members.insert(
            token.clone(),
            Member {
                id: id.clone(),
                pc,
                handle,
                is_host,
                status: Status { activity: "Available / LFG".into(), ..Default::default() },
                updated_at: now_ms(),
                last_seen: Instant::now(),
                last_post: None,
                last_call: None,
                look: None,
                last_look: None,
                last_voice: None,
                wants: Wants::Nothing,
            },
        );
        self.version += 1;
        Ok((token, id))
    }

    fn set_status(&mut self, token: &str, input: &StatusInput) -> Result<(), String> {
        let status = input.clean()?;
        let m = self.members.get_mut(token).ok_or("Not in the session.")?;
        if m.last_post.is_some_and(|t| t.elapsed() < STATUS_GAP) {
            return Err("Wait a moment between updates.".into());
        }
        m.status = status;
        m.updated_at = now_ms();
        m.last_seen = Instant::now();
        m.last_post = Some(Instant::now());
        self.version += 1;
        Ok(())
    }

    /// Which pictures are in use now.
    fn uses(&self, image: &str) -> bool {
        !image.is_empty() && self.members.values().filter_map(|m| m.look.as_ref()).any(|l| l.image == image)
    }

    fn drop_pictures(&mut self) {
        let gone: Vec<String> = self.pictures.keys().filter(|k| !self.uses(k)).cloned().collect();
        for k in gone {
            self.pictures.remove(&k);
        }
    }

    fn state(&mut self) -> SquadState {
        if let Some(me) = self.members.get_mut(&self.self_token) {
            me.last_seen = Instant::now();
        }
        let before = self.members.len();
        self.members.retain(|_, m| m.last_seen.elapsed() < GONE);
        if self.members.len() != before {
            self.version += 1;
            self.drop_pictures();
        }
        let mut members: Vec<PublicMember> = self
            .members
            .values()
            .map(|m| PublicMember {
                id: m.id.clone(),
                handle: m.handle.clone(),
                is_host: m.is_host,
                status: m.status.clone(),
                updated_at: m.updated_at,
                away: m.last_seen.elapsed() > AWAY,
                look: m.look.clone(),
            })
            .collect();
        members.sort_by(|a, b| b.is_host.cmp(&a.is_host).then(a.handle.to_lowercase().cmp(&b.handle.to_lowercase())));
        SquadState { name: self.name.clone(), version: self.version, members, radio: self.radio, station: self.station, voice: self.on_voice.is_some(), hears: self.hears }
    }
}

/// A hosted session. Dropping it stops the server.
pub struct SquadHost {
    relay: Option<relay::RelayHost>,
    inner: Arc<Mutex<HostInner>>,
    pub port: u16,
    on: Vec<IpAddr>,
    pub self_id: String,
    shutdown: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

#[derive(Deserialize)]
struct JoinBody {
    #[serde(default)]
    code: String,
    #[serde(default)]
    handle: String,
    #[serde(default)]
    pc: String,
}

fn err(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({ "error": msg.into() }))).into_response()
}

fn bearer(headers: &HeaderMap) -> String {
    headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("").to_owned()
}

type Shared = Arc<Mutex<HostInner>>;

async fn h_join(State(s): State<Shared>, ConnectInfo(who): ConnectInfo<Peer>, body: Option<Json<JoinBody>>) -> Response {
    let Some(Json(body)) = body else { return err(StatusCode::BAD_REQUEST, "Bad request") };
    let mut h = s.lock().unwrap();
    let (handle, code) = (clip(&body.handle, 40), h.code.clone());
    if handle.is_empty() {
        return err(StatusCode::BAD_REQUEST, "Type your name first.");
    }
    match h.door.enter(&who, &body.code, &code, &handle, Instant::now()) {
        Entry::In => {}
        Entry::Refused(why) => return err(StatusCode::FORBIDDEN, why),
        Entry::Slow(why) => return err(StatusCode::TOO_MANY_REQUESTS, why),
        Entry::Wait(new) => {
            if let Some(f) = h.on_knock.clone().filter(|_| new) {
                f(handle);
            }
            return err(StatusCode::TOO_EARLY, WAITING);
        }
    }
    match h.add(&body.handle, &body.pc, false) {
        Ok((token, id)) => Json(json!({ "token": token, "id": id, "name": h.name })).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

fn authed(s: &Shared, headers: &HeaderMap) -> Result<String, Response> {
    let token = bearer(headers);
    let mut h = s.lock().unwrap();
    match h.members.get_mut(&token) {
        Some(m) => {
            m.last_seen = Instant::now();
            Ok(token)
        }
        None => Err(err(StatusCode::UNAUTHORIZED, "You're not in this session (removed, or the host restarted it).")),
    }
}

async fn h_state(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Err(r) = authed(&s, &headers) {
        return r;
    }
    let state = s.lock().unwrap().state();
    Json(state).into_response()
}

async fn h_status(State(s): State<Shared>, headers: HeaderMap, body: Option<Json<StatusInput>>) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let Some(Json(body)) = body else { return err(StatusCode::BAD_REQUEST, "Bad request") };
    match s.lock().unwrap().set_status(&token, &body) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

/// A squadmate pressed one of their radio keys: the words they typed or picked, for the host's bot.
async fn h_radio(State(s): State<Shared>, headers: HeaderMap, body: Option<Json<Sent>>) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let Some(Json(call)) = body else { return err(StatusCode::BAD_REQUEST, "Bad request") };
    let (on_radio, handle) = {
        let mut h = s.lock().unwrap();
        let on_radio = h.on_radio.clone().filter(|_| h.radio);
        let Some(m) = h.members.get_mut(&token) else { return err(StatusCode::UNAUTHORIZED, "You're not in this session.") };
        if m.last_call.is_some_and(|t| t.elapsed() < RADIO_GAP) {
            return err(StatusCode::TOO_MANY_REQUESTS, "Wait a moment between calls.");
        }
        m.last_call = Some(Instant::now());
        (on_radio, m.handle.clone())
    };
    let Some(f) = on_radio else { return err(StatusCode::BAD_REQUEST, "The host's radio bot isn't open for the squad now.") };
    match f(handle, call).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

/// A squadmate spoke while they held their key: a line of JSON (a Sent without words), then their
/// voice (radiofx::TALK_RATE, 16 bits). It is played once and kept nowhere.
async fn h_talk(State(s): State<Shared>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let Some((head, sound)) = body.iter().take(2000).position(|b| *b == b'\n').and_then(|n| Some((serde_json::from_slice::<Sent>(&body[..n]).ok()?, &body[n + 1..]))) else {
        return err(StatusCode::BAD_REQUEST, "Bad request");
    };
    let (f, handle) = {
        let mut h = s.lock().unwrap();
        let f = h.on_talk.clone().filter(|_| h.radio);
        let Some(m) = h.members.get_mut(&token) else { return err(StatusCode::UNAUTHORIZED, "You're not in this session.") };
        if m.last_call.is_some_and(|t| t.elapsed() < RADIO_GAP) {
            return err(StatusCode::TOO_MANY_REQUESTS, "Wait a moment between calls.");
        }
        m.last_call = Some(Instant::now());
        (f, m.handle.clone())
    };
    let Some(f) = f else { return err(StatusCode::BAD_REQUEST, "The host's radio bot isn't open for the squad now.") };
    let sound = sound.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    match f(handle, head, sound).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

/// A squadmate's message to everybody in VerseLink: a line of JSON (a Sent), then the voice (clip.rs).
async fn h_voice(State(s): State<Shared>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let Some((head, sound)) = body.iter().take(HEAD).position(|b| *b == b'\n').and_then(|n| Some((serde_json::from_slice::<Sent>(&body[..n]).ok()?, &body[n + 1..]))) else {
        return err(StatusCode::BAD_REQUEST, "Bad request");
    };
    let (f, id, handle) = {
        let mut h = s.lock().unwrap();
        let f = h.on_voice.clone();
        let Some(m) = h.members.get_mut(&token) else { return err(StatusCode::UNAUTHORIZED, "You're not in this session.") };
        if m.last_voice.is_some_and(|t| t.elapsed() < VOICE_GAP) {
            return err(StatusCode::TOO_MANY_REQUESTS, "Wait a moment between messages.");
        }
        m.last_voice = Some(Instant::now());
        (f, m.id.clone(), m.handle.clone())
    };
    let Some(f) = f else { return err(StatusCode::BAD_REQUEST, "The host takes no voice messages now.") };
    match f(id, handle, head, sound.to_vec()).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

/// A squadmate speaks in a private call.
async fn h_speak(State(s): State<Shared>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let (f, id) = {
        let h = s.lock().unwrap();
        (h.on_live.clone(), h.members.get(&token).map(|m| m.id.clone()).unwrap_or_default())
    };
    if f.is_some_and(|f| f(&id, body.to_vec())) { StatusCode::NO_CONTENT.into_response() } else { err(StatusCode::BAD_REQUEST, "You aren't in a call.") }
}

/// The other's voice in a squadmate's private call, after number `after`. Held until they speak. The number of the
/// last piece, then each piece with its length.
async fn h_live(State(s): State<Shared>, headers: HeaderMap, Query(q): Query<After>) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let (news, id) = {
        let h = s.lock().unwrap();
        (h.news.clone(), h.members.get(&token).map(|m| m.id.clone()).unwrap_or_default())
    };
    let after = q.after.unwrap_or(0);
    let end = tokio::time::Instant::now() + HOLD;
    loop {
        let wait = news.notified();
        tokio::pin!(wait);
        wait.as_mut().enable();
        if let Some(l) = s.lock().unwrap().live.get_mut(&id) {
            l.retain(|(n, _)| *n > after);
            if let Some((n, _)) = l.back() {
                let mut out = n.to_le_bytes().to_vec();
                for (_, b) in l.iter() {
                    out.extend((b.len() as u32).to_le_bytes());
                    out.extend(b);
                }
                return out.into_response();
            }
        }
        if tokio::time::timeout_at(end, wait).await.is_err() {
            return after.to_le_bytes().to_vec().into_response();
        }
    }
}

/// Calls for support: asking, answering, the position for those who come, and what is open now.
async fn h_hail(State(s): State<Shared>, headers: HeaderMap, body: Option<Json<Value>>) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let Some(Json(v)) = body else { return err(StatusCode::BAD_REQUEST, "Bad request") };
    let (f, id, handle) = {
        let h = s.lock().unwrap();
        let Some(m) = h.members.get(&token) else { return err(StatusCode::UNAUTHORIZED, "You're not in this session.") };
        (h.on_hail.clone(), m.id.clone(), m.handle.clone())
    };
    let Some(f) = f else { return err(StatusCode::BAD_REQUEST, "The host takes no calls for support now.") };
    match f(id, handle, v).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

/// A squadmate says how they look on the radio. Answers whether their picture is still needed.
async fn h_look(State(s): State<Shared>, headers: HeaderMap, body: Option<Json<Look>>) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let Some(Json(look)) = body else { return err(StatusCode::BAD_REQUEST, "Bad request") };
    let look = look.for_others(true);
    let mut h = s.lock().unwrap();
    let need = !look.image.is_empty() && !h.pictures.contains_key(&look.image);
    let Some(m) = h.members.get_mut(&token) else { return err(StatusCode::UNAUTHORIZED, "You're not in this session.") };
    if m.look.as_ref() != Some(&look) {
        if m.last_look.is_some_and(|t| t.elapsed() < STATUS_GAP) {
            return err(StatusCode::TOO_MANY_REQUESTS, "Wait a moment between updates.");
        }
        (m.look, m.last_look) = (Some(look), Some(Instant::now()));
        h.version += 1;
        h.drop_pictures();
    }
    Json(json!({ "need": need })).into_response()
}

/// The picture they announced, and no other.
async fn h_picture_in(State(s): State<Shared>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let name = portraits::name_of(&body);
    if !s.lock().unwrap().members.get(&token).and_then(|m| m.look.as_ref()).is_some_and(|l| l.image == name) {
        return err(StatusCode::BAD_REQUEST, "That isn't the picture you announced.");
    }
    // Really a picture? Nothing else is passed on.
    let bytes = body.to_vec();
    let Ok(Some(bytes)) = tokio::task::spawn_blocking(move || portraits::small(&bytes).is_ok().then_some(bytes)).await else {
        return err(StatusCode::BAD_REQUEST, "That isn't a picture.");
    };
    let mut h = s.lock().unwrap();
    if h.uses(&name) {
        h.pictures.insert(name, Arc::new(bytes));
    }
    Json(json!({ "ok": true })).into_response()
}

async fn h_picture_out(State(s): State<Shared>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    if let Err(r) = authed(&s, &headers) {
        return r;
    }
    let p = s.lock().unwrap().pictures.get(&name).cloned();
    match p {
        Some(p) => ([(axum::http::header::CONTENT_TYPE, "image/jpeg")], p.as_ref().clone()).into_response(),
        None => err(StatusCode::NOT_FOUND, "That picture isn't here."),
    }
}

#[derive(Deserialize)]
struct After {
    /// None: from now on.
    after: Option<u64>,
    /// Which voices they want along with it (Wants). Older versions don't say.
    #[serde(default)]
    v: u8,
}

/// What somebody spoke, for one squadmate: with the sound only if they want it, and never their own.
fn for_one(v: &Value, id: &str, wants: Wants) -> Value {
    let mut v = v.clone();
    v.as_object_mut().map(|o| o.remove("not"));
    if v["clip"].is_string() && (v["from"] == id || wants < if v["bot"] == true { Wants::All } else { Wants::App }) {
        v.as_object_mut().map(|o| o.remove("clip"));
    }
    v
}

/// Who speaks on the host's radio after number `after`, for squadmates' overlays. Held until somebody does.
async fn h_heard(State(s): State<Shared>, headers: HeaderMap, Query(q): Query<After>) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let wants = Wants::of(q.v);
    let mut id = String::new();
    if let Some(m) = s.lock().unwrap().members.get_mut(&token) {
        m.wants = wants;
        id = m.id.clone();
    }
    let news = s.lock().unwrap().news.clone();
    let end = tokio::time::Instant::now() + HOLD;
    loop {
        let wait = news.notified();
        tokio::pin!(wait);
        wait.as_mut().enable();
        {
            let h = s.lock().unwrap();
            // A number from before the host started again counts as none.
            let after = q.after.filter(|a| *a <= h.heard_n);
            // The newest voices first: what no longer fits, or is old after a lost connection, goes without its sound.
            let mut room = VOICES;
            let mut new: Vec<Value> = h.heard.iter().rev().filter(|(n, v, _)| after.is_some_and(|a| *n > a) && !v["not"].as_array().is_some_and(|l| l.iter().any(|x| *x == id))).map(|(_, v, t)| {
                let long = v["clip"].as_str().map_or(0, str::len);
                let fits = t.elapsed() < LATE && long <= room;
                let v = for_one(v, &id, if fits { wants } else { Wants::Nothing });
                room -= v["clip"].as_str().map_or(0, str::len);
                v
            }).collect();
            new.reverse();
            if after.is_none() || !new.is_empty() {
                return Json(json!({ "n": h.heard_n, "heard": new })).into_response();
            }
        }
        if tokio::time::timeout_at(end, wait).await.is_err() {
            return Json(json!({ "n": q.after, "heard": [] })).into_response();
        }
    }
}

async fn h_leave(State(s): State<Shared>, headers: HeaderMap) -> Response {
    let token = match authed(&s, &headers) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let mut h = s.lock().unwrap();
    if token != h.self_token {
        h.members.remove(&token);
        h.version += 1;
        h.drop_pictures();
    }
    Json(json!({ "ok": true })).into_response()
}

/// What each request takes of this PC, and how much goes back and forth.
async fn counted(r: axum::extract::Request, next: axum::middleware::Next) -> Response {
    use axum::body::HttpBody;
    let sent = r.body().size_hint().lower();
    hostcost::count(Job::Squad);
    let a = hostcost::timed(Job::Squad, next.run(r)).await;
    hostcost::traffic(sent + a.body().size_hint().lower());
    a
}

impl SquadHost {
    /// Starts hosting on `port` of each picked network (port 0 picks a free one). With `ask`, the
    /// host lets each one in. `through`: our relay's address and its key, for a session without open ports.
    pub async fn start(name: &str, handle: &str, on: &[IpAddr], port: u16, ask: bool, through: Option<(&str, &str)>) -> Result<Self, String> {
        let name = clip(name, 60);
        let mut inner = HostInner { hears: false, radio: false, station: false, on_radio: None, on_talk: None, on_hail: None, on_voice: None, on_live: None, live: HashMap::new(), live_n: 0, on_knock: None, door: Door::new(ask), name: if name.is_empty() { "Squad".into() } else { name }, code: new_code(), members: HashMap::new(), self_token: String::new(), version: 0, pictures: HashMap::new(), heard: VecDeque::new(), heard_n: 0, news: Default::default() };
        let (token, self_id) = inner.add(handle, "", true)?;
        inner.self_token = token;
        let inner = Arc::new(Mutex::new(inner));
        let app = Router::new()
            .route("/squad/join", post(h_join))
            .route("/squad/state", get(h_state))
            .route("/squad/status", post(h_status))
            .route("/squad/radio", post(h_radio))
            .route("/squad/leave", post(h_leave))
            .route("/squad/look", post(h_look))
            .route("/squad/picture/{name}", get(h_picture_out))
            .route("/squad/heard", get(h_heard))
            .route("/squad/hail", post(h_hail))
            .layer(DefaultBodyLimit::max(4096))
            .merge(Router::new().route("/squad/talk", post(h_talk)).layer(DefaultBodyLimit::max(TALK_MAX)))
            .merge(Router::new().route("/squad/live", post(h_speak).get(h_live)).layer(DefaultBodyLimit::max(crate::live::MAX)))
            .merge(Router::new().route("/squad/voice", post(h_voice)).layer(DefaultBodyLimit::max(crate::clip::MAX + HEAD)))
            .merge(Router::new().route("/squad/picture", post(h_picture_in)).layer(DefaultBodyLimit::max(portraits::MAX)))
            .layer(axum::middleware::from_fn_with_state(Pace::default(), guard::pace))
            .layer(axum::middleware::from_fn(counted))
            .with_state(inner.clone());
        hostcost::begin();
        let relay = match through {
            Some((base, key)) => {
                let w = Arc::downgrade(&inner);
                let known: relay::Known = Arc::new(move || w.upgrade().map(|h| h.lock().unwrap().members.iter().filter(|(_, m)| !m.is_host).map(|(t, _)| relay::comes_back(t)).collect()).unwrap_or_default());
                Some(relay::RelayHost::start(base, key, app.clone(), known).await?)
            }
            None => None,
        };
        let (tx, rx) = oneshot::channel();
        if relay.is_some() && on.is_empty() {
            return Ok(Self { relay, inner, port: 0, on: vec![], self_id, shutdown: None, task: tokio::spawn(async {}) });
        }
        let doors = Doors::open(on, port).await?;
        let port = doors.port();
        let task = tokio::spawn(async move {
            let _ = axum::serve(doors, app.into_make_service_with_connect_info::<Peer>()).with_graceful_shutdown(async { let _ = rx.await; }).await;
        });
        Ok(Self { relay, inner, port, on: on.to_vec(), self_id, shutdown: Some(tx), task })
    }

    pub fn code(&self) -> String {
        self.inner.lock().unwrap().code.clone()
    }

    /// The link to send friends, and how the line to the relay is.
    pub fn relay(&self) -> Option<(String, relay::Line)> {
        self.relay.as_ref().map(|r| (r.invite(&self.code()).link(), r.line()))
    }

    pub fn state(&self) -> SquadState {
        self.inner.lock().unwrap().state()
    }

    /// Who asked something in the last moments. The host is always here.
    pub fn here(&self) -> Vec<String> {
        self.inner.lock().unwrap().members.values().filter(|m| !m.is_host && m.last_seen.elapsed() < SILENT).map(|m| m.id.clone()).collect()
    }

    pub fn on_knock(&self, f: OnKnock) {
        self.inner.lock().unwrap().on_knock = Some(f);
    }

    /// Who waits, and how the door stands, for the host's page only.
    pub fn door(&self) -> Value {
        let mut h = self.inner.lock().unwrap();
        json!({ "ask": h.door.ask, "locked": h.door.locked, "waiting": h.door.waiting(Instant::now()), "guessers": h.door.guessers() })
    }

    pub fn answer(&self, id: &str, yes: bool) -> bool {
        self.inner.lock().unwrap().door.answer(id, yes, Instant::now())
    }

    pub fn set_door(&self, ask: Option<bool>, locked: Option<bool>) {
        let d = &mut self.inner.lock().unwrap().door;
        (d.ask, d.locked) = (ask.unwrap_or(d.ask), locked.unwrap_or(d.locked));
    }

    /// The old code stops working. Whoever is in stays in.
    pub fn renew_code(&self) {
        let mut h = self.inner.lock().unwrap();
        h.code = new_code();
        h.door.reset();
        if let Some(r) = &self.relay {
            r.renew();
        }
    }

    pub fn on_radio(&self, f: OnRadio) {
        self.inner.lock().unwrap().on_radio = Some(f);
    }

    pub fn on_talk(&self, f: OnTalk) {
        self.inner.lock().unwrap().on_talk = Some(f);
    }

    pub fn on_hail(&self, f: OnHail) {
        self.inner.lock().unwrap().on_hail = Some(f);
    }

    pub fn on_voice(&self, f: OnVoice) {
        self.inner.lock().unwrap().on_voice = Some(f);
    }

    pub fn on_live(&self, f: OnLive) {
        self.inner.lock().unwrap().on_live = Some(f);
    }

    /// Shown to everyone: whether the host's bot takes radio calls.
    pub fn set_radio(&self, on: bool, station: bool) {
        let mut h = self.inner.lock().unwrap();
        if (h.radio, h.station) != (on, station) {
            (h.radio, h.station) = (on, station);
            h.version += 1;
        }
    }

    /// Shown to everyone: whether the host's station understands voices in VerseLink.
    pub fn set_hears(&self, on: bool) {
        let mut h = self.inner.lock().unwrap();
        if h.hears != on {
            h.hears = on;
            h.version += 1;
        }
    }

    /// How the host looks on the radio, as far as they share it. `read` finds their picture.
    pub fn set_look(&self, look: Look, read: impl Fn(&str) -> Option<Vec<u8>>) {
        let mut h = self.inner.lock().unwrap();
        let token = h.self_token.clone();
        if h.members.get(&token).is_some_and(|m| m.look.as_ref() == Some(&look)) {
            return;
        }
        if let Some(p) = Some(&look.image).filter(|i| !i.is_empty()).and_then(|i| read(i)) {
            h.pictures.insert(look.image.clone(), Arc::new(p));
        }
        if let Some(m) = h.members.get_mut(&token) {
            m.look = Some(look);
        }
        h.version += 1;
        h.drop_pictures();
    }

    pub fn picture(&self, image: &str) -> Option<Vec<u8>> {
        self.inner.lock().unwrap().pictures.get(image).map(|p| p.as_ref().clone())
    }

    /// For telling squadmates who speaks, without holding on to the session.
    pub fn voice(&self) -> HostVoice {
        HostVoice(Arc::downgrade(&self.inner))
    }

    pub fn set_own_status(&self, input: &StatusInput) -> Result<(), String> {
        let mut h = self.inner.lock().unwrap();
        let token = h.self_token.clone();
        h.set_status(&token, input)
    }

    pub fn kick(&self, id: &str) -> bool {
        let mut h = self.inner.lock().unwrap();
        let token = h.members.iter().find(|(_, m)| m.id == id && !m.is_host).map(|(t, _)| t.clone());
        match token {
            Some(t) => {
                h.members.remove(&t);
                h.version += 1;
                h.drop_pictures();
                true
            }
            None => false,
        }
    }

    /// The addresses it listens on, for friends.
    pub fn addresses(&self) -> Vec<Value> {
        let here = guard::networks();
        self.on.iter().map(|ip| json!({ "address": format!("{ip}:{}", self.port), "tailscale": here.iter().any(|n| *ip == n.ip && n.kind == guard::Kind::Tailscale) })).collect()
    }

    pub fn stop(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        self.task.abort();
    }
}

impl Drop for SquadHost {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        self.task.abort();
    }
}

// ------------------------------------------------------------------ member

/// `host`, `host:port` or a full URL to `http://host:port`. The squad port is the default.
pub fn normalize_address(address: &str) -> Result<String, String> {
    let a = address.trim();
    if a.is_empty() {
        return Err("Enter the host's address.".into());
    }
    let with_scheme = if a.to_ascii_lowercase().starts_with("http://") || a.to_ascii_lowercase().starts_with("https://") { a.to_owned() } else { format!("http://{a}") };
    let mut u = reqwest::Url::parse(&with_scheme).map_err(|_| "That address doesn't look right. Use the host's IP, like 100.64.1.2:8643.".to_owned())?;
    if u.host_str().is_none() {
        return Err("That address doesn't look right.".into());
    }
    if u.port().is_none() && u.scheme() == "http" {
        let _ = u.set_port(Some(SQUAD_PORT));
    }
    Ok(u.origin().ascii_serialization())
}

#[derive(Default)]
struct MemberInner {
    state: Option<SquadState>,
    error: String,
}

/// A joined session: polls the host every three seconds.
pub struct SquadMember {
    pub base: String,
    pub id: String,
    token: String,
    way: Way,
    inner: Arc<Mutex<MemberInner>>,
    poller: JoinHandle<()>,
}

/// How this player reaches the host.
#[derive(Clone)]
enum Way {
    Direct { client: reqwest::Client, base: String },
    Relay(Arc<relay::RelayMember>),
}

/// The longest answer taken from a host.
const ANSWER: usize = 1 << 20;

impl Way {
    /// The status and what came. `body`: None for a GET.
    async fn ask(&self, path: &str, token: Option<&str>, body: Option<Vec<u8>>, longest: Duration) -> Result<(u16, Vec<u8>), String> {
        match self {
            Way::Relay(r) => r.ask(path, token, body, longest).await,
            Way::Direct { client, base } => {
                let url = format!("{base}{path}");
                let mut req = match body {
                    Some(b) => client.post(&url).header("content-type", "application/json").body(b),
                    None => client.get(&url),
                }
                .timeout(longest);
                if let Some(t) = token {
                    req = req.bearer_auth(t);
                }
                let gone = |_| format!("Can't reach the host at {base}.");
                let mut r = req.send().await.map_err(gone)?;
                let mut all = Vec::new();
                while let Some(c) = r.chunk().await.map_err(gone)? {
                    all.extend_from_slice(&c);
                    if all.len() > ANSWER {
                        return Err("The host sent something unexpected.".into());
                    }
                }
                Ok((r.status().as_u16(), all))
            }
        }
    }
}

struct CallError {
    status: Option<u16>,
    message: String,
}

async fn call(way: &Way, path: &str, token: Option<&str>, body: Option<Value>) -> Result<Value, CallError> {
    // Through the relay the greeting may come first.
    let longest = Duration::from_secs(if matches!(way, Way::Relay(_)) { 15 } else { 5 });
    let (status, got) = way.ask(path, token, body.map(|b| b.to_string().into_bytes()), longest).await.map_err(|message| CallError { status: None, message })?;
    let data: Value = serde_json::from_slice(&got).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let message = data.get("error").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| format!("Host answered {status}"));
        return Err(CallError { status: Some(status), message });
    }
    Ok(data)
}

async fn poll_once(way: &Way, token: &str, inner: &Mutex<MemberInner>) -> bool {
    match call(way, "/squad/state", Some(token), None).await {
        Ok(v) => {
            let mut i = inner.lock().unwrap();
            match serde_json::from_value(v) {
                Ok(state) => {
                    i.state = Some(state);
                    i.error.clear();
                }
                Err(_) => i.error = "The host sent something unexpected.".into(),
            }
            true
        }
        Err(e) => {
            inner.lock().unwrap().error = e.message;
            e.status != Some(401)
        }
    }
}

impl SquadMember {
    #[cfg(test)]
    pub async fn join(address: &str, code: &str, handle: &str) -> Result<Self, String> {
        Self::join_from("", address, code, handle).await
    }

    /// `pc` is this PC's own secret (pc_secret). The host gets only a hash of it with their session, so that joining
    /// again replaces the old entry, and two hosts can't tell that it is the same PC.
    pub async fn join_from(pc: &str, address: &str, code: &str, handle: &str) -> Result<Self, String> {
        let mut session = String::new();
        let (way, base, code) = if relay::Invite::is(address) {
            let i = relay::Invite::read(address)?;
            let (base, code) = (i.base.clone(), i.code.clone());
            session = i.session();
            (Way::Relay(Arc::new(relay::RelayMember::new(i))), base, code)
        } else {
            let base = normalize_address(address)?;
            let client = reqwest::Client::builder().timeout(Duration::from_secs(5)).build().map_err(|e| e.to_string())?;
            (Way::Direct { client, base: base.clone() }, base, code.trim().to_uppercase())
        };
        let session = if session.is_empty() { &base } else { &session };
        let pc = if pc.is_empty() { String::new() } else { crate::tablet::hex(&Sha256::digest(format!("VerseLink squad pc\n{pc}\n{session}"))) };
        let r = call(&way, "/squad/join", None, Some(json!({ "code": code, "handle": handle, "pc": pc })))
            .await
            .map_err(|e| e.message)?;
        let token = r["token"].as_str().ok_or("The host sent something unexpected.")?.to_owned();
        if let Way::Relay(r) = &way {
            r.is_in(&token);
        }
        let id = r["id"].as_str().unwrap_or_default().to_owned();
        let inner = Arc::new(Mutex::new(MemberInner::default()));
        poll_once(&way, &token, &inner).await;
        let poller = tokio::spawn({
            let (way, token, inner) = (way.clone(), token.clone(), inner.clone());
            async move {
                let mut tick = tokio::time::interval(Duration::from_secs(3));
                tick.tick().await;
                loop {
                    tick.tick().await;
                    if !poll_once(&way, &token, &inner).await {
                        break; // removed by the host, or the host restarted
                    }
                }
            }
        });
        Ok(Self { base, id, token, way, inner, poller })
    }

    pub fn relayed(&self) -> bool {
        matches!(self.way, Way::Relay(_))
    }

    pub fn view(&self) -> (Option<SquadState>, String) {
        let i = self.inner.lock().unwrap();
        (i.state.clone(), i.error.clone())
    }

    pub async fn set_status(&self, input: &StatusInput) -> Result<(), String> {
        let status = input.clean()?;
        call(&self.way, "/squad/status", Some(&self.token), Some(serde_json::to_value(&status).unwrap())).await.map_err(|e| e.message)?;
        poll_once(&self.way, &self.token, &self.inner).await;
        Ok(())
    }

    /// For sending a radio call without holding on to the session.
    pub fn radio_link(&self) -> RadioLink {
        RadioLink { way: self.way.clone(), token: self.token.clone() }
    }

    pub async fn leave(self) {
        self.poller.abort();
        let _ = call(&self.way, "/squad/leave", Some(&self.token), Some(json!({}))).await; // host gone: nothing to tell it
    }
}

/// The way from the host's radio to squadmates' overlays. Does nothing once the session is over.
#[derive(Clone, Default)]
pub struct HostVoice(std::sync::Weak<Mutex<HostInner>>);

impl HostVoice {
    /// Somebody who is still here plays at least this in VerseLink.
    pub fn wanted(&self, least: Wants) -> bool {
        self.0.upgrade().is_some_and(|s| s.lock().unwrap().members.values().any(|m| !m.is_host && m.wants >= least && m.last_seen.elapsed() < AWAY))
    }

    /// A piece of somebody's voice for this squadmate alone. It waits a few seconds at most.
    pub fn live(&self, id: &str, b: Vec<u8>) {
        let Some(s) = self.0.upgrade() else { return };
        let mut h = s.lock().unwrap();
        if !h.members.values().any(|m| m.id == id) {
            h.live.remove(id);
            return;
        }
        h.live_n += 1;
        let n = h.live_n;
        let l = h.live.entry(id.to_owned()).or_default();
        l.push_back((n, b));
        while l.len() > PIECES {
            l.pop_front();
        }
        h.news.notify_waiters();
    }

    pub fn quiet(&self, id: &str) {
        if let Some(s) = self.0.upgrade() {
            s.lock().unwrap().live.remove(id);
        }
    }

    /// How many squadmates play voices in VerseLink.
    pub fn listeners(&self) -> usize {
        self.0.upgrade().map_or(0, |s| s.lock().unwrap().members.values().filter(|m| !m.is_host && m.wants > Wants::Nothing && m.last_seen.elapsed() < AWAY).count())
    }

    /// What this squadmate plays.
    pub fn wants(&self, id: &str) -> Wants {
        self.0.upgrade().and_then(|s| s.lock().unwrap().members.values().find(|m| m.id == id).map(|m| m.wants)).unwrap_or_default()
    }

    /// Somebody speaks in the voice channel now: their name, look, words and how loud, never anything from the game.
    pub fn tell(&self, v: Value) {
        let Some(s) = self.0.upgrade() else { return };
        let mut h = s.lock().unwrap();
        h.heard_n += 1;
        let n = h.heard_n;
        h.heard.push_back((n, v, Instant::now()));
        while h.heard.len() > HEARD {
            h.heard.pop_front();
        }
        h.news.notify_waiters();
    }
}

#[derive(Clone)]
pub struct RadioLink {
    way: Way,
    token: String,
}

#[derive(Debug, PartialEq)]
pub enum LookError {
    /// The host's VerseLink doesn't know pictures yet, or this player isn't in the session any more.
    Never,
    Later,
}

impl LookError {
    fn of(e: CallError) -> Self {
        if matches!(e.status, Some(401 | 404)) { Self::Never } else { Self::Later }
    }
}

impl RadioLink {
    /// The player's own voice, for the host's bot to say. 20 seconds of it are 640 KB.
    pub async fn talk(&self, head: &Sent, sound: &[f32]) -> Result<(), String> {
        let mut body = serde_json::to_vec(head).map_err(|e| e.to_string())?;
        body.push(b'\n');
        body.extend(sound.iter().flat_map(|x| ((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
        let (status, got) = self.way.ask("/squad/talk", Some(&self.token), Some(body), Duration::from_secs(25)).await?;
        if status == 200 {
            return Ok(());
        }
        if status == 404 {
            return Err("The host's VerseLink is too old for your own voice.".into());
        }
        let v: Value = serde_json::from_slice(&got).unwrap_or_default();
        Err(v["error"].as_str().unwrap_or("The host didn't take it.").to_owned())
    }

    /// A message for everybody in the session: a line about it, and the voice (clip.rs).
    pub async fn voice(&self, head: &Sent, sound: &[u8]) -> Result<(), String> {
        let mut body = serde_json::to_vec(head).map_err(|e| e.to_string())?;
        if body.len() >= HEAD {
            return Err("There is too much text with it.".into());
        }
        body.push(b'\n');
        body.extend(sound);
        let (status, got) = self.way.ask("/squad/voice", Some(&self.token), Some(body), Duration::from_secs(20)).await?;
        match status {
            200 => Ok(()),
            404 => Err("The host's VerseLink is too old for voice messages. They need 0.4.224 or newer.".into()),
            _ => Err(serde_json::from_slice::<Value>(&got).unwrap_or_default()["error"].as_str().unwrap_or("The host didn't take it.").to_owned()),
        }
    }

    /// How the player looks on the radio, with their picture if the host needs it.
    pub async fn look(&self, look: &Look, picture: Option<Vec<u8>>) -> Result<(), LookError> {
        let r = call(&self.way, "/squad/look", Some(&self.token), Some(json!(look))).await.map_err(LookError::of)?;
        if let (true, Some(p)) = (r["need"] == true, picture) {
            let (status, _) = self.way.ask("/squad/picture", Some(&self.token), Some(p), Duration::from_secs(20)).await.map_err(|_| LookError::Later)?;
            if status != 200 {
                return Err(LookError::Later);
            }
        }
        Ok(())
    }

    pub async fn picture(&self, image: &str) -> Option<Vec<u8>> {
        let (status, got) = self.way.ask(&format!("/squad/picture/{image}"), Some(&self.token), None, Duration::from_secs(20)).await.ok()?;
        (status == 200 && got.len() <= portraits::MAX).then_some(got)
    }

    /// A piece of the player's voice in a private call.
    pub async fn speak(&self, b: Vec<u8>) -> Result<(), LookError> {
        let (status, _) = self.way.ask("/squad/live", Some(&self.token), Some(b), Duration::from_secs(6)).await.map_err(|_| LookError::Later)?;
        if status == 204 { Ok(()) } else { Err(LookError::Later) }
    }

    /// Waits for the other's voice in a private call.
    pub async fn live(&self, after: u64) -> Result<(u64, Vec<Vec<u8>>), LookError> {
        let (status, got) = self.way.ask(&format!("/squad/live?after={after}"), Some(&self.token), None, HOLD + Duration::from_secs(10)).await.map_err(|_| LookError::Later)?;
        match status {
            200 => {}
            401 | 404 => return Err(LookError::Never),
            _ => return Err(LookError::Later),
        }
        let (n, mut rest) = got.split_first_chunk::<8>().ok_or(LookError::Later)?;
        let mut all = Vec::new();
        while let Some((len, more)) = rest.split_first_chunk::<4>() {
            let Some((b, more)) = more.split_at_checked(u32::from_le_bytes(*len) as usize) else { return Err(LookError::Later) };
            all.push(b.to_vec());
            rest = more;
        }
        Ok((u64::from_le_bytes(*n), all))
    }

    /// Waits for the next speakers on the host's radio, with the voices the player wants.
    pub async fn heard(&self, after: Option<u64>, wants: Wants) -> Result<(Option<u64>, Vec<Value>), LookError> {
        let v = wants as u8;
        let q = after.map_or_else(|| format!("?v={v}"), |a| format!("?after={a}&v={v}"));
        let (status, got) = self.way.ask(&format!("/squad/heard{q}"), Some(&self.token), None, HOLD + Duration::from_secs(10)).await.map_err(|_| LookError::Later)?;
        match status {
            200 => {}
            401 | 404 => return Err(LookError::Never),
            _ => return Err(LookError::Later),
        }
        let v: Value = serde_json::from_slice(&got).map_err(|_| LookError::Later)?;
        Ok((v["n"].as_u64(), v["heard"].as_array().cloned().unwrap_or_default()))
    }

    /// Calls for support on the host's PC. `LookError::Never` in the error: nothing will come from there.
    pub async fn hail(&self, v: Value) -> Result<Value, (LookError, String)> {
        call(&self.way, "/squad/hail", Some(&self.token), Some(v)).await.map_err(|e| {
            let text = if e.status == Some(404) { "The host's VerseLink is too old for support hails. They need 0.4.201 or newer.".into() } else { e.message.clone() };
            (LookError::of(e), text)
        })
    }

    pub async fn send(&self, call_: &Sent) -> Result<(), String> {
        call(&self.way, "/squad/radio", Some(&self.token), Some(json!(call_))).await.map(|_| ()).map_err(|e| {
            if e.status == Some(404) { "The host's VerseLink is too old for squad radio.".into() } else { e.message }
        })
    }
}

impl Drop for SquadMember {
    fn drop(&mut self) {
        self.poller.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn addresses_are_normalised() {
        assert_eq!(normalize_address("100.64.1.2").unwrap(), "http://100.64.1.2:8643");
        assert_eq!(normalize_address(" 192.168.1.5:9000 ").unwrap(), "http://192.168.1.5:9000");
        assert_eq!(normalize_address("https://squad.example").unwrap(), "https://squad.example");
        assert!(normalize_address("").is_err());
    }

    #[test]
    fn codes_use_the_unambiguous_alphabet() {
        let c = new_code();
        assert_eq!(c.len(), 8);
        assert!(c.bytes().all(|b| CODE_ALPHABET.contains(&b)));
    }

    #[tokio::test]
    async fn host_and_member_share_typed_status() {
        let host = SquadHost::start("Test wing", "Hosty", &[Ipv4Addr::LOCALHOST.into()], 0, false, None).await.unwrap();
        let addr = format!("127.0.0.1:{}", host.port);
        assert!(SquadMember::join(&addr, "WRONGCOD", "Mallory").await.is_err());
        let member = SquadMember::join(&addr, &host.code().to_lowercase(), "Wingman").await.unwrap();
        let status = StatusInput { activity: "Mining".into(), condition: "Need medic".into(), meet_at: "Kudre Ore".into(), note: "low on  water".into(), ..Default::default() };
        member.set_status(&status).await.unwrap();
        // Too soon for a second update.
        assert!(member.set_status(&status).await.is_err());
        let state = host.state();
        assert_eq!(state.members.len(), 2);
        let w = state.members.iter().find(|m| m.handle == "Wingman").unwrap();
        assert_eq!(w.status.condition, "Need medic");
        assert_eq!(w.status.meet_at, "Kudre Ore");
        assert_eq!(w.status.note, "low on water");
        // A status that isn't from the fixed lists is refused by the host too.
        let raw = reqwest::Client::new()
            .post(format!("http://{addr}/squad/status"))
            .bearer_auth("nope")
            .json(&json!({ "activity": "Mining" }))
            .send()
            .await
            .unwrap();
        assert_eq!(raw.status(), 401);
        assert!(host.kick(&w.id));
        assert_eq!(host.state().members.len(), 1);
        member.leave().await;
        host.stop();
    }

    #[tokio::test]
    async fn joining_again_replaces_the_old_entry() {
        let host = SquadHost::start("Test wing", "Hosty", &[Ipv4Addr::LOCALHOST.into()], 0, false, None).await.unwrap();
        let addr = format!("127.0.0.1:{}", host.port);
        let names = || host.state().members.into_iter().map(|m| m.handle).collect::<Vec<_>>();
        // Their VerseLink was killed, so nobody said goodbye. The other PC with the same name stays.
        let old = SquadMember::join_from("pc one", &addr, &host.code(), "Fish").await.unwrap();
        let other = SquadMember::join_from("pc two", &addr, &host.code(), "Fish").await.unwrap();
        let new = SquadMember::join_from("pc one", &addr, &host.code(), "Fishy").await.unwrap();
        assert_eq!(names(), ["Hosty", "Fish", "Fishy"]);
        assert!(old.set_status(&StatusInput { activity: "Mining".into(), ..Default::default() }).await.is_err());
        // An older version doesn't say which PC it is: the same name counts, once the old one is silent.
        let a = SquadMember::join(&addr, &host.code(), "Viper").await.unwrap();
        let b = SquadMember::join(&addr, &host.code(), "viper").await.unwrap();
        assert_eq!(names().len(), 5);
        a.poller.abort();
        for m in host.inner.lock().unwrap().members.values_mut().filter(|m| m.id == a.id) {
            m.last_seen -= SILENT * 2;
        }
        // A direct call with them ends, while they still show in the squad.
        assert!(!host.here().contains(&a.id) && host.here().contains(&b.id) && host.state().members.iter().any(|m| m.id == a.id));
        let c = SquadMember::join(&addr, &host.code(), "Viper").await.unwrap();
        let ids: Vec<String> = host.state().members.into_iter().map(|m| m.id).collect();
        assert!(!ids.contains(&a.id) && ids.contains(&b.id) && ids.contains(&c.id));
        // Nobody stays for ever, except the host.
        for m in host.inner.lock().unwrap().members.values_mut() {
            m.last_seen -= GONE;
        }
        assert_eq!(names(), ["Hosty"]);
        drop((old, other, new, b, c));
        host.stop();
    }

    #[tokio::test]
    async fn the_host_lets_people_in() {
        let host = SquadHost::start("Wing", "Hosty", &[Ipv4Addr::LOCALHOST.into(), Ipv4Addr::new(127, 0, 0, 2).into()], 0, true, None).await.unwrap();
        let heard = Arc::new(Mutex::new(vec![]));
        let h2 = heard.clone();
        host.on_knock(Arc::new(move |n| h2.lock().unwrap().push(n)));
        let addr = format!("127.0.0.2:{}", host.port);
        for _ in 0..2 {
            assert_eq!(SquadMember::join(&addr, &host.code(), " Viper ").await.err().unwrap(), WAITING);
        }
        assert_eq!(*heard.lock().unwrap(), ["Viper"]);
        assert_eq!(host.state().members.len(), 1);
        let id = host.door()["waiting"][0]["id"].as_str().unwrap().to_owned();
        assert!(host.answer(&id, true));
        let m = SquadMember::join(&addr, &host.code(), "Viper").await.unwrap();
        assert_eq!(host.state().members.len(), 2);
        // A new code and a closed door keep others out, not those who are in.
        let old = host.code();
        host.renew_code();
        host.set_door(Some(false), None);
        assert_eq!(SquadMember::join(&addr, &old, "Late").await.err().unwrap(), "Wrong join code.");
        host.set_door(None, Some(true));
        assert!(SquadMember::join(&addr, &host.code(), "Late").await.err().unwrap().contains("closed"));
        assert!(m.set_status(&StatusInput { activity: "Mining".into(), ..Default::default() }).await.is_ok());
        for _ in 0..4 {
            let _ = SquadMember::join(&addr, "AAAAAAAA", "Late").await;
        }
        assert!(SquadMember::join(&addr, &host.code(), "Late").await.err().unwrap().contains("Too many wrong codes"));
        assert_eq!(host.door()["guessers"], 1);
        host.stop();
    }

    #[tokio::test]
    async fn rubbish_and_floods_dont_stop_the_host() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let host = SquadHost::start("Wing", "Hosty", &[Ipv4Addr::LOCALHOST.into()], 0, false, None).await.unwrap();
        let addr = format!("127.0.0.1:{}", host.port);
        let m = SquadMember::join(&addr, &host.code(), "Wingman").await.unwrap();
        let c = reqwest::Client::new();
        let big = "x".repeat(100_000);
        assert_eq!(c.post(format!("http://{addr}/squad/join")).header("content-type", "application/json").body(format!("{{\"code\":\"{big}\"}}")).send().await.unwrap().status().is_success(), false);
        for body in ["", "{", "[]", "{\"code\":5}", "\u{0}\u{1}"] {
            assert!(!c.post(format!("http://{addr}/squad/join")).header("content-type", "application/json").body(body.to_owned()).send().await.unwrap().status().is_success());
        }
        let mut raw = tokio::net::TcpStream::connect(&addr).await.unwrap();
        raw.write_all(b"\x16\x03\x01 not http\r\n\r\n").await.unwrap();
        let mut end = vec![];
        let _ = tokio::time::timeout(Duration::from_secs(5), raw.read_to_end(&mut end)).await.unwrap();
        // More connections than one address may hold: the ones above are closed at once.
        let mut held = vec![];
        for _ in 0..40 {
            held.push(tokio::net::TcpStream::connect(&addr).await.unwrap());
        }
        let mut b = [0];
        assert!(matches!(tokio::time::timeout(Duration::from_secs(5), held[39].read(&mut b)).await.unwrap(), Ok(0) | Err(_)));
        drop(held);
        tokio::time::sleep(Duration::from_millis(300)).await;
        let mut slow = 0;
        for _ in 0..200 {
            slow += (c.get(format!("http://{addr}/squad/state")).send().await.unwrap().status() == 429) as u32;
        }
        assert!(slow > 0);
        tokio::time::sleep(Duration::from_secs(1)).await;
        m.set_status(&StatusInput { activity: "Mining".into(), ..Default::default() }).await.unwrap();
        host.stop();
    }
}
