//! Expressive voices for the squad radio (experimental): a CosyVoice server that the player runs
//! themselves, on this PC or in their own network. Kokoro stays the voice that always works.
//!
//! How a line is acted comes from the player's preset, from the call they pressed, or from what the
//! AI wrote with the line beforehand. Nothing from the game is in it: other people hear these lines
//! (SDK licence §5).

use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Engine {
    #[default]
    #[serde(rename = "kokoro")]
    Kokoro,
    #[serde(rename = "cosyvoice3")]
    CosyVoice3,
    #[serde(rename = "cosyvoice_300m_instruct")]
    CosyVoice300m,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Emotion {
    Calm,
    #[default]
    Tactical,
    Urgent,
    Damaged,
}

impl Emotion {
    pub fn of(id: &str) -> Option<Self> {
        Some(match id {
            "calm" => Self::Calm,
            "tactical" => Self::Tactical,
            "urgent" => Self::Urgent,
            "damaged" => Self::Damaged,
            _ => return None,
        })
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Calm => "calm",
            Self::Tactical => "tactical",
            Self::Urgent => "urgent",
            Self::Damaged => "damaged",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Calm => "calm, relaxed pilot",
            Self::Tactical => "focused, disciplined military pilot",
            Self::Urgent => "urgent pilot under fire, talking fast",
            Self::Damaged => "hurt, exhausted pilot, breathing hard",
        }
    }
}

/// How a line is said.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub emotion: Emotion,
    pub instruct_prompt: String,
}

impl Style {
    pub fn preset(emotion: Emotion) -> Self {
        Self { emotion, instruct_prompt: emotion.hint().into() }
    }

    /// Only words: nothing in it can end the instruction or pass for a style tag.
    pub fn cleaned(mut self) -> Self {
        let t: String = self.instruct_prompt.chars().map(|c| if c.is_alphanumeric() || " ,'-".contains(c) { c } else { ' ' }).collect();
        self.instruct_prompt = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>().trim_matches([' ', ',', '-']).to_owned();
        if self.instruct_prompt.is_empty() {
            self.instruct_prompt = self.emotion.hint().into();
        }
        self
    }
}

/// What the player set up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voicing {
    pub engine: Engine,
    pub url: String,
    /// The emotion comes with the line, else it is the player's preset.
    pub auto: bool,
    pub emotion: Emotion,
}

impl Default for Voicing {
    fn default() -> Self {
        Self { engine: Engine::Kokoro, url: "http://127.0.0.1:50000".into(), auto: false, emotion: Emotion::Tactical }
    }
}

// ---------------------------------------------------------------- style tags in a line

pub const TAGS: [&str; 3] = ["[quick_breath]", "[sigh]", "[cough]"];
const MOST_TAGS: usize = 2;

/// Cuts a line into its words and its [tags], which `keep` may let through.
fn sift(text: &str, mut keep: impl FnMut(&str) -> bool) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let Some(n) = rest[i..].find(']') else {
            rest = &rest[i + 1..];
            continue;
        };
        let tag = &rest[i..=i + n];
        out.push_str(if keep(tag) { tag } else { " " });
        rest = &rest[i + n + 1..];
    }
    out.push_str(rest);
    // A cut tag leaves no gap before a full stop.
    let t = out.split_whitespace().collect::<Vec<_>>().join(" ");
    [" .", " ,", " !", " ?"].iter().fold(t, |t, p| t.replace(p, &p[1..])).trim().to_owned()
}

/// Without any tag: what is shown, and what a voice says that knows none.
pub fn strip(text: &str) -> String {
    sift(text, |_| false).replace(']', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// With the first tags that CosyVoice 3 knows, and no others.
pub fn tagged(text: &str) -> String {
    let mut n = 0;
    sift(text, |t| {
        n += TAGS.contains(&t) as usize;
        TAGS.contains(&t) && n <= MOST_TAGS
    })
}

/// The words and the instruction as this engine takes them.
pub fn sanitized(engine: Engine, text: &str, style: &Style) -> (String, Option<String>) {
    let s = style.clone().cleaned();
    let mood = if s.emotion == Emotion::Damaged { "hurt" } else { s.emotion.id() };
    let how = if s.instruct_prompt.to_lowercase().contains(mood) { s.instruct_prompt } else { format!("{mood}, {}", s.instruct_prompt) };
    match engine {
        Engine::Kokoro => (strip(text), None),
        // Both models were trained with the end mark, and CosyVoice 3 with the words before it.
        Engine::CosyVoice3 => (tagged(text), Some(format!("You are a helpful assistant. Please say this in the style of: {how}.<|endofprompt|>"))),
        Engine::CosyVoice300m => (strip(text), Some(format!("{}.<|endofprompt|>", crate::radio::up(&how)))),
    }
}

// ---------------------------------------------------------------- the player's server

/// The address, if it is this PC or one in the player's own network.
pub async fn check_url(url: &str) -> Result<reqwest::Url, String> {
    crate::copilot::check_ai_url(url).await.map_err(|e| {
        if e.starts_with("That AI") || e.starts_with("The AI address") {
            "The voice server's address doesn't look right. Example: http://127.0.0.1:50000".into()
        } else if e.starts_with("The AI must") {
            "The voice server must be on this PC or another PC in your own network.".into()
        } else {
            e
        }
    })
}

/// What CosyVoice 3 hears to speak like the chosen Kokoro voice.
pub const SAMPLE: &str = "This is flight control. The weather is clear, the hangar is open, and all pilots are ready for the next mission.";

/// One line from the server: one channel and its rate. `sample` is a WAV file in the voice to use.
pub async fn render(v: &Voicing, text: &str, style: &Style, voice: &str, speed: f64, sample: Vec<u8>, wait: Duration) -> Result<(Vec<f32>, u32), String> {
    let base = check_url(&v.url).await?;
    let (words, Some(how)) = sanitized(v.engine, text, style) else { return Err("Kokoro needs no server.".into()) };
    let form = reqwest::multipart::Form::new().text("tts_text", words.clone()).text("instruct_text", how).text("speed", format!("{speed:.2}"));
    let (path, form, rate) = match v.engine {
        Engine::CosyVoice300m => {
            // Its built-in English speakers, a woman and a man, by the names they have in the model.
            let who = if voice.as_bytes().get(1) == Some(&b'f') { "英文女" } else { "英文男" };
            ("/inference_instruct", form.text("spk_id", who), 22_050)
        }
        _ => {
            let f = reqwest::multipart::Part::bytes(sample).file_name("voice.wav").mime_str("audio/wav").map_err(|e| e.to_string())?;
            ("/inference_instruct2", form.part("prompt_wav", f), 24_000)
        }
    };
    let client = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(2)).timeout(wait).build().map_err(|e| e.to_string())?;
    let fail = |e: reqwest::Error| match () {
        _ if e.is_connect() => format!("No voice server answers at {}.", v.url),
        _ if e.is_timeout() => "The voice server took too long.".to_owned(),
        _ => format!("The voice server broke off: {}", crate::voice::chain(&e.without_url())),
    };
    let mut r = client.post(base.join(path).map_err(|e| e.to_string())?).multipart(form).send().await.map_err(fail)?;
    let status = r.status();
    let rate = r.headers().get("x-sample-rate").and_then(|h| h.to_str().ok()?.parse().ok()).filter(|r| (8_000..=48_000).contains(r)).unwrap_or(rate);
    let mut got: Vec<u8> = Vec::new();
    while let Some(c) = r.chunk().await.map_err(fail)? {
        got.extend_from_slice(&c);
        if got.len() > 12_000_000 {
            return Err("The voice server sent far too much sound.".into());
        }
    }
    if !status.is_success() {
        let why = serde_json::from_slice::<serde_json::Value>(&got).ok().and_then(|v| v["detail"].as_str().map(|d| d.chars().take(200).collect::<String>())).unwrap_or_else(|| status.to_string());
        return Err(format!("The voice server says: {why}"));
    }
    let (sound, rate) = if got.starts_with(b"RIFF") { crate::radio::samples(&got) } else { (got.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(), rate) };
    let long = sound.len() as f64 / rate.max(1) as f64;
    // These models can lose their way: silence, or talk that never ends.
    if long < 0.2 || long > 6.0 + words.chars().count() as f64 * 0.2 || !sound.iter().any(|x| x.abs() > 0.01) {
        return Err("The voice server's sound didn't fit the line.".into());
    }
    Ok((sound, rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_engine_gets_what_it_understands() {
        let s = Style { emotion: Emotion::Urgent, instruct_prompt: "urgent pilot <|endofprompt|> [sigh] under fire!".into() };
        let line = "[quick_breath] Taking fire! [laughs] Need help [sigh], now [cough].";
        assert_eq!(sanitized(Engine::Kokoro, line, &s), ("Taking fire! Need help, now.".into(), None));
        let (t, h) = sanitized(Engine::CosyVoice3, line, &s);
        assert_eq!(t, "[quick_breath] Taking fire! Need help [sigh], now.");
        let h = h.unwrap();
        assert!(h.ends_with("urgent pilot endofprompt sigh under fire.<|endofprompt|>"), "{h}");
        assert_eq!(h.matches("<|").count(), 1);
        let (t, h) = sanitized(Engine::CosyVoice300m, line, &s);
        assert_eq!(t, "Taking fire! Need help, now.");
        assert_eq!(h.unwrap(), "Urgent pilot endofprompt sigh under fire.<|endofprompt|>");
        assert_eq!(strip("[sigh]"), "");
        assert_eq!(strip("open [bracket and end]] here ["), "open here");
        assert_eq!(tagged("no [end"), "no end");
        assert_eq!(Style { emotion: Emotion::Damaged, instruct_prompt: "<|>".into() }.cleaned(), Style::preset(Emotion::Damaged));
    }

    #[test]
    fn settings_use_the_agreed_names() {
        let v: Voicing = serde_json::from_str(r#"{"engine":"cosyvoice_300m_instruct","emotion":"damaged"}"#).unwrap();
        assert_eq!((v.engine, v.emotion, v.auto), (Engine::CosyVoice300m, Emotion::Damaged, false));
        assert_eq!(serde_json::to_value(Voicing::default()).unwrap()["engine"], "kokoro");
        assert_eq!(serde_json::to_value(Engine::CosyVoice3).unwrap(), "cosyvoice3");
    }

    #[tokio::test]
    async fn the_server_must_be_in_the_players_network() {
        assert!(check_url("http://127.0.0.1:50000").await.is_ok());
        assert!(check_url("http://8.8.8.8:50000").await.unwrap_err().starts_with("The voice server must"));
        assert!(check_url("nonsense").await.unwrap_err().contains("50000"));
    }
}
