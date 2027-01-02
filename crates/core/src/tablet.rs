//! Tablet access: an opt-in second door to the dashboard for a tablet or phone on the player's own
//! home network, so it can show the Dashboard and press controls like a touch panel.
//!
//! Off by default. When on, a second listener opens (port 8644 by default) that:
//! - answers only devices with a private address (home Wi-Fi, link-local, the player's own
//!   Tailscale network); anything else gets nothing, so telemetry never leaves the player's network;
//! - needs pairing first: the 6-digit code shown in the app (or its QR code) gives the device a
//!   private token in a cookie; the code changes after each pairing and after wrong tries;
//! - lets a paired device see the display pages and press one control per tap, and nothing that
//!   changes the PC (passphrase, updates, Boost, screenshots, Discord, voice set-up).

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    body::Body,
    extract::{ConnectInfo, Request, State},
    http::{header, HeaderMap, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const TABLET_PORT: u16 = 8644;
const COOKIE: &str = "scdash_tablet";
/// Wrong codes allowed before pairing pauses and the code changes.
const MAX_WRONG: u32 = 5;
const LOCK_FOR: Duration = Duration::from_secs(60);
/// A paired device counts as "connected" if it was seen this recently.
const ONLINE_FOR: Duration = Duration::from_secs(20);

/// Marks a request that came through the tablet door (handlers can read it as an extension).
#[derive(Clone, Debug)]
pub struct TabletClient {
    pub device: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Device {
    id: String,
    name: String,
    /// SHA-256 of the device's token (the token itself is only on the device).
    token_hash: String,
    added: u64,
    #[serde(default)]
    last_seen: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Saved {
    #[serde(default)]
    enabled: bool,
    #[serde(default = "default_port")]
    port: u16,
    #[serde(default)]
    devices: Vec<Device>,
}

fn default_port() -> u16 {
    TABLET_PORT
}

impl Default for Saved {
    fn default() -> Self {
        Self { enabled: false, port: TABLET_PORT, devices: Vec::new() }
    }
}

struct Inner {
    saved: Saved,
    code: String,
    wrong: u32,
    locked_until: Option<Instant>,
    /// The listener's task while tablet access is on.
    task: Option<tokio::task::JoinHandle<()>>,
    running_port: Option<u16>,
    error: Option<String>,
    seen: HashMap<String, Instant>,
}

pub struct Tablet {
    path: PathBuf,
    inner: Mutex<Inner>,
}

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn new_code() -> String {
    format!("{:06}", rand::random_range(0..1_000_000u32))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// Only addresses on the player's own network may use tablet access.
pub fn allowed_peer(ip: IpAddr) -> bool {
    crate::copilot::is_private(ip)
}

/// The Host header must be an address or a local name, so a web page on the internet can't
/// reach this door by pointing its own domain at the PC (DNS rebinding).
fn allowed_host(headers: &HeaderMap) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else { return false };
    let name = if host.starts_with('[') { host.split(']').next().unwrap_or("").trim_start_matches('[') } else { host.rsplit_once(':').map_or(host, |(h, _)| h) };
    let name = name.to_ascii_lowercase();
    name.parse::<IpAddr>().is_ok() || !name.contains('.') || name.ends_with(".local") || name.ends_with(".lan") || name.ends_with(".home.arpa") || name.ends_with(".ts.net")
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == COOKIE && !v.is_empty()).then(|| v.to_owned())
    })
}

/// A short name for a paired device from its browser's description ("iPad · Safari").
fn device_name(headers: &HeaderMap) -> String {
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let os = if ua.contains("iPad") {
        "iPad"
    } else if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("Android") {
        if ua.contains("Mobile") { "Android phone" } else { "Android tablet" }
    } else if ua.contains("Macintosh") {
        // iPadOS asks for desktop pages and says "Macintosh".
        "iPad or Mac"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("CrOS") {
        "Chromebook"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        "Device"
    };
    let browser = if ua.contains("Edg/") {
        "Edge"
    } else if ua.contains("SamsungBrowser") {
        "Samsung Internet"
    } else if ua.contains("Firefox") || ua.contains("FxiOS") {
        "Firefox"
    } else if ua.contains("Chrome") || ua.contains("CriOS") {
        "Chrome"
    } else if ua.contains("Safari") {
        "Safari"
    } else {
        "browser"
    };
    format!("{os} · {browser}")
}

/// What a paired device may open. Pages and their files are fine; the API only for showing
/// telemetry and pressing controls, never for changing the PC.
fn allowed_route(method: &Method, path: &str) -> bool {
    if !path.starts_with("/api/") {
        return method == Method::GET || method == Method::HEAD;
    }
    const READ: [&str; 25] = [
        "/api/flight", "/api/shiplog", "/api/shiplog/now",
        "/api/stats", "/api/stream", "/api/status", "/api/actions", "/api/layouts", "/api/session", "/api/background", "/api/background/info", "/api/copilot", "/api/squad", "/api/voice-log", "/api/ptt", "/api/passphrase", "/api/client", "/api/window", "/api/nav", "/api/nav/history", "/api/nav/explored", "/api/marks", "/api/kills", "/api/ship-look", "/api/ship-looks",
    ];
    const PRESS: [&str; 5] = ["/api/action", "/api/layouts/save", "/api/layouts/use", "/api/layouts/delete", "/api/voice-log/pick"];
    match *method {
        Method::GET | Method::HEAD => READ.contains(&path) || path.starts_with("/api/uex/") || path == "/api/trade" || path.starts_with("/api/trade/") || path.starts_with("/api/lists/") || path.starts_with("/api/blackbox/item/"),
        Method::POST => PRESS.contains(&path) || path.starts_with("/api/trade/") || path.starts_with("/api/lists/") || path.starts_with("/api/nav/"),
        _ => false,
    }
}

/// Private addresses of this PC that a tablet can use, best first: home Wi-Fi and wired
/// networks, then Tailscale (100.64.0.0/10).
pub fn lan_addresses() -> Vec<(Ipv4Addr, bool)> {
    let mut out: Vec<(Ipv4Addr, bool)> = Vec::new();
    for iface in if_addrs::get_if_addrs().unwrap_or_default() {
        if iface.is_loopback() {
            continue;
        }
        if let IpAddr::V4(ip) = iface.ip() {
            let o = ip.octets();
            let tailscale = o[0] == 100 && (64..128).contains(&o[1]);
            if (ip.is_private() || tailscale) && !out.iter().any(|(a, _)| *a == ip) {
                out.push((ip, tailscale));
            }
        }
    }
    let rank = |(ip, ts): &(Ipv4Addr, bool)| {
        let o = ip.octets();
        if *ts {
            3
        } else if o[0] == 192 && o[1] == 168 {
            0
        } else if o[0] == 10 {
            1
        } else {
            2
        }
    };
    out.sort_by_key(rank);
    out
}

/// A QR code of `text` as an SVG picture (dark on white, so phone cameras read it).
pub fn qr_svg(text: &str) -> Option<String> {
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M).ok()?;
    Some(code.render::<qrcode::render::svg::Color>().min_dimensions(240, 240).quiet_zone(true).dark_color(qrcode::render::svg::Color("#000000")).light_color(qrcode::render::svg::Color("#ffffff")).build())
}

impl Tablet {
    pub fn new(data_dir: &std::path::Path) -> Arc<Self> {
        let path = data_dir.join("tablet.json");
        let saved: Saved = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Arc::new(Self {
            path,
            inner: Mutex::new(Inner { saved, code: new_code(), wrong: 0, locked_until: None, task: None, running_port: None, error: None, seen: HashMap::new() }),
        })
    }

    fn save(&self, saved: &Saved) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(b) = serde_json::to_vec_pretty(saved) {
            let _ = std::fs::write(&self.path, b);
        }
    }

    pub fn enabled(&self) -> bool {
        self.inner.lock().unwrap().saved.enabled
    }

    pub fn port(&self) -> u16 {
        self.inner.lock().unwrap().saved.port
    }

    pub fn running_port(&self) -> Option<u16> {
        self.inner.lock().unwrap().running_port
    }

    /// The addresses a tablet can open, with the pairing code in the QR version.
    pub fn urls(&self) -> Vec<Value> {
        let (port, code) = {
            let i = self.inner.lock().unwrap();
            (i.running_port.unwrap_or(i.saved.port), i.code.clone())
        };
        lan_addresses()
            .into_iter()
            .map(|(ip, ts)| json!({ "url": format!("http://{ip}:{port}/"), "pairUrl": format!("http://{ip}:{port}/pair?code={code}"), "tailscale": ts }))
            .collect()
    }

    /// The settings page's view: on/off, code, addresses and paired devices.
    pub fn view(&self) -> Value {
        let urls = self.urls();
        let i = self.inner.lock().unwrap();
        let devices: Vec<Value> = i
            .saved
            .devices
            .iter()
            .map(|d| {
                let online = i.seen.get(&d.id).is_some_and(|t| t.elapsed() < ONLINE_FOR);
                json!({ "id": d.id, "name": d.name, "added": d.added, "lastSeen": d.last_seen, "online": online })
            })
            .collect();
        let locked = i.locked_until.is_some_and(|t| Instant::now() < t);
        json!({
            "enabled": i.saved.enabled,
            "running": i.task.is_some() && i.running_port.is_some(),
            "port": i.saved.port,
            "defaultPort": TABLET_PORT,
            "code": i.code,
            "locked": locked,
            "error": i.error,
            "urls": urls,
            "devices": devices,
        })
    }

    pub fn new_code(&self) {
        let mut i = self.inner.lock().unwrap();
        i.code = new_code();
        i.wrong = 0;
        i.locked_until = None;
    }

    pub fn set_port(&self, port: u16) -> Result<(), String> {
        if port < 1024 {
            return Err("Pick a port from 1024 to 65535.".into());
        }
        if port == 8642 || port == crate::squad::SQUAD_PORT {
            return Err(format!("Port {port} is used by the dashboard itself. Pick another (8644 is the usual one)."));
        }
        let mut i = self.inner.lock().unwrap();
        i.saved.port = port;
        let s = i.saved.clone();
        drop(i);
        self.save(&s);
        Ok(())
    }

    pub fn remove(&self, id: &str) {
        let mut i = self.inner.lock().unwrap();
        if id == "all" {
            i.saved.devices.clear();
        } else {
            i.saved.devices.retain(|d| d.id != id);
        }
        i.seen.retain(|k, _| k != id && id != "all");
        let s = i.saved.clone();
        drop(i);
        self.save(&s);
    }

    /// Opens the tablet door with this router (the dashboard's own, wrapped in the guard).
    /// Remembers that it's on, so it opens again when the app starts.
    pub async fn start(self: &Arc<Self>, router: Router) -> Result<u16, String> {
        self.stop_task();
        let port = self.port();
        let listener = match tokio::net::TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port)).await {
            Ok(l) => l,
            Err(e) => {
                let msg = if e.kind() == std::io::ErrorKind::AddrInUse {
                    format!("Port {port} is already in use by another program. Pick another port.")
                } else {
                    format!("Couldn't open port {port}: {e}")
                };
                let mut i = self.inner.lock().unwrap();
                i.error = Some(msg.clone());
                i.saved.enabled = true;
                let s = i.saved.clone();
                drop(i);
                self.save(&s);
                return Err(msg);
            }
        };
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        let guarded = router.layer(axum::middleware::from_fn_with_state(self.clone(), guard));
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, guarded.into_make_service_with_connect_info::<SocketAddr>()).await;
        });
        let mut i = self.inner.lock().unwrap();
        i.task = Some(task);
        i.running_port = Some(port);
        i.error = None;
        i.saved.enabled = true;
        i.code = new_code();
        i.wrong = 0;
        let s = i.saved.clone();
        drop(i);
        self.save(&s);
        println!("[tablet] tablet access on, port {port} (home network only, pairing needed)");
        Ok(port)
    }

    fn stop_task(&self) {
        let mut i = self.inner.lock().unwrap();
        if let Some(t) = i.task.take() {
            t.abort();
        }
        i.running_port = None;
    }

    /// Closes the tablet door. Paired devices stay paired for next time.
    pub fn stop(&self) {
        self.stop_task();
        let mut i = self.inner.lock().unwrap();
        i.saved.enabled = false;
        i.error = None;
        let s = i.saved.clone();
        drop(i);
        self.save(&s);
        println!("[tablet] tablet access off");
    }

    /// Stops the listener without changing the saved setting (the app is closing).
    pub fn shutdown(&self) {
        self.stop_task();
    }

    fn device_for(&self, token: &str) -> Option<String> {
        let h = hash(token);
        let mut i = self.inner.lock().unwrap();
        let id = i.saved.devices.iter().find(|d| d.token_hash == h)?.id.clone();
        let first_in_a_while = i.seen.get(&id).is_none_or(|t| t.elapsed() > Duration::from_secs(300));
        i.seen.insert(id.clone(), Instant::now());
        if first_in_a_while {
            let t = now_s();
            if let Some(d) = i.saved.devices.iter_mut().find(|d| d.id == id) {
                d.last_seen = t;
            }
            let s = i.saved.clone();
            drop(i);
            self.save(&s);
        }
        Some(id)
    }

    /// Checks a pairing code; on success adds the device and returns its new token.
    fn pair(&self, code: &str, name: String) -> Result<String, String> {
        let mut i = self.inner.lock().unwrap();
        if let Some(t) = i.locked_until {
            if Instant::now() < t {
                return Err("Too many wrong codes. Wait a minute, then use the new code shown in the app.".into());
            }
            i.locked_until = None;
        }
        let code = code.trim().replace([' ', '-'], "");
        if code.len() != 6 || code != i.code {
            i.wrong += 1;
            if i.wrong >= MAX_WRONG {
                i.wrong = 0;
                i.code = new_code();
                i.locked_until = Some(Instant::now() + LOCK_FOR);
                println!("[tablet] {MAX_WRONG} wrong pairing codes: paused for a minute, new code made");
            }
            return Err("That code isn't right. Check the code in the app on your PC (Tablet page).".into());
        }
        let token = hex(&rand::random::<[u8; 32]>());
        let id = hex(&rand::random::<[u8; 6]>());
        if i.saved.devices.len() >= 20 {
            i.saved.devices.sort_by_key(|d| d.last_seen.max(d.added));
            i.saved.devices.remove(0);
        }
        let t = now_s();
        i.saved.devices.push(Device { id: id.clone(), name: name.clone(), token_hash: hash(&token), added: t, last_seen: t });
        i.seen.insert(id, Instant::now());
        // A code works once: the next device needs the new one.
        i.code = new_code();
        i.wrong = 0;
        let s = i.saved.clone();
        drop(i);
        self.save(&s);
        println!("[tablet] paired: {name}");
        Ok(token)
    }
}

fn forbidden(msg: &str) -> Response {
    (StatusCode::FORBIDDEN, Json(json!({ "error": msg }))).into_response()
}

/// Runs before every request on the tablet door.
async fn guard(State(t): State<Arc<Tablet>>, req: Request, next: Next) -> Response {
    let peer = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    if !peer.is_some_and(allowed_peer) {
        // Not on the player's own network: nothing at all.
        return (StatusCode::FORBIDDEN, "Tablet access works only on your home network.").into_response();
    }
    if !allowed_host(req.headers()) {
        return (StatusCode::FORBIDDEN, "Open the dashboard by the PC's address, as shown in the app.").into_response();
    }
    let path = req.uri().path().to_owned();
    let method = req.method().clone();
    if path == "/pair" || path == "/pair/" {
        return match method {
            Method::GET => pair_page(&t, req.headers()),
            Method::POST => pair_submit(&t, req).await,
            _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
        };
    }
    let device = cookie_token(req.headers()).and_then(|tok| t.device_for(&tok));
    let Some(device) = device else {
        if path.starts_with("/api/") {
            return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "This device isn't paired. Open the dashboard address again to pair it." }))).into_response();
        }
        return redirect("/pair");
    };
    if !allowed_route(&method, &path) {
        return forbidden("Not available on a tablet. Use the app on your PC for this.");
    }
    let mut req = req;
    req.extensions_mut().insert(TabletClient { device });
    let mut res = next.run(req).await;
    res.headers_mut().insert(header::REFERRER_POLICY, header::HeaderValue::from_static("no-referrer"));
    res
}

fn redirect(to: &str) -> Response {
    (StatusCode::SEE_OTHER, [(header::LOCATION, to.to_owned()), (header::CACHE_CONTROL, "no-store".to_owned())]).into_response()
}

fn pair_page(t: &Tablet, headers: &HeaderMap) -> Response {
    // Already paired: straight to the Dashboard.
    if cookie_token(headers).and_then(|tok| t.device_for(&tok)).is_some() {
        return redirect("/dashboard/");
    }
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; form-action 'self'; frame-ancestors 'none'"),
        ],
        PAIR_HTML,
    )
        .into_response()
}

async fn pair_submit(t: &Arc<Tablet>, req: Request) -> Response {
    let headers = req.headers().clone();
    let json_body = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/json"));
    if !json_body {
        return forbidden("Forbidden");
    }
    let Ok(bytes) = axum::body::to_bytes(req.into_body(), 1024).await else { return forbidden("Bad request") };
    #[derive(Deserialize)]
    struct B {
        code: String,
    }
    let Ok(b) = serde_json::from_slice::<B>(&bytes) else { return forbidden("Bad request") };
    match t.pair(&b.code, device_name(&headers)) {
        Ok(token) => {
            let cookie = format!("{COOKIE}={token}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Strict");
            let mut res = Json(json!({ "ok": true, "next": "/dashboard/" })).into_response();
            res.headers_mut().insert(header::SET_COOKIE, header::HeaderValue::from_str(&cookie).unwrap());
            res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
            res
        }
        Err(msg) => (StatusCode::UNAUTHORIZED, Json(json!({ "error": msg }))).into_response(),
    }
}

/// Unused body type kept for clarity of the guard's signature.
#[allow(dead_code)]
type _B = Body;

const PAIR_HTML: &str = r##"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Pair this tablet · VerseLink</title>
<style>
  html,body{margin:0;height:100%;background:#05080d;color:#d9ecf7;font:16px/1.45 system-ui,-apple-system,Segoe UI,Roboto,sans-serif}
  body{display:grid;place-items:center;padding:20px;box-sizing:border-box;background:radial-gradient(ellipse at top,#0d2233,#05080d 70%)}
  .card{max-width:420px;width:100%;border:1px solid #1f4a63;background:#08121bcc;padding:26px 24px;clip-path:polygon(14px 0,100% 0,100% calc(100% - 14px),calc(100% - 14px) 100%,0 100%,0 14px)}
  .eyebrow{letter-spacing:.18em;text-transform:uppercase;font-size:12px;color:#4fd1ff}
  h1{margin:.2em 0 .4em;font-size:24px;letter-spacing:.04em;text-transform:uppercase}
  p{color:#9fbfd1;margin:.4em 0 1em}
  input{width:100%;box-sizing:border-box;font:600 34px/1 ui-monospace,Menlo,Consolas,monospace;letter-spacing:.35em;text-align:center;padding:14px 8px;background:#02060a;border:1px solid #2b6b8d;color:#e8f7ff;border-radius:0}
  input:focus{outline:2px solid #4fd1ff;outline-offset:1px}
  button{margin-top:14px;width:100%;padding:14px;font:700 17px system-ui,sans-serif;letter-spacing:.12em;text-transform:uppercase;background:#4fd1ff;color:#02121c;border:0;cursor:pointer;touch-action:manipulation}
  button:disabled{opacity:.5}
  .msg{min-height:1.4em;margin-top:12px;color:#ffb35c}
  .ok{color:#7dff9b}
  small{display:block;margin-top:16px;color:#6f8fa1}
</style></head>
<body><form class="card" id="f">
  <div class="eyebrow">VerseLink</div>
  <h1>Pair this tablet</h1>
  <p>Type the 6-digit code shown in the app on your PC, on its <b>Tablet</b> page. You only do this once on this device.</p>
  <input id="code" inputmode="numeric" autocomplete="one-time-code" pattern="[0-9 ]*" maxlength="7" placeholder="000000" aria-label="Pairing code" required>
  <button id="go">Pair</button>
  <div class="msg" id="msg" role="status"></div>
  <small>Works only on your home network. Your game data stays on your own devices.</small>
</form>
<script>
const f=document.getElementById("f"),c=document.getElementById("code"),m=document.getElementById("msg"),b=document.getElementById("go");
async function pair(code){
  b.disabled=true;m.className="msg";m.textContent="Pairing…";
  try{
    const r=await fetch("/pair",{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({code})});
    const v=await r.json().catch(()=>({}));
    if(r.ok){m.className="msg ok";m.textContent="Paired. Opening the Dashboard…";location.replace(v.next||"/dashboard/");return;}
    m.textContent=v.error||"Pairing didn't work.";
  }catch(e){m.textContent="Can't reach the PC. Is the app still running?";}
  b.disabled=false;
}
f.addEventListener("submit",e=>{e.preventDefault();pair(c.value)});
// Opened from the QR code: the code is in the address, so pair straight away and tidy the address.
const q=new URLSearchParams(location.search).get("code");
if(q){history.replaceState(null,"","/pair");c.value=q;pair(q);}else c.focus();
</script></body></html>"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_for_tablets() {
        assert!(allowed_route(&Method::GET, "/dashboard/"));
        assert!(allowed_route(&Method::GET, "/api/stream"));
        assert!(allowed_route(&Method::POST, "/api/action"));
        assert!(!allowed_route(&Method::POST, "/api/passphrase"));
        assert!(!allowed_route(&Method::POST, "/api/update/install"));
        assert!(!allowed_route(&Method::GET, "/api/gallery"));
        assert!(!allowed_route(&Method::GET, "/api/pins"));
        assert!(!allowed_route(&Method::GET, "/api/pins/picture/1"));
        assert!(!allowed_route(&Method::POST, "/api/pins/discord"));
        assert!(allowed_route(&Method::GET, "/api/ship-look"));
        assert!(allowed_route(&Method::GET, "/api/marks") && !allowed_route(&Method::POST, "/api/marks/key"));
        assert!(!allowed_route(&Method::POST, "/api/ship-looks"));
        assert!(!allowed_route(&Method::GET, "/api/tablet"));
        assert!(allowed_route(&Method::GET, "/api/blackbox/item/1"));
        assert!(!allowed_route(&Method::GET, "/api/blackbox/video/1"));
        assert!(!allowed_route(&Method::POST, "/api/blackbox/open"));
        assert!(!allowed_route(&Method::POST, "/api/shiplog/reset"));
        assert!(!allowed_route(&Method::POST, "/api/tablet/on"));
        assert!(!allowed_route(&Method::POST, "/api/boost/on"));
        assert!(!allowed_route(&Method::GET, "/api/org"));
        assert!(!allowed_route(&Method::POST, "/dashboard/"));
    }

    #[test]
    fn peers_and_hosts() {
        assert!(allowed_peer("192.168.1.20".parse().unwrap()));
        assert!(allowed_peer("10.0.0.5".parse().unwrap()));
        assert!(allowed_peer("100.101.2.3".parse().unwrap()));
        assert!(allowed_peer("fe80::1".parse().unwrap()));
        assert!(!allowed_peer("8.8.8.8".parse().unwrap()));
        assert!(!allowed_peer("100.200.1.1".parse().unwrap()));
        let h = |v: &str| {
            let mut m = HeaderMap::new();
            m.insert(header::HOST, v.parse().unwrap());
            allowed_host(&m)
        };
        assert!(h("192.168.1.5:8644"));
        assert!(h("[fe80::1]:8644"));
        assert!(h("gaming-pc:8644"));
        assert!(h("gaming-pc.local:8644"));
        assert!(!h("evil.example.com:8644"));
    }

    #[test]
    fn pairing_codes_work_once_and_lock_after_wrong_tries() {
        let dir = std::env::temp_dir().join(format!("scdash-tab-{}-{}", std::process::id(), rand::random::<u32>()));
        let t = Tablet::new(&dir);
        let code = t.inner.lock().unwrap().code.clone();
        let tok = t.pair(&code, "iPad · Safari".into()).unwrap();
        assert!(t.device_for(&tok).is_some());
        assert!(t.pair(&code, "x".into()).is_err(), "a code works once");
        for _ in 0..MAX_WRONG {
            let _ = t.pair("000000x", "x".into());
        }
        let fresh = t.inner.lock().unwrap().code.clone();
        assert!(t.pair(&fresh, "x".into()).is_err(), "locked for a minute");
        // Saved: the device is still paired after a restart.
        let t2 = Tablet::new(&dir);
        assert!(t2.device_for(&tok).is_some());
        t2.remove("all");
        assert!(t2.device_for(&tok).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn qr_is_svg() {
        let s = qr_svg("http://192.168.1.5:8644/pair?code=123456").unwrap();
        assert!(s.contains("<svg"));
    }
}
