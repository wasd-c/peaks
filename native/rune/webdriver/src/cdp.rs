//! Narrow Chrome DevTools Protocol client over loopback WebSocket.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::ws::{WebSocket, WsError, WsRead};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CdpError {
    Closed,
    Io,
    Protocol,
    Timeout,
    CommandFailed,
}

pub struct Cdp {
    ws: WebSocket,
    next_id: u64,
    events: VecDeque<Value>,
}

impl Cdp {
    pub fn connect(port: u16, path: &str, timeout: Duration) -> Result<Self, CdpError> {
        let ws = WebSocket::connect(port, path, timeout).map_err(map_ws)?;
        Ok(Self {
            ws,
            next_id: 1,
            events: VecDeque::new(),
        })
    }

    pub fn call(
        &mut self,
        method: &str,
        session: Option<&str>,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, CdpError> {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).ok_or(CdpError::Protocol)?;
        let mut message = Map::new();
        message.insert("id".to_owned(), json!(id));
        message.insert("method".to_owned(), json!(method));
        if !params.is_null() {
            message.insert("params".to_owned(), params);
        }
        if let Some(session_id) = session {
            message.insert("sessionId".to_owned(), json!(session_id));
        }
        let encoded = Value::Object(message).to_string();
        self.ws.send_text(&encoded).map_err(map_ws)?;
        let deadline = Instant::now() + timeout;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(CdpError::Timeout);
            }
            let slice = (deadline - now).min(Duration::from_millis(50));
            match self.ws.poll(slice).map_err(map_ws)? {
                WsRead::Timeout => {}
                WsRead::Closed => return Err(CdpError::Closed),
                WsRead::Text(text) => {
                    let message: Value =
                        serde_json::from_str(&text).map_err(|_| CdpError::Protocol)?;
                    let Some(object) = message.as_object() else {
                        return Err(CdpError::Protocol);
                    };
                    if let Some(response_id) = object.get("id").and_then(Value::as_u64) {
                        // A timed-out call may complete after the next request.
                        // There is only one in-flight request and IDs never wrap.
                        if response_id > 0 && response_id < id {
                            continue;
                        }
                        if response_id != id {
                            return Err(CdpError::Protocol);
                        }
                        if object.get("error").is_some() {
                            return Err(CdpError::CommandFailed);
                        }
                        return Ok(object.get("result").cloned().unwrap_or(Value::Null));
                    }
                    if object.get("method").and_then(Value::as_str).is_some() {
                        self.events.push_back(message);
                    } else {
                        return Err(CdpError::Protocol);
                    }
                }
            }
        }
    }

    /// Read at most one incoming WebSocket message while waiting up to `wait`.
    pub fn pump(&mut self, wait: Duration) -> Result<bool, CdpError> {
        match self.ws.poll(wait).map_err(map_ws)? {
            WsRead::Timeout => Ok(false),
            WsRead::Closed => Err(CdpError::Closed),
            WsRead::Text(text) => {
                let message: Value = serde_json::from_str(&text).map_err(|_| CdpError::Protocol)?;
                let Some(object) = message.as_object() else {
                    return Err(CdpError::Protocol);
                };
                if object.get("method").and_then(Value::as_str).is_some() {
                    self.events.push_back(message);
                    Ok(true)
                } else if object.get("id").and_then(Value::as_u64)
                    .is_some_and(|id| id > 0 && id < self.next_id)
                {
                    Ok(false)
                } else {
                    Err(CdpError::Protocol)
                }
            }
        }
    }

    pub fn take_event(&mut self) -> Option<Value> {
        self.events.pop_front()
    }

    #[cfg(test)]
    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    pub fn shutdown(&mut self) {
        self.ws.shutdown();
    }
}

fn map_ws(error: WsError) -> CdpError {
    match error {
        WsError::Protocol => CdpError::Protocol,
        WsError::Io => CdpError::Io,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ws::accept_key;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
    use std::thread;

    fn read_http_request(stream: &mut TcpStream) -> String {
        let mut reader = BufReader::new(stream);
        let mut text = String::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).expect("read line") == 0 {
                break;
            }
            text.push_str(&line);
            if line == "\r\n" {
                break;
            }
        }
        text
    }

    fn send_server_frame(stream: &mut TcpStream, payload: &str) {
        let bytes = payload.as_bytes();
        let mut frame = vec![0x81];
        if bytes.len() < 126 {
            frame.push(bytes.len() as u8);
        } else {
            frame.push(126);
            frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        }
        frame.extend_from_slice(bytes);
        stream.write_all(&frame).expect("write frame");
        stream.flush().expect("flush frame");
    }

    fn read_client_frame(stream: &mut TcpStream) -> String {
        let mut header = [0u8; 2];
        stream.read_exact(&mut header).expect("frame header");
        assert_eq!(header[0], 0x81, "masked client text frame");
        assert_ne!(header[1] & 0x80, 0, "client frames must be masked");
        let length = match header[1] & 0x7f {
            126 => {
                let mut ext = [0u8; 2];
                stream.read_exact(&mut ext).expect("extended length");
                u16::from_be_bytes(ext) as usize
            }
            127 => {
                let mut ext = [0u8; 8];
                stream.read_exact(&mut ext).expect("extended length");
                u64::from_be_bytes(ext) as usize
            }
            value => usize::from(value),
        };
        let mut mask = [0u8; 4];
        stream.read_exact(&mut mask).expect("mask");
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).expect("payload");
        for (index, byte) in body.iter_mut().enumerate() {
            *byte ^= mask[index % 4];
        }
        String::from_utf8(body).expect("utf8 frame")
    }

    #[test]
    fn queued_event_is_preserved_for_the_caller() {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let request = read_http_request(&mut stream);
            let key = request
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("sec-websocket-key")
                        .then(|| value.trim().to_owned())
                })
                .expect("key");
            let response = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                accept_key(&key)
            );
            stream.write_all(response.as_bytes()).expect("write handshake");
            stream.flush().expect("flush handshake");
            let request = read_client_frame(&mut stream);
            assert!(request.contains("Target.getTargets"));
            // Do not reply until the caller times out and sends the next request.
            let second = read_client_frame(&mut stream);
            assert!(second.contains("Target.getTargets"));
            send_server_frame(&mut stream, r#"{"id":1,"result":{"late":true}}"#);
            send_server_frame(
                &mut stream,
                r#"{"method":"Target.targetDestroyed","params":{"targetId":"t"}}"#,
            );
            send_server_frame(&mut stream, r#"{"id":2,"result":{"targetInfos":[]}}"#);
            // Keep the socket open until the client reads the queued event.
            let mut byte = [0u8; 1];
            let _ = stream.read(&mut byte);
        });
        let mut cdp = Cdp::connect(port, "/devtools/browser/test", Duration::from_secs(2))
            .expect("connect");
        assert_eq!(
            cdp.call("Target.getTargets", None, json!({}), Duration::from_millis(50)),
            Err(CdpError::Timeout)
        );
        let result = cdp
            .call("Target.getTargets", None, json!({}), Duration::from_secs(2))
            .expect("call");
        assert_eq!(result, json!({"targetInfos": []}));
        assert!(cdp.has_events());
        let event = cdp.take_event().expect("event");
        assert_eq!(event["method"], "Target.targetDestroyed");
        assert!(cdp.take_event().is_none());
        drop(cdp);
        server.join().expect("server");
    }
}
