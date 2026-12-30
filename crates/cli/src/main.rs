//! VerseLink, headless: serves the dashboard at http://127.0.0.1:8642/ for a browser.
use std::{net::IpAddr, path::PathBuf, process::ExitCode};

use scdash_core::{start, Mode, Options};

const HELP: &str = "\
VerseLink

  scdash                      live game at 127.0.0.1:2942 (paste the passphrase in the page,
                              or set SC_TELEMETRY_PASSPHRASE)
  scdash --mock               scripted demo journey, no game needed
  scdash --replay FILE        replay a recording (.jsonl from --record, or an SDK capture file)
  scdash --record FILE        also save every frame to FILE (JSON lines)
  scdash --make-update-manifest ZIP VERSION URL [NOTES]
                              print a latest.json for publishing ZIP (downloadable at URL)

Options: --port 8642  --host 127.0.0.1  --game 127.0.0.1:2942  --speed 1  --start SECONDS  --no-loop";

fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut i = 0;
    let value = |i: &mut usize, name: &str| -> Result<String, String> {
        *i += 1;
        args.get(*i).cloned().ok_or(format!("{name} needs a value"))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--mock" => o.mode = Mode::Mock,
            "--replay" => o.mode = Mode::Replay(PathBuf::from(value(&mut i, "--replay")?)),
            "--record" => o.record = Some(PathBuf::from(value(&mut i, "--record")?)),
            "--port" => o.port = value(&mut i, "--port")?.parse().map_err(|_| "--port needs a number")?,
            "--host" => o.host = value(&mut i, "--host")?.parse::<IpAddr>().map_err(|_| "--host needs an IP address")?,
            "--game" => o.game = value(&mut i, "--game")?,
            "--speed" => o.speed = value(&mut i, "--speed")?.parse().map_err(|_| "--speed needs a number")?,
            "--start" => o.start_s = value(&mut i, "--start")?.parse().map_err(|_| "--start needs a number")?,
            "--no-loop" => o.looping = false,
            "--help" | "-h" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("Unknown option {other}. Try --help.")),
        }
        i += 1;
    }
    o.passphrase = std::env::var("SC_TELEMETRY_PASSPHRASE").ok();
    Ok(o)
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--make-update-manifest") {
        let [_, zip, version, url, rest @ ..] = args.as_slice() else {
            eprintln!("Usage: scdash --make-update-manifest ZIP VERSION URL [NOTES]");
            return ExitCode::from(2);
        };
        let bytes = match std::fs::read(zip) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("Can't read {zip}: {e}");
                return ExitCode::FAILURE;
            }
        };
        let m = scdash_core::update::make_manifest(&bytes, version, url, &rest.join(" "));
        println!("{}", serde_json::to_string_pretty(&m).unwrap());
        return ExitCode::SUCCESS;
    }
    let opts = match parse(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    match start(opts).await {
        Ok(running) => {
            let a = running.addr;
            let shown = if a.ip().is_unspecified() { format!("localhost:{}", a.port()) } else { a.to_string() };
            println!("SC dashboard: http://{shown}/");
            let mut events = running.subscribe();
            let restart = async move {
                loop {
                    match events.recv().await {
                        Ok(ev) if ev.kind == "restart" => break,
                        Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                        Err(_) => std::future::pending::<()>().await,
                    }
                }
            };
            tokio::select! {
                _ = restart => {
                    // An update was installed: start the new version with the same options.
                    running.stop().await;
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe).args(&args).spawn();
                    }
                    return ExitCode::SUCCESS;
                }
                _ = tokio::signal::ctrl_c() => {}
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
