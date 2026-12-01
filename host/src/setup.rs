//! Setup from the phone: nothing is typed in the car. The car shows a QR code with
//! `http://<car ip>:8640/s/<token>`, the phone (in the same network, usually its own hotspot) opens a
//! page there and sends the settings back.
//!
//! The server only runs while the QR code is shown (10 minutes at most), the token is random and new
//! every time. It is plain HTTP inside the local network: good against people around the car, not
//! against someone in the same network listening; secrets are never sent back to the page.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::settings::{Settings, Values};

pub const PORT: u16 = 8640;
const LIFETIME: Duration = Duration::from_secs(600);
const MAX_BODY: usize = 64 * 1024;
const PAGE: &str = include_str!("setup.html");

struct Session {
    token: String,
    until: Instant,
}

pub struct Setup {
    settings: Arc<Settings>,
    session: Mutex<Option<Session>>,
    running: Mutex<bool>,
    on_saved: Box<dyn Fn(Value) + Send + Sync>,
}

impl Setup {
    pub fn new(settings: Arc<Settings>, on_saved: impl Fn(Value) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self { settings, session: Mutex::new(None), running: Mutex::new(false), on_saved: Box::new(on_saved) })
    }

    /// Opens (or renews) a setup session, returns the URL for the QR code.
    pub fn start(self: &Arc<Self>) -> Result<Value, String> {
        // DRIVEDECK_SETUP_HOST: the address the phone should use, e.g. the Mac when DriveDeck runs in the VM
        let ip = match std::env::var("DRIVEDECK_SETUP_HOST") {
            Ok(host) if !host.is_empty() => host,
            _ => lan_ip().ok_or("Kein Netzwerk: das Auto muss im WLAN oder am Hotspot des Handys sein")?.to_string(),
        };
        let token = random_token()?;
        *self.session.lock().unwrap() = Some(Session { token: token.clone(), until: Instant::now() + LIFETIME });
        let mut running = self.running.lock().unwrap();
        if !*running {
            let listener = TcpListener::bind(("0.0.0.0", PORT)).map_err(|e| format!("Port {PORT}: {e}"))?;
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            *running = true;
            let setup = self.clone();
            std::thread::spawn(move || setup.serve(listener));
        }
        Ok(json!({ "url": format!("http://{ip}:{PORT}/s/{token}"), "seconds": LIFETIME.as_secs() }))
    }

    pub fn stop(&self) {
        *self.session.lock().unwrap() = None;
    }

    fn serve(self: Arc<Self>, listener: TcpListener) {
        loop {
            let open = self.session.lock().unwrap().as_ref().is_some_and(|s| Instant::now() < s.until);
            if !open {
                break;
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                    if let Err(e) = self.handle(stream) {
                        eprintln!("[drivedeck] setup request: {e}");
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(150)),
                Err(e) => {
                    eprintln!("[drivedeck] setup server: {e}");
                    break;
                }
            }
        }
        *self.session.lock().unwrap() = None;
        *self.running.lock().unwrap() = false;
    }

    fn handle(&self, stream: TcpStream) -> Result<(), String> {
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|e| e.to_string())?;
        let mut parts = line.split_whitespace();
        let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let mut length = 0usize;
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).map_err(|e| e.to_string())?;
            if header.trim().is_empty() {
                break;
            }
            if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
        let token = path.strip_prefix("/s/").unwrap_or("");
        let valid = self.session.lock().unwrap().as_ref().is_some_and(|s| equal(token.as_bytes(), s.token.as_bytes()));
        let mut stream = stream;
        if !valid {
            return respond(&mut stream, "404 Not Found", "text/plain", "Dieser Link ist abgelaufen. Bitte im Auto einen neuen QR-Code öffnen.");
        }
        match method {
            "GET" => {
                let data = self.settings.public().to_string().replace("</", "<\\/");
                respond(&mut stream, "200 OK", "text/html; charset=utf-8", &PAGE.replace("__SETUP__", &data))
            }
            "POST" if length <= MAX_BODY => {
                let mut body = vec![0u8; length];
                reader.read_exact(&mut body).map_err(|e| e.to_string())?;
                let result = serde_json::from_slice::<Values>(&body)
                    .map_err(|e| format!("Ungültige Daten: {e}"))
                    .and_then(|values| self.settings.merge(values));
                match result {
                    Ok(()) => {
                        (self.on_saved)(self.settings.public());
                        respond(&mut stream, "200 OK", "application/json", r#"{"ok":true}"#)
                    }
                    Err(e) => respond(&mut stream, "400 Bad Request", "application/json", &json!({ "ok": false, "error": e }).to_string()),
                }
            }
            _ => respond(&mut stream, "400 Bad Request", "text/plain", "Bad request"),
        }
    }
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &str) -> Result<(), String> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .map_err(|e| e.to_string())
}

/// The address of the car in the local network. Connecting a UDP socket sends nothing, it only
/// asks the system which interface it would use; 192.0.2.1 is a documentation address.
fn lan_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("no randomness: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compares without stopping at the first difference.
fn equal(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
