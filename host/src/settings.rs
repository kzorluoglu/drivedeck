//! Settings that come from the phone (see setup.rs): AI key and voice, browser start page and
//! bookmarks, logins for the assistant, home and work. Stored in `<data>/settings.json`, readable only
//! by the user. Secrets never go back to a screen or a page, only whether they are set.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const DEFAULT_TTS_MODEL: &str = "google/gemini-3.8-flash-tts";
pub const DEFAULT_TTS_VOICE: &str = "Kore";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Bookmark {
    pub name: String,
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Login {
    pub site: String,
    pub user: String,
    #[serde(default)]
    pub password: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Values {
    pub openrouter_key: String,
    pub tts_model: String,
    pub tts_voice: String,
    pub assistant_model: String,
    pub stt_model: String,
    pub browser_home: String,
    pub bookmarks: Vec<Bookmark>,
    pub logins: Vec<Login>,
    pub home: String,
    pub work: String,
}

pub struct Settings {
    path: PathBuf,
    values: Mutex<Values>,
}

impl Settings {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("settings.json");
        let values = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self { path, values: Mutex::new(values) }
    }

    pub fn get(&self) -> Values {
        self.values.lock().unwrap().clone()
    }

    /// What the screen and the phone page may see: everything but secrets, which only say "set".
    pub fn public(&self) -> Value {
        let v = self.get();
        json!({
            "openrouterKey": !v.openrouter_key.is_empty(),
            "ttsModel": if v.tts_model.is_empty() { DEFAULT_TTS_MODEL } else { &v.tts_model },
            "ttsVoice": if v.tts_voice.is_empty() { DEFAULT_TTS_VOICE } else { &v.tts_voice },
            "assistantModel": if v.assistant_model.is_empty() { crate::assistant::DEFAULT_MODEL } else { &v.assistant_model },
            "sttModel": if v.stt_model.is_empty() { crate::assistant::DEFAULT_STT_MODEL } else { &v.stt_model },
            "browserHome": v.browser_home,
            "bookmarks": v.bookmarks,
            "logins": v.logins.iter().map(|l| json!({ "site": l.site, "user": l.user, "password": !l.password.is_empty() })).collect::<Vec<_>>(),
            "home": v.home,
            "work": v.work,
        })
    }

    /// Takes what the phone sent. Empty secrets keep the stored ones, so the page never needs them.
    pub fn merge(&self, incoming: Values) -> Result<(), String> {
        let mut values = self.values.lock().unwrap();
        let mut next = incoming;
        if next.openrouter_key.trim().is_empty() {
            next.openrouter_key = values.openrouter_key.clone();
        }
        next.openrouter_key = next.openrouter_key.trim().to_string();
        for login in &mut next.logins {
            if login.password.is_empty() {
                if let Some(old) = values.logins.iter().find(|o| o.site == login.site && o.user == login.user) {
                    login.password = old.password.clone();
                }
            }
        }
        next.logins.retain(|l| !l.site.trim().is_empty());
        next.bookmarks.retain(|b| b.url.starts_with("https://") || b.url.starts_with("http://"));
        if !next.browser_home.is_empty() && !next.browser_home.starts_with("https://") && !next.browser_home.starts_with("http://") {
            return Err("Die Startseite muss mit https:// beginnen".into());
        }
        write_private(&self.path, &serde_json::to_string_pretty(&next).map_err(|e| e.to_string())?)?;
        *values = next;
        Ok(())
    }
}

fn write_private(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_secrets_keep_the_stored_ones() {
        let dir = std::env::temp_dir().join(format!("dd-settings-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let settings = Settings::load(&dir);
        settings
            .merge(Values {
                openrouter_key: "sk-or-1".into(),
                logins: vec![Login { site: "a.example".into(), user: "me".into(), password: "pw".into() }],
                ..Default::default()
            })
            .unwrap();
        settings
            .merge(Values { logins: vec![Login { site: "a.example".into(), user: "me".into(), password: String::new() }], ..Default::default() })
            .unwrap();
        let v = Settings::load(&dir).get();
        assert_eq!(v.openrouter_key, "sk-or-1");
        assert_eq!(v.logins[0].password, "pw");
        assert_eq!(settings.public()["openrouterKey"], true);
        assert!(!settings.public().to_string().contains("sk-or-1"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
