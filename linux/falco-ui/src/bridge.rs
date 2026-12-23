//! One long-lived Python process answers the window's requests.
//!
//! A thread owns the process: it sends queued requests in order, polls for
//! changes in between, and starts a new process when one stops answering.
use crate::model::Snapshot;
use futures::channel::mpsc::UnboundedSender;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

const OPEN_POLL: Duration = Duration::from_millis(400);
const CLOSED_POLL: Duration = Duration::from_secs(3);
/// Removing history may wait up to ten seconds for its lock.
const REPLY_WAIT: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub enum Update {
    Snapshot(Box<Snapshot>),
    /// The service can't be read at all; the reason is for the user.
    Unreachable(String),
    Reply {
        request: Value,
        result: Result<Value, String>,
    },
}

#[derive(Clone)]
pub struct Bridge {
    requests: Sender<Value>,
    window_open: Arc<AtomicBool>,
}

impl Bridge {
    pub fn start(updates: UnboundedSender<Update>) -> Self {
        let (requests, queue) = channel();
        let window_open = Arc::new(AtomicBool::new(true));
        let open = window_open.clone();
        std::thread::Builder::new()
            .name("falco-bridge".into())
            .spawn(move || run(queue, open, updates))
            .expect("bridge thread");
        Self {
            requests,
            window_open,
        }
    }

    pub fn send(&self, request: Value) {
        let _ = self.requests.send(request);
    }

    /// Look for changes less often while no window shows them.
    pub fn set_window_open(&self, open: bool) {
        self.window_open.store(open, Ordering::Relaxed);
    }
}

struct Process {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
}

impl Process {
    fn start() -> Result<Self, String> {
        let python = std::env::var_os("PHONON_PYTHON").unwrap_or_else(|| "python3".into());
        let module = std::env::var_os("PHONON_BRIDGE_MODULE")
            .unwrap_or_else(|| "localdictation.ui_bridge".into());
        let mut child = Command::new(python)
            .arg("-m")
            .arg(module)
            .arg("--serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Falco's Python runtime could not be started. Reinstall Falco.")?;
        let stdin = child.stdin.take().ok_or("Falco could not be reached.")?;
        let stdout = child.stdout.take().ok_or("Falco could not be reached.")?;
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            lines,
        })
    }

    fn ask(&mut self, request: &Value) -> Result<Value, String> {
        writeln!(self.stdin, "{request}").map_err(|_| "Falco stopped answering.")?;
        self.stdin.flush().map_err(|_| "Falco stopped answering.")?;
        let line = self
            .lines
            .recv_timeout(REPLY_WAIT)
            .map_err(|_| "Falco stopped answering.")?;
        serde_json::from_str(&line).map_err(|_| "Falco sent a reply this window can't read.".into())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Ask through the running process, starting one first if there is none. A
/// process that failed is dropped, so the next request gets a fresh one.
fn ask(process: &mut Option<Process>, request: &Value) -> Result<Value, String> {
    if process.is_none() {
        *process = Some(Process::start()?);
    }
    let result = process.as_mut().expect("started above").ask(request);
    if result.is_err() {
        *process = None;
    }
    result
}

fn run(queue: Receiver<Value>, open: Arc<AtomicBool>, updates: UnboundedSender<Update>) {
    let mut process = None;
    let mut rev = String::new();
    let mut unreachable = false;
    loop {
        // Only a poll is safe to repeat; an action may already have happened.
        let poll = json!({"action": "poll", "rev": rev});
        let answer = ask(&mut process, &poll).or_else(|_| ask(&mut process, &poll));
        let update = match answer {
            Ok(reply) if reply.get("same").is_some() => None,
            Ok(reply) if reply.get("rev").is_some() => {
                rev = reply["rev"].as_str().unwrap_or("").to_owned();
                unreachable = false;
                Some(match serde_json::from_value::<Snapshot>(reply) {
                    Ok(snapshot) => Update::Snapshot(Box::new(snapshot)),
                    Err(_) => Update::Unreachable(
                        "This window and the installed Falco don't match. Reinstall Falco.".into(),
                    ),
                })
            }
            failed if !unreachable => {
                unreachable = true;
                rev.clear();
                let reason = match failed {
                    Ok(reply) => reply["error"].as_str().unwrap_or("").to_owned(),
                    Err(reason) => reason,
                };
                Some(Update::Unreachable(reason))
            }
            _ => None,
        };
        if update.is_some_and(|update| updates.unbounded_send(update).is_err()) {
            return;
        }
        let pause = match open.load(Ordering::Relaxed) {
            _ if unreachable => CLOSED_POLL,
            true => OPEN_POLL,
            false => CLOSED_POLL,
        };
        match queue.recv_timeout(pause) {
            Ok(request) => {
                let result = ask(&mut process, &request);
                if updates
                    .unbounded_send(Update::Reply { request, result })
                    .is_err()
                {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
