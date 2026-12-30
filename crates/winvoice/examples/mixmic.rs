//! Tries the mixed microphone on this PC: lists the devices, then for five seconds sends the
//! microphone and one tone into the cable. `cargo run -p scdash-winvoice --example mixmic -- [cable name] [mic name]`
use scdash_winvoice::mixmic::{devices, Device, MixMic};

fn main() {
    let d = devices();
    println!("{d:#?}");
    let named = |l: &[Device], n: Option<String>| n.and_then(|n| l.iter().find(|d| d.name.contains(&n)).cloned());
    let cable = named(&d.outputs, std::env::args().nth(1)).or_else(|| d.cable("").cloned());
    let Some(cable) = cable else { return println!("no cable") };
    let mic = named(&d.mics, std::env::args().nth(2)).or_else(|| d.mic("", &cable).cloned());
    let Some(mic) = mic else { return println!("no microphone") };
    println!("{} -> {}", mic.name, cable.name);
    match MixMic::start(&mic, &cable) {
        Ok(m) => {
            let tone: Vec<f32> = (0..24_000).map(|i| (i as f32 * 1000.0 * std::f32::consts::TAU / 24_000.0).sin() * 0.4).collect();
            std::thread::sleep(std::time::Duration::from_secs(2));
            m.play(&tone, 24_000, 1.0);
            std::thread::sleep(std::time::Duration::from_secs(3));
            println!("lost: {}", m.lost());
        }
        Err(e) => println!("{e}"),
    }
}
