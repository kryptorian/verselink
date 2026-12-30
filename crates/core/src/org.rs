//! Typed status: what a player types or picks, shared with a squad session or posted to their
//! org's Discord channel through a webhook. Nothing here reads telemetry: the SDK licence (§5)
//! keeps telemetry on the player's PC, so only text the player entered ever leaves it.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const ACTIVITIES: &[&str] = &[
    "Available / LFG", "Mining", "Trading / Hauling", "Salvage", "Bounty hunting", "Missions", "Exploring",
    "Escort / Security", "Medical / Rescue", "Refuelling / Repair", "Racing", "Social / Hangout", "AFK", "Offline",
];
pub const LOOKING_FOR: &[&str] = &["", "Crew", "Escort", "Gunners", "Pilot", "Medic", "Cargo partner", "Anyone"];
/// Picked by the player by hand. Never filled in from the game's vitals.
pub const CONDITIONS: &[&str] = &["", "OK", "Injured", "Need medic", "Need food & water", "Downed"];

const POST_GAP: Duration = Duration::from_secs(10);

/// Collapses whitespace, trims and cuts to `n` characters.
pub fn clip(s: &str, n: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(n).collect()
}

/// A status as the page sends it. Every field is something the player typed or picked.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StatusInput {
    pub name: String,
    pub handle: String,
    pub org: String,
    pub activity: String,
    pub note: String,
    pub looking_for: String,
    pub condition: String,
    pub meet_at: String,
}

/// A checked status.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub activity: String,
    pub note: String,
    pub looking_for: String,
    pub condition: String,
    pub meet_at: String,
}

impl StatusInput {
    pub fn clean(&self) -> Result<Status, String> {
        if !ACTIVITIES.contains(&self.activity.as_str()) {
            return Err("Pick an activity.".into());
        }
        if !LOOKING_FOR.contains(&self.looking_for.as_str()) {
            return Err("Unknown 'looking for' value.".into());
        }
        if !CONDITIONS.contains(&self.condition.as_str()) {
            return Err("Unknown condition.".into());
        }
        Ok(Status {
            activity: self.activity.clone(),
            note: clip(&self.note, 300),
            looking_for: self.looking_for.clone(),
            condition: self.condition.clone(),
            meet_at: clip(&self.meet_at, 80),
        })
    }
}

/// Settings kept on this PC only. The webhook URL is a secret of the org: never logged.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discord_webhook: Option<String>,
    /// A channel of its own for places with pictures; without it they go to the one above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub places_webhook: Option<String>,
    #[serde(default)]
    pub copilot: crate::copilot::CopilotSettings,
    /// Where new versions are posted (address of latest.json). Empty: no update checks.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub update_url: String,
    /// Our squad relay, and its key if it has one. Empty: squads connect directly.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub relay_url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub relay_key: String,
    /// Folder to look in for downloaded app zips. Empty: the Downloads folder.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub update_folder: String,
    /// Dashboard page layouts the player saved (panel order, collapsed, hidden, wide).
    #[serde(default)]
    pub dashboard: DashboardLayouts,
    /// The game's ScreenShots folder, if the player picked one (else it is looked for).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub gallery_folder: String,
    /// Dashboard background picked from the Gallery.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<crate::gallery::Background>,
    /// Black box: what is saved, and which recorder's videos to show next to a replay.
    #[serde(default)]
    pub blackbox: crate::clips::Settings,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DashboardLayouts {
    pub active: String,
    pub profiles: std::collections::BTreeMap<String, DashboardLayout>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DashboardLayout {
    pub order: Vec<String>,
    pub collapsed: Vec<String>,
    pub hidden: Vec<String>,
    pub wide: Vec<String>,
    /// Panel sizes the player dragged: width in grid columns, height in pixels (0 = automatic).
    pub sizes: std::collections::BTreeMap<String, PanelSize>,
    /// Free placement (0.4.9+): column and width in 1/24ths of the width, top and height in
    /// 10 px rows.
    pub pos: std::collections::BTreeMap<String, PanelPos>,
    /// Panels showing their full detail page, with the size they had before (to go back).
    pub full: std::collections::BTreeMap<String, PanelPos>,
    /// Where every panel was before the first one went full, to put them back afterwards.
    #[serde(rename = "beforeFull")]
    pub before_full: std::collections::BTreeMap<String, PanelPos>,
    /// The player's own arrangement of game control buttons (0.4.13+); empty = the standard one.
    /// Only says where buttons sit: each button still sends one action per press.
    pub controls: Vec<ControlGroup>,
    /// The player's panel priorities for "Arrange" (0.4.16+): most important first, with a size.
    pub arrange: Vec<ArrangeItem>,
    /// Layout format (0.4.72+): 2 or 3 = the console layout. 0 = older.
    pub v: u8,
    /// Which set the fields above hold: "fly", "walk", "fly-tall" or "walk-tall" (0.4.72+).
    pub cur: String,
    /// Panels kept in the More panel (they open over the view).
    pub docked: Vec<String>,
    /// The panel the Contract panel replaced while a contract runs.
    #[serde(rename = "autoSwap", skip_serializing_if = "Option::is_none")]
    pub auto_swap: Option<AutoSwap>,
    /// Grid layout (0.4.100+): 0 = the player's own places, 2 to 4 = columns, 9 = automatic.
    pub grid: u8,
    /// The other Flight / On foot / tall layouts, waiting while another one shows.
    pub sets: std::collections::BTreeMap<String, LayoutSet>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AutoSwap {
    pub victim: String,
    pub pos: Option<PanelPos>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LayoutSet {
    pub pos: std::collections::BTreeMap<String, PanelPos>,
    pub hidden: Vec<String>,
    pub collapsed: Vec<String>,
    pub docked: Vec<String>,
    #[serde(rename = "autoSwap", skip_serializing_if = "Option::is_none")]
    pub auto_swap: Option<AutoSwap>,
    pub grid: u8,
}

const SET_NAMES: [&str; 4] = ["fly", "walk", "fly-tall", "walk-tall"];

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ArrangeItem {
    pub id: String,
    /// "large", "medium", "small" or "hidden".
    pub size: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ControlGroup {
    pub title: String,
    pub items: Vec<String>,
}

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PanelPos {
    pub x: u8,
    pub y: u16,
    pub w: u8,
    pub h: u16,
}

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PanelSize {
    pub cols: u8,
    pub h: u32,
}

impl DashboardLayout {
    /// Panel ids are short lowercase words; at most 40 of them per list.
    pub fn valid(&self) -> bool {
        let id_ok = |id: &String| !id.is_empty() && id.len() <= 20 && id.chars().all(|c| c.is_ascii_lowercase() || c == '-');
        let pos_ok = |m: &std::collections::BTreeMap<String, PanelPos>| {
            m.len() <= 40 && m.iter().all(|(id, p)| id_ok(id) && (1..=24).contains(&p.w) && p.x as u16 + p.w as u16 <= 24 && p.y <= 5000 && (1..=1000).contains(&p.h))
        };
        let list_ok = |l: &Vec<String>| l.len() <= 40 && l.iter().all(id_ok);
        let swap_ok = |a: &Option<AutoSwap>| a.as_ref().map_or(true, |a| id_ok(&a.victim));
        (self.cur.is_empty() || SET_NAMES.contains(&self.cur.as_str()))
            && list_ok(&self.docked)
            && swap_ok(&self.auto_swap)
            && self.sets.len() <= 4
            && self.sets.iter().all(|(k, s)| SET_NAMES.contains(&k.as_str()) && pos_ok(&s.pos) && list_ok(&s.hidden) && list_ok(&s.collapsed) && list_ok(&s.docked) && swap_ok(&s.auto_swap))
            && [&self.order, &self.collapsed, &self.hidden, &self.wide].iter().all(|l| l.len() <= 40 && l.iter().all(id_ok))
            && self.sizes.len() <= 40
            && self.sizes.iter().all(|(id, s)| id_ok(id) && (1..=6).contains(&s.cols) && s.h <= 3000)
            && self.full.len() <= 40
            && self.full.keys().all(id_ok)
            && self.before_full.len() <= 40
            && self.before_full.keys().all(id_ok)
            && self.pos.len() <= 40
            && self.pos.iter().all(|(id, p)| id_ok(id) && (1..=24).contains(&p.w) && p.x as u16 + p.w as u16 <= 24 && p.y <= 5000 && (1..=1000).contains(&p.h))
            && self.arrange.len() <= 40
            && self.arrange.iter().all(|a| id_ok(&a.id) && matches!(a.size.as_str(), "large" | "medium" | "small" | "hidden"))
            && self.controls.len() <= 20
            && self.controls.iter().all(|g| {
                g.title.chars().count() <= 40
                    && !g.title.chars().any(char::is_control)
                    && g.items.len() <= 60
                    && g.items.iter().all(|a| !a.is_empty() && a.len() <= 64 && a.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
            })
    }
}

/// A profile name: 1 to 40 characters, no control characters.
pub fn valid_profile_name(n: &str) -> bool {
    let n = n.trim();
    !n.is_empty() && n.chars().count() <= 40 && !n.chars().any(char::is_control)
}

/// Where config.json lives: the OS config folder (on Windows %APPDATA%\sc-telemetry-dashboard).
pub fn default_config_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("sc-telemetry-dashboard").join("config.json")
}

pub fn read_config(path: &Path) -> Config {
    let Some(raw) = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { return Config::default() };
    let mut cfg: Config = serde_json::from_value(raw.clone()).unwrap_or_default();
    // Until 0.4.106 the G-force warning had its own two settings. 6 G was the standard before that,
    // which any hard turn reaches, so an old 6 isn't kept.
    let old = |k: &str| raw.pointer(&format!("/copilot/{k}")).and_then(|v| v.as_f64());
    let hold = old("gHold");
    for (id, v) in [("g", old("gWarn").filter(|g| hold.is_some() || *g != 6.0)), ("g_hold", hold)] {
        if let Some(v) = v {
            cfg.copilot.alerts.limits.0.entry(id.into()).or_insert(v);
        }
    }
    cfg.copilot.alerts.limits = cfg.copilot.alerts.limits.cleaned().unwrap_or_default();
    cfg
}

pub fn write_config(path: &Path, cfg: &Config) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't save settings: {e}"))?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(cfg).unwrap()).map_err(|e| format!("Couldn't save settings: {e}"))
}

/// Only real Discord webhook URLs are accepted, so the app can't be used to post anywhere else.
pub fn validate_webhook(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    let host_ok = matches!(u.host_str(), Some("discord.com" | "discordapp.com" | "ptb.discord.com" | "canary.discord.com"));
    let segs: Vec<&str> = u.path().split('/').collect();
    let path_ok = segs.len() == 5
        && segs[0].is_empty()
        && segs[1] == "api"
        && segs[2] == "webhooks"
        && !segs[3].is_empty()
        && segs[3].bytes().all(|b| b.is_ascii_digit())
        && !segs[4].is_empty()
        && segs[4].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    u.scheme() == "https" && host_ok && path_ok && u.port().is_none() && u.username().is_empty()
}

pub fn set_webhook(path: &Path, url: &str) -> Result<(), String> {
    let mut cfg = read_config(path);
    cfg.discord_webhook = webhook_of(url)?;
    write_config(path, &cfg)
}

/// The channel for places with pictures; empty: the same as for status posts.
pub fn set_places_webhook(path: &Path, url: &str) -> Result<(), String> {
    let mut cfg = read_config(path);
    cfg.places_webhook = webhook_of(url)?;
    write_config(path, &cfg)
}

fn webhook_of(url: &str) -> Result<Option<String>, String> {
    let url = url.trim();
    if url.is_empty() {
        return Ok(None);
    }
    if !validate_webhook(url) {
        return Err("That isn't a Discord webhook URL. In Discord: channel settings › Integrations › Webhooks › Copy Webhook URL.".into());
    }
    Ok(Some(url.to_owned()))
}

/// The Discord message, built only from what the player typed. Mentions are off so a status can't ping @everyone.
pub fn build_payload(input: &StatusInput) -> Result<Value, String> {
    let name = clip(&input.name, 40);
    if name.is_empty() {
        return Err("Enter your handle first.".into());
    }
    let s = input.clean()?;
    let mut fields = vec![json!({ "name": "Activity", "value": s.activity, "inline": true })];
    if !s.condition.is_empty() {
        fields.push(json!({ "name": "Condition", "value": s.condition, "inline": true }));
    }
    if !s.looking_for.is_empty() {
        fields.push(json!({ "name": "Looking for", "value": s.looking_for, "inline": true }));
    }
    if !s.meet_at.is_empty() {
        fields.push(json!({ "name": "Meet at", "value": s.meet_at, "inline": false }));
    }
    let color = match s.activity.as_str() {
        "Available / LFG" => 0x5be49b,
        "AFK" => 0x7f8ea3,
        "Offline" => 0x4b5869,
        _ if matches!(s.condition.as_str(), "Injured" | "Need medic" | "Downed") => 0xff4d5e,
        _ => 0x4fd1ff,
    };
    let org = clip(&input.org, 60);
    let mut embed = json!({
        "title": format!("{name} · {}", s.activity),
        "color": color,
        "fields": fields,
        "footer": { "text": "Posted by the player from VerseLink (typed status, not game data)" },
        "timestamp": now_rfc3339(),
    });
    if !s.note.is_empty() {
        embed["description"] = json!(s.note);
    }
    Ok(json!({
        "username": if org.is_empty() { "Org status".to_owned() } else { org },
        "allowed_mentions": { "parse": [] },
        "embeds": [embed],
    }))
}

/// A place with its picture: the name and planet the player typed, the description, and the `/showlocation`
/// position with a code for VerseLink. Nothing from telemetry, so no height.
pub fn place_payload(p: &crate::nav::Shared, about: &str) -> Value {
    let mut fields = vec![json!({ "name": "Position (/showlocation)", "value": format!("x {:.0}  y {:.0}  z {:.0}", p.pos.x, p.pos.y, p.pos.z), "inline": false })];
    if !p.body.is_empty() {
        fields.insert(0, json!({ "name": if p.space { "Star system" } else { "Planet or moon" }, "value": p.body, "inline": true }));
    }
    fields.push(json!({ "name": "Code for VerseLink (Exploration › Add shared spots)", "value": format!("```{}```", p.code()), "inline": false }));
    let mut embed = json!({
        "title": p.name, "color": 0x3fe0ff, "fields": fields,
        "image": { "url": "attachment://place.jpg" },
        "footer": { "text": "Posted by the player from VerseLink" },
        "timestamp": now_rfc3339(),
    });
    if !about.is_empty() {
        embed["description"] = json!(about);
    }
    json!({ "username": "VerseLink", "allowed_mentions": { "parse": [] }, "embeds": [embed] })
}

fn now_rfc3339() -> String {
    // Seconds since the epoch to a UTC timestamp, without a date crate.
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Posts typed statuses to Discord, at most one every ten seconds.
pub struct Discord {
    pub config_path: PathBuf,
    client: reqwest::Client,
    last_post: Mutex<Option<Instant>>,
}

impl Discord {
    pub fn new(config_path: PathBuf) -> Self {
        let client = reqwest::Client::builder().timeout(Duration::from_secs(10)).build().expect("HTTP client");
        Self { config_path, client, last_post: Mutex::new(None) }
    }

    pub fn configured(&self) -> bool {
        read_config(&self.config_path).discord_webhook.is_some()
    }

    pub async fn post(&self, input: &StatusInput) -> Result<(), String> {
        let webhook = read_config(&self.config_path).discord_webhook;
        let payload = build_payload(input)?;
        self.send(webhook, |r| r.json(&payload)).await
    }

    /// A place with its picture; `own`: in the channel for places, if there is one.
    pub async fn post_place(&self, place: &crate::nav::Shared, about: &str, jpeg: Vec<u8>, own: bool) -> Result<(), String> {
        let cfg = read_config(&self.config_path);
        let webhook = if own { cfg.places_webhook } else { cfg.discord_webhook };
        let picture = reqwest::multipart::Part::bytes(jpeg).file_name("place.jpg").mime_str("image/jpeg").map_err(|e| e.to_string())?;
        let form = reqwest::multipart::Form::new().text("payload_json", place_payload(place, about).to_string()).part("files[0]", picture);
        self.send(webhook, |r| r.multipart(form).timeout(Duration::from_secs(60))).await
    }

    async fn send(&self, webhook: Option<String>, fill: impl FnOnce(reqwest::RequestBuilder) -> reqwest::RequestBuilder) -> Result<(), String> {
        let webhook = webhook.ok_or("Add your org's Discord webhook first.")?;
        // Tests answer in Discord's place on this PC.
        if !validate_webhook(&webhook) && !(cfg!(test) && webhook.starts_with("http://127.0.0.1:")) {
            return Err("The saved webhook isn't a Discord webhook URL. Set it again.".into());
        }
        if self.last_post.lock().unwrap().is_some_and(|t| t.elapsed() < POST_GAP) {
            return Err("Wait a few seconds between posts.".into());
        }
        let res = fill(self.client.post(format!("{webhook}?wait=true"))).send().await.map_err(|_| "Couldn't reach Discord. Check your internet connection.".to_owned())?;
        if !res.status().is_success() {
            return Err(format!("Discord answered {}. Check the webhook still exists.", res.status().as_u16()));
        }
        *self.last_post.lock().unwrap() = Some(Instant::now());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_place_goes_out_as_text_and_picture() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let app = axum::Router::new().route("/hook", axum::routing::post(async move |h: axum::http::HeaderMap, b: axum::body::Bytes| {
            tx.send((h["content-type"].to_str().unwrap().to_owned(), String::from_utf8_lossy(&b).into_owned())).unwrap();
        }));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let path = std::env::temp_dir().join(format!("scdash-place-{}.json", rand::random::<u32>()));
        std::fs::write(&path, json!({ "placesWebhook": format!("http://{}/hook", l.local_addr().unwrap()) }).to_string()).unwrap();
        tokio::spawn(async move { axum::serve(l, app).await });
        let mut n = crate::nav::Nav::load(None);
        n.fix(crate::nav::Pos { x: 1.0, y: 2.0, z: 3.0 }, "", "Daymar", true, 1_000);
        let id = n.save("", "cave", "").unwrap().id;
        let place = n.share(id, "Lake", "").unwrap();
        let d = Discord::new(path.clone());
        d.post_place(&place, "Pines.", b"JPEGDATA".to_vec(), true).await.unwrap();
        let (kind, body) = rx.recv().await.unwrap();
        assert!(kind.starts_with("multipart/form-data; boundary="));
        assert!(body.contains("name=\"payload_json\"") && body.contains("\"Lake\"") && body.contains("Pines."), "{body}");
        assert!(body.contains("name=\"files[0]\"; filename=\"place.jpg\"") && body.contains("Content-Type: image/jpeg\r\n\r\nJPEGDATA"), "{body}");
        // One at a time, and not without a channel.
        assert!(d.post_place(&place, "", vec![], true).await.is_err());
        assert!(d.post_place(&place, "", vec![], false).await.unwrap_err().contains("webhook"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_place_post_has_only_what_the_player_shares() {
        let mut n = crate::nav::Nav::load(None);
        n.fix(crate::nav::Pos { x: 1234.4, y: -5.6, z: 7e9 }, "Kudre Ore", "Daymar", true, 1_000);
        let id = n.save("", "cave", "").unwrap().id;
        let p = place_payload(&n.share(id, "Dark @everyone cave", "").unwrap(), "A cave.");
        let t = p.to_string();
        assert!(!t.contains("Kudre") && !t.contains("Daymar") && t.contains("x 1234  y -6  z 7000000000") && t.contains("VD1-"), "{t}");
        assert_eq!(p["allowed_mentions"]["parse"], json!([]));
        assert_eq!(p["embeds"][0]["image"]["url"], "attachment://place.jpg");
    }

    #[test]
    fn only_discord_webhooks_are_accepted() {
        assert!(validate_webhook("https://discord.com/api/webhooks/123456/abc-DEF_9"));
        assert!(validate_webhook("https://canary.discord.com/api/webhooks/1/x"));
        assert!(!validate_webhook("http://discord.com/api/webhooks/123456/abc"));
        assert!(!validate_webhook("https://discord.com.evil.example/api/webhooks/1/x"));
        assert!(!validate_webhook("https://discord.com/api/webhooks/abc/x"));
        assert!(!validate_webhook("https://discord.com/api/webhooks/1/x/extra"));
        assert!(!validate_webhook("https://discord.com:8443/api/webhooks/1/x"));
        assert!(!validate_webhook("not a url"));
    }

    #[test]
    fn payload_is_typed_status_with_mentions_off() {
        let input = StatusInput { name: "  Pilot  ".into(), activity: "Mining".into(), note: "@everyone  hi".into(), condition: "Need medic".into(), meet_at: "Lorville".into(), ..Default::default() };
        let p = build_payload(&input).unwrap();
        assert_eq!(p["allowed_mentions"]["parse"], json!([]));
        assert_eq!(p["embeds"][0]["title"], "Pilot · Mining");
        assert_eq!(p["embeds"][0]["description"], "@everyone hi");
        assert_eq!(p["embeds"][0]["fields"].as_array().unwrap().len(), 3);
        assert!(build_payload(&StatusInput { name: "x".into(), activity: "Hacking".into(), ..Default::default() }).is_err());
        assert!(build_payload(&StatusInput { activity: "Mining".into(), ..Default::default() }).is_err());
        assert!(StatusInput { activity: "Mining".into(), condition: "Dead-ish".into(), ..Default::default() }.clean().is_err());
    }

    #[test]
    fn timestamp_format() {
        let t = now_rfc3339();
        assert_eq!(t.len(), 20);
        assert!(t.starts_with("20"));
    }

    #[test]
    fn webhook_is_saved_and_cleared() {
        let dir = std::env::temp_dir().join(format!("scdash-test-{}", std::process::id()));
        let path = dir.join("config.json");
        assert!(set_webhook(&path, "https://example.com/hook").is_err());
        set_webhook(&path, "https://discord.com/api/webhooks/1/abc").unwrap();
        assert!(read_config(&path).discord_webhook.is_some());
        set_webhook(&path, "").unwrap();
        assert!(read_config(&path).discord_webhook.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod console_layout_tests {
    use super::*;

    #[test]
    fn console_fields_survive_a_save() {
        let j = r#"{"v":3,"cur":"walk-tall","grid":3,"docked":["squad"],"autoSwap":{"victim":"squad","pos":{"x":18,"y":30,"w":6,"h":12}},
            "sets":{"fly":{"pos":{"ship":{"x":0,"y":0,"w":10,"h":52}},"hidden":[],"collapsed":[],"docked":["systems"],"autoSwap":null,"grid":9}}}"#;
        let l: DashboardLayout = serde_json::from_str(j).unwrap();
        assert!(l.valid());
        let back: DashboardLayout = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back.v, 3);
        assert_eq!(back.cur, "walk-tall");
        assert_eq!(back.docked, vec!["squad"]);
        assert_eq!(back.auto_swap.unwrap().victim, "squad");
        assert_eq!(back.sets["fly"].docked, vec!["systems"]);
        let bad: DashboardLayout = serde_json::from_str(r#"{"cur":"space"}"#).unwrap();
        assert!(!bad.valid());
    }
}
