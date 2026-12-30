//! The player's own Discord bot (experimental): it sits in one voice channel while the player
//! wants it there and speaks the radio calls they trigger (radio.rs).
//!
//! VerseLink itself is the bot, so there is no server to rent. The player makes a free bot on
//! Discord's developer site and pastes its key. It asks Discord for no messages, unless the player
//! wants coordinates that people paste into that channel's chat (`Chat`): then everything else written
//! there is dropped right where it arrives. Normally the bot only speaks: it joins deafened and no
//! sound is decoded. With `Ears` it hears those people it is allowed to
//! hear (ears.rs), and shows in Discord that it listens. The voice connection, with the end-to-end
//! encryption Discord asks for, is songbird's (ISC licence).

use std::{
    collections::{HashMap, HashSet},
    num::NonZeroU64,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::nav::Pos;
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use songbird::{
    events::{context_data::Unopened, CoreEvent, EventContext},
    id::{ChannelId, GuildId, UserId},
    input::RawAdapter,
    driver::DecodeMode,
    Config, ConnectionInfo, Driver, Event, EventHandler,
};
use tokio::{sync::mpsc, task::JoinHandle};
use tokio_tungstenite::tungstenite::Message;

const API: &str = "https://discord.com/api/v10";
const GATEWAY: &str = "wss://gateway.discord.gg/?v=10&encoding=json";
/// Servers, and who is in which voice channel: the least that joining one needs. No messages.
const INTENTS: u64 = 1 | 1 << 7;
/// With `Chat`: that something was written, and what. Discord gives the second only to bots whose
/// owner switched it on; without it a bot still reads what mentions it.
const WRITTEN: u64 = 1 << 9;
const CONTENT: u64 = 1 << 15;
/// See the channel, connect, speak.
const PERMISSIONS: u64 = 1 << 10 | 1 << 20 | 1 << 21;
const JOIN_WAIT: Duration = Duration::from_secs(25);
const TRIES: u32 = 6;

/// A bot key as copied: no spaces, no "Bot " in front.
pub fn clean_key(t: &str) -> Result<String, String> {
    let t = t.trim().trim_matches('"').trim();
    let t = t.strip_prefix("Bot ").unwrap_or(t).trim();
    let ok = (50..=120).contains(&t.len()) && t.matches('.').count() == 2 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if ok { Ok(t.to_owned()) } else { Err("That doesn't look like a bot key. On Discord's developer site, open your bot, press Reset Token on the Bot page and copy the whole key.".into()) }
}

/// Discord's web address for asking about servers and channels.
pub struct Rest {
    base: String,
    client: reqwest::Client,
}

impl Rest {
    pub fn new(base: Option<&str>) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("DiscordBot (VerseLink, ", env!("CARGO_PKG_VERSION"), ")"))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { base: base.unwrap_or(API).to_owned(), client })
    }

    async fn get(&self, key: &str, path: &str) -> Result<Value, String> {
        let r = self.client.get(format!("{}{path}", self.base)).header("Authorization", format!("Bot {key}")).send().await.map_err(|_| "Couldn't reach Discord. Check your internet connection.".to_owned())?;
        match r.status().as_u16() {
            200 => r.json().await.map_err(|_| "Discord sent something unexpected.".into()),
            401 => Err("Discord doesn't accept this bot key. Press Reset Token on Discord's developer site and paste the new one.".into()),
            403 | 404 => Err("The bot can't see that server. Invite it again.".into()),
            429 => Err("Discord asks to wait a moment. Try again shortly.".into()),
            n => Err(format!("Discord answered with error {n}. Try again shortly.")),
        }
    }

    /// The bot's name, the link that invites it, and the servers it is on.
    pub async fn about(&self, key: &str) -> Result<Value, String> {
        let app = self.get(key, "/applications/@me").await?;
        let guilds = self.get(key, "/users/@me/guilds").await?;
        let id = app["id"].as_str().filter(|i| crate::radio::snowflake(i)).ok_or("Discord sent something unexpected.")?;
        let servers: Vec<Value> = guilds.as_array().into_iter().flatten().map(|g| json!({ "id": g["id"], "name": g["name"] })).collect();
        Ok(json!({
            "name": app["name"],
            "invite": format!("https://discord.com/oauth2/authorize?client_id={id}&scope=bot&permissions={PERMISSIONS}"),
            "servers": servers,
        }))
    }

    /// The voice channels of one server, in Discord's order.
    pub async fn channels(&self, key: &str, guild: &str) -> Result<Vec<Value>, String> {
        if !crate::radio::snowflake(guild) {
            return Err("Pick a server first.".into());
        }
        let all = self.get(key, &format!("/guilds/{guild}/channels")).await?;
        let mut list: Vec<&Value> = all.as_array().into_iter().flatten().filter(|c| c["type"] == 2).collect();
        list.sort_by_key(|c| c["position"].as_i64().unwrap_or(0));
        Ok(list.iter().map(|c| json!({ "id": c["id"], "name": c["name"] })).collect())
    }
}

// ---------------------------------------------------------------- the bot in the channel

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// "off", "connecting" or "on".
    pub phase: &'static str,
    pub error: String,
}

/// Somebody in the channel.
#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: u64,
    pub name: String,
    /// Their microphone is off in Discord, by themselves or by the server.
    pub muted: bool,
}

/// What comes from somebody's microphone right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sound {
    Quiet,
    Coming,
    /// For a while, but too quiet for speech.
    Faint,
    Speaking,
    /// It comes, but can't be opened.
    Shut(Unopened),
}

pub enum Noticed {
    /// Everybody in the bot's channel now, without bots. Sent whenever that changes.
    Here(Vec<Person>),
    /// One message, one channel at ears::RATE.
    Said(u64, Vec<f32>),
    /// Coordinates that somebody in the channel pasted into its chat, and the few words around them.
    Place(u64, Pos, String),
    /// A few written words from somebody in `Chat::asked`.
    Word(u64, String),
}

/// For a bot that takes coordinates from the channel's chat.
#[derive(Clone, Default)]
pub struct Chat {
    /// Discord lets this bot read only what mentions it.
    pub mentions: Arc<std::sync::atomic::AtomicBool>,
    /// The bot asked them something, or they share their position: a "yes" or "stop" of theirs counts.
    pub asked: Arc<Mutex<HashSet<u64>>>,
}

/// What of a written message is for the bot. Everything else goes no further than this.
fn wrote(d: &Value, people: &[Person], place: &Place, me: Option<NonZeroU64>, chat: &Chat) -> Option<Noticed> {
    let who = num(&d["author"]["id"])?;
    if num(&d["channel_id"]) != Some(place.channel.get()) || d["author"]["bot"] == true || !d["webhook_id"].is_null() || !people.iter().any(|p| p.id == who) {
        return None;
    }
    let text = d["content"].as_str().filter(|t| t.len() <= 600)?.replace('`', " ");
    let mention = |w: &str| me.is_some_and(|m| w == format!("<@{m}>") || w == format!("<@!{m}>"));
    let text = text.split_whitespace().filter(|w| !mention(w)).collect::<Vec<_>>().join(" ");
    if let Some((pos, words)) = crate::nav::pasted(&text) {
        return Some(Noticed::Place(who, pos, crate::radio::tidy(&words, 120)));
    }
    (text.split_whitespace().count() <= 6 && chat.asked.lock().unwrap().contains(&who)).then(|| Noticed::Word(who, crate::radio::tidy(&text, 60))).filter(|_| !text.is_empty())
}

/// For a bot that listens.
#[derive(Clone)]
pub struct Ears {
    /// Only their sound is kept, from the moment they are in here.
    pub may: Arc<Mutex<HashSet<u64>>>,
    pub tell: mpsc::UnboundedSender<Noticed>,
    /// The name people call, for the bot's status in Discord.
    pub name: String,
    /// Hears about every change of what comes from whom. Nobody: a stream without a known owner.
    pub sound: Arc<dyn Fn(Option<u64>, Sound) + Send + Sync>,
    /// How loud somebody is while they speak, ten times a second. Never the sound itself.
    pub loud: Arc<dyn Fn(u64, f32) + Send + Sync>,
    /// How often it came back because sound couldn't be opened.
    pub back: Arc<std::sync::atomic::AtomicU32>,
    pub chat: Option<Chat>,
}

type Told = Arc<dyn Fn(&Status) + Send + Sync>;

enum Ask {
    /// One channel of sound at this rate.
    Play(Vec<f32>, u32),
}

/// The bot while it is wanted in a channel. Dropping it makes it leave.
pub struct Bot {
    ask: mpsc::UnboundedSender<Ask>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    status: Arc<Mutex<Status>>,
    task: Option<JoinHandle<()>>,
}

impl Bot {
    /// Goes to the channel. `told` hears about every change.
    pub fn join(key: String, guild: &str, channel: &str, gateway: Option<String>, told: Told, ears: Option<Ears>) -> Result<Self, String> {
        let id = |s: &str| s.parse::<u64>().ok().and_then(NonZeroU64::new).ok_or("Pick a server and a voice channel first.");
        let mut place = Place { guild: id(guild)?, channel: id(channel)? };
        let status = Arc::new(Mutex::new(Status { phase: "connecting", error: String::new() }));
        let (ask, mut asked) = mpsc::unbounded_channel();
        let (stop, mut stopped) = tokio::sync::oneshot::channel();
        let st = status.clone();
        let gateway = gateway.unwrap_or_else(|| GATEWAY.to_owned());
        let task = tokio::spawn(async move {
            let set = |phase: &'static str, error: &str| {
                let new = Status { phase, error: error.to_owned() };
                *st.lock().unwrap() = new.clone();
                told(&new);
            };
            set("connecting", "");
            let mut tries = 0;
            loop {
                let mut on_since = None;
                let end = session(&key, &gateway, &mut place, ears.as_ref(), &mut asked, &mut stopped, &mut || {
                    on_since = Some(Instant::now());
                    set("on", "");
                })
                .await;
                match end {
                    End::Stop => return set("off", ""),
                    End::Give(why) => {
                        println!("[radio] bot stopped: {why}");
                        return set("off", &why);
                    }
                    End::Again(why) => {
                        println!("[radio] bot connection: {why}");
                        if on_since.is_some_and(|t: Instant| t.elapsed() > Duration::from_secs(60)) {
                            tries = 0;
                        }
                        tries += 1;
                        if tries >= TRIES {
                            return set("off", &why);
                        }
                        set("connecting", &why);
                    }
                }
                // Calls pressed while it was away are old news.
                while asked.try_recv().is_ok() {}
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(1 << tries.min(5))) => {}
                    _ = &mut stopped => return set("off", ""),
                }
            }
        });
        Ok(Self { ask, stop: Some(stop), status, task: Some(task) })
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    pub fn on(&self) -> bool {
        self.status.lock().unwrap().phase == "on"
    }

    /// Speaks this in the channel (one channel of sound).
    pub fn play(&self, sound: Vec<f32>, rate: u32) -> bool {
        self.on() && self.ask.send(Ask::Play(sound, rate)).is_ok()
    }

    /// Leaves the channel, and waits a moment until Discord knows.
    pub async fn leave(mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
        if let Some(t) = self.task.take() {
            let _ = tokio::time::timeout(Duration::from_secs(3), t).await;
        }
    }
}

struct Place {
    guild: NonZeroU64,
    channel: NonZeroU64,
}

enum End {
    Stop,
    /// It won't work without the player: the key, the invitation, a permission.
    Give(String),
    Again(String),
}

/// Tells the session when the voice connection is lost.
struct Lost(mpsc::UnboundedSender<Heard>);

#[async_trait::async_trait]
impl EventHandler for Lost {
    async fn act(&self, ctx: &EventContext<'_>) -> Option<Event> {
        if let EventContext::DriverDisconnect(d) = ctx {
            use songbird::events::context_data::DisconnectReason::*;
            // None and Requested: we left or moved.
            if !matches!(d.reason, None | Some(Requested) | Some(AttemptDiscarded)) {
                let _ = self.0.send(Heard::Lost(format!("{:?}", d.reason)));
            }
        }
        None
    }
}

/// Who is in which channel of the bot's server. Discord tells it when the bot arrives and at each change.
#[derive(Default)]
struct Room {
    at: HashMap<u64, u64>,
    names: HashMap<u64, String>,
    bots: HashSet<u64>,
    muted: HashSet<u64>,
}

impl Room {
    fn people(&self, channel: NonZeroU64) -> Vec<Person> {
        let mut l: Vec<Person> = self.at.iter().filter(|(u, c)| **c == channel.get() && !self.bots.contains(u)).map(|(u, _)| Person { id: *u, name: self.names.get(u).cloned().unwrap_or_else(|| "Somebody".into()), muted: self.muted.contains(u) }).collect();
        l.sort_by_key(|p| p.id);
        l
    }

    fn know(&mut self, member: &Value) {
        let u = &member["user"];
        let Some(id) = num(&u["id"]) else { return };
        if u["bot"] == true {
            self.bots.insert(id);
        }
        let name = [&member["nick"], &u["global_name"], &u["username"]].into_iter().filter_map(Value::as_str).map(|n| crate::radio::tidy(n, 24)).find(|n| n.chars().any(char::is_alphanumeric));
        if let Some(n) = name {
            self.names.insert(id, n);
        }
    }

    fn mic(&mut self, state: &Value) {
        let Some(u) = num(&state["user_id"]) else { return };
        if ["self_mute", "mute", "suppress"].iter().any(|k| state[k] == true) { self.muted.insert(u) } else { self.muted.remove(&u) };
    }

    /// True if somebody came into the bot's channel, left it, or switched their microphone.
    fn update(&mut self, what: &str, d: &Value, place: &Place, me: Option<NonZeroU64>) -> bool {
        let guild = if what == "GUILD_CREATE" { &d["id"] } else { &d["guild_id"] };
        if num(guild) != Some(place.guild.get()) {
            return false;
        }
        let before = self.people(place.channel);
        match what {
            "GUILD_CREATE" => {
                d["members"].as_array().into_iter().flatten().for_each(|m| self.know(m));
                d["voice_states"].as_array().into_iter().flatten().for_each(|s| self.mic(s));
                self.at = d["voice_states"].as_array().into_iter().flatten().filter_map(|s| Some((num(&s["user_id"])?, num(&s["channel_id"])?))).collect();
                // The whole list: also news when nobody is there any more after a break.
                return true;
            }
            "VOICE_STATE_UPDATE" => {
                self.know(&d["member"]);
                self.mic(d);
                let Some(u) = num(&d["user_id"]) else { return false };
                match num(&d["channel_id"]) {
                    Some(c) => self.at.insert(u, c),
                    None => self.at.remove(&u),
                };
                // The bot itself was moved: other people around it.
                if me.is_some_and(|m| m.get() == u) {
                    self.bots.insert(u);
                    return true;
                }
            }
            _ => return false,
        }
        self.people(place.channel) != before
    }
}

fn num(v: &Value) -> Option<u64> {
    v.as_str()?.parse().ok()
}

/// So long after the last packet somebody counts as quiet, in ticks of 20 ms.
const STILL: u32 = 20;
/// This much sound without a word in it is too quiet.
const FAINT: u32 = 100;
/// After so much speech that can't be opened, coming in anew gets new keys from Discord.
const DEAF: u32 = 250;
const BACKS: u32 = 3;
/// So often it is told how loud somebody speaks.
const BEAT: u32 = 5;

/// How somebody's sound has been lately.
struct Flow {
    /// Ticks since sound came, since one couldn't be opened, and since a word.
    came: u32,
    shut: u32,
    word: u32,
    why: Unopened,
    /// Ticks with sound since they were quiet, and packets since one could be opened.
    long: u32,
    lost: u32,
    /// The loudest of the last ticks with speech, and how many they are.
    peak: f32,
    beat: u32,
    told: Sound,
}

impl Default for Flow {
    fn default() -> Self {
        Self { came: STILL, shut: STILL, word: STILL, why: Unopened::Nobody, long: 0, lost: 0, peak: 0.0, beat: 0, told: Sound::Quiet }
    }
}

impl Flow {
    fn now(&self) -> Sound {
        match () {
            _ if self.shut < STILL && self.shut <= self.came => Sound::Shut(self.why),
            _ if self.came >= STILL => Sound::Quiet,
            _ if self.word < STILL => Sound::Speaking,
            _ if self.long > FAINT => Sound::Faint,
            _ => Sound::Coming,
        }
    }
}

#[derive(Default)]
struct Now {
    /// Which stream of sound is whose, as Discord says it.
    who: HashMap<u32, u64>,
    streams: HashMap<u32, crate::ears::Stream>,
    talk: HashMap<u64, crate::ears::Talk>,
    flow: HashMap<Option<u64>, Flow>,
}

/// Collects what the people it may hear say, and watches whose sound comes at all.
#[derive(Clone)]
struct Hears {
    ears: Ears,
    now: Arc<Mutex<Now>>,
    session: mpsc::UnboundedSender<Heard>,
}

impl Hears {
    fn tick(&self, now: &mut Now, arrived: &[songbird::events::context_data::Arrived]) {
        let may = self.ears.may.lock().unwrap().clone();
        let Now { who, streams, talk, flow } = now;
        for f in flow.values_mut() {
            (f.came, f.shut, f.word) = (f.came.saturating_add(1), f.shut.saturating_add(1), f.word.saturating_add(1));
        }
        let mut frames: HashMap<u32, Vec<(u16, Vec<u8>)>> = HashMap::new();
        for a in arrived {
            // The one whose key opened it, before what Discord said earlier.
            if let Some(u) = a.user {
                who.insert(a.ssrc, u);
            }
            let user = who.get(&a.ssrc).copied();
            let f = flow.entry(user).or_default();
            match &a.opus {
                Ok(o) => {
                    if o[..] != crate::ears::SILENCE {
                        f.came = 0;
                        f.lost = 0;
                    }
                    if user.is_some_and(|u| may.contains(&u)) {
                        frames.entry(a.ssrc).or_default().push((a.sequence, o.clone()));
                    }
                }
                Err(why) => {
                    (f.shut, f.why) = (0, *why);
                    f.lost += 1;
                    if f.lost == DEAF && self.ears.back.load(std::sync::atomic::Ordering::Relaxed) < BACKS {
                        self.ears.back.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let _ = self.session.send(Heard::Deaf);
                    }
                }
            }
        }
        // Nothing stays of those it may not hear.
        talk.retain(|u, _| may.contains(u));
        streams.retain(|s, _| who.get(s).is_some_and(|u| may.contains(u)));
        for s in frames.keys() {
            if !streams.contains_key(s) {
                streams.extend(crate::ears::Stream::new().map(|n| (*s, n)));
            }
        }
        for (ssrc, s) in streams.iter_mut() {
            let u = who[ssrc];
            let t = talk.entry(u).or_default();
            let f = flow.entry(Some(u)).or_default();
            for sound in s.tick(frames.remove(ssrc).unwrap_or_default()) {
                f.peak = f.peak.max((sound.iter().map(|x| x * x).sum::<f32>() / sound.len().max(1) as f32).sqrt());
                if let Some(said) = t.feed(&sound) {
                    let _ = self.ears.tell.send(Noticed::Said(u, said));
                }
            }
            if t.speaking() {
                f.word = 0;
                f.beat += 1;
                if f.beat >= BEAT {
                    (self.ears.loud)(u, f.peak);
                    (f.beat, f.peak) = (0, 0.0);
                }
            } else {
                (f.beat, f.peak) = (0, 0.0);
            }
        }
        for (u, f) in flow.iter_mut() {
            f.long = if f.came >= STILL { 0 } else { f.long + 1 };
            let mut is = f.now();
            // Not looked at, so nobody knows how loud it is.
            if is == Sound::Faint && !u.is_some_and(|u| may.contains(&u)) {
                is = Sound::Coming;
            }
            // Often Discord says a moment later whose sound it is.
            if u.is_none() && f.long < STILL * 2 && is != Sound::Quiet {
                continue;
            }
            if is != f.told {
                f.told = is;
                (self.ears.sound)(*u, is);
            }
        }
    }
}

#[async_trait::async_trait]
impl EventHandler for Hears {
    async fn act(&self, ctx: &EventContext<'_>) -> Option<Event> {
        let mut now = self.now.lock().unwrap();
        match ctx {
            EventContext::SpeakingStateUpdate(s) => {
                if let Some(u) = s.user_id {
                    now.who.insert(s.ssrc, u.0);
                }
            }
            EventContext::VoiceTick(t) => {
                let began = std::time::Instant::now();
                self.tick(&mut now, &t.arrived);
                crate::hostcost::busy(crate::hostcost::Job::Bot, began.elapsed());
            }
            _ => {}
        }
        None
    }
}

enum Heard {
    Connected,
    Failed(String),
    Lost(String),
    /// Somebody speaks, but nothing of it can be opened.
    Deaf,
}

fn driver(heard: &mpsc::UnboundedSender<Heard>, ears: Option<&Ears>) -> Driver {
    let c = Config::default().mix_mode(songbird::driver::MixMode::Mono).decode_mode(match ears {
        // ears::Stream turns it into sound.
        Some(_) => DecodeMode::Decrypt,
        None => DecodeMode::Pass,
    });
    // songbird's shared scheduler ends with the runtime that first used it, and each test has its own.
    #[cfg(test)]
    let c = c.scheduler(songbird::driver::Scheduler::new(Default::default()));
    let mut d = Driver::new(c);
    d.add_global_event(CoreEvent::DriverDisconnect.into(), Lost(heard.clone()));
    if let Some(e) = ears {
        let h = Hears { ears: e.clone(), now: Default::default(), session: heard.clone() };
        d.add_global_event(CoreEvent::SpeakingStateUpdate.into(), h.clone());
        d.add_global_event(CoreEvent::VoiceTick.into(), h);
    }
    d
}

/// One connection to Discord, until it ends.
async fn session(
    key: &str,
    gateway: &str,
    place: &mut Place,
    ears: Option<&Ears>,
    asked: &mut mpsc::UnboundedReceiver<Ask>,
    stopped: &mut tokio::sync::oneshot::Receiver<()>,
    on: &mut (dyn FnMut() + Send),
) -> End {
    let connect = tokio::time::timeout(Duration::from_secs(12), tokio_tungstenite::connect_async(gateway));
    let ws = tokio::select! {
        r = connect => match r {
            Ok(Ok((ws, _))) => ws,
            Ok(Err(e)) => return End::Again(format!("Couldn't reach Discord ({e}).")),
            Err(_) => return End::Again("Couldn't reach Discord in time.".into()),
        },
        _ = &mut *stopped => return End::Stop,
    };
    let (mut out, mut input) = ws.split();
    let (tell, mut heard) = mpsc::unbounded_channel();
    let mut voice = driver(&tell, ears);
    let mut room = Room::default();
    let mut beat: Option<tokio::time::Interval> = None;
    let mut acked = true;
    let mut seq = Value::Null;
    let mut me: Option<NonZeroU64> = None;
    let (mut session_id, mut server): (Option<String>, Option<(String, String)>) = (None, None);
    let mut joined = false;
    let deadline = tokio::time::sleep(JOIN_WAIT);
    tokio::pin!(deadline);
    let state = |guild: NonZeroU64, channel: Option<NonZeroU64>| {
        Message::text(json!({ "op": 4, "d": { "guild_id": guild.to_string(), "channel_id": channel.map(|c| c.to_string()), "self_mute": false, "self_deaf": ears.is_none() } }).to_string())
    };
    let end = loop {
        let msg = tokio::select! {
            _ = &mut *stopped => break End::Stop,
            _ = &mut deadline, if !joined => break End::Give(if me.is_some() {
                "The bot couldn't get into the voice channel. Check that it may see the channel, connect and speak there, and that the channel isn't full.".into()
            } else {
                "Discord didn't answer in time. Try again.".into()
            }),
            _ = async { beat.as_mut().unwrap().tick().await }, if beat.is_some() => {
                if !acked {
                    break End::Again("Discord stopped answering.".into());
                }
                acked = false;
                if out.send(Message::text(json!({ "op": 1, "d": seq }).to_string())).await.is_err() {
                    break End::Again("The connection to Discord was lost.".into());
                }
                continue;
            }
            Some(h) = heard.recv() => match h {
                Heard::Connected => {
                    joined = true;
                    on();
                    continue;
                }
                Heard::Failed(e) => break End::Again(format!("Discord's voice server didn't let the bot in ({e}).")),
                Heard::Deaf => break End::Again("Discord sent sound that the bot couldn't open, so it comes in again.".into()),
                Heard::Lost(e) => break End::Again(format!("The voice connection was lost ({e}).")),
            },
            Some(Ask::Play(sound, rate)) = asked.recv(), if joined => {
                let bytes: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
                voice.play_input(RawAdapter::new(std::io::Cursor::new(bytes), rate, 1).into());
                continue;
            }
            m = input.next() => m,
        };
        let text = match msg {
            Some(Ok(Message::Text(t))) => t,
            Some(Ok(Message::Close(f))) => {
                break match f.map(|f| u16::from(f.code)) {
                    Some(4004) => End::Give("Discord doesn't accept this bot key. Press Reset Token on Discord's developer site and paste the new one.".into()),
                    // Its owner didn't switch on reading messages: then only those that mention it.
                    Some(4014) if ears.and_then(|e| e.chat.as_ref()).is_some_and(|c| !c.mentions.swap(true, std::sync::atomic::Ordering::SeqCst)) => End::Again("Discord lets the bot read only messages that mention it.".into()),
                    Some(n @ 4010..=4014) => End::Give(format!("Discord refused the bot (code {n}).")),
                    n => End::Again(format!("Discord closed the connection{}.", n.map(|n| format!(" (code {n})")).unwrap_or_default())),
                };
            }
            Some(Ok(_)) => continue,
            Some(Err(_)) | None => break End::Again("The connection to Discord was lost.".into()),
        };
        let Ok(v) = serde_json::from_str::<Value>(text.as_str()) else { continue };
        if !v["s"].is_null() {
            seq = v["s"].clone();
        }
        let d = &v["d"];
        match v["op"].as_u64() {
            Some(10) => {
                let every = Duration::from_millis(d["heartbeat_interval"].as_u64().unwrap_or(41_250).clamp(1_000, 120_000));
                let mut i = tokio::time::interval_at(tokio::time::Instant::now() + every.mul_f64(rand::random::<f64>()), every);
                i.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                beat = Some(i);
                let activity = ears.map_or("the squad radio".to_owned(), |e| format!("calls to “{}”", e.name));
                let chat = ears.and_then(|e| e.chat.as_ref()).map_or(0, |c| if c.mentions.load(std::sync::atomic::Ordering::SeqCst) { WRITTEN } else { WRITTEN | CONTENT });
                let hello = json!({ "op": 2, "d": {
                    "token": key, "intents": INTENTS | chat,
                    "properties": { "os": std::env::consts::OS, "browser": "VerseLink", "device": "VerseLink" },
                    "presence": { "since": null, "afk": false, "status": "online", "activities": [{ "name": activity, "type": 2 }] },
                } });
                if out.send(Message::text(hello.to_string())).await.is_err() {
                    break End::Again("The connection to Discord was lost.".into());
                }
            }
            Some(11) => acked = true,
            Some(1) => {
                let _ = out.send(Message::text(json!({ "op": 1, "d": seq }).to_string())).await;
            }
            Some(7) => break End::Again("Discord asked the bot to connect again.".into()),
            Some(9) => break End::Again("Discord ended the bot's session.".into()),
            Some(0) => match v["t"].as_str().unwrap_or("") {
                "READY" => {
                    me = d["user"]["id"].as_str().and_then(|i| i.parse().ok());
                    let guild = place.guild.to_string();
                    if !d["guilds"].as_array().into_iter().flatten().any(|g| g["id"] == guild.as_str()) {
                        break End::Give("The bot isn't on that server any more. Invite it again.".into());
                    }
                    if out.send(state(place.guild, Some(place.channel))).await.is_err() {
                        break End::Again("The connection to Discord was lost.".into());
                    }
                }
                "VOICE_STATE_UPDATE" if me.is_some_and(|m| d["user_id"] == m.to_string().as_str()) && d["guild_id"] == place.guild.to_string().as_str() => {
                    match d["channel_id"].as_str().and_then(|c| c.parse().ok()) {
                        // Somebody with the right to do so moved the bot: it stays where it was put.
                        Some(c) => place.channel = c,
                        None => break End::Give("The bot was taken out of the voice channel.".into()),
                    }
                    session_id = d["session_id"].as_str().map(str::to_owned);
                }
                "VOICE_SERVER_UPDATE" if d["guild_id"] == place.guild.to_string().as_str() => {
                    // Without an endpoint a new server is still being looked for.
                    server = d["token"].as_str().zip(d["endpoint"].as_str()).map(|(t, e)| (t.to_owned(), e.to_owned()));
                }
                _ => {}
            },
            _ => {}
        }
        // After the bot's own place is known.
        if let Some(e) = ears {
            if v["op"] == 0 && room.update(v["t"].as_str().unwrap_or(""), d, place, me) {
                let _ = e.tell.send(Noticed::Here(room.people(place.channel)));
            }
            if let (Some(c), true) = (&e.chat, v["t"] == "MESSAGE_CREATE") {
                wrote(d, &room.people(place.channel), place, me, c).into_iter().for_each(|n| { let _ = e.tell.send(n); });
            }
        }
        if let (Some(user), Some(sid), true) = (me, session_id.as_ref(), server.is_some()) {
            let (token, endpoint) = server.take().unwrap();
            let info = ConnectionInfo { channel_id: ChannelId(place.channel), guild_id: GuildId(place.guild), user_id: UserId(user), session_id: sid.clone(), token, endpoint };
            let (done, tell) = (voice.connect(info), tell.clone());
            tokio::spawn(async move {
                let _ = tell.send(match done.await {
                    Ok(()) => Heard::Connected,
                    Err(e) => Heard::Failed(e.to_string()),
                });
            });
        }
    };
    voice.leave();
    // Goodbye, so that the bot doesn't stand in the channel for another minute.
    let _ = tokio::time::timeout(Duration::from_secs(2), async {
        let _ = out.send(state(place.guild, None)).await;
        let _ = out.send(Message::Close(None)).await;
    })
    .await;
    end
}

/// A stand-in for Discord, for tests: web address, gateway and voice server on this PC.
#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use axum::{extract::Path, http::HeaderMap, routing::get, Json, Router};
    use tokio::net::{TcpListener, TcpStream, UdpSocket};
    use tokio_tungstenite::WebSocketStream;

    pub const KEY: &str = "MTIzNDU2Nzg5MDEyMzQ1Njc4.Gabcde.abcdefghijklmnopqrstuvwxyz0123456789AB";
    pub const GUILD: &str = "111111111111111111";
    pub const CHANNEL: &str = "222222222222222222";
    const BOT: &str = "333333333333333333";

    #[derive(Default)]
    pub struct Seen {
        /// What the bot sent to the gateway.
        pub sent: Vec<Value>,
        /// What came out of its voice connection, 48 kHz.
        pub sound: Vec<f32>,
    }

    pub struct Fake {
        pub api: String,
        pub gateway: String,
        pub seen: Arc<Mutex<Seen>>,
        /// Things for the gateway to say to the bot.
        pub say: mpsc::UnboundedSender<Value>,
        /// Somebody in the channel speaks: who, and 48 kHz sound.
        pub speak: tokio::sync::broadcast::Sender<(u64, Vec<f32>)>,
        /// How loud the bot heard somebody.
        pub loud: Arc<Mutex<Vec<(u64, f32)>>>,
        /// The bot's owner didn't let it read messages.
        pub shy: Arc<std::sync::atomic::AtomicBool>,
    }

    /// Somebody in the channel who speaks with Discord's end-to-end encryption, as everybody does.
    #[derive(Clone)]
    pub struct Dave {
        pub human: u64,
        /// Discord says whose sound it is.
        pub named: bool,
        /// Their key doesn't fit on so many of the bot's first visits.
        pub broken: Arc<std::sync::atomic::AtomicI32>,
    }

    /// Discord's side of agreeing on the keys: proposes the human to the bot, and hands them its welcome.
    struct Keys {
        signer: openmls_basic_credential::SignatureKeyPair,
        human: davey::DaveSession,
        broken: bool,
    }

    impl Keys {
        fn new(d: &Dave) -> Self {
            let suite = openmls::prelude::Ciphersuite::MLS_128_DHKEMP256_AES128GCM_SHA256_P256;
            Self {
                signer: openmls_basic_credential::SignatureKeyPair::new(suite.signature_algorithm()).unwrap(),
                human: davey::DaveSession::new(std::num::NonZeroU16::MIN, d.human, CHANNEL.parse().unwrap(), None).unwrap(),
                broken: d.broken.fetch_sub(1, std::sync::atomic::Ordering::Relaxed) > 0,
            }
        }

        /// What the voice server sends after the bot's keys came.
        fn propose(&mut self) -> [Vec<u8>; 2] {
            use openmls::prelude::{tls_codec::{DeserializeBytes, Serialize}, *};
            let sender = ExternalSender::new(self.signer.public().into(), BasicCredential::new(b"voice server".to_vec()).into()).tls_serialize_detached().unwrap();
            self.human.set_external_sender(&sender).unwrap();
            let keys = KeyPackageIn::tls_deserialize_exact_bytes(&self.human.create_key_package().unwrap()).unwrap();
            let provider = openmls_rust_crypto::OpenMlsRustCrypto::default();
            let keys = keys.validate(provider.crypto(), ProtocolVersion::Mls10).unwrap();
            let group = GroupId::from_slice(&CHANNEL.parse::<u64>().unwrap().to_be_bytes());
            let add = ExternalProposal::new_add::<openmls_rust_crypto::OpenMlsRustCrypto>(keys, group, 0.into(), &self.signer, SenderExtensionIndex::new(0)).unwrap();
            let add = VLBytes::new(add.tls_serialize_detached().unwrap()).tls_serialize_detached().unwrap();
            [[&[25u8][..], &sender].concat(), [&[27u8, 0][..], &add].concat()]
        }

        /// The bot took the human in: its own commit back to it, the welcome to the human.
        fn commit(&mut self, b: &[u8]) -> Vec<u8> {
            use openmls::prelude::{tls_codec::DeserializeBytes, *};
            let (_, welcome) = MlsMessageIn::tls_deserialize_bytes(b).unwrap();
            self.human.process_welcome(welcome).unwrap();
            [&[29u8, 0, 1][..], &b[..b.len() - welcome.len()]].concat()
        }
    }

    pub async fn start() -> Fake {
        start_with(None).await
    }

    pub async fn start_with(dave: Option<Dave>) -> Fake {
        let web = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gate = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let voice = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (api, gateway, endpoint) = (format!("http://{}", web.local_addr().unwrap()), format!("ws://{}", gate.local_addr().unwrap()), voice.local_addr().unwrap().to_string());
        let ok = |h: &HeaderMap| h.get("authorization").is_some_and(|v| v == &format!("Bot {KEY}"));
        let no = || (axum::http::StatusCode::UNAUTHORIZED, Json(json!({ "message": "401: Unauthorized" })));
        let yes = |v: Value| (axum::http::StatusCode::OK, Json(v));
        let app = Router::new()
            .route("/applications/@me", get(move |h: HeaderMap| async move { if ok(&h) { yes(json!({ "id": BOT, "name": "Talon radio" })) } else { no() } }))
            .route("/users/@me/guilds", get(move |h: HeaderMap| async move { if ok(&h) { yes(json!([{ "id": GUILD, "name": "TCF" }])) } else { no() } }))
            .route("/guilds/{id}/channels", get(move |Path(id): Path<String>, h: HeaderMap| async move {
                if !ok(&h) || id != GUILD { return no(); }
                yes(json!([{ "id": "1", "name": "text", "type": 0 }, { "id": "444444444444444444", "name": "Ops", "type": 2, "position": 5 }, { "id": CHANNEL, "name": "Squad", "type": 2, "position": 1 }]))
            }));
        tokio::spawn(async move { axum::serve(web, app).await.unwrap() });
        let seen: Arc<Mutex<Seen>> = Default::default();
        let (say, mut said) = mpsc::unbounded_channel();
        let s = seen.clone();
        let shy: Arc<std::sync::atomic::AtomicBool> = Default::default();
        let no_content = shy.clone();
        tokio::spawn(async move {
            loop {
                let ws = tokio_tungstenite::accept_async(gate.accept().await.unwrap().0).await.unwrap();
                gateway_talk(ws, &s, &mut said, &endpoint, &no_content).await;
            }
        });
        let s = seen.clone();
        let (speak, _) = tokio::sync::broadcast::channel(8);
        let spoken = speak.clone();
        tokio::spawn(async move {
            loop {
                let (tcp, _) = voice.accept().await.unwrap();
                let (s, spoken, keys) = (s.clone(), spoken.subscribe(), dave.as_ref().map(|d| (d.named, Arc::new(Mutex::new(Keys::new(d))))));
                tokio::spawn(async move {
                    if let Ok(ws) = tokio_tungstenite::accept_async(tcp).await {
                        voice_talk(ws, s, spoken, keys).await;
                    }
                });
            }
        });
        Fake { api, gateway, seen, say, speak, loud: Default::default(), shy }
    }

    async fn gateway_talk(ws: WebSocketStream<TcpStream>, seen: &Mutex<Seen>, said: &mut mpsc::UnboundedReceiver<Value>, endpoint: &str, shy: &std::sync::atomic::AtomicBool) {
        let (mut out, mut input) = ws.split();
        let mut n = 0;
        let mut send = async |v: Value| { let _ = out.send(Message::text(v.to_string())).await; };
        send(json!({ "op": 10, "d": { "heartbeat_interval": 1000 } })).await;
        loop {
            let m = tokio::select! {
                Some(v) = said.recv() => { send(v).await; continue; }
                m = input.next() => m,
            };
            let Some(Ok(m)) = m else { return };
            let Message::Text(t) = m else { continue };
            let v: Value = serde_json::from_str(t.as_str()).unwrap();
            seen.lock().unwrap().sent.push(v.clone());
            n += 1;
            match v["op"].as_u64().unwrap() {
                1 => send(json!({ "op": 11 })).await,
                2 if v["d"]["intents"].as_u64().unwrap() & CONTENT != 0 && shy.load(std::sync::atomic::Ordering::SeqCst) => {
                    let f = tokio_tungstenite::tungstenite::protocol::CloseFrame { code: 4014.into(), reason: "Disallowed intent(s).".into() };
                    let _ = out.send(Message::Close(Some(f))).await;
                    return;
                }
                2 if v["d"]["token"] == KEY => send(json!({ "op": 0, "t": "READY", "s": n, "d": { "user": { "id": BOT }, "guilds": [{ "id": GUILD, "unavailable": true }] } })).await,
                2 => {
                    let f = tokio_tungstenite::tungstenite::protocol::CloseFrame { code: 4004.into(), reason: "Authentication failed.".into() };
                    let _ = out.send(Message::Close(Some(f))).await;
                    return;
                }
                4 if v["d"]["channel_id"].is_string() => {
                    // Somebody else's state must not confuse it.
                    send(json!({ "op": 0, "t": "VOICE_STATE_UPDATE", "s": n, "d": { "guild_id": GUILD, "channel_id": "1", "user_id": "9", "session_id": "other" } })).await;
                    send(json!({ "op": 0, "t": "VOICE_STATE_UPDATE", "s": n, "d": { "guild_id": GUILD, "channel_id": v["d"]["channel_id"], "user_id": BOT, "session_id": "sess" } })).await;
                    send(json!({ "op": 0, "t": "VOICE_SERVER_UPDATE", "s": n, "d": { "guild_id": GUILD, "token": "voice-token", "endpoint": endpoint } })).await;
                }
                _ => {}
            }
        }
    }

    /// The voice server: lets the bot in, then opens and decodes its sound.
    async fn voice_talk(ws: WebSocketStream<TcpStream>, seen: Arc<Mutex<Seen>>, mut spoken: tokio::sync::broadcast::Receiver<(u64, Vec<f32>)>, dave: Option<(bool, Arc<Mutex<Keys>>)>) {
        use aes_gcm::{aead::{Aead, KeyInit, Payload}, Aes256Gcm, Nonce};
        let (mut out, mut input) = ws.split();
        let udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let port = udp.local_addr().unwrap().port();
        let secret = [7u8; 32];
        let bot: Arc<Mutex<Option<std::net::SocketAddr>>> = Default::default();
        let (udp2, bot2) = (udp.clone(), bot.clone());
        let count = Arc::new(std::sync::atomic::AtomicU32::new(1));
        tokio::spawn(async move {
            let open = Aes256Gcm::new_from_slice(&secret).unwrap();
            let mut opus = opus2::Decoder::new(48_000, opus2::Channels::Mono).unwrap();
            let mut b = [0u8; 2000];
            while let Ok((n, from)) = udp.recv_from(&mut b).await {
                if n == 74 && b[..2] == [0, 1] {
                    let mut r = [0u8; 74];
                    r[..8].copy_from_slice(&[0, 2, 0, 70, b[4], b[5], b[6], b[7]]);
                    r[8..17].copy_from_slice(b"127.0.0.1");
                    r[72..].copy_from_slice(&from.port().to_be_bytes());
                    *bot.lock().unwrap() = Some(from);
                    udp.send_to(&r, from).await.unwrap();
                } else if n > 40 && b[0] >> 6 == 2 {
                    let ext = b[0] & 0x10 != 0;
                    let head = if ext { 16 } else { 12 };
                    let mut nonce = [0u8; 12];
                    nonce[..4].copy_from_slice(&b[n - 4..n]);
                    if let Ok(p) = open.decrypt(Nonce::from_slice(&nonce), Payload { msg: &b[head..n - 4], aad: &b[..head] }) {
                        let skip = if ext { u16::from_be_bytes([b[14], b[15]]) as usize * 4 } else { 0 };
                        let mut pcm = [0f32; 5760];
                        if let Ok(k) = opus.decode_float(&p[skip..], &mut pcm, false) {
                            seen.lock().unwrap().sound.extend(&pcm[..k]);
                        }
                    }
                }
            }
        });
        let (post, mut posted) = mpsc::unbounded_channel::<Message>();
        tokio::spawn(async move { while let Some(m) = posted.recv().await { let _ = out.send(m).await; } });
        let send = async |v: Value| { let _ = post.send(Message::text(v.to_string())); };
        send(json!({ "op": 8, "d": { "v": 8, "heartbeat_interval": 5000.0 } })).await;
        loop {
            let m = tokio::select! {
                Ok((who, sound)) = spoken.recv() => {
                    let ssrc = who as u32 % 100_000;
                    if dave.as_ref().is_none_or(|d| d.0) {
                        send(json!({ "op": 5, "d": { "user_id": who.to_string(), "ssrc": ssrc, "speaking": 1 } })).await;
                    }
                    let keys = dave.as_ref().map(|d| d.1.clone());
                    let count = count.clone();
                    let (udp, to) = (udp2.clone(), bot2.lock().unwrap().unwrap());
                    tokio::spawn(async move {
                        let seal = Aes256Gcm::new_from_slice(&secret).unwrap();
                        let mut opus = opus2::Encoder::new(48_000, opus2::Channels::Mono, opus2::Application::Voip).unwrap();
                        let mut each = tokio::time::interval(Duration::from_millis(20));
                        for part in sound.chunks_exact(960) {
                            each.tick().await;
                            let n = count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            // As Discord's own apps send it: a header extension that is encrypted too, and the
                            // sound encrypted once more for the people in the channel.
                            let mut msg = opus.encode_vec_float(part, 1000).unwrap();
                            if let Some(k) = &keys {
                                let k = &mut *k.lock().unwrap();
                                msg = k.human.encrypt_opus(&msg).unwrap().into_owned();
                                if k.broken {
                                    msg[3] ^= 0xFF;
                                }
                                msg.splice(0..0, [0x10, 0x55, 0, 0]);
                            }
                            let mut p = vec![if keys.is_some() { 0x90 } else { 0x80 }, 0x78];
                            p.extend((n as u16).to_be_bytes());
                            p.extend((n * 960).to_be_bytes());
                            p.extend(ssrc.to_be_bytes());
                            if keys.is_some() {
                                p.extend([0xBE, 0xDE, 0, 1]);
                            }
                            let mut nonce = [0u8; 12];
                            nonce[..4].copy_from_slice(&n.to_be_bytes());
                            let body = seal.encrypt(Nonce::from_slice(&nonce), Payload { msg: &msg, aad: &p }).unwrap();
                            p.extend(body);
                            p.extend(n.to_be_bytes());
                            udp.send_to(&p, to).await.unwrap();
                        }
                    });
                    continue;
                }
                m = input.next() => m,
            };
            let Some(Ok(m)) = m else { return };
            if let (Message::Binary(b), Some((_, k))) = (&m, &dave) {
                match b[0] {
                    26 => k.lock().unwrap().propose().into_iter().for_each(|m| { let _ = post.send(Message::binary(m)); }),
                    28 => { let _ = post.send(Message::binary(k.lock().unwrap().commit(&b[1..]))); }
                    n => panic!("binary {n}"),
                }
                continue;
            }
            let Message::Text(t) = m else { continue };
            let v: Value = serde_json::from_str(t.as_str()).unwrap();
            match v["op"].as_u64().unwrap() {
                23 => send(json!({ "op": 22, "d": { "transition_id": v["d"]["transition_id"] } })).await,
                0 => {
                    assert_eq!((v["d"]["token"].as_str(), v["d"]["session_id"].as_str()), (Some("voice-token"), Some("sess")));
                    send(json!({ "op": 2, "d": { "ssrc": 42, "ip": "127.0.0.1", "port": port, "modes": ["aead_aes256_gcm_rtpsize", "aead_xchacha20_poly1305_rtpsize"] } })).await;
                }
                1 => {
                    if let Some((_, k)) = &dave {
                        send(json!({ "op": 11, "d": { "user_ids": [k.lock().unwrap().human.user_id().to_string()] } })).await;
                    }
                    send(json!({ "op": 4, "d": { "mode": v["d"]["data"]["mode"], "secret_key": secret, "dave_protocol_version": u8::from(dave.is_some()) } })).await;
                }
                3 => send(json!({ "op": 6, "d": { "t": v["d"]["t"] } })).await,
                _ => {}
            }
        }
    }

    pub async fn until(what: &str, f: impl Fn() -> bool) {
        for _ in 0..200 {
            if f() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fake::*;

    #[test]
    fn keys_are_checked_before_they_go_anywhere() {
        assert_eq!(clean_key(&format!(" Bot {KEY}\n")).unwrap(), KEY);
        assert!(clean_key("hello").is_err());
        assert!(clean_key(&format!("{KEY}\r\nX: y")).is_err());
    }

    #[tokio::test]
    async fn finds_servers_and_voice_channels() {
        let f = fake::start().await;
        let r = Rest::new(Some(&f.api)).unwrap();
        let a = r.about(KEY).await.unwrap();
        assert_eq!(a["servers"][0]["name"], "TCF");
        assert!(a["invite"].as_str().unwrap().ends_with("client_id=333333333333333333&scope=bot&permissions=3146752"));
        let c = r.channels(KEY, GUILD).await.unwrap();
        assert_eq!(c.iter().map(|c| c["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Squad", "Ops"]);
        assert!(r.about("wrong").await.unwrap_err().contains("doesn't accept"));
        assert!(r.channels(KEY, "../x").await.is_err());
    }

    #[tokio::test]
    async fn asks_to_join_and_stops_when_it_is_taken_out() {
        let f = fake::start().await;
        let b = Bot::join(KEY.into(), GUILD, CHANNEL, Some(f.gateway.clone()), Arc::new(|_| {}), None).unwrap();
        until("no join", || f.seen.lock().unwrap().sent.iter().any(|v| v["op"] == 4)).await;
        {
            let s = f.seen.lock().unwrap();
            let id = s.sent.iter().find(|v| v["op"] == 2).unwrap();
            assert_eq!(id["d"]["intents"], 129);
            let j = s.sent.iter().find(|v| v["op"] == 4).unwrap();
            assert_eq!((j["d"]["channel_id"].as_str(), j["d"]["self_deaf"].as_bool()), (Some(CHANNEL), Some(true)));
        }
        until("no heartbeat", || f.seen.lock().unwrap().sent.iter().any(|v| v["op"] == 1)).await;
        f.say.send(json!({ "op": 0, "t": "VOICE_STATE_UPDATE", "s": 9, "d": { "guild_id": GUILD, "channel_id": null, "user_id": "333333333333333333", "session_id": "sess" } })).unwrap();
        until("still there", || b.status().phase == "off").await;
        assert!(b.status().error.contains("taken out"));
    }

    #[tokio::test]
    async fn a_wrong_key_is_not_tried_again() {
        let f = fake::start().await;
        let b = Bot::join("wrong".into(), GUILD, CHANNEL, Some(f.gateway.clone()), Arc::new(|_| {}), None).unwrap();
        until("no end", || b.status().phase == "off").await;
        assert!(b.status().error.contains("doesn't accept"));
        assert_eq!(f.seen.lock().unwrap().sent.len(), 1);
    }

    type Heard = (mpsc::UnboundedReceiver<Noticed>, Arc<Mutex<Vec<(Option<u64>, Sound)>>>);

    /// A bot that may hear these people, and what it notices.
    fn listener(f: &Fake, may: &[u64]) -> (Bot, Heard) {
        let (tell, noticed) = mpsc::unbounded_channel();
        let sounds: Arc<Mutex<Vec<_>>> = Default::default();
        let s = sounds.clone();
        let l = f.loud.clone();
        let ears = Ears { loud: Arc::new(move |u, x| l.lock().unwrap().push((u, x))), may: Arc::new(Mutex::new(may.iter().copied().collect())), tell, name: "Command".into(), sound: Arc::new(move |u, x| s.lock().unwrap().push((u, x))), back: Default::default(), chat: None };
        (Bot::join(KEY.into(), GUILD, CHANNEL, Some(f.gateway.clone()), Arc::new(|_| {}), Some(ears)).unwrap(), (noticed, sounds))
    }

    /// Only coordinates get past the door, and only from people in the channel.
    #[test]
    fn reads_nothing_but_coordinates() {
        let place = Place { guild: NonZeroU64::new(1).unwrap(), channel: NonZeroU64::new(2).unwrap() };
        let here = [Person { id: 5, name: "Viper".into(), muted: false }];
        let (me, chat) = (NonZeroU64::new(9), Chat::default());
        let m = |who: &str, channel: &str, text: &str| wrote(&json!({ "author": { "id": who }, "channel_id": channel, "content": text }), &here, &place, me, &chat);
        let line = "Coordinates: x:-18930539477.3 y:-2610440212.6 z:-9310.1";
        assert!(matches!(m("5", "2", line), Some(Noticed::Place(5, p, w)) if p.z == -9310.1 && w.is_empty()));
        assert!(matches!(m("5", "2", &format!("<@9> at Daymar ```{line}``` come quick")), Some(Noticed::Place(5, _, w)) if w == "at Daymar come quick"));
        assert!(m("5", "3", line).is_none() && m("6", "2", line).is_none() && m("5", "2", "hello all").is_none() && m("5", "2", "Coordinates: x:1 y:2").is_none());
        assert!(wrote(&json!({ "author": { "id": "5", "bot": true }, "channel_id": "2", "content": line }), &here, &place, me, &chat).is_none());
        // A yes counts only from somebody who was asked.
        assert!(m("5", "2", "yes").is_none());
        chat.asked.lock().unwrap().insert(5);
        assert!(matches!(m("5", "2", "<@9> yes, Pyro"), Some(Noticed::Word(5, w)) if w == "yes, Pyro") && m("5", "2", "").is_none());
        assert!(m("5", "2", "I was telling them that this is all nonsense").is_none());
    }

    #[tokio::test]
    async fn without_leave_to_read_it_takes_what_mentions_it() {
        let f = fake::start().await;
        f.shy.store(true, std::sync::atomic::Ordering::SeqCst);
        let (tell, _noticed) = mpsc::unbounded_channel();
        let chat = Chat::default();
        let ears = Ears { loud: Arc::new(|_, _| {}), may: Default::default(), tell, name: "Command".into(), sound: Arc::new(|_, _| {}), back: Default::default(), chat: Some(chat.clone()) };
        let b = Bot::join(KEY.into(), GUILD, CHANNEL, Some(f.gateway.clone()), Arc::new(|_| {}), Some(ears)).unwrap();
        until("not on", || b.on()).await;
        assert!(chat.mentions.load(std::sync::atomic::Ordering::SeqCst));
        let asked: Vec<u64> = f.seen.lock().unwrap().sent.iter().filter(|v| v["op"] == 2).map(|v| v["d"]["intents"].as_u64().unwrap()).collect();
        assert_eq!(asked, [INTENTS | WRITTEN | CONTENT, INTENTS | WRITTEN]);
        b.leave().await;
    }

    fn hum(seconds: usize) -> Vec<f32> {
        (0..48_000 * seconds).map(|i| (i as f32 * 440.0 * 2.0 * std::f32::consts::PI / 48_000.0).sin() * 0.4).collect()
    }

    async fn said(n: &mut mpsc::UnboundedReceiver<Noticed>, seconds: u64) -> Option<(u64, Vec<f32>)> {
        tokio::time::timeout(Duration::from_secs(seconds), async {
            loop {
                if let Noticed::Said(u, s) = n.recv().await? {
                    return Some((u, s));
                }
            }
        })
        .await
        .ok()
        .flatten()
    }

    /// With the end-to-end encryption that real channels have, also when Discord doesn't say who speaks.
    #[tokio::test]
    async fn hears_through_discords_encryption() {
        for named in [true, false] {
            let f = fake::start_with(Some(Dave { human: 5001, named, broken: Default::default() })).await;
            let (b, (mut noticed, sounds)) = listener(&f, &[5001]);
            until("not on", || b.on()).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
            f.speak.send((5001, hum(1))).unwrap();
            let (who, s) = said(&mut noticed, 6).await.expect("heard nothing");
            assert_eq!(who, 5001);
            // The whole second, untorn.
            let start = s.iter().position(|x| x.abs() > 0.2).unwrap();
            let part = &s[start..start + 15_200];
            let ups = part.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
            assert!((410..=425).contains(&ups), "440 Hz for 0.95 s, got {ups}");
            assert!(part.chunks(320).all(|w| w.iter().any(|x| x.abs() > 0.2)), "holes in it");
            until("not quiet again", || sounds.lock().unwrap().last() == Some(&(Some(5001), Sound::Quiet))).await;
            let l = sounds.lock().unwrap().clone();
            // Its loudness came ten times a second: about 0.28 for this hum.
            let loud = f.loud.lock().unwrap().clone();
            assert!(loud.len() >= 8 && loud.iter().all(|x| x.0 == 5001) && loud.iter().filter(|x| (0.2..0.4).contains(&x.1)).count() >= 7, "{loud:?}");
            assert!(l.contains(&(Some(5001), Sound::Speaking)) && !l.iter().any(|x| matches!(x.1, Sound::Shut(_))), "{l:?}");
            b.leave().await;
        }
    }

    #[tokio::test]
    async fn sees_sound_of_people_it_may_not_hear() {
        let f = fake::start().await;
        let (b, (mut noticed, sounds)) = listener(&f, &[]);
        until("not on", || b.on()).await;
        f.speak.send((5001, hum(3))).unwrap();
        assert!(said(&mut noticed, 5).await.is_none());
        assert_eq!(*sounds.lock().unwrap(), [(Some(5001), Sound::Coming), (Some(5001), Sound::Quiet)]);
        b.leave().await;
    }

    #[tokio::test]
    async fn comes_in_again_when_sound_cannot_be_opened() {
        let f = fake::start_with(Some(Dave { human: 5001, named: true, broken: Arc::new(1.into()) })).await;
        let (b, (mut noticed, sounds)) = listener(&f, &[5001]);
        until("not on", || b.on()).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        f.speak.send((5001, hum(6))).unwrap();
        until("not noticed", || sounds.lock().unwrap().contains(&(Some(5001), Sound::Shut(Unopened::WrongKey)))).await;
        until("not gone", || !b.on()).await;
        assert!(b.status().error.contains("couldn't open"));
        until("not back", || b.on()).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        f.speak.send((5001, hum(1))).unwrap();
        assert!(said(&mut noticed, 6).await.is_some());
        b.leave().await;
    }

    /// The whole way to decoded sound.
    #[tokio::test]
    async fn speaks_in_the_channel_and_leaves() {
        // Twice: it must also speak after leaving and coming back.
        for _ in 0..2 {
            let f = fake::start().await;
            let b = Bot::join(KEY.into(), GUILD, CHANNEL, Some(f.gateway.clone()), Arc::new(|_| {}), None).unwrap();
            assert!(!b.play(vec![0.0; 10], 24_000));
            until("not on", || b.on()).await;
            let tone: Vec<f32> = (0..24_000).map(|i| (i as f32 * 1000.0 * 2.0 * std::f32::consts::PI / 24_000.0).sin() * 0.5).collect();
            assert!(b.play(tone, 24_000));
            until("no sound", || f.seen.lock().unwrap().sound.iter().filter(|x| x.abs() > 0.2).count() > 24_000).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
            {
                let s = f.seen.lock().unwrap();
                let start = s.sound.iter().position(|x| x.abs() > 0.2).unwrap();
                let part = &s.sound[start + 4800..start + 38_400];
                let ups = part.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
                assert!((690..=710).contains(&ups), "1000 Hz for 0.7 s, got {ups}");
            }
            b.leave().await;
            assert!(f.seen.lock().unwrap().sent.last().unwrap()["d"]["channel_id"].is_null());
        }
    }
}
