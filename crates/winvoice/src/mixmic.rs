//! The player's microphone and their radio calls, mixed into a virtual cable that Discord (or any
//! voice program) uses as its microphone. The cable is a separate program the player installs.
//!
//! Only two sounds ever go in: the microphone the player picked and what [`MixMic::play`] is given,
//! which is a radio call they triggered. Nothing else the app says comes near this file.

use std::collections::VecDeque;

/// A sound device, by the id Windows keeps for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
}

impl Device {
    /// Looks like a virtual cable, by its name.
    pub fn cable(&self) -> bool {
        let n = self.name.to_lowercase();
        ["cable", "virtual", "voicemeeter", "vb-audio"].iter().any(|w| n.contains(w))
    }

    /// The program behind it: "VB-Audio Virtual Cable" of "CABLE Input (VB-Audio Virtual Cable)".
    fn maker(&self) -> &str {
        self.name.rsplit_once('(').map_or(self.name.as_str(), |(_, m)| m.trim_end_matches(')'))
    }

    /// Two ends of one cable: what goes into one comes out of the other.
    pub fn same_cable(&self, other: &Device) -> bool {
        self.id == other.id || (self.cable() && other.cable() && self.maker() == other.maker())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Devices {
    pub mics: Vec<Device>,
    pub outputs: Vec<Device>,
    pub default_mic: Option<Device>,
    pub default_output: Option<Device>,
}

impl Devices {
    /// Where the calls go: the picked cable, else the usual one if it is there.
    pub fn cable(&self, picked: &str) -> Option<&Device> {
        if !picked.is_empty() {
            return self.outputs.iter().find(|d| d.id == picked);
        }
        self.outputs.iter().find(|d| d.name.to_lowercase().starts_with("cable input"))
    }

    /// The player's real microphone: the picked one, else Windows' default. Never an end of the
    /// cable, which would send Discord its own sound round and round.
    pub fn mic(&self, picked: &str, cable: &Device) -> Option<&Device> {
        let ok = |d: &&Device| !d.same_cable(cable);
        if !picked.is_empty() {
            return self.mics.iter().find(|d| d.id == picked).filter(ok);
        }
        self.default_mic.as_ref().filter(ok).or_else(|| self.mics.iter().find(|d| !d.cable()))
    }

    /// Windows plays everything into the cable: then Discord hears the whole PC, the copilot too.
    pub fn all_goes_in(&self, cable: &Device) -> bool {
        self.default_output.as_ref().is_some_and(|d| d.same_cable(cable))
    }
}

/// How much microphone sound is kept ready. The two devices run on their own clocks.
const READY_S: f64 = 0.04;
const TOO_MUCH_S: f64 = 0.25;

/// Mixes one channel. Everything in it runs at the cable's rate.
struct Mix {
    rate: u32,
    mic: VecDeque<f32>,
    mic_rate: u32,
    /// Where between two microphone samples the output is.
    at: f64,
    /// Filled up once, so playing starts with some sound in reserve.
    primed: bool,
    calls: VecDeque<f32>,
}

impl Mix {
    fn new(rate: u32, mic_rate: u32) -> Self {
        Self { rate, mic: VecDeque::new(), mic_rate, at: 0.0, primed: false, calls: VecDeque::new() }
    }

    fn hear(&mut self, one: impl Iterator<Item = f32>) {
        self.mic.extend(one);
        let (most, keep) = ((self.mic_rate as f64 * TOO_MUCH_S) as usize, (self.mic_rate as f64 * READY_S) as usize);
        if self.mic.len() > most {
            self.mic.drain(..self.mic.len() - keep);
        }
    }

    fn call(&mut self, s: &[f32], rate: u32, level: f32) {
        let step = rate as f64 / self.rate as f64;
        let n = (s.len() as f64 / step) as usize;
        let at = |i: isize| s.get(i.clamp(0, s.len() as isize - 1) as usize).copied().unwrap_or(0.0);
        self.calls.extend((0..n).map(|k| {
            let p = k as f64 * step;
            let i = p as isize;
            cubic([at(i - 1), at(i), at(i + 1), at(i + 2)], p.fract() as f32) * level
        }));
    }

    fn next(&mut self) -> f32 {
        let ready = self.mic_rate as f64 * READY_S;
        if !self.primed && self.mic.len() as f64 >= ready {
            self.primed = true;
        }
        let mut y = 0.0;
        if self.primed {
            if self.mic.len() < 4 {
                self.primed = false;
            } else {
                y = cubic([self.mic[0], self.mic[1], self.mic[2], self.mic[3]], self.at as f32);
                // A hair faster or slower, so the reserve neither runs dry nor grows into a delay.
                let drift = ((self.mic.len() as f64 - ready) / ready * 0.006).clamp(-0.006, 0.006);
                self.at += self.mic_rate as f64 / self.rate as f64 * (1.0 + drift);
                while self.at >= 1.0 && self.mic.len() > 1 {
                    self.mic.pop_front();
                    self.at -= 1.0;
                }
            }
        }
        limit(y + self.calls.pop_front().unwrap_or(0.0))
    }

    fn fill<T>(&mut self, out: &mut [T], channels: usize, to: impl Fn(f32) -> T)
    where
        T: Copy,
    {
        for frame in out.chunks_mut(channels.max(1)) {
            let y = to(self.next());
            frame.fill(y);
        }
    }
}

/// Between the second and the third of four samples (Catmull-Rom).
fn cubic(p: [f32; 4], t: f32) -> f32 {
    let [a, b, c, d] = p;
    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
}

/// Quiet sound stays as it is; only what would be too loud is rounded off.
fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 {
        return x;
    }
    (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()).copysign(x)
}

#[cfg(any(windows, target_os = "linux"))]
mod run {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    };

    fn told(d: &cpal::Device) -> Option<Device> {
        Some(Device { id: d.id().ok()?.to_string(), name: d.description().ok()?.name().to_owned() })
    }

    pub fn devices() -> Devices {
        let host = cpal::default_host();
        Devices {
            mics: host.input_devices().map(|l| l.filter_map(|d| told(&d)).collect()).unwrap_or_default(),
            outputs: host.output_devices().map(|l| l.filter_map(|d| told(&d)).collect()).unwrap_or_default(),
            default_mic: host.default_input_device().and_then(|d| told(&d)),
            default_output: host.default_output_device().and_then(|d| told(&d)),
        }
    }

    /// Runs until dropped. Keep it on the thread that made it.
    pub struct MixMic {
        mix: Arc<Mutex<Mix>>,
        lost: Arc<AtomicBool>,
        _streams: (cpal::Stream, cpal::Stream),
    }

    impl MixMic {
        pub fn start(mic: &Device, cable: &Device) -> Result<Self, String> {
            let host = cpal::default_host();
            let find = |d: &Device| d.id.parse().ok().and_then(|id| host.device_by_id(&id));
            let input = find(mic).ok_or("Your microphone isn't there any more.")?;
            let output = find(cable).ok_or("The virtual cable isn't there any more.")?;
            let ic = input.default_input_config().map_err(|e| format!("Microphone: {e}"))?;
            let oc = output.default_output_config().map_err(|e| format!("Virtual cable: {e}"))?;
            let mix = Arc::new(Mutex::new(Mix::new(oc.sample_rate(), ic.sample_rate())));
            let lost = Arc::new(AtomicBool::new(false));
            let gone = |what: &'static str| {
                let lost = lost.clone();
                move |e: cpal::Error| {
                    // A short gap in the sound isn't the end of the device.
                    if !crate::mic::goes_on(e.kind()) {
                        eprintln!("[radio mic] {what}: {e}");
                        lost.store(true, Ordering::Relaxed);
                    }
                }
            };

            let n = ic.channels().max(1) as usize;
            let m = mix.clone();
            macro_rules! hear {
                ($t:ty, $f:expr) => {
                    input.build_input_stream(
                        ic.clone().into(),
                        move |d: &[$t], _: &_| m.lock().unwrap().hear(d.chunks_exact(n).map(|c| c.iter().map(|x| $f(*x)).sum::<f32>() / n as f32)),
                        gone("microphone"),
                        None,
                    )
                };
            }
            let i = match ic.sample_format() {
                cpal::SampleFormat::F32 => hear!(f32, |x: f32| x),
                cpal::SampleFormat::I16 => hear!(i16, |x: i16| x as f32 / 32768.0),
                cpal::SampleFormat::U16 => hear!(u16, |x: u16| (x as f32 - 32768.0) / 32768.0),
                cpal::SampleFormat::I32 => hear!(i32, |x: i32| x as f32 / 2147483648.0),
                f => return Err(format!("Microphone format {f:?} isn't supported.")),
            }
            .map_err(|e| format!("Microphone: {e}"))?;

            let n = oc.channels().max(1) as usize;
            let m = mix.clone();
            macro_rules! speak {
                ($t:ty, $f:expr) => {
                    output.build_output_stream(oc.clone().into(), move |d: &mut [$t], _: &_| m.lock().unwrap().fill(d, n, $f), gone("cable"), None)
                };
            }
            let o = match oc.sample_format() {
                cpal::SampleFormat::F32 => speak!(f32, |x: f32| x),
                cpal::SampleFormat::I16 => speak!(i16, |x: f32| (x * 32767.0) as i16),
                cpal::SampleFormat::U16 => speak!(u16, |x: f32| (x * 32767.0 + 32768.0) as u16),
                cpal::SampleFormat::I32 => speak!(i32, |x: f32| (x as f64 * 2147483647.0) as i32),
                f => return Err(format!("Cable format {f:?} isn't supported.")),
            }
            .map_err(|e| format!("Virtual cable: {e}"))?;
            i.play().map_err(|e| format!("Microphone: {e}"))?;
            o.play().map_err(|e| format!("Virtual cable: {e}"))?;
            Ok(Self { mix, lost, _streams: (i, o) })
        }

        /// One radio call over the microphone, after those before it.
        pub fn play(&self, one: &[f32], rate: u32, level: f32) {
            if !one.is_empty() && rate > 0 {
                self.mix.lock().unwrap().call(one, rate, level);
            }
        }

        /// A device was unplugged or taken away.
        pub fn lost(&self) -> bool {
            self.lost.load(Ordering::Relaxed)
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod run {
    use super::*;
    pub fn devices() -> Devices {
        Devices::default()
    }
    pub struct MixMic;
    impl MixMic {
        pub fn start(_: &Device, _: &Device) -> Result<Self, String> {
            Err("Not on this system.".into())
        }
        pub fn play(&self, _: &[f32], _: u32, _: f32) {}
        pub fn lost(&self) -> bool {
            true
        }
    }
}

pub use run::{devices, MixMic};

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str) -> Device {
        Device { id: format!("wasapi:{name}"), name: name.into() }
    }

    fn tone(f: f32, rate: u32, s: f32) -> Vec<f32> {
        (0..(rate as f32 * s) as usize).map(|i| (i as f32 * f * std::f32::consts::TAU / rate as f32).sin() * 0.4).collect()
    }

    /// How much of one pitch is in a sound (Goertzel).
    fn has(s: &[f32], f: f32, rate: u32) -> f32 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, x) in s.iter().enumerate() {
            let p = i as f32 * f * std::f32::consts::TAU / rate as f32;
            re += x * p.cos();
            im += x * p.sin();
        }
        (re * re + im * im).sqrt() * 2.0 / s.len() as f32
    }

    #[test]
    fn picks_the_cable_and_never_loops() {
        let (input, output, mic, phones) = (dev("CABLE Input (VB-Audio Virtual Cable)"), dev("CABLE Output (VB-Audio Virtual Cable)"), dev("Microphone (USB Headset)"), dev("Speakers (USB Headset)"));
        let mut d = Devices { mics: vec![output.clone(), mic.clone()], outputs: vec![phones.clone(), input.clone()], default_mic: Some(output.clone()), default_output: Some(phones) };
        assert_eq!(d.cable(""), Some(&input));
        assert_eq!(d.cable("wasapi:gone"), None);
        // Windows made the cable its default microphone: the real one is taken all the same.
        assert_eq!(d.mic("", &input), Some(&mic));
        assert_eq!(d.mic(&output.id, &input), None);
        assert!(!d.all_goes_in(&input));
        d.default_output = Some(dev("CABLE In 16ch (VB-Audio Virtual Cable)"));
        assert!(d.all_goes_in(&input));
        d.default_output = Some(dev("Game (Sonar Virtual Audio Device)"));
        assert!(!d.all_goes_in(&input));
        assert!(!mic.cable());
    }

    #[test]
    fn mixes_the_microphone_and_a_call_at_their_own_pitch() {
        let (mic, call) = (tone(300.0, 44_100, 2.0), tone(1000.0, 24_000, 1.0));
        let mut m = Mix::new(48_000, 44_100);
        m.call(&call, 24_000, 0.5);
        let mut out = Vec::new();
        for part in mic.chunks(441) {
            m.hear(part.iter().copied());
            let mut b = [0i16; 960];
            m.fill(&mut b, 2, |x| (x * 32767.0) as i16);
            assert!(b.chunks(2).all(|c| c[0] == c[1]));
            out.extend(b.chunks(2).map(|c| c[0] as f32 / 32767.0));
        }
        let (both, only) = (&out[9_600..38_400], &out[57_600..91_200]);
        assert!(has(both, 300.0, 48_000) > 0.3 && has(both, 1000.0, 48_000) > 0.17, "{} {}", has(both, 300.0, 48_000), has(both, 1000.0, 48_000));
        assert!(has(only, 300.0, 48_000) > 0.3 && has(only, 1000.0, 48_000) < 0.01);
    }

    #[test]
    fn clocks_that_differ_neither_run_dry_nor_pile_up() {
        for off in [47_900, 48_100] {
            let mut m = Mix::new(48_000, 48_000);
            let (mut owed, mut gaps) = (0.0, 0);
            for i in 0..6_000 {
                owed += off as f64 / 100.0;
                m.hear(std::iter::repeat_n(0.3, owed as usize));
                owed = owed.fract();
                let mut b = [0f32; 480];
                m.fill(&mut b, 1, |x| x);
                if i > 20 && b.iter().any(|x| (x - 0.3).abs() > 0.01) {
                    gaps += 1;
                }
            }
            assert_eq!(gaps, 0, "{off}");
            assert!(m.mic.len() < 6_000, "{off}: {}", m.mic.len());
        }
        // A stalled cable doesn't leave Discord seconds behind.
        let mut m = Mix::new(48_000, 48_000);
        m.hear(std::iter::repeat_n(0.1, 480_000));
        assert!(m.mic.len() <= 12_000);
    }

    #[test]
    fn never_too_loud() {
        assert_eq!(limit(0.5), 0.5);
        assert!(limit(3.0) <= 1.0 && limit(-3.0) >= -1.0);
        assert!(limit(0.81) > limit(0.8));
    }
}
