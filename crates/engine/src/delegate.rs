use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};

use futures::channel::mpsc::UnboundedSender;
use hyprspace_harness::Mcp;
use hyprspace_proto::schedule::ScheduleAsk;
use hyprspace_proto::{Agent, Delegation, Event, SessionId};
use serde_json::{Value, json};

#[derive(Clone, Default)]
pub struct Delegates(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    port: Option<u16>,
    tokens: HashMap<String, SessionId>,
    waiting: HashMap<u64, mpsc::Sender<(bool, String)>>,
    next: u64,
    dir: std::path::PathBuf,
    secrets: HashMap<SessionId, Arc<Mutex<Vec<tempfile::TempPath>>>>,
}

impl Delegates {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn mcp(&self, id: SessionId, events: &UnboundedSender<Event>) -> Option<Mcp> {
        let command = std::env::current_exe().ok()?;
        let port = self.port(events)?;
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).ok()?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        self.lock().tokens.insert(token.clone(), id);
        Some(Mcp {
            command,
            args: vec!["mcp".into(), port.to_string(), token],
        })
    }

    pub fn new(dir: &std::path::Path) -> Self {
        crate::secret::cleanup(dir);
        Self(Arc::new(Mutex::new(Inner {
            dir: dir.to_owned(),
            ..Inner::default()
        })))
    }

    pub fn shutdown(&self) {
        let mut inner = self.lock();
        inner.tokens.clear();
        inner.secrets.clear();
    }

    pub fn finish(&self, id: SessionId) {
        self.lock().secrets.remove(&id);
    }

    pub fn close(&self, id: SessionId) {
        self.lock().tokens.retain(|_, session| *session != id);
        self.finish(id);
    }

    pub fn answer(&self, request: u64, ok: bool, text: String) {
        if let Some(tx) = self.lock().waiting.remove(&request) {
            let _ = tx.send((ok, text));
        }
    }

    fn port(&self, events: &UnboundedSender<Event>) -> Option<u16> {
        if let Some(port) = self.lock().port {
            return Some(port);
        }
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        self.lock().port = Some(port);
        let (me, events) = (self.clone(), events.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (me, events) = (me.clone(), events.clone());
                std::thread::spawn(move || me.serve(stream, &events));
            }
        });
        Some(port)
    }

    fn secret(
        &self,
        parent: SessionId,
        v: &Value,
        events: &UnboundedSender<Event>,
        socket: &TcpStream,
    ) -> Result<std::path::PathBuf, &'static str> {
        let (dir, run) = {
            let mut inner = self.lock();
            if inner.tokens.get(v["token"].as_str().unwrap_or_default()) != Some(&parent) {
                return Err("Session closed.");
            }
            let run = Arc::downgrade(inner.secrets.entry(parent).or_default());
            (inner.dir.clone(), run)
        };
        let field = |key: &str, max| {
            v[key]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control))
                .map(str::to_owned)
                .ok_or("Give a short label and reason.")
        };
        let (tx, rx) = mpsc::channel();
        events
            .unbounded_send(Event::Secret {
                parent,
                label: field("label", 80)?,
                reason: field("reason", 240)?,
                reply: hyprspace_proto::wire::SecretReply(Arc::new(tx)),
            })
            .map_err(|_| "HyprSpace closed.")?;
        let value = rx
            .recv()
            .map_err(|_| "Secret request declined.")?
            .ok_or("Another secret request is open. Retry after it finishes.")?;
        // A cancelled CLI must not leave a credential behind.
        socket.set_nonblocking(true).map_err(|_| "Disconnected.")?;
        let connected =
            matches!(socket.peek(&mut [0]), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock);
        socket.set_nonblocking(false).map_err(|_| "Disconnected.")?;
        if !connected || value.is_empty() {
            return Err("Secret request cancelled.");
        }
        let files = run.upgrade().ok_or("Run ended.")?;
        let file = crate::secret::save(&dir, &value)
            .map_err(|_| "Could not write the temporary secret.")?;
        let path = file.path().to_owned();
        files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(file.into_temp_path());
        Ok(path)
    }

    fn serve(&self, mut s: TcpStream, events: &UnboundedSender<Event>) {
        let Some(body) = crate::hooks::read_request(&mut s) else {
            return;
        };
        let _ = s.set_read_timeout(None);
        let v: Value = serde_json::from_str(&body).unwrap_or_default();
        let parent = self
            .lock()
            .tokens
            .get(v["token"].as_str().unwrap_or_default())
            .copied();
        let (ok, text) = if let Some(parent) = parent
            && v["tool"] == "request_secret"
        {
            match self.secret(parent, &v, events, &s) {
                Ok(path) => (
                    true,
                    format!(
                        "Secret saved for this run. Read it inside your command from {}. Never print it. Delete it after use.",
                        path.display()
                    ),
                ),
                Err(message) => (false, message.into()),
            }
        } else {
            let made = parent.map(|parent| match v["tool"].as_str() {
                Some("schedule") => scheduled(&v).map(|ask| Event::Schedule {
                    request: 0,
                    parent,
                    ask,
                }),
                _ => ask(&v).map(|ask| Event::Delegate {
                    request: 0,
                    parent,
                    ask,
                }),
            });
            match made {
                None => (false, "This session can't hand out tasks.".into()),
                Some(Err(why)) => (false, why),
                Some(Ok(mut event)) => {
                    let (tx, rx) = mpsc::channel();
                    let request = {
                        let mut inner = self.lock();
                        inner.next += 1;
                        let request = inner.next;
                        inner.waiting.insert(request, tx);
                        request
                    };
                    if let Event::Delegate { request: r, .. } | Event::Schedule { request: r, .. } =
                        &mut event
                    {
                        *r = request;
                    }
                    let _ = events.unbounded_send(event);
                    rx.recv()
                        .unwrap_or((false, "HyprSpace closed before the task finished.".into()))
                }
            }
        };
        let body = json!({ "ok": ok, "text": text }).to_string();
        let _ = write!(
            s,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    }
}

fn ask(v: &Value) -> Result<Delegation, String> {
    let agent = match v["agent"].as_str() {
        Some("claude") => Agent::Claude,
        Some("codex") => Agent::Codex,
        _ => return Err("agent has to be claude or codex.".into()),
    };
    let task = v["task"].as_str().unwrap_or_default().trim().to_string();
    if task.is_empty() {
        return Err("task can't be empty.".into());
    }
    let opt = |k: &str| {
        v[k].as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    Ok(Delegation {
        agent,
        model: opt("model"),
        effort: opt("effort"),
        title: opt("title"),
        task,
    })
}

fn scheduled(v: &Value) -> Result<ScheduleAsk, String> {
    let opt = |k: &str| {
        v[k].as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let task = opt("task").ok_or("task can't be empty.")?;
    let repeat = opt("repeat")
        .unwrap_or_else(|| "once".into())
        .to_lowercase();
    if !["once", "hourly", "daily", "weekly"].contains(&repeat.as_str()) {
        return Err("repeat has to be once, hourly, daily or weekly.".into());
    }
    Ok(ScheduleAsk {
        name: opt("name"),
        task,
        repeat,
        time: opt("time"),
        date: opt("date"),
        day: opt("day"),
    })
}

const SCHEDULE: &str = "Run something in this thread later: once at a time, or hourly, daily or weekly. At that time HyprSpace sends the task to this thread as a new message, so it runs with this conversation in view. Times are the user's local time. Use it when the user asks to check, retry or report on something later. The reply says when it will run.";

const TOOL: &str = "Hand a task to another coding agent and wait for its final reply. It runs in its own HyprSpace thread in this folder with this thread's permissions, and the user can watch and answer it there. It doesn't see this conversation, so put everything it needs in the task. Use it to bring in a different agent or model, like a plan from one and the build from another. Several calls at once run in parallel.";

fn tools() -> Value {
    json!({ "tools": [{
        "name": "request_secret",
        "description": "When you need a password, API key, token or PIN from the user, use this instead of asking in chat. Returns a temporary file path for this run. Read the file inside a command, never echo or log the value, and delete the file after use. Never put secrets in arguments. Respect a decline.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "label": {"type":"string","maxLength":80,"description":"Credential name only"},
                "reason": {"type":"string","maxLength":240,"description":"Where and why it will be used"}
            },
            "required":["label","reason"]
        }
    }, {
        "name": "delegate",
        "description": TOOL,
        "inputSchema": {
            "type": "object",
            "properties": {
                "agent": { "type": "string", "enum": ["claude", "codex"] },
                "task": { "type": "string", "description": "What to do, with all the context it needs." },
                "model": { "type": "string", "description": "A model the agent's CLI takes, like opus or sonnet for Claude, gpt-5.5 for Codex. Leave out for its default." },
                "effort": { "type": "string", "description": "low, medium, high, xhigh or max. Leave out for the model's default." },
                "title": { "type": "string", "description": "A short name for the thread." }
            },
            "required": ["agent", "task"]
        }
    }, {
        "name": "schedule",
        "description": SCHEDULE,
        "inputSchema": {
            "type": "object",
            "properties": {
                "task": { "type": "string", "description": "What to do when it runs, written as the message to send." },
                "repeat": { "type": "string", "enum": ["once", "hourly", "daily", "weekly"], "description": "Leave out for once." },
                "time": { "type": "string", "description": "Local time of day, like 23:00 or 9:30am. Not needed for hourly." },
                "date": { "type": "string", "description": "For once: the local date, YYYY-MM-DD. Leave out for the next time the clock reaches time." },
                "day": { "type": "string", "description": "For weekly: the day, like wednesday. Leave out for today's." },
                "name": { "type": "string", "description": "A short name for it, shown to the user." }
            },
            "required": ["task"]
        }
    }]})
}

pub fn run(port: u16, token: &str) {
    let out = Arc::new(Mutex::new(std::io::stdout()));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = msg.get("id").cloned() else {
            continue;
        };
        match msg["method"].as_str().unwrap_or_default() {
            "initialize" => {
                let version = msg["params"]["protocolVersion"]
                    .as_str()
                    .unwrap_or("2025-06-18");
                reply(
                    &out,
                    json!({ "jsonrpc": "2.0", "id": id, "result": {
                        "protocolVersion": version,
                        "capabilities": { "tools": {} },
                        "serverInfo": { "name": "hyprspace", "version": env!("CARGO_PKG_VERSION") }
                    }}),
                );
            }
            "ping" => reply(&out, json!({ "jsonrpc": "2.0", "id": id, "result": {} })),
            "tools/list" => reply(
                &out,
                json!({ "jsonrpc": "2.0", "id": id, "result": tools() }),
            ),
            "tools/call" => {
                let mut body = msg["params"]["arguments"].clone();
                if !body.is_object() {
                    body = json!({});
                }
                body["token"] = json!(token);
                body["tool"] = msg["params"]["name"].clone();
                let out = out.clone();
                std::thread::spawn(move || {
                    let (ok, text) = call(port, &body.to_string());
                    reply(
                        &out,
                        json!({ "jsonrpc": "2.0", "id": id, "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": !ok
                        }}),
                    );
                });
            }
            _ => reply(
                &out,
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "Unknown method" } }),
            ),
        }
    }
}

fn reply(out: &Mutex<std::io::Stdout>, msg: Value) {
    let mut out = out.lock().unwrap_or_else(|e| e.into_inner());
    let _ = writeln!(out, "{msg}");
    let _ = out.flush();
}

fn call(port: u16, body: &str) -> (bool, String) {
    let lost = (
        false,
        "Lost HyprSpace before the task finished.".to_string(),
    );
    let Ok(mut s) = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))) else {
        return (false, "HyprSpace isn't running.".into());
    };
    let req = format!(
        "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    if s.write_all(req.as_bytes()).is_err() {
        return lost;
    }
    let mut resp = String::new();
    if s.read_to_string(&mut resp).is_err() {
        return lost;
    }
    let Some((_, body)) = resp.split_once("\r\n\r\n") else {
        return lost;
    };
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    match (v["ok"].as_bool(), v["text"].as_str()) {
        (Some(ok), Some(text)) => (ok, text.to_string()),
        _ => lost,
    }
}

#[cfg(test)]
mod tests {
    use futures::StreamExt;

    use super::*;

    #[test]
    fn secret_returns_only_a_path_and_expires_with_its_run() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let d = Delegates::new(dir.path());
        let id = SessionId(9);
        let mcp = d.mcp(id, &tx).unwrap();
        let port = mcp.args[1].parse().unwrap();
        let body = json!({"token":mcp.args[2],"tool":"request_secret","label":"Demo key","reason":"Test the service"}).to_string();
        let request = || {
            let body = body.clone();
            std::thread::spawn(move || call(port, &body))
        };
        let waiting = request();
        let Some(event) = futures::executor::block_on(rx.next()) else {
            panic!()
        };
        assert!(serde_json::to_string(&event).is_err());
        let Event::Secret { reply, parent, .. } = event else {
            panic!()
        };
        assert_eq!(parent, id);
        reply.0.send(Some("only-in-the-file".into())).unwrap();
        let (ok, result) = waiting.join().unwrap();
        assert!(ok && !result.contains("only-in-the-file"));
        let path = std::fs::read_dir(dir.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert!(result.contains(&*path.to_string_lossy()));
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&path)
                .unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "only-in-the-file");
        d.finish(id);
        assert!(!path.exists());

        let waiting = request();
        drop(futures::executor::block_on(rx.next()));
        assert!(!waiting.join().unwrap().0);

        let waiting = request();
        let Some(Event::Secret { reply, .. }) = futures::executor::block_on(rx.next()) else {
            panic!()
        };
        d.finish(id);
        reply.0.send(Some("too late".into())).unwrap();
        assert!(!waiting.join().unwrap().0);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_call_waits_for_the_ui_and_gets_its_answer() {
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let d = Delegates::default();
        let mcp = d.mcp(SessionId(4), &tx).unwrap();
        let (port, token) = (mcp.args[1].parse().unwrap(), mcp.args[2].clone());
        let body = json!({ "token": token, "agent": "codex", "task": "Build it", "model": "" });
        let waiting = std::thread::spawn(move || call(port, &body.to_string()));
        let Some(Event::Delegate {
            request,
            parent,
            ask,
        }) = futures::executor::block_on(rx.next())
        else {
            panic!("no delegation");
        };
        assert_eq!(parent, SessionId(4));
        assert_eq!(
            (ask.agent, ask.model, ask.task.as_str()),
            (Agent::Codex, None, "Build it")
        );
        d.answer(request, true, "Built.".into());
        assert_eq!(waiting.join().unwrap(), (true, "Built.".to_string()));

        let bad = json!({ "token": "nope", "agent": "codex", "task": "x" }).to_string();
        assert!(!call(port, &bad).0);
    }

    #[test]
    fn a_schedule_call_reaches_the_ui_as_a_schedule() {
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let d = Delegates::default();
        let mcp = d.mcp(SessionId(5), &tx).unwrap();
        let (port, token) = (mcp.args[1].parse().unwrap(), mcp.args[2].clone());
        let body =
            json!({ "token": token, "tool": "schedule", "task": "Check memory", "time": "11pm" });
        let waiting = std::thread::spawn(move || call(port, &body.to_string()));
        let Some(Event::Schedule {
            request,
            parent,
            ask,
        }) = futures::executor::block_on(rx.next())
        else {
            panic!("no schedule");
        };
        assert_eq!(parent, SessionId(5));
        assert_eq!(
            (ask.task.as_str(), ask.repeat.as_str(), ask.time.as_deref()),
            ("Check memory", "once", Some("11pm"))
        );
        d.answer(request, true, "Scheduled.".into());
        assert_eq!(waiting.join().unwrap(), (true, "Scheduled.".to_string()));

        let token = mcp.args[2].clone();
        let bad = json!({ "token": token, "tool": "schedule", "task": "x", "repeat": "monthly" });
        assert!(!call(port, &bad.to_string()).0);
    }
}
