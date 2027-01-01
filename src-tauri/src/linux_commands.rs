//! Commands for an app that's already running, so the player can put them on any key in the
//! desktop's own keyboard shortcuts (the only way for keys on some Wayland setups), and get the
//! window back on desktops without a tray.
const HELP: &str = "\
VerseLink

  sc-telemetry-dashboard                  start the app, or show its window if it's running
  sc-telemetry-dashboard --mock           start with the scripted demo journey, no game needed

For the running app (put these on keys in your desktop's keyboard shortcuts):
  sc-telemetry-dashboard --overlays       show or hide the overlays over the game
  sc-telemetry-dashboard --move-overlays  unlock the overlays to move them, or lock them again
  sc-telemetry-dashboard --talk           push-to-talk: listen for one command
  sc-telemetry-dashboard --quit           quit the app";

/// Handles a command and ends the program, or returns so the app starts.
pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    if has("--help") || has("-h") {
        println!("{HELP}");
        std::process::exit(0);
    }
    let sent = if has("--talk") {
        post("/api/ptt/press", "{}").map(|_| ())
    } else if has("--overlays") {
        flip("enabled", "enable")
    } else if has("--move-overlays") {
        flip("editing", "edit")
    } else if has("--quit") {
        post("/api/window", r#"{"quit":true}"#).map(|_| ())
    } else if !args.is_empty() || post("/api/window", r#"{"show":true}"#).is_none() {
        return;
    } else {
        std::process::exit(0);
    };
    if sent.is_none() {
        eprintln!("VerseLink isn't running.");
        std::process::exit(1);
    }
    std::process::exit(0);
}

fn flip(field: &str, action: &str) -> Option<()> {
    let now: serde_json::Value = serde_json::from_str(&request("GET", "/api/ingame", "")?).ok()?;
    post(&format!("/api/ingame/{action}"), &serde_json::json!({ "on": now[field] != true }).to_string()).map(|_| ())
}

fn post(path: &str, body: &str) -> Option<String> {
    request("POST", path, body)
}

/// One request to the app on this PC. None if it isn't running or refused.
fn request(method: &str, path: &str, body: &str) -> Option<String> {
    let port = scdash_core::single::running_port(&scdash_core::Options::default().data_dir);
    scdash_core::single::request(port, method, path, body)
}
