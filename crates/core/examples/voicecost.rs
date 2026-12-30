//! What understanding and speaking one line takes of a PC: processor time over all cores, waiting, and memory.
//! SCDASH_ORT=… cargo run --example voicecost KOKORO_DIR MOONSHINE_DIR PARAKEET_DIR
use scdash_core::pcload::myself;
use scdash_tts::{nemo::{Kind, Nemo}, stt::{to_16k, Moonshine}, Kokoro};
use std::{path::PathBuf, time::Instant};

fn cost<T>(f: impl FnOnce() -> T) -> (T, f64, f64) {
    let (a, t) = (myself().unwrap().0, Instant::now());
    let r = f();
    (r, myself().unwrap().0 - a, t.elapsed().as_secs_f64())
}

fn main() {
    let ort = PathBuf::from(std::env::var("SCDASH_ORT").unwrap());
    let d: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let mem = || myself().unwrap().1;
    let m0 = mem();
    let mut k = Kokoro::load(&ort, &d[0].join("kokoro-v1.0.int8.onnx"), &d[0].join("voices-v1.0.bin")).unwrap();
    k.synth("Radio check.", "bf_emma", 1.0).unwrap();
    println!("Kokoro: {:.0} MB", mem() - m0);
    let lines = ["Eagle One, Command. I hear you.", "All wings, this is Command: Viper requests support near Hurston. Who can respond?", "All wings, this is Command: Viper is at the outpost and sees two ships. They ask if someone can come over, and they need a repair tool and some fuel."];
    let mut sounds = Vec::new();
    for l in lines {
        let (s, cpu, wait) = cost(|| k.synth(l, "bf_emma", 1.0).unwrap());
        println!("  speak {:.1} s: {cpu:.2} s of processor, {wait:.2} s to wait", s.len() as f64 / 24_000.0);
        sounds.push(to_16k(&s, 24_000, 1));
    }
    drop(k);
    let m0 = mem();
    let mut m = Moonshine::load(&ort, &d[1]).unwrap();
    m.transcribe(&sounds[0]).unwrap();
    println!("Moonshine: {:.0} MB", mem() - m0);
    for s in &sounds {
        let (t, cpu, wait) = cost(|| m.transcribe(s).unwrap());
        println!("  understand {:.1} s: {cpu:.2} s of processor, {wait:.2} s to wait: {t}", s.len() as f64 / 16_000.0);
    }
    drop(m);
    let m0 = mem();
    let mut m = Nemo::load(&ort, &d[2], Kind::Parakeet).unwrap();
    m.transcribe(&sounds[0]).unwrap();
    println!("Parakeet: {:.0} MB", mem() - m0);
    for s in &sounds {
        let (t, cpu, wait) = cost(|| m.transcribe(s).unwrap());
        println!("  understand {:.1} s: {cpu:.2} s of processor, {wait:.2} s to wait: {t}", s.len() as f64 / 16_000.0);
    }
}
