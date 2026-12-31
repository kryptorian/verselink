//! The Gallery's "Your footage": every video there is and where it lies, what the player does with one, and the
//! test that shows whether their recorder and VerseLink work together. See crate::footage.

use super::*;
use crate::{
    clips::{self, Clip, Places, Settings},
    footage as own,
};

/// The test: how long the player has to press their key in the game, how long the recorder gets to write its video, and
/// when a key that no keyboard has is pressed.
const WAIT_MS: i64 = 180_000;
const WRITE_MS: i64 = 40_000;
const SWITCH_MS: i64 = 15_000;

fn settings(app: &App) -> Settings {
    org::read_config(&app.discord.config_path).blackbox
}

/// Gathers new videos while the player wants that.
pub(super) fn watch(app: &St) {
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let Some(app) = weak.upgrade() else { break };
            let _ = tokio::task::spawn_blocking(move || {
                let got = app.footage.gather(&settings(&app));
                if !got.is_empty() {
                    app.hub.send("footage", &json!({ "new": got.len() }));
                }
            })
            .await;
        }
    });
}

/// Checks a newly chosen footage folder, and notes from when on videos are gathered.
pub(super) fn usable(old: &Settings, new: &mut Settings) -> Result<(), String> {
    new.collect_since = if old.collect == "leave" && new.collect != "leave" { wall_ms() } else { old.collect_since };
    new.library = new.library.trim().to_owned();
    if new.library != old.library && !new.library.is_empty() {
        let p = std::path::Path::new(&new.library);
        if !p.is_absolute() {
            return Err("Type the whole folder, with its drive.".into());
        }
        std::fs::create_dir_all(p).map_err(|e| format!("That folder can't be used: {e}"))?;
    }
    Ok(())
}

fn about(c: &Clip) -> Value {
    let mut v = json!(c.measured());
    v["size"] = json!(std::fs::metadata(&c.path).map(|m| m.len()).unwrap_or(0));
    v["folder"] = json!(c.path.parent().map(|p| p.display().to_string()));
    v
}

pub(super) async fn list(State(app): State<St>) -> Json<Value> {
    tokio::task::spawn_blocking(move || {
        let set = settings(&app);
        let clips = clips_now(&app, &set);
        let mut of: std::collections::HashMap<String, Value> = Default::default();
        for b in crate::blackbox::list(&blackbox_dir(&app)) {
            if let Some(c) = clip_for(&app, &b, &clips) {
                of.entry(c.id).or_insert_with(|| json!({ "id": b.id, "kind": b.kind }));
            }
        }
        let items: Vec<Value> = clips
            .iter()
            .filter(|c| c.from_recorder())
            .map(|c| {
                let mut v = about(c);
                v["replay"] = of.remove(&c.id).unwrap_or(Value::Null);
                v
            })
            .collect();
        let lib = own::library(&set);
        // The recorder already saves in the player's folder: nothing to gather.
        let same = lib.as_ref().is_some_and(|l| clips::folders(&set, &Places::now()).iter().any(|f| f.starts_with(l)));
        Json(json!({
            "items": items, "library": lib.as_ref().map(|l| l.display().to_string()), "same": same,
            "free": lib.as_deref().and_then(own::free), "trouble": *app.footage.trouble.lock().unwrap(), "tested": *app.footage.tested.lock().unwrap(),
        }))
    })
    .await
    .unwrap_or_else(|_| Json(json!({ "items": [] })))
}

/// Everywhere a recorder could have put a video, whatever is chosen on the page.
fn everywhere(s: &Settings) -> Vec<Clip> {
    let places = Places::now();
    let mut dirs = clips::folders(&Settings { recorder: "auto".into(), folder: String::new(), ..s.clone() }, &places);
    dirs.extend(clips::folders(s, &places));
    dirs.extend(own::library(s).filter(|l| l.is_dir()));
    clips::scan(&dirs)
}

/// The recorder test. The player presses their shortcut in the game, as they do when it counts: with VerseLink in front a
/// recorder sees the desktop, and AMD then asks for "Record Desktop". Only a key that no keyboard has (F13 and up) is
/// pressed here, once, after a while to switch to the game. The page follows it in `tested`.
fn test(app: &St) {
    let (app, set, start) = (app.clone(), settings(app), wall_ms());
    *app.footage.tested.lock().unwrap() = Some(json!({ "atMs": start, "waiting": true }));
    tokio::spawn(async move {
        let s = set.clone();
        let before: std::collections::HashSet<String> = tokio::task::spawn_blocking(move || everywhere(&s).into_iter().map(|c| c.id).collect()).await.unwrap_or_default();
        let running = |app: &St| app.footage.tested.lock().unwrap().as_ref().is_some_and(|t| t["atMs"] == start);
        let press = app.press_keys.lock().unwrap().clone().filter(|_| clips::unused(&set.replay_key));
        let (mut heard, mut problem, mut found) = (None, None, None);
        while found.is_none() && wall_ms() < start + WAIT_MS && heard.is_none_or(|t| wall_ms() < t + WRITE_MS) {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if !running(&app) {
                return;
            }
            if let Some(f) = press.clone().filter(|_| heard.is_none() && wall_ms() > start + SWITCH_MS) {
                let k = set.replay_key.clone();
                problem = tokio::task::spawn_blocking(move || f(&k)).await.unwrap_or_else(|_| Err("The shortcut wasn't pressed.".into())).err();
                heard = Some(wall_ms());
            }
            let last = app.footage.key_at.load(std::sync::atomic::Ordering::Relaxed);
            heard = heard.or((last >= start).then_some(last));
            let (s, before) = (set.clone(), before.clone());
            found = tokio::task::spawn_blocking(move || everywhere(&s).into_iter().filter(|c| !before.contains(&c.id)).map(|c| c.measured()).find(|c| !c.being_written())).await.ok().flatten();
        }
        let a = app.clone();
        let video = tokio::task::spawn_blocking(move || {
            found.map(|c| {
                let mut v = about(&c);
                // In a folder that VerseLink looks in, or somewhere else?
                v["seen"] = json!(a.footage.find(&c.id, &clips_now(&a, &set)).is_some());
                v
            })
        })
        .await
        .ok()
        .flatten();
        if !running(&app) {
            return;
        }
        app.hub.say(if video.is_some() { "Recorder test: your video was saved." } else { "Recorder test: no new video found." }, "voice");
        *app.footage.tested.lock().unwrap() = Some(json!({ "atMs": start, "waiting": false, "heard": heard.is_some(), "error": problem, "video": video }));
        app.hub.send("footage", &json!({ "tested": true }));
    });
}

/// Keeps a video that the replay page made with the stats on it. The body is the video itself.
pub(super) async fn save(State(app): State<St>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>, headers: HeaderMap, body: axum::body::Body) -> Response {
    if !montage::upload_ok(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let get = |k: &str| q.get(k).cloned().unwrap_or_default();
    let Some(c) = find_clip(&app, get("clip")).await else { return error(StatusCode::NOT_FOUND, "That video is gone.") };
    let to = match app.footage.stats_path(&c, &settings(&app), if get("ext") == "webm" { "webm" } else { "mp4" }) {
        Ok(p) => p,
        Err(e) => return error(StatusCode::CONFLICT, e),
    };
    let part = to.with_extension("part");
    let r = match montage::write_body(&part, body).await {
        Ok(()) => {
            let (a, p, t) = (app.clone(), part.clone(), to.clone());
            tokio::task::spawn_blocking(move || a.footage.finish(&p, &t)).await.unwrap_or_else(|_| Err("Couldn't save it.".into()))
        }
        Err(e) => Err(format!("Couldn't save it: {e}")),
    };
    match r {
        Ok(id) => {
            app.hub.send("footage", &json!({ "new": 1 }));
            Json(json!({ "ok": true, "id": id, "name": to.file_name().map(|n| n.to_string_lossy()), "folder": to.parent().map(|p| p.display().to_string()) })).into_response()
        }
        Err(e) => {
            let _ = tokio::fs::remove_file(&part).await;
            error(StatusCode::INTERNAL_SERVER_ERROR, e)
        }
    }
}

pub(super) async fn act(State(app): State<St>, Path(action): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let body: Value = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    if action == "test" || action == "stop" {
        if action == "test" {
            test(&app);
        } else {
            *app.footage.tested.lock().unwrap() = None;
        }
        return Json(json!({ "ok": true })).into_response();
    }
    if action == "open" {
        let Some(p) = own::library(&settings(&app)) else { return error(StatusCode::NOT_FOUND, "Choose a folder first.") };
        return match std::fs::create_dir_all(&p).map_err(|e| e.to_string()).and_then(|_| clips::open(&p, false)) {
            Ok(()) => Json(json!({ "ok": true })).into_response(),
            Err(e) => error(StatusCode::NOT_FOUND, e),
        };
    }
    let id = body["id"].as_str().unwrap_or("").to_owned();
    let Some(c) = find_clip(&app, id).await else { return error(StatusCode::NOT_FOUND, "That video is gone.") };
    let done = tokio::task::spawn_blocking(move || {
        let c = c.measured();
        if c.being_written() {
            return Err("Your recorder is still writing this video. Try again in a few seconds.".to_owned());
        }
        let ms = |k: &str| body[k].as_f64().map(|v| v as i64).ok_or("Bad request".to_owned());
        match action.as_str() {
            "rename" => app.footage.rename(&c, body["name"].as_str().unwrap_or("")).map(|id| json!({ "ok": true, "id": id })),
            "delete" => own::recycle(&c.path).map(|_| json!({ "ok": true })),
            "move" | "copy" if c.own => Ok(json!({ "ok": true, "id": c.id })),
            "move" | "copy" => app.footage.bring(&c, &settings(&app), action == "move").map(|id| json!({ "ok": true, "id": id })),
            "cut" => app.footage.cut(&c, ms("from")?, ms("to")?).map(|(id, start, long)| json!({ "ok": true, "id": id, "folder": c.path.parent().map(|p| p.display().to_string()), "start": start, "long": long })),
            _ => Err("Bad request".into()),
        }
    })
    .await
    .unwrap_or_else(|_| Err("That didn't work.".into()));
    match done {
        Ok(v) => Json(v).into_response(),
        Err(e) => error(StatusCode::CONFLICT, e),
    }
}
