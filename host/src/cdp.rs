//! Remote control of Chromium for the assistant, over the DevTools protocol on a pipe
//! (`--remote-debugging-pipe`: Chromium reads commands on fd 3 and writes on fd 4, messages end
//! with a NUL byte). Only the host holds the other ends, so no app and no web page can reach it,
//! unlike a DevTools port on localhost.
//!
//! Every page gets the assistant's helper script (`ui/agent-page.js`, `window.__ai`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

const TIMEOUT: Duration = Duration::from_secs(15);

pub struct Cdp {
    writer: Mutex<File>,
    pending: Mutex<HashMap<u64, mpsc::Sender<Value>>>,
    next: AtomicU64,
    session: Mutex<Option<String>>,
    load_waiters: Mutex<Vec<mpsc::Sender<()>>>,
    agent: String,
}

impl Cdp {
    pub fn new(writer: File, reader: File, agent: String, on_closed: impl Fn() + Send + 'static) -> Arc<Self> {
        let cdp = Arc::new(Self {
            writer: Mutex::new(writer),
            pending: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            session: Mutex::new(None),
            load_waiters: Mutex::new(Vec::new()),
            agent,
        });
        let reading = cdp.clone();
        std::thread::spawn(move || {
            let mut input = BufReader::new(reader);
            let mut message = Vec::new();
            while input.read_until(0, &mut message).map(|n| n > 0).unwrap_or(false) {
                message.pop_if(|b| *b == 0);
                if let Ok(value) = serde_json::from_slice::<Value>(&message) {
                    reading.dispatch(value);
                }
                message.clear();
            }
            on_closed();
        });
        cdp
    }

    fn dispatch(&self, value: Value) {
        if let Some(id) = value["id"].as_u64() {
            if let Some(sender) = self.pending.lock().unwrap().remove(&id) {
                let _ = sender.send(value);
            }
            return;
        }
        match value["method"].as_str() {
            Some("Page.loadEventFired") => {
                for waiter in self.load_waiters.lock().unwrap().drain(..) {
                    let _ = waiter.send(());
                }
            }
            Some("Target.detachedFromTarget") => *self.session.lock().unwrap() = None,
            _ => {}
        }
    }

    fn call(&self, method: &str, params: Value, session: Option<&str>) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = mpsc::channel();
        self.pending.lock().unwrap().insert(id, sender);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        {
            let mut writer = self.writer.lock().unwrap();
            let mut bytes = message.to_string().into_bytes();
            bytes.push(0);
            writer.write_all(&bytes).map_err(|e| format!("browser closed: {e}"))?;
        }
        let reply = receiver.recv_timeout(TIMEOUT).map_err(|_| {
            self.pending.lock().unwrap().remove(&id);
            format!("{method}: no answer from the browser")
        })?;
        if let Some(error) = reply.get("error") {
            return Err(format!("{method}: {}", error["message"].as_str().unwrap_or("error")));
        }
        Ok(reply["result"].clone())
    }

    /// Session of the page shown, attached on first use, with the helper script in every page.
    fn page(&self) -> Result<String, String> {
        if let Some(session) = self.session.lock().unwrap().clone() {
            return Ok(session);
        }
        let targets = self.call("Target.getTargets", json!({}), None)?;
        let target = targets["targetInfos"]
            .as_array()
            .and_then(|list| list.iter().find(|t| t["type"] == "page" && !t["url"].as_str().unwrap_or("").starts_with("devtools:")))
            .and_then(|t| t["targetId"].as_str().map(String::from))
            .ok_or("no browser tab")?;
        let attached = self.call("Target.attachToTarget", json!({ "targetId": target, "flatten": true }), None)?;
        let session = attached["sessionId"].as_str().ok_or("attach failed")?.to_string();
        self.call("Page.enable", json!({}), Some(&session))?;
        self.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": self.agent }), Some(&session))?;
        self.call("Runtime.evaluate", json!({ "expression": self.agent }), Some(&session))?;
        *self.session.lock().unwrap() = Some(session.clone());
        Ok(session)
    }

    /// Runs an expression in the page (the helper is there), returns its JSON value.
    pub fn eval(&self, expression: &str) -> Result<Value, String> {
        let session = self.page()?;
        let full = format!("{}\n;({expression})", self.agent);
        let result = self.call(
            "Runtime.evaluate",
            json!({ "expression": full, "returnByValue": true, "awaitPromise": true, "userGesture": true }),
            Some(&session),
        )?;
        if let Some(details) = result.get("exceptionDetails") {
            let text = details["exception"]["description"].as_str().or(details["text"].as_str()).unwrap_or("error");
            return Err(text.chars().take(300).collect());
        }
        Ok(result["result"]["value"].clone())
    }

    /// Opens a URL in the shown tab and waits until it has loaded (or 15 s).
    pub fn navigate(&self, url: &str) -> Result<(), String> {
        let session = self.page()?;
        let (sender, receiver) = mpsc::channel();
        self.load_waiters.lock().unwrap().push(sender);
        self.call("Page.navigate", json!({ "url": url }), Some(&session))?;
        let _ = receiver.recv_timeout(TIMEOUT);
        Ok(())
    }

    pub fn back(&self) -> Result<(), String> {
        self.eval("history.back()").map(|_| ())
    }
}
