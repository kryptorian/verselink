//! The sounds around a player who says they are in a ship, for behind their words on the radio.
//! All of them are made here from tones and noise: no recordings, nothing out of the game. Which
//! ones and how loud is the player's own choice; nothing is taken from the ship (SDK licence §5).
//!
//! A radio only lets 380 to 3000 Hz through (radiofx.rs), so that is where they live.

use crate::radiofx::{Biquad, Effects, Noise};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// An even hum.
    #[default]
    Standard,
    /// A small ship's turbine.
    Fighter,
    /// Something big and slow.
    Freighter,
    /// Held together by hope.
    Old,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alarm {
    #[default]
    Two,
    Klaxon,
    Pulse,
    Siren,
}

/// `n` samples of it. `alarm`: how loud, 0 for none. It never starts twice at the same spot.
pub(crate) fn around(n: usize, r: f32, e: &Effects, alarm: f32, noise: &mut Noise) -> Vec<f32> {
    let mut out = vec![0.0f32; n];
    let from = noise.part() * 40.0;
    if e.background > 0.0 {
        engine(&mut out, r, from, e.engine, e.background, noise);
    }
    if e.vents > 0.0 {
        let mut f = [Biquad::new(true, 700.0, r), Biquad::new(false, 2300.0, r)];
        for (i, o) in out.iter_mut().enumerate() {
            let t = from + i as f32 / r;
            let a = f[0].run(noise.next());
            *o += f[1].run(a) * (0.9 + 0.1 * (TAU * 0.31 * t).sin()) * 0.17 * e.vents;
        }
    }
    if e.thrust > 0.0 {
        let mut f = [Biquad::new(true, 330.0, r), Biquad::new(false, 1000.0, r)];
        let mut loud = vec![0.0f32; n];
        events(n, r, (0.3, 1.5), noise, |at, noise| {
            let long = (r * (0.25 + 0.7 * noise.part())) as usize;
            let strong = 0.6 + 0.4 * noise.part();
            for i in 0..long + (r * 0.4) as usize {
                let v = if i < long { (i as f32 / (r * 0.05)).min(1.0) } else { (-((i - long) as f32) / (r * 0.12)).exp() };
                if let Some(l) = loud.get_mut(at + i) {
                    *l = l.max(v * strong);
                }
            }
            long
        });
        for (o, l) in out.iter_mut().zip(loud) {
            let a = f[0].run(noise.next());
            *o += (f[1].run(a) * 3.0).tanh() * l * 0.34 * e.thrust;
        }
    }
    if e.beeps > 0.0 {
        const NOTES: [f32; 6] = [1046.5, 1318.5, 1568.0, 1760.0, 2093.0, 2637.0];
        events(n, r, (0.35, 1.3), noise, |at, noise| {
            let (count, long) = (1 + (noise.part() * 3.9) as usize, (r * (0.045 + 0.05 * noise.part())) as usize);
            for k in 0..count {
                let f = NOTES[(noise.part() * 5.99) as usize];
                add(&mut out, at + k * long * 3 / 2, long, |i| {
                    let t = i as f32 / r;
                    ((TAU * f * t).sin() + 0.2 * (TAU * 2.0 * f * t).sin()) * (i as f32 / long as f32 * PI).sin().sqrt() * 0.10 * e.beeps
                });
            }
            count * long * 3 / 2
        });
    }
    if e.creaks > 0.0 {
        events(n, r, (0.3, 1.2), noise, |at, noise| {
            if noise.part() < 0.35 {
                // Something loose knocks against a beam.
                let base = 420.0 + 380.0 * noise.part();
                for k in 0..1 + (noise.part() * 2.9) as usize {
                    add(&mut out, at + (k as f32 * r * 0.13) as usize, (r * 0.22) as usize, |i| {
                        let t = i as f32 / r;
                        [(1.0, 1.0), (2.76, 0.5), (4.1, 0.25)].iter().map(|(m, v)| (TAU * base * m * t).sin() * v * (-t * 22.0 * m).exp()).sum::<f32>() * 0.30 * e.creaks
                    });
                }
                return (r * 0.4) as usize;
            }
            // The hull gives: metal that sticks and slips, a little lower or higher each time.
            let long = (r * (0.3 + 0.5 * noise.part())) as usize;
            let (a, b) = (55.0 + 60.0 * noise.part(), 55.0 + 60.0 * noise.part());
            let mut ring = [Biquad::band(560.0, 9.0, r), Biquad::band(1180.0, 12.0, r), Biquad::band(1900.0, 14.0, r)];
            let mut turn = 0.0f32;
            add(&mut out, at, long, |i| {
                let p = i as f32 / long as f32;
                turn += (a + (b - a) * p + 9.0 * (p * 31.0).sin()) / r;
                let slip = if turn >= 1.0 { turn -= 1.0; 1.0 } else { 0.0 };
                ring.iter_mut().map(|f| f.run(slip)).sum::<f32>() * (p * PI).sin() * 2.2 * e.creaks
            });
            long
        });
    }
    if e.crew > 0.0 {
        for _ in 0..2 {
            crew(&mut out, r, e.crew, noise);
        }
    }
    if alarm > 0.0 {
        for (i, o) in out.iter_mut().enumerate() {
            let t = i as f32 / r;
            // Quiet enough that the words stay on top.
            *o += match e.alarm_kind {
                Alarm::Two => {
                    let step = (t * 4.0) as usize;
                    if step % 2 == 0 { (TAU * if step % 4 < 2 { 880.0 } else { 660.0 } * t).sin() } else { 0.0 }
                }
                Alarm::Klaxon => {
                    let p = t % 1.0;
                    if p < 0.55 { ((TAU * 440.0 * t).sin() + (TAU * 554.0 * t).sin() + 0.5 * (TAU * 880.0 * t).sin()).clamp(-1.0, 1.0) * (p / 0.03).min(1.0) } else { 0.0 }
                }
                Alarm::Pulse => {
                    if t % 0.16 < 0.07 && t % 0.96 < 0.48 { (TAU * 1480.0 * t).sin() } else { 0.0 }
                }
                // The turns of a tone that slides between 1500 and 2300 Hz, above most of the voice, 0.4 times a second.
                Alarm::Siren => (TAU * 1900.0 * t - 400.0 / 0.4 * (TAU * 0.4 * t).cos()).sin() * 0.4,
            } * 0.16 * alarm;
        }
    }
    out
}

fn engine(out: &mut [f32], r: f32, from: f32, kind: Engine, k: f32, noise: &mut Noise) {
    let mut f = match kind {
        Engine::Standard | Engine::Old => [Biquad::new(false, 900.0, r), Biquad::new(true, 250.0, r)],
        Engine::Fighter => [Biquad::new(false, 2700.0, r), Biquad::new(true, 1300.0, r)],
        Engine::Freighter => [Biquad::new(false, 620.0, r), Biquad::new(true, 300.0, r)],
    };
    let hum = |t: f32, base: f32, parts: &[(f32, f32)]| parts.iter().map(|(m, v)| (TAU * base * m * t).sin() * v).sum::<f32>();
    let (mut turn, mut knock) = (0.0f32, 0.0f32);
    for (i, o) in out.iter_mut().enumerate() {
        let t = from + i as f32 / r;
        let a = f[0].run(noise.next());
        let air = f[1].run(a);
        *o += k * match kind {
            // Overtones enough to pass the narrow band.
            Engine::Standard => hum(t, 98.0, &[(1.0, 0.5), (4.0, 0.30), (5.0, 0.22), (8.0, 0.12)]) * (0.85 + 0.15 * (TAU * 0.7 * t).sin()) * 0.16 + air * 0.16,
            Engine::Fighter => {
                turn += (840.0 + 35.0 * (TAU * 0.23 * t).sin() + 8.0 * (TAU * 5.1 * t).sin()) / r;
                turn %= 1000.0;
                ((TAU * turn).sin() * 0.5 + (TAU * turn * 1.5).sin() * 0.3 + (TAU * turn * 2.0).sin() * 0.25) * 0.05 + air * 0.08
            }
            Engine::Freighter => {
                // Close tones beat against each other, slowly, like something heavy turning.
                (hum(t, 55.0, &[(7.0, 0.5), (8.0, 0.5), (9.0, 0.3)]) + (TAU * 386.7 * t).sin() * 0.5 + (TAU * 441.2 * t).sin() * 0.4) * 0.055 + air * (0.18 + 0.12 * (TAU * 1.6 * t).sin())
            }
            Engine::Old => {
                // A rattle that misses a beat now and then.
                if noise.part() < 13.0 / r {
                    knock = 1.0;
                }
                knock *= 1.0 - 38.0 / r;
                let shake = 0.7 + 0.3 * (TAU * 6.3 * t).sin() * (TAU * 0.9 * t).sin();
                hum(t, 92.0, &[(1.0, 0.4), (5.0, 0.30), (6.0, 0.25), (9.0, 0.18)]) * shake * 0.15 + air * 0.2 + (TAU * 710.0 * t).sin() * knock * 0.15 + noise.next() * knock * 0.10
            }
        };
    }
}

/// Somebody talks behind the player: the melody and the vowels of speech, but no words at all.
fn crew(out: &mut [f32], r: f32, k: f32, noise: &mut Noise) {
    let high = 105.0 + 100.0 * noise.part();
    let mut dull = Biquad::new(false, 1700.0, r);
    let mut one = vec![0.0f32; out.len()];
    let n = out.len();
    events(n, r, (0.1, 0.9), noise, |start, noise| {
        let mut at = start;
        for _ in 0..4 + (noise.part() * 8.0) as usize {
            let long = (r * (0.09 + 0.13 * noise.part())) as usize;
            let f0 = high * (0.88 + 0.3 * noise.part());
            let mut mouth = [Biquad::band(380.0 + 400.0 * noise.part(), 6.0, r), Biquad::band(950.0 + 1100.0 * noise.part(), 8.0, r)];
            let mut turn = 0.0f32;
            add(&mut one, at, long, |i| {
                let p = i as f32 / long as f32;
                turn += f0 * (1.06 - 0.12 * p) / r;
                let x = if turn >= 1.0 { turn -= 1.0; 1.0 } else { 0.0 };
                (mouth[0].run(x) + 0.7 * mouth[1].run(x)) * (p * PI).sin()
            });
            at += long + (r * 0.05 * noise.part()) as usize;
        }
        at - start
    });
    for (o, x) in out.iter_mut().zip(one) {
        *o += dull.run(x) * 3.6 * k;
    }
}

/// Calls `one` again and again, with a pause between (seconds, at least and at most). It says how long it took.
fn events(n: usize, r: f32, pause: (f32, f32), noise: &mut Noise, mut one: impl FnMut(usize, &mut Noise) -> usize) {
    let wait = |noise: &mut Noise| (r * (pause.0 + (pause.1 - pause.0) * noise.part())) as usize;
    let mut at = wait(noise) / 2;
    while at < n {
        at += one(at, noise);
        at += wait(noise);
    }
}

fn add(out: &mut [f32], at: usize, long: usize, mut f: impl FnMut(usize) -> f32) {
    for i in 0..long {
        let x = f(i);
        if let Some(o) = out.get_mut(at + i) {
            *o += x;
        }
    }
}
