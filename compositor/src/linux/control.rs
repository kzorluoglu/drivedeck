//! Control channel between compositor and shell: one JSON object per line over a socket pair. The shell
//! inherits its end as file descriptor `DRIVEDECK_COMPOSITOR_FD`, nobody else can reach it.
//!
//! Shell to compositor:
//! - `{"cmd":"launch","app":"<id>","argv":[...],"env":{...}}` starts an app with its own Wayland socket
//! - `{"cmd":"show","app":"<id>","rect":{"x":..,"y":..,"width":..,"height":..}}` puts it on screen
//! - `{"cmd":"hide"}` hides the app, it keeps running
//! - `{"cmd":"close","app":"<id>"}` asks the app to quit, kills it after three seconds
//!
//! Compositor to shell: `ready` (with the screen size), `mapped`, `exited` and `key` events.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use smithay::{
    reexports::calloop::{
        channel::{self, Event as ChannelEvent},
        generic::Generic,
        timer::{TimeoutAction, Timer},
        Interest, LoopHandle, Mode, PostAction,
    },
    utils::Rectangle,
};

use super::state::{AppWindow, ClientState, DriveDeck, Role};

const CLOSE_TIMEOUT: Duration = Duration::from_secs(3);

pub struct Channel {
    writer: UnixStream,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
enum Request {
    Launch {
        app: String,
        argv: Vec<String>,
        #[serde(default)]
        env: HashMap<String, String>,
    },
    Show {
        app: String,
        rect: Rect,
    },
    Hide,
    Close {
        app: String,
    },
}

#[derive(Deserialize)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Apps get no capabilities at all. The session may hand some to the compositor (logind gives
/// CAP_WAKE_ALARM as ambient capability), and bubblewrap refuses to run with any.
fn drop_capabilities(command: &mut Command) {
    unsafe {
        command.pre_exec(|| {
            use rustix::thread::{clear_ambient_capability_set, set_capabilities, CapabilitySet, CapabilitySets};
            clear_ambient_capability_set().map_err(io::Error::from)?;
            let none = CapabilitySet::empty();
            set_capabilities(None, CapabilitySets { effective: none, permitted: none, inheritable: none }).map_err(io::Error::from)
        });
    }
}

/// Lets a child process inherit `fd`, everything else is opened with close-on-exec by Rust.
fn inherit(command: &mut Command, fd: i32) {
    unsafe {
        command.pre_exec(move || {
            rustix::io::fcntl_setfd(BorrowedFd::borrow_raw(fd), rustix::io::FdFlags::empty())
                .map_err(io::Error::from)
        });
    }
}

pub fn spawn_shell(state: &mut DriveDeck, handle: &LoopHandle<'static, DriveDeck>, command: &mut Command) -> io::Result<()> {
    let (ours, theirs) = UnixStream::pair()?;
    let fd = theirs.as_raw_fd();
    command.env("DRIVEDECK_COMPOSITOR_FD", fd.to_string()).env("GDK_BACKEND", "wayland");
    // the default theme size (24) is tiny on a car screen
    if std::env::var_os("XCURSOR_SIZE").is_none() {
        command.env("XCURSOR_SIZE", "32");
    }
    inherit(command, fd);
    let child = command.spawn()?;
    drop(theirs);
    tracing::info!(pid = child.id(), "shell started");
    state.shell_pid = Some(child.id());
    state.control = Some(Channel { writer: ours.try_clone()? });
    watch(handle, child, None);

    let mut buffer = Vec::new();
    handle
        .insert_source(Generic::new(ours, Interest::READ, Mode::Level), move |_, stream, state| {
            let mut chunk = [0u8; 4096];
            // Safety: the stream is only read here, never replaced
            let n = match unsafe { stream.get_mut() }.read(&mut chunk) {
                Ok(0) => {
                    tracing::info!("shell closed the control channel");
                    return Ok(PostAction::Remove);
                }
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Ok(PostAction::Continue),
                Err(e) => return Err(e),
            };
            buffer.extend_from_slice(&chunk[..n]);
            while let Some(end) = buffer.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buffer.drain(..=end).collect();
                match serde_json::from_slice::<Request>(&line) {
                    Ok(request) => state.handle_request(request),
                    Err(e) => tracing::warn!("bad control message: {e}"),
                }
            }
            Ok(PostAction::Continue)
        })
        .map_err(|e| io::Error::other(e.to_string()))?;

    let screen = state.screen_size();
    state.send_event(json!({ "event": "ready", "screen": { "width": screen.w, "height": screen.h } }));
    Ok(())
}

/// Waits for a child on a thread and reports the exit to the event loop.
fn watch(handle: &LoopHandle<'static, DriveDeck>, mut child: Child, app: Option<String>) {
    let (sender, receiver) = channel::channel::<i32>();
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        let _ = sender.send(code);
    });
    let _ = handle.insert_source(receiver, move |event, _, state| {
        if let ChannelEvent::Msg(code) = event {
            match &app {
                None => {
                    tracing::warn!(code, "shell exited, stopping");
                    state.loop_signal.stop();
                }
                Some(id) => state.app_exited(id, code),
            }
        }
    });
}

impl DriveDeck {
    pub fn send_event(&mut self, event: Value) {
        if let Some(channel) = &mut self.control {
            let mut line = event.to_string();
            line.push('\n');
            if let Err(e) = channel.writer.write_all(line.as_bytes()) {
                tracing::warn!("cannot reach the shell: {e}");
            }
        }
    }

    fn handle_request(&mut self, request: Request) {
        match request {
            Request::Launch { app, argv, env } => {
                if let Err(e) = self.launch(&app, &argv, &env) {
                    tracing::warn!(app, "launch failed: {e}");
                    self.send_event(json!({ "event": "exited", "app": app, "code": -1, "error": e.to_string() }));
                }
            }
            Request::Show { app, rect } => {
                let (x, y) = (rect.x.round() as i32, rect.y.round() as i32);
                let (w, h) = (rect.width.round() as i32, rect.height.round() as i32);
                self.show_app(&app, Rectangle::new((x, y).into(), (w, h).into()))
            }
            Request::Hide => self.hide_apps(),
            Request::Close { app } => self.close_app(&app),
        }
    }

    fn launch(&mut self, id: &str, argv: &[String], env: &HashMap<String, String>) -> io::Result<()> {
        if self.apps.contains_key(id) {
            return Ok(());
        }
        let (program, args) = argv.split_first().ok_or_else(|| io::Error::other("empty argv"))?;

        // Every app gets its own Wayland connection, so the compositor knows which window is whose.
        let (server, client) = UnixStream::pair()?;
        self.display_handle
            .insert_client(
                server,
                Arc::new(ClientState { compositor_state: Default::default(), role: Role::App(id.to_string()) }),
            )
            .map_err(io::Error::other)?;

        let fd = client.as_raw_fd();
        let mut command = Command::new(program);
        command
            .args(args)
            .env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("LANG", std::env::var("LANG").unwrap_or_else(|_| "C.UTF-8".into()))
            .env("XCURSOR_SIZE", std::env::var("XCURSOR_SIZE").unwrap_or_else(|_| "32".into()))
            .envs(env)
            .env("WAYLAND_SOCKET", fd.to_string())
            .env("DRIVEDECK_APP_ID", id);
        inherit(&mut command, fd);
        drop_capabilities(&mut command);
        let child = command.spawn()?;
        drop(client);
        tracing::info!(id, pid = child.id(), "app started");

        let screen = self.screen();
        self.apps.insert(id.to_string(), AppWindow { pid: Some(child.id()), window: None, rect: screen });
        watch(&self.loop_handle, child, Some(id.to_string()));
        Ok(())
    }

    fn close_app(&mut self, id: &str) {
        let Some(app) = self.apps.get(id) else { return };
        if let Some(toplevel) = app.window.as_ref().and_then(|w| w.toplevel()) {
            toplevel.send_close();
        }
        let (id, pid) = (id.to_string(), app.pid);
        if self.visible.as_deref() == Some(id.as_str()) {
            self.hide_apps();
        }
        let _ = self.loop_handle.insert_source(Timer::from_duration(CLOSE_TIMEOUT), move |_, _, state| {
            if let (Some(app), Some(pid)) = (state.apps.get(&id), pid) {
                if app.pid == Some(pid) {
                    tracing::info!(id, "app did not quit, killing it");
                    if let Some(pid) = rustix::process::Pid::from_raw(pid as i32) {
                        let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
                    }
                }
            }
            TimeoutAction::Drop
        });
    }

    fn app_exited(&mut self, id: &str, code: i32) {
        tracing::info!(id, code, "app exited");
        if let Some(app) = self.apps.remove(id) {
            if let Some(w) = app.window {
                self.space.unmap_elem(&w);
            }
        }
        if self.visible.as_deref() == Some(id) {
            self.visible = None;
            self.focus_default();
        }
        self.schedule_render();
        self.send_event(json!({ "event": "exited", "app": id, "code": code }));
    }
}
