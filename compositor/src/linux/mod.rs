mod control;
mod cursor;
mod handlers;
mod input;
mod render;
mod state;
mod udev;
mod winit;

use std::process::Command;

use smithay::reexports::{calloop::EventLoop, wayland_server::Display};

pub use state::DriveDeck;

const DEFAULT_SHELL: &str = "/opt/drivedeck/drivedeck";

pub fn main() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let mut event_loop: EventLoop<'static, DriveDeck> = EventLoop::try_new().expect("event loop");
    let display: Display<DriveDeck> = Display::new().expect("wayland display");
    let mut state = DriveDeck::new(&mut event_loop, display);

    let nested = std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some();
    let started = if nested {
        winit::init(&mut event_loop, &mut state)
    } else {
        udev::init(&mut event_loop, &mut state)
    };
    if let Err(e) = started {
        tracing::error!("cannot start the {} backend: {e}", if nested { "nested" } else { "DRM" });
        std::process::exit(1);
    }

    // Clients find the compositor through this, the apps never see it (they get their own socket).
    std::env::set_var("WAYLAND_DISPLAY", &state.socket_name);
    std::env::remove_var("DISPLAY");

    let args: Vec<String> = std::env::args().skip_while(|a| a != "--").skip(1).collect();
    let mut shell = match args.split_first() {
        Some((program, rest)) => {
            let mut c = Command::new(program);
            c.args(rest);
            c
        }
        None => Command::new(std::env::var("DRIVEDECK_SHELL").unwrap_or_else(|_| DEFAULT_SHELL.into())),
    };
    if let Err(e) = control::spawn_shell(&mut state, &event_loop.handle(), &mut shell) {
        tracing::error!("cannot start the shell: {e}");
        std::process::exit(1);
    }

    event_loop
        .run(None, &mut state, |state| {
            state.space.refresh();
            state.popups.cleanup();
            let _ = state.display_handle.flush_clients();
        })
        .expect("event loop");
}
