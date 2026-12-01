//! DriveDeck host: opens one window, loads the web UI from the `ui` directory over the
//! `drivedeck://` protocol and answers the messages the UI sends through `window.TBox` and
//! `window.DriveDeck`. Installed apps are served under `ddapp://<app id>/`.
//!
//! Environment variables:
//! - `DRIVEDECK_UI`: path of the UI directory (default: `ui` next to the binary, then the repo).
//! - `DRIVEDECK_DATA`: where apps and caches live (default: `$XDG_DATA_HOME/drivedeck`).
//! - `DRIVEDECK_CATALOG`: URL of the app catalog, https:// or file://.
//! - `DRIVEDECK_FULLSCREEN=1`: borderless full screen, used in the car.
//! - `DRIVEDECK_INIT_JS`: script that runs before the page, for development.
//! - `DRIVEDECK_KIT`: path of the kit directory with `layout.json` (default: `kit` next to the binary).
//! - `DRIVEDECK_COMPOSITOR_FD`: set by the DriveDeck compositor, see `native.rs`.

mod apps;
mod assistant;
#[cfg(unix)]
mod cdp;
#[cfg(unix)]
mod native;
mod settings;
mod setup;
mod system;
mod tts;

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::{json, Value};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Fullscreen, WindowBuilder};
use wry::http::{header::CONTENT_TYPE, Request, Response, StatusCode};
use wry::WebViewBuilder;

use apps::Apps;

/// Size of the 12.3 inch screen in the car, used as window size during development.
const SCREEN_WIDTH: f64 = 1920.0;
const SCREEN_HEIGHT: f64 = 720.0;

/// Built by the GitHub Action in `.github/workflows/registry.yml`.
const DEFAULT_CATALOG: &str = "https://kzorluoglu.github.io/drivedeck/index.json";

/// Work the IPC handler hands over to the event loop, which owns the web view.
enum UserEvent {
    Eval(String),
}

/// A message from the UI. Messages with a `callId` expect an answer.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Message {
    Log { level: String, msg: String },
    SetVolume { value: f64 },
    Speak { text: String },
    SetSpeechLanguage { tag: String },
    Catalog { call_id: u64 },
    InstalledApps { call_id: u64 },
    InstallApp { call_id: u64, id: String, url: String, sha256: Option<String> },
    RemoveApp { call_id: u64, id: String },
    NativeOpen { call_id: u64, id: String, rect: native::Rect },
    NativeHide,
    NativeClose { id: String },
    NativeReply { call_id: u64, ok: bool, value: Value },
    /// QR code setup from the phone, see setup.rs
    SetupStart { call_id: u64 },
    SetupStop,
    Settings { call_id: u64 },
    /// The Android device calls of the assistant: llm, listen, stopListen, eval, fillLogin, load, back.
    /// Answers go to window.core.native(id, payload) like on Android.
    Device { id: u64, op: String, arg: String },
}

struct Host {
    proxy: EventLoopProxy<UserEvent>,
    apps: Arc<Apps>,
    catalog_url: String,
    language: Mutex<String>,
    native: Arc<native::Native>,
    settings: Arc<settings::Settings>,
    setup: Arc<setup::Setup>,
    tts: Arc<tts::Tts>,
    assistant: Arc<assistant::Assistant>,
}

fn main() -> wry::Result<()> {
    let ui_dir = find_ui_dir().unwrap_or_else(|| {
        eprintln!("UI directory not found, set DRIVEDECK_UI");
        std::process::exit(1);
    });
    let data_dir = data_dir();
    println!("[drivedeck] UI from {}, data in {}", ui_dir.display(), data_dir.display());

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();

    let mut window = WindowBuilder::new()
        .with_title("DriveDeck")
        .with_inner_size(LogicalSize::new(SCREEN_WIDTH, SCREEN_HEIGHT));
    if std::env::var("DRIVEDECK_FULLSCREEN").as_deref() == Ok("1") {
        window = window.with_decorations(false).with_fullscreen(Some(Fullscreen::Borderless(None)));
    }
    let window = window.build(&event_loop).expect("cannot create window");

    let kit_dir = find_kit_dir();
    let apps = Arc::new(Apps::new(&data_dir));
    let settings = Arc::new(settings::Settings::load(&data_dir));
    let agent_script = std::fs::read_to_string(ui_dir.join("agent-page.js")).unwrap_or_default();
    let native = native::Native::new(
        event_loop.create_proxy(),
        apps.clone(),
        settings.clone(),
        agent_script,
        kit_dir.as_ref().map(|d| d.join("layout.json")),
    );
    let assistant = assistant::Assistant::new(settings.clone());
    let saved_proxy = event_loop.create_proxy();
    let (saved_settings, saved_assistant) = (settings.clone(), assistant.clone());
    let setup = setup::Setup::new(settings.clone(), move |public| {
        let state = assistant_state(&saved_settings, &saved_assistant);
        let _ = saved_proxy.send_event(UserEvent::Eval(format!(
            "window.__drivedeck.setState({{ assistant: {state} }}); window.__drivedeck.settingsChanged({public})"
        )));
    });
    let tts = tts::Tts::new(settings.clone(), &data_dir);
    let initial_assistant = assistant_state(&settings, &assistant);
    let host = Host {
        assistant,
        settings,
        setup,
        tts,
        native: native.clone(),
        proxy: event_loop.create_proxy(),
        apps: apps.clone(),
        catalog_url: std::env::var("DRIVEDECK_CATALOG").unwrap_or_else(|_| DEFAULT_CATALOG.into()),
        language: Mutex::new(String::from("de")),
    };

    let bridge = include_str!("bridge.js")
        .replace("__VERSION__", env!("CARGO_PKG_VERSION"))
        .replace("__COMPOSITOR__", if native.has_compositor() { "true" } else { "false" })
        .replace("__PLATFORM__", &format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH))
        .replace("__SYSTEM_APPS__", &json!(native::system_apps()).to_string());
    let kit_for_apps = kit_dir.clone();
    // Development only: extra script that runs before the page, e.g. to skip the intro.
    let dev_script = std::env::var("DRIVEDECK_INIT_JS").unwrap_or_default();

    let builder = WebViewBuilder::new()
        .with_initialization_script(&bridge)
        .with_initialization_script(&dev_script)
        .with_custom_protocol("drivedeck".into(), move |_id, request| serve_ui(&ui_dir, kit_dir.as_deref(), &request))
        .with_custom_protocol("ddapp".into(), move |_id, request| serve_app(&apps, kit_for_apps.as_deref(), &request))
        .with_ipc_handler(move |request: Request<String>| handle(&host, request.body()))
        .with_devtools(true)
        .with_url(start_url());
    let webview = build(builder, &window)?;

    // The UI reads the volume synchronously, so the cache in bridge.js gets the real value once.
    if let Some(volume) = system::volume() {
        webview.evaluate_script(&format!("window.__drivedeck.setState({{ volume: {volume} }})"))?;
    }
    webview.evaluate_script(&format!("window.__drivedeck.setState({{ assistant: {initial_assistant} }})"))?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Eval(script)) => {
                if let Err(err) = webview.evaluate_script(&script) {
                    eprintln!("[drivedeck] evaluate_script failed: {err}");
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
}

/// Handles one message from the UI. Slow work (network, unzip) runs on its own thread, answers go
/// back through the event loop.
fn handle(host: &Host, body: &str) {
    let message: Message = match serde_json::from_str(body) {
        Ok(message) => message,
        Err(err) => {
            eprintln!("[drivedeck] unknown message {body}: {err}");
            return;
        }
    };
    match message {
        Message::Log { level, msg } => eprintln!("[ui:{level}] {msg}"),
        Message::SetVolume { value } => {
            system::set_volume(value.round().clamp(0.0, 100.0) as u8);
            if let Some(volume) = system::volume() {
                eval(&host.proxy, format!("window.__drivedeck.setState({{ volume: {volume} }})"));
            }
        }
        Message::Speak { text } => host.tts.speak(&text, &host.language.lock().unwrap()),
        Message::SetSpeechLanguage { tag } => {
            // espeak-ng wants the language only ("de"), the UI sends a tag ("de-DE").
            *host.language.lock().unwrap() = tag.split('-').next().unwrap_or("de").to_string();
        }
        Message::InstalledApps { call_id } => reply(&host.proxy, call_id, Ok(json!(host.apps.installed()))),
        Message::Catalog { call_id } => {
            let (proxy, apps, url) = (host.proxy.clone(), host.apps.clone(), host.catalog_url.clone());
            std::thread::spawn(move || {
                let result = apps
                    .catalog(&url)
                    .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()));
                reply(&proxy, call_id, result);
            });
        }
        Message::InstallApp { call_id, id, url, sha256 } => {
            let (proxy, apps) = (host.proxy.clone(), host.apps.clone());
            std::thread::spawn(move || {
                let result = apps.install(&url, sha256.as_deref(), &id).map(|m| json!(m));
                if let Err(err) = &result {
                    eprintln!("[drivedeck] install {id} failed: {err}");
                }
                reply(&proxy, call_id, result);
            });
        }
        Message::RemoveApp { call_id, id } => {
            host.native.close(&id);
            reply(&host.proxy, call_id, host.apps.remove(&id).map(|()| Value::Null))
        }
        Message::NativeOpen { call_id, id, rect } => reply(&host.proxy, call_id, host.native.open(&id, rect).map(|()| Value::Null)),
        Message::NativeHide => host.native.hide(),
        Message::NativeClose { id } => host.native.close(&id),
        Message::NativeReply { call_id, ok, value } => host.native.reply(call_id, ok, value),
        Message::SetupStart { call_id } => reply(&host.proxy, call_id, host.setup.start()),
        Message::SetupStop => host.setup.stop(),
        Message::Settings { call_id } => reply(&host.proxy, call_id, Ok(host.settings.public())),
        Message::Device { id, op, arg } => device_call(host, id, op, arg),
    }
}

/// What assistant.js reads synchronously: is there a key, which model, which logins (no passwords).
fn assistant_state(settings: &settings::Settings, assistant: &assistant::Assistant) -> Value {
    let values = settings.get();
    json!({
        "hasKey": !values.openrouter_key.is_empty(),
        "model": assistant.model(),
        "logins": values.logins.iter().map(|l| json!({ "site": l.site, "user": l.user })).collect::<Vec<_>>(),
    })
}

fn device_call(host: &Host, id: u64, op: String, arg: String) {
    let (proxy, assistant, native) = (host.proxy.clone(), host.assistant.clone(), host.native.clone());
    if op == "stopListen" {
        assistant.stop_listening();
        return;
    }
    std::thread::spawn(move || {
        let as_value = |r: Result<Value, String>| r.unwrap_or_else(|e| json!({ "error": e }));
        let payload = match op.as_str() {
            "llm" => assistant.llm(&arg),
            "listen" => assistant.listen(&arg),
            "eval" => as_value(native.cdp().and_then(|c| c.eval(&arg))),
            "fillLogin" => as_value(native.fill_login()),
            "load" => {
                if let Err(e) = native.cdp().and_then(|c| c.navigate(&arg)) {
                    eprintln!("[drivedeck] load {arg}: {e}");
                }
                // like the Android WebView: id 0 carries events
                eval(&proxy, "window.core.native(0, '{\"event\":\"loaded\"}')".to_string());
                return;
            }
            "back" => {
                if let Err(e) = native.cdp().and_then(|c| c.back()) {
                    eprintln!("[drivedeck] back: {e}");
                }
                return;
            }
            other => json!({ "error": format!("unknown device call {other}") }),
        };
        let text = Value::String(payload.to_string());
        eval(&proxy, format!("window.core.native({id}, {text})"));
    });
}

fn eval(proxy: &EventLoopProxy<UserEvent>, script: String) {
    let _ = proxy.send_event(UserEvent::Eval(script));
}

fn reply(proxy: &EventLoopProxy<UserEvent>, call_id: u64, result: Result<Value, String>) {
    let (ok, value) = match result {
        Ok(value) => (true, value),
        Err(err) => (false, Value::String(err)),
    };
    eval(proxy, format!("window.__drivedeck.resolve({call_id}, {ok}, {value})"));
}

/// Serves a file from the UI directory, `kit/...` from the kit directory. Paths that try to leave the
/// directory are refused.
fn serve_ui(ui_dir: &Path, kit_dir: Option<&Path>, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let relative = Path::new(path);
    if relative.components().any(|c| !matches!(c, Component::Normal(_))) {
        return status(StatusCode::FORBIDDEN);
    }
    match (path.strip_prefix("kit/"), kit_dir) {
        (Some(rest), Some(kit)) => file_response(&kit.join(rest)),
        (Some(_), None) => status(StatusCode::NOT_FOUND),
        _ => file_response(&ui_dir.join(relative)),
    }
}

/// Serves `ddapp://<id>/<path>` from the installed app, plus the SDK and the kit every app can include.
fn serve_app(apps: &Apps, kit_dir: Option<&Path>, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let id = request.uri().host().unwrap_or_default();
    let path = request.uri().path().trim_start_matches('/');
    let kit_file = match path {
        "drivedeck-kit.css" => Some("web/drivedeck-kit.css"),
        "drivedeck-kit.js" => Some("web/drivedeck-kit.js"),
        "drivedeck-layout.json" => Some("layout.json"),
        _ => None,
    };
    if let Some(file) = kit_file {
        return kit_dir.map(|kit| file_response(&kit.join(file))).unwrap_or_else(|| status(StatusCode::NOT_FOUND));
    }
    if path == "drivedeck-sdk.js" {
        return Response::builder()
            .header(CONTENT_TYPE, mime_type(Path::new(path)))
            .body(Cow::Borrowed(include_str!("sdk.js").as_bytes()))
            .unwrap();
    }
    let path = if path.is_empty() { "index.html" } else { path };
    match apps.file(id, path) {
        Some(file) => file_response(&file),
        None => status(StatusCode::NOT_FOUND),
    }
}

fn file_response(path: &Path) -> Response<Cow<'static, [u8]>> {
    match std::fs::read(path) {
        Ok(bytes) => Response::builder()
            .header(CONTENT_TYPE, mime_type(path))
            .body(Cow::Owned(bytes))
            .unwrap(),
        Err(_) => status(StatusCode::NOT_FOUND),
    }
}

fn status(code: StatusCode) -> Response<Cow<'static, [u8]>> {
    Response::builder().status(code).body(Cow::Borrowed(&[][..])).unwrap()
}

fn mime_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "glb" => "model/gltf-binary",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// WebKitGTK and WKWebView expose custom protocols as `drivedeck://`. Windows is not supported.
fn start_url() -> &'static str {
    "drivedeck://localhost/"
}

fn find_ui_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("DRIVEDECK_UI") {
        return Some(PathBuf::from(dir));
    }
    let next_to_binary = std::env::current_exe().ok()?.parent()?.join("ui");
    let in_repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    [next_to_binary, in_repo].into_iter().find(|dir| dir.join("index.html").is_file())
}

fn find_kit_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("DRIVEDECK_KIT") {
        return Some(PathBuf::from(dir));
    }
    let next_to_binary = std::env::current_exe().ok()?.parent()?.join("kit");
    let in_repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kit");
    [next_to_binary, in_repo].into_iter().find(|dir| dir.join("layout.json").is_file())
}

fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("DRIVEDECK_DATA") {
        return PathBuf::from(dir);
    }
    let base = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".local/share"));
    base.join("drivedeck")
}

/// On Linux wry needs a GTK container (Wayland has no raw window handle), elsewhere the window itself.
#[cfg(target_os = "linux")]
fn build(builder: WebViewBuilder, window: &tao::window::Window) -> wry::Result<wry::WebView> {
    use tao::platform::unix::WindowExtUnix;
    use wry::WebViewBuilderExtUnix;
    let vbox = window.default_vbox().expect("tao window without GTK box");
    builder.build_gtk(vbox)
}

#[cfg(not(target_os = "linux"))]
fn build(builder: WebViewBuilder, window: &tao::window::Window) -> wry::Result<wry::WebView> {
    builder.build(window)
}
