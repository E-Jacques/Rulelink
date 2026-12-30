//! An editor, for the tests: starts `rulelink lsp` and exchanges messages with it.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Longest wait for a message, or for the process to end: the limit of the specification
/// for a server whose editor is gone.
const PATIENCE: Duration = Duration::from_secs(15);

/// A running `rulelink lsp`. Killed when dropped.
pub struct Server {
    process: Child,
    input: Option<ChildStdin>,
    /// Every message the server writes, or what it wrote that is not one.
    messages: Receiver<Result<Value, String>>,
}

impl Server {
    /// Starts the server. It must find its projects from what the editor says, so it runs
    /// from a directory that holds none. No credential of the machine reaches it.
    pub fn start(env: &[(&str, String)]) -> Self {
        let mut process = Command::new(rulelink_e2e::rulelink_bin())
            .arg("lsp")
            .current_dir(std::env::temp_dir())
            .env_remove("RULELINK_TOKEN")
            .env_remove("RULELINK_TOKEN_URL")
            .env_remove("RULELINK_SESSION_STORE")
            .envs(env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("the server starts");
        let output = process.stdout.take().expect("piped");
        let (sender, messages) = channel();
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            while let Some(message) = read_message(&mut output).transpose() {
                if sender.send(message).is_err() {
                    return;
                }
            }
        });
        Self {
            input: process.stdin.take(),
            process,
            messages,
        }
    }

    /// Starts the server and does the handshake for `folders`.
    pub fn ready(folders: &[&Path]) -> Self {
        let mut server = Self::start(&[]);
        server.handshake(folders, &Value::Null);
        server
    }

    /// `initialize`, its answer, then `initialized`. Returns the answer.
    pub fn handshake(&mut self, folders: &[&Path], process_id: &Value) -> Value {
        self.handshake_as(&json!({}), folders, process_id)
    }

    /// [`handshake`](Self::handshake) of an editor that has `capabilities`.
    pub fn handshake_as(
        &mut self,
        capabilities: &Value,
        folders: &[&Path],
        process_id: &Value,
    ) -> Value {
        let folders: Vec<_> = folders.iter().map(|path| folder(path)).collect();
        let answer = self.request(
            "initialize",
            &json!({ "processId": process_id, "capabilities": capabilities, "rootUri": null, "workspaceFolders": folders }),
        );
        self.notify("initialized", &json!({}));
        answer
    }

    /// Sends a request and returns the answer, which must be the next message.
    pub fn request(&mut self, method: &str, params: &Value) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": method, "method": method, "params": params }));
        let answer = self.next();
        assert_eq!(answer["id"], method, "{answer}");
        answer
    }

    pub fn notify(&mut self, method: &str, params: &Value) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// The next message of the server.
    pub fn next(&mut self) -> Value {
        self.messages
            .recv_timeout(PATIENCE)
            .expect("the server says something")
            .unwrap_or_else(|garbage| panic!("not a message: {garbage}"))
    }

    /// The parameters of the next notification, which must be `method`.
    pub fn next_notification(&mut self, method: &str) -> Value {
        let message = self.next();
        assert_eq!(message["method"], method, "{message}");
        message["params"].clone()
    }

    /// Closes the standard input of the server.
    pub fn hang_up(&mut self) {
        self.input = None;
    }

    /// Operating system identifier of the server.
    pub fn id(&self) -> u32 {
        self.process.id()
    }

    /// Kills the server, as when an editor crashes.
    pub fn kill(&mut self) {
        self.process.kill().expect("killed");
        self.process.wait().expect("ended");
    }

    /// Waits for the server to end by itself, checks it wrote nothing more than messages,
    /// and returns its exit code. The standard input stays as it is: open unless
    /// [`hang_up`](Self::hang_up) was called.
    pub fn exit_code(&mut self) -> Option<i32> {
        let deadline = Instant::now() + PATIENCE;
        let status = loop {
            if let Some(status) = self.process.try_wait().expect("a status") {
                break status;
            }
            assert!(Instant::now() < deadline, "the server is still running");
            std::thread::sleep(Duration::from_millis(20));
        };
        for message in &self.messages {
            message.unwrap_or_else(|garbage| panic!("not a message: {garbage}"));
        }
        status.code()
    }

    fn send(&mut self, message: &Value) {
        let body = message.to_string();
        let input = self.input.as_mut().expect("the input is open");
        write!(input, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("sent");
        input.flush().expect("sent");
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Already ended in most tests.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// A folder of the workspace, as an editor names it.
pub fn folder(path: &Path) -> Value {
    json!({ "uri": uri(path), "name": "project" })
}

/// The `file:` URI of an absolute path, on Unix and Windows.
pub fn uri(path: &Path) -> String {
    let path = path.display().to_string().replace('\\', "/");
    format!("file:///{}", path.trim_start_matches('/'))
}

/// The next message; `None` at the end of the output, `Err` for anything that is not one.
fn read_message(output: &mut impl BufRead) -> Result<Option<Value>, String> {
    let mut header = String::new();
    output.read_line(&mut header).map_err(|e| e.to_string())?;
    if header.is_empty() {
        return Ok(None);
    }
    let length = header
        .strip_prefix("Content-Length: ")
        .and_then(|length| length.trim_end().parse().ok())
        .ok_or_else(|| header.clone())?;
    let mut blank = String::new();
    output.read_line(&mut blank).map_err(|e| e.to_string())?;
    let mut body = vec![0; length];
    output.read_exact(&mut body).map_err(|e| e.to_string())?;
    let message = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    Ok(Some(message))
}
