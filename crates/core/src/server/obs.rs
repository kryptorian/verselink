//! Links for OBS that stay the same: `/obs/ship`, `/obs/globe`… on one fixed port. What an overlay shows is
//! kept here (data_dir/obs.json), not in its link, so neither a changed option nor an update changes the link.
use super::*;

/// Every overlay, by the name in its address.
pub(super) const OVERLAYS: [&str; 17] = ["stats", "perf", "ship", "body", "trip", "copilot", "alerts", "compass", "globe", "terrain", "aim", "ball", "marks", "mapper", "roleplay", "radio", "hail"];
pub(super) const USUAL_PORT: u16 = 8642;
/// Tried in this order when the player's port can't be opened, so that even then it is the same one each time.
const SPARE_PORTS: [u16; 2] = [18642, 28642];

/// Only an overlay's own options (letters, numbers, = & , . -), never another address.
pub(super) fn clean(query: &str) -> bool {
    query.len() <= 400 && query.bytes().all(|c| c.is_ascii_alphanumeric() || b"=&,.-_%".contains(&c))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Saved {
    port: u16,
    /// overlay → its options, as in the long address
    items: std::collections::BTreeMap<String, String>,
    /// Several overlays as one source: /obs/scene is the first, /obs/scene/2 the one with that id.
    scenes: Vec<Scene>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Scene {
    id: u32,
    name: String,
    width: u32,
    height: u32,
    /// The usual places.
    items: Vec<Module>,
    /// Places for one ship, or for on foot (layouts.rs).
    ships: Vec<Layout>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Layout {
    ship: String,
    items: Vec<Module>,
}

impl Default for Scene {
    fn default() -> Self {
        Self { id: 1, name: "Main stream".into(), width: 1920, height: 1080, items: Vec::new(), ships: Vec::new() }
    }
}

/// One overlay on a scene, in pixels of the scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Module {
    w: String,
    query: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// How big it is drawn, if it has one size (web/overlay/names.js, FORM).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scale: Option<f64>,
    /// See-through, in percent.
    #[serde(default)]
    clear: f64,
    /// Taken off the scene; its place is kept for when it comes back.
    #[serde(default)]
    off: bool,
}

const MOST_SCENES: usize = 20;

impl Scene {
    /// Everything within reason; what isn't an overlay is dropped.
    fn tidy(mut self) -> Self {
        self.name = self.name.chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_owned();
        if self.name.is_empty() {
            self.name = format!("Scene {}", self.id);
        }
        self.width = self.width.clamp(320, 7680);
        self.height = self.height.clamp(240, 4320);
        let size = (self.width as f64, self.height as f64);
        tidy_items(&mut self.items, size);
        let mut seen = std::collections::HashSet::new();
        self.ships.retain(|l| layouts::name_ok(&l.ship) && seen.insert(l.ship.clone()));
        self.ships.truncate(80);
        for l in &mut self.ships {
            tidy_items(&mut l.items, size);
        }
        self
    }
}

fn tidy_items(items: &mut Vec<Module>, (w, h): (f64, f64)) {
    let mut seen = std::collections::HashSet::new();
    items.retain(|m| OVERLAYS.contains(&m.w.as_str()) && shows(&m.query, &m.w) && seen.insert(m.w.clone()) && [m.x, m.y, m.width, m.height, m.clear, m.scale.unwrap_or(1.0)].iter().all(|n| n.is_finite()));
    for m in items {
        m.x = m.x.clamp(-w, w);
        m.y = m.y.clamp(-h, h);
        m.width = m.width.clamp(40.0, 2.0 * w);
        m.height = m.height.clamp(20.0, 2.0 * h);
        m.scale = m.scale.map(|s| s.clamp(0.3, 3.0));
        m.clear = m.clear.clamp(0.0, 90.0);
    }
}

/// Clean options that are really for overlay `w`.
pub(super) fn shows(query: &str, w: &str) -> bool {
    clean(query) && query.split('&').any(|p| p.strip_prefix("w=") == Some(w))
}

impl Default for Saved {
    fn default() -> Self {
        Self { port: USUAL_PORT, items: Default::default(), scenes: vec![Scene::default()] }
    }
}

pub(super) struct Obs {
    file: PathBuf,
    saved: std::sync::Mutex<Saved>,
    /// Ports the app answers on now. The first one is where its own window is.
    open: std::sync::Mutex<Vec<u16>>,
    tasks: std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>,
}

fn port_ok(port: u16) -> bool {
    port >= 1024 && port != SQUAD_PORT && port != 2942
}

fn read(dir: &std::path::Path) -> Saved {
    let mut s: Saved = std::fs::read(dir.join("obs.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if !port_ok(s.port) {
        s.port = USUAL_PORT;
    }
    s.scenes = s.scenes.into_iter().take(MOST_SCENES).map(Scene::tidy).collect();
    if !s.scenes.iter().any(|c| c.id == 1) {
        s.scenes.insert(0, Scene::default());
    }
    s.items.retain(|w, q| OVERLAYS.contains(&w.as_str()) && clean(q));
    s
}

impl Obs {
    pub fn load(dir: &std::path::Path) -> Self {
        Self { file: dir.join("obs.json"), saved: std::sync::Mutex::new(read(dir)), open: Default::default(), tasks: Default::default() }
    }

    fn save(&self) {
        if let Some(d) = self.file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&self.file, serde_json::to_vec_pretty(&*self.saved.lock().unwrap()).unwrap_or_default());
    }

    pub fn stop(&self) {
        for t in self.tasks.lock().unwrap().drain(..) {
            t.abort();
        }
    }
}

/// Opens the port. The desktop app (`any_port`) takes the player's own port and, when another program has it,
/// a spare one rather than not starting.
pub(super) async fn bind(opts: &Options) -> Result<tokio::net::TcpListener, String> {
    let first = if opts.any_port { read(&opts.data_dir).port } else { opts.port };
    // After an update restart the old copy may still hold the port for a moment.
    let mut tries = 0;
    let bound = loop {
        match tokio::net::TcpListener::bind(SocketAddr::new(opts.host, first)).await {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && first != 0 && tries < 12 => {
                tries += 1;
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
            other => break other,
        }
    };
    let e = match bound {
        Ok(l) => return Ok(l),
        Err(e) => e,
    };
    if opts.any_port {
        println!("[obs] port {first}: {e}");
        for p in std::iter::once(USUAL_PORT).chain(SPARE_PORTS).chain([0]).filter(|p| *p != first) {
            if let Ok(l) = tokio::net::TcpListener::bind(SocketAddr::new(opts.host, p)).await {
                return Ok(l);
            }
        }
    }
    Err(if e.kind() == std::io::ErrorKind::AddrInUse { format!("Port {first} is already in use. Is the dashboard already running?") } else { format!("Couldn't open port {first}: {e}") })
}

/// The server runs on `addr`. If that isn't the port the OBS links use, that one is opened as soon as it is free.
pub(super) fn begin(app: &St, addr: SocketAddr, any_port: bool) {
    app.obs.open.lock().unwrap().push(addr.port());
    let want = app.obs.saved.lock().unwrap().port;
    if !any_port || want == addr.port() {
        return;
    }
    let weak = Arc::downgrade(app);
    let t = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let Some(app) = weak.upgrade() else { break };
            let want = app.obs.saved.lock().unwrap().port;
            if app.obs.open.lock().unwrap().contains(&want) {
                break;
            }
            if also_on(&app, addr.ip(), want).await.is_ok() {
                println!("[obs] port {want} is free again");
                app.hub.send("obs", &view(&app));
                break;
            }
        }
    });
    app.obs.tasks.lock().unwrap().push(t);
}

/// Answers on one more port.
async fn also_on(app: &St, host: IpAddr, port: u16) -> std::io::Result<()> {
    let l = tokio::net::TcpListener::bind(SocketAddr::new(host, port)).await?;
    let router = router(app.clone());
    let t = tokio::spawn(async move {
        let _ = axum::serve(l, router).await;
    });
    app.obs.open.lock().unwrap().push(port);
    app.obs.tasks.lock().unwrap().push(t);
    Ok(())
}

/// What an overlay shows in OBS: as picked on the Overlays page, else as it is over the game.
fn query_of(app: &App, w: &str) -> String {
    if let Some(q) = app.obs.saved.lock().unwrap().items.get(w) {
        return q.clone();
    }
    let over = app.ingame.lock().unwrap()["items"].as_array().and_then(|a| a.iter().find(|i| i["w"] == w)).and_then(|i| i["query"].as_str()).filter(|q| clean(q)).map(str::to_owned);
    over.unwrap_or_else(|| if w == "body" { "w=body&design=first".into() } else { format!("w={w}") })
}

/// What each ship has on the scenes: its name, the scene's size and its modules.
pub(super) fn ship_places(app: &App) -> Vec<(String, [f64; 4], Vec<Value>)> {
    let saved = app.obs.saved.lock().unwrap();
    let places = |l: &Layout| l.items.iter().filter(|i| !i.off).filter_map(|i| serde_json::to_value(i).ok()).collect();
    saved.scenes.iter().flat_map(|s| s.ships.iter().map(move |l| (l.ship.clone(), [0.0, 0.0, f64::from(s.width), f64::from(s.height)], places(l)))).collect()
}

pub(super) fn view(app: &App) -> Value {
    let (port, scenes) = { let s = app.obs.saved.lock().unwrap(); (s.port, s.scenes.clone()) };
    let seat = app.seat.lock().unwrap().clone();
    // `shown`: whose places a scene uses now.
    let scenes: Vec<Value> = scenes.iter().map(|c| {
        let mut v = json!(c);
        v["shown"] = json!(layouts::pick(c.ships.iter().map(|l| l.ship.as_str()), &seat));
        v
    }).collect();
    let items: serde_json::Map<String, Value> = OVERLAYS.iter().map(|w| (w.to_string(), json!(query_of(app, w)))).collect();
    json!({ "version": crate::update::CURRENT, "port": port, "usual": USUAL_PORT, "open": app.obs.open.lock().unwrap().contains(&port), "items": items, "scenes": scenes, "seat": seat })
}

pub(super) async fn info(State(app): State<St>) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(view(&app))).into_response()
}

/// The overlay page itself, with the options it has now.
pub(super) async fn page(State(app): State<St>, Path(w): Path<String>) -> Response {
    if !OVERLAYS.contains(&w.as_str()) {
        return error(StatusCode::NOT_FOUND, "Unknown overlay");
    }
    let Some(file) = Web::get("overlay/view.html") else { return error(StatusCode::NOT_FOUND, "Not found") };
    // The options are only letters, numbers and = & , . - _ % (see `clean`): safe inside the page.
    with(&file.data, "scdashObs", json!({ "w": w, "query": query_of(&app, &w), "version": crate::update::CURRENT }))
}

/// A page with a value written into it.
fn with(page: &[u8], name: &str, v: Value) -> Response {
    let html = String::from_utf8_lossy(page).replacen("<head>", &format!("<head>\n  <script>window.{name} = {v}</script>"), 1);
    ([(header::CONTENT_TYPE, "text/html"), (header::CACHE_CONTROL, "no-store"), (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'self'")], html).into_response()
}

/// The combined source. A scene that was deleted stays empty.
pub(super) async fn scene(id: Option<Path<u32>>) -> Response {
    let Some(file) = Web::get("overlay/scene.html") else { return error(StatusCode::NOT_FOUND, "Not found") };
    with(&file.data, "scdashScene", json!({ "id": id.map_or(1, |p| p.0), "version": crate::update::CURRENT }))
}

/// options {w, query}: what an overlay shows. port {port}: where the links are.
pub(super) async fn act(State(app): State<St>, Path(action): Path<String>, tablet: Option<axum::Extension<crate::tablet::TabletClient>>, headers: HeaderMap, body: Bytes) -> Response {
    if tablet.is_some() || !from_this_page(&headers) {
        return error(StatusCode::FORBIDDEN, "Forbidden");
    }
    let b: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    match action.as_str() {
        "options" => {
            let (w, q) = (b["w"].as_str().unwrap_or(""), b["query"].as_str().unwrap_or(""));
            if !OVERLAYS.contains(&w) || !shows(q, w) {
                return error(StatusCode::BAD_REQUEST, "Bad overlay options");
            }
            app.obs.saved.lock().unwrap().items.insert(w.into(), q.into());
        }
        "port" => {
            let port = b["port"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(0);
            if !port_ok(port) || app.tablet.running_port() == Some(port) {
                return error(StatusCode::BAD_REQUEST, "Pick another port: a number from 1024 to 65535 that VerseLink doesn't use for the squad, a tablet or the game.");
            }
            if !app.obs.open.lock().unwrap().contains(&port) {
                if let Err(e) = also_on(&app, IpAddr::V4(Ipv4Addr::LOCALHOST), port).await {
                    println!("[obs] port {port}: {e}");
                    return error(StatusCode::CONFLICT, &format!("Port {port} can't be used now: another program or Windows has it. Your links stay on port {}.", app.obs.saved.lock().unwrap().port));
                }
            }
            app.obs.saved.lock().unwrap().port = port;
        }
        // A scene as the editor has it now.
        "scene" => {
            let Ok(new) = serde_json::from_value::<Scene>(b) else { return error(StatusCode::BAD_REQUEST, "Bad scene") };
            let mut s = app.obs.saved.lock().unwrap();
            let Some(old) = s.scenes.iter_mut().find(|c| c.id == new.id) else { return error(StatusCode::NOT_FOUND, "This scene was deleted.") };
            *old = new.tidy();
        }
        // {name, like}: a new scene, starting as a copy of `like`.
        "scene-new" => {
            let mut s = app.obs.saved.lock().unwrap();
            if s.scenes.len() >= MOST_SCENES {
                return error(StatusCode::BAD_REQUEST, format!("{MOST_SCENES} scenes are the most. Delete one first."));
            }
            let mut new = s.scenes.iter().find(|c| Some(c.id as u64) == b["like"].as_u64()).cloned().unwrap_or_default();
            new.id = s.scenes.iter().map(|c| c.id).max().unwrap_or(1) + 1;
            new.name = b["name"].as_str().unwrap_or("").into();
            s.scenes.push(new.tidy());
        }
        // The first one stays: its link is the one without a number.
        "scene-remove" => {
            let id = b["id"].as_u64().unwrap_or(0);
            app.obs.saved.lock().unwrap().scenes.retain(|c| c.id == 1 || c.id as u64 != id);
        }
        _ => return error(StatusCode::NOT_FOUND, "Unknown action"),
    }
    app.obs.save();
    let out = view(&app);
    app.hub.send("obs", &out);
    Json(out).into_response()
}
