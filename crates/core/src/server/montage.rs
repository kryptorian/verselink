//! The montage: the player's own videos with the kills they called out, put together in the Gallery's montage page
//! (web/gallery/montage). The page makes the video; this lists what there is and keeps the result. All on this PC.

use super::*;

/// The newest videos offered, and how long after the end a kill may still belong to one (it is called out late).
const NEWEST: usize = 40;
const LATE_MS: i64 = 2_000;

fn dir(app: &App) -> PathBuf {
    app.data_dir.join("montages")
}

pub(super) async fn list(State(app): State<St>) -> Json<Value> {
    tokio::task::spawn_blocking(move || {
        let set = org::read_config(&app.discord.config_path).blackbox;
        let clips: Vec<Value> = clips_now(&app, &set)
            .iter()
            .filter(|c| c.from_recorder() && !c.stats)
            .take(NEWEST)
            .map(crate::clips::Clip::measured)
            .filter(|c| !c.being_written())
            .map(|c| {
                // Without a length in the file the page finds it out, and only the end is known here.
                let from = c.end_ms - c.dur_ms.unwrap_or(10 * 60_000);
                let kills: Vec<Value> = app.hub.kills.lock().unwrap().between(from, c.end_ms + LATE_MS).iter().map(|(t, row)| json!({ "beforeEnd": c.end_ms - t, "row": row })).collect();
                json!({ "id": c.id, "name": c.name, "endMs": c.end_ms, "durMs": c.dur_ms, "kills": kills })
            })
            .collect();
        let mut made: Vec<(std::time::SystemTime, String)> = std::fs::read_dir(dir(&app)).into_iter().flatten().flatten().filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.file_name().into_string().ok()?))).filter(|(_, n)| known(n)).collect();
        made.sort_by(|a, b| b.cmp(a));
        Json(json!({ "clips": clips, "made": made.iter().map(|m| &m.1).collect::<Vec<_>>(), "dir": dir(&app).display().to_string() }))
    })
    .await
    .unwrap_or_else(|_| Json(json!({ "clips": [] })))
}

/// Only names this module gives.
fn known(name: &str) -> bool {
    name.strip_prefix("montage-").and_then(|n| n.split_once('.')).is_some_and(|(n, ext)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && matches!(ext, "mp4" | "webm"))
}

/// A video from one of this app's own pages.
pub(super) fn upload_ok(headers: &HeaderMap) -> bool {
    let text = |h: header::HeaderName| headers.get(h).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    text(header::CONTENT_TYPE).starts_with("application/octet-stream") && text(header::ORIGIN) == format!("http://{}", text(header::HOST))
}

pub(super) async fn write_body(path: &std::path::Path, body: axum::body::Body) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut file = tokio::fs::File::create(path).await?;
    let mut body = body.into_data_stream();
    while let Some(bytes) = body.next().await {
        file.write_all(&bytes.map_err(std::io::Error::other)?).await?;
    }
    file.flush().await
}

/// Keeps a finished montage. The body is the video itself.
pub(super) async fn save(State(app): State<St>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>, headers: HeaderMap, body: axum::body::Body) -> Response {
    if !upload_ok(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let name = format!("montage-{}.{}", wall_ms(), if q.get("ext").is_some_and(|e| e == "webm") { "webm" } else { "mp4" });
    let (path, part) = (dir(&app).join(&name), dir(&app).join(format!("{name}.part")));
    let write = async {
        tokio::fs::create_dir_all(dir(&app)).await?;
        write_body(&part, body).await?;
        tokio::fs::rename(&part, &path).await
    };
    match write.await {
        Ok(()) => Json(json!({ "ok": true, "name": name })).into_response(),
        Err(e) => {
            let _ = tokio::fs::remove_file(&part).await;
            error(StatusCode::INTERNAL_SERVER_ERROR, format!("Couldn't save it: {e}"))
        }
    }
}

pub(super) async fn file(State(app): State<St>, Path(name): Path<String>, headers: HeaderMap) -> Response {
    if !known(&name) {
        return error(StatusCode::NOT_FOUND, "That file is gone.");
    }
    send_file(&dir(&app).join(&name), crate::clips::content_type(&name), &headers).await
}

/// Shows the folder with the montages.
pub(super) async fn open(State(app): State<St>, headers: HeaderMap) -> Response {
    if !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let d = dir(&app);
    match std::fs::create_dir_all(&d).map_err(|e| e.to_string()).and_then(|_| crate::clips::open(&d, false)) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => error(StatusCode::NOT_FOUND, e),
    }
}
