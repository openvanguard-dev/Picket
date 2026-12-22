//! Test harness: runs the real `picket` binary against a temp `PICKET_HOME`.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;

pub const BIN: &str = env!("CARGO_BIN_EXE_picket");
pub const T: Duration = Duration::from_secs(10);

/// Loads a Claude 2.1.328 fixture.
pub fn fixture(name: &str) -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/claude/2.1.328")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()
}

/// Loads a Claude 2.1.353 fixture (subagent events).
pub fn fixture_353(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(fixtures_353().join(name)).unwrap()).unwrap()
}

/// The Claude 2.1.353 fixture directory (also holds recorded transcripts).
pub fn fixtures_353() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/claude/2.1.353")
}

/// An isolated Picket home with a short socket path (macOS caps it at 104 bytes).
pub struct Env {
    pub dir: tempfile::TempDir,
    pub home: PathBuf,
    pub sock: PathBuf,
}

impl Env {
    pub fn new() -> Env {
        let dir = tempfile::Builder::new()
            .prefix("pk")
            .tempdir_in("/tmp")
            .unwrap();
        let home = dir.path().join("h");
        let sock = home.join("picket.sock");
        Env { dir, home, sock }
    }

    /// `picket <args> --socket <sock>` with a clean environment.
    pub fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.args(args)
            .arg("--socket")
            .arg(&self.sock)
            .env("PICKET_HOME", &self.home)
            .env_remove("PICKET_SOCKET")
            .env_remove("PICKET_LOG")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        c
    }

    pub fn daemon(&self) -> Daemon {
        let child = self.cmd(&["daemon"]).stderr(Stdio::null()).spawn().unwrap();
        let start = Instant::now();
        while std::os::unix::net::UnixStream::connect(&self.sock).is_err() {
            assert!(start.elapsed() < T, "daemon did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        Daemon { child }
    }

    /// `ctl watch` (optionally `--as-ui`), returned once the snapshot arrived.
    pub fn watch(&self, as_ui: bool) -> Watch {
        let mut args = vec!["ctl", "watch"];
        if as_ui {
            args.push("--as-ui");
        }
        let mut child = self.cmd(&args).spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let v: Value = serde_json::from_str(&line).expect("watch prints JSON lines");
                if tx.send(v).is_err() {
                    break;
                }
            }
        });
        let mut w = Watch { child, rx };
        w.expect("snapshot", |m| m["type"] == "snapshot");
        w
    }

    /// Starts `picket hook claude <event>` with `payload` on stdin.
    pub fn hook(&self, event: &str, payload: &Value) -> Hook {
        let mut child = self
            .cmd(&["hook", "claude", event])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(payload.to_string().as_bytes()).unwrap();
        drop(stdin);
        Hook { child }
    }

    pub fn answer(&self, id: &str, flags: &[&str]) -> Output {
        let mut args = vec!["ctl", "answer", id];
        args.extend_from_slice(flags);
        self.cmd(&args).output().unwrap()
    }

    pub fn list(&self) -> Value {
        let out = self.cmd(&["ctl", "list", "--json"]).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

pub struct Daemon {
    pub child: Child,
}

impl Daemon {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Watch {
    pub child: Child,
    rx: mpsc::Receiver<Value>,
}

impl Watch {
    /// Next message matching `pred` (others are skipped).
    pub fn expect(&mut self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + T;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(v) if pred(&v) => return v,
                Ok(_) => {}
                Err(_) => panic!("watch: timed out waiting for {what}"),
            }
        }
    }

    /// The next `request-added`'s request.
    pub fn request_added(&mut self) -> Value {
        self.expect("request-added", |m| m["type"] == "request-added")["request"].clone()
    }

    /// The `request-resolved` for `id`.
    pub fn resolved(&mut self, id: &str) -> Value {
        self.expect("request-resolved", |m| {
            m["type"] == "request-resolved" && m["requestId"] == id
        })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Hook {
    pub child: Child,
}

impl Hook {
    /// Waits for exit (bounded); returns (exit code, stdout).
    pub fn finish(mut self) -> (i32, String) {
        let start = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                let mut out = String::new();
                self.child
                    .stdout
                    .take()
                    .unwrap()
                    .read_to_string(&mut out)
                    .unwrap();
                return (status.code().unwrap_or(-1), out);
            }
            assert!(start.elapsed() < T, "hook did not exit");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn is_running(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }
}

/// Parses hook stdout as JSON.
pub fn json(out: &str) -> Value {
    serde_json::from_str(out.trim()).unwrap_or_else(|e| panic!("hook stdout {out:?}: {e}"))
}

/// Returns `payload` with some top-level fields replaced.
pub fn with(mut payload: Value, fields: &[(&str, Value)]) -> Value {
    for (k, v) in fields {
        payload[*k] = v.clone();
    }
    payload
}
