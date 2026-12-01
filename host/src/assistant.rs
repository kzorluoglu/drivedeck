//! The assistant's connection to the world on Linux: the language model and speech recognition
//! through OpenRouter (key and models from the phone setup), and the microphone.
//!
//! Listening records 16 kHz mono from the default microphone (arecord, ffmpeg on macOS) and stops
//! by itself after a short pause once something was said.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::settings::Settings;

pub const DEFAULT_MODEL: &str = "anthropic/claude-haiku-5.5";
pub const DEFAULT_STT_MODEL: &str = "openai/whisper-large-v3-turbo";
const CHAT_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
const STT_URL: &str = "https://openrouter.ai/api/v1/audio/transcriptions";

const RATE: usize = 16_000;
const FRAME: usize = RATE / 50; // 20 ms
const MAX_SECONDS: f32 = 10.0;
const SILENCE_AFTER_SPEECH: Duration = Duration::from_millis(900);
const NOTHING_SAID: Duration = Duration::from_secs(5);

pub struct Assistant {
    settings: Arc<Settings>,
    recording: Mutex<Option<Child>>,
}

impl Assistant {
    pub fn new(settings: Arc<Settings>) -> Arc<Self> {
        Arc::new(Self { settings, recording: Mutex::new(None) })
    }

    fn key(&self) -> Result<String, String> {
        let key = self.settings.get().openrouter_key;
        if key.is_empty() {
            Err("Kein OpenRouter-Schlüssel: im Auto unter Steuerung, Verbindungen mit dem Handy einrichten".into())
        } else {
            Ok(key)
        }
    }

    pub fn model(&self) -> String {
        let model = self.settings.get().assistant_model;
        if model.is_empty() { DEFAULT_MODEL.into() } else { model }
    }

    /// One chat completion; the request comes from assistant.js (OpenAI format with tools).
    /// Answers {status, body} like the Android version did.
    pub fn llm(&self, request: &str) -> Value {
        let key = match self.key() {
            Ok(key) => key,
            Err(e) => return json!({ "error": e }),
        };
        let mut body: Value = match serde_json::from_str(request) {
            Ok(v) => v,
            Err(e) => return json!({ "error": format!("bad request: {e}") }),
        };
        if body.get("model").is_none() {
            body["model"] = json!(self.model());
        }
        let response = ureq::post(CHAT_URL)
            .set("Authorization", &format!("Bearer {key}"))
            .set("Content-Type", "application/json")
            .set("X-Title", "DriveDeck")
            .timeout(Duration::from_secs(60))
            .send_string(&body.to_string());
        match response {
            Ok(r) => json!({ "status": r.status(), "body": r.into_string().unwrap_or_default() }),
            Err(ureq::Error::Status(code, r)) => json!({ "status": code, "body": r.into_string().unwrap_or_default() }),
            Err(e) => json!({ "error": e.to_string() }),
        }
    }

    pub fn stop_listening(&self) {
        if let Some(mut child) = self.recording.lock().unwrap().take() {
            let _ = child.kill();
        }
    }

    /// Records until the driver stops speaking, then transcribes. {text} or {error}.
    pub fn listen(&self, language_tag: &str) -> Value {
        let result = self.key().and_then(|key| {
            let pcm = self.record()?;
            let language = language_tag.split('-').next().unwrap_or("de").to_string();
            self.transcribe(&key, &pcm, &language)
        });
        match result {
            Ok(text) => json!({ "text": text }),
            Err(e) => json!({ "error": e }),
        }
    }

    fn record(&self) -> Result<Vec<i16>, String> {
        let mut command = if cfg!(target_os = "macos") {
            let mut c = Command::new("ffmpeg");
            c.args(["-loglevel", "quiet", "-f", "avfoundation", "-i", ":0", "-ac", "1", "-ar", "16000", "-f", "s16le", "-"]);
            c
        } else {
            let mut c = Command::new("arecord");
            c.args(["-q", "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw"]);
            c
        };
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Kein Mikrofon-Programm: {e}"))?;
        let mut stdout = child.stdout.take().ok_or("no microphone output")?;
        *self.recording.lock().unwrap() = Some(child);

        let started = Instant::now();
        let mut samples: Vec<i16> = Vec::new();
        let mut frame = vec![0u8; FRAME * 2];
        let mut floor = 0.0f32;
        let mut frames = 0usize;
        let mut speech_at: Option<Instant> = None;
        let mut last_loud = Instant::now();
        loop {
            if stdout.read_exact(&mut frame).is_err() {
                break; // stopped by stop_listening or the device went away
            }
            let chunk: Vec<i16> = frame.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            let rms = (chunk.iter().map(|&s| (s as f32) * (s as f32)).sum::<f32>() / chunk.len() as f32).sqrt();
            samples.extend_from_slice(&chunk);
            frames += 1;
            // the first 300 ms learn the noise of the car
            if frames <= 15 {
                floor = floor.max(rms);
                continue;
            }
            if rms > (floor * 2.5).max(450.0) {
                speech_at.get_or_insert_with(Instant::now);
                last_loud = Instant::now();
            }
            let elapsed = started.elapsed();
            if speech_at.is_some() && last_loud.elapsed() > SILENCE_AFTER_SPEECH {
                break;
            }
            if speech_at.is_none() && elapsed > NOTHING_SAID {
                break;
            }
            if elapsed.as_secs_f32() > MAX_SECONDS {
                break;
            }
        }
        self.stop_listening();
        if speech_at.is_none() {
            return Err("Nichts gehört".into());
        }
        Ok(samples)
    }

    fn transcribe(&self, key: &str, pcm: &[i16], language: &str) -> Result<String, String> {
        let model = {
            let m = self.settings.get().stt_model;
            if m.is_empty() { DEFAULT_STT_MODEL.to_string() } else { m }
        };
        let body = json!({
            "model": model,
            "input_audio": { "data": base64(&wav(pcm)), "format": "wav" },
            "language": language,
        });
        let response = ureq::post(STT_URL)
            .set("Authorization", &format!("Bearer {key}"))
            .set("Content-Type", "application/json")
            .timeout(Duration::from_secs(30))
            .send_string(&body.to_string())
            .map_err(|e| match e {
                ureq::Error::Status(code, r) => format!("Spracherkennung {code}: {}", r.into_string().unwrap_or_default().chars().take(200).collect::<String>()),
                other => format!("Spracherkennung: {other}"),
            })?;
        let value: Value = serde_json::from_str(&response.into_string().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let text = value["text"].as_str().unwrap_or("").trim().to_string();
        if text.is_empty() {
            Err("Nichts verstanden".into())
        } else {
            Ok(text)
        }
    }
}

fn wav(pcm: &[i16]) -> Vec<u8> {
    let data = pcm.len() * 2;
    let mut out = Vec::with_capacity(44 + data);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&(RATE as u32).to_le_bytes());
    out.extend_from_slice(&((RATE * 2) as u32).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data as u32).to_le_bytes());
    pcm.iter().for_each(|s| out.extend_from_slice(&s.to_le_bytes()));
    out
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = match chunk.len() {
            3 => (chunk[0] as u32) << 16 | (chunk[1] as u32) << 8 | chunk[2] as u32,
            2 => (chunk[0] as u32) << 16 | (chunk[1] as u32) << 8,
            _ => (chunk[0] as u32) << 16,
        };
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(wav(&[0, 1]).len(), 48);
    }
}
