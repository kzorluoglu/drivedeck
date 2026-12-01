//! DriveDeck host: opens one window, loads the web UI from the `ui` directory over the
//! `drivedeck://` protocol and answers the messages the UI sends through `window.TBox`.
//!
//! Environment variables:
//! - `DRIVEDECK_UI`: path of the UI directory (default: `ui` next to the binary, then the repo).
//! - `DRIVEDECK_FULLSCREEN=1`: borderless full screen, used in the car.
//! - `DRIVEDECK_INIT_JS`: script that runs before the page, for development.

mod system;

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Fullscreen, WindowBuilder};
use wry::http::{header::CONTENT_TYPE, Request, Response, StatusCode};
use wry::WebViewBuilder;

/// Size of the 12.3 inch screen in the car, used as window size during development.
const SCREEN_WIDTH: f64 = 1920.0;
const SCREEN_HEIGHT: f64 = 720.0;

/// Work the IPC handler hands over to the event loop, which owns the web view.
enum UserEvent {
    Eval(String),
}

/// A message from `window.TBox` in the UI.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
enum Message {
    Log { level: String, msg: String },
    SetVolume { value: f64 },
    Speak { text: String },
    SetSpeechLanguage { tag: String },
}

fn main() -> wry::Result<()> {
    let ui_dir = find_ui_dir().unwrap_or_else(|| {
        eprintln!("UI directory not found, set DRIVEDECK_UI");
        std::process::exit(1);
    });
    println!("[drivedeck] UI from {}", ui_dir.display());

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut window = WindowBuilder::new()
        .with_title("DriveDeck")
        .with_inner_size(LogicalSize::new(SCREEN_WIDTH, SCREEN_HEIGHT));
    if std::env::var("DRIVEDECK_FULLSCREEN").as_deref() == Ok("1") {
        window = window.with_decorations(false).with_fullscreen(Some(Fullscreen::Borderless(None)));
    }
    let window = window.build(&event_loop).expect("cannot create window");

    let bridge = include_str!("bridge.js").replace("__VERSION__", env!("CARGO_PKG_VERSION"));
    // Development only: extra script that runs before the page, e.g. to skip the intro.
    let dev_script = std::env::var("DRIVEDECK_INIT_JS").unwrap_or_default();
    let language = std::sync::Mutex::new(String::from("de"));

    let webview = WebViewBuilder::new()
        .with_initialization_script(&bridge)
        .with_initialization_script(&dev_script)
        .with_custom_protocol("drivedeck".into(), move |_id, request| serve(&ui_dir, &request))
        .with_ipc_handler(move |request: Request<String>| handle(request.body(), &proxy, &language))
        .with_devtools(true)
        .with_url(start_url())
        .build(&window)?;

    // The UI reads the volume synchronously, so the cache in bridge.js gets the real value once.
    if let Some(volume) = system::volume() {
        webview.evaluate_script(&format!("window.__drivedeck.setState({{ volume: {volume} }})"))?;
    }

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

/// Handles one message from the UI. Answers go back through the event loop.
fn handle(body: &str, proxy: &EventLoopProxy<UserEvent>, language: &std::sync::Mutex<String>) {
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
                let script = format!("window.__drivedeck.setState({{ volume: {volume} }})");
                let _ = proxy.send_event(UserEvent::Eval(script));
            }
        }
        Message::Speak { text } => system::speak(&text, &language.lock().unwrap()),
        Message::SetSpeechLanguage { tag } => {
            // espeak-ng wants the language only ("de"), the UI sends a tag ("de-DE").
            *language.lock().unwrap() = tag.split('-').next().unwrap_or("de").to_string();
        }
    }
}

/// Serves a file from the UI directory. Paths that try to leave the directory are refused.
fn serve(ui_dir: &Path, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let relative = Path::new(path);
    if relative.components().any(|c| !matches!(c, Component::Normal(_))) {
        return status(StatusCode::FORBIDDEN);
    }
    match std::fs::read(ui_dir.join(relative)) {
        Ok(bytes) => Response::builder()
            .header(CONTENT_TYPE, mime_type(relative))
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
        "glb" => "model/gltf-binary",
        "hdr" | "wasm" => "application/octet-stream",
        _ => "application/octet-stream",
    }
}

/// WebKitGTK and WKWebView expose custom protocols as `drivedeck://`, WebView2 on Windows does not.
fn start_url() -> &'static str {
    if cfg!(windows) {
        "http://drivedeck.localhost/"
    } else {
        "drivedeck://localhost/"
    }
}

fn find_ui_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("DRIVEDECK_UI") {
        return Some(PathBuf::from(dir));
    }
    let next_to_binary = std::env::current_exe().ok()?.parent()?.join("ui");
    let in_repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    [next_to_binary, in_repo].into_iter().find(|dir| dir.join("index.html").is_file())
}
