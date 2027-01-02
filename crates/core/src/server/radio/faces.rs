//! Pictures on the radio: which one belongs to whom, sharing them through the squad session, and
//! telling the overlays who speaks. Nothing here reads the game.

use super::*;
use crate::{portraits::is_name, radio::Look, squad::{LookError, RadioLink}};

/// How often this PC looks for new pictures in the squad.
const EVERY: Duration = Duration::from_secs(3);
/// A picture that couldn't be fetched rests this long.
const AGAIN: Duration = Duration::from_secs(60);

/// How somebody looks on this PC: with their own picture only if it is here and wanted.
fn here(app: &App, name: &str, mut look: Look) -> Look {
    let s = app.radio.settings();
    if look.image != s.look.image && !(s.mates_pics && !app.portraits.blocked(name) && app.portraits.has(&look.image)) {
        look.image.clear();
    }
    look
}

/// The look of somebody known only by their name in the voice channel.
pub(super) fn known(app: &App, name: &str) -> Look {
    let s = app.radio.settings();
    if name.eq_ignore_ascii_case(&s.callsign) {
        return s.look;
    }
    let l = app.radio.squad_looks.lock().unwrap().iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, l)| l.clone());
    here(app, name, l.unwrap_or_default())
}

/// Shows a speaker on this PC's overlays.
pub(super) fn show(app: &App, who: &str, look: &Look, mut v: Value) {
    v["who"] = json!(who);
    v["look"] = json!(here(app, who, look.clone().cleaned()));
    app.hub.send("radio_speaker", &v);
}

/// The same for the squad's overlays, if this player hosts a session.
pub(super) fn tell(app: &App, who: &str, look: &Look, mut v: Value) {
    let s = app.radio.settings();
    v["who"] = json!(who);
    // The host's own picture only if they share it. A squadmate's look came as they share it.
    v["look"] = json!(look.for_others(s.share_pic || look.image != s.look.image));
    app.radio.squad_voice.lock().unwrap().tell(v);
}

pub(super) fn own_shared(s: &Settings) -> Look {
    s.look.for_others(s.share_pic)
}

/// Keeps the squad's pictures and this player's up to date, for as long as the app runs.
pub(in crate::server) fn begin(app: &St) {
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let mut told: Option<(String, Look)> = None;
        let mut never = String::new();
        let mut failed: HashMap<String, std::time::Instant> = HashMap::new();
        let mut tick = tokio::time::interval(EVERY);
        loop {
            tick.tick().await;
            let Some(app) = weak.upgrade() else { break };
            let s = app.radio.settings();
            let own = own_shared(&s);
            // What is needed from the session, without holding on to it.
            let (looks, link, member): (Vec<(String, Look)>, Option<RadioLink>, String) = match &*app.squad.lock().await {
                Squad::None => Default::default(),
                Squad::Host(h) => {
                    h.set_look(own.clone(), |i| app.portraits.own(i));
                    let looks: Vec<(String, Look)> = h.state().members.into_iter().filter(|m| !m.is_host).filter_map(|m| Some((m.handle, m.look?))).collect();
                    for (n, l) in &looks {
                        if s.mates_pics && app.portraits.seen(n, &l.image, wall_ms()) {
                            if let Some(p) = h.picture(&l.image) {
                                kept(&app, n, l, &p);
                            }
                        }
                    }
                    (looks, None, String::new())
                }
                Squad::Member(m) => {
                    let st = m.view().0;
                    let looks = st.iter().flat_map(|s| &s.members).filter(|x| x.id != m.id).filter_map(|x| Some((x.handle.clone(), x.look.clone()?.cleaned()))).collect();
                    (looks, Some(m.radio_link()), m.id.clone())
                }
            };
            *app.radio.squad_looks.lock().unwrap() = looks.clone();
            let Some(link) = link else {
                told = None;
                continue;
            };
            if never != member && told.as_ref() != Some(&(member.clone(), own.clone())) {
                match link.look(&own, app.portraits.own(&own.image)).await {
                    Ok(()) => told = Some((member.clone(), own)),
                    Err(LookError::Never) => never = member.clone(),
                    Err(LookError::Later) => {}
                }
            }
            for (n, l) in looks {
                if !s.mates_pics || !is_name(&l.image) || failed.get(&l.image).is_some_and(|t| t.elapsed() < AGAIN) || !app.portraits.seen(&n, &l.image, wall_ms()) {
                    continue;
                }
                match link.picture(&l.image).await {
                    Some(p) => kept(&app, &n, &l, &p),
                    None => {
                        failed.insert(l.image, std::time::Instant::now());
                    }
                }
            }
            failed.retain(|_, t| t.elapsed() < AGAIN);
        }
    });
}

fn kept(app: &App, name: &str, l: &Look, bytes: &[u8]) {
    match app.portraits.keep(name, &l.image, bytes, wall_ms()) {
        Ok(()) => changed(app),
        Err(e) => println!("[portraits] a squadmate's picture was refused: {e}"),
    }
}

/// Shows on this PC who speaks on the host's radio, until the session with this id is over.
pub(in crate::server) fn follow(app: &St, id: String, link: RadioLink) {
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        let mut after = None;
        loop {
            let wants = weak.upgrade().map(|a| a.radio.settings().app_wants()).unwrap_or_default();
            let r = link.heard(after, wants).await;
            let Some(app) = weak.upgrade() else { break };
            if !matches!(&*app.squad.lock().await, Squad::Member(m) if m.id == id) {
                break;
            }
            match r {
                Ok((n, heard)) => {
                    // From the first answer on nothing is missed. Somebody may be asking for support already.
                    let first = after.is_none();
                    after = n.or(after);
                    if first || heard.iter().any(|v| v["hail"] == true) {
                        hails::refresh(&app, &link).await;
                    }
                    let me = app.radio.settings().callsign;
                    for v in heard {
                        // Somebody speaks in the channel themselves, or stopped.
                        if let Some(who) = v["live"].as_str() {
                            app.hub.send("radio_live", &json!({ "who": crate::radio::tidy(who, 40), "on": v["on"] == true }));
                            continue;
                        }
                        let who = crate::radio::tidy(v["who"].as_str().unwrap_or_default(), 24);
                        // Their own calls are on their overlay already.
                        if who.is_empty() || (v["station"] != true && who.eq_ignore_ascii_case(&me)) {
                            continue;
                        }
                        // Two others talk with each other, far away.
                        if v["far"] == true {
                            private::arrived(&app, &who, &v);
                            continue;
                        }
                        let look: Look = serde_json::from_value(v["look"].clone()).unwrap_or_default();
                        let levels: Vec<f64> = v["levels"].as_array().into_iter().flatten().take(3000).filter_map(Value::as_f64).map(|x| x.clamp(0.0, 1.0)).collect();
                        let shown = json!({
                            "station": v["station"] == true, "text": crate::radio::tidy(v["text"].as_str().unwrap_or_default(), 300),
                            "ms": v["ms"].as_u64().unwrap_or(0).min(120_000), "after": 0, "step": v["step"].as_u64().unwrap_or(40).clamp(10, 200), "levels": levels,
                        });
                        let mut shown = shown;
                        if let Some(n) = v["via"].as_str().map(|n| crate::radio::tidy(n, 24)).filter(|n| !n.is_empty()) {
                            shown["via"] = json!(n);
                        }
                        if !inapp::arrived(&app, &who, &look, &v, shown.clone()) {
                            crate::server::scenes::heard(&app, &who, shown["text"].as_str().unwrap_or_default());
                            show(&app, &who, &look, shown);
                        }
                    }
                }
                Err(LookError::Never) => {
                    hails::left(&app);
                    break;
                }
                Err(LookError::Later) => {
                    drop(app);
                    tokio::time::sleep(EVERY).await;
                }
            }
        }
    });
}

/// One picture for the page and the overlays.
pub(in crate::server) async fn picture(State(app): State<St>, Path(name): Path<String>) -> Response {
    match app.portraits.show(&name) {
        Some(p) => ([(axum::http::header::CONTENT_TYPE, "image/jpeg"), (axum::http::header::CACHE_CONTROL, "private, max-age=300")], p).into_response(),
        None => error(StatusCode::NOT_FOUND, "That picture isn't here."),
    }
}

/// The page's list of squadmates with a picture here, or blocked, and those in the session now.
pub(super) fn mates(app: &App) -> Vec<Value> {
    let looks = app.radio.squad_looks.lock().unwrap().clone();
    let is = |n: &str| looks.iter().any(|(m, _)| m.trim().to_lowercase() == n.trim().to_lowercase());
    let mut all: Vec<Value> = app.portraits.mates().iter().map(|m| json!({ "handle": m.handle, "image": m.image, "blocked": m.blocked, "here": is(&m.handle) })).collect();
    all.sort_by_key(|m| (m["here"] != true, m["handle"].as_str().unwrap_or_default().to_lowercase()));
    all
}
