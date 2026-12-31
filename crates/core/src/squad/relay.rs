//! A squad through our relay (relay/ in this repository): the host and every member connect outward
//! to it, so nobody connects to anybody's PC and nobody sees anybody's address. What passes is sealed
//! between member and host with the Noise protocol (NKpsk0: the member knows the host's key, both know
//! the invite's secret). All of that is in the invite link and never goes to the relay, which sees
//! addresses, times and sizes, and nothing else.
//!
//! Inside, a member's requests are the same as over the squad port and are answered by the same code.

use crate::hostcost::{self, Job};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use axum::{extract::ConnectInfo, http, Router};
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use snow::StatelessTransportState;
use tokio::{sync::{mpsc, oneshot}, task::JoinHandle};
use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest, protocol::WebSocketConfig, Message};
use tower::ServiceExt;

use super::guard::Peer;

const NOISE: &str = "Noise_NKpsk0_25519_ChaChaPoly_SHA256";
const PROLOGUE: &[u8] = b"VerseLink squad 1";
/// Text in one sealed message (Noise allows 65535 with its seal of 16).
const PIECE: usize = 60_000;
/// The longest request or answer: 20 seconds of somebody's voice, or a picture.
const LONGEST: usize = 1 << 20;
const RUNNING: usize = 8;
const PARTS: usize = 4;
const GREETING: Duration = Duration::from_secs(15);
const CONNECT: Duration = Duration::from_secs(12);
/// The relay answers without waking up, so this costs nothing.
const PING: Duration = Duration::from_secs(30);
const SILENT: Duration = Duration::from_secs(90);

const OPEN: u8 = 1;
const DATA: u8 = 2;
const CLOSE: u8 = 3;

fn random32() -> [u8; 32] {
    rand::rng().random()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The relay's address: https, or http on this PC for tests.
pub fn tidy_base(url: &str) -> Result<String, String> {
    let u = url.trim().trim_end_matches('/');
    let bad = || "That relay address doesn't look right. Example: https://verselink-relay.yourname.workers.dev".to_owned();
    let u = if u.contains("://") { u.to_owned() } else { format!("https://{u}") };
    let u = reqwest::Url::parse(&u).map_err(|_| bad())?;
    let host = u.host_str().ok_or_else(bad)?;
    let here = matches!(host, "127.0.0.1" | "localhost");
    if !(u.scheme() == "https" && host.contains('.') || u.scheme() == "http" && here) || !u.username().is_empty() || u.password().is_some() {
        return Err(bad());
    }
    Ok(u.origin().ascii_serialization())
}

/// What a member needs to join. Whoever has the link can ask to join, so it is like a key.
#[derive(Clone, PartialEq)]
pub struct Invite {
    pub base: String,
    room: [u8; 32],
    host_key: [u8; 32],
    secret: [u8; 32],
    pub code: String,
}

impl Invite {
    /// Which session this is, the same also with a new code.
    pub fn session(&self) -> String {
        crate::tablet::hex(&self.room)
    }

    pub fn link(&self) -> String {
        let mut b = Vec::with_capacity(104);
        b.extend(self.room);
        b.extend(self.host_key);
        b.extend(self.secret);
        b.extend(self.code.as_bytes());
        format!("{}/#vl1.{}", self.base, base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b))
    }

    pub fn is(link: &str) -> bool {
        link.contains("#vl1.")
    }

    pub fn read(link: &str) -> Result<Self, String> {
        let bad = || "That invite link isn't complete. Copy all of it.".to_owned();
        let (base, rest) = link.trim().split_once("#vl1.").ok_or_else(bad)?;
        let b = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(rest.trim()).map_err(|_| bad())?;
        if b.len() != 104 || !b[96..].iter().all(u8::is_ascii_alphanumeric) {
            return Err(bad());
        }
        let part = |n: usize| -> [u8; 32] { b[n * 32..n * 32 + 32].try_into().unwrap() };
        Ok(Self { base: tidy_base(base)?, room: part(0), host_key: part(1), secret: part(2), code: String::from_utf8_lossy(&b[96..]).into_owned() })
    }
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(base: &str, path: &str, headers: &[(&'static str, String)]) -> Result<Ws, (u16, String)> {
    let e = |m: &str| (0, m.to_owned());
    let mut r = format!("{}{path}", base.replacen("http", "ws", 1)).into_client_request().map_err(|_| e("Bad relay address."))?;
    for (k, v) in headers {
        r.headers_mut().insert(*k, v.parse().map_err(|_| e("The relay's key has characters that can't be used."))?);
    }
    let config = WebSocketConfig::default().max_message_size(Some(128 << 10)).max_frame_size(Some(128 << 10));
    match tokio::time::timeout(CONNECT, tokio_tungstenite::connect_async_with_config(r, Some(config), true)).await {
        Err(_) => Err(e("The relay doesn't answer.")),
        Ok(Ok((ws, _))) => Ok(ws),
        Ok(Err(tungstenite::Error::Http(r))) => {
            let s = r.status().as_u16();
            Err((s, match s {
                401 => "The relay wants its key, or the key is wrong.".into(),
                404 => "The host isn't there now, or has made a new invite link.".into(),
                429 | 1015 => "The relay's free allowance is used up for today.".into(),
                503 => "The session is full.".into(),
                _ => format!("The relay answered {s}."),
            }))
        }
        Ok(Err(_)) => Err(e("Can't reach the relay.")),
    }
}

/// Sends what comes through the channel, with pings between.
/// `count`: the host's line, which counts what it sends too.
fn writer(mut out: futures_util::stream::SplitSink<Ws, Message>, mut rx: mpsc::Receiver<Message>, count: Option<Arc<HostSide>>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut ping = tokio::time::interval(PING);
        loop {
            let m = tokio::select! {
                m = rx.recv() => match m { Some(m) => m, None => break },
                _ = ping.tick() => Message::text("ping"),
            };
            if let (Some(h), Message::Binary(b)) = (&count, &m) {
                let mut l = h.line.lock().unwrap();
                l.messages += 1;
                l.bytes += b.len() as u64;
            }
            if out.send(m).await.is_err() {
                return;
            }
        }
        let _ = out.close().await;
    })
}

/// A sealed line after the greeting.
struct Sealed {
    noise: StatelessTransportState,
    /// Counts what was sealed. Held while a whole message goes out, so its pieces stay in order.
    sent: tokio::sync::Mutex<u64>,
}

impl Sealed {
    fn open(&self, n: &mut u64, sealed: &[u8]) -> Option<Vec<u8>> {
        let mut out = vec![0; sealed.len()];
        let len = self.noise.read_message(*n, sealed, &mut out).ok()?;
        *n += 1;
        out.truncate(len);
        Some(out)
    }

    /// One request or answer, in pieces: its number, whether more follows, and the text.
    async fn send(&self, id: u32, whole: &[u8], wrap: impl Fn(Vec<u8>) -> Message, tx: &mpsc::Sender<Message>) -> Result<(), ()> {
        let mut n = self.sent.lock().await;
        let mut pieces = whole.chunks(PIECE).peekable();
        while let Some(p) = pieces.next() {
            let mut plain = Vec::with_capacity(p.len() + 5);
            plain.extend(id.to_be_bytes());
            plain.push(pieces.peek().is_some() as u8);
            plain.extend(p);
            let mut out = vec![0; plain.len() + 16];
            let len = self.noise.write_message(*n, &plain, &mut out).map_err(|_| ())?;
            *n += 1;
            out.truncate(len);
            tx.send(wrap(out)).await.map_err(|_| ())?;
        }
        Ok(())
    }
}

/// Puts pieces together. `Err`: too much, or not in our form.
#[derive(Default)]
struct Pieces(HashMap<u32, Vec<u8>>);

impl Pieces {
    fn add(&mut self, plain: &[u8]) -> Result<Option<(u32, Vec<u8>)>, ()> {
        let (head, text) = plain.split_at_checked(5).ok_or(())?;
        let id = u32::from_be_bytes(head[..4].try_into().unwrap());
        if !self.0.contains_key(&id) && self.0.len() >= PARTS {
            return Err(());
        }
        let have = self.0.entry(id).or_default();
        if have.len() + text.len() > LONGEST {
            return Err(());
        }
        have.extend(text);
        Ok(if head[4] == 0 { self.0.remove(&id).map(|w| (id, w)) } else { None })
    }
}

#[derive(Serialize, Deserialize)]
struct Ask {
    /// GET when there is nothing to send.
    get: bool,
    path: String,
    #[serde(default)]
    token: String,
}

fn with_head(head: &impl Serialize, body: &[u8]) -> Vec<u8> {
    let mut v = serde_json::to_vec(head).unwrap_or_default();
    v.push(b'\n');
    v.extend(body);
    v
}

fn split_head(whole: &[u8]) -> Option<(&[u8], &[u8])> {
    let n = whole.iter().take(2000).position(|b| *b == b'\n')?;
    Some((&whole[..n], &whole[n + 1..]))
}

// ------------------------------------------------------------------ host

#[derive(Debug, Clone, Default, Serialize)]
pub struct Line {
    pub connected: bool,
    pub error: String,
    /// Messages both ways, for how much of the free allowance a session takes.
    pub messages: u64,
    pub bytes: u64,
}

/// Secrets with which members who are already in come back, also after a new invite link.
pub type Known = Arc<dyn Fn() -> Vec<[u8; 32]> + Send + Sync>;

/// The secret that a member and the host both make from the member's token.
pub fn comes_back(token: &str) -> [u8; 32] {
    Sha256::new().chain_update(b"VerseLink squad comes back\n").chain_update(token).finalize().into()
}

struct HostSide {
    known: Known,
    base: String,
    /// The relay's own key, if its owner set one.
    relay_key: String,
    /// Shows the relay that the room is ours. The room is its fingerprint.
    room_key: String,
    room: [u8; 32],
    private: Vec<u8>,
    public: [u8; 32],
    secret: Mutex<[u8; 32]>,
    app: Router,
    line: Mutex<Line>,
}

/// The host's end of the relay. Dropping it ends it.
pub struct RelayHost {
    side: Arc<HostSide>,
    task: JoinHandle<()>,
}

struct Member {
    since: Instant,
    sealed: Option<Arc<Sealed>>,
    got: u64,
    pieces: Pieces,
    running: Arc<AtomicUsize>,
    who: Peer,
}

fn to_member(n: u32, what: u8, body: &[u8]) -> Message {
    let mut v = Vec::with_capacity(body.len() + 5);
    v.push(what);
    v.extend(n.to_be_bytes());
    v.extend(body);
    Message::binary(v)
}

fn noise() -> snow::Builder<'static> {
    snow::Builder::new(NOISE.parse().expect("a known pattern"))
}

impl HostSide {
    async fn join(&self) -> Result<Ws, (u16, String)> {
        let mut h = vec![("Authorization", format!("Bearer {}", self.room_key))];
        if !self.relay_key.is_empty() {
            h.push(("X-Relay-Key", self.relay_key.clone()));
        }
        connect(&self.base, &format!("/v1/host/{}", hex(&self.room)), &h).await
    }

    /// Reads a hello. Fails unless they have the invite as it is now, or are a member.
    fn greet(&self, hello: &[u8]) -> Option<(snow::HandshakeState, Vec<u8>)> {
        let now = *self.secret.lock().unwrap();
        std::iter::once(now).chain((self.known)()).find_map(|secret| {
            let mut g = noise().local_private_key(&self.private).ok()?.psk(0, &secret).ok()?.prologue(PROLOGUE).ok()?.build_responder().ok()?;
            let mut text = vec![0; hello.len()];
            let len = g.read_message(hello, &mut text).ok()?;
            text.truncate(len);
            Some((g, text))
        })
    }

    /// Handles what a member sent. `Err`: close their line.
    fn take(self: &Arc<Self>, n: u32, m: &mut Member, body: &[u8], tx: &mpsc::Sender<Message>) -> Result<(), ()> {
        let Some(sealed) = m.sealed.clone() else {
            let (mut g, hello) = self.greet(body).ok_or(())?;
            let name: String = String::from_utf8_lossy(&hello).chars().filter(char::is_ascii_hexdigit).take(12).collect();
            m.who = Peer(format!("the invite link ({name})"));
            let mut out = vec![0; 128];
            let len = g.write_message(&[], &mut out).map_err(|_| ())?;
            m.sealed = Some(Arc::new(Sealed { noise: g.into_stateless_transport_mode().map_err(|_| ())?, sent: Default::default() }));
            return tx.try_send(to_member(n, DATA, &out[..len])).map_err(|_| ());
        };
        let plain = sealed.open(&mut m.got, body).ok_or(())?;
        let Some((id, whole)) = m.pieces.add(&plain)? else { return Ok(()) };
        if m.running.fetch_add(1, Relaxed) >= RUNNING {
            return Err(());
        }
        let (app, who, running, tx) = (self.app.clone(), m.who.clone(), m.running.clone(), tx.clone());
        tokio::spawn(hostcost::timed(Job::Squad, async move {
            let (status, body) = answer(app, who, whole).await;
            let _ = sealed.send(id, &with_head(&json!({ "status": status }), &body), |b| to_member(n, DATA, &b), &tx).await;
            running.fetch_sub(1, Relaxed);
        }));
        Ok(())
    }

    async fn run(self: Arc<Self>, first: Ws) {
        let mut ws = Some(first);
        let mut wait = 2;
        loop {
            let got = match ws.take() {
                Some(w) => Ok(w),
                None => self.join().await,
            };
            match got {
                Ok(w) => {
                    {
                        let mut l = self.line.lock().unwrap();
                        (l.connected, l.error) = (true, String::new());
                    }
                    let since = Instant::now();
                    self.serve(w).await;
                    let mut l = self.line.lock().unwrap();
                    (l.connected, l.error) = (false, "The relay's line broke. Connecting again.".into());
                    if since.elapsed() > Duration::from_secs(60) {
                        wait = 2;
                    }
                }
                Err((_, e)) => self.line.lock().unwrap().error = e,
            }
            tokio::time::sleep(Duration::from_secs(wait)).await;
            wait = (wait * 2).min(60);
        }
    }

    async fn serve(self: &Arc<Self>, ws: Ws) {
        let (out, mut input) = ws.split();
        let (tx, rx) = mpsc::channel(64);
        let w = writer(out, rx, Some(self.clone()));
        let mut members: HashMap<u32, Member> = HashMap::new();
        while let Ok(Some(Ok(m))) = tokio::time::timeout(SILENT, input.next()).await {
            let b = match m {
                Message::Binary(b) if b.len() >= 5 => b,
                Message::Close(_) => break,
                _ => continue,
            };
            {
                let mut l = self.line.lock().unwrap();
                l.messages += 1;
                l.bytes += b.len() as u64;
            }
            let n = u32::from_be_bytes(b[1..5].try_into().unwrap());
            members.retain(|k, m| {
                let keep = m.sealed.is_some() || m.since.elapsed() < GREETING;
                if !keep {
                    let _ = tx.try_send(to_member(*k, CLOSE, &[]));
                }
                keep
            });
            match b[0] {
                OPEN => {
                    members.insert(n, Member { since: Instant::now(), sealed: None, got: 0, pieces: Default::default(), running: Default::default(), who: Peer(String::new()) });
                }
                DATA => {
                    if members.get_mut(&n).is_some_and(|m| self.take(n, m, &b[5..], &tx).is_err()) {
                        members.remove(&n);
                        let _ = tx.try_send(to_member(n, CLOSE, &[]));
                    }
                }
                CLOSE => {
                    members.remove(&n);
                }
                _ => {}
            }
        }
        w.abort();
    }
}

/// Runs a member's request through the squad's own server code.
async fn answer(app: Router, who: Peer, whole: Vec<u8>) -> (u16, Vec<u8>) {
    let bad = (400, br#"{"error":"Bad request"}"#.to_vec());
    let Some((head, body)) = split_head(&whole) else { return bad };
    let Ok(ask) = serde_json::from_slice::<Ask>(head) else { return bad };
    let r = http::Request::builder()
        .method(if ask.get { "GET" } else { "POST" })
        .uri(&ask.path)
        .header("authorization", format!("Bearer {}", ask.token))
        .header("content-type", "application/json")
        .extension(ConnectInfo(who))
        .body(axum::body::Body::from(body.to_vec()));
    let Ok(r) = r else { return bad };
    let Ok(r) = app.oneshot(r).await;
    let status = r.status().as_u16();
    (status, axum::body::to_bytes(r.into_body(), LONGEST - 2048).await.map(|b| b.to_vec()).unwrap_or_default())
}

impl RelayHost {
    pub async fn start(base: &str, relay_key: &str, app: Router, known: Known) -> Result<Self, String> {
        let room_key = hex(&random32());
        let keys = noise().generate_keypair().map_err(|_| "Couldn't make a key.".to_owned())?;
        let side = Arc::new(HostSide {
            known,
            base: tidy_base(base)?,
            relay_key: relay_key.trim().to_owned(),
            room: Sha256::digest(room_key.as_bytes()).into(),
            room_key,
            private: keys.private,
            public: keys.public.try_into().map_err(|_| "Couldn't make a key.".to_owned())?,
            secret: Mutex::new(random32()),
            app,
            line: Mutex::new(Line { connected: true, ..Default::default() }),
        });
        let first = side.join().await.map_err(|(_, e)| e)?;
        Ok(Self { task: tokio::spawn(hostcost::timed(Job::Squad, side.clone().run(first))), side })
    }

    pub fn invite(&self, code: &str) -> Invite {
        let s = &self.side;
        Invite { base: s.base.clone(), room: s.room, host_key: s.public, secret: *s.secret.lock().unwrap(), code: code.to_owned() }
    }

    /// Old invite links stop working. Members who are in stay in.
    pub fn renew(&self) {
        *self.side.secret.lock().unwrap() = random32();
    }

    pub fn line(&self) -> Line {
        self.side.line.lock().unwrap().clone()
    }
}

impl Drop for RelayHost {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Whether a relay is there and lets this player host.
pub async fn test(base: &str, relay_key: &str) -> Result<(), String> {
    is_relay(base).await?;
    RelayHost::start(base, relay_key, Router::new(), Arc::new(Vec::new)).await.map(|_| ())
}

/// Looks at the address first, so that a mistake in the setup gets a helpful answer.
async fn is_relay(base: &str) -> Result<(), String> {
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(CONNECT).build().map_err(|e| e.to_string())?;
    let r = http.get(base).header("Accept", "application/json").send().await.map_err(|_| "Can't reach that address. A new relay can take a few minutes to start, so check it and try again.")?;
    let (code, body) = (r.status().as_u16(), r.bytes().await.unwrap_or_default());
    match code {
        300..=399 | 401 | 403 => Err("Something stands in front of the relay. In Cloudflare, turn off Cloudflare Access for it.".into()),
        429 => Err("The relay's free allowance is used up for today.".into()),
        _ if serde_json::from_slice::<serde_json::Value>(&body).is_ok_and(|v| v["relay"] == "verselink") => Ok(()),
        _ => Err("There is no VerseLink relay at that address. Check that you copied the one ending in workers.dev, and that Cloudflare says it is deployed.".into()),
    }
}

// ------------------------------------------------------------------ member

type Pending = Arc<Mutex<HashMap<u32, oneshot::Sender<(u16, Vec<u8>)>>>>;

struct Conn {
    sealed: Arc<Sealed>,
    tx: mpsc::Sender<Message>,
    pending: Pending,
    alive: Arc<AtomicBool>,
    tasks: [JoinHandle<()>; 2],
}

impl Drop for Conn {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

/// A member's end. Connects again by itself when it is needed.
pub struct RelayMember {
    invite: Invite,
    /// Once they are in: what they come back with.
    back: OnceLock<[u8; 32]>,
    conn: tokio::sync::Mutex<(Option<Arc<Conn>>, Option<(Instant, String)>)>,
    next: AtomicU32,
}

/// Tells the host that a second try comes from the same app. New at every start.
fn this_app() -> &'static str {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(|| hex(&random32()[..6]))
}

impl RelayMember {
    pub fn new(invite: Invite) -> Self {
        Self { invite, back: OnceLock::new(), conn: Default::default(), next: AtomicU32::new(1) }
    }

    async fn open(&self) -> Result<Conn, String> {
        let i = &self.invite;
        let lost = || "The host didn't accept the invite link. Ask for a new one.".to_owned();
        let mut g = noise().remote_public_key(&i.host_key).and_then(|b| b.psk(0, self.back.get().unwrap_or(&i.secret))).and_then(|b| b.prologue(PROLOGUE)).and_then(|b| b.build_initiator()).map_err(|_| lost())?;
        let ws = connect(&i.base, &format!("/v1/join/{}", hex(&i.room)), &[]).await.map_err(|(_, e)| e)?;
        let (mut out, mut input) = ws.split();
        let mut hello = vec![0; 256];
        let len = g.write_message(this_app().as_bytes(), &mut hello).map_err(|_| lost())?;
        hello.truncate(len);
        out.send(Message::binary(hello)).await.map_err(|_| lost())?;
        let reply = tokio::time::timeout(CONNECT, async {
            loop {
                match input.next().await {
                    Some(Ok(Message::Binary(b))) => return Some(b),
                    Some(Ok(Message::Text(_) | Message::Ping(_) | Message::Pong(_))) => {}
                    _ => return None,
                }
            }
        });
        let reply = reply.await.map_err(|_| "The host doesn't answer.".to_owned())?.ok_or_else(lost)?;
        g.read_message(&reply, &mut vec![0; reply.len()]).map_err(|_| lost())?;
        let sealed = Arc::new(Sealed { noise: g.into_stateless_transport_mode().map_err(|_| lost())?, sent: Default::default() });
        let (tx, rx) = mpsc::channel(64);
        let (pending, alive) = (Pending::default(), Arc::new(AtomicBool::new(true)));
        let reader = tokio::spawn({
            let (sealed, pending, alive) = (sealed.clone(), pending.clone(), alive.clone());
            async move {
                let (mut n, mut pieces) = (0, Pieces::default());
                while let Ok(Some(Ok(m))) = tokio::time::timeout(SILENT, input.next()).await {
                    let b = match m {
                        Message::Binary(b) => b,
                        Message::Close(_) => break,
                        _ => continue,
                    };
                    let Some(plain) = sealed.open(&mut n, &b) else { break };
                    let Ok(done) = pieces.add(&plain) else { break };
                    if let Some((id, whole)) = done {
                        let a = split_head(&whole).and_then(|(h, b)| Some((serde_json::from_slice::<serde_json::Value>(h).ok()?["status"].as_u64()? as u16, b.to_vec())));
                        if let (Some(a), Some(to)) = (a, pending.lock().unwrap().remove(&id)) {
                            let _ = to.send(a);
                        }
                    }
                }
                alive.store(false, Relaxed);
                pending.lock().unwrap().clear();
            }
        });
        Ok(Conn { sealed, tasks: [writer(out, rx, None), reader], tx, pending, alive })
    }

    pub fn is_in(&self, token: &str) {
        let _ = self.back.set(comes_back(token));
    }

    async fn conn(&self) -> Result<Arc<Conn>, String> {
        let mut c = self.conn.lock().await;
        if let Some(c) = c.0.as_ref().filter(|c| c.alive.load(Relaxed)) {
            return Ok(c.clone());
        }
        // Several things ask at once: one failed try answers all of them for a moment.
        if let Some((_, e)) = c.1.as_ref().filter(|(t, _)| t.elapsed() < Duration::from_secs(4)) {
            return Err(e.clone());
        }
        match self.open().await {
            Ok(new) => {
                *c = (Some(Arc::new(new)), None);
                Ok(c.0.clone().unwrap())
            }
            Err(e) => {
                *c = (None, Some((Instant::now(), e.clone())));
                Err(e)
            }
        }
    }

    pub async fn ask(&self, path: &str, token: Option<&str>, body: Option<Vec<u8>>, longest: Duration) -> Result<(u16, Vec<u8>), String> {
        let c = self.conn().await?;
        let id = self.next.fetch_add(1, Relaxed);
        let (done, wait) = oneshot::channel();
        c.pending.lock().unwrap().insert(id, done);
        let whole = with_head(&Ask { get: body.is_none(), path: path.to_owned(), token: token.unwrap_or_default().to_owned() }, body.as_deref().unwrap_or_default());
        let r = tokio::time::timeout(longest, async {
            c.sealed.send(id, &whole, Message::binary, &c.tx).await.ok()?;
            wait.await.ok()
        });
        let r = r.await;
        c.pending.lock().unwrap().remove(&id);
        match r {
            Ok(Some(a)) => Ok(a),
            Ok(None) => Err("The line to the host broke. Connecting again.".into()),
            Err(_) => Err("The host doesn't answer.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites_and_addresses() {
        for (a, b) in [("verselink-relay.me.workers.dev/", "https://verselink-relay.me.workers.dev"), (" https://r.example/x?y ", "https://r.example"), ("http://127.0.0.1:8790", "http://127.0.0.1:8790")] {
            assert_eq!(tidy_base(a).unwrap(), b);
        }
        for a in ["", "http://r.example", "ftp://r.example", "https://", "https://me:pw@r.example", "https://relay"] {
            assert!(tidy_base(a).is_err(), "{a}");
        }
        let i = Invite { base: "https://r.example".into(), room: [1; 32], host_key: [2; 32], secret: [3; 32], code: "ABCD2345".into() };
        let l = i.link();
        assert!(Invite::is(&l) && Invite::read(&format!(" {l}\n")).unwrap() == i);
        assert!(!Invite::is("100.64.1.2:8643"));
        for bad in [&l[..l.len() - 3], "https://r.example/#vl1.", "http://evil.example/#vl1.AAAA", "x"] {
            assert!(Invite::read(bad).is_err());
        }
    }

    #[test]
    fn pieces_are_put_together_within_limits() {
        let mut p = Pieces::default();
        assert_eq!(p.add(&[0, 0, 0, 1, 1, 7]), Ok(None));
        assert_eq!(p.add(&[0, 0, 0, 2, 0, 9]), Ok(Some((2, vec![9]))));
        assert_eq!(p.add(&[0, 0, 0, 1, 0, 8]), Ok(Some((1, vec![7, 8]))));
        assert_eq!(p.add(&[0, 0]), Err(()));
        for n in 0..PARTS as u8 {
            assert_eq!(p.add(&[0, 0, 1, n, 1]), Ok(None));
        }
        assert_eq!(p.add(&[0, 0, 2, 0, 1]), Err(()));
        let mut p = Pieces::default();
        let big = [&[0, 0, 0, 1, 1][..], &vec![0; PIECE]].concat();
        assert!((0..30).any(|_| p.add(&big).is_err()));
    }

    /// Against the relay's own code: in relay/, `npx wrangler dev --port 8790`, and the same on 8791 with
    /// `--var HOST_KEY:sesame`. Then `cargo test -p scdash-core -- --ignored through_the_relay`.
    #[tokio::test]
    #[ignore = "needs the relay running on this PC"]
    async fn through_the_relay() {
        use super::super::{LookError, SquadHost, SquadMember, WAITING};
        use crate::{org::StatusInput, radio::Sent};
        const R: &str = "http://127.0.0.1:8790";
        let start = |ask| SquadHost::start("Wing", "Hosty", &[], 0, ask, Some((R, "")));
        let st = |note: &str| StatusInput { activity: "Mining".into(), note: note.into(), ..Default::default() };
        let h = start(true).await.unwrap();
        assert_eq!(h.port, 0);
        let (link, line) = h.relay().unwrap();
        assert!(line.connected && link.starts_with("http://127.0.0.1:8790/#vl1."));
        // The host lets them in, by the same rules as everywhere.
        assert_eq!(SquadMember::join(&link, "", "Viper").await.err().unwrap(), WAITING);
        assert_eq!(h.door()["waiting"][0]["handle"], "Viper");
        assert!(h.door()["waiting"][0]["from"].as_str().unwrap().starts_with("the invite link ("));
        assert!(h.answer(h.door()["waiting"][0]["id"].as_str().unwrap(), true));
        let m = SquadMember::join(&link, "", "Viper").await.unwrap();
        m.set_status(&st("hello")).await.unwrap();
        assert!(h.state().members.iter().any(|x| x.status.note == "hello"));
        // Twenty seconds of voice in one go, and the answer held until somebody speaks.
        let got = Arc::new(AtomicUsize::new(0));
        let g = got.clone();
        h.on_talk(Arc::new(move |who, _: Sent, sound| { assert_eq!(who, "Viper"); g.store(sound.len(), Relaxed); Box::pin(async { Ok(()) }) }));
        h.set_radio(true, false);
        let sent: Sent = serde_json::from_value(json!({ "id": "x" })).unwrap_or_default();
        m.radio_link().talk(&sent, &vec![0.1; 320_000]).await.unwrap();
        assert_eq!(got.load(Relaxed), 320_000);
        let l = m.radio_link();
        let n = l.heard(None, crate::squad::Wants::App).await.unwrap().0;
        let waits = tokio::spawn(async move { l.heard(n, crate::squad::Wants::App).await });
        tokio::time::sleep(Duration::from_millis(500)).await;
        h.voice().tell(json!({ "name": "Boss" }));
        assert_eq!(waits.await.unwrap().unwrap().1[0]["name"], "Boss");
        // A new link ends the old one, not those who are in, also when their line breaks.
        h.set_door(Some(false), None);
        h.renew_code();
        assert!(SquadMember::join(&link, "", "Late").await.err().unwrap().contains("invite link"));
        let super::super::Way::Relay(r) = &m.way else { panic!() };
        *r.conn.lock().await = (None, None);
        assert!(m.radio_link().heard(None, crate::squad::Wants::App).await.is_ok());
        let new = h.relay().unwrap().0;
        assert_ne!(new, link);
        let m2 = SquadMember::join(&new, "", "Two").await.unwrap();
        assert_eq!(h.state().members.len(), 3);
        // Removed: they don't get back in with what they have.
        assert!(h.kick(&m2.id));
        assert_eq!(m2.radio_link().heard(None, crate::squad::Wants::App).await, Err(LookError::Never));
        // Somebody with the link but the wrong host key, wrong secret, or rubbish.
        let mut i = Invite::read(&new).unwrap();
        i.host_key[0] ^= 1;
        assert!(SquadMember::join(&i.link(), "", "X").await.is_err());
        let i = Invite::read(&new).unwrap();
        let path = format!("/v1/join/{}", hex(&i.room));
        for bad in [vec![], vec![0; 3], vec![7; 60_000], vec![1; 100_000]] {
            let mut ws = connect(R, &path, &[]).await.unwrap();
            ws.send(Message::binary(bad)).await.unwrap();
            let end = tokio::time::timeout(Duration::from_secs(5), async { while let Some(Ok(m)) = ws.next().await { if m.is_close() { break } } }).await;
            assert!(end.is_ok());
        }
        // A flood is cut off by the relay.
        let mut cut = false;
        for _ in 0..8 {
            cut |= r.ask("/squad/nothing", None, Some(vec![0; 900_000]), Duration::from_secs(10)).await.is_err();
        }
        assert!(cut);
        // Nobody takes the room, or comes from a web page.
        let e = connect(R, &format!("/v1/host/{}", hex(&i.room)), &[("Authorization", format!("Bearer {}", "a".repeat(64)))]).await.err().unwrap();
        assert_eq!(e.0, 403);
        assert_eq!(connect(R, &path, &[("Origin", "https://evil.example".into())]).await.err().unwrap().0, 403);
        assert_eq!(connect(R, "/v1/join/abc", &[]).await.err().unwrap().0, 404);
        // The member still works after all that.
        tokio::time::sleep(Duration::from_secs(2)).await;
        m.set_status(&st("still here")).await.unwrap();
        // The host's line breaks: it connects again, and so do members.
        let side = h.relay.as_ref().unwrap().side.clone();
        let other = side.join().await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        drop(other);
        tokio::time::sleep(Duration::from_secs(8)).await;
        assert!(h.relay().unwrap().1.connected);
        m.set_status(&st("back")).await.unwrap();
        assert!(h.state().members.iter().any(|x| x.status.note == "back"));
        println!("{:?}", h.relay().unwrap().1);
        h.stop();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(m.set_status(&st("gone")).await.is_err());
        // A relay with a key.
        const K: &str = "http://127.0.0.1:8791";
        assert!(test(K, "").await.unwrap_err().contains("key"));
        assert!(test(K, "wrong").await.unwrap_err().contains("key"));
        test(K, "sesame").await.unwrap();
        assert!(test("http://127.0.0.1:1", "").await.is_err());
    }
}
