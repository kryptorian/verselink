//! Roleplay scenes (scenes.rs) at work: the one press that speaks a line and sends its emote, the cards that what
//! others say or the game brings up, the builder on the Squad page, and the local AI's words for it.
//!
//! `perform` is the only place that sends an emote, and it runs only after the player said the scene's words,
//! pressed a key or clicked. An offer never gets there by itself.

use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::scenes::{Act, Set, Stage};

const FILE: &str = "scenes.json";
/// A voice message longer than this is no command like "Attention!".
const VOICE_S: usize = 6;

pub(super) struct Scenes {
    set: std::sync::Mutex<Set>,
    stage: std::sync::Mutex<Stage>,
    /// The game's emotes by their full names, once it told.
    emotes: std::sync::Mutex<Vec<String>>,
    path: PathBuf,
    /// A voice message is being understood: the next one isn't queued behind it.
    busy: AtomicBool,
    /// How the last one went, for the page.
    last: std::sync::Mutex<Value>,
}

impl Scenes {
    pub(super) fn load(dir: &std::path::Path) -> Self {
        let path = dir.join(FILE);
        Self { set: std::sync::Mutex::new(Set::load(&path)), stage: Default::default(), emotes: Default::default(), path, busy: AtomicBool::new(false), last: Default::default() }
    }
}

fn set(app: &App) -> Set {
    app.scenes.set.lock().unwrap().clone()
}

/// A card stays as long as the roleplay cards do.
fn stay(app: &App) -> i64 {
    app.hub.settings.read().unwrap().roleplay.stay as i64 * 1000
}

fn tell(app: &App) {
    let v = { let set = app.scenes.set.lock().unwrap(); app.scenes.stage.lock().unwrap().view(&set, app.hub.clock()) };
    app.hub.send("roleplay", &if v.is_null() { json!({ "close": true, "scene": true }) } else { with_key(app, v) });
}

fn with_key(app: &App, mut v: Value) -> Value {
    v["key"] = json!(app.radio.card_key());
    v
}

async fn emotes(app: &App, again: bool) -> Vec<String> {
    let known = app.scenes.emotes.lock().unwrap().clone();
    if !again && !known.is_empty() {
        return known;
    }
    match app.source.list_actions().await {
        Ok(l) if !l.is_empty() => {
            let l: Vec<String> = l.iter().filter_map(|a| a["action_name"].as_str()).filter(|a| crate::scenes::short(a).is_some()).map(str::to_owned).collect();
            app.scenes.emotes.lock().unwrap().clone_from(&l);
            l
        }
        _ => known,
    }
}

/// One emote, one press of the game's own action.
async fn emote(app: &App, e: &str) -> Result<(), String> {
    let list = emotes(app, false).await;
    let Some(a) = crate::scenes::action(e, &list) else {
        return Err(if list.is_empty() { "the game isn't connected, or offers no emotes".into() } else { format!("the game doesn't offer “{}”", crate::scenes::named(e)) });
    };
    let r = app.source.trigger(&a).await;
    println!("[scenes] {a} -> {}", r.status);
    match r.status.as_str() {
        "ok" => Ok(()),
        "filtered" | "map_inactive" => Err("the game takes no emote right now, for example while you sit".into()),
        "rate_limited" => Err("that was too fast after the last one".into()),
        "unknown_action" => {
            app.scenes.emotes.lock().unwrap().clear();
            Err("the game doesn't know this emote".into())
        }
        _ if r.message.contains("Not connected") => Err("the game isn't connected".into()),
        _ => Err("the game didn't take it".into()),
    }
}

/// The player wants this, now: one emote and one line. Comes back with what happened.
async fn perform(app: &St, a: Act) -> Result<String, String> {
    radio::may_press(app)?;
    {
        let mut s = app.scenes.stage.lock().unwrap();
        s.saying(&a.line, app.hub.clock());
        s.did(a.scene, app.hub.clock());
    }
    let moved = if a.emote.is_empty() { None } else { Some(emote(app, &a.emote).await) };
    let said = if a.line.is_empty() { None } else { Some(radio::say_card(app, "", &a.line, &a.line).await) };
    let r = match (&said, &moved) {
        (Some(Err(e)), Some(Ok(()))) => Ok(format!("Emote sent. The line wasn't spoken: {e}")),
        (Some(Err(e)), _) => Err(e.clone()),
        (None, Some(Err(e))) => Err(format!("No emote: {e}.")),
        (Some(Ok(t)), Some(Err(e))) => Ok(format!("Said: {t} No emote: {e}.")),
        (Some(Ok(t)), _) => Ok(format!("Said: {t}")),
        (None, _) => Ok("Emote sent.".into()),
    };
    let whole = !matches!(&said, Some(Err(_))) && !matches!(&moved, Some(Err(_)));
    *app.scenes.last.lock().unwrap() = json!({ "name": a.name, "text": r.as_ref().unwrap_or_else(|e| e), "good": whole, "atMs": chrono_ms() });
    app.hub.send("scenes", &json!({}));
    // Their commander sees that they did it: this press, nothing of the game.
    if a.order > 0 && r.is_ok() {
        let app = app.clone();
        tokio::spawn(async move { let _ = radio::command::send(&app, json!({ "do": "did", "n": a.order })).await; });
    }
    r
}

/// A scene by its number, with the line that its card shows if there is one.
async fn play(app: &St, id: u32) -> Result<String, String> {
    let s = set(app);
    let x = s.scene(id).ok_or("That scene is gone.")?;
    let a = {
        let mut st = app.scenes.stage.lock().unwrap();
        let shown = st.take(Some(id), app.hub.clock());
        let other = shown.is_none() && st.close();
        (shown.unwrap_or_else(|| st.act(x)), other)
    };
    tell(app);
    perform(app, a.0).await
}

/// The player's yes to the card that is up. None: there is none.
pub(super) async fn confirm(app: &St) -> Option<Result<String, String>> {
    let a = app.scenes.stage.lock().unwrap().take(None, app.hub.clock())?;
    tell(app);
    Some(perform(app, a).await)
}

/// Another card comes, or the player said no. True: there was one.
pub(super) fn close(app: &App) -> bool {
    let was = app.scenes.stage.lock().unwrap().close();
    if was {
        tell(app);
    }
    was
}

/// A roleplay card takes the place of this one on the overlay.
pub(super) fn replaced(app: &App) {
    app.scenes.stage.lock().unwrap().close();
}

pub(super) fn open(app: &App) -> bool {
    app.scenes.stage.lock().unwrap().open(app.hub.clock())
}

/// Words after push-to-talk: a yes or no to the card, or a scene's own words. False: they are for something else.
pub(super) async fn said(app: &St, words: &str) -> bool {
    let r = if open(app) {
        let t = crate::copilot::normalize(words);
        let what = crate::listen::match_said(words, true, &Default::default());
        if matches!(what.as_deref(), Some("yes" | "send card")) || ["do it", "confirm"].contains(&t.as_str()) {
            confirm(app).await
        } else if matches!(what.as_deref(), Some("cancel" | "close card")) || ["no", "nope", "dismiss"].contains(&t.as_str()) {
            close(app);
            return true;
        } else {
            None
        }
    } else {
        None
    };
    let r = match r {
        Some(r) => r,
        None => {
            let id = app.scenes.set.lock().unwrap().said(words);
            let Some(id) = id else {
                // "Squad, attention": an order, from whoever leads.
                let order = if radio::command::leads(app) == Some(true) { app.scenes.set.lock().unwrap().orders_said(words) } else { None };
                let Some(id) = order else { return false };
                if let Err(e) = order_now(app, id, "").await {
                    app.hub.squad(&e);
                }
                return true;
            };
            play(app, id).await
        }
    };
    if let Err(e) = r {
        app.hub.squad(&e);
    }
    true
}

pub(super) fn key(app: &App, hit: impl Fn(&str) -> bool) -> Option<(u32, String)> {
    app.scenes.set.lock().unwrap().key(hit).map(|s| (s.id, s.name.clone()))
}

/// The scene that has this key, for the pages where other keys are set.
pub(super) fn uses(app: &App, key: &str) -> Option<String> {
    let s = app.scenes.set.lock().unwrap();
    let scene = s.keys().find(|(_, s)| marks::clash(&s.key, key)).map(|(c, s)| format!("the scene “{}” of {}", s.name, c.name));
    scene.or_else(|| s.orders.iter().find(|o| !o.key.is_empty() && marks::clash(&o.key, key)).map(|o| format!("the order “{}”", o.name)))
}

/// The order that has this key. Only while the player leads a squad: else the key is free for the game.
pub(super) fn order_key(app: &App, hit: impl Fn(&str) -> bool) -> Option<u32> {
    if radio::command::leads(app) != Some(true) {
        return None;
    }
    app.scenes.set.lock().unwrap().orders.iter().find(|o| !o.key.is_empty() && hit(&o.key)).map(|o| o.id)
}

/// The commander's press: the order goes to the squad, and their own character says it, with its own emote if it has one.
async fn order_now(app: &St, id: u32, to: &str) -> Result<String, String> {
    match radio::command::leads(app) {
        Some(true) => {}
        Some(false) => return Err("Only the squad's commander gives orders.".into()),
        None => return Err("Host or join a squad session first. Your host needs VerseLink 0.4.281 or newer for orders.".into()),
    }
    let o = app.scenes.set.lock().unwrap().orders.iter().find(|o| o.id == id).cloned().ok_or("That order is gone.")?;
    let spoken = radio::reaches_squad(app).await;
    radio::command::send(app, json!({ "do": "order", "to": to, "text": o.line, "emote": o.emote, "spoken": spoken })).await?;
    Ok(match perform(app, Act { scene: 0, name: o.name.clone(), line: o.line, emote: o.own, order: 0 }).await {
        Ok(t) if !t.contains("No emote:") && !t.contains("wasn't spoken") => format!("Order sent: {}.", o.name),
        Ok(t) => format!("Order sent: {}. {}", o.name, t.trim_start_matches("Emote sent. ")),
        Err(e) => format!("Order sent: {}. Your character didn't say it: {e}", o.name),
    })
}

impl Running {
    /// The commander's key for an order.
    pub async fn radio_order(&self, id: u32) {
        if let Err(e) = order_now(&self.app, id, "").await {
            if !e.starts_with("One order") {
                self.app.hub.squad(&e);
            }
        }
    }

    /// The player's key for a scene: one press, one line and one emote.
    pub async fn radio_scene(&self, id: u32) {
        if let Err(e) = play(&self.app, id).await {
            if !e.starts_with("One call") {
                self.app.hub.squad(&e);
            }
        }
    }
}

// ---------------------------------------------------------------- offers

/// Cards for walking around don't come up in the cockpit, unless the player wants that.
fn here(app: &App, s: &Set) -> bool {
    s.ship || app.hub.last_frame_value().is_none_or(|f| f.pointer("/vehicle/state").is_none())
}

/// Somebody else said this, in writing, by VerseLink's voices, or aloud. It may bring up a card, and nothing more.
pub(super) fn heard(app: &App, who: &str, text: &str) {
    let now = app.hub.clock();
    let s = {
        let s = app.scenes.set.lock().unwrap();
        if s.called(text).is_none() {
            return;
        }
        s.clone()
    };
    let me = app.radio.callsign();
    if who.is_empty() || who.eq_ignore_ascii_case(&me) || app.scenes.stage.lock().unwrap().is_own(text, now) || !here(app, &s) {
        return;
    }
    let Some((ids, words)) = s.called(text) else { return };
    if app.scenes.stage.lock().unwrap().offer(&s, &ids, format!("{who} said “{words}”"), now, stay(app)) {
        tell(app);
    }
}

/// The squad's commander ordered this. It brings up a card, and nothing more.
pub(super) fn ordered(app: &App, n: u64, by: &str, text: &str, emote: &str) {
    let s = set(app);
    if s.follow && here(app, &s) && app.scenes.stage.lock().unwrap().order(&s, (n, by, text, emote), app.hub.clock(), stay(app)) {
        tell(app);
    }
}

/// The player said this themselves at the command screen: it is no order for them.
pub(super) fn own(app: &App, text: &str) {
    app.scenes.stage.lock().unwrap().saying(text, app.hub.clock());
}

/// A squadmate's voice message: its words are looked at on this PC only, and forgotten.
pub(super) fn voice(app: &St, who: &str, sound: &[f32], rate: u32) {
    let s = app.scenes.set.lock().unwrap();
    let wanted = s.wants_voices();
    let here = wanted && { let s2 = s.clone(); drop(s); here(app, &s2) };
    if !here || !app.listen.ready() || sound.len() > VOICE_S * rate as usize || app.scenes.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let (app, who, sound) = (app.clone(), who.to_owned(), crate::listen::to_16k(sound, rate, 1));
    tokio::spawn(async move {
        let l = app.listen.clone();
        let t = tokio::task::spawn_blocking(move || l.words_of(&sound, VOICE_S)).await;
        app.scenes.busy.store(false, Ordering::SeqCst);
        if let Ok(Ok(Some(t))) = t {
            heard(&app, &who, &t);
        }
    });
}

pub(super) fn wants_moments(app: &App) -> bool {
    app.scenes.set.lock().unwrap().wants_moments()
}

/// Something happened in the game. True: a card came up for it.
pub(super) fn happened(app: &App, id: &str, why: &str) -> bool {
    let s = set(app);
    let ids = s.at(id);
    let new = !ids.is_empty() && app.scenes.stage.lock().unwrap().offer(&s, &ids, why.to_owned(), app.hub.clock(), stay(app));
    if new {
        tell(app);
    }
    new
}

// ---------------------------------------------------------------- the page

fn save(app: &App, new: Set) -> Result<(), String> {
    let new = new.cleaned()?;
    for (c, s) in new.keys() {
        if !marks::usable(&s.key) {
            return Err(format!("{} would get in the way of typing or flying. Use an F key, a number pad key, or one with Ctrl, Alt or Shift.", s.key));
        }
        // Another character may use the same key: only one is played at a time.
        if let Some(o) = c.scenes.iter().find(|o| o.id != s.id && !o.key.is_empty() && marks::clash(&o.key, &s.key)) {
            return Err(format!("{} is already the key for “{}”.", s.key, o.name));
        }
        if let Some(what) = radio::key_for(app, &s.key) {
            return Err(format!("{} is already the key for {what}.", s.key));
        }
    }
    for o in new.orders.iter().filter(|o| !o.key.is_empty()) {
        if !marks::usable(&o.key) {
            return Err(format!("{} would get in the way of typing or flying. Use an F key, a number pad key, or one with Ctrl, Alt or Shift.", o.key));
        }
        let other = new.orders.iter().find(|x| x.id != o.id && !x.key.is_empty() && marks::clash(&x.key, &o.key)).map(|x| format!("“{}”", x.name));
        let other = other.or_else(|| new.keys().find(|(_, s)| marks::clash(&s.key, &o.key)).map(|(c, s)| format!("the scene “{}” of {}", s.name, c.name)));
        if let Some(what) = other.or_else(|| radio::key_for(app, &o.key)) {
            return Err(format!("{} is already the key for {what}.", o.key));
        }
    }
    std::fs::write(&app.scenes.path, serde_json::to_vec_pretty(&new).unwrap_or_default()).map_err(|e| format!("Couldn't save: {e}"))?;
    *app.scenes.set.lock().unwrap() = new;
    Ok(())
}

async fn view(app: &St, fresh: bool) -> Value {
    let list = emotes(app, fresh).await;
    let mut names: Vec<&str> = list.iter().filter_map(|a| crate::scenes::short(a)).collect();
    if names.is_empty() {
        names = crate::scenes::EMOTES.iter().map(|e| e.0).collect();
    }
    names.sort_unstable();
    names.dedup();
    let s = set(app);
    let missing: Vec<&str> = if list.is_empty() { vec![] } else { s.cast.iter().flat_map(|c| &c.scenes).map(|x| x.emote.as_str()).filter(|e| !e.is_empty() && crate::scenes::action(e, &list).is_none()).collect::<std::collections::BTreeSet<_>>().into_iter().collect() };
    let offer = app.scenes.stage.lock().unwrap().view(&s, app.hub.clock());
    json!({
        "set": s, "ready": crate::scenes::ready(), "offer": if offer.is_null() { offer } else { with_key(app, offer) }, "key": app.radio.card_key(),
        "emotes": names.iter().map(|e| json!({ "id": e, "name": crate::scenes::named(e) })).collect::<Vec<_>>(), "game": !list.is_empty(), "missing": missing,
        "moments": crate::scenes::MOMENTS.iter().map(|m| json!({ "id": m.0, "name": m.1 })).collect::<Vec<_>>(),
        "ai": roleplay::ai_ready(app), "voice": app.voice.installed(), "listens": app.listen.ready(), "last": *app.scenes.last.lock().unwrap(),
    })
}

pub(super) async fn info(State(app): State<St>) -> Json<Value> {
    Json(view(&app, true).await)
}

async fn ask(app: &App, p: crate::ai::Prompt) -> Result<(Vec<String>, String), String> {
    if !roleplay::ai_ready(app) {
        return Err("This needs the local AI, best with Gemma. Set it up on the Copilot page.".into());
    }
    let s = app.hub.settings.read().unwrap().clone();
    let a = if s.ai_engine == "builtin" { app.ai.ask(&s, &p, |_| {}).await } else { crate::copilot::ask_ai(&s, &format!("{}\n\n{}", p.system, p.user), p.schema).await.map_err(|e| format!("{e} You can also download an AI that needs nothing else, on the Copilot page.")) }?;
    let (lines, emote) = crate::scenes::answer(&a);
    if lines.is_empty() { Err("The AI had no usable idea. Try again.".into()) } else { Ok((lines, emote)) }
}

fn offered(app: &App) -> Vec<String> {
    app.scenes.emotes.lock().unwrap().iter().filter_map(|a| crate::scenes::short(a)).map(str::to_owned).collect()
}

pub(super) async fn act(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let text = |k: &str| b[k].as_str().unwrap_or_default().to_owned();
    let id = b["id"].as_u64().unwrap_or(0) as u32;
    let r: Result<Value, String> = match text("do").as_str() {
        "save" => match serde_json::from_value::<Set>(b["set"].clone()) {
            Ok(s) => match save(&app, s) {
                Ok(()) => {
                    close(&app);
                    app.hub.send("scenes", &json!({}));
                    Ok(view(&app, false).await)
                }
                Err(e) => Err(e),
            },
            Err(_) => Err("Bad request".into()),
        },
        "order" => order_now(&app, id, &text("to")).await.map(|t| json!({ "said": t })),
        "play" => play(&app, id).await.map(|t| json!({ "said": t })),
        "confirm" => match confirm(&app).await {
            Some(r) => r.map(|t| json!({ "said": t })),
            None => Err("That card is gone.".into()),
        },
        "dismiss" => {
            close(&app);
            Ok(json!({ "ok": true }))
        }
        // How its card looks. It is a real one: the player can say yes to it.
        "show" => {
            let s = set(&app);
            match s.scene(id) {
                Some(x) => {
                    let a = app.scenes.stage.lock().unwrap().act(x);
                    let why = x.calls.first().map_or_else(|| "You tried its card".to_owned(), |c| format!("Command said “{c}”"));
                    app.scenes.stage.lock().unwrap().put(vec![a], s.who().name.clone(), why, app.hub.clock() + stay(&app));
                    tell(&app);
                    Ok(json!({ "ok": true }))
                }
                None => Err("That scene is gone.".into()),
            }
        }
        // Lines for a scene, for the builder. Nothing is saved until the player does.
        "write" => {
            let who = crate::scenes::Character { name: crate::radio::tidy(&text("who"), 30), about: crate::radio::tidy(&text("about"), 300), ..Default::default() };
            let p = crate::scenes::write_prompt(&who, &text("scene"), &text("what"), &offered(&app));
            ask(&app, p).await.map(|(lines, emote)| json!({ "lines": lines, "emote": emote }))
        }
        // The player's words as their character would say them, on a card: it waits for their yes.
        "type" => {
            let words = crate::radio::tidy(&text("words"), crate::scenes::MAX_LINE);
            if words.is_empty() {
                Err("Type what you want to say first.".into())
            } else {
                let who = set(&app).who().clone();
                match ask(&app, crate::scenes::type_prompt(&who, &words, &offered(&app))).await {
                    Ok((lines, emote)) => {
                        let a = Act { scene: 0, name: "In character".into(), line: lines[0].clone(), emote, order: 0 };
                        // Long enough to read it and think about it.
                        app.scenes.stage.lock().unwrap().put(vec![a], who.name, format!("You: “{words}”"), app.hub.clock() + stay(&app).max(60_000));
                        tell(&app);
                        Ok(json!({ "ok": true }))
                    }
                    Err(e) => Err(e),
                }
            }
        }
        _ => Err("Not found".into()),
    };
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn app(name: &str) -> (Running, String) {
        let dir = std::env::temp_dir().join(format!("scdash-scenes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let r = start(Options { mode: Mode::Mock, port: 0, config_path: dir.join("config.json"), data_dir: dir, ..Default::default() }).await.unwrap();
        let base = format!("http://{}", r.addr);
        (r, base)
    }
    async fn post(url: String, b: Value) -> (u16, Value) {
        let r = reqwest::Client::new().post(url).json(&b).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or_default())
    }
    async fn on(base: &str) -> Value {
        let v: Value = reqwest::get(format!("{base}/api/scenes")).await.unwrap().json().await.unwrap();
        let mut s = v["set"].clone();
        (s["on"], s["ship"]) = (json!(true), json!(true));
        // No lines: without the voices only the emote can be tried here.
        for c in s["cast"].as_array_mut().unwrap() {
            for x in c["scenes"].as_array_mut().unwrap() {
                x["lines"] = json!([]);
            }
        }
        let (code, v) = post(format!("{base}/api/scenes"), json!({ "do": "save", "set": s })).await;
        assert_eq!(code, 200, "{v}");
        v
    }
    /// How often an emote was done so far.
    fn done(r: &Running) -> Value {
        r.app.scenes.last.lock().unwrap().clone()
    }

    #[tokio::test]
    async fn an_offer_never_becomes_an_emote_without_the_player() {
        let (r, base) = app("offer").await;
        heard(&r.app, "Command", "Squad, attention!");
        assert!(!open(&r.app), "switched off");
        let v = on(&base).await;
        assert!(v["game"] == true && v["missing"] == json!([]), "{v}");
        heard(&r.app, "Command", "Squad, attention!");
        assert!(open(&r.app));
        let v = view(&r.app, false).await;
        assert!(v["offer"]["name"] == "Attention" && v["offer"]["emote"] == "Attention" && v["offer"]["why"] == "Command said “attention”", "{v}");
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(done(&r).is_null(), "nothing was done by itself: {}", done(&r));
        // The player's yes: once.
        assert_eq!(post(format!("{base}/api/scenes"), json!({ "do": "confirm" })).await, (200, json!({ "said": "Emote sent." })));
        assert!(done(&r)["good"] == true && !open(&r.app));
        assert_eq!(post(format!("{base}/api/scenes"), json!({ "do": "confirm" })).await.0, 400);
        r.stop().await;
    }

    #[tokio::test]
    async fn words_and_keys_do_it_at_once() {
        let (r, base) = app("words").await;
        let mut s = on(&base).await["set"].clone();
        s["cast"][0]["scenes"][0]["key"] = json!("F6");
        s["cast"][1]["scenes"][0]["key"] = json!("F6");
        let (code, v) = post(format!("{base}/api/scenes"), json!({ "do": "save", "set": s })).await;
        assert_eq!(code, 200, "another character may have the same key: {v}");
        assert!(matches!(r.radio_extra_key(|k| k == "F6"), Some(RadioKey::Scene(1))));
        assert!(radio::uses(&r.app, "F6").unwrap().contains("I agree"));
        r.radio_scene(1).await;
        assert!(done(&r)["name"] == "I agree" && done(&r)["good"] == true, "{}", done(&r));
        tokio::time::sleep(Duration::from_secs(1)).await;
        let (_, v) = post(format!("{base}/api/copilot/voice"), json!({ "text": "Disagree" })).await;
        assert!(v["ok"] == true && done(&r)["name"] == "I don't agree", "{v}");
        // A yes to the card, by voice. A no only closes it.
        tokio::time::sleep(Duration::from_secs(1)).await;
        heard(&r.app, "Raven", "At ease, everybody");
        assert!(said(&r.app, "yes").await && done(&r)["name"] == "At ease", "{}", done(&r));
        heard(&r.app, "Raven", "Present arms");
        assert!(open(&r.app) && said(&r.app, "no").await && !open(&r.app) && done(&r)["name"] == "At ease");
        assert!(!said(&r.app, "yes").await, "a yes to nothing is for somebody else");
        // Keys that do something else already.
        for (key, ok) in [("F6", false), ("W", false), ("F10", true)] {
            s["cast"][0]["scenes"][1]["key"] = json!(key);
            assert_eq!(post(format!("{base}/api/scenes"), json!({ "do": "save", "set": s })).await.0 == 200, ok, "{key}");
        }
        // Saved for the next start.
        assert!(Set::load(&r.app.scenes.path).cast[0].scenes[1].key == "F10");
        r.stop().await;
    }

    #[tokio::test]
    async fn without_a_voice_the_emote_still_goes() {
        let (r, base) = app("mute").await;
        let mut s = on(&base).await["set"].clone();
        s["cast"][0]["scenes"][0]["lines"] = json!(["Sounds good."]);
        post(format!("{base}/api/scenes"), json!({ "do": "save", "set": s })).await;
        let (code, v) = post(format!("{base}/api/scenes"), json!({ "do": "play", "id": 1 })).await;
        assert!(code == 200 && v["said"].as_str().unwrap().starts_with("Emote sent. The line wasn't spoken"), "{v}");
        assert!(done(&r)["good"] == false);
        r.app.hub.settings.write().unwrap().ai_engine = "builtin".into();
        // No AI here: it says so, and no card comes up.
        let (code, v) = post(format!("{base}/api/scenes"), json!({ "do": "type", "words": "I am hungry" })).await;
        assert!(code == 400 && v["error"].as_str().unwrap().contains("local AI") && !open(&r.app), "{v}");
        r.stop().await;
    }

    #[tokio::test]
    async fn the_players_own_words_offer_nothing() {
        let (r, base) = app("own").await;
        let mut s = on(&base).await["set"].clone();
        own(&r.app, "Attention");
        heard(&r.app, "Station", "All, this is Station. Attention");
        assert!(!open(&r.app));
        // Not in the cockpit, unless wanted.
        s["ship"] = json!(false);
        post(format!("{base}/api/scenes"), json!({ "do": "save", "set": s })).await;
        while r.app.hub.last_frame_value().is_none() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let seated = r.app.hub.last_frame_value().unwrap().pointer("/vehicle/state").is_some();
        heard(&r.app, "Command", "At ease");
        assert_eq!(open(&r.app), !seated);
        r.stop().await;
    }

    #[tokio::test]
    async fn the_commander_orders_and_everybody_decides() {
        let ((a, abase), (b, bbase)) = (app("order-a").await, app("order-b").await);
        // Scenes stay off: an order comes up all the same.
        for base in [&abase, &bbase] {
            let v: Value = reqwest::get(format!("{base}/api/scenes")).await.unwrap().json().await.unwrap();
            let mut s = v["set"].clone();
            s["ship"] = json!(true);
            s["orders"][0]["key"] = json!("F7");
            for x in s["cast"][0]["scenes"].as_array_mut().unwrap() {
                x["lines"] = json!([]);
            }
            assert_eq!(post(format!("{base}/api/scenes"), json!({ "do": "save", "set": s })).await.0, 200);
        }
        let order = |base: &str, id: u32| post(format!("{base}/api/scenes"), json!({ "do": "order", "id": id }));
        assert_eq!(order(&abase, 1).await.0, 400, "no squad");
        let (_, h) = post(format!("{abase}/api/squad/host"), json!({ "name": "Wing", "handle": "Boss", "port": 0, "listen": ["127.0.0.1"], "ask": false })).await;
        assert_eq!(post(format!("{bbase}/api/squad/join"), json!({ "address": format!("127.0.0.1:{}", h["port"]), "code": h["code"], "handle": "Viper" })).await.0, 200);
        let room = |base: String| async move { reqwest::get(format!("{base}/api/command")).await.unwrap().json::<Value>().await.unwrap() };
        async fn until<F: std::future::Future<Output = bool>>(what: &str, f: impl Fn() -> F) {
            for _ in 0..100 {
                if f().await {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("{what}");
        }
        until("both know who leads", || async { room(abase.clone()).await["leads"] == true && room(bbase.clone()).await["commander"].is_string() }).await;
        assert!(room(bbase.clone()).await["leads"] == false);
        // The key works for whoever leads, and is free for the others.
        assert!(matches!(a.radio_extra_key(|k| k == "F7"), Some(RadioKey::Order(1))) && b.radio_extra_key(|k| k == "F7").is_none());
        assert!(order(&bbase, 1).await.1["error"].as_str().unwrap().contains("commander"));
        // The host orders. Nothing moves before the squadmate's own yes.
        let (code, v) = order(&abase, 1).await;
        assert!(code == 200 && v["said"].as_str().unwrap().starts_with("Order sent: Attention."), "{v}");
        until("the card", || async { open(&b.app) }).await;
        let v = view(&b.app, false).await;
        assert!(v["offer"]["emote"] == "Attention" && v["offer"]["why"].as_str().unwrap().contains("orders: “Attention!”"), "{v}");
        tokio::time::sleep(Duration::from_millis(1200)).await;
        assert!(done(&b).is_null() && !open(&a.app), "no order does anything by itself, and the commander gets no card");
        assert_eq!(post(format!("{bbase}/api/scenes"), json!({ "do": "confirm" })).await.0, 200);
        until("the commander sees who did it", || async { room(abase.clone()).await["orders"][0]["done"].as_array().is_some_and(|d| d.len() == 1) }).await;
        assert!(room(bbase.clone()).await["orders"].is_null(), "only who leads sees it");
        // The host picks the squadmate. Only the host may.
        let id = room(abase.clone()).await["pilots"].as_array().unwrap().iter().find(|p| p["host"] == false).unwrap()["id"].clone();
        assert_eq!(post(format!("{bbase}/api/command/commander"), json!({ "id": id, "yes": true })).await.0, 400);
        assert_eq!(post(format!("{abase}/api/command/commander"), json!({ "id": id, "yes": true })).await.0, 200);
        until("the other one leads", || async { room(bbase.clone()).await["leads"] == true }).await;
        assert_eq!(order(&abase, 1).await.0, 400);
        tokio::time::sleep(Duration::from_secs(2)).await;
        // By voice. The host gets the card now.
        let (_, v) = post(format!("{bbase}/api/copilot/voice"), json!({ "text": "Squad, hold position" })).await;
        assert!(v["ok"] == true, "{v}");
        until("the host's card", || async { open(&a.app) }).await;
        assert!(view(&a.app, false).await["offer"]["emote"] == "Wait" && done(&b)["name"] == "Hold");
        b.stop().await;
        a.stop().await;
    }
}
