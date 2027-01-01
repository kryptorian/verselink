//! Places for each ship: an overlay layout of its own for a ship, or for on foot, next to the usual one. When the
//! player gets in, the overlays over the game and the OBS scenes change to it. The ship's cockpit picture, which
//! the editor shows behind the modules, is kept here too (data_dir/cockpits).
use super::*;

/// The name of the layout for walking and floating.
pub(super) const FOOT: &str = "@foot";
const MOST: usize = 80;

pub(super) fn name_ok(key: &str) -> bool {
    key == FOOT || (!key.trim().is_empty() && key.len() <= 100 && !key.starts_with('@') && !key.chars().any(char::is_control))
}

/// Which of `keys` counts where the player sits ("" is the usual one).
pub(super) fn pick<'a>(keys: impl Iterator<Item = &'a str> + Clone, seat: &str) -> String {
    if seat.is_empty() {
        return String::new();
    }
    keys.clone().find(|k| *k == seat).or_else(|| keys.into_iter().find(|k| seat != FOOT && *k != FOOT && crate::shiplook::same_ship(k, seat))).unwrap_or("").to_owned()
}

/// Where the player sits now: a ship's name, FOOT or "". None: keep the last one (a turret gunner's ship may be left out).
pub(super) fn seat_of(place: &Place) -> Option<String> {
    match (place.on_foot, &place.ship) {
        (None, _) => Some(String::new()),
        (Some(true), _) => Some(FOOT.into()),
        (Some(false), Some((name, _))) => Some(name.clone()),
        (Some(false), None) => None,
    }
}

/// The player sits somewhere else: every layout follows.
pub(super) fn sit(app: &App, place: &Place) {
    if let Some(seat) = seat_of(place) {
        let mut now = app.seat.lock().unwrap();
        if *now != seat {
            *now = seat;
            drop(now);
            app.hub.send("obs", &obs::view(app));
        }
    }
    follow(app);
}

/// Over the game: `items` is the layout in use, `profile` its name ("" the usual one) and `layouts` holds them all.
pub(super) fn tidy(v: &mut Value) {
    if !v["layouts"].is_object() {
        v["layouts"] = json!({ "": v["items"].clone() });
    }
    if let Some(all) = v["layouts"].as_object_mut() {
        all.retain(|k, items| (k.is_empty() || name_ok(k)) && items.is_array());
    }
    // Each start begins with the usual places.
    let usual = v["layouts"][""].clone();
    v["items"] = if usual.is_array() { usual } else { json!([]) };
    v["profile"] = json!("");
}

/// Puts what is in use back among the layouts.
pub(super) fn keep(v: &mut Value) {
    let (key, items) = (v["profile"].as_str().unwrap_or("").to_owned(), v["items"].clone());
    if let Some(all) = v["layouts"].as_object_mut() {
        all.insert(key, items);
    }
}

fn change_to(v: &mut Value, key: &str) {
    let items = v["layouts"][key].clone();
    v["items"] = if items.is_array() { items } else { json!([]) };
    v["profile"] = json!(key);
}

// ---- the screen they were placed on. A game can switch the screen to another resolution when it starts (that is how
// super resolution works), and an OBS scene has its own size. So each item remembers in `on` the screen [x, y, width,
// height] its numbers belong to, and everything outside this file gets numbers for the screen there is now.

pub(super) type Screen = [f64; 4];

pub(super) fn screen_of(v: &Value) -> Option<Screen> {
    let a = v.as_array().filter(|a| a.len() == 4)?;
    let n: Vec<f64> = a.iter().filter_map(Value::as_f64).filter(|n| n.is_finite() && n.abs() < 40_000.0).collect();
    (n.len() == 4 && n[2] >= 200.0 && n[3] >= 200.0).then(|| [n[0], n[1], n[2], n[3]])
}

/// Under which of `screens` the middle of this overlay lies.
fn under(it: &Value, screens: &[Screen]) -> Option<Screen> {
    let n = |k: &str| it[k].as_f64().unwrap_or(0.0);
    let (x, y) = (n("x") + n("width") / 2.0, n("y") + n("height") / 2.0);
    screens.iter().copied().find(|s| x >= s[0] && y >= s[1] && x < s[0] + s[2] && y < s[1] + s[3])
}

/// Remembers the screen an item's numbers belong to: the one given, else the one it lies on.
pub(super) fn mark(it: &mut Value, given: Option<Screen>, screens: &[Screen]) {
    match given.or_else(|| under(it, screens)) {
        Some(s) => it["on"] = json!(s),
        None => {
            it.as_object_mut().map(|o| o.remove("on"));
        }
    }
}

/// The item for the screens there are now (the main one first): as large a part of the screen as before, and what stood
/// at an edge or in the middle still does.
fn fit_item(it: &mut Value, screens: &[Screen]) {
    let (Some(on), Some(main)) = (screen_of(&it["on"]), screens.first()) else { return };
    let near = |a: f64, b: f64| (a - b).abs() < 2.0;
    let same_size = |s: &&Screen| near(s[2], on[2]) && near(s[3], on[3]);
    let second = !near(on[0], 0.0) || !near(on[1], 0.0);
    let same_place = |s: &&Screen| near(s[0], on[0]) && near(s[1], on[1]);
    let to = *screens.iter().find(|s| same_place(s) && same_size(s)).or_else(|| screens.iter().filter(|_| second).find(same_size)).or_else(|| screens.iter().find(same_place)).unwrap_or(main);
    it["on"] = json!(to);
    if same_place(&&to) && same_size(&&to) {
        return;
    }
    let k = (to[2] / on[2]).min(to[3] / on[3]);
    for (at, size, n) in [("x", "width", 0), ("y", "height", 1)] {
        let (p, w) = (it[at].as_f64().unwrap_or(0.0) - on[n], it[size].as_f64().unwrap_or(100.0));
        let (room, now) = (on[n + 2] - w, to[n + 2] - w * k);
        // A window as wide as the screen has no edge to keep to. One that reaches past an edge (the windows have some
        // spare room) reaches past it here too.
        let share = if room > 1.0 { p / room } else { 0.5 };
        let p = if share < 0.0 { p * k } else if share > 1.0 { to[n + 2] - (on[n + 2] - p) * k } else { share * now };
        it[at] = json!((to[n] + p).round());
        it[size] = json!((w * k).round().max(30.0));
    }
    if let Some(s) = it["scale"].as_f64() {
        it["scale"] = json!((s * k * 1000.0).round() / 1000.0);
    }
}

/// What the windows, the pages and the arranging screen get.
pub(super) fn fit(app: &App, v: &Value) -> Value {
    let (mut v, screens) = (v.clone(), app.screens.lock().unwrap().clone());
    for it in v["items"].as_array_mut().into_iter().flatten() {
        fit_item(it, &screens);
    }
    v
}

/// The desktop app says which screens there are, the main one first. True: they changed.
pub(super) fn screens(app: &App, now: Vec<Screen>) -> bool {
    if now.is_empty() || *app.screens.lock().unwrap() == now {
        return false;
    }
    *app.screens.lock().unwrap() = now.clone();
    let scenes = obs::ship_places(app);
    let mut v = app.ingame.lock().unwrap();
    let mut new = v["refit"] != true;
    if new {
        // 0.4.264 and 0.4.265 could put a scene's places on a much bigger screen than the game's, and 0.4.266 kept such
        // ones if it was started while the game ran. They come from the scene again, once.
        v["refit"] = json!(true);
        keep(&mut v);
        let lost = |i: &Value| { let mut i = i.clone(); fit_item(&mut i, &now); under(&i, &now[..1]).is_none() };
        for (key, items) in v["layouts"].as_object_mut().into_iter().flatten().filter(|(k, _)| !k.is_empty()) {
            if !items.as_array().is_some_and(|a| a.iter().any(lost)) {
                continue;
            }
            let Some((_, scene, own)) = scenes.iter().find(|s| s.0 == *key) else { continue };
            let mut again: Vec<Value> = own.iter().filter_map(window).collect();
            for i in &mut again {
                mark(i, Some(*scene), &[]);
            }
            if !again.is_empty() {
                *items = json!(again);
            }
        }
        let key = v["profile"].as_str().unwrap_or("").to_owned();
        change_to(&mut v, &key);
    }
    // Saved by a version that didn't write the screen down: the one they lie on.
    let all = v["layouts"].as_object_mut().map(|l| l.values_mut().filter_map(Value::as_array_mut).flatten().collect::<Vec<_>>()).unwrap_or_default();
    for it in all.into_iter().filter(|i| i["on"].is_null()) {
        mark(it, None, &now);
        new |= !it["on"].is_null();
    }
    for it in v["items"].as_array_mut().into_iter().flatten().filter(|i| i["on"].is_null()) {
        mark(it, None, &now);
        new |= !it["on"].is_null();
    }
    if new {
        save_ingame(app, &v);
    }
    let out = v.clone();
    drop(v);
    app.hub.send("ingame", &fit(app, &out));
    true
}

/// Changes the overlays over the game to the layout for this seat. Not while the player arranges them.
pub(super) fn follow(app: &App) {
    let seat = app.seat.lock().unwrap().clone();
    let mut v = app.ingame.lock().unwrap();
    let want = pick(v["layouts"].as_object().map(|l| l.keys().map(String::as_str).collect::<Vec<_>>()).unwrap_or_default().into_iter(), &seat);
    let same_seat = v["seat"] == seat.as_str();
    if v["editing"] == true || (v["profile"] == want.as_str() && same_seat) {
        return;
    }
    v["seat"] = json!(seat);
    if v["profile"] != want.as_str() {
        keep(&mut v);
        change_to(&mut v, &want);
    }
    let out = v.clone();
    drop(v);
    app.hub.send("ingame", &fit(app, &out));
}

/// Over the game: {key, items?} makes a layout for a ship or for on foot, from `items` or as a copy of the one in use;
/// {key, remove: true} takes it away. An empty key with items sets the usual places.
pub(super) fn set(app: &App, v: &mut Value, b: &Value) -> Result<(), String> {
    let key = b["key"].as_str().unwrap_or("").trim().to_owned();
    if !key.is_empty() && !name_ok(&key) {
        return Err("That isn't a ship's name.".into());
    }
    keep(v);
    let seat = app.seat.lock().unwrap().clone();
    let all = v["layouts"].as_object_mut().ok_or("Try again.")?;
    if b["remove"] == true {
        if key.is_empty() {
            return Err("The usual places stay.".into());
        }
        all.remove(&key);
    } else {
        if all.len() >= MOST && !all.contains_key(&key) {
            return Err(format!("{MOST} ships are the most. Delete one first."));
        }
        let items = match b["items"].as_array() {
            // `on`: the size of the scene they come from. Without the desktop app's word, the page says how big the screen is.
            Some(a) => {
                let (on, screen) = (screen_of(&b["on"]), screen_of(&b["screen"]));
                let known = app.screens.lock().unwrap().clone();
                let mut a: Vec<Value> = a.iter().take(obs::OVERLAYS.len()).filter_map(window).collect();
                for it in &mut a {
                    mark(it, on, &known);
                    if let (true, Some(s)) = (known.is_empty(), screen) {
                        fit_item(it, &[s]);
                    }
                }
                json!(a)
            }
            None if key.is_empty() || all.contains_key(&key) => return Ok(()),
            None => v["items"].clone(),
        };
        v["layouts"][&key] = items;
        if b["items"].is_array() {
            v["enabled"] = json!(true);
        }
    }
    let want = pick(v["layouts"].as_object().map(|l| l.keys().map(String::as_str).collect::<Vec<_>>()).unwrap_or_default().into_iter(), &seat);
    change_to(v, &want);
    v["seat"] = json!(seat);
    Ok(())
}

/// One overlay's window, from the editor.
fn window(i: &Value) -> Option<Value> {
    let (w, query) = (i["w"].as_str()?, i["query"].as_str()?);
    if !obs::OVERLAYS.contains(&w) || !obs::shows(query, w) {
        return None;
    }
    let n = |k: &str, least: f64, most: f64| i[k].as_f64().filter(|n| n.is_finite()).map(|n| n.clamp(least, most).round());
    let mut out = json!({ "w": w, "query": query, "x": n("x", 0.0, 10_000.0)?, "y": n("y", 0.0, 10_000.0)?, "width": n("width", 60.0, 7680.0)?, "height": n("height", 30.0, 4320.0)? });
    if let Some(s) = i["scale"].as_f64().filter(|s| s.is_finite()) {
        out["scale"] = json!(s.clamp(0.1, 3.0));
    }
    Some(out)
}

// ---- cockpit pictures

/// A file name from a ship's name: readable, and never a path.
fn file_of(app: &App, key: &str) -> PathBuf {
    let name: String = key.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    app.data_dir.join("cockpits").join(format!("{}.jpg", if key == FOOT { "on-foot".into() } else if key.is_empty() { "usual".into() } else { format!("ship-{name}") }))
}

#[derive(Deserialize)]
pub(super) struct Which {
    #[serde(default)]
    ship: String,
}

pub(super) async fn picture(State(app): State<St>, axum::extract::Query(q): axum::extract::Query<Which>) -> Response {
    match tokio::fs::read(file_of(&app, &q.ship)).await {
        Ok(b) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], b).into_response(),
        Err(_) => error(StatusCode::NOT_FOUND, "No picture"),
    }
}

/// {data}: the picture as a JPEG data address (the editor makes it one, no larger than needed). {remove: true}: takes it away.
pub(super) async fn picture_set(State(app): State<St>, axum::extract::Query(q): axum::extract::Query<Which>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap, body: Bytes) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    if !q.ship.is_empty() && !name_ok(&q.ship) {
        return error(StatusCode::BAD_REQUEST, "That isn't a ship's name.");
    }
    let b: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let file = file_of(&app, &q.ship);
    if b["remove"] == true {
        let _ = tokio::fs::remove_file(&file).await;
        return Json(json!({ "ok": true })).into_response();
    }
    use base64::Engine;
    let data = b["data"].as_str().and_then(|d| d.strip_prefix("data:image/jpeg;base64,")).and_then(|d| base64::engine::general_purpose::STANDARD.decode(d).ok());
    let Some(data) = data.filter(|d| d.starts_with(&[0xff, 0xd8, 0xff])) else { return error(StatusCode::BAD_REQUEST, "That isn't a picture.") };
    let _ = tokio::fs::create_dir_all(app.data_dir.join("cockpits")).await;
    match tokio::fs::write(&file, data).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("Couldn't save the picture: {e}")),
    }
}
