//! Speech output through OpenRouter (`/api/v1/audio/speech`), with the voice chosen on the phone.
//! Every sentence is kept in `<data>/tts-cache`, navigation says the same things again and again,
//! so most of them cost nothing after the first time. Without key, network or on any error the
//! built-in voice speaks (espeak-ng, `say` on macOS).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::settings::{Settings, DEFAULT_TTS_MODEL, DEFAULT_TTS_VOICE};
use crate::system;

const URL: &str = "https://openrouter.ai/api/v1/audio/speech";
const MAX_AUDIO: u64 = 8 * 1024 * 1024;

pub struct Tts {
    settings: Arc<Settings>,
    cache: PathBuf,
    playing: Mutex<Option<Child>>,
}

impl Tts {
    pub fn new(settings: Arc<Settings>, data_dir: &Path) -> Arc<Self> {
        let cache = data_dir.join("tts-cache");
        let _ = std::fs::create_dir_all(&cache);
        Arc::new(Self { settings, cache, playing: Mutex::new(None) })
    }

    /// Speaks in the background, a new sentence cuts off the one before.
    pub fn speak(self: &Arc<Self>, text: &str, language: &str) {
        let (tts, text, language) = (self.clone(), text.to_string(), language.to_string());
        std::thread::spawn(move || {
            if let Err(e) = tts.speak_now(&text) {
                eprintln!("[tts] {e}, using the built-in voice");
                system::speak(&text, &language);
            }
        });
    }

    fn speak_now(&self, text: &str) -> Result<(), String> {
        let values = self.settings.get();
        let model = if values.tts_model.is_empty() { DEFAULT_TTS_MODEL.to_string() } else { values.tts_model.clone() };
        if values.openrouter_key.is_empty() || model == "off" {
            return Err("no OpenRouter key".into());
        }
        // Gemini voices deliver wav, the others mp3
        let format = if model.starts_with("google/") { "wav" } else { "mp3" };
        let voice = if !values.tts_voice.is_empty() {
            Some(values.tts_voice.clone())
        } else if model.starts_with("google/") {
            Some(DEFAULT_TTS_VOICE.to_string())
        } else {
            None
        };

        let key = hex(&Sha256::digest(format!("{model}\n{}\n{text}", voice.as_deref().unwrap_or("")).as_bytes()));
        let file = self.cache.join(format!("{key}.{format}"));
        if !file.exists() {
            let mut body = json!({ "model": model, "input": text, "response_format": format });
            if let Some(voice) = &voice {
                body["voice"] = json!(voice);
            }
            let response = ureq::post(URL)
                .set("Authorization", &format!("Bearer {}", values.openrouter_key))
                .set("Content-Type", "application/json")
                .timeout(std::time::Duration::from_secs(15))
                .send_string(&body.to_string())
                .map_err(|e| format!("OpenRouter: {e}"))?;
            let mut audio = Vec::new();
            response.into_reader().take(MAX_AUDIO).read_to_end(&mut audio).map_err(|e| e.to_string())?;
            if audio.len() < 64 {
                return Err("empty audio".into());
            }
            let tmp = file.with_extension("part");
            std::fs::write(&tmp, &audio).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
        }
        self.play(&file)
    }

    fn play(&self, file: &Path) -> Result<(), String> {
        let mut playing = self.playing.lock().unwrap();
        if let Some(mut old) = playing.take() {
            let _ = old.kill();
        }
        let players: &[&str] = if cfg!(target_os = "macos") { &["afplay"] } else { &["pw-play", "paplay", "aplay"] };
        for player in players {
            if let Ok(child) = Command::new(player).arg(file).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                *playing = Some(child);
                return Ok(());
            }
        }
        Err("no audio player found".into())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
