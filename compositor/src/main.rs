//! DriveDeck compositor. It owns the screen: the DriveDeck shell (the `drivedeck` host with the web UI)
//! fills it, native apps are drawn on top of it, but only inside the rectangle the shell gives them
//! (the app area from `kit/layout.json`). Apps cannot place, resize or decorate their own windows.
//!
//! Start it on a tty (DRM/KMS, libinput, libseat) or inside another Wayland or X11 session for
//! development, it picks the nested backend when `WAYLAND_DISPLAY` or `DISPLAY` is set:
//!
//! ```text
//! drivedeck-compositor [-- <shell command>]      default shell: /opt/drivedeck/drivedeck
//! ```
//!
//! The shell gets a control channel as file descriptor `DRIVEDECK_COMPOSITOR_FD`, see `control.rs`.

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("drivedeck-compositor only runs on Linux. On macOS start the host alone: cargo run -p drivedeck");
    std::process::exit(1);
}
