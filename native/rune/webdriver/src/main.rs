//! Minimal stdio helper for one temporary browser session.
//!
//! Python owns Riot authentication logic. This executable only launches the
//! chosen installed Edge/Chrome, drives a narrow CDP surface (no page script
//! evaluation), and cleans up its browser tree.

#![forbid(unsafe_code)]

mod browser;
mod cdp;
mod session;
mod ws;

use std::io::{self, BufRead, BufReader, Read, Write};

use serde_json::{Value, json};

use crate::session::Session;

const MAX_LINE_BYTES: usize = 2 * 1024 * 1024;

fn write_message(output: &mut impl Write, message: &Value) -> bool {
    serde_json::to_writer(&mut *output, message).is_ok()
        && output.write_all(b"\n").is_ok()
        && output.flush().is_ok()
}

fn error_response(id: Option<u64>, code: &str) -> Value {
    json!({"id": id, "ok": false, "error": code})
}

fn main() {
    let stdin = io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let stdout = io::stdout();
    let mut output = stdout.lock();
    let mut session = Session::new();
    loop {
        let mut line = Vec::new();
        let read = {
            let mut limited = (&mut reader).take((MAX_LINE_BYTES + 1) as u64);
            limited.read_until(b'\n', &mut line)
        };
        match read {
            Ok(0) => break,
            Ok(_) if line.len() > MAX_LINE_BYTES => {
                let _ = write_message(&mut output, &error_response(None, "invalid_request"));
                break;
            }
            Ok(_) => {}
            Err(_) => break,
        }
        if line.iter().all(|byte| byte.is_ascii_whitespace()) {
            let _ = write_message(&mut output, &error_response(None, "invalid_request"));
            continue;
        }
        let request: Value = match serde_json::from_slice(&line) {
            Ok(value) => value,
            Err(_) => {
                if !write_message(&mut output, &error_response(None, "invalid_request")) {
                    break;
                }
                continue;
            }
        };
        let Some(object) = request.as_object() else {
            if !write_message(&mut output, &error_response(None, "invalid_request")) {
                break;
            }
            continue;
        };
        let id = match object.get("id").and_then(Value::as_u64) {
            Some(id) => id,
            None => {
                if !write_message(&mut output, &error_response(None, "invalid_request")) {
                    break;
                }
                continue;
            }
        };
        let command = object.get("command").and_then(Value::as_str);
        let params = object.get("params").unwrap_or(&Value::Null);
        let params_valid = params.is_null() || params.is_object();
        let response = if !params_valid {
            error_response(Some(id), "invalid_request")
        } else {
            match command {
                Some(command) => match session.handle(command, params) {
                    Ok(result) => json!({"id": id, "ok": true, "result": result}),
                    Err(error) => error_response(Some(id), error.code()),
                },
                None => error_response(Some(id), "invalid_request"),
            }
        };
        if !write_message(&mut output, &response) {
            break;
        }
        if command == Some("close") {
            break;
        }
    }
}
