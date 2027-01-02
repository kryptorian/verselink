//! Roleplay cards (roleplay.rs) on the overlay: when one comes up by itself, the voice phrases for
//! them, and the local AI's wording if the player lets it.

use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::roleplay::{Ask, Call, Card, Settings};

/// How long a card may wait for the AI: then our own line is shown.
const AI_WAIT: Duration = Duration::from_millis(2500);
/// The AI is still on an earlier card: the next one isn't queued behind it.
static BUSY: AtomicBool = AtomicBool::new(false);

fn settings(app: &App) -> Settings {
    let mut c = app.hub.settings.read().unwrap().roleplay.clone();
    // One name for calls and cards, unless the cards have their own.
    if c.callsign.is_empty() {
        c.callsign = app.radio.callsign();
    }
    c
}

/// Watches the game for moments worth a radio call, while roleplay mode is on.
pub(super) fn watch(app: &Arc<App>) {
    let (weak, mut events) = (Arc::downgrade(app), app.hub.subscribe());
    tokio::spawn(async move {
        loop {
            let ev = match events.recv().await {
                Ok(ev) if ev.kind == "frame" => ev,
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let Some(app) = weak.upgrade() else { break };
            let c = settings(&app);
            let scenes = scenes::wants_moments(&app);
            if !c.on && !scenes {
                continue;
            }
            let Ok(f) = serde_json::from_str::<Value>(&ev.data) else { continue };
            let card = {
                let (mut desk, now) = (app.roleplay.lock().unwrap(), app.hub.clock());
                desk.watch.step(&f, now).and_then(|m| {
                    // The player's own scene for it comes first.
                    if scenes && scenes::happened(&app, m.id, &m.why()) {
                        return None;
                    }
                    if c.on { desk.happened(m, &c, now) } else { None }
                })
            };
            if let Some(card) = card {
                // On its own, so that a moment that comes while the AI writes isn't missed.
                tokio::spawn(async move { show(&app, card, &c, false).await });
            }
        }
    });
}

/// Shows a card, in the AI's words if they come in time and still say the same.
async fn show(app: &Arc<App>, card: Card, c: &Settings, asked: bool) {
    let began = app.roleplay.lock().unwrap().turn();
    let mut card = card;
    if c.wants_ai() && (asked || card.can_wait()) && ai_ready(app) && !BUSY.swap(true, Ordering::SeqCst) {
        let (app, first, c) = (app.clone(), card.clone(), c.clone());
        // Not stopped when it is late: the model may still be loading, and is ready for the next card then.
        let job = tokio::spawn(async move {
            let new = reword(&app, &first, &c).await;
            BUSY.store(false, Ordering::SeqCst);
            new
        });
        if let Ok(Ok(Some(better))) = tokio::time::timeout(AI_WAIT, job).await {
            card = better;
        }
    }
    let view = {
        let mut desk = app.roleplay.lock().unwrap();
        // Something else came up, or the player closed it, while the AI was writing.
        if desk.turn() != began {
            return;
        }
        with_key(app, desk.show(card, c, app.hub.clock()))
    };
    scenes::replaced(app);
    app.hub.send("roleplay", &view);
}

/// The card says which key sends it.
fn with_key(app: &App, mut v: Value) -> Value {
    v["key"] = json!(app.radio.card_key());
    v
}

pub(super) fn ai_ready(app: &App) -> bool {
    let s = app.hub.settings.read().unwrap();
    s.ai_engine == "ollama" || app.ai.installed(&s.ai_local)
}

async fn reword(app: &App, card: &Card, c: &Settings) -> Option<Card> {
    let s = app.hub.settings.read().unwrap().clone();
    let p = card.prompt(c);
    let answer = if s.ai_engine == "builtin" { app.ai.ask(&s, &p, |_| {}).await } else { crate::copilot::ask_ai(&s, &format!("{}\n\nMessage: {}", p.system, p.user), None).await };
    match answer {
        Ok(a) => {
            let new = card.reworded(&a);
            println!("[roleplay] AI wording {}: {}", if new.is_some() { "fits" } else { "left out" }, a.trim());
            new
        }
        Err(e) => {
            println!("[roleplay] no AI wording: {e}");
            None
        }
    }
}

/// "Report card", "another line", "close card". Ok is silent: a spoken answer would talk over the player.
pub(super) async fn ask(app: &Arc<App>, what: Ask) -> Result<(), String> {
    // A scene's card (scenes.rs) is up: these words are about that one.
    match what {
        Ask::Close if scenes::close(app) => return Ok(()),
        Ask::Send if scenes::open(app) => return send(app).await.map(|_| ()),
        _ => {}
    }
    let c = settings(app);
    if !c.on {
        return Err("Roleplay mode is off. Switch it on on the Squad page, under My character.".into());
    }
    let call = match what {
        Ask::Close => {
            app.roleplay.lock().unwrap().close();
            app.hub.send("roleplay", &json!({ "close": true }));
            return Ok(());
        }
        Ask::Send => return send(app).await.map(|_| ()),
        Ask::Another => None,
        Ask::Card(call) => Some(call),
    };
    let frame = app.hub.last_frame_value();
    let card = app.roleplay.lock().unwrap().asked(call, &c, frame.as_ref(), app.hub.clock())?;
    show(app, card, &c, true).await;
    Ok(())
}

/// Says the card that is up to the others, in the player's chosen voice. Only ever after a press, a click or "send card".
pub(super) async fn send(app: &Arc<App>) -> Result<String, String> {
    if let Some(r) = scenes::confirm(app).await {
        return r;
    }
    if !settings(app).on {
        return Err("Roleplay mode is off. Switch it on on the Squad page, under My character.".into());
    }
    radio::may_press(app)?;
    let card = app.roleplay.lock().unwrap().send(app.hub.clock())?;
    let (call, ask, say) = card.goes_out();
    app.hub.send("roleplay", &json!({ "close": true }));
    let kind = match call {
        Call::Support if ask == "medic" => "medic",
        Call::Support => "support",
        Call::Order => "regroup",
        Call::Chat => "smalltalk",
        Call::Report => "",
    };
    let turn = app.roleplay.lock().unwrap().turn();
    let r = radio::say_card(app, kind, &say.text(), &say.body).await;
    // It didn't go out: the card is back for another try, unless a new one came.
    if r.is_err() && app.roleplay.lock().unwrap().turn() == turn {
        let v = app.roleplay.lock().unwrap().show(card, &settings(app), app.hub.clock());
        app.hub.send("roleplay", &with_key(app, v));
    }
    r
}

static WRITING: AtomicBool = AtomicBool::new(false);

/// Lets the AI write the sayings of a character that the player described, if they aren't there yet.
pub(super) fn describe(app: &Arc<App>, again: bool) -> bool {
    let c = settings(app);
    let Some(about) = c.made_up().map(str::to_owned) else { return false };
    let there = { let d = app.roleplay.lock().unwrap(); d.own.about == about && !d.own.sayings.is_empty() };
    if (there && !again) || !ai_ready(app) || WRITING.swap(true, Ordering::SeqCst) {
        return false;
    }
    let app = app.clone();
    tokio::spawn(async move {
        let mut own = crate::roleplay::Own { about, ..Default::default() };
        for (mood, p) in crate::roleplay::Own::prompts(&own.about) {
            let s = app.hub.settings.read().unwrap().clone();
            let answer = if s.ai_engine == "builtin" { app.ai.ask(&s, &p, |_| {}).await } else { crate::copilot::ask_ai(&s, &format!("{}\n\n{}", p.system, p.user), None).await };
            match answer {
                Ok(a) => {
                    own.sayings.insert(mood.to_owned(), crate::roleplay::Own::lines(&a));
                }
                Err(e) => {
                    println!("[roleplay] no sayings: {e}");
                    break;
                }
            }
        }
        WRITING.store(false, Ordering::SeqCst);
        if own.sayings.values().any(|l| !l.is_empty()) {
            keep(&app, own);
        }
        app.hub.send("roleplay", &json!({ "own": true }));
    });
    true
}

fn keep(app: &App, own: crate::roleplay::Own) {
    if let Err(e) = std::fs::write(app.data_dir.join(OWN_FILE), serde_json::to_vec_pretty(&own).unwrap()) {
        println!("[roleplay] couldn't save the sayings: {e}");
    }
    app.roleplay.lock().unwrap().own = own;
}
pub(super) const OWN_FILE: &str = "roleplay-own.json";

/// The characters to pick from and example cards in the player's settings.
pub(super) async fn info(State(app): State<St>) -> Json<Value> {
    let c = settings(&app);
    let characters: Vec<Value> = crate::roleplay::CHARACTERS.iter().map(|(id, name, _)| json!({ "id": id, "name": name })).collect();
    let own = app.roleplay.lock().unwrap().own.clone();
    let sayings: Vec<&String> = own.sayings.values().flatten().filter(|_| c.made_up() == Some(own.about.as_str())).collect();
    Json(json!({ "on": c.on, "characters": characters, "samples": crate::roleplay::samples(&c, &own).into_iter().map(|v| with_key(&app, v)).collect::<Vec<_>>(), "ai": ai_ready(&app), "sayings": sayings, "writing": WRITING.load(Ordering::SeqCst) }))
}

/// The page's buttons: a card of a kind, another line, close, or an example in the overlay.
pub(super) async fn act(State(app): State<St>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let what = match b["show"].as_str().unwrap_or("") {
        "example" => {
            let own = app.roleplay.lock().unwrap().own.clone();
            app.hub.send("roleplay", &with_key(&app, crate::roleplay::samples(&settings(&app), &own)[0].clone()));
            return Json(json!({ "ok": true })).into_response();
        }
        "write" => return Json(json!({ "ok": describe(&app, true) })).into_response(),
        // A saying the player doesn't like.
        "drop" => {
            let mut own = app.roleplay.lock().unwrap().own.clone();
            for l in own.sayings.values_mut() {
                l.retain(|t| b["text"] != t.as_str());
            }
            keep(&app, own);
            return Json(json!({ "ok": true })).into_response();
        }
        "send" => return match send(&app).await {
            Ok(said) => Json(json!({ "said": said })).into_response(),
            Err(e) => error(StatusCode::BAD_REQUEST, e),
        },
        "another" => Ask::Another,
        "close" => Ask::Close,
        t => match Call::parse(t) {
            Some(c) => Ask::Card(c),
            None => return error(StatusCode::BAD_REQUEST, "Unknown card"),
        },
    };
    match ask(&app, what).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}
