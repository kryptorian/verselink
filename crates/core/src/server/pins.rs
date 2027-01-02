//! Pictures of places: new screenshots of the game's own key, putting them on the map, letting the AI on this
//! PC look at them, and posting one on Discord when the player presses Post. Not for tablets (tablet.rs):
//! they never get the screenshots.
use super::*;
use crate::nav::Look;

/// A screenshot counts as new this long.
const NEW_MS: i64 = 15 * 60 * 1000;
/// The width the AI gets: smaller ones made it see water that wasn't there.
const LOOK_W: u32 = 1280;
/// From here on an icon is sure, and from the second on it is worth asking the player.
const SURE: f64 = 0.9;
const MAYBE: f64 = 0.5;

/// What the AI is asked, one by one. "mountain" is no icon: with the next one it tells peak from bare.
const QUESTIONS: [(&str, &str); 12] = [
    ("leafy", "Are there leafy trees (not pines, not palms)?"),
    ("pines", "Are there pine or fir trees?"),
    ("palms", "Are there palm trees?"),
    ("grass", "Is there grass?"),
    ("swamp", "Is there a swamp: shallow muddy water between plants?"),
    ("water", "Is a lake, river or sea visible?"),
    ("mountain", "Is there a mountain, large or far away?"),
    ("peak", "Is there snow on a mountain?"),
    ("snow", "Is the ground covered with snow?"),
    ("sand", "Is there sand?"),
    ("rock", "Is there bare rock?"),
    ("cave", "Is there a dark opening of a cave?"),
];

/// The same for a picture taken in space.
const IN_SPACE: [(&str, &str); 5] = [
    ("asteroids", "Are there asteroids or floating rocks?"),
    ("gas", "Is there a large colourful gas cloud or nebula?"),
    ("station", "Is there a space station?"),
    ("wreck", "Is there a broken, destroyed ship or wreckage?"),
    ("planet", "Is there a planet or moon, large, smooth and round?"),
];

/// The icons that are sure and those to ask about, from how likely each answer is a yes.
fn icons_from(asked: &[(&'static str, &str)], yes: &[f64]) -> (Vec<&'static str>, Vec<&'static str>) {
    let p = |k: &str| asked.iter().position(|q| q.0 == k).and_then(|i| yes.get(i)).copied().unwrap_or(0.0);
    let (mut sure, mut maybe) = (vec![], vec![]);
    for &(k, _) in asked {
        let (k, v) = match k {
            // Snow on a mountain needs a mountain, and one without snow says so.
            "peak" => ("peak", p("peak").min(p("mountain"))),
            "mountain" => ("bare", if p("peak") >= MAYBE { 0.0 } else { p("mountain") }),
            k => (k, p(k)),
        };
        if v >= SURE { sure.push(k) } else if v >= MAYBE { maybe.push(k) }
    }
    (sure, maybe)
}

/// The spots the AI still has to look at.
#[derive(Default)]
pub(super) struct Queue {
    ids: std::collections::VecDeque<u64>,
    busy: bool,
}

pub(super) fn routes() -> Router<St> {
    Router::new()
        .route("/api/pins", get(info))
        .route("/api/pins/picture/{id}", get(picture))
        .route("/api/pins/{action}", post(action).layer(DefaultBodyLimit::max(8 * 1024 * 1024)))
}

/// A screenshot's file from "shots/<name>" or "saved/<name>".
pub(super) fn file_of(app: &App, shot: &str) -> Option<PathBuf> {
    shot.split_once('/').and_then(|(src, name)| gallery_path(app, src, name))
}

fn made_ms(file: &std::path::Path) -> i64 {
    std::fs::metadata(file).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

fn playing(app: &App) -> bool {
    app.hub.status()["state"] == "live" && app.hub.last_frame().is_some()
}

/// The newest screenshot if it is new, with its `/showlocation`; what the AI and Discord are ready for.
async fn info(State(app): State<St>) -> Json<Value> {
    let a = app.clone();
    let now = wall_ms();
    let new = tokio::task::spawn_blocking(move || shots_dir(&a).and_then(|d| crate::gallery::list(&d, "shots").into_iter().next())).await.ok().flatten();
    let new = new.filter(|i| now - i.modified_ms < NEW_MS).map(|i| {
        let shot = format!("shots/{}", i.name);
        let (fix, spot) = app.nav.lock().unwrap().picture_view(&shot, i.modified_ms);
        json!({ "shot": shot, "at_ms": i.modified_ms, "fix": fix, "spot": spot })
    });
    let cfg = org::read_config(&app.discord.config_path);
    Json(json!({ "new": new, "now": now, "sees": app.ai.sees(), "playing": playing(&app), "discord": cfg.discord_webhook.is_some(), "places": cfg.places_webhook.is_some() }))
}

async fn picture(State(app): State<St>, Path(id): Path<u64>) -> Response {
    let Some((shot, cut)) = app.nav.lock().unwrap().picture(id) else { return error(StatusCode::NOT_FOUND, "No picture") };
    let Some(file) = file_of(&app, &shot) else { return error(StatusCode::NOT_FOUND, "That picture is gone.") };
    let cache = app.data_dir.join("thumbs");
    match tokio::task::spawn_blocking(move || crate::gallery::pin_picture(&file, &cache, &shot, cut)).await {
        Ok(Ok(b)) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=86400")], b).into_response(),
        Ok(Err(e)) => error(StatusCode::UNPROCESSABLE_ENTITY, e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Error"),
    }
}

async fn action(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let v: Value = match parse(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let id = v["id"].as_u64().unwrap_or(0);
    let r: Result<Value, String> = match action.as_str() {
        "put" => put(&app, &v),
        "look" => app.nav.lock().unwrap().set_look(id, &v).map(|()| json!({})),
        "describe" => {
            let ids: Vec<u64> = v["ids"].as_array().into_iter().flatten().filter_map(Value::as_u64).chain(v["id"].as_u64()).collect();
            describe(&app, &ids).map(|()| json!({}))
        }
        "stop" => {
            app.looking.lock().unwrap().ids.clear();
            Ok(json!({}))
        }
        "webhook" => org::set_places_webhook(&app.discord.config_path, v["url"].as_str().unwrap_or("")).map(|()| json!({})),
        "discord" => discord(&app, id, &v).await,
        _ => return error(StatusCode::NOT_FOUND, "Not found"),
    };
    match r {
        Ok(mut out) => {
            app.hub.send("nav", &app.nav.lock().unwrap().view(wall_ms()));
            out["ok"] = json!(true);
            Json(out).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

/// { shot } at its `/showlocation`, or with { body, lat, lon } where the player clicked.
fn put(app: &St, v: &Value) -> Result<Value, String> {
    let shot = v["shot"].as_str().unwrap_or("");
    let file = file_of(app, shot).ok_or("That picture is gone.")?;
    let at = v["body"].as_str().map(|b| (b, v["lat"].as_f64().unwrap_or(f64::NAN), v["lon"].as_f64().unwrap_or(f64::NAN)));
    let id = app.nav.lock().unwrap().put_picture(shot, made_ms(&file), at, wall_ms())?;
    // Not while the game needs the PC: then the player presses the button for it.
    let auto = app.ai.sees() && !playing(app);
    if auto {
        describe(app, &[id])?;
    }
    Ok(json!({ "id": id, "describing": auto }))
}

/// Puts a screenshot on a spot saved a moment ago, unless it is on the map already.
pub(super) fn attach(app: &St, id: u64, shot: &str) -> Result<(), String> {
    let mut nav = app.nav.lock().unwrap();
    if !nav.picture_view(shot, 0).1.is_null() {
        return Err("This picture is on the map already.".into());
    }
    nav.set_details(id, None, Some(shot))?;
    drop(nav);
    if app.ai.sees() && !playing(app) {
        let _ = describe(app, &[id]);
    }
    Ok(())
}

/// Lets the AI look at these spots' pictures, one after the other; "pins" events tell the pages how far it is.
fn describe(app: &St, ids: &[u64]) -> Result<(), String> {
    if !app.ai.sees() {
        return Err("Gemma 4 can't see pictures yet: download that part first.".into());
    }
    let mut q = app.looking.lock().unwrap();
    for id in ids {
        if !q.ids.contains(id) {
            q.ids.push_back(*id);
        }
    }
    if q.busy || q.ids.is_empty() {
        return Ok(());
    }
    q.busy = true;
    drop(q);
    let app = app.clone();
    tokio::spawn(async move {
        loop {
            let (id, left) = {
                let mut q = app.looking.lock().unwrap();
                let Some(id) = q.ids.pop_front() else {
                    q.busy = false;
                    break;
                };
                (id, q.ids.len())
            };
            let r = look_at(&app, id, left).await;
            app.hub.send("nav", &app.nav.lock().unwrap().view(wall_ms()));
            if let Err(e) = r {
                // The next one would most likely fail the same way.
                let mut q = app.looking.lock().unwrap();
                q.ids.clear();
                q.busy = false;
                drop(q);
                app.hub.send("pins", &json!({ "id": id, "error": e }));
                return;
            }
        }
        app.hub.send("pins", &json!({ "done": true }));
    });
    Ok(())
}

async fn look_at(app: &St, id: u64, left: usize) -> Result<(), String> {
    let Some((shot, cut)) = app.nav.lock().unwrap().picture(id) else { return Ok(()) };
    let file = file_of(app, &shot).ok_or("That picture is gone.")?;
    // The same part of it that the map shows.
    let jpeg = tokio::task::spawn_blocking(move || crate::gallery::cut_picture(&file, cut, LOOK_W)).await.map_err(|e| e.to_string())??;
    let device = app.hub.settings.read().unwrap().ai_device.clone();
    let space = app.nav.lock().unwrap().in_space(id);
    let asked: &[(&str, &str)] = if space { &IN_SPACE } else { &QUESTIONS };
    let questions: Vec<&str> = asked.iter().map(|q| q.1).collect();
    let ask = if space {
        crate::ai::Look { intro: "A picture taken in space in a game. Ignore the display and text drawn on it.", questions: &questions, describe: "Describe only what is in space outside in one or two short plain sentences, only what is clearly visible." }
    } else {
        crate::ai::Look { intro: "A picture of a landscape in a game. Ignore the display and text drawn on it.", questions: &questions, describe: "Describe only the landscape in one or two short plain sentences, only what is clearly visible." }
    };
    let steps = questions.len() + 1;
    let seen = app.ai.look(&device, &jpeg, &ask, |i| app.hub.send("pins", &json!({ "id": id, "step": i, "of": steps, "left": left }))).await?;
    let (mut sure, mut maybe) = icons_from(asked, &seen.yes);
    // It took rocks for a planet and a wreck for rocks, sure of both: in space the player confirms.
    if space {
        maybe = sure.drain(..).chain(maybe).collect();
    }
    let mut nav = app.nav.lock().unwrap();
    // Another picture in the meantime: this isn't about it.
    if nav.picture(id).is_none_or(|(s, _)| s != shot) {
        return Ok(());
    }
    // What the player said themselves stays.
    let mine = nav.look(id).map(|l: Look| l.icons).unwrap_or_default();
    let icons: Vec<&str> = mine.iter().map(String::as_str).chain(sure).collect();
    nav.set_look(id, &json!({ "icons": icons, "maybe": maybe, "about": seen.about }))
}

/// Posts one place: only what is in the preview, and its `/showlocation` position. No height, nothing else
/// from telemetry.
async fn discord(app: &App, id: u64, v: &Value) -> Result<Value, String> {
    let s = |k: &str| v[k].as_str().unwrap_or("");
    radio::position::allowed(app)?;
    let place = app.nav.lock().unwrap().share(id, s("name"), s("body"))?;
    let data = s("image").to_owned();
    let jpeg = tokio::task::spawn_blocking(move || crate::gallery::clean_jpeg(&data, 1280)).await.map_err(|e| e.to_string())??;
    app.discord.post_place(&place, &Look::clean_about(s("about")), jpeg, v["places"] == true).await?;
    println!("[pins] place posted to Discord");
    Ok(json!({}))
}

/// The picture of a spot for a file for friends.
pub(super) fn to_share(app: &App, spot: usize, id: u64) -> Option<crate::nav::SharedPicture> {
    use base64::Engine;
    let (look, picture) = app.nav.lock().unwrap().share_look(id)?;
    let jpg = picture.and_then(|(shot, cut)| Some((file_of(app, &shot)?, shot, cut))).and_then(|(file, shot, cut)| crate::gallery::pin_picture(&file, &app.data_dir.join("thumbs"), &shot, cut).ok());
    let jpg = jpg.map(|b| base64::engine::general_purpose::STANDARD.encode(b)).unwrap_or_default();
    (!jpg.is_empty() || !look.icons.is_empty() || !look.about.is_empty()).then_some(crate::nav::SharedPicture { spot, jpg, icons: look.icons, about: look.about })
}

/// Gives the spots just imported the pictures that came with them; `v`: [{ code, jpg, icons, about }].
pub(super) fn take_in(app: &App, new: &[crate::nav::Bookmark], v: &Value) {
    for p in v.as_array().into_iter().flatten().take(crate::nav::PICTURES) {
        let Some(s) = p["code"].as_str().and_then(|c| crate::nav::Shared::read(c).ok()) else { continue };
        let Some(b) = new.iter().find(|b| b.saved_ms == s.saved_ms && b.pos == s.pos) else { continue };
        let jpg = p["jpg"].as_str().unwrap_or("");
        let shot = (!jpg.is_empty()).then(|| crate::gallery::clean_jpeg(jpg, crate::gallery::PIN_W * 2)).and_then(Result::ok).and_then(|j| crate::gallery::save_friend(&app.data_dir.join("gallery"), &j).ok());
        app.nav.lock().unwrap().friend_picture(b.id, shot.map(|n| format!("saved/{n}")), &p["icons"], p["about"].as_str().unwrap_or(""));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sure_and_unsure_icons() {
        let of = |l: &[(&str, f64)]| icons_from(&QUESTIONS, &QUESTIONS.map(|q| l.iter().find(|x| x.0 == q.0).map_or(0.0, |x| x.1)));
        assert_eq!(of(&[("mountain", 0.99), ("leafy", 0.6), ("water", 0.4)]), (vec!["bare"], vec!["leafy"]));
        assert_eq!(of(&[("mountain", 0.99), ("peak", 0.95)]), (vec!["peak"], vec![]));
        assert_eq!(of(&[("mountain", 0.7), ("peak", 0.95)]), (vec![], vec!["peak"]));
        // Snow on a mountain that isn't there.
        assert_eq!(of(&[("peak", 0.95), ("snow", 0.95)]), (vec!["snow"], vec![]));
        for k in crate::nav::ICONS {
            assert!(*k == "bare" || QUESTIONS.iter().chain(&IN_SPACE).any(|q| q.0 == *k), "{k}");
        }
    }
}
