//! Talking to the car. In DriveDeck the host gives every native app a Unix socket (`DRIVEDECK_SDK`),
//! the calls and permissions are the same as for web apps (see docs/apps.md). Outside DriveDeck the
//! calls answer with simulated values, so an app can be developed on any computer:
//! `DRIVEDECK_SIM_SPEED=80 cargo run` simulates driving.
//!
//! The calls block for a few milliseconds at most. In `update`, wrap them in `Task::perform` if you
//! call them often:
//!
//! ```ignore
//! Task::perform(async { drivedeck_kit::sdk::vehicle() }, Message::Vehicle)
//! ```

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Vehicle {
    /// km/h
    pub speed: f64,
    pub moving: bool,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Location {
    pub lat: f64,
    pub lng: f64,
}

struct Connection {
    writer: UnixStream,
    reader: BufReader<UnixStream>,
    next_id: u64,
}

static CONNECTION: Mutex<Option<Connection>> = Mutex::new(None);

/// True when the app runs in DriveDeck and not in the simulator.
pub fn in_car() -> bool {
    std::env::var_os("DRIVEDECK_SDK").is_some()
}

/// A raw SDK call. Prefer the typed functions below.
pub fn call(method: &str, args: Value) -> Result<Value> {
    let Some(path) = std::env::var_os("DRIVEDECK_SDK") else {
        return simulate(method, &args);
    };
    let mut guard = CONNECTION.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        let stream = UnixStream::connect(&path).map_err(|e| Error(format!("SDK socket: {e}")))?;
        stream.set_read_timeout(Some(Duration::from_secs(6))).ok();
        let reader = BufReader::new(stream.try_clone().map_err(|e| Error(e.to_string()))?);
        *guard = Some(Connection { writer: stream, reader, next_id: 1 });
    }
    let connection = guard.as_mut().expect("connection");
    let id = connection.next_id;
    connection.next_id += 1;
    let result = (|| {
        writeln!(connection.writer, "{}", json!({ "id": id, "method": method, "args": args })).map_err(|e| Error(e.to_string()))?;
        let mut line = String::new();
        connection.reader.read_line(&mut line).map_err(|e| Error(e.to_string()))?;
        let reply: Value = serde_json::from_str(&line).map_err(|e| Error(format!("bad SDK reply: {e}")))?;
        if reply["ok"].as_bool() == Some(true) {
            Ok(reply["value"].clone())
        } else {
            Err(Error(reply["error"].as_str().unwrap_or("SDK error").to_string()))
        }
    })();
    if result.is_err() {
        // a broken connection is opened again on the next call
        *guard = None;
    }
    result
}

/// Short message at the bottom of the screen.
pub fn toast(text: &str) -> Result<()> {
    call("toast", json!({ "text": text })).map(|_| ())
}

/// Reads the text aloud. Permission "speech".
pub fn speak(text: &str) -> Result<()> {
    call("speak", json!({ "text": text })).map(|_| ())
}

/// Speed and whether the car moves. Permission "vehicle".
pub fn vehicle() -> Result<Vehicle> {
    serde_json::from_value(call("vehicle", json!({}))?).map_err(|e| Error(e.to_string()))
}

/// Position, None without GPS fix. Permission "location".
pub fn location() -> Result<Option<Location>> {
    serde_json::from_value(call("location", json!({}))?).map_err(|e| Error(e.to_string()))
}

/// Language of the interface: "de", "tr" or "en".
pub fn language() -> String {
    call("language", json!({})).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_else(|| "de".into())
}

/// True while the car drives. No permission needed, the kit uses it for the driving rules.
pub fn driving() -> bool {
    call("driving", json!({})).ok().and_then(|v| v["moving"].as_bool()).unwrap_or(false)
}

/// Closes the app window, DriveDeck then ends the app.
pub fn close() {
    if call("close", json!({})).is_err() || !in_car() {
        std::process::exit(0);
    }
}

fn simulate(method: &str, args: &Value) -> Result<Value> {
    let speed: f64 = std::env::var("DRIVEDECK_SIM_SPEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    Ok(match method {
        "vehicle" => json!({ "speed": speed, "moving": speed > 5.0 }),
        "driving" => json!({ "moving": speed > 5.0 }),
        "location" => json!({ "lat": 52.52, "lng": 13.405 }),
        "language" => json!(std::env::var("DRIVEDECK_SIM_LANG").unwrap_or_else(|_| "de".into())),
        "toast" | "speak" => {
            eprintln!("[drivedeck {method}] {}", args["text"].as_str().unwrap_or_default());
            Value::Null
        }
        "close" => Value::Null,
        other => return Err(Error(format!("unknown method {other}"))),
    })
}
