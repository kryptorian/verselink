//! Offline speech on Windows, using the speech engine built into Windows:
//! * [`Listener`]: recognises one phrase from a fixed list (no dictation, nothing sent online).
//! * [`Speaker`]: speaks text with the installed Windows voices, or plays ready-made speech
//!   (WAV from the app's neural voice), one line after another.
//! On Linux (linux.rs) the app's neural voice and recogniser do the work: this crate plays the sound,
//! records the microphone and watches the push-to-talk key. On other systems all are stand-ins.

use std::sync::mpsc;

/// Called once, on the speech thread, the moment a line's sound starts playing.
pub type OnStart = Box<dyn FnOnce() + Send>;

enum Line {
    Text(String, Option<OnStart>),
    Wav(Vec<u8>, Option<OnStart>),
}

/// Speaks lines in order on its own thread.
pub struct Speaker {
    tx: mpsc::Sender<Line>,
}

impl Speaker {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Line>();
        std::thread::Builder::new()
            .name("speech-out".into())
            .spawn(move || {
                let mut engine = imp::Voice::new().map_err(|e| eprintln!("[speech] no voice: {e}")).ok();
                for line in rx {
                    if let Some(v) = engine.as_mut() {
                        let r = match line {
                            Line::Text(t, h) => v.speak(&t, h),
                            Line::Wav(w, h) => v.play_wav(&w, h),
                        };
                        if let Err(e) = r {
                            eprintln!("[speech] {e}");
                        }
                    }
                }
            })
            .expect("speech thread");
        Self { tx }
    }

    /// Speaks with the Windows voice.
    pub fn say(&self, text: &str) {
        let _ = self.tx.send(Line::Text(text.to_owned(), None));
    }

    /// Speaks with the Windows voice; `on_start` runs when the sound starts.
    pub fn say_then(&self, text: &str, on_start: OnStart) {
        let _ = self.tx.send(Line::Text(text.to_owned(), Some(on_start)));
    }

    /// Plays a WAV file (speech made by the app's own voice).
    pub fn play_wav(&self, wav: Vec<u8>) {
        let _ = self.tx.send(Line::Wav(wav, None));
    }

    /// Plays a WAV file; `on_start` runs when the sound starts (after any line before it ends).
    pub fn play_wav_then(&self, wav: Vec<u8>, on_start: OnStart) {
        let _ = self.tx.send(Line::Wav(wav, Some(on_start)));
    }
}

impl Default for Speaker {
    fn default() -> Self {
        Self::new()
    }
}

/// A short recording from the default microphone, for the app's own recogniser.
pub struct Recording {
    pub samples: Vec<f32>,
    pub rate: u32,
    pub channels: u16,
    /// The microphone it came from (Windows' name for it).
    pub mic: String,
}

impl Recording {
    /// Loudest sample, 0..1. Near zero means Windows gave the app silence (microphone blocked
    /// in Privacy settings, muted, or the wrong default device).
    pub fn peak(&self) -> f32 {
        self.samples.iter().fold(0.0f32, |m, x| m.max(x.abs()))
    }
}

pub mod front;
pub mod mixmic;
pub mod stream;

// ---------------------------------------------------------------- push-to-talk key

/// A push-to-talk key as the player wrote it: "F9", "Ctrl+Shift+V", "Mouse4", "Mouse5", "MouseMiddle".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeySpec {
    /// Windows virtual-key code (mouse buttons use VK_MBUTTON 4, VK_XBUTTON1 5, VK_XBUTTON2 6).
    pub vk: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl KeySpec {
    pub fn parse(spec: &str) -> Option<Self> {
        let mut k = KeySpec { vk: 0, ctrl: false, shift: false, alt: false };
        for part in spec.split('+').map(|p| p.trim().to_ascii_lowercase()) {
            match part.as_str() {
                "ctrl" | "control" | "commandorcontrol" | "cmdorctrl" => k.ctrl = true,
                "shift" => k.shift = true,
                "alt" | "option" => k.alt = true,
                key => {
                    if k.vk != 0 {
                        return None;
                    }
                    k.vk = vk_of(key)?;
                }
            }
        }
        (k.vk != 0).then_some(k)
    }

    /// Does this press match? Without modifiers in the spec, held modifiers don't matter (so the
    /// key still works while boosting with Shift); with them, they must be held.
    pub fn matches(&self, p: &KeyPress) -> bool {
        p.vk == self.vk && (!self.ctrl || p.ctrl) && (!self.shift || p.shift) && (!self.alt || p.alt)
    }
}

fn vk_of(key: &str) -> Option<u32> {
    let b = key.as_bytes();
    if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then_some(0x70 + n - 1);
    }
    if let Some(n) = key.strip_prefix("numpad").and_then(|n| n.parse::<u32>().ok()) {
        return (n <= 9).then_some(0x60 + n);
    }
    if b.len() == 1 && b[0].is_ascii_alphabetic() {
        return Some(b[0].to_ascii_uppercase() as u32);
    }
    if b.len() == 1 && b[0].is_ascii_digit() {
        return Some(b[0] as u32);
    }
    let digit = key.strip_prefix("digit").or_else(|| key.strip_prefix("key"));
    if let Some(d) = digit.filter(|d| d.len() == 1) {
        return vk_of(d);
    }
    Some(match key {
        "numpadmultiply" => 0x6A,
        "numpadadd" => 0x6B,
        "numpadsubtract" => 0x6D,
        "numpaddecimal" => 0x6E,
        "numpaddivide" => 0x6F,
        "mousemiddle" | "mouse3" => 0x04,
        "mouse4" | "xbutton1" => 0x05,
        "mouse5" | "xbutton2" => 0x06,
        "space" => 0x20,
        "tab" => 0x09,
        "capslock" => 0x14,
        "pause" => 0x13,
        "scrolllock" => 0x91,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "backquote" | "grave" => 0xC0,
        _ => return None,
    })
}

/// One press seen by [`watch_keys`] (key going down, not auto-repeat).
#[derive(Debug, Clone, Copy, Default)]
pub struct KeyPress {
    pub vk: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Watches key presses and mouse button presses anywhere in Windows, also while the game has
/// focus, without taking them away from the game (the game still sees the key). Only presses
/// are passed on, and only to `on_press` on the app's own thread; nothing is stored or sent.
/// Errors when the watcher can't be installed (the caller then falls back to a hotkey).
pub fn watch_keys(on_press: impl Fn(KeyPress) + Send + 'static) -> Result<(), String> {
    imp::watch_keys(Box::new(on_press))
}

/// Whether this key or mouse button is down now. None: that can't be told here.
pub fn held(vk: u32) -> Option<bool> {
    imp::held(vk)
}

/// Records from the default microphone while `keep` says so, at most `max_s` seconds, one channel. `open` is
/// called once, when the microphone really hears.
/// `picked` is the id of the microphone the player chose, or "". `heard` gets every piece of sound as it comes.
pub fn record_while(picked: &str, keep: &dyn Fn() -> bool, max_s: f32, open: &mut dyn FnMut(&str), heard: &mut dyn FnMut(&[f32], u32)) -> Result<Recording, String> {
    let mut r = Recording { samples: Vec::new(), rate: 1, channels: 1, mic: String::new() };
    let end = std::time::Instant::now() + std::time::Duration::from_secs_f32(max_s);
    imp::listen_to(picked, &|| keep() && std::time::Instant::now() < end, &mut |sound, rate, mic| {
        if r.samples.is_empty() && !sound.is_empty() {
            open(mic);
        }
        if r.mic.is_empty() {
            r.mic = mic.to_owned();
        }
        r.rate = rate.max(1);
        r.samples.extend_from_slice(sound);
        heard(sound, r.rate);
    })?;
    Ok(r)
}

/// Presses a shortcut once, for the player's own video recorder. Only while this app's window is
/// in front, so a made-up key press never reaches the game, and only with a modifier or an F key. F13 to F24 may be
/// pressed any time: no keyboard has them and the game doesn't use them.
pub fn press_shortcut(spec: &str) -> Result<(), String> {
    let k = KeySpec::parse(spec).filter(|k| k.ctrl || k.alt || k.shift || (0x70..=0x87).contains(&k.vk)).ok_or("That shortcut can't be pressed.")?;
    imp::press_shortcut(k)
}

/// Records one spoken phrase: waits up to `wait_s` for speech to start, then stops after a short
/// pause or `max_s` seconds. Only runs while called (one push-to-talk press).
pub fn record_phrase(wait_s: f32, max_s: f32) -> Result<Recording, String> {
    imp::record_phrase(wait_s, max_s)
}

/// Keeps the default microphone open while `keep` says so, and hands on the sound (one channel) as it comes. Only
/// for what the player switched on (kill words). Returns when `keep` is over, or with the reason it can't go on.
pub fn listen_open(keep: &dyn Fn() -> bool, heard: &mut dyn FnMut(&[f32], u32)) -> Result<(), String> {
    imp::listen_to("", keep, &mut |sound, rate, _| heard(sound, rate))
}

#[derive(Debug, Clone, Default)]
pub struct Recognition {
    pub text: Option<String>,
    pub alternates: Vec<String>,
    /// Windows heard speech at all (false: silence or timeout).
    pub had_speech: bool,
}

/// Recognises one phrase from a fixed list. Create it once; each `listen` waits for one phrase.
pub struct Listener(imp::Recognizer);

impl Listener {
    pub fn new(phrases: &[&str]) -> Result<Self, String> {
        imp::Recognizer::new(phrases).map(Self)
    }

    /// Waits for one phrase. `text` is set only when a phrase from the list was heard clearly;
    /// `alternates` are Windows' other guesses (best first) when it wasn't sure.
    pub fn listen(&mut self) -> Result<Recognition, String> {
        self.0.listen()
    }
}

// Microphone recording, the same on Windows and Linux.
#[cfg(any(windows, target_os = "linux"))]
mod mic {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// The picked microphone, or the system's default. A virtual cable often makes itself the default when it is
    /// installed, and nobody talks into that: then it is the first real microphone.
    fn choose(host: &cpal::Host, picked: &str) -> Result<cpal::Device, String> {
        use crate::mixmic::Device;
        use cpal::traits::{DeviceTrait, HostTrait};
        if !picked.is_empty() {
            return picked.parse().ok().and_then(|id| host.device_by_id(&id)).ok_or("The microphone you picked isn't there. Plug it in, or pick another.".into());
        }
        let cable = |d: &cpal::Device| d.description().is_ok_and(|n| Device { id: String::new(), name: n.name().to_owned() }.cable());
        let usual = host.default_input_device();
        if usual.as_ref().is_none_or(cable) {
            if let Some(d) = host.input_devices().ok().and_then(|mut l| l.find(|d| !cable(d))) {
                return Ok(d);
            }
        }
        usual.ok_or("No microphone found. Check your sound settings.".into())
    }

    /// Whether a microphone goes on after this. A short gap in the sound, which a busy PC makes, isn't its end.
    pub(super) fn goes_on(k: cpal::ErrorKind) -> bool {
        matches!(k, cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged)
    }

    /// Starts a microphone. `lost` turns true when it stops working (unplugged).
    fn open(picked: &str, buf: Arc<Mutex<Vec<f32>>>, lost: Arc<AtomicBool>) -> Result<(cpal::Stream, u32, u16, String), String> {
        use cpal::traits::{DeviceTrait, StreamTrait};
        let dev = choose(&cpal::default_host(), picked)?;
        let mic = dev.description().map(|d| d.name().to_owned()).unwrap_or_else(|_| "default microphone".into());
        let cfg = dev.default_input_config().map_err(|e| format!("Microphone: {e}"))?;
        let rate = cfg.sample_rate();
        let channels = cfg.channels();
        let b2 = buf;
        let on_err = move |e: cpal::Error| {
            eprintln!("[mic] {e}");
            if !goes_on(e.kind()) {
                lost.store(true, Ordering::Relaxed);
            }
        };
        let config: cpal::StreamConfig = cfg.clone().into();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(config.clone(), move |d: &[f32], _: &_| b2.lock().unwrap().extend_from_slice(d), on_err, None),
            cpal::SampleFormat::I16 => dev.build_input_stream(config.clone(), move |d: &[i16], _: &_| b2.lock().unwrap().extend(d.iter().map(|x| *x as f32 / 32768.0)), on_err, None),
            cpal::SampleFormat::U16 => dev.build_input_stream(config.clone(), move |d: &[u16], _: &_| b2.lock().unwrap().extend(d.iter().map(|x| (*x as f32 - 32768.0) / 32768.0)), on_err, None),
            cpal::SampleFormat::I32 => dev.build_input_stream(config.clone(), move |d: &[i32], _: &_| b2.lock().unwrap().extend(d.iter().map(|x| *x as f32 / 2147483648.0)), on_err, None),
            f => return Err(format!("Microphone format {f:?} isn't supported.")),
        }
        .map_err(|e| format!("Microphone: {e}"))?;
        stream.play().map_err(|e| format!("Microphone: {e}"))?;
        Ok((stream, rate, channels, mic))
    }

    pub fn listen_to(picked: &str, keep: &dyn Fn() -> bool, heard: &mut dyn FnMut(&[f32], u32, &str)) -> Result<(), String> {
        let (buf, lost): (Arc<Mutex<Vec<f32>>>, Arc<AtomicBool>) = Default::default();
        let (stream, rate, channels, mic) = open(picked, buf.clone(), lost.clone())?;
        while keep() {
            std::thread::sleep(Duration::from_millis(100));
            if lost.load(Ordering::Relaxed) {
                return Err("The microphone stopped working.".into());
            }
            let sound = std::mem::take(&mut *buf.lock().unwrap());
            let one: Vec<f32> = sound.chunks_exact(channels.max(1) as usize).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
            heard(&one, rate, &mic);
        }
        drop(stream);
        Ok(())
    }

    pub fn record_phrase(wait_s: f32, max_s: f32) -> Result<super::Recording, String> {
        let buf: Arc<Mutex<Vec<f32>>> = Arc::default();
        let (stream, rate, channels, mic) = open("", buf.clone(), Arc::default())?;
        let per_s = rate as usize * channels as usize;
        let win = per_s / 50; // 20 ms
        let start = std::time::Instant::now();
        let mut floor = f32::MAX;
        let mut spoke_at: Option<usize> = None;
        let mut quiet_since = 0usize;
        loop {
            std::thread::sleep(Duration::from_millis(40));
            let data = buf.lock().unwrap();
            let n = data.len() / win;
            let rms = |i: usize| (data[i * win..(i + 1) * win].iter().map(|x| x * x).sum::<f32>() / win as f32).sqrt();
            for i in quiet_since.max(spoke_at.unwrap_or(0))..n {
                let e = rms(i);
                if i < 10 || spoke_at.is_none() {
                    floor = floor.min(e.max(0.001));
                }
                let loud = e > (floor * 3.5).max(0.012);
                match spoke_at {
                    None if loud => spoke_at = Some(i),
                    Some(_) if loud => quiet_since = i + 1,
                    _ => {}
                }
                if spoke_at.is_some() && !loud && quiet_since == 0 {
                    quiet_since = i;
                }
            }
            let secs = start.elapsed().as_secs_f32();
            let done = match spoke_at {
                None => secs > wait_s,
                // 0.7 s of quiet after speech ends the phrase.
                Some(_) => n.saturating_sub(quiet_since) >= 35 && quiet_since > 0,
            };
            if done || secs > max_s {
                break;
            }
        }
        drop(stream);
        let samples = std::mem::take(&mut *buf.lock().unwrap());
        Ok(super::Recording { samples, rate, channels, mic })
    }
}

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use windows_collections::IIterable;

    use windows::{
        core::HSTRING,
        Foundation::TimeSpan,
        Media::{
            Core::MediaSource,
            Playback::{MediaPlaybackState, MediaPlayer},
            SpeechRecognition::{SpeechRecognitionConfidence, SpeechRecognitionListConstraint, SpeechRecognitionResultStatus, SpeechRecognizer},
            SpeechSynthesis::SpeechSynthesizer,
        },
        Storage::Streams::{DataWriter, IRandomAccessStream, InMemoryRandomAccessStream},
    };

    fn err(e: windows::core::Error) -> String {
        format!("{} ({:#x})", e.message(), e.code().0)
    }

    pub struct Voice {
        synth: SpeechSynthesizer,
        player: MediaPlayer,
    }

    impl Voice {
        pub fn new() -> Result<Self, String> {
            Ok(Self { synth: SpeechSynthesizer::new().map_err(err)?, player: MediaPlayer::new().map_err(err)? })
        }

        pub fn speak(&mut self, text: &str, on_start: Option<super::OnStart>) -> Result<(), String> {
            let stream = self.synth.SynthesizeTextToStreamAsync(&HSTRING::from(text)).map_err(err)?.join().map_err(err)?;
            let source = MediaSource::CreateFromStream(&stream, &stream.ContentType().map_err(err)?).map_err(err)?;
            self.play(&source, on_start)
        }

        pub fn play_wav(&mut self, wav: &[u8], on_start: Option<super::OnStart>) -> Result<(), String> {
            let mem = InMemoryRandomAccessStream::new().map_err(err)?;
            let writer = DataWriter::CreateDataWriter(&mem).map_err(err)?;
            writer.WriteBytes(wav).map_err(err)?;
            writer.StoreAsync().map_err(err)?.join().map_err(err)?;
            writer.FlushAsync().map_err(err)?.join().map_err(err)?;
            writer.DetachStream().map_err(err)?;
            mem.Seek(0).map_err(err)?;
            let stream: IRandomAccessStream = mem.into();
            let source = MediaSource::CreateFromStream(&stream, &HSTRING::from("audio/wav")).map_err(err)?;
            self.play(&source, on_start)
        }

        fn play(&mut self, source: &MediaSource, on_start: Option<super::OnStart>) -> Result<(), String> {
            self.player.SetSource(source).map_err(err)?;
            self.player.Play().map_err(err)?;
            if let Some(f) = on_start {
                f();
            }
            // Wait for this line to finish before the next one.
            let session = self.player.PlaybackSession().map_err(err)?;
            std::thread::sleep(Duration::from_millis(150));
            for _ in 0..600 {
                match session.PlaybackState().map_err(err)? {
                    MediaPlaybackState::Playing | MediaPlaybackState::Opening | MediaPlaybackState::Buffering => std::thread::sleep(Duration::from_millis(50)),
                    _ => break,
                }
            }
            Ok(())
        }
    }

    // Low-level keyboard and mouse hooks: the hook procedures only note the press and hand it to
    // a channel (Windows drops hooks that take too long), a separate thread calls back.
    mod keys {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{mpsc, OnceLock};
        use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, SetWindowsHookExW, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_MBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN,
        };

        static TX: OnceLock<mpsc::Sender<super::super::KeyPress>> = OnceLock::new();
        static DOWN: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];

        fn held(vks: &[usize]) -> bool {
            vks.iter().any(|v| DOWN[*v].load(Ordering::Relaxed))
        }

        fn send(vk: u32) {
            let p = super::super::KeyPress { vk, ctrl: held(&[0x11, 0xA2, 0xA3]), shift: held(&[0x10, 0xA0, 0xA1]), alt: held(&[0x12, 0xA4, 0xA5]) };
            if let Some(tx) = TX.get() {
                let _ = tx.send(p);
            }
        }

        unsafe extern "system" fn kb(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
            if code >= 0 {
                let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
                let vk = (k.vkCode & 0xFF) as usize;
                match w.0 as u32 {
                    WM_KEYDOWN | WM_SYSKEYDOWN => {
                        // Auto-repeat while held is not a new press.
                        if !DOWN[vk].swap(true, Ordering::Relaxed) {
                            send(vk as u32);
                        }
                    }
                    WM_KEYUP | WM_SYSKEYUP => DOWN[vk].store(false, Ordering::Relaxed),
                    _ => {}
                }
            }
            unsafe { CallNextHookEx(None, code, w, l) }
        }

        unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
            if code >= 0 {
                match w.0 as u32 {
                    WM_MBUTTONDOWN => send(0x04),
                    WM_XBUTTONDOWN => {
                        let m = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
                        send(if (m.mouseData >> 16) & 0xFFFF == 2 { 0x06 } else { 0x05 });
                    }
                    _ => {}
                }
            }
            unsafe { CallNextHookEx(None, code, w, l) }
        }

        pub fn watch(on_press: Box<dyn Fn(super::super::KeyPress) + Send>) -> Result<(), String> {
            let (tx, rx) = mpsc::channel();
            TX.set(tx).map_err(|_| "The key watcher is already running.".to_owned())?;
            std::thread::Builder::new()
                .name("ptt-keys".into())
                .spawn(move || {
                    for p in rx {
                        on_press(p);
                    }
                })
                .map_err(|e| e.to_string())?;
            let (ok_tx, ok_rx) = mpsc::channel::<Result<(), String>>();
            std::thread::Builder::new()
                .name("ptt-hook".into())
                .spawn(move || unsafe {
                    let module = GetModuleHandleW(None).ok().map(Into::into);
                    let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb), module, 0);
                    let m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0);
                    let _ = ok_tx.send(match (&k, &m) {
                        (Err(e), _) => Err(format!("Keyboard watcher: {}", super::err(e.clone()))),
                        _ => Ok(()),
                    });
                    if k.is_err() {
                        return;
                    }
                    // Hooks need a message loop on the thread that installed them.
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
                })
                .map_err(|e| e.to_string())?;
            ok_rx.recv().unwrap_or_else(|_| Err("Keyboard watcher stopped.".into()))
        }
    }

    pub fn watch_keys(on_press: Box<dyn Fn(super::KeyPress) + Send>) -> Result<(), String> {
        keys::watch(on_press)
    }

    pub fn held(vk: u32) -> Option<bool> {
        // The top bit: down at this moment, whoever has the focus.
        Some(unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk as i32) } < 0)
    }

    pub fn press_shortcut(k: super::KeySpec) -> Result<(), String> {
        use windows::Win32::UI::{
            Input::KeyboardAndMouse::{MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY},
            WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
        };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
        let unused = !k.ctrl && !k.alt && !k.shift && (0x7C..=0x87).contains(&k.vk);
        if pid != std::process::id() && !unused {
            return Err("VerseLink isn't the window in front, so the shortcut wasn't pressed.".into());
        }
        let mut keys: Vec<u32> = vec![];
        keys.extend(k.ctrl.then_some(0x11));
        keys.extend(k.alt.then_some(0x12));
        keys.extend(k.shift.then_some(0x10));
        keys.push(k.vk);
        let send = |vk: u32, up: bool| {
            let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
            // Page Up, Page Down, End, Home, Insert and Delete.
            if (0x21..=0x24).contains(&vk) || matches!(vk, 0x2D | 0x2E) {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(vk as u16), wScan: unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) } as u16, dwFlags: flags, ..Default::default() };
            unsafe { SendInput(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }], size_of::<INPUT>() as i32) == 1 }
        };
        let down = keys.iter().filter(|vk| send(**vk, false)).count() == keys.len();
        std::thread::sleep(Duration::from_millis(60));
        // Always let go of everything, also when a press failed.
        for vk in keys.iter().rev() {
            send(*vk, true);
        }
        if down { Ok(()) } else { Err("Windows didn't accept the shortcut.".into()) }
    }

    pub use super::mic::{listen_to, record_phrase};

    pub struct Recognizer {
        rec: SpeechRecognizer,
    }

    impl Recognizer {
        pub fn new(phrases: &[&str]) -> Result<Self, String> {
            let rec = SpeechRecognizer::new().map_err(err)?;
            let list: Vec<HSTRING> = phrases.iter().map(|p| HSTRING::from(*p)).collect();
            let iterable: IIterable<HSTRING> = IIterable::from(list);
            let constraint = SpeechRecognitionListConstraint::Create(&iterable).map_err(err)?;
            rec.Constraints().map_err(err)?.Append(&constraint).map_err(err)?;
            let compiled = rec.CompileConstraintsAsync().map_err(err)?.join().map_err(err)?;
            if compiled.Status().map_err(err)? != SpeechRecognitionResultStatus::Success {
                return Err("Windows couldn't set up speech recognition. Check Settings › Time & language › Speech, and that an English speech language is installed.".into());
            }
            let t = rec.Timeouts().map_err(err)?;
            // TimeSpan counts 100 ns ticks.
            t.SetInitialSilenceTimeout(TimeSpan { Duration: 4 * 10_000_000 }).map_err(err)?;
            t.SetEndSilenceTimeout(TimeSpan { Duration: 6_000_000 }).map_err(err)?;
            Ok(Self { rec })
        }

        pub fn listen(&mut self) -> Result<super::Recognition, String> {
            let r = self.rec.RecognizeAsync().map_err(err)?.join().map_err(err)?;
            if r.Status().map_err(err)? != SpeechRecognitionResultStatus::Success {
                return Ok(super::Recognition::default());
            }
            let conf = r.Confidence().map_err(err)?;
            let text = r.Text().map_err(err)?.to_string();
            let mut alternates: Vec<String> = Vec::new();
            if !text.is_empty() {
                alternates.push(text.clone());
            }
            if let Ok(alts) = r.GetAlternates(3) {
                for a in alts {
                    if let Ok(t) = a.Text() {
                        let t = t.to_string();
                        if !t.is_empty() && !alternates.contains(&t) {
                            alternates.push(t);
                        }
                    }
                }
            }
            let sure = !text.is_empty() && conf != SpeechRecognitionConfidence::Rejected && conf != SpeechRecognitionConfidence::Low;
            if conf == SpeechRecognitionConfidence::Rejected {
                alternates.truncate(0);
            }
            Ok(super::Recognition { text: sure.then_some(text), alternates, had_speech: true })
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub struct Voice;
    impl Voice {
        pub fn new() -> Result<Self, String> {
            Ok(Self)
        }
        pub fn speak(&mut self, text: &str, on_start: Option<super::OnStart>) -> Result<(), String> {
            println!("[speech] {text}");
            if let Some(f) = on_start {
                f();
            }
            Ok(())
        }
        pub fn play_wav(&mut self, wav: &[u8], on_start: Option<super::OnStart>) -> Result<(), String> {
            println!("[speech] (neural voice, {} bytes)", wav.len());
            if let Some(f) = on_start {
                f();
            }
            Ok(())
        }
    }
    pub fn record_phrase(_wait_s: f32, _max_s: f32) -> Result<super::Recording, String> {
        Err("The microphone is used by the Windows desktop app.".into())
    }
    pub fn listen_to(_picked: &str, _keep: &dyn Fn() -> bool, _heard: &mut dyn FnMut(&[f32], u32, &str)) -> Result<(), String> {
        Err("The microphone is used by the Windows desktop app.".into())
    }
    pub fn held(_vk: u32) -> Option<bool> {
        None
    }
    pub fn watch_keys(_on_press: Box<dyn Fn(super::KeyPress) + Send>) -> Result<(), String> {
        Err("Watching keys needs Windows.".into())
    }
    pub fn press_shortcut(_k: super::KeySpec) -> Result<(), String> {
        Err("Pressing a shortcut needs Windows.".into())
    }
    pub struct Recognizer;
    impl Recognizer {
        pub fn new(_phrases: &[&str]) -> Result<Self, String> {
            Err("Voice commands need the Windows desktop app.".into())
        }
        pub fn listen(&mut self) -> Result<super::Recognition, String> {
            Ok(super::Recognition::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_specs() {
        assert_eq!(KeySpec::parse("F9"), Some(KeySpec { vk: 0x78, ctrl: false, shift: false, alt: false }));
        assert_eq!(KeySpec::parse("Ctrl+Shift+V"), Some(KeySpec { vk: 0x56, ctrl: true, shift: true, alt: false }));
        assert_eq!(KeySpec::parse("Mouse5").map(|k| k.vk), Some(0x06));
        assert_eq!(KeySpec::parse("Numpad0").map(|k| k.vk), Some(0x60));
        assert_eq!(KeySpec::parse("Ctrl+NumpadAdd").map(|k| k.vk), Some(0x6B));
        assert_eq!(KeySpec::parse("Digit7").map(|k| k.vk), Some(0x37));
        assert_eq!(KeySpec::parse("F25"), None);
        assert_eq!(KeySpec::parse("F9+F10"), None);
        assert_eq!(KeySpec::parse("Ctrl"), None);
        let f9 = KeySpec::parse("F9").unwrap();
        assert!(f9.matches(&KeyPress { vk: 0x78, shift: true, ..Default::default() }), "Shift held for boost still works");
        let cv = KeySpec::parse("Ctrl+V").unwrap();
        assert!(!cv.matches(&KeyPress { vk: 0x56, ..Default::default() }));
        assert!(cv.matches(&KeyPress { vk: 0x56, ctrl: true, ..Default::default() }));
    }
}
