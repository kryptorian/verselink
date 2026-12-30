//! What stands between the squad port and everybody else: only the networks the host picked, only
//! callers from a home network or Tailscale, a limit on connections, requests and wrong join codes,
//! and the host's word on who comes in.

use std::{
    collections::{HashMap, VecDeque},
    future::{poll_fn, Future},
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, Request, State},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use serde::Serialize;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
    time::Sleep,
};

const PER_PEER: usize = 16;
const IN_ALL: usize = 160;
/// A connection on which nothing arrives for this long is closed. Longer than any answer the host holds back.
const QUIET: Duration = Duration::from_secs(60);
/// Requests in a row, and per second after that, from one address.
const BURST: f64 = 120.0;
const PER_SECOND: f64 = 30.0;
const WRONG_CODES: usize = 5;
const WRONG_WINDOW: Duration = Duration::from_secs(600);
/// How long the host's yes, no or silence counts for somebody who asked to come in.
const KNOCK: Duration = Duration::from_secs(180);
const NO: Duration = Duration::from_secs(600);
const KNOCKS: usize = 8;
const KNOCKS_PER_PEER: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Tailscale,
    Home,
    Internet,
}

fn kind(ip: Ipv4Addr) -> Kind {
    let o = ip.octets();
    if o[0] == 100 && (64..128).contains(&o[1]) {
        Kind::Tailscale
    } else if ip.is_private() || ip.is_link_local() || ip.is_loopback() {
        Kind::Home
    } else {
        Kind::Internet
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Network {
    pub ip: Ipv4Addr,
    pub kind: Kind,
}

/// The networks this PC is on, Tailscale first.
pub fn networks() -> Vec<Network> {
    let mut out: Vec<Network> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.ip() {
            // 169.254.x.x: an adapter that isn't connected to anything.
            IpAddr::V4(ip) if !ip.is_link_local() => Some(Network { ip, kind: kind(ip) }),
            _ => None,
        })
        .collect();
    out.sort_by_key(|n| (n.kind as u8, n.ip));
    out.dedup_by_key(|n| n.ip);
    out
}

/// Where to listen. `None`: only on Tailscale, which encrypts.
pub fn pick(asked: Option<&[String]>, here: &[Network]) -> Result<Vec<IpAddr>, String> {
    let Some(asked) = asked else {
        let t: Vec<IpAddr> = here.iter().filter(|n| n.kind == Kind::Tailscale).map(|n| n.ip.into()).collect();
        return if t.is_empty() { Err("Pick the network your squad uses. Tailscale isn't running on this PC.".into()) } else { Ok(t) };
    };
    let mut out: Vec<IpAddr> = vec![];
    for a in asked {
        let ip: Ipv4Addr = a.parse().map_err(|_| "Bad request".to_owned())?;
        if !ip.is_loopback() {
            match here.iter().find(|n| n.ip == ip) {
                None => return Err(format!("This PC isn't on the network {ip} any more. Pick again.")),
                Some(n) if n.kind == Kind::Internet => return Err(format!("{ip} is open to the whole internet, so VerseLink doesn't host on it. Use Tailscale.")),
                _ => {}
            }
        }
        if !out.contains(&ip.into()) {
            out.push(ip.into());
        }
    }
    if out.is_empty() { Err("Pick at least one network to host on.".into()) } else { Ok(out) }
}

/// Callers straight from the internet (a forwarded port) aren't let in: that way isn't encrypted.
fn near(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(ip) if kind(ip) != Kind::Internet)
}

type Counts = Arc<Mutex<HashMap<IpAddr, usize>>>;

/// Counts one open connection for as long as it lives.
struct Seat(Counts, IpAddr);

impl Seat {
    fn take(counts: &Counts, ip: IpAddr) -> Option<Self> {
        let mut c = counts.lock().unwrap();
        if c.values().sum::<usize>() >= IN_ALL || c.get(&ip).is_some_and(|n| *n >= PER_PEER) {
            return None;
        }
        *c.entry(ip).or_default() += 1;
        Some(Self(counts.clone(), ip))
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut c = self.0.lock().unwrap();
        if let Some(n) = c.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                c.remove(&self.1);
            }
        }
    }
}

/// The squad port on each picked network.
pub struct Doors {
    listeners: Vec<TcpListener>,
    counts: Counts,
    port: u16,
}

impl Doors {
    /// Port 0 picks a free one, the same for all.
    pub async fn open(ips: &[IpAddr], mut port: u16) -> Result<Self, String> {
        let mut listeners = vec![];
        for ip in ips {
            let l = TcpListener::bind(SocketAddr::new(*ip, port)).await.map_err(|e| {
                if e.kind() == io::ErrorKind::AddrInUse { format!("Port {port} is already in use.") } else { format!("Couldn't open port {port} on {ip}: {e}") }
            })?;
            port = l.local_addr().map_err(|e| e.to_string())?.port();
            listeners.push(l);
        }
        if listeners.is_empty() {
            return Err("Pick at least one network to host on.".into());
        }
        Ok(Self { listeners, counts: Default::default(), port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl axum::serve::Listener for Doors {
    type Io = Line;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Line, SocketAddr) {
        loop {
            let got = poll_fn(|cx| {
                for l in &self.listeners {
                    if let Poll::Ready(r) = l.poll_accept(cx) {
                        return Poll::Ready(r);
                    }
                }
                Poll::Pending
            })
            .await;
            match got {
                Ok((tcp, from)) if near(from.ip()) => {
                    if let Some(seat) = Seat::take(&self.counts, from.ip()) {
                        return (Line { tcp, quiet: Box::pin(tokio::time::sleep(QUIET)), _seat: seat }, from);
                    }
                }
                Ok(_) => {}
                // Out of handles, or the network went away: don't spin.
                Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listeners[0].local_addr()
    }
}

pub struct Line {
    tcp: TcpStream,
    quiet: Pin<Box<Sleep>>,
    _seat: Seat,
}

impl AsyncRead for Line {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let r = Pin::new(&mut self.tcp).poll_read(cx, buf);
        if r.is_ready() {
            self.quiet.as_mut().reset(tokio::time::Instant::now() + QUIET);
        } else if self.quiet.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(io::ErrorKind::TimedOut.into()));
        }
        r
    }
}

impl AsyncWrite for Line {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.tcp).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_shutdown(cx)
    }
}

/// Who a request comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Peer(pub String);

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, Doors>> for Peer {
    fn connect_info(s: axum::serve::IncomingStream<'_, Doors>) -> Self {
        Peer(s.remote_addr().ip().to_string())
    }
}

/// Requests per caller.
#[derive(Clone, Default)]
pub struct Pace(Arc<Mutex<HashMap<Peer, (f64, Instant)>>>);

impl Pace {
    fn ok(&self, who: &Peer, now: Instant) -> bool {
        let mut m = self.0.lock().unwrap();
        if m.len() > 512 {
            m.retain(|_, (_, t)| now.duration_since(*t) < Duration::from_secs(30));
        }
        let (left, t) = m.entry(who.clone()).or_insert((BURST, now));
        *left = (*left + now.duration_since(*t).as_secs_f64() * PER_SECOND).min(BURST);
        *t = now;
        if *left < 1.0 {
            return false;
        }
        *left -= 1.0;
        true
    }
}

pub async fn pace(State(p): State<Pace>, ConnectInfo(who): ConnectInfo<Peer>, r: Request, next: Next) -> Response {
    if p.ok(&who, Instant::now()) { next.run(r).await } else { super::err(StatusCode::TOO_MANY_REQUESTS, "Too many requests. Wait a moment.") }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Word {
    Yes,
    No,
}

struct Knock {
    id: String,
    who: Peer,
    handle: String,
    word: Option<Word>,
    at: Instant,
}

/// Somebody at the door, for the host's page.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Waiting {
    pub id: String,
    pub handle: String,
    pub from: String,
}

#[derive(Debug, PartialEq)]
pub enum Entry {
    In,
    /// Whether they have only just asked.
    Wait(bool),
    Refused(&'static str),
    Slow(String),
}

/// Who may join.
#[derive(Default)]
pub struct Door {
    /// The host decides about each one.
    pub ask: bool,
    pub locked: bool,
    wrong: HashMap<Peer, VecDeque<Instant>>,
    knocks: Vec<Knock>,
}

/// Takes as long for a wrong code as for a right one.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

impl Door {
    pub fn new(ask: bool) -> Self {
        Self { ask, ..Default::default() }
    }

    pub fn enter(&mut self, who: &Peer, code: &str, right: &str, handle: &str, now: Instant) -> Entry {
        self.wrong.retain(|_, w| {
            w.retain(|t| now.duration_since(*t) < WRONG_WINDOW);
            !w.is_empty()
        });
        self.tidy(now);
        if let Some(w) = self.wrong.get(who).filter(|w| w.len() >= WRONG_CODES) {
            let left = WRONG_WINDOW.saturating_sub(now.duration_since(w[0])).as_secs().div_ceil(60).max(1);
            return Entry::Slow(format!("Too many wrong codes. Try again in {left} min."));
        }
        if !same(&code.trim().to_uppercase(), right) {
            self.wrong.entry(who.clone()).or_default().push_back(now);
            return Entry::Refused("Wrong join code.");
        }
        if self.locked {
            return Entry::Refused("The host has closed the session to new people.");
        }
        if !self.ask {
            return Entry::In;
        }
        if let Some(i) = self.knocks.iter().position(|k| k.who == *who && k.handle == handle) {
            return match self.knocks[i].word {
                Some(Word::Yes) => {
                    self.knocks.remove(i);
                    Entry::In
                }
                Some(Word::No) => Entry::Refused("The host didn't let you in."),
                None => {
                    self.knocks[i].at = now;
                    Entry::Wait(false)
                }
            };
        }
        let open = |k: &&Knock| k.word.is_none();
        if self.knocks.iter().filter(open).count() >= KNOCKS || self.knocks.iter().filter(|k| k.who == *who).count() >= KNOCKS_PER_PEER {
            return Entry::Slow("Too many people are waiting. Try again in a few minutes.".into());
        }
        self.knocks.push(Knock { id: super::random_hex(6), who: who.clone(), handle: handle.to_owned(), word: None, at: now });
        Entry::Wait(true)
    }

    fn tidy(&mut self, now: Instant) {
        self.knocks.retain(|k| now.duration_since(k.at) < if k.word == Some(Word::No) { NO } else { KNOCK });
    }

    pub fn waiting(&mut self, now: Instant) -> Vec<Waiting> {
        self.tidy(now);
        self.knocks.iter().filter(|k| k.word.is_none()).map(|k| Waiting { id: k.id.clone(), handle: k.handle.clone(), from: k.who.0.clone() }).collect()
    }

    pub fn answer(&mut self, id: &str, yes: bool, now: Instant) -> bool {
        self.tidy(now);
        let Some(k) = self.knocks.iter_mut().find(|k| k.id == id && k.word.is_none()) else { return false };
        (k.word, k.at) = (Some(if yes { Word::Yes } else { Word::No }), now);
        true
    }

    /// Addresses that tried wrong codes lately.
    pub fn guessers(&self) -> usize {
        self.wrong.values().filter(|w| w.len() >= WRONG_CODES).count()
    }

    /// A new code: whoever had the old one has to ask again.
    pub fn reset(&mut self) {
        self.knocks.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Peer {
        Peer(s.into())
    }

    #[test]
    fn networks_are_told_apart() {
        for (ip, k) in [("100.64.0.1", Kind::Tailscale), ("100.127.9.9", Kind::Tailscale), ("100.63.0.1", Kind::Internet), ("100.128.0.1", Kind::Internet), ("192.168.1.2", Kind::Home), ("10.1.1.1", Kind::Home), ("172.20.0.4", Kind::Home), ("8.8.8.8", Kind::Internet)] {
            assert_eq!(kind(ip.parse().unwrap()), k, "{ip}");
            assert_eq!(near(ip.parse().unwrap()), k != Kind::Internet);
        }
        assert!(!near("2001:db8::1".parse().unwrap()));
        let n = |ip: &str| Network { ip: ip.parse().unwrap(), kind: kind(ip.parse().unwrap()) };
        let here = [n("100.100.1.1"), n("192.168.1.2"), n("8.8.8.8")];
        let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(pick(None, &here).unwrap(), ["100.100.1.1".parse::<IpAddr>().unwrap()]);
        assert!(pick(None, &here[1..]).is_err());
        assert_eq!(pick(Some(&s(&["192.168.1.2", "192.168.1.2"])), &here).unwrap().len(), 1);
        for bad in [&[][..], &["0.0.0.0"], &["8.8.8.8"], &["192.168.1.3"], &["x"]] {
            assert!(pick(Some(&s(bad)), &here).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn guessing_codes_is_stopped() {
        let (mut d, t) = (Door::default(), Instant::now());
        for _ in 0..WRONG_CODES {
            assert_eq!(d.enter(&p("a"), "NOPE", "ABCD2345", "M", t), Entry::Refused("Wrong join code."));
        }
        // Now even the right one isn't taken from there, but others aren't held up.
        assert!(matches!(d.enter(&p("a"), "ABCD2345", "ABCD2345", "M", t), Entry::Slow(_)));
        assert_eq!(d.guessers(), 1);
        assert_eq!(d.enter(&p("b"), " abcd2345 ", "ABCD2345", "W", t), Entry::In);
        assert_eq!(d.enter(&p("a"), "ABCD2345", "ABCD2345", "M", t + WRONG_WINDOW), Entry::In);
    }

    #[test]
    fn the_host_decides_who_comes_in() {
        let (mut d, t) = (Door { ask: true, ..Default::default() }, Instant::now());
        let c = "ABCD2345";
        assert_eq!(d.enter(&p("a"), c, c, "Viper", t), Entry::Wait(true));
        assert_eq!(d.enter(&p("a"), c, c, "Viper", t), Entry::Wait(false));
        let w = d.waiting(t);
        assert_eq!((w.len(), w[0].handle.as_str(), w[0].from.as_str()), (1, "Viper", "a"));
        assert!(d.answer(&w[0].id, true, t) && !d.answer(&w[0].id, false, t));
        // The yes is for this one, once.
        assert_eq!(d.enter(&p("b"), c, c, "Viper", t), Entry::Wait(true));
        assert_eq!(d.enter(&p("a"), c, c, "Viper", t), Entry::In);
        assert_eq!(d.enter(&p("a"), c, c, "Viper", t), Entry::Wait(true));
        let id = d.waiting(t).into_iter().find(|w| w.from == "b").unwrap().id;
        assert!(d.answer(&id, false, t));
        assert_eq!(d.enter(&p("b"), c, c, "Viper", t + KNOCK), Entry::Refused("The host didn't let you in."));
        // Nobody fills the host's page.
        let mut d = Door { ask: true, ..Default::default() };
        for i in 0..KNOCKS_PER_PEER {
            assert_eq!(d.enter(&p("a"), c, c, &i.to_string(), t), Entry::Wait(true));
        }
        assert!(matches!(d.enter(&p("a"), c, c, "more", t), Entry::Slow(_)));
        for i in 0..20 {
            d.enter(&p(&i.to_string()), c, c, "x", t);
        }
        assert_eq!(d.waiting(t).len(), KNOCKS);
        assert!(d.waiting(t + KNOCK).is_empty());
        d.locked = true;
        assert!(matches!(d.enter(&p("z"), c, c, "x", t + KNOCK), Entry::Refused(_)));
    }

    #[test]
    fn requests_and_connections_are_limited() {
        let (pace, t) = (Pace::default(), Instant::now());
        assert_eq!((0..500).filter(|_| pace.ok(&p("a"), t)).count(), BURST as usize);
        assert!(pace.ok(&p("b"), t));
        assert_eq!((0..500).filter(|_| pace.ok(&p("a"), t + Duration::from_secs(1))).count(), PER_SECOND as usize);
        let c = Counts::default();
        let ip = |n: u8| IpAddr::V4(Ipv4Addr::new(10, 0, 0, n));
        let held: Vec<_> = (0..PER_PEER).map(|_| Seat::take(&c, ip(1)).unwrap()).collect();
        assert!(Seat::take(&c, ip(1)).is_none() && Seat::take(&c, ip(2)).is_some());
        drop(held);
        assert!(c.lock().unwrap().is_empty());
        let all: Vec<_> = (0..200).filter_map(|n| Seat::take(&c, ip(n))).collect();
        assert_eq!(all.len(), IN_ALL);
    }
}
