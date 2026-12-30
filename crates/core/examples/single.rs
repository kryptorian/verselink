//! Tries out "one copy at a time" without the desktop window: this program acts as the app.
//! Rename it to VerseLink.exe and put any scdash.exe next to it.
//!   single DATA_DIR          start like the app does
//!   single DATA_DIR old      act as a version up to 0.4.189 (no lock, any port when 8642 is taken)
//!   single DATA_DIR stuck    take the lock and never answer
use scdash_core::{single, start, Mode, Options};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::PathBuf::from(&args[0]);
    let kind = args.get(1).map(String::as_str).unwrap_or("");
    let me = std::process::id();
    if kind != "old" && !single::only_copy(&dir) {
        println!("{me} ends: another copy stays");
        return;
    }
    if kind == "stuck" {
        println!("{me} is stuck");
        std::future::pending::<()>().await;
    }
    let opts = Options { mode: Mode::Mock, data_dir: dir.clone(), config_path: dir.join("config.json"), ..Options::default() };
    let running = match start(opts.clone()).await {
        Ok(r) => r,
        Err(_) => start(Options { port: 0, ..opts }).await.unwrap(),
    };
    running.window_attach();
    if kind != "old" {
        single::serving(&dir, running.addr.port());
    }
    println!("{me} runs on port {}", running.addr.port());
    let mut events = running.subscribe();
    loop {
        match events.recv().await {
            Ok(e) if e.kind == "window_show" => println!("{me} shows its window"),
            Ok(e) if e.kind == "window_quit" => break,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            _ => {}
        }
    }
    running.stop().await;
    println!("{me} quit normally");
}
