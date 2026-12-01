//! Native apps: Linux binaries that draw their own window. They run in the DriveDeck compositor, which
//! places them in the app area the shell reports, and talk to the car through a Unix socket (the SDK).
//!
//! In the car every app runs in a bubblewrap sandbox: it sees `/usr`, its own files read-only under
//! `/app`, a private writable `/data`, the GPU, the network and its SDK socket. Nothing of the user's
//! home, no other app, no control channel of the compositor.
//!
//! Without the compositor (development on a desktop or the Mac) the app starts as a normal window
//! without sandbox, which is enough to try it.
//!
//! SDK protocol, one JSON object per line:
//! `{"id":1,"method":"vehicle","args":{}}` -> `{"id":1,"ok":true,"value":{"speed":48,"moving":true}}`

use std::collections::{HashMap, HashSet};
use std::os::fd::{AsFd, AsRawFd, FromRawFd};
use std::os::unix::process::CommandExt;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tao::event_loop::EventLoopProxy;

use crate::apps::{AppKind, Apps, Manifest};
use crate::cdp::Cdp;
use crate::settings::Settings;
use crate::UserEvent;

/// Programs that come with the system instead of the store, e.g. the browser. They are trusted and
/// not put in the bubblewrap sandbox: Chromium has its own sandbox, which does not run inside another.
/// The compositor still places them in the app area like any app.
const CHROMIUM: &[&str] = &["/usr/bin/chromium", "/usr/bin/chromium-browser"];

pub fn system_apps() -> Vec<&'static str> {
    let mut apps = Vec::new();
    if cfg!(target_os = "linux") && CHROMIUM.iter().any(|p| Path::new(p).exists()) {
        apps.push("system.browser");
    }
    apps
}

/// How long a native app waits for an answer of the shell.
const SDK_TIMEOUT: Duration = Duration::from_secs(5);

/// SDK methods and the permission each needs (None: always allowed).
const METHODS: &[(&str, Option<&str>)] = &[
    ("toast", None),
    ("language", None),
    ("driving", None),
    ("close", None),
    ("vehicle", Some("vehicle")),
    ("location", Some("location")),
    ("speak", Some("speech")),
];

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Deserialize)]
struct SdkRequest {
    id: Value,
    method: String,
    #[serde(default)]
    args: Value,
}

pub struct Native {
    proxy: EventLoopProxy<UserEvent>,
    apps: Arc<Apps>,
    settings: Arc<Settings>,
    agent_script: String,
    cdp: Mutex<Option<Arc<Cdp>>>,
    compositor: Option<Mutex<UnixStream>>,
    layout: Option<PathBuf>,
    runtime_dir: PathBuf,
    /// Apps that run right now. Without compositor the child is kept to stop it.
    running: Mutex<HashMap<String, Option<Child>>>,
    listening: Mutex<HashSet<String>>,
    pending: Mutex<HashMap<u64, mpsc::Sender<(bool, Value)>>>,
    next_call: AtomicU64,
}

impl Native {
    pub fn new(
        proxy: EventLoopProxy<UserEvent>,
        apps: Arc<Apps>,
        settings: Arc<Settings>,
        agent_script: String,
        layout: Option<PathBuf>,
    ) -> Arc<Self> {
        let compositor = compositor_channel();
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("drivedeck-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&runtime_dir);
        let native = Arc::new(Self {
            proxy,
            apps,
            settings,
            agent_script,
            cdp: Mutex::new(None),
            compositor: compositor.as_ref().and_then(|s| s.try_clone().ok()).map(Mutex::new),
            layout,
            runtime_dir,
            running: Mutex::new(HashMap::new()),
            listening: Mutex::new(HashSet::new()),
            pending: Mutex::new(HashMap::new()),
            next_call: AtomicU64::new(1),
        });
        if let Some(stream) = compositor {
            println!("[drivedeck] running in the DriveDeck compositor");
            let native = native.clone();
            std::thread::spawn(move || native.read_compositor(stream));
        }
        native
    }

    pub fn has_compositor(&self) -> bool {
        self.compositor.is_some()
    }

    /// Starts the app if needed and shows it in `rect` (physical pixels of the screen).
    pub fn open(self: &Arc<Self>, id: &str, rect: Rect) -> Result<(), String> {
        if id.starts_with("system.") {
            if !self.running.lock().unwrap().contains_key(id) {
                self.launch_system(id)?;
            }
        } else {
            let manifest = self.apps.manifest(id).ok_or_else(|| format!("{id} is not installed"))?;
            if manifest.kind != AppKind::Native {
                return Err(format!("{id} is not a native app"));
            }
            let socket = self.sdk_socket(id)?;
            if !self.running.lock().unwrap().contains_key(id) {
                self.launch(&manifest, &socket)?;
            }
        }
        self.send(json!({
            "cmd": "show",
            "app": id,
            "rect": { "x": rect.x.round() as i64, "y": rect.y.round() as i64, "width": rect.width.round() as i64, "height": rect.height.round() as i64 },
        }));
        Ok(())
    }

    pub fn hide(&self) {
        self.send(json!({ "cmd": "hide" }));
    }

    pub fn close(&self, id: &str) {
        match self.running.lock().unwrap().remove(id) {
            Some(Some(mut child)) => {
                let _ = child.kill();
            }
            Some(None) => self.send(json!({ "cmd": "close", "app": id })),
            None => {}
        }
    }

    /// Answer of the shell to an SDK call of a native app.
    pub fn reply(&self, call_id: u64, ok: bool, value: Value) {
        if let Some(sender) = self.pending.lock().unwrap().remove(&call_id) {
            let _ = sender.send((ok, value));
        }
    }

    /// The browser's DevTools, waits a little while Chromium is still starting.
    pub fn cdp(&self) -> Result<Arc<Cdp>, String> {
        for _ in 0..40 {
            if let Some(cdp) = self.cdp.lock().unwrap().clone() {
                return Ok(cdp);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err("Der Browser ist nicht offen".into())
    }

    /// Fills the login of the open page with the matching login from the phone setup.
    pub fn fill_login(&self) -> Result<Value, String> {
        let cdp = self.cdp()?;
        let host = cdp.eval("location.hostname")?.as_str().unwrap_or("").to_lowercase();
        let logins = self.settings.get().logins;
        let login = logins
            .iter()
            .find(|l| {
                let site = l.site.trim().to_lowercase();
                let site = site.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
                let site = site.split('/').next().unwrap_or("");
                !site.is_empty() && (host == site || host.ends_with(&format!(".{site}")))
            })
            .ok_or_else(|| format!("Keine Anmeldung für {host} gespeichert"))?;
        let script = format!(
            r#"(function (user, pass) {{
              var shown = function (el) {{ var r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0; }};
              var set = function (el, v) {{ Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v);
                el.dispatchEvent(new Event('input', {{ bubbles: true }})); el.dispatchEvent(new Event('change', {{ bubbles: true }})); }};
              var pw = Array.prototype.find.call(document.querySelectorAll('input[type=password]'), shown);
              var fields = Array.prototype.filter.call(document.querySelectorAll('input'), function (i) {{
                return shown(i) && /^(text|email|tel|)$/.test(i.type) && (!pw || (pw.compareDocumentPosition(i) & 2)); }});
              var name = fields[fields.length - 1];
              if (!pw && !name) {{ return {{ error: 'Kein Anmeldeformular auf der Seite' }}; }}
              if (name) {{ set(name, user); }}
              if (pw) {{ set(pw, pass); }}
              return {{ ok: true, filled: (name ? 'user ' : '') + (pw ? 'password' : '') }};
            }})({}, {})"#,
            json!(login.user),
            json!(login.password)
        );
        cdp.eval(&script)
    }

    fn send_with_fds(&self, message: Value, fds: &[std::os::fd::BorrowedFd<'_>]) {
        use rustix::net::{sendmsg, SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
        if let Some(stream) = &self.compositor {
            let mut line = message.to_string();
            line.push('\n');
            let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
            let mut control = SendAncillaryBuffer::new(&mut space);
            control.push(SendAncillaryMessage::ScmRights(fds));
            let stream = stream.lock().unwrap();
            if let Err(e) = sendmsg(&*stream, &[std::io::IoSlice::new(line.as_bytes())], &mut control, SendFlags::empty()) {
                eprintln!("[drivedeck] compositor unreachable: {e}");
            }
        }
    }

    fn send(&self, message: Value) {
        if let Some(stream) = &self.compositor {
            let mut line = message.to_string();
            line.push('\n');
            if let Err(e) = stream.lock().unwrap().write_all(line.as_bytes()) {
                eprintln!("[drivedeck] compositor unreachable: {e}");
            }
        }
    }

    fn launch(self: &Arc<Self>, manifest: &Manifest, socket: &Path) -> Result<(), String> {
        let app_dir = self.apps.app_dir(&manifest.id).ok_or("app directory missing")?;
        let data_dir = self.apps.data_dir(&manifest.id).ok_or("cannot create the app data directory")?;
        let exec = manifest.exec.as_deref().ok_or("native app without exec")?;
        let size_class = manifest.size_classes.first().cloned().unwrap_or_else(|| "regular".into());

        let mut env: HashMap<String, String> = HashMap::from([
            ("DRIVEDECK_APP_ID".into(), manifest.id.clone()),
            ("DRIVEDECK_SIZE_CLASS".into(), size_class),
        ]);

        if self.compositor.is_some() {
            let argv = sandbox(&app_dir, &data_dir, socket, self.layout.as_deref(), exec, &mut env)?;
            self.running.lock().unwrap().insert(manifest.id.clone(), None);
            self.send(json!({ "cmd": "launch", "app": manifest.id, "argv": argv, "env": env }));
            return Ok(());
        }

        // Development: a normal window, no sandbox.
        env.insert("DRIVEDECK_SDK".into(), socket.display().to_string());
        if let Some(layout) = &self.layout {
            env.insert("DRIVEDECK_LAYOUT".into(), layout.display().to_string());
        }
        env.insert("HOME".into(), data_dir.display().to_string());
        let child = Command::new(app_dir.join(exec))
            .current_dir(&app_dir)
            .envs(&env)
            .spawn()
            .map_err(|e| format!("cannot start {exec}: {e}"))?;
        let pid = child.id();
        self.running.lock().unwrap().insert(manifest.id.clone(), Some(child));
        let (native, id) = (self.clone(), manifest.id.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let mut running = native.running.lock().unwrap();
            let exited = match running.get_mut(&id) {
                Some(Some(child)) if child.id() == pid => child.try_wait().ok().flatten().map(|s| s.code().unwrap_or(-1)),
                _ => Some(0),
            };
            if let Some(code) = exited {
                if matches!(running.get(&id), Some(Some(c)) if c.id() == pid) {
                    running.remove(&id);
                }
                drop(running);
                native.to_ui(json!({ "event": "exited", "app": id, "code": code }));
                return;
            }
        });
        Ok(())
    }

    fn launch_system(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let data_dir = self.apps.data_dir(id).ok_or("cannot create the data directory")?;
        let argv: Vec<String> = match id {
            "system.browser" => {
                let chromium = CHROMIUM.iter().find(|p| Path::new(p).exists()).ok_or("Chromium is not installed")?;
                let profile = format!("--user-data-dir={}", data_dir.display());
                let values = self.settings.get();
                write_bookmarks(&data_dir, &values.bookmarks);
                let home = if values.browser_home.is_empty() { "https://duckduckgo.com".to_string() } else { values.browser_home.clone() };
                // Privacy settings come from the managed policy (os/pi/chromium-policies.json).
                [
                    *chromium,
                    "--ozone-platform=wayland",
                    profile.as_str(),
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--password-store=basic",
                    "--hide-crash-restore-bubble",
                    "--force-dark-mode",
                    "--touch-events=enabled",
                    "--enable-features=TouchpadOverscrollHistoryNavigation",
                    // DevTools on fd 3 and 4 for the assistant, see cdp.rs
                    "--remote-debugging-pipe",
                    home.as_str(),
                ]
                .iter()
                .map(|s| s.to_string())
                .collect()
            }
            other => return Err(format!("unknown system app {other}")),
        };
        let mut env: HashMap<String, String> = HashMap::new();
        for key in ["HOME", "XDG_RUNTIME_DIR", "LANG", "LANGUAGE", "XCURSOR_SIZE", "DBUS_SESSION_BUS_ADDRESS"] {
            if let Ok(value) = std::env::var(key) {
                env.insert(key.into(), value);
            }
        }
        // Chromium takes its window buttons from GTK. Only "close" stays: the window cannot be
        // minimised or maximised in the car, and close ends the app like the frame button does.
        let config = data_dir.join("config");
        for gtk in ["gtk-3.0", "gtk-4.0"] {
            let dir = config.join(gtk);
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(
                dir.join("settings.ini"),
                "[Settings]\ngtk-decoration-layout=:close\ngtk-application-prefer-dark-theme=1\n",
            );
        }
        // On Wayland GTK reads the button layout from GSettings, not from settings.ini
        let keyfile = config.join("glib-2.0/settings");
        let _ = std::fs::create_dir_all(&keyfile);
        let _ = std::fs::write(
            keyfile.join("keyfile"),
            "[org/gnome/desktop/wm/preferences]\nbutton-layout=':close'\n\n[org/gnome/desktop/interface]\ncolor-scheme='prefer-dark'\n",
        );
        env.insert("GSETTINGS_BACKEND".into(), "keyfile".into());
        env.insert("XDG_CONFIG_HOME".into(), config.display().to_string());
        // the DevTools pipe: Chromium reads commands on fd 3 and answers on fd 4
        let pipe = || -> Result<(std::os::fd::OwnedFd, std::os::fd::OwnedFd), String> {
            let (read, write) = rustix::pipe::pipe().map_err(|e| e.to_string())?;
            for fd in [&read, &write] {
                rustix::io::fcntl_setfd(fd, rustix::io::FdFlags::CLOEXEC).map_err(|e| e.to_string())?;
            }
            Ok((read, write))
        };
        let (commands_in, commands_out) = pipe()?;
        let (answers_in, answers_out) = pipe()?;
        if self.compositor.is_some() {
            self.running.lock().unwrap().insert(id.to_string(), None);
            self.send_with_fds(
                json!({ "cmd": "launch", "app": id, "argv": argv, "env": env, "fds": [3, 4] }),
                &[commands_in.as_fd(), answers_out.as_fd()],
            );
        } else {
            let (from_in, from_out) = (commands_in.as_raw_fd(), answers_out.as_raw_fd());
            let mut command = Command::new(&argv[0]);
            command.args(&argv[1..]);
            unsafe {
                command.pre_exec(move || {
                    for (from, to) in [(from_in, 3), (from_out, 4)] {
                        let mut target = std::os::fd::OwnedFd::from_raw_fd(to);
                        let result = rustix::io::dup2(std::os::fd::BorrowedFd::borrow_raw(from), &mut target);
                        std::mem::forget(target);
                        result.map_err(std::io::Error::from)?;
                    }
                    Ok(())
                });
            }
            let child = command.spawn().map_err(|e| format!("cannot start {}: {e}", argv[0]))?;
            self.running.lock().unwrap().insert(id.to_string(), Some(child));
        }
        drop(commands_in);
        drop(answers_out);
        let native = self.clone();
        let cdp = Cdp::new(
            std::fs::File::from(commands_out),
            std::fs::File::from(answers_in),
            self.agent_script.clone(),
            move || *native.cdp.lock().unwrap() = None,
        );
        *self.cdp.lock().unwrap() = Some(cdp);
        Ok(())
    }

    fn read_compositor(&self, stream: UnixStream) {
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
            if event["event"] == "exited" {
                if let Some(id) = event["app"].as_str() {
                    self.running.lock().unwrap().remove(id);
                }
            }
            self.to_ui(event);
        }
        eprintln!("[drivedeck] compositor channel closed");
    }

    fn to_ui(&self, event: Value) {
        let _ = self.proxy.send_event(UserEvent::Eval(format!("window.__drivedeck.compositorEvent({event})")));
    }

    /// One socket per app, so the host knows who is calling without trusting the app.
    fn sdk_socket(self: &Arc<Self>, id: &str) -> Result<PathBuf, String> {
        let path = self.runtime_dir.join(format!("{id}.sock"));
        if !self.listening.lock().unwrap().insert(id.to_string()) {
            return Ok(path);
        }
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).map_err(|e| format!("SDK socket: {e}"))?;
        let (native, id) = (self.clone(), id.to_string());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (native, id) = (native.clone(), id.clone());
                std::thread::spawn(move || native.serve_sdk(&id, stream));
            }
        });
        Ok(path)
    }

    fn serve_sdk(&self, id: &str, stream: UnixStream) {
        let Ok(mut writer) = stream.try_clone() else { return };
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            let response = match serde_json::from_str::<SdkRequest>(&line) {
                Ok(request) => {
                    let result = self.call(id, &request.method, request.args);
                    match result {
                        Ok(value) => json!({ "id": request.id, "ok": true, "value": value }),
                        Err(error) => json!({ "id": request.id, "ok": false, "error": error }),
                    }
                }
                Err(e) => json!({ "id": null, "ok": false, "error": format!("bad request: {e}") }),
            };
            if writeln!(writer, "{response}").is_err() {
                break;
            }
        }
    }

    fn call(&self, id: &str, method: &str, args: Value) -> Result<Value, String> {
        let Some((_, permission)) = METHODS.iter().find(|(m, _)| *m == method) else {
            return Err(format!("unknown method {method}"));
        };
        let manifest = self.apps.manifest(id).ok_or("app is not installed")?;
        if let Some(permission) = permission {
            if !manifest.permissions.iter().any(|p| p == permission) {
                return Err(format!("permission \"{permission}\" missing in drivedeck.json"));
            }
        }
        let call_id = self.next_call.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = mpsc::channel();
        self.pending.lock().unwrap().insert(call_id, sender);
        let script = format!(
            "window.__drivedeck.nativeCall({}, {call_id}, {}, {})",
            json!(id),
            json!(method),
            if args.is_null() { json!({}) } else { args }
        );
        let _ = self.proxy.send_event(UserEvent::Eval(script));
        let result = receiver.recv_timeout(SDK_TIMEOUT);
        self.pending.lock().unwrap().remove(&call_id);
        match result {
            Ok((true, value)) => Ok(value),
            Ok((false, error)) => Err(error.as_str().unwrap_or("error").to_string()),
            Err(_) => Err("the shell did not answer".into()),
        }
    }
}

/// The control channel the compositor hands to the shell.
fn compositor_channel() -> Option<UnixStream> {
    let fd: i32 = std::env::var("DRIVEDECK_COMPOSITOR_FD").ok()?.parse().ok()?;
    std::env::remove_var("DRIVEDECK_COMPOSITOR_FD");
    // Safety: the compositor passes this descriptor to us and nobody else uses it
    Some(unsafe { std::os::fd::FromRawFd::from_raw_fd(fd) })
}

/// bubblewrap command line for a native app. Fails when bwrap is missing, apps never run unsandboxed
/// in the compositor.
fn sandbox(
    app_dir: &Path,
    data_dir: &Path,
    socket: &Path,
    layout: Option<&Path>,
    exec: &str,
    env: &mut HashMap<String, String>,
) -> Result<Vec<String>, String> {
    let bwrap = ["/usr/bin/bwrap", "/bin/bwrap"]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .ok_or("bubblewrap (bwrap) is not installed")?;
    let mut args: Vec<String> = vec![bwrap.into()];
    let mut add = |items: &[&str]| args.extend(items.iter().map(|s| s.to_string()));
    add(&["--die-with-parent", "--new-session", "--unshare-all", "--share-net"]);
    add(&["--ro-bind", "/usr", "/usr"]);
    for dir in ["/lib", "/lib64", "/bin", "/sbin"] {
        match std::fs::read_link(dir) {
            Ok(target) => add(&["--symlink", &target.to_string_lossy(), dir]),
            Err(_) if Path::new(dir).is_dir() => add(&["--ro-bind", dir, dir]),
            Err(_) => {}
        }
    }
    for file in ["/etc/fonts", "/etc/ssl", "/etc/ca-certificates", "/etc/resolv.conf", "/etc/hosts", "/etc/localtime"] {
        add(&["--ro-bind-try", file, file]);
    }
    add(&["--proc", "/proc", "--dev", "/dev", "--dev-bind-try", "/dev/dri", "/dev/dri", "--tmpfs", "/tmp"]);
    add(&["--ro-bind", &app_dir.to_string_lossy(), "/app"]);
    add(&["--bind", &data_dir.to_string_lossy(), "/data"]);
    add(&["--bind", &socket.to_string_lossy(), "/run/drivedeck/sdk.sock"]);
    if let Some(layout) = layout {
        add(&["--ro-bind", &layout.to_string_lossy(), "/run/drivedeck/layout.json"]);
        env.insert("DRIVEDECK_LAYOUT".into(), "/run/drivedeck/layout.json".into());
    }
    add(&["--chdir", "/app"]);
    // The compositor starts bwrap with an empty environment plus `env` and WAYLAND_SOCKET, bwrap passes
    // it on unchanged.
    env.insert("HOME".into(), "/data".into());
    env.insert("XDG_RUNTIME_DIR".into(), "/tmp".into());
    env.insert("DRIVEDECK_SDK".into(), "/run/drivedeck/sdk.sock".into());
    env.insert("PATH".into(), "/usr/bin:/bin".into());
    add(&["--", &format!("/app/{exec}")]);
    Ok(args)
}

/// Bookmarks from the phone go into the bookmark bar of the Chromium profile. Only written before
/// Chromium starts; with no bookmarks from the phone the profile keeps its own.
fn write_bookmarks(profile: &Path, bookmarks: &[crate::settings::Bookmark]) {
    if bookmarks.is_empty() {
        return;
    }
    let children: Vec<Value> = bookmarks
        .iter()
        .enumerate()
        .map(|(i, b)| json!({ "type": "url", "id": (10 + i).to_string(), "name": b.name, "url": b.url, "date_added": "0" }))
        .collect();
    let folder = |id: &str, name: &str, children: Vec<Value>| {
        json!({ "type": "folder", "id": id, "name": name, "children": children, "date_added": "0", "date_modified": "0" })
    };
    let file = json!({
        "version": 1,
        "roots": {
            "bookmark_bar": folder("1", "Bookmarks bar", children),
            "other": folder("2", "Other bookmarks", vec![]),
            "synced": folder("3", "Mobile bookmarks", vec![]),
        }
    });
    let dir = profile.join("Default");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("Bookmarks"), file.to_string());
    // show the bar, so the bookmarks are one tap away
    let prefs = dir.join("Preferences");
    let mut value: Value = std::fs::read_to_string(&prefs).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    value["bookmark_bar"]["show_on_all_tabs"] = json!(true);
    let _ = std::fs::write(prefs, value.to_string());
}
