//! Small wrappers around the operating system: volume and speech output.
//!
//! On Linux the host expects PipeWire (`wpctl`) and `espeak-ng`, on macOS (development) it uses
//! `osascript` and `say`. Missing tools are not fatal: the call is logged and ignored.

use std::process::{Command, Stdio};

/// Current output volume in percent, or `None` if it cannot be read.
pub fn volume() -> Option<u8> {
    if cfg!(target_os = "macos") {
        let out = run_output("osascript", &["-e", "output volume of (get volume settings)"])?;
        out.trim().parse().ok()
    } else {
        // Output looks like "Volume: 0.45" or "Volume: 0.45 [MUTED]".
        let out = run_output("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
        let value: f32 = out.split_whitespace().nth(1)?.parse().ok()?;
        Some((value * 100.0).round().clamp(0.0, 100.0) as u8)
    }
}

/// Sets the output volume in percent.
pub fn set_volume(percent: u8) {
    let percent = percent.min(100);
    if cfg!(target_os = "macos") {
        run("osascript", &["-e", &format!("set volume output volume {percent}")]);
    } else {
        let value = format!("{:.2}", f32::from(percent) / 100.0);
        run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &value]);
    }
}

/// Speaks the text without blocking the caller.
pub fn speak(text: &str, language: &str) {
    if cfg!(target_os = "macos") {
        spawn("say", &[text]);
    } else {
        spawn("espeak-ng", &["-v", language, text]);
    }
}

fn run_output(program: &str, args: &[&str]) -> Option<String> {
    match Command::new(program).args(args).stderr(Stdio::null()).output() {
        Ok(out) if out.status.success() => String::from_utf8(out.stdout).ok(),
        Ok(out) => {
            eprintln!("[system] {program} failed with {}", out.status);
            None
        }
        Err(err) => {
            eprintln!("[system] {program} not available: {err}");
            None
        }
    }
}

fn run(program: &str, args: &[&str]) {
    run_output(program, args);
}

fn spawn(program: &str, args: &[&str]) {
    if let Err(err) = Command::new(program).args(args).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        eprintln!("[system] {program} not available: {err}");
    }
}
