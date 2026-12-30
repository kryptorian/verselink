//! Linux: plays the app's own voice, records the microphone (both through ALSA, which PipeWire and
//! PulseAudio provide too) and watches the push-to-talk key.
//!
//! Without the app's neural voice, lines go to speech-dispatcher (`spd-say`) if the player has it
//! installed. There is no system speech recogniser on Linux, so voice commands need the built-in one.
use std::{
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use x11rb::{
    connection::Connection,
    protocol::{
        xinput::{ConnectionExt as _, Device, EventMask, KeyEventFlags, XIEventMask},
        xproto::{ConnectionExt as _, KeyButMask},
        Event,
    },
};

pub use super::mic::{listen_to, record_phrase};

pub struct Voice;

impl Voice {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }

    /// Speaks with speech-dispatcher, when it's installed; `--wait` returns when the line is done.
    pub fn speak(&mut self, text: &str, on_start: Option<super::OnStart>) -> Result<(), String> {
        let child = Command::new("spd-say").env_remove("LD_LIBRARY_PATH").args(["--wait", "--"]).arg(text).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        // The line still shows on the pages and overlays when there is nothing to say it with.
        if let Some(f) = on_start {
            f();
        }
        let mut child = child.map_err(|_| "No voice yet: download the neural voice on the Copilot page (or install speech-dispatcher).".to_owned())?;
        let start = Instant::now();
        while child.try_wait().map_err(|e| e.to_string())?.is_none() {
            if start.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("speech-dispatcher didn't finish the line.".into());
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        Ok(())
    }

    pub fn play_wav(&mut self, wav: &[u8], on_start: Option<super::OnStart>) -> Result<(), String> {
        let result = match parse_wav(wav) {
            Some(sound) => play(sound),
            None => Err("That sound isn't 16-bit PCM.".into()),
        };
        // Also run when there's no sound device, so the overlay text isn't held back.
        if let Some(f) = on_start {
            f();
        }
        let (stream, length, done) = result?;
        let start = Instant::now();
        while !done.load(Ordering::Relaxed) && start.elapsed() < length + Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(15));
        }
        // What was handed over last is still on its way to the speakers.
        std::thread::sleep(Duration::from_millis(60));
        drop(stream);
        Ok(())
    }
}

/// Mono samples and their rate.
struct Sound {
    samples: Vec<f32>,
    rate: u32,
}

impl Sound {
    /// The sample at output frame `i` of a device running at `rate` (linear interpolation).
    fn at(&self, i: usize, rate: u32) -> Option<f32> {
        let pos = i as f64 * self.rate as f64 / rate as f64;
        let k = pos as usize;
        let a = *self.samples.get(k)?;
        let b = self.samples.get(k + 1).copied().unwrap_or(0.0);
        Some(a + (b - a) * (pos - k as f64) as f32)
    }
}

fn parse_wav(wav: &[u8]) -> Option<Sound> {
    if wav.get(..4)? != b"RIFF" || wav.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut fmt) = (12, None);
    while let Some(head) = wav.get(at..at + 8) {
        let len = u32::from_le_bytes(head[4..8].try_into().ok()?) as usize;
        let body = &wav[at + 8..(at + 8).saturating_add(len).min(wav.len())];
        match &head[..4] {
            b"fmt " => {
                let n = |i: usize| body.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
                if n(0)? != 1 || n(14)? != 16 {
                    return None;
                }
                fmt = Some((n(2)?.max(1) as usize, u32::from_le_bytes(body.get(4..8)?.try_into().ok()?)));
            }
            b"data" => {
                let (channels, rate) = fmt?;
                let samples = body
                    .chunks_exact(2 * channels)
                    .map(|f| f.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).sum::<f32>() / channels as f32)
                    .collect();
                return (rate > 0).then_some(Sound { samples, rate });
            }
            _ => {}
        }
        at = (at + 8).checked_add(len)?.checked_add(len % 2)?;
    }
    None
}

/// Starts a sound on the default output. The flag is set once all of it was handed over.
fn play(sound: Sound) -> Result<(cpal::Stream, Duration, Arc<AtomicBool>), String> {
    let dev = cpal::default_host().default_output_device().ok_or("No sound output found.")?;
    let cfg = dev.default_output_config().map_err(|e| format!("Sound output: {e}"))?;
    let (rate, channels) = (cfg.sample_rate(), cfg.channels() as usize);
    let length = Duration::from_secs_f64(sound.samples.len() as f64 / sound.rate as f64);
    let done = Arc::new(AtomicBool::new(false));
    let next = AtomicUsize::new(0);
    let finished = done.clone();
    let fill = move |frames: usize, set: &mut dyn FnMut(usize, f32)| {
        for f in 0..frames {
            let v = sound.at(next.fetch_add(1, Ordering::Relaxed), rate);
            if v.is_none() {
                finished.store(true, Ordering::Relaxed);
            }
            for c in 0..channels {
                set(f * channels + c, v.unwrap_or(0.0));
            }
        }
    };
    let on_err = |e: cpal::Error| eprintln!("[speech] {e}");
    let config: cpal::StreamConfig = cfg.clone().into();
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_output_stream(config, move |d: &mut [f32], _: &_| fill(d.len() / channels, &mut |i, v| d[i] = v), on_err, None),
        cpal::SampleFormat::I16 => dev.build_output_stream(config, move |d: &mut [i16], _: &_| fill(d.len() / channels, &mut |i, v| d[i] = (v * 32767.0) as i16), on_err, None),
        cpal::SampleFormat::I32 => dev.build_output_stream(config, move |d: &mut [i32], _: &_| fill(d.len() / channels, &mut |i, v| d[i] = (v as f64 * 2147483647.0) as i32), on_err, None),
        f => return Err(format!("Sound output format {f:?} isn't supported.")),
    }
    .map_err(|e| format!("Sound output: {e}"))?;
    stream.play().map_err(|e| format!("Sound output: {e}"))?;
    Ok((stream, length, done))
}

// ---------------------------------------------------------------- push-to-talk key

pub fn press_shortcut(_k: super::KeySpec) -> Result<(), String> {
    Err("Pressing the shortcut for you works only on Windows. Press it yourself: VerseLink saves the same minute.".into())
}

/// Watches keys with X11's "raw" input events: they only report the press, so the game still gets
/// it. This works on X11, and on Wayland while an X11 (XWayland) window has focus, which is how
/// the game runs under Wine and Proton by default. Wayland itself never shows apps other keys.
pub fn watch_keys(on_press: Box<dyn Fn(super::KeyPress) + Send>) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("Key watcher: {e}");
    let (conn, screen) = x11rb::connect(None).map_err(|e| format!("Key watcher: no X11 display ({e})"))?;
    let root = conn.setup().roots[screen].root;
    let version = conn.xinput_xi_query_version(2, 1).map_err(|e| fail(&e))?.reply().map_err(|e| fail(&e))?;
    if (version.major_version, version.minor_version) < (2, 1) {
        return Err("Key watcher: this X server is too old (XInput 2.1 needed).".into());
    }
    let mask = EventMask { deviceid: Device::ALL_MASTER.into(), mask: vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_BUTTON_PRESS] };
    conn.xinput_xi_select_events(root, &[mask]).map_err(|e| fail(&e))?.check().map_err(|e| fail(&e))?;
    let mut keys = KeyTable::read(&conn)?;
    std::thread::Builder::new()
        .name("ptt-keys".into())
        .spawn(move || loop {
            let vk = match conn.wait_for_event() {
                Ok(Event::XinputRawKeyPress(e)) if !e.flags.contains(KeyEventFlags::KEY_REPEAT) => keys.vk(e.detail),
                Ok(Event::XinputRawButtonPress(e)) => match e.detail {
                    2 => Some(0x04),
                    8 => Some(0x05),
                    9 => Some(0x06),
                    _ => None,
                },
                // Another keyboard layout was picked.
                Ok(Event::MappingNotify(_)) => {
                    if let Ok(k) = KeyTable::read(&conn) {
                        keys = k;
                    }
                    None
                }
                Ok(_) => None,
                Err(e) => {
                    eprintln!("[voice] key watcher stopped: {e}");
                    break;
                }
            };
            let Some(vk) = vk else { continue };
            let held = conn.query_pointer(root).ok().and_then(|c| c.reply().ok()).map(|r| r.mask).unwrap_or_default();
            on_press(super::KeyPress { vk, ctrl: held.contains(KeyButMask::CONTROL), shift: held.contains(KeyButMask::SHIFT), alt: held.contains(KeyButMask::MOD1) });
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Asks X11 which keys are down. Its side mouse buttons can't be asked for.
pub fn held(vk: u32) -> Option<bool> {
    thread_local!(static X: Option<(x11rb::rust_connection::RustConnection, KeyTable)> = {
        x11rb::connect(None).ok().and_then(|(c, _)| KeyTable::read(&c).ok().map(|k| (c, k)))
    });
    X.with(|x| {
        let (conn, keys) = x.as_ref()?;
        let down = conn.query_keymap().ok()?.reply().ok()?.keys;
        let mut known = false;
        for code in 8..=255u32 {
            if keys.vk(code) == Some(vk) {
                known = true;
                if down[code as usize / 8] & (1 << (code % 8)) != 0 {
                    return Some(true);
                }
            }
        }
        known.then_some(false)
    })
}

/// X11 key codes to the key numbers KeySpec uses, for the current keyboard layout.
struct KeyTable {
    first: u8,
    per_code: usize,
    syms: Vec<u32>,
}

impl KeyTable {
    fn read(conn: &impl Connection) -> Result<Self, String> {
        let (first, last) = (conn.setup().min_keycode, conn.setup().max_keycode);
        let m = conn.get_keyboard_mapping(first, last - first + 1).map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
        Ok(Self { first, per_code: m.keysyms_per_keycode as usize, syms: m.keysyms })
    }

    fn vk(&self, code: u32) -> Option<u32> {
        let at = (code as usize).checked_sub(self.first as usize)? * self.per_code;
        // Plain and shifted symbol: the number pad's digits, and the number row on some layouts
        // (French), are the shifted ones.
        self.syms.get(at..at + self.per_code.min(2))?.iter().find_map(|s| vk_of_sym(*s))
    }
}

fn vk_of_sym(sym: u32) -> Option<u32> {
    Some(match sym {
        0x61..=0x7a => sym - 0x20,          // a-z
        0x41..=0x5a | 0x30..=0x39 => sym,   // A-Z, 0-9
        0xffbe..=0xffd5 => 0x70 + sym - 0xffbe, // F1-F24
        0xffb0..=0xffb9 => 0x60 + sym - 0xffb0, // number pad 0-9
        0xffaa | 0xffab => 0x6A + sym - 0xffaa, // number pad * and +
        0xffad => 0x6D,
        0xffae => 0x6E,
        0xffaf => 0x6F,
        0x20 => 0x20,
        0xff09 => 0x09,
        0xffe5 => 0x14, // Caps Lock
        0xff13 => 0x13, // Pause
        0xff14 => 0x91, // Scroll Lock
        0xff63 => 0x2D, // Insert
        0xffff => 0x2E, // Delete
        0xff50 => 0x24, // Home
        0xff57 => 0x23, // End
        0xff55 => 0x21, // Page Up
        0xff56 => 0x22, // Page Down
        0x60 | 0xfe50 => 0xC0, // grave
        _ => return None,
    })
}

pub struct Recognizer;

impl Recognizer {
    pub fn new(_phrases: &[&str]) -> Result<Self, String> {
        Err("Voice commands need the built-in recogniser. Download it once on the Copilot page.".into())
    }

    pub fn listen(&mut self) -> Result<super::Recognition, String> {
        Ok(super::Recognition::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_and_resampling() {
        let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        w.extend(24000u32.to_le_bytes());
        w.extend(48000u32.to_le_bytes());
        w.extend([2, 0, 16, 0]);
        w.extend(b"LIST\x03\0\0\0abc\0data\x04\0\0\0");
        w.extend([0, 0, 0, 0x40]);
        let s = parse_wav(&w).unwrap();
        assert_eq!((s.rate, s.samples.clone()), (24000, vec![0.0, 0.5]));
        assert_eq!([s.at(0, 48000), s.at(1, 48000), s.at(2, 48000), s.at(4, 48000)], [Some(0.0), Some(0.25), Some(0.5), None]);
        assert!(parse_wav(b"RIFF").is_none());
        assert!(parse_wav(b"not a wav file at all").is_none());
    }

    #[test]
    fn keys_match_the_players_spec() {
        let vk = |spec: &str| crate::KeySpec::parse(spec).map(|k| k.vk);
        assert_eq!(vk_of_sym(0xffc6), vk("F9"));
        assert_eq!(vk_of_sym(0x6f), vk("Ctrl+Shift+O"));
        assert_eq!(vk_of_sym(0xffb0), vk("Numpad0"));
        assert_eq!(vk_of_sym(0xff14), vk("ScrollLock"));
        // French layout: the "1" key gives & unless Shift is held.
        let t = KeyTable { first: 8, per_code: 2, syms: vec![0x26, 0x31, 0xff9e, 0xffb0] };
        assert_eq!(t.vk(8), vk("Digit1"));
        assert_eq!(t.vk(9), vk("Numpad0"), "number pad: the digit is the shifted symbol");
        assert_eq!(t.vk(200), None);
    }
}
