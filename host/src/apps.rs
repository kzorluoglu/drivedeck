//! Installed apps and the app catalog.
//!
//! An app is a zip with `drivedeck.json` (the manifest) and its web files at the root. It is unpacked
//! to `<data>/apps/<id>/` and served under its own origin `ddapp://<id>/`, so apps cannot read each
//! other's storage or the shell's. The catalog is a JSON index (see `registry/`) that the store shows.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Largest app or catalog that is downloaded.
const MAX_DOWNLOAD: u64 = 50 * 1024 * 1024;
pub const MANIFEST: &str = "drivedeck.json";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_entry")]
    pub entry: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Like games and video in a Tesla: only usable while parked.
    #[serde(default, rename = "parkedOnly")]
    pub parked_only: bool,
}

fn default_entry() -> String {
    "index.html".into()
}

pub struct Apps {
    dir: PathBuf,
}

impl Apps {
    pub fn new(data_dir: &Path) -> Self {
        let dir = data_dir.join("apps");
        let _ = fs::create_dir_all(&dir);
        Self { dir }
    }

    pub fn installed(&self) -> Vec<Manifest> {
        let mut apps: Vec<Manifest> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .filter_map(|e| read_manifest(&e.path()).ok())
            .collect();
        apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        apps
    }

    /// Downloads and unpacks an app. `sha256` comes from the catalog and is checked when given.
    pub fn install(&self, url: &str, sha256: Option<&str>, expected_id: &str) -> Result<Manifest, String> {
        if !valid_id(expected_id) {
            return Err(format!("invalid app id {expected_id}"));
        }
        let bytes = fetch(url)?;
        if let Some(expected) = sha256.filter(|s| !s.is_empty()) {
            let actual = hex(&Sha256::digest(&bytes));
            if !actual.eq_ignore_ascii_case(expected) {
                return Err("checksum does not match the catalog".into());
            }
        }

        let staging = self.dir.join(format!(".install-{expected_id}"));
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
        let result = unpack(&bytes, &staging).and_then(|()| {
            let manifest = read_manifest(&staging)?;
            if manifest.id != expected_id {
                return Err(format!("the zip contains app {}, expected {expected_id}", manifest.id));
            }
            if !staging.join(&manifest.entry).is_file() {
                return Err(format!("entry file {} missing", manifest.entry));
            }
            Ok(manifest)
        });
        match result {
            Ok(manifest) => {
                let target = self.dir.join(expected_id);
                let _ = fs::remove_dir_all(&target);
                fs::rename(&staging, &target).map_err(|e| e.to_string())?;
                Ok(manifest)
            }
            Err(err) => {
                let _ = fs::remove_dir_all(&staging);
                Err(err)
            }
        }
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        if !valid_id(id) {
            return Err(format!("invalid app id {id}"));
        }
        fs::remove_dir_all(self.dir.join(id)).map_err(|e| e.to_string())
    }

    /// File of an installed app for the `ddapp://` protocol, None for unknown apps or bad paths.
    pub fn file(&self, id: &str, path: &str) -> Option<PathBuf> {
        if !valid_id(id) {
            return None;
        }
        let relative = Path::new(path);
        if relative.components().any(|c| !matches!(c, Component::Normal(_))) {
            return None;
        }
        Some(self.dir.join(id).join(relative)).filter(|p| p.is_file())
    }

    /// Fetches the catalog and keeps a copy, so the store still works offline.
    pub fn catalog(&self, url: &str) -> Result<String, String> {
        let cache = self.dir.join(".catalog.json");
        match fetch(url).and_then(|b| String::from_utf8(b).map_err(|e| e.to_string())) {
            Ok(text) => {
                serde_json::from_str::<serde_json::Value>(&text).map_err(|e| format!("catalog is not JSON: {e}"))?;
                let _ = fs::write(&cache, &text);
                Ok(text)
            }
            Err(err) => fs::read_to_string(&cache).map_err(|_| err),
        }
    }
}

/// Ids look like reverse domain names or simple slugs: lowercase letters, digits, dots and dashes.
fn valid_id(id: &str) -> bool {
    (3..=64).contains(&id.len())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
        && !id.starts_with('.')
        && !id.contains("..")
}

fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let text = fs::read_to_string(dir.join(MANIFEST)).map_err(|_| format!("{MANIFEST} missing"))?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|e| format!("{MANIFEST}: {e}"))?;
    if !valid_id(&manifest.id) {
        return Err(format!("invalid app id {}", manifest.id));
    }
    Ok(manifest)
}

fn unpack(bytes: &[u8], target: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a zip: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        // enclosed_name drops entries that would leave the target directory
        let Some(name) = entry.enclosed_name() else { continue };
        let path = target.join(name);
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut data = Vec::new();
        entry.read_to_end(&mut data).map_err(|e| e.to_string())?;
        fs::write(&path, data).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Reads an https:// or file:// URL (file:// is for local testing and development).
fn fetch(url: &str) -> Result<Vec<u8>, String> {
    if let Some(path) = url.strip_prefix("file://") {
        return fs::read(path).map_err(|e| format!("{path}: {e}"));
    }
    if !url.starts_with("https://") {
        return Err(format!("only https:// and file:// URLs are allowed: {url}"));
    }
    let response = ureq::get(url)
        .set("User-Agent", "DriveDeck")
        .call()
        .map_err(|e| format!("download failed: {e}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_DOWNLOAD + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_DOWNLOAD {
        return Err("download too large".into());
    }
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(files: &[(&str, &str)]) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut out);
        for (name, content) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        out.into_inner()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("drivedeck-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    const MANIFEST_JSON: &str = r#"{"id":"demo.hello","name":"Hello","version":"1.0.0"}"#;

    #[test]
    fn installs_checks_and_removes() {
        let dir = temp_dir("install");
        let apps = Apps::new(&dir);
        let zip = zip_with(&[(MANIFEST, MANIFEST_JSON), ("index.html", "<p>hi</p>")]);
        let file = dir.join("app.zip");
        fs::write(&file, &zip).unwrap();
        let url = format!("file://{}", file.display());

        assert!(apps.install(&url, Some("00"), "demo.hello").unwrap_err().contains("checksum"));
        assert!(apps.install(&url, None, "demo.other").unwrap_err().contains("expected demo.other"));

        let sha = hex(&Sha256::digest(&zip));
        assert_eq!(apps.install(&url, Some(&sha), "demo.hello").unwrap().name, "Hello");
        assert_eq!(apps.installed().len(), 1);
        assert!(apps.file("demo.hello", "index.html").is_some());
        assert!(apps.file("demo.hello", "../demo.hello/index.html").is_none());

        apps.remove("demo.hello").unwrap();
        assert!(apps.installed().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_paths_outside_the_app() {
        let dir = temp_dir("escape");
        let apps = Apps::new(&dir);
        let zip = zip_with(&[(MANIFEST, MANIFEST_JSON), ("index.html", "x"), ("../../evil.txt", "x")]);
        let file = dir.join("app.zip");
        fs::write(&file, &zip).unwrap();
        apps.install(&format!("file://{}", file.display()), None, "demo.hello").unwrap();
        assert!(!dir.join("evil.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_ids() {
        assert!(valid_id("de.koray.weather"));
        assert!(!valid_id("../x"));
        assert!(!valid_id("Big"));
        assert!(!valid_id("a"));
    }
}
