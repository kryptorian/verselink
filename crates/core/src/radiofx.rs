//! How a radio call sounds: the narrow radio band, and effects with a strength each. The
//! player sets them once for "in ship" and once for "on foot" and says which of the two counts now.
//! Whether they really are in a ship is never looked up: others hear this (SDK licence §5).

use crate::expressive::Emotion;
use crate::shipsound::{self, Alarm, Engine};
use serde::{Deserialize, Serialize};

/// Strengths from 0 (off) to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    /// The click and hiss when the channel opens and closes.
    pub clicks: f32,
    /// Static, crackle and short dropouts.
    pub weak: f32,
    /// Close and muffled, with breathing.
    pub helmet: f32,
    /// The engine in a ship, wind outside.
    pub background: f32,
    // Only in a ship (shipsound.rs):
    pub engine: Engine,
    pub vents: f32,
    pub thrust: f32,
    pub beeps: f32,
    pub creaks: f32,
    pub crew: f32,
    /// None: from before 0.4.200, when only "moods" switched it on.
    pub alarm: Option<f32>,
    pub alarm_kind: Alarm,
    /// All the time, not only behind urgent calls.
    pub alarm_always: bool,
}

/// The alarm's loudness where nobody has set one.
const ALARM: f32 = 0.4;

impl Default for Effects {
    fn default() -> Self {
        Self {
            clicks: 0.5,
            weak: 0.0,
            helmet: 0.0,
            background: 0.0,
            engine: Engine::default(),
            vents: 0.0,
            thrust: 0.0,
            beeps: 0.0,
            creaks: 0.0,
            crew: 0.0,
            alarm: None,
            alarm_kind: Alarm::default(),
            alarm_always: false,
        }
    }
}

impl Effects {
    fn cleaned(mut self) -> Self {
        let ok = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        for x in [&mut self.clicks, &mut self.weak, &mut self.helmet, &mut self.background, &mut self.vents, &mut self.thrust, &mut self.beeps, &mut self.creaks, &mut self.crew] {
            *x = ok(*x);
        }
        self.alarm = self.alarm.map(ok);
        self
    }
}

/// What the player set up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Places {
    pub ship: Effects,
    pub foot: Effects,
    /// Which one counts now. The player switches it, by key or on the page.
    pub on_foot: bool,
    pub key: String,
    /// A weak signal on a call where the player is hurt.
    pub moods: bool,
}

impl Default for Places {
    fn default() -> Self {
        Self {
            ship: Effects { background: 0.3, ..Default::default() },
            foot: Effects { helmet: 0.5, ..Default::default() },
            on_foot: false,
            key: String::new(),
            moods: false,
        }
    }
}

impl Places {
    pub fn cleaned(mut self) -> Self {
        (self.ship, self.foot) = (self.ship.cleaned(), self.foot.cleaned());
        // "Moods" used to switch the alarm on, at one loudness.
        self.ship.alarm.get_or_insert(if self.moods { ALARM } else { 0.0 });
        self
    }

    pub fn now(&self, mood: Option<Emotion>) -> Fx {
        let mut fx = Fx { effects: if self.on_foot { self.foot } else { self.ship }, foot: self.on_foot, alarm: false };
        let e = &mut fx.effects;
        fx.alarm = !self.on_foot && e.alarm.is_some_and(|a| a > 0.0) && (e.alarm_always || mood == Some(Emotion::Urgent));
        if self.moods && mood == Some(Emotion::Damaged) {
            e.weak = e.weak.max(0.5);
        }
        fx
    }

    /// A station sits in a control room: only what the radio itself does.
    pub fn station(&self) -> Fx {
        let e = if self.on_foot { self.foot } else { self.ship };
        Fx { effects: Effects { clicks: e.clicks, weak: e.weak, ..Default::default() }, ..Default::default() }
    }
}

/// The effects of one call, as they go with it to the PC that says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fx {
    pub effects: Effects,
    pub foot: bool,
    pub alarm: bool,
}

impl Fx {
    pub fn cleaned(self) -> Self {
        Self { effects: self.effects.cleaned(), ..self }
    }
}

/// A second-order filter (the usual cookbook formulas).
pub(crate) struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    pub(crate) fn new(high: bool, freq: f32, rate: f32) -> Self {
        let w = 2.0 * std::f32::consts::PI * freq.min(rate * 0.45) / rate;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let (b0, b1) = if high { ((1.0 + cos) / 2.0, -(1.0 + cos)) } else { ((1.0 - cos) / 2.0, 1.0 - cos) };
        Self { b: [b0 / a0, b1 / a0, b0 / a0], a: [-2.0 * cos / a0, (1.0 - alpha) / a0], z: [0.0; 2] }
    }
    /// Lets a narrow band through; `q`: how narrow.
    pub(crate) fn band(freq: f32, q: f32, rate: f32) -> Self {
        let (sin, cos) = (2.0 * std::f32::consts::PI * freq.min(rate * 0.45) / rate).sin_cos();
        let alpha = sin / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self { b: [alpha / a0, 0.0, -alpha / a0], a: [-2.0 * cos / a0, (1.0 - alpha) / a0], z: [0.0; 2] }
    }
    pub(crate) fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Fast noise from -1 to 1.
pub(crate) struct Noise(pub(crate) u32);

impl Noise {
    pub(crate) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
    /// From 0 to 1.
    pub(crate) fn part(&mut self) -> f32 {
        self.next() * 0.5 + 0.5
    }
}

/// Only what is around the player, as the others would hear it behind the words, for trying it out.
pub fn around_only(rate: u32, seconds: f32, fx: &Fx) -> Vec<f32> {
    let fx = fx.cleaned();
    let r = rate as f32;
    let mut out = around((r * seconds) as usize, r, &fx, &mut Noise(rand::random::<u32>() | 1));
    let mut band = [Biquad::new(true, 380.0, r), Biquad::new(true, 380.0, r), Biquad::new(false, 3000.0, r), Biquad::new(false, 3000.0, r)];
    for x in &mut out {
        let y = band.iter_mut().fold((*x * 2.2).tanh() * 0.75, |y, f| f.run(y));
        *x = y.clamp(-0.8, 0.8);
    }
    out
}

fn around(n: usize, r: f32, fx: &Fx, noise: &mut Noise) -> Vec<f32> {
    let e = fx.effects;
    if !fx.foot {
        return shipsound::around(n, r, &e, if fx.alarm { e.alarm.unwrap_or(ALARM) } else { 0.0 }, noise);
    }
    let mut low = [Biquad::new(false, 900.0, r), Biquad::new(true, 250.0, r)];
    let mut gust = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / r;
            let a = low[0].run(noise.next());
            // Wind that comes and goes.
            gust += ((0.5 + 0.5 * (t * 1.3).sin() * (t * 0.47 + 1.0).sin()) - gust) * 0.0005;
            low[1].run(a) * (0.25 + gust) * 0.5 * e.background
        })
        .collect()
}

/// Speech (one channel) as it sounds over a radio: narrow, a little overdriven, and with these effects.
pub fn radio_sound(speech: &[f32], rate: u32, fx: &Fx) -> Vec<f32> {
    let fx = fx.cleaned();
    let e = fx.effects;
    let r = rate as f32;
    let ms = |n: usize| rate as usize * n / 1000;
    let peak = speech.iter().fold(0.05f32, |m, x| m.max(x.abs()));
    let mut noise = Noise(rand::random::<u32>() | 1);

    // A breath in before the words and one out after them, for a helmet; the radio opens with the first.
    let breath = if e.helmet > 0.0 { ms(620) } else { 0 };
    let (open, tail) = (ms(70) + breath, ms(130) + breath);
    let n = open + speech.len() + tail;
    let mut voice = vec![0.0f32; n];
    for (o, x) in voice[open..].iter_mut().zip(speech) {
        *o = x / peak;
    }

    if e.helmet > 0.0 {
        let k = e.helmet;
        let mut dull = Biquad::new(false, 1900.0, r);
        // The visor in front of the mouth: two short echoes.
        let (d1, d2) = (ms(4).max(1), ms(9).max(1));
        let dry = voice.clone();
        for i in 0..n {
            let back = i.checked_sub(d1).map_or(0.0, |j| dry[j]) * 0.55 + i.checked_sub(d2).map_or(0.0, |j| dry[j]) * 0.35;
            voice[i] = dry[i] * (1.0 - 0.75 * k) + dull.run(dry[i] + back) * 0.85 * k;
        }
        let mut air = [Biquad::new(true, 500.0, r), Biquad::new(false, 1700.0, r)];
        for (from, strong) in [(ms(70), 0.20), (open + speech.len() + ms(60), 0.13)] {
            let long = ms(520);
            for i in 0..long {
                let shape = (i as f32 / long as f32 * std::f32::consts::PI).sin().powi(2);
                let a = air[0].run(noise.next());
                if let Some(o) = voice.get_mut(from + i) {
                    *o += air[1].run(a) * shape * strong * (0.5 + k);
                }
            }
        }
    }

    for (o, x) in voice.iter_mut().zip(around(n, r, &fx, &mut noise)) {
        *o += x;
    }

    let mut band = [Biquad::new(true, 380.0, r), Biquad::new(true, 380.0, r), Biquad::new(false, 3000.0, r), Biquad::new(false, 3000.0, r)];
    let c = e.clicks * 2.0;
    let end = n - ms(100);
    // A weak signal: how much of it gets through, moment by moment.
    let (mut through, mut want, mut left, mut crackle) = (1.0f32, 1.0f32, ms(400), 0.0f32);
    let mut out: Vec<f32> = voice
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let hiss = if i < ms(12) { 0.25 * c } else if i >= end { 0.28 * c } else { 0.012 };
            let mut y = (v * 2.2).tanh() * 0.75;
            if e.weak > 0.0 {
                left = left.saturating_sub(1);
                if left == 0 {
                    // Mostly there, with short holes. Never one so long that a word is lost at low strength.
                    let hole = want > 0.5 && noise.part() < 0.25 + 0.5 * e.weak;
                    want = if hole { 1.0 - 0.95 * e.weak.max(0.3) } else { 1.0 - 0.35 * e.weak * noise.part() };
                    left = if hole { ms(30 + (noise.part() * 90.0 * e.weak) as usize) } else { ms(180 + (noise.part() * 700.0 * (1.2 - e.weak)) as usize) };
                }
                through += (want - through) * 0.01;
                if noise.part() < 6.0 * e.weak / r {
                    crackle = 0.9;
                }
                crackle *= 0.985;
                y = y * through + noise.next() * (0.02 + 0.10 * e.weak + 0.18 * e.weak * (1.0 - through)) + noise.next() * crackle * e.weak;
            }
            y += noise.next() * hiss;
            for f in &mut band {
                y = f.run(y);
            }
            y
        })
        .collect();
    let peak = out.iter().fold(0.05f32, |m, x| m.max(x.abs()));
    for x in &mut out {
        *x *= 0.8 / peak;
    }
    out
}

// ---------------------------------------------------------------- the player's own voice

/// How an own-voice call travels: one channel, 16 bits.
pub const TALK_RATE: u32 = 16_000;
pub const TALK_LONGEST_S: usize = 20;

/// What was said while the key was held, without the quiet at both ends, at one loudness. None: nothing was said.
pub fn talk(sound: &[f32]) -> Option<Vec<f32>> {
    let win = TALK_RATE as usize / 50;
    let sound = &sound[..sound.len().min(TALK_LONGEST_S * TALK_RATE as usize)];
    let level: Vec<f32> = sound.chunks(win).map(|w| (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt()).collect();
    let mut sorted = level.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted.get(sorted.len() / 10).copied().unwrap_or(0.0);
    // Quiet microphones are common. Whoever holds the key wants to be heard, so little is enough.
    // The floor is only noise if somebody is clearly louder; without a pause it is the voice itself.
    let top = sorted.get(sorted.len() * 9 / 10).copied().unwrap_or(0.0);
    let least = (floor * 2.0).min(top * 0.4).clamp(0.002, 0.03);
    let loud = |l: &f32| *l > least;
    if level.iter().filter(|l| loud(l)).count() < 8 {
        return None;
    }
    let (a, b) = (level.iter().position(|l| loud(l))?, level.iter().rposition(|l| loud(l))?);
    let cut = &sound[a.saturating_sub(6) * win..((b + 9) * win).min(sound.len())];
    let peak = cut.iter().fold(0.02f32, |m, x| m.max(x.abs()));
    Some(cut.iter().map(|x| x * 0.8 / peak).collect())
}

/// The short tone for the player alone: the microphone is open now, or `down`: closed.
pub fn blip(down: bool) -> Vec<f32> {
    let r = scdash_tts::SAMPLE_RATE as f32;
    let f = if down { 620.0 } else { 940.0 };
    (0..(r * 0.07) as usize).map(|i| i as f32 / r).map(|t| (t * f * 2.0 * std::f32::consts::PI).sin() * 0.16 * (t / 0.07 * std::f32::consts::PI).sin()).collect()
}

/// Each sound of a ship alone, at full strength.
#[cfg(test)]
pub(crate) fn ship_sounds() -> Vec<(&'static str, Fx)> {
    let zero = Effects { clicks: 0.0, ..Default::default() };
    let e = |engine| Effects { background: 1.0, engine, ..zero };
    let a = |alarm_kind| Effects { alarm: Some(1.0), alarm_kind, ..zero };
    [
        ("standard", e(Engine::Standard)),
        ("fighter", e(Engine::Fighter)),
        ("freighter", e(Engine::Freighter)),
        ("old", e(Engine::Old)),
        ("vents", Effects { vents: 1.0, ..zero }),
        ("thrust", Effects { thrust: 1.0, ..zero }),
        ("beeps", Effects { beeps: 1.0, ..zero }),
        ("creaks", Effects { creaks: 1.0, ..zero }),
        ("crew", Effects { crew: 1.0, ..zero }),
        ("two tones", a(Alarm::Two)),
        ("klaxon", a(Alarm::Klaxon)),
        ("pulse", a(Alarm::Pulse)),
        ("siren", a(Alarm::Siren)),
    ]
    .map(|(n, effects)| (n, Fx { effects, foot: false, alarm: effects.alarm.is_some() }))
    .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 24_000;
    fn tone(f: f32) -> Vec<f32> {
        (0..RATE).map(|i| (i as f32 * f * 2.0 * std::f32::consts::PI / RATE as f32).sin() * 0.5).collect()
    }
    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }
    fn with(f: impl Fn(&mut Fx)) -> Fx {
        let mut fx = Fx { effects: Effects { clicks: 0.0, ..Default::default() }, ..Default::default() };
        f(&mut fx);
        fx
    }

    #[test]
    fn radio_sound_is_narrow_and_not_too_loud() {
        let both = [tone(1000.0), tone(100.0), tone(8000.0)].concat();
        let out = radio_sound(&both, RATE as u32, &Fx::default());
        let at = |s: usize| rms(&out[s * RATE + 4000..s * RATE + 20_000]);
        assert!(at(0) > 0.3 && at(1) < at(0) * 0.35 && at(2) < at(0) * 0.1, "{} {} {}", at(0), at(1), at(2));
        for x in [0.0, 0.5, 1.0] {
            let fx = Fx { effects: Effects { clicks: x, weak: x, helmet: x, background: x, vents: x, thrust: x, beeps: x, creaks: x, crew: x, alarm: Some(x), ..Default::default() }, foot: x > 0.6, alarm: true };
            for rate in [16_000, 22_050, 24_000] {
                assert!(radio_sound(&both, rate, &fx).iter().all(|y| y.is_finite() && y.abs() <= 0.81));
            }
        }
        assert!(!radio_sound(&[], 24_000, &Fx::default()).is_empty());
    }

    #[test]
    fn each_effect_is_heard() {
        let speech = [vec![0.0; RATE], tone(700.0), vec![0.0; RATE]].concat();
        let quiet = |fx: &Fx| rms(&radio_sound(&speech, RATE as u32, fx)[8000..20_000]);
        let plain = quiet(&with(|_| ()));
        assert!(quiet(&with(|f| f.effects.weak = 0.8)) > plain * 3.0);
        assert!(quiet(&with(|f| f.effects.background = 0.8)) > plain * 3.0);
        assert!(quiet(&with(|f| (f.effects.background, f.foot) = (0.8, true))) > plain * 2.0);
        assert!(quiet(&with(|f| (f.effects.background, f.alarm) = (0.1, true))) > plain * 2.0);
        let start = |fx: &Fx| rms(&radio_sound(&speech, RATE as u32, fx)[..288]);
        assert!(start(&with(|f| f.effects.clicks = 1.0)) > start(&with(|_| ())) * 4.0);
        // A helmet adds a breath at both ends.
        assert!(radio_sound(&speech, RATE as u32, &with(|f| f.effects.helmet = 0.5)).len() > radio_sound(&speech, RATE as u32, &with(|_| ())).len() + RATE);
        // Holes in a weak signal.
        let out = radio_sound(&tone(700.0).repeat(6), RATE as u32, &with(|f| f.effects.weak = 1.0));
        let l: Vec<f32> = out[6000..].chunks(480).map(rms).collect();
        let top = l.iter().cloned().fold(0.0, f32::max);
        let holes = l.iter().filter(|x| **x < top * 0.45).count();
        assert!(holes > 5 && holes < l.len() / 2, "{holes} of {}", l.len());
    }

    /// Every sound on the ship is there, differs from the others, and stays behind the words.
    #[test]
    fn a_ship_has_many_sounds() {
        let all: Vec<(&str, Fx)> = ship_sounds();
        let mut colours: Vec<(&str, Vec<f32>)> = Vec::new();
        for (name, fx) in &all {
            let x = around_only(24_000, 20.0, fx);
            let l = rms(&x);
            println!("{name}: {l:.3}, loudest {:.2}", x.iter().fold(0.0f32, |m, y| m.max(y.abs())));
            assert!((0.012..0.2).contains(&l), "{name}: {l}");
            let mut c: Vec<f32> = [450.0, 700.0, 1000.0, 1500.0, 2200.0].iter().map(|f| { let mut b = Biquad::band(*f, 4.0, 24_000.0); rms(&x.iter().map(|y| b.run(*y)).collect::<Vec<_>>()) / l }).collect();
            // How much it comes and goes.
            let parts: Vec<f32> = x.chunks(2400).map(rms).collect();
            c.push(rms(&parts.iter().map(|p| p - l).collect::<Vec<_>>()) / l);
            for (other, d) in &colours {
                let far: f32 = c.iter().zip(d).map(|(a, b)| (a - b).abs()).sum();
                assert!(far > 0.1, "{name} sounds like {other}: {far}");
            }
            colours.push((name, c));
        }
        assert!(rms(&around_only(24_000, 2.0, &with(|_| ()))) == 0.0);
    }

    #[test]
    fn the_place_is_the_players_choice() {
        let mut p = Places::default();
        assert_eq!((p.now(None).foot, p.now(None).effects), (false, p.ship));
        assert!(!p.now(Some(Emotion::Urgent)).alarm);
        p.moods = true;
        // Settings from before 0.4.200: "moods" had the alarm in it. Once it is set to nothing, it stays silent.
        let old = p.clone().cleaned();
        assert!(old.now(Some(Emotion::Urgent)).alarm && !old.now(None).alarm);
        assert_eq!(Places { moods: false, ..p.clone() }.cleaned().ship.alarm, Some(0.0));
        p.ship.alarm = Some(0.0);
        p.ship.alarm_always = true;
        assert!(!p.clone().cleaned().now(Some(Emotion::Urgent)).alarm);
        p.ship.alarm = Some(0.3);
        assert!(p.now(None).alarm && p.now(Some(Emotion::Urgent)).alarm && !p.station().alarm);
        assert!( p.now(Some(Emotion::Damaged)).effects.weak >= 0.5);
        p.on_foot = true;
        assert!(!p.now(Some(Emotion::Urgent)).alarm);
        assert_eq!(p.now(None).effects, p.foot);
        assert_eq!(p.station().effects.helmet, 0.0);
        p.foot.weak = f32::NAN;
        p.ship.clicks = 7.0;
        let p = p.cleaned();
        assert_eq!((p.foot.weak, p.ship.clicks), (0.0, 1.0));
    }

    #[test]
    fn talk_is_cut_at_the_quiet_ends() {
        let r = TALK_RATE as usize;
        let voice: Vec<f32> = (0..r).map(|i| (i as f32 * 0.3).sin() * 0.1).collect();
        let t = talk(&[vec![0.001; r], voice, vec![0.001; r * 2]].concat()).unwrap();
        assert!((r..r * 3 / 2).contains(&t.len()), "{}", t.len());
        assert!((t.iter().fold(0.0f32, |m, x| m.max(x.abs())) - 0.8).abs() < 0.01);
        assert_eq!(talk(&vec![0.001; r * 3]), None);
        assert_eq!(talk(&[]), None);
        // A microphone that is set very low, and somebody who talks before a loud fan the whole time.
        let low: Vec<f32> = (0..r).map(|i| (i as f32 * 0.3).sin() * 0.006).collect();
        assert!(talk(&low).is_some());
        let fan: Vec<f32> = (0..r * 2).map(|i| (i as f32 * 1.7).sin() * 0.02 + if i > r / 2 { (i as f32 * 0.3).sin() * 0.08 } else { 0.0 }).collect();
        assert!(talk(&fan).unwrap().len() > r);
    }
}
