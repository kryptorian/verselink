//! Live mode against the SDK's fake game server: passphrase, stream, actions.
use std::time::Duration;

use reqwest::Client;
use scdash_core::{start, Mode, Options};
use serde_json::{json, Value};

async fn wait_for_state(c: &Client, base: &str, want: &str) -> Value {
    for _ in 0..100 {
        let s: Value = c.get(format!("{base}/api/status")).send().await.unwrap().json().await.unwrap();
        if s["state"] == want {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("status never became {want}");
}

#[tokio::test]
async fn live_game_through_the_sdk_client() {
    let game = sc_telemetry_mock::MockServer::builder()
        .frames(sc_telemetry_mock::sample_frames(20))
        .actions([("v_lights", "lights_controller"), ("v_toggle_all_doors", "spaceship_general")])
        .passphrase("correct horse")
        .start()
        .await;
    let dir = std::env::temp_dir().join(format!("scdash-live-{}", std::process::id()));
    let r = start(Options { mode: Mode::Live, port: 0, game: game.uri(), config_path: dir.join("config.json"), data_dir: dir.clone(), ..Default::default() }).await.unwrap();
    let base = format!("http://{}", r.addr);
    let c = Client::new();

    // No passphrase yet: the page asks for it.
    wait_for_state(&c, &base, "need_passphrase").await;

    // A wrong one is rejected by the game.
    let res = c.post(format!("{base}/api/passphrase")).json(&json!({ "passphrase": "wrong" })).send().await.unwrap();
    assert_eq!(res.status(), 204);
    let s = wait_for_state(&c, &base, "need_passphrase").await;
    assert!(s["message"].as_str().unwrap().contains("rejected"), "{s}");

    // The right one streams.
    c.post(format!("{base}/api/passphrase")).json(&json!({ "passphrase": "  correct horse " })).send().await.unwrap();
    wait_for_state(&c, &base, "live").await;
    let mut s = c.get(format!("{base}/api/stream")).send().await.unwrap();
    let mut text = String::new();
    while !text.contains("event: frame") {
        text.push_str(&String::from_utf8_lossy(&s.chunk().await.unwrap().unwrap()));
    }
    assert!(text.contains("\"heart_rate\""), "frames are JSON with proto field names");

    // The game's allowlist, and one press.
    let a: Value = c.get(format!("{base}/api/actions")).send().await.unwrap().json().await.unwrap();
    assert_eq!(a["actions"].as_array().unwrap().len(), 2, "{a}");
    let p: Value = c.post(format!("{base}/api/action")).json(&json!({ "action": "v_lights" })).send().await.unwrap().json().await.unwrap();
    assert_eq!(p["status"], "ok", "{p}");
    let calls = game.wait_for_trigger_calls(1, Duration::from_secs(2)).await;
    assert_eq!(calls, vec!["v_lights".to_owned()]);

    r.stop().await;
    game.shutdown().await;
}
