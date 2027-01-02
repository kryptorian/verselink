//! The command screen (web/command) at work: everybody in the session with what they answered and
//! where they are, if they agreed to share that, and what Command says. The PC that hosts the session
//! keeps it (command.rs); squadmates get their part along with the calls for support.
//!
//! Everybody in the session sees the calls and the shared positions. Only the host, and the one
//! squadmate they put at the station, see who said what to whom, and can speak for Command.
//! Positions come only from the player's own /showlocation line, after they agreed on this PC.
//! Nothing here reads the game.

use super::*;
use crate::{
    hail::SELF,
    nav::Pos,
};

/// This PC's side of it.
#[derive(Default)]
pub(in crate::server) struct Local {
    /// The player agreed for this session: their star system, and the planet or moon they picked.
    yes: std::sync::Mutex<Option<(String, String)>>,
    /// As this player sees it, from the host's or from this PC's own.
    now: std::sync::Mutex<Value>,
    /// One at a time, so that the newest is what stays.
    turn: Mutex<()>,
    /// What squadmates have been told of last.
    told: std::sync::Mutex<Value>,
    /// The newest line of Command that this player was told.
    noted: std::sync::Mutex<Option<u64>>,
    load: std::sync::Mutex<Option<crate::pcload::Meter>>,
    /// A number for each person who is only in the voice channel. It stays theirs, so that a waypoint never
    /// jumps to somebody else, and squadmates' PCs never get Discord's own.
    voices: std::sync::Mutex<HashMap<u64, usize>>,
}

/// Somebody the calls can be about: known here by `key`, to others by `id`.
struct Pilot {
    key: String,
    id: String,
    name: String,
    host: bool,
    app: bool,
    away: bool,
    /// None: the station doesn't listen, so nobody knows.
    voice: Option<bool>,
}

/// Everybody in the session, and those who are only in the voice channel.
async fn roster(app: &St) -> Vec<Pilot> {
    let (own, listens) = (hails::own_name(app), hails::hears(app));
    let discord = app.radio.settings().discord_name;
    let mut heard = if listens { listening::heard_people(app) } else { vec![] };
    let mut here = |names: &[&str]| {
        let at = heard.iter().position(|h| names.iter().any(|n| hails::same(n, &h.1)));
        at.map(|i| heard.remove(i));
        listens.then_some(at.is_some())
    };
    let mut out = Vec::new();
    match &*app.squad.lock().await {
        Squad::Host(h) => {
            let names = app.radio.hails.names.lock().unwrap();
            for m in h.state().members {
                let known = names.get(&m.id);
                let name = if m.is_host { own.clone() } else { known.map(|k| k[0].clone()).unwrap_or_default() };
                let name = if name.is_empty() { m.handle.clone() } else { name };
                let in_discord = if m.is_host { discord.as_str() } else { known.map_or("", |k| k[1].as_str()) };
                let voice = here(&[&name, &m.handle, in_discord]);
                out.push(Pilot { key: if m.is_host { SELF.into() } else { m.id.clone() }, id: m.id, name, host: m.is_host, app: true, away: m.away && !m.is_host, voice });
            }
        }
        _ => {
            let voice = here(&[&own, &discord]);
            out.push(Pilot { key: SELF.into(), id: SELF.into(), name: if own.is_empty() { "You".into() } else { own }, host: true, app: true, away: false, voice });
        }
    }
    for (id, name) in heard {
        let mut v = app.radio.hails.cmd.voices.lock().unwrap();
        let i = v.len() + 1;
        out.push(Pilot { key: format!("d:{id}"), id: format!("v{}", v.entry(id).or_insert(i)), name, host: false, app: false, away: false, voice: Some(true) });
    }
    out
}

/// Somebody is in the voice channel who isn't in VerseLink.
pub(super) async fn guests(app: &St) -> bool {
    roster(app).await.iter().any(|p| !p.app)
}

/// All that this player may see of it.
pub(super) async fn room(app: &St, who: &str) -> Value {
    let all = roster(app).await;
    let bot = app.radio.bot.lock().await.as_ref().is_some_and(Bot::on);
    let b = app.radio.hails.board.lock().unwrap();
    let commands = who == SELF || b.room.control.as_deref() == Some(who);
    let id = |key: &str| json!(all.iter().find(|p| p.key == key).map(|p| p.id.as_str()));
    let mut calls = b.calls();
    for c in &mut calls {
        c["who"] = id(c["who"].as_str().unwrap_or(""));
        for a in c["answers"].as_array_mut().into_iter().flatten() {
            a["who"] = id(a["who"].as_str().unwrap_or(""));
        }
    }
    let pilots: Vec<Value> = all.iter().map(|p| {
        json!({ "id": p.id, "name": p.name, "host": p.host, "app": p.app, "away": p.away, "voice": p.voice, "share": b.room.shared(&p.key), "control": b.room.control.as_deref() == Some(&p.key) })
    }).collect();
    let (line, lines) = private::view(app, who, commands);
    let pairs: Vec<Value> = private::pairs(app).iter().map(|p| json!([id(&p[0]), id(&p[1])])).collect();
    let mut v = json!({ "line": line, "lines": lines, "pairs": pairs, "overheard": app.radio.settings().app.overheard, "connects": true, "only": true, "typed": true, "me": id(who), "commands": commands, "pilots": pilots, "calls": calls, "notes": b.room.notes(who) });
    // Who gives the orders on foot. They see who did them, and so does the host.
    v["commander"] = id(b.room.commander.as_deref().unwrap_or(SELF));
    v["leads"] = json!(b.room.leads(who));
    if who == SELF || b.room.leads(who) {
        v["orders"] = b.room.orders();
    }
    // For everybody: whether people on Discord are part of it, and how.
    v["discord"] = if bot { json!({ "tell": inapp::bridged(app), "chat": pasted::view(app) }) } else { Value::Null };
    if commands {
        let app: Vec<(String, String)> = all.iter().filter(|p| p.app).map(|p| (p.key.clone(), p.name.clone())).collect();
        v["log"] = b.room.log(&app);
        v["heard"] = json!(all.iter().filter(|p| p.voice == Some(true)).count());
    }
    v
}

/// Without what changes by itself.
fn still(v: &Value) -> Value {
    let mut v = v.clone();
    for p in v["pilots"].as_array_mut().into_iter().flatten() {
        if let Some(s) = p["share"].as_object_mut() {
            s.remove("age");
            s.remove("at");
        }
    }
    v
}

/// Positions get the time they were typed, by this PC's clock.
fn dated(mut v: Value) -> Value {
    let now = wall_ms();
    for p in v["pilots"].as_array_mut().into_iter().flatten() {
        if let Some(age) = p["share"]["age"].as_u64() {
            p["share"]["at"] = json!(now - age.min(600_000) as i64);
        }
    }
    v
}

fn keep(app: &St, v: Value, aloud: bool) {
    let c = &app.radio.hails.cmd;
    let v = dated(v);
    if still(&c.now.lock().unwrap()) == still(&v) {
        return;
    }
    // What Command told this player, when no station says it in the channel.
    let known = *c.noted.lock().unwrap();
    for n in v["notes"].as_array().into_iter().flatten().filter(|n| known.is_some_and(|k| n["n"].as_u64() > Some(k))) {
        let text = n["text"].as_str().unwrap_or_default();
        match n["order"].as_object() {
            // The commander's own order comes back to them too.
            Some(_) if n["order"]["mine"] == true => {}
            Some(o) => scenes::ordered(app, n["n"].as_u64().unwrap_or(0), o["by"].as_str().unwrap_or("Your commander"), text, o["emote"].as_str().unwrap_or("")),
            None => scenes::heard(app, "Command", text),
        }
    }
    let new = v["notes"].as_array().into_iter().flatten().filter_map(|n| n["n"].as_u64()).max().unwrap_or(0);
    let old = c.noted.lock().unwrap().replace(new);
    for n in v["notes"].as_array().into_iter().flatten().filter(|n| old.is_some_and(|o| n["n"].as_u64() > Some(o))) {
        let text = n["text"].as_str().unwrap_or("");
        if n["order"].is_object() {
            // In writing, if their commander's own voice doesn't reach the squad.
            if n["order"]["mine"] != true && n["order"]["spoken"] != true {
                app.hub.squad(&format!("{}: {text}", n["order"]["by"].as_str().unwrap_or("Your commander")));
            }
        } else if !aloud && v["commands"] != true {
            app.hub.squad(&format!("Command: {text}"));
        }
    }
    *c.noted.lock().unwrap() = Some(new.max(old.unwrap_or(0)));
    hail_place::follow_pilots(app, v["pilots"].as_array().map_or(&[], Vec::as_slice));
    private::follow(app, &v["line"]);
    *c.now.lock().unwrap() = v;
    let app = app.clone();
    tokio::spawn(async move { app.hub.send("command", &view(&app).await) });
}

/// This PC keeps the calls and something changed: its own screen, and the squadmates.
pub(super) fn spread(app: &St) {
    let app = app.clone();
    tokio::spawn(async move { look(&app, true).await });
}

/// Every second or so while a session is on.
pub(super) async fn tick(app: &St) {
    if matches!(&*app.squad.lock().await, Squad::Member(_)) {
        // The host may be out of reach: an old position goes all the same.
        let mut v = app.radio.hails.cmd.now.lock().unwrap().clone();
        let mut old = false;
        for p in v["pilots"].as_array_mut().into_iter().flatten() {
            if p["share"]["at"].as_i64().is_some_and(|at| wall_ms() - at > 600_000) {
                p["share"] = json!({ "system": p["share"]["system"], "on": p["share"]["on"] });
                old = true;
            }
        }
        if old {
            keep(app, v, true);
        }
        return;
    }
    look(app, false).await;
}

async fn look(app: &St, tell: bool) {
    let c = &app.radio.hails.cmd;
    let _mine = c.turn.lock().await;
    if matches!(&*app.squad.lock().await, Squad::Member(_)) {
        return;
    }
    app.radio.hails.board.lock().unwrap().room.got(SELF);
    if let Squad::Host(h) = &*app.squad.lock().await {
        // A direct call with somebody who is gone ends soon, or the player talks into it and nobody hears them.
        let here: Vec<String> = h.here().into_iter().chain([SELF.into()]).collect();
        private::tick(app, &here);
    }
    let all = room(app, SELF).await;
    let mut theirs = still(&all);
    // Who is in a call with whom: only that something changed goes to all, each asks for their own.
    theirs["lines"] = private::view(app, SELF, true).1;
    // Only somebody at the station sees who got what.
    if app.radio.hails.board.lock().unwrap().room.control.is_none() {
        theirs["log"] = Value::Null;
        theirs["heard"] = Value::Null;
    }
    let changed = std::mem::replace(&mut *c.told.lock().unwrap(), theirs.clone()) != theirs;
    if tell || changed {
        app.radio.squad_voice.lock().unwrap().tell(json!({ "hail": true }));
    }
    keep(app, all, hails::aloud(app).await);
}

/// The host's words, as they may be shown.
fn cleaned(v: Value) -> Value {
    let text = |v: &Value, n| json!(crate::radio::tidy(v.as_str().unwrap_or(""), n));
    let rows = |v: &Value, n: usize| v.as_array().into_iter().flatten().take(n).cloned().collect::<Vec<_>>();
    let names = |v: &Value| json!(rows(v, 64).iter().map(|n| text(n, 40)).collect::<Vec<_>>());
    let id = |v: &Value| if v.is_string() { text(v, 40) } else { Value::Null };
    let pilots: Vec<Value> = rows(&v["pilots"], 100).iter().map(|p| {
        let s = &p["share"];
        let mut share = Value::Null;
        if s.is_object() {
            share = json!({ "system": text(&s["system"], 20), "on": text(&s["on"], 40) });
            if let Ok(pos) = serde_json::from_value::<Pos>(s["pos"].clone()) {
                if [pos.x, pos.y, pos.z].iter().all(|v| v.is_finite() && v.abs() < 1e14) {
                    (share["pos"], share["age"], share["n"]) = (json!(pos), json!(s["age"].as_u64().unwrap_or(0)), json!(s["n"].as_u64().unwrap_or(0)));
                }
            }
        }
        json!({ "id": id(&p["id"]), "name": text(&p["name"], 40), "host": p["host"] == true, "app": p["app"] == true, "away": p["away"] == true, "voice": p["voice"].as_bool(), "control": p["control"] == true, "share": share })
    }).collect();
    let calls: Vec<Value> = rows(&v["calls"], 16).iter().map(|c| json!({
        "id": c["id"].as_u64(), "who": id(&c["who"]), "name": text(&c["name"], 24), "words": text(&c["words"], 160), "on": text(&c["on"], 40), "system": text(&c["system"], 20), "atMs": c["atMs"].as_i64(), "spot": c["spot"] == true, "done": c["done"].as_str().map(|d| crate::radio::tidy(d, 10)),
        "answers": rows(&c["answers"], 64).iter().map(|a| json!({ "who": id(&a["who"]), "name": text(&a["name"], 24), "what": text(&a["what"], 10) })).collect::<Vec<_>>(),
    })).collect();
    let line = &v["line"];
    let line = if line["n"].is_u64() { json!({ "n": line["n"], "with": text(&line["with"], 40), "on": line["on"] == true, "yes": line["yes"] == true, "asks": line["asks"] == true }) } else { Value::Null };
    let lines: Vec<Value> = rows(&v["lines"], 40).iter().map(|l| json!({ "n": l["n"].as_u64(), "names": names(&l["names"]), "on": l["on"] == true })).collect();
    let pairs: Vec<Value> = rows(&v["pairs"], 40).iter().map(|p| json!([id(&p[0]), id(&p[1])])).collect();
    let mut out = json!({ "line": line, "lines": lines, "pairs": pairs, "overheard": v["overheard"] == true, "connects": v["connects"] == true, "only": v["only"] == true, "typed": v["typed"] == true, "me": id(&v["me"]), "commands": v["commands"] == true, "pilots": pilots, "calls": calls,
        "notes": rows(&v["notes"], 60).iter().map(|n| json!({ "n": n["n"].as_u64(), "text": text(&n["text"], 200), "all": n["all"] == true, "atMs": n["atMs"].as_i64() })).collect::<Vec<_>>() });
    if v["commander"].is_string() {
        (out["commander"], out["leads"]) = (id(&v["commander"]), json!(v["leads"] == true));
        for (n, o) in out["notes"].as_array_mut().into_iter().flatten().zip(rows(&v["notes"], 60)).filter(|(_, o)| o["order"].is_object()) {
            let o = &o["order"];
            n["order"] = json!({ "by": text(&o["by"], 40), "mine": o["mine"] == true, "emote": text(&o["emote"], 40), "spoken": o["spoken"] == true });
        }
    }
    if v["orders"].is_array() {
        out["orders"] = json!(rows(&v["orders"], 6).iter().map(|o| json!({ "n": o["n"].as_u64(), "text": text(&o["text"], 200), "atMs": o["atMs"].as_i64(), "to": names(&o["to"]), "done": names(&o["done"]) })).collect::<Vec<_>>());
    }
    if v["discord"].is_object() {
        out["discord"] = json!({ "tell": v["discord"]["tell"] == true, "chat": v["discord"]["chat"].as_str().map(|c| crate::radio::tidy(c, 10)) });
    }
    if v["log"].is_array() {
        out["heard"] = json!(v["heard"].as_u64());
        out["log"] = json!(rows(&v["log"], 60).iter().map(|s| json!({
            "n": s["n"].as_u64(), "call": s["call"].as_u64(), "atMs": s["atMs"].as_i64(), "by": text(&s["by"], 10), "from": text(&s["from"], 40), "to": names(&s["to"]), "text": text(&s["text"], 200), "voice": text(&s["voice"], 10), "got": names(&s["got"]), "not": names(&s["not"]),
        })).collect::<Vec<_>>());
    }
    out
}

/// What the host's PC sent along with the calls. Null: its VerseLink is too old for this.
pub(super) fn took(app: &St, v: Value, aloud: bool) {
    if v.is_object() {
        let v = cleaned(v);
        // The player stopped sharing, but that never reached the host.
        let mine = v["pilots"].as_array().into_iter().flatten().any(|p| p["id"] == v["me"] && p["share"].is_object());
        if mine && !sharing(app) {
            let app = app.clone();
            tokio::spawn(async move {
                let _ = hails::act(&app, json!({ "do": "unshare" })).await;
            });
        }
        keep(app, v, aloud);
    } else {
        *app.radio.hails.cmd.now.lock().unwrap() = Value::Null;
    }
}

/// The session is over: nothing of it stays, and the player is asked again in the next one.
pub(super) fn left(app: &St) {
    app.radio.hails.board.lock().unwrap().room = Default::default();
    private::left(app);
    let c = &app.radio.hails.cmd;
    *c.yes.lock().unwrap() = None;
    *c.noted.lock().unwrap() = None;
    *c.told.lock().unwrap() = Value::Null;
    *c.now.lock().unwrap() = Value::Null;
    hail_place::follow_pilots(app, &[]);
    let app = app.clone();
    tokio::spawn(async move { app.hub.send("command", &view(&app).await) });
}

/// One request about it to the PC that keeps it. `loud`: the station can say it in the channel.
pub(super) async fn take(app: &St, from: &str, act: &str, v: &Value, loud: bool) -> Result<(), String> {
    let text = |k: &str| v[k].as_str().unwrap_or("").to_owned();
    let call = v["id"].as_u64().unwrap_or(0) as u32;
    if act == "where" {
        let (news, steps) = {
            let mut b = app.radio.hails.board.lock().unwrap();
            let (any, before) = (from == SELF || b.room.control.as_deref() == Some(from), b.room.last());
            (b.whereabouts(call, from, any, &text("system"), wall_ms())?, (before, b.room.last()))
        };
        if let Some(n) = news {
            if loud {
                hails::say(app, n.line(&app.radio.settings().station, hails::hears(app)), steps);
            }
            hails::spread(app, loud);
        }
        return Ok(());
    }
    if act == "order" || act == "did" {
        let all = roster(app).await;
        let who = all.iter().find(|p| p.key == from).map(|p| p.name.clone()).unwrap_or_default();
        {
            let mut b = app.radio.hails.board.lock().unwrap();
            if act == "did" {
                b.room.did(from, &who, v["n"].as_u64().unwrap_or(0));
            } else {
                let to = text("to");
                let to = if to.is_empty() { vec![] } else { vec![all.iter().find(|p| p.id == to && p.app).map(|p| (p.key.clone(), p.name.clone())).ok_or("They aren't here any more.")?] };
                b.room.order(crate::command::Order { by: (from.into(), who), emote: text("emote"), spoken: v["spoken"] == true, ..Default::default() }, to, &text("text"), wall_ms())?;
            }
        }
        spread(app);
        return Ok(());
    }
    if act == "line" {
        let any = from == SELF || app.radio.hails.board.lock().unwrap().room.control.as_deref() == Some(from);
        private::answer(app, from, v["n"].as_u64().unwrap_or(0), v["yes"] == true, any)?;
        spread(app);
        return Ok(());
    }
    if act == "connect" {
        let any = from == SELF || app.radio.hails.board.lock().unwrap().room.control.as_deref() == Some(from);
        let all = roster(app).await;
        let find = |k: &str| {
            let p = all.iter().find(|p| p.id == text(k)).ok_or("They aren't here any more.")?;
            if !p.app || p.away { Err(format!("{} isn't in VerseLink now.", p.name)) } else { Ok((p.key.clone(), p.name.clone())) }
        };
        let (a, b) = (find("a")?, find("b")?);
        // Two pilots may do it themselves once one of them comes to the other's support.
        let calls = app.radio.hails.board.lock().unwrap().calls();
        let helps = |x: &str, y: &str| calls.iter().any(|c| c["done"].is_null() && c["who"] == x && c["answers"].as_array().is_some_and(|l| l.iter().any(|w| w["who"] == y && w["what"] == "coming")));
        if !any && !(from == a.0 || from == b.0) {
            return Err("Only the host and the station controller can do that.".into());
        }
        if !any && !helps(&a.0, &b.0) && !helps(&b.0, &a.0) {
            return Err("You can talk directly once one of you is on the way to the other. Before that, Command can connect you.".into());
        }
        private::connect(app, a, b, from)?;
        spread(app);
        return Ok(());
    }
    if matches!(act, "say" | "again" | "close") {
        let all = roster(app).await;
        let (line, steps) = {
            let mut b = app.radio.hails.board.lock().unwrap();
            if from != SELF && b.room.control.as_deref() != Some(from) {
                return Err("Only the host and the station controller can do that.".into());
            }
            let me = app.radio.settings().station;
            let before = b.room.last();
            let line = match act {
                "again" => b.again(call, wall_ms())?.line(&me, hails::hears(app)),
                "close" => b.close(call, wall_ms())?.line(&me, hails::hears(app)),
                _ => {
                    let to = text("to");
                    let to = if to.is_empty() { vec![] } else { vec![all.iter().find(|p| p.id == to).map(|p| (p.key.clone(), p.name.clone())).ok_or("They aren't here any more.")?] };
                    let said = crate::radio::tidy(&text("text"), 160);
                    let line = to.first().map_or_else(|| format!("{} {said}", me.to_all()), |t| format!("{}, {}. {said}", t.1, me.name));
                    let call = if b.open(call) { call } else { 0 };
                    b.room.command(call, to, &said, wall_ms())?;
                    line
                }
            };
            (line, (before, b.room.last()))
        };
        if loud {
            hails::say(app, line, steps);
        }
        hails::spread(app, loud);
        return Ok(());
    }
    {
        let mut b = app.radio.hails.board.lock().unwrap();
        match act {
            "share" => b.room.share(from, &text("system"), &text("on"))?,
            "unshare" => b.room.unshare(from),
            _ => {
                let p: Pos = serde_json::from_value(v["pos"].clone()).map_err(|_| "Bad request")?;
                b.room.place(from, p, Duration::from_millis(v["age"].as_u64().unwrap_or(0)))?;
            }
        }
    }
    spread(app);
    Ok(())
}

// ---------------------------------------------------------------- the player's own position

/// Whom the player can talk with directly: the one who comes to them, or to whom they come. Their own id first.
pub(super) fn partner(app: &App) -> Option<(String, String)> {
    let v = app.radio.hails.cmd.now.lock().unwrap();
    let me = v["me"].as_str()?;
    let comes = |c: &Value, id: Option<&str>| c["answers"].as_array()?.iter().rev().find(|a| a["what"] == "coming" && id.is_none_or(|i| a["who"] == i))?["who"].as_str().map(str::to_owned);
    v["calls"].as_array()?.iter().rev().filter(|c| c["done"].is_null()).find_map(|c| if c["who"] == me { comes(c, None) } else { comes(c, Some(me)).and(c["who"].as_str().map(str::to_owned)) }).map(|to| (me.to_owned(), to))
}

/// The host's VerseLink can do this.
pub(super) fn knows(app: &App, what: &str) -> bool {
    app.radio.hails.cmd.now.lock().unwrap()[what] == true
}

/// The player gives the squad's orders on foot. None: no session, or its host's VerseLink doesn't know that.
pub(in crate::server) fn leads(app: &App) -> Option<bool> {
    let v = app.radio.hails.cmd.now.lock().unwrap();
    v["commander"].is_string().then(|| v["leads"] == true)
}

/// An order by its commander, or the player's word that they did one.
pub(in crate::server) async fn send(app: &St, v: Value) -> Result<(), String> {
    if matches!(&*app.squad.lock().await, Squad::None) {
        return Err("Host or join a squad session first.".into());
    }
    hails::act(app, v).await
}

/// The player agreed, in this session.
pub(in crate::server) fn sharing(app: &App) -> bool {
    app.radio.hails.cmd.yes.lock().unwrap().is_some()
}

/// Ends the sharing with the squad, if it is on. Off on this PC at once, whether or not the host can be reached.
pub(super) async fn stop_sharing(app: &St) -> Result<(), String> {
    if app.radio.hails.cmd.yes.lock().unwrap().take().is_none() {
        return Ok(());
    }
    hails::act(app, json!({ "do": "unshare" })).await
}

/// The player typed /showlocation: for those who come, for the squad, or both.
pub(in crate::server) async fn typed(app: &St, pos: Pos, at_ms: i64) {
    if position::off(app) {
        return;
    }
    if !sharing(app) {
        if hails::wants_spot(app) {
            position::ask(app, pos, at_ms);
        }
        return;
    }
    // The player agreed already that the whole squad gets what they type: those who come too.
    if hails::wants_spot(app) {
        if let Err(e) = hails::spot(app, pos, at_ms).await {
            app.hub.squad(&e);
        }
    }
    match hails::act(app, json!({ "do": "place", "pos": pos, "age": (wall_ms() - at_ms).max(0) })).await {
        Ok(()) => {
            let lost = crate::nav::body_local(pos) && app.radio.hails.cmd.yes.lock().unwrap().as_ref().is_some_and(|y| y.1.is_empty());
            app.hub.squad(if lost { "Your squad has your position, but not the planet or moon. Pick it on the Command page." } else { "Your squad has your position." });
        }
        Err(e) => app.hub.squad(&format!("Your position wasn't shared: {e}")),
    }
}

// ---------------------------------------------------------------- the page

/// The room, and how far everybody is from each call and from the player.
pub(super) async fn view(app: &St) -> Value {
    let (role, selfid) = match &*app.squad.lock().await {
        Squad::None => ("none", None),
        Squad::Host(h) => ("host", Some(h.state().name)),
        Squad::Member(m) => ("member", m.view().0.map(|s| s.name)),
    };
    let c = &app.radio.hails.cmd;
    let mut v = c.now.lock().unwrap().clone();
    let known = v.is_object();
    if role == "none" || !known {
        v = json!({ "me": null, "commands": false, "pilots": [], "calls": [], "notes": [] });
    }
    v["role"] = json!(role);
    v["squad"] = json!(selfid);
    v["ready"] = json!(known);
    v["station"] = json!(match app.radio.hails.station.lock().unwrap().as_str() {
        "" => app.radio.settings().station.name,
        s => s.to_owned(),
    });
    v["aloud"] = json!(role == "host" && hails::aloud(app).await);
    v["sharing"] = c.yes.lock().unwrap().as_ref().map_or(Value::Null, |y| json!({ "system": y.0, "on": y.1 }));
    v["positionsOff"] = json!(position::off(app));
    v["systems"] = json!(crate::command::SYSTEMS);
    let nav = app.nav.lock().unwrap();
    v["talkKey"] = json!(app.radio.settings().talk_key);
    v["callMic"] = json!(private::mic_is(app));
    v["openMic"] = json!(app.radio.settings().app.open_mic);
    v["globes"] = json!(nav.globes());
    v["stations"] = json!(crate::nav::stations());
    v["bodies"] = json!(nav.body_names());
    v["waypoint"] = json!(hail_place::going(app, &nav));
    // The caller's position: shared with all, or for this player because they said they come.
    let coming = app.radio.hails.now.lock().unwrap().clone();
    let pilots = v["pilots"].as_array().cloned().unwrap_or_default();
    let spot = |id: &Value| pilots.iter().find(|p| p["id"] == *id && id.is_string()).and_then(|p| Some((hail_place::placed(p)?, p["share"]["system"].as_str().unwrap_or(""))));
    let mut ends: Vec<(String, (Pos, i64, String), String)> = Vec::new();
    for c in v["calls"].as_array().into_iter().flatten().filter(|c| c["done"].is_null()) {
        let k = c["id"].to_string();
        if let Some(((pos, at, on, _), system)) = spot(&c["who"]) {
            let on = if on.is_empty() { c["on"].as_str().unwrap_or("") } else { on };
            ends.push((k, (pos, at, on.into()), system.into()));
        } else if let Some(h) = coming.iter().find(|h| h["id"] == c["id"] && h["where"].is_object()) {
            if let Ok(pos) = serde_json::from_value(h["where"]["pos"].clone()) {
                ends.push((k, (pos, wall_ms(), h["on"].as_str().unwrap_or("").into()), String::new()));
            }
        }
    }
    if let Some(((pos, at, on, _), system)) = spot(&v["me"]) {
        ends.push(("me".into(), (pos, at, on.into()), system.into()));
    }
    for (row, p) in v["pilots"].as_array_mut().into_iter().flatten().zip(&pilots) {
        let Some((pos, at, on, _)) = hail_place::placed(p) else { continue };
        let system = p["share"]["system"].as_str().unwrap_or("");
        let mut far = serde_json::Map::new();
        for (k, (epos, eat, eon), esys) in &ends {
            far.insert(k.clone(), if !esys.is_empty() && esys != system {
                json!({ "system": esys })
            } else {
                nav.between((pos, at, on), (*epos, *eat, eon)).map_or(Value::Null, |(m, about)| json!({ "m": m.round(), "about": about }))
            });
        }
        row["far"] = Value::Object(far);
    }
    v
}

pub(in crate::server) async fn info(State(app): State<St>) -> Json<Value> {
    if !matches!(&*app.squad.lock().await, Squad::Member(_)) {
        look(&app, false).await;
    }
    Json(view(&app).await)
}

/// What VerseLink takes of this PC, for the one who hosts: asked for only while the page shows it.
pub(in crate::server) async fn load(State(app): State<St>) -> Response {
    let relay = match &*app.squad.lock().await {
        Squad::Host(h) => h.relay().map(|r| json!({ "connected": r.1.connected, "messages": r.1.messages, "bytes": r.1.bytes })),
        _ => return error(StatusCode::BAD_REQUEST, "Only the host's PC is measured."),
    };
    let me = app.clone();
    let got = tokio::task::spawn_blocking(move || me.radio.hails.cmd.load.lock().unwrap().get_or_insert_with(crate::pcload::Meter::new).read()).await;
    let mut v = json!(got.unwrap_or_default());
    v["relay"] = json!(relay);
    Json(v).into_response()
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
pub(in crate::server) struct Order {
    id: String,
    call: u32,
    to: String,
    text: String,
    system: String,
    on: String,
    yes: bool,
}

pub(in crate::server) async fn act(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: Order = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    match order(&app, &action, b).await {
        Ok(said) => {
            let mut v = view(&app).await;
            v["said"] = json!(said);
            Json(v).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

async fn order(app: &St, action: &str, b: Order) -> Result<Option<String>, String> {
    let c = &app.radio.hails.cmd;
    if matches!(&*app.squad.lock().await, Squad::None) {
        return Err("Host or join a squad session first.".into());
    }
    if action != "unshare" && matches!(&*app.squad.lock().await, Squad::Member(_)) && !c.now.lock().unwrap().is_object() {
        return Err("The host's VerseLink is too old for this. They need 0.4.212 or newer.".into());
    }
    match action {
        // Only with the tick, on this PC, and only for this session.
        "share" => {
            if !b.yes {
                return Err("Tick the box first.".into());
            }
            position::allowed(app)?;
            let was = c.yes.lock().unwrap().clone();
            let on = crate::radio::tidy(&b.on, 40);
            *c.yes.lock().unwrap() = Some((b.system.clone(), on.clone()));
            if let Err(e) = hails::act(app, json!({ "do": "share", "system": b.system, "on": on })).await {
                *c.yes.lock().unwrap() = was;
                return Err(e);
            }
        }
        // Off on this PC at once, whether or not the host can be reached.
        "unshare" => {
            *c.yes.lock().unwrap() = None;
            hails::act(app, json!({ "do": "unshare" })).await.map_err(|e| format!("You no longer share, but the host couldn't be told: {e} It goes as soon as they can, at the latest after 10 minutes."))?;
        }
        "go" => {
            let row = c.now.lock().unwrap()["pilots"].as_array().into_iter().flatten().find(|p| p["id"] == b.id.as_str()).cloned().ok_or("They aren't here any more.")?;
            let said = hail_place::go(app, &row)?;
            return Ok(Some(said));
        }
        // Two pilots talk to each other alone, once both accept.
        "connect" => hails::act(app, json!({ "do": "connect", "a": b.id, "b": b.to })).await?,
        "line" => hails::act(app, json!({ "do": "line", "n": b.call, "yes": b.yes })).await?,
        "say" => {
            scenes::own(app, &b.text);
            hails::act(app, json!({ "do": "say", "id": b.call, "to": b.to, "text": b.text })).await?
        }
        "where" => hails::act(app, json!({ "do": "where", "id": b.call, "system": b.system })).await?,
        "again" | "close" => hails::act(app, json!({ "do": action, "id": b.call })).await?,
        "control" => {
            let Squad::Host(h) = &*app.squad.lock().await else { return Err("Only the host can put somebody at the station.".into()) };
            let there = h.state().members.iter().any(|m| m.id == b.id && !m.is_host);
            if b.yes && !there {
                return Err("They aren't here any more.".into());
            }
            app.radio.hails.board.lock().unwrap().room.control = b.yes.then_some(b.id);
            spread(app);
        }
        // One at a time. Without anybody it is the host.
        "commander" => {
            let Squad::Host(h) = &*app.squad.lock().await else { return Err("Only the host can pick the commander.".into()) };
            let there = h.state().members.iter().any(|m| m.id == b.id && !m.is_host);
            if b.yes && !there {
                return Err("They aren't here any more.".into());
            }
            app.radio.hails.board.lock().unwrap().room.commander = b.yes.then_some(b.id);
            spread(app);
        }
        _ => return Err("Bad request".into()),
    }
    if !matches!(&*app.squad.lock().await, Squad::Member(_)) {
        look(app, false).await;
    }
    Ok(None)
}
