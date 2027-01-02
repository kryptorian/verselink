//! Calls for support (hail.rs) at work: through the page, keys, calls and voices, with the station
//! speaking for them. The PC that hosts the squad session keeps the list; a squadmate's PC asks it.
//! Nothing here reads the game. The position is the player's own /showlocation line, which
//! server/hail_place.rs hands in and takes out; it is passed on only to those who said they come.

use super::*;
use crate::{
    discord_voice::Person,
    command::Voice,
    hail::{self, Ask, News, Reply, SELF},
    nav::Pos,
    squad::{LookError, RadioLink},
};

/// After the player's own words are on their way: until they have their turn.
const TURN: Duration = Duration::from_millis(800);

/// What this PC knows of the calls for support.
#[derive(Default)]
pub(super) struct Hails {
    pub board: std::sync::Mutex<hail::Board>,
    /// As this player sees them, from the board here or from the host's.
    pub now: std::sync::Mutex<Vec<Value>>,
    /// The host's station, when this player is a squadmate.
    pub station: std::sync::Mutex<String>,
    /// Their callsigns and names in Discord, by their id in the session.
    pub names: std::sync::Mutex<HashMap<String, [String; 2]>>,
    /// The player tries it alone, since then: their own calls are offered to them, and to nobody else.
    test: std::sync::Mutex<Option<std::time::Instant>>,
    /// The player said only the station's name: what they say next is for it, until then.
    open: std::sync::Mutex<Option<std::time::Instant>>,
    /// The host's VerseLink can keep a test to itself.
    host_tests: AtomicBool,
    pub cmd: command::Local,
    /// The station said that nobody else is here. It says so again only after somebody was.
    told_alone: AtomicBool,
    /// For how many seconds somebody else has been here.
    company: std::sync::atomic::AtomicU32,
}

/// A forgotten test mode would keep a real call from the others.
const TEST: Duration = Duration::from_secs(15 * 60);

pub(super) fn testing(app: &App) -> bool {
    app.radio.hails.test.lock().unwrap().is_some_and(|t| t.elapsed() < TEST)
}

pub(super) fn own_name(app: &App) -> String {
    app.radio.settings().callsign
}

async fn in_channel(app: &App) -> bool {
    voices(app) && app.radio.bot.lock().await.as_ref().is_some_and(Bot::on)
}

/// The station can be heard saying this: a bot is in the channel, and the squad may use it. Or it speaks in VerseLink itself.
pub(super) async fn aloud(app: &App) -> bool {
    if inapp::open(app).await {
        return true;
    }
    in_channel(app).await && (app.radio.settings().squad || !matches!(&*app.squad.lock().await, Squad::Host(_)))
}

pub(super) fn hears(app: &App) -> bool {
    app.radio.ears.lock().unwrap()["phase"] == "on"
}

/// Somebody could be reached: a squad session, or a bot in a channel. Or the player tries it alone.
pub(super) async fn can(app: &App) -> bool {
    testing(app) || app.radio.hails.board.lock().unwrap().testing() || !matches!(&*app.squad.lock().await, Squad::None) || app.radio.bot.lock().await.as_ref().is_some_and(Bot::on)
}

/// For the page and the overlay.
pub(super) fn view(app: &App) -> Value {
    let s = app.radio.settings();
    json!({ "hails": *app.radio.hails.now.lock().unwrap(), "keys": s.hails, "station": s.station.name, "test": testing(app), "askSpot": position::view(app) })
}

/// The same name, however it is written: "Viper_99" and "viper 99".
pub(super) fn same(a: &str, b: &str) -> bool {
    let bare = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let a = bare(a);
    !a.is_empty() && a == bare(b)
}

/// The squad's name for somebody known by their name in Discord.
pub(super) fn callsign_of(app: &App, name: &str) -> String {
    let s = app.radio.settings();
    if !s.callsign.is_empty() && [&s.callsign, &s.discord_name].iter().any(|n| same(n, name)) {
        return s.callsign;
    }
    let names = app.radio.hails.names.lock().unwrap();
    names.values().find(|k| !k[0].is_empty() && k.iter().any(|n| same(n, name))).map_or_else(|| name.to_owned(), |k| k[0].clone())
}

/// Everybody who can answer here, and whether people without VerseLink may answer by voice.
async fn here(app: &App) -> (Vec<String>, bool) {
    let mut ids = vec![SELF.to_owned()];
    let mut names = vec![own_name(app)];
    if let Squad::Host(h) = &*app.squad.lock().await {
        for m in h.state().members {
            names.push(m.handle);
            if !m.is_host && !m.away {
                ids.push(m.id);
            }
        }
    }
    let others = hears(app) && listening::heard_names(app).iter().any(|p| !names.iter().any(|n| same(n, p)));
    (ids, others)
}

/// Somebody in the voice channel: a player of the session, or only a voice. And what the station calls them.
pub(super) async fn who(app: &App, p: &Person) -> (String, String) {
    let is = |n: &str| same(n, &p.name);
    let or = |n: String| if n.is_empty() { p.name.clone() } else { n };
    let s = app.radio.settings();
    if is(&s.callsign) || is(&s.discord_name) {
        return (SELF.into(), or(s.callsign));
    }
    let mut alone = true;
    if let Squad::Host(h) = &*app.squad.lock().await {
        let names = app.radio.hails.names.lock().unwrap();
        for m in h.state().members {
            let known = names.get(&m.id);
            if is(&m.handle) || known.is_some_and(|k| k.iter().any(|n| is(n))) {
                return if m.is_host { (SELF.into(), or(s.callsign)) } else { (m.id.clone(), or(known.map(|k| k[0].clone()).unwrap_or_default())) };
            }
            alone &= m.is_host;
        }
    }
    // One person in the channel, nobody else in the session, and the player never said what they are called there: that is them.
    if alone && s.discord_name.is_empty() && listening::people(app) == 1 {
        return (SELF.into(), or(s.callsign));
    }
    (format!("d:{}", p.id), p.name.clone())
}

/// The list changed: this PC's page and overlay, and the squadmates'.
pub(super) fn spread(app: &St, aloud: bool) {
    let v = app.radio.hails.board.lock().unwrap().view(SELF);
    fresh(app, v, aloud);
    command::spread(app);
}

/// It is about this player's own call.
fn own_news(app: &App, n: &News) -> bool {
    let (News::Asked { by: w, .. } | News::Still { by: w, .. } | News::Over { by: w, .. } | News::Coming { to: w, .. } | News::Hold { to: w, .. } | News::Off { to: w, .. } | News::Nobody { to: w } | News::Where { by: w, .. }) = n;
    let own = own_name(app);
    !own.is_empty() && *w == crate::radio::tidy(&own, 24)
}

/// `steps`: where these words are in what the command screen shows.
fn announce(app: &St, news: News, steps: (u64, u64)) {
    let line = news.line(&app.radio.settings().station, hears(app));
    say(app, line, steps);
}

/// The station says it in the channel, and the command screen shows whether that worked.
pub(super) fn say(app: &St, line: String, steps: (u64, u64)) {
    voiced(app, steps, Voice::Waiting);
    let app = app.clone();
    tokio::spawn(async move {
        let r = station_says(&app, &line, "answer").await;
        if let Err(e) = &r {
            println!("[radio] the station couldn't speak: {e}");
        }
        voiced(&app, steps, if r.is_ok() { Voice::Said } else { Voice::Failed });
    });
}

pub(super) fn voiced(app: &App, steps: (u64, u64), v: Voice) {
    app.radio.hails.board.lock().unwrap().room.voiced(steps.0, steps.1, v);
}

/// One request to the PC that keeps the list, from this player or a squadmate.
async fn handle(app: &St, from: &str, handle: &str, v: Value) -> Result<Value, String> {
    let mut loud = aloud(app).await;
    let name = Some(crate::radio::tidy(v["name"].as_str().unwrap_or(""), 24)).filter(|n| !n.is_empty()).unwrap_or_else(|| handle.to_owned());
    if from != SELF {
        app.radio.hails.names.lock().unwrap().insert(from.into(), [name.clone(), crate::radio::tidy(v["discord"].as_str().unwrap_or(""), 40)]);
    }
    let act = v["do"].as_str().unwrap_or("");
    if matches!(act, "share" | "unshare" | "place" | "say" | "again" | "close" | "where" | "connect" | "line" | "order" | "did") {
        command::take(app, from, act, &v, loud).await?;
        return listed(app, from, loud).await;
    }
    if act == "list" {
        return listed(app, from, loud).await;
    }
    let (news, steps) = {
        let mut b = app.radio.hails.board.lock().unwrap();
        let before = b.room.last();
        let news = match act {
            "ask" => Some(b.ask(from, Ask { name, ..serde_json::from_value(v.clone()).map_err(|_| "Bad request")? }, wall_ms())?),
            "answer" => {
                let r: Reply = serde_json::from_value(v["reply"].clone()).map_err(|_| "Bad request")?;
                b.answer(from, &name, v["id"].as_u64().unwrap_or(0) as u32, "", r, wall_ms())?
            }
            "spot" => {
                let p: Pos = serde_json::from_value(v["pos"].clone()).map_err(|_| "Bad request")?;
                b.spot(from, p, Duration::from_millis(v["age"].as_u64().unwrap_or(0)))?;
                None
            }
            "unspot" => {
                b.unspot(from);
                None
            }
            "over" => Some(b.over(from, wall_ms())?),
            _ => return Err("Bad request".into()),
        };
        (news, (before, b.room.last()))
    };
    // The player's own bot speaks about their own call, also when squadmates may not use it.
    if !loud && (from == SELF || news.as_ref().is_some_and(|n| own_news(app, n))) {
        loud = in_channel(app).await;
    }
    spread(app, loud);
    if let (Some(n), true) = (news, loud) {
        announce(app, n, steps);
    }
    listed(app, from, loud).await
}

/// All that this player may know of the calls. With it, their PC has everything the station said.
async fn listed(app: &St, from: &str, loud: bool) -> Result<Value, String> {
    app.radio.hails.board.lock().unwrap().room.got(from);
    let room = command::room(app, from).await;
    // Without a bot the station speaks in VerseLink, and not everybody plays that.
    let loud = loud && (from == SELF || if in_channel(app).await { inapp::bridged(app) || !inapp::only_here(app, from) } else { inapp::hears(app, from) });
    Ok(json!({ "hails": app.radio.hails.board.lock().unwrap().view(from), "aloud": loud, "station": app.radio.settings().station.name, "tests": true, "room": room }))
}

/// What a squad host does with squadmates' calls for support.
pub(in crate::server) fn from_squad(app: &St) -> crate::squad::OnHail {
    let weak = Arc::downgrade(app);
    Arc::new(move |id: String, name: String, v: Value| {
        let weak = weak.clone();
        Box::pin(async move { handle(&weak.upgrade().ok_or("The host is closing.")?, &id, &name, v).await })
    })
}

/// This player asks, answers or ends a call: on their own list, or on the host's.
pub(super) async fn act(app: &St, mut v: Value) -> Result<(), String> {
    let s = app.radio.settings();
    if matches!(v["do"].as_str(), Some("spot" | "place" | "share")) {
        position::allowed(app)?;
    }
    (v["name"], v["discord"]) = (json!(s.callsign), json!(s.discord_name));
    if v["do"] == "ask" {
        v["test"] = json!(testing(app));
    }
    let link = match &*app.squad.lock().await {
        Squad::Member(m) => Some(m.radio_link()),
        _ => None,
    };
    match link {
        Some(_) if v["test"] == true && !app.radio.hails.host_tests.load(Ordering::SeqCst) => return Err("A test would reach your squad, because the host's VerseLink is too old. They need 0.4.204 or newer.".into()),
        Some(l) => {
            let r = l.hail(v).await.map_err(|e| e.1)?;
            took(app, r);
        }
        None => {
            if !can(app).await {
                return Err("Nobody would hear it. Join or host a squad session first, or let your bot join a voice channel.".into());
            }
            handle(app, SELF, "", v).await?;
        }
    }
    Ok(())
}

/// The host's answer.
fn took(app: &St, r: Value) {
    *app.radio.hails.station.lock().unwrap() = crate::radio::tidy(r["station"].as_str().unwrap_or(""), 24);
    app.radio.hails.host_tests.store(r["tests"] == true, Ordering::SeqCst);
    fresh(app, r["hails"].clone(), r["aloud"] == true);
    command::took(app, r["room"].clone(), r["aloud"] == true);
}

/// The player tries it alone, or no longer does.
pub(super) async fn test(app: &St, on: bool) -> Result<(), String> {
    if on && own_open(app) {
        return Err("End your open call for support first.".into());
    }
    // An open test ends with the test.
    if !on && app.radio.hails.now.lock().unwrap().iter().any(|h| h["test"] == true && h["done"].is_null()) {
        act(app, json!({ "do": "over" })).await?;
    }
    *app.radio.hails.test.lock().unwrap() = on.then(std::time::Instant::now);
    app.hub.send("hail", &view(app));
    Ok(())
}

/// "That's me": the voice behind this call is the player's. The station knows their name in Discord from now on.
pub(super) fn claim(app: &St, id: u32) -> Result<(), String> {
    let mut s = app.radio.settings();
    let name = app.radio.hails.now.lock().unwrap().iter().find(|h| h["id"] == id && h["voice"] == true).and_then(|h| h["name"].as_str().map(str::to_owned)).ok_or("That call is gone.")?;
    app.radio.hails.board.lock().unwrap().claim(id, SELF, &s.callsign)?;
    s.discord_name = name;
    save(app, s)?;
    spread(app, true);
    Ok(())
}

/// The player's callsign or name in Discord changed: the host needs it to know their voice.
pub(super) fn renamed(app: &St) {
    let app = app.clone();
    tokio::spawn(async move {
        if matches!(&*app.squad.lock().await, Squad::Member(_)) {
            let _ = act(&app, json!({ "do": "list" })).await;
        }
    });
}

/// The host said that something changed. False: it knows no calls for support.
pub(super) async fn refresh(app: &St, link: &RadioLink) -> bool {
    let s = app.radio.settings();
    match link.hail(json!({ "do": "list", "name": s.callsign, "discord": s.discord_name })).await {
        Ok(r) => took(app, r),
        Err((LookError::Never, _)) => return false,
        Err(_) => {}
    }
    true
}

/// The session is over: what came from its host is gone, also the marks.
pub(in crate::server) fn left(app: &St) {
    app.radio.hails.station.lock().unwrap().clear();
    command::left(app);
    let v = app.radio.hails.board.lock().unwrap().view(SELF);
    fresh(app, v, true);
}

/// The host's words and names, as they may be shown.
fn cleaned(v: Value) -> Vec<Value> {
    let text = |v: &Value, n| json!(crate::radio::tidy(v.as_str().unwrap_or(""), n));
    let mut rows: Vec<Value> = v.as_array().into_iter().flatten().filter(|h| h["id"].is_u64()).take(16).cloned().collect();
    for h in &mut rows {
        (h["name"], h["words"], h["on"]) = (text(&h["name"], 24), text(&h["words"], 160), text(&h["on"], 40));
        let a: Vec<Value> = h["answers"].as_array().into_iter().flatten().take(64).map(|a| json!({ "name": text(&a["name"], 24), "what": a["what"], "me": a["me"] })).collect();
        h["answers"] = json!(a);
    }
    rows
}

/// What this player is told on this PC about the change, when no station says it to all.
fn lines(old: &[Value], new: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    for h in new {
        let was = old.iter().find(|o| o["id"] == h["id"]);
        let name = h["name"].as_str().unwrap_or("Somebody");
        let ended = h["done"].is_string() && was.is_some_and(|w| w["done"].is_null());
        if h["mine"] == true {
            if h["test"] == true && was.is_none() {
                out.push(format!("This is a test. {name} requests support."));
            }
            for a in h["answers"].as_array().into_iter().flatten() {
                let before = was.and_then(|w| w["answers"].as_array()?.iter().find(|b| b["name"] == a["name"]).map(|b| b["what"].clone())).unwrap_or(Value::Null);
                let who = a["name"].as_str().unwrap_or("Somebody");
                match a["what"].as_str() {
                    now if now == before.as_str() => {}
                    Some("coming") => out.push(format!("Your call was answered. {who} is on the way.")),
                    Some("hold") => out.push(format!("{who} asks you to hold on.")),
                    Some("no") if !before.is_null() => out.push(format!("{who} can't come after all.")),
                    _ => {}
                }
            }
            if ended && h["done"] == "nobody" {
                out.push("Nobody can come right now.".into());
            }
        } else if was.is_none() && h["done"].is_null() && h["my"].is_null() {
            let words = h["words"].as_str().unwrap_or("");
            out.push(format!("{name} requests support.{}", if words.is_empty() { String::new() } else { format!(" {words}") }));
        } else if ended && h["done"] != "nobody" && ["coming", "hold"].contains(&h["my"].as_str().unwrap_or("")) {
            out.push(format!("{name} no longer needs support."));
        }
    }
    out
}

fn fresh(app: &St, v: Value, aloud: bool) {
    let new = cleaned(v);
    let still;
    let mine_new = {
        let mut now = app.radio.hails.now.lock().unwrap();
        // The age of a position goes up by itself: that is no change.
        let same = |l: &[Value]| l.iter().cloned().map(|mut h| { h["where"]["age"] = Value::Null; h }).collect::<Vec<_>>();
        if same(&now) == same(&new) {
            return;
        }
        if !aloud {
            let l = lines(&now, &new);
            let s = app.radio.settings();
            // Alone on "Only me" the station itself speaks here, as it would in the channel.
            if testing(app) && s.out == Out::Me && voices(app) && !l.is_empty() {
                let (app, who) = (app.clone(), format!("{}{}. ", if s.callsign.is_empty() { String::new() } else { format!("{}, ", s.callsign) }, s.station.name));
                tokio::spawn(async move {
                    if let Err(e) = station_to_player(&app, &format!("{who}{}", l.join(" "))).await {
                        app.hub.squad(&e);
                    }
                });
            } else {
                l.iter().for_each(|l| app.hub.squad(l));
            }
        }
        let open = |l: &[Value]| l.iter().any(|h| h["mine"] == true && h["done"].is_null());
        still = open(&new);
        let mine_new = open(&new) && !open(&now);
        *now = new.clone();
        mine_new
    };
    position::follow(app, still);
    // Only the player hears these.
    if mine_new && wants_spot(app) {
        app.hub.squad("Type show location in the game chat if those who come should find you. I ask before it is sent.");
    }
    hail_place::follow(app, &new);
    app.hub.send("hail", &view(app));
    changed(app);
}

// ---------------------------------------------------------------- the position

/// The player's own call is open, and they want those who come to find them: /showlocation is wanted.
pub(in crate::server) fn wants_spot(app: &App) -> bool {
    app.radio.hails.now.lock().unwrap().iter().any(|h| h["mine"] == true && h["done"].is_null()) && app.radio.settings().hails.spot && !position::off(app)
}

/// Sends a position that the player said yes to (position.rs) to those who come.
pub(super) async fn spot(app: &St, pos: Pos, at_ms: i64) -> Result<(), String> {
    act(app, json!({ "do": "spot", "pos": pos, "age": (wall_ms() - at_ms).max(0) })).await
}

/// Those who come no longer get the position that the player sent.
pub(super) async fn take_back(app: &St) -> Result<(), String> {
    let sent = app.radio.hails.now.lock().unwrap().iter().any(|h| h["mine"] == true && h["done"].is_null() && h["spot"] == true);
    if sent { act(app, json!({ "do": "unspot" })).await } else { Ok(()) }
}

// ---------------------------------------------------------------- calls and voices

pub(super) fn incoming(app: &App) -> bool {
    app.radio.hails.now.lock().unwrap().iter().any(|h| (h["mine"] != true || h["test"] == true) && h["done"].is_null())
}

fn own_open(app: &App) -> bool {
    app.radio.hails.now.lock().unwrap().iter().any(|h| h["mine"] == true && h["done"].is_null())
}

/// What a press of this call is besides its words: a call for support, or the answer to one.
pub(super) async fn of_call(app: &App, c: &Call, line: &str) -> Option<Value> {
    let answer = |r: Reply| incoming(app).then(|| json!({ "do": "answer", "reply": r }));
    match c.kind.as_str() {
        "support" | "medic" if !own_open(app) && can(app).await => Some(json!({ "do": "ask", "words": line, "on": hail_place::named(app, line), "system": hail::system_in(line), "said": true })),
        "omw" => answer(Reply::Coming),
        "negative" => answer(Reply::No),
        _ => None,
    }
}

/// Once the player's own words are out: the station deals with what they mean.
pub(super) fn then(app: &St, v: Value, after: Duration) {
    let app = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(TURN + after).await;
        drop(app.radio.turn.clone().lock().await);
        // The host's station answers the player first, when it hears of the call only now.
        tokio::time::sleep(TURN / 2).await;
        if let Err(e) = act(&app, v).await {
            println!("[radio] {e}");
            app.hub.squad(&e);
        }
    });
}

/// What the player's own voice said, if it is about support. `names`: what the station is called.
fn meaning(names: &(Vec<String>, crate::ears::Heed), said: &str, incoming: bool, open: bool) -> Option<Value> {
    let to = asked::message(names, said);
    if let Some(m) = &to {
        if open && hail::done(m) {
            return Some(json!({ "do": "over" }));
        }
        if !open && hail::wants_support(m) {
            return Some(json!({ "do": "ask", "said": true }));
        }
    }
    let r = hail::answer_in(to.as_deref().unwrap_or(said)).filter(|_| incoming)?;
    Some(json!({ "do": "answer", "reply": r }))
}

/// After "Command" alone, this long the next words count without the name.
const NEXT: Duration = Duration::from_secs(20);

/// One of the station's own lines for `who`, never the same twice in a row.
pub(super) fn station_line(app: &App, id: &str, who: &str) -> String {
    let s = landing::own_station(app);
    let k = format!("station {id}");
    let last = app.radio.last.lock().unwrap().get(&k).cloned();
    let l = s.line(id, last.as_deref());
    app.radio.last.lock().unwrap().insert(k, l.clone());
    said_to(id, &l, who, &s.name)
}

/// Who is meant and who speaks, around one of those lines.
fn said_to(id: &str, l: &str, who: &str, me: &str) -> String {
    match id {
        "go" => format!("{}, {who}.", l.trim_end_matches(['.', '!', '?', ',', ' '])),
        _ => format!("{who}, {me}. {l}"),
    }
}

/// What the station says to the player's own words that it has nothing else to do with, as the ids of
/// its lines. It always answers. True: it waits for what they want.
/// `reach`: somebody else is there. `told`: it said already that nobody is.
fn reply_to(message: &str, open: bool, reach: bool, told: bool) -> (&'static [&'static str], bool) {
    if message.is_empty() {
        return (&["go"], true);
    }
    let l: &[&str] = match () {
        _ if hail::wants_support(message) && open => &["open"],
        _ if hail::wants_support(message) && told => &["nobody"],
        _ if hail::wants_support(message) => &["first"],
        _ if crate::ears::check(message) => &["check"],
        _ if reach || told => &["copy"],
        _ => &["copy", "alone"],
    };
    (l, false)
}

/// Notes who is there, once a second. A short gap in a squadmate's connection isn't somebody leaving.
async fn company(app: &App) {
    let h = &app.radio.hails;
    let n = if can(app).await && !asked::alone(app).await { h.company.load(Ordering::SeqCst) + 1 } else { 0 };
    h.company.store(n, Ordering::SeqCst);
    if n >= 3 {
        h.told_alone.store(false, Ordering::SeqCst);
    }
}

/// The player held their talk key: are they talking to the station? It understands them on this PC, and keeps nothing.
/// `after`: their own words are still played here for that long.
pub(super) fn spoken(app: &St, sound: Vec<f32>, after: Duration) {
    words_of(app, sound, after, false);
}

/// The player spoke to the station alone, so it needs no name.
pub(super) fn spoken_to(app: &St, sound: Vec<f32>) {
    words_of(app, sound, Duration::ZERO, true);
}

fn words_of(app: &St, sound: Vec<f32>, after: Duration, named: bool) {
    let app = app.clone();
    tokio::spawn(async move {
        if !app.listen.ready() {
            return asked::was(&app, "", "deaf");
        }
        let since = std::time::Instant::now();
        asked::began(&app);
        let listen = app.listen.clone();
        let t = match tokio::task::spawn_blocking(move || crate::hostcost::work(crate::hostcost::Job::Listen, || listen.words_of(&sound, crate::radiofx::TALK_LONGEST_S))).await {
            Ok(Ok(Some(t))) => t,
            Ok(Ok(None)) => return asked::unclear(&app, after.saturating_sub(since.elapsed())).await,
            _ => return asked::was(&app, "", "deaf"),
        };
        asked::understood(&app);
        let t = if named { asked::with_name(&app, &t) } else { t };
        understood(&app, &t, after.saturating_sub(since.elapsed())).await;
    });
}

pub(super) async fn understood(app: &St, said: &str, after: Duration) {
    let s = app.radio.settings();
    let names = asked::names(app);
    let can = can(app).await;
    // Nobody else hears it: whatever the player says is for the station.
    let alone = asked::alone(app).await;
    // Whether their position may go to those who come.
    let to = asked::message(&names, said);
    if position::said(app, to.as_deref().unwrap_or(said), to.is_some() || alone).await {
        return asked::was(app, said, "yes");
    }
    if let Some(mut v) = meaning(&names, said, incoming(app), own_open(app)).filter(|_| can) {
        if v["do"] == "ask" {
            v["on"] = json!(hail_place::named(app, said));
            v["system"] = json!(hail::system_in(said));
        }
        asked::was(app, said, "yes");
        return then(app, v, after);
    }
    let waited = app.radio.hails.open.lock().unwrap().take().is_some_and(|t| t.elapsed() < NEXT);
    let Some(message) = asked::message(&names, said).or_else(|| (waited || alone).then(|| said.trim().to_owned())) else { return asked::was(app, said, "no") };
    asked::was(app, said, "yes");
    // They want to land or to leave: the same as their key.
    if let Some(a) = crate::landing::spoken(&message) {
        tokio::time::sleep(after).await;
        let _ = landing::request(app, landing::By::Voice, Some(a)).await;
        return;
    }
    let told = app.radio.hails.told_alone.load(Ordering::SeqCst);
    let (ids, more) = reply_to(&message, own_open(app), can && !alone, told);
    let who = if s.callsign.is_empty() { "Pilot" } else { &s.callsign };
    let mut line = match ids[0] {
        "open" => said_to("", "Your call is still open.", who, &asked::called(app)),
        "first" => said_to("", "I hear you, but nobody else is here.", who, &asked::called(app)),
        id => station_line(app, id, who),
    };
    if ids.contains(&"alone") {
        // Only the line itself: it was said already who speaks to whom.
        let l = station_line(app, "alone", "");
        line = format!("{line} {}", l.split_once(". ").map_or(l.as_str(), |x| x.1));
    }
    if ids == ["first"] || ids.contains(&"alone") {
        app.radio.hails.told_alone.store(true, Ordering::SeqCst);
    }
    let since = std::time::Instant::now();
    // The squad hears the player and the station here: a message for it is passed on, as in the voice channel.
    if s.out.in_app() && !alone && asked::for_all(&message) && matches!(&*app.squad.lock().await, Squad::Host(_)) {
        let who = if s.callsign.is_empty() { "A pilot" } else { &s.callsign };
        line = format!("{} {}", s.station.to_all(), listening::relay(app, who, &message).await);
    }
    tokio::time::sleep((TURN + after).saturating_sub(since.elapsed())).await;
    if let Err(e) = station_to_player(app, &line).await {
        println!("[radio] the station couldn't answer: {e}");
        app.hub.squad(&e);
    }
    if more {
        *app.radio.hails.open.lock().unwrap() = Some(std::time::Instant::now());
    }
}

/// Somebody told the listening station something about support. What the station says to that and where it is on the command screen, or None: it is another message.
/// `relay`: their words in the station's.
pub(super) async fn told<F: std::future::Future<Output = String>>(app: &St, p: &Person, message: &str, relay: impl FnOnce(String) -> F) -> Option<(String, (u64, u64))> {
    // On a squadmate's PC the list is the host's, and this bot isn't part of that session.
    if matches!(&*app.squad.lock().await, Squad::Member(_)) {
        return None;
    }
    told_by(app, who(app, p).await, message, relay).await
}

/// The same for somebody whose id and callsign are known.
pub(super) async fn told_by<F: std::future::Future<Output = String>>(app: &St, (id, name): (String, String), message: &str, relay: impl FnOnce(String) -> F) -> Option<(String, (u64, u64))> {
    let station = app.radio.settings().station;
    let me = station.name.clone();
    let (news, more, steps) = {
        let mut b = app.radio.hails.board.lock().unwrap();
        let before = b.room.last();
        let (news, more) = if hail::done(message) {
            (b.over(&id, wall_ms()).ok()?, false)
        } else if hail::wants_support(message) {
            let ask = Ask { name: name.clone(), on: hail_place::named(app, message), system: hail::system_in(message).into(), said: true, test: id == SELF && testing(app), ..Default::default() };
            match b.ask(&id, ask, wall_ms()) {
                Ok(n) => (n, hail::says_more(message)),
                Err(e) => return Some((format!("{}, {me}. {e}", name), (0, 0))),
            }
        } else {
            let r = hail::answer_in(message).filter(|_| b.anything_for(&id))?;
            match b.answer(&id, &name, 0, message, r, wall_ms()).ok()? {
                Some(n) => (n, hail::says_more(message)),
                None => return Some((format!("Copy, {}.", name), (0, 0))),
            }
        };
        let steps = (before, b.room.last());
        b.room.voiced(steps.0, steps.1, Voice::Waiting);
        (news, more, steps)
    };
    spread(app, true);
    let line = news.line(&station, true);
    if !more {
        return Some((if matches!(news, News::Off { .. }) || !line.is_empty() { line } else { format!("Copy, {}.", name) }, steps));
    }
    // Their own words too: where they are, how long it takes.
    let words = relay(name.clone()).await;
    let line = match &news {
        News::Asked { .. } => line.replacen(&format!("{} requests support.", crate::radio::tidy(&name, 24)), &words, 1),
        News::Coming { to, .. } | News::Hold { to, .. } | News::Off { to, .. } => format!("{to}, {me}. {words}"),
        _ => line,
    };
    Some((line, steps))
}

/// Watches the open calls, for as long as the app runs.
pub(in crate::server) fn begin(app: &St) {
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            let Some(app) = weak.upgrade() else { break };
            asked::tell(&app).await;
            position::tick(&app);
            company(&app).await;
            if !matches!(&*app.squad.lock().await, Squad::None) {
                command::tick(&app).await;
            }
            if app.radio.hails.board.lock().unwrap().empty() {
                continue;
            }
            // Nobody is left to come: the session ended and the bot is gone.
            if matches!(&*app.squad.lock().await, Squad::Member(_)) || !can(&app).await {
                *app.radio.hails.board.lock().unwrap() = Default::default();
                if !matches!(&*app.squad.lock().await, Squad::Member(_)) {
                    fresh(&app, json!([]), true);
                }
                continue;
            }
            let (ids, others) = here(&app).await;
            let (news, changed, steps) = {
                let mut b = app.radio.hails.board.lock().unwrap();
                let before = b.room.last();
                let gone = b.room.voices(&pasted::may(&app));
                let (news, changed) = b.tick(&ids, others, wall_ms());
                let changed = changed || gone;
                (news, changed, (before, b.room.last()))
            };
            if news.is_empty() && !changed {
                continue;
            }
            let loud = aloud(&app).await || (news.iter().any(|n| own_news(&app, n)) && in_channel(&app).await);
            spread(&app, loud);
            if loud {
                news.into_iter().for_each(|n| announce(&app, n, steps));
            }
        }
    });
}

/// A made-up call for the overlay: where does it sit, how does it look? Nobody else sees it.
pub(super) fn example(app: &App) {
    let mut v = view(app);
    v["demo"] = json!(true);
    app.hub.send("hail", &v);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_station_always_has_an_answer() {
        assert_eq!(reply_to("", false, true, false), (&["go"][..], true));
        assert_eq!(reply_to("radio check", false, true, false).0, ["check"]);
        assert_eq!(reply_to("I need support", true, true, false).0, ["open"]);
        assert_eq!(reply_to("landing", false, true, false).0, ["copy"]);
        // That nobody is here, it says once.
        assert_eq!((reply_to("landing", false, false, false).0, reply_to("landing", false, false, true).0), (&["copy", "alone"][..], &["copy"][..]));
        assert_eq!((reply_to("I need support", false, false, false).0, reply_to("I need support", false, false, true).0), (&["first"][..], &["nobody"][..]));
        let mut s = crate::radio::Station::default();
        assert_eq!(said_to("go", &s.line("go", None), "Eagle One", "Command"), "Go ahead, Eagle One.");
        assert_eq!(said_to("copy", &s.line("copy", None), "Eagle One", "Command"), "Eagle One, Command. Copy that.");
        // Never the same twice, and the player's own lines instead of the ready ones.
        assert!((0..50).all(|_| s.line("copy", Some("Copy that.")) != "Copy that."));
        s.lines.insert("copy".into(), vec!["Aye.".into()]);
        assert_eq!((s.line("copy", None), s.line("copy", Some("Aye."))), ("Aye.".into(), "Aye.".into()));
    }

    #[test]
    fn the_own_voice_means_something() {
        let n = (vec!["Command".to_owned()], Default::default());
        let m = |t: &str, i, o| meaning(&n, t, i, o).map(|v| format!("{} {}", v["do"].as_str().unwrap(), v["reply"].as_str().unwrap_or("")).trim().to_owned());
        assert_eq!(m("Command, I need support at Daymar.", false, false).as_deref(), Some("ask"));
        // Only to the station, and once.
        assert_eq!(m("I need support at Daymar.", false, false), None);
        assert_eq!(m("Command, I need support at Daymar.", false, true), None);
        assert_eq!(m("I'm on my way, two minutes.", true, false).as_deref(), Some("answer coming"));
        assert_eq!(m("Command, hold on.", true, false).as_deref(), Some("answer hold"));
        assert_eq!(m("I'm on my way, two minutes.", false, false), None);
        assert_eq!(m("Command, I don't need support any more.", false, true).as_deref(), Some("over"));
    }
}
