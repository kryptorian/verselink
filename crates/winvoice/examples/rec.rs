//! Records two seconds from the default microphone: cargo run -p scdash-winvoice --example rec
fn main() {
    let t = std::time::Instant::now();
    let mut pieces = 0;
    let r = scdash_winvoice::record_while("", &|| t.elapsed().as_secs() < 2, 20.0, &mut |m| println!("open: {m}"), &mut |_, _| pieces += 1);
    match r {
        Ok(r) => println!("{} samples at {} from {:?}, peak {:.2}, {pieces} pieces", r.samples.len(), r.rate, r.mic, r.peak()),
        Err(e) => println!("error: {e}"),
    }
}
