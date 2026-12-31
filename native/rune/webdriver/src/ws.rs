//! Minimal RFC 6455 client WebSocket used only for loopback Chrome DevTools.
//! Pure Rust, no TLS, no external crates, no unsafe code.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_MESSAGE: usize = 8 * 1024 * 1024;
const MAX_HANDSHAKE: usize = 16 * 1024;
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsError {
    Io,
    Protocol,
}

#[derive(Debug, PartialEq, Eq)]
pub enum WsRead {
    Text(String),
    Closed,
    Timeout,
}

struct Entropy(u64);

impl Entropy {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        let mut seed = nanos ^ (u64::from(std::process::id()) << 32) ^ 0xd1b5_4a32_d192_ed03;
        if seed == 0 {
            seed = 0xa076_1d64_78bd_642f;
        }
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn bytes(&mut self, out: &mut [u8]) {
        for chunk in out.chunks_mut(8) {
            let value = self.next().to_le_bytes();
            chunk.copy_from_slice(&value[..chunk.len()]);
        }
    }
}

pub struct WebSocket {
    stream: TcpStream,
    buffer: Vec<u8>,
    fragments: Vec<u8>,
    entropy: Entropy,
    closed: bool,
}

impl WebSocket {
    pub fn connect(port: u16, path: &str, timeout: Duration) -> Result<Self, WsError> {
        if port == 0
            || path.len() > 512
            || !path.starts_with('/')
            || !path.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(WsError::Protocol);
        }
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|_| WsError::Io)?;
        let _ = stream.set_nodelay(true);
        stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .map_err(|_| WsError::Io)?;
        stream
            .set_read_timeout(Some(timeout))
            .map_err(|_| WsError::Io)?;

        let mut entropy = Entropy::new();
        let mut key_bytes = [0u8; 16];
        entropy.bytes(&mut key_bytes);
        let key = base64(&key_bytes);
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream
            .write_all(request.as_bytes())
            .map_err(|_| WsError::Io)?;
        stream.flush().map_err(|_| WsError::Io)?;

        let deadline = Instant::now() + timeout;
        let mut received = Vec::new();
        let header_end = loop {
            if let Some(index) = find_header_end(&received) {
                break index;
            }
            if received.len() > MAX_HANDSHAKE {
                return Err(WsError::Protocol);
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(WsError::Io);
            }
            stream
                .set_read_timeout(Some((deadline - now).min(Duration::from_millis(500))))
                .map_err(|_| WsError::Io)?;
            let mut chunk = [0u8; 1024];
            match stream.read(&mut chunk) {
                Ok(0) => return Err(WsError::Io),
                Ok(count) => received.extend_from_slice(&chunk[..count]),
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) => {}
                Err(_) => return Err(WsError::Io),
            }
        };
        let header_text =
            std::str::from_utf8(&received[..header_end]).map_err(|_| WsError::Protocol)?;
        let mut lines = header_text.split("\r\n");
        let status = lines.next().ok_or(WsError::Protocol)?;
        if !status.starts_with("HTTP/1.1 101") {
            return Err(WsError::Protocol);
        }
        let mut accept = None;
        for line in lines {
            let Some((name, value)) = line.split_once(':') else {
                return Err(WsError::Protocol);
            };
            if name.trim().eq_ignore_ascii_case("sec-websocket-accept") {
                if accept.is_some() {
                    return Err(WsError::Protocol);
                }
                accept = Some(value.trim().to_owned());
            }
        }
        if accept.as_deref() != Some(accept_key(&key).as_str()) {
            return Err(WsError::Protocol);
        }
        let buffer = received[header_end + 4..].to_vec();
        if buffer.len() > MAX_MESSAGE {
            return Err(WsError::Protocol);
        }
        Ok(Self {
            stream,
            buffer,
            fragments: Vec::new(),
            entropy,
            closed: false,
        })
    }

    pub fn send_text(&mut self, text: &str) -> Result<(), WsError> {
        if self.closed || text.len() > MAX_MESSAGE {
            return Err(WsError::Protocol);
        }
        self.send_frame(0x1, text.as_bytes())
    }

    fn send_control(&mut self, opcode: u8, payload: &[u8]) -> Result<(), WsError> {
        if payload.len() > 125 {
            return Err(WsError::Protocol);
        }
        self.send_frame(opcode, payload)
    }

    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), WsError> {
        if payload.len() > MAX_MESSAGE {
            return Err(WsError::Protocol);
        }
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x80 | (opcode & 0x0f));
        let length = payload.len();
        if length < 126 {
            frame.push(0x80 | length as u8);
        } else if length <= usize::from(u16::MAX) {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(length as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(length as u64).to_be_bytes());
        }
        let mut mask = [0u8; 4];
        self.entropy.bytes(&mut mask);
        frame.extend_from_slice(&mask);
        frame.extend(
            payload
                .iter()
                .enumerate()
                .map(|(index, byte)| byte ^ mask[index % 4]),
        );
        self.stream
            .write_all(&frame)
            .and_then(|()| self.stream.flush())
            .map_err(|_| WsError::Io)
    }

    pub fn poll(&mut self, wait: Duration) -> Result<WsRead, WsError> {
        if self.closed {
            return Ok(WsRead::Closed);
        }
        let deadline = Instant::now() + wait;
        loop {
            match self.take_frame()? {
                Some(frame) => {
                    if let Some(message) = self.handle_frame(frame)? {
                        return Ok(message);
                    }
                    continue;
                }
                None => {}
            }
            if Instant::now() >= deadline {
                return Ok(WsRead::Timeout);
            }
            let now = Instant::now();
            let slice = (deadline - now).min(Duration::from_millis(50));
            if let Err(error) = self.stream.set_read_timeout(Some(slice.max(Duration::from_millis(1))))
            {
                let _ = error;
                return Err(WsError::Io);
            }
            let mut chunk = [0u8; 4096];
            match self.stream.read(&mut chunk) {
                Ok(0) => {
                    self.closed = true;
                    return Ok(WsRead::Closed);
                }
                Ok(count) => {
                    if self.buffer.len() + count > MAX_MESSAGE + 14 {
                        return Err(WsError::Protocol);
                    }
                    self.buffer.extend_from_slice(&chunk[..count]);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) => {}
                Err(_) => return Err(WsError::Io),
            }
        }
    }

    fn take_frame(&mut self) -> Result<Option<Frame>, WsError> {
        if self.buffer.len() < 2 {
            return Ok(None);
        }
        let first = self.buffer[0];
        let second = self.buffer[1];
        if first & 0x70 != 0 {
            return Err(WsError::Protocol);
        }
        let fin = first & 0x80 != 0;
        let opcode = first & 0x0f;
        // A server MUST NOT mask frames sent to a client.
        if second & 0x80 != 0 {
            return Err(WsError::Protocol);
        }
        let mut offset = 2usize;
        let length = match second & 0x7f {
            126 => {
                if self.buffer.len() < 4 {
                    return Ok(None);
                }
                let value = u16::from_be_bytes([self.buffer[2], self.buffer[3]]) as usize;
                offset = 4;
                value
            }
            127 => {
                if self.buffer.len() < 10 {
                    return Ok(None);
                }
                let mut raw = [0u8; 8];
                raw.copy_from_slice(&self.buffer[2..10]);
                let value = u64::from_be_bytes(raw);
                if value > MAX_MESSAGE as u64 {
                    return Err(WsError::Protocol);
                }
                offset = 10;
                value as usize
            }
            value => usize::from(value),
        };
        if length > MAX_MESSAGE {
            return Err(WsError::Protocol);
        }
        if self.buffer.len() < offset + length {
            return Ok(None);
        }
        let payload = self.buffer[offset..offset + length].to_vec();
        self.buffer.drain(..offset + length);
        Ok(Some(Frame {
            fin,
            opcode,
            payload,
        }))
    }

    fn handle_frame(&mut self, frame: Frame) -> Result<Option<WsRead>, WsError> {
        match frame.opcode {
            0x8 => {
                let _ = self.send_control(0x8, &[]);
                self.closed = true;
                Ok(Some(WsRead::Closed))
            }
            0x9 => {
                if !frame.fin || frame.payload.len() > 125 {
                    return Err(WsError::Protocol);
                }
                self.send_control(0xA, &frame.payload)?;
                Ok(None)
            }
            0xA => {
                if !frame.fin || frame.payload.len() > 125 {
                    return Err(WsError::Protocol);
                }
                Ok(None)
            }
            0x1 => {
                if frame.payload.len() + self.fragments.len() > MAX_MESSAGE {
                    return Err(WsError::Protocol);
                }
                if frame.fin {
                    let message = if self.fragments.is_empty() {
                        frame.payload
                    } else {
                        let mut combined = std::mem::take(&mut self.fragments);
                        combined.extend_from_slice(&frame.payload);
                        combined
                    };
                    let text = String::from_utf8(message).map_err(|_| WsError::Protocol)?;
                    Ok(Some(WsRead::Text(text)))
                } else {
                    if !self.fragments.is_empty() {
                        return Err(WsError::Protocol);
                    }
                    self.fragments = frame.payload;
                    Ok(None)
                }
            }
            0x0 => {
                if self.fragments.is_empty() {
                    return Err(WsError::Protocol);
                }
                if self.fragments.len() + frame.payload.len() > MAX_MESSAGE {
                    return Err(WsError::Protocol);
                }
                self.fragments.extend_from_slice(&frame.payload);
                if frame.fin {
                    let message = std::mem::take(&mut self.fragments);
                    let text = String::from_utf8(message).map_err(|_| WsError::Protocol)?;
                    Ok(Some(WsRead::Text(text)))
                } else {
                    Ok(None)
                }
            }
            _ => Err(WsError::Protocol),
        }
    }

    pub fn shutdown(&mut self) {
        if !self.closed {
            let _ = self.send_control(0x8, &[]);
            self.closed = true;
        }
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

impl Drop for WebSocket {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.send_control(0x8, &[]);
        }
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

struct Frame {
    fin: bool,
    opcode: u8,
    payload: Vec<u8>,
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
}

pub fn accept_key(key: &str) -> String {
    let mut input = Vec::with_capacity(key.len() + WS_GUID.len());
    input.extend_from_slice(key.as_bytes());
    input.extend_from_slice(WS_GUID.as_bytes());
    base64(&sha1(&input))
}

pub fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(ALPHABET[(b0 >> 2) as usize] as char);
        out.push(ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn sha1(input: &[u8]) -> [u8; 20] {
    let mut state = [
        0x6745_2301u32,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    let bit_length = (input.len() as u64).wrapping_mul(8);
    let mut message = input.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());
    for block in message.chunks_exact(64) {
        let mut words = [0u32; 80];
        for (index, word) in words.iter_mut().take(16).enumerate() {
            let offset = index * 4;
            *word = u32::from_be_bytes([
                block[offset],
                block[offset + 1],
                block[offset + 2],
                block[offset + 3],
            ]);
        }
        for index in 16..80 {
            words[index] = (words[index - 3]
                ^ words[index - 8]
                ^ words[index - 14]
                ^ words[index - 16])
                .rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (index, &word) in words.iter().enumerate() {
            let (f, k) = match index {
                0..=19 => ((b & c) | ((!b) & d), 0x5a82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
    }
    let mut digest = [0u8; 20];
    for (index, word) in state.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn sha1_known_vectors() {
        let hex = |bytes: [u8; 20]| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        assert_eq!(hex(sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            hex(sha1(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    #[test]
    fn base64_known_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn websocket_accept_key_rfc_example() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn partial_frame_is_buffered_across_timeouts() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                if stream.read(&mut byte).expect("read request") == 0 {
                    return;
                }
                request.push(byte[0]);
            }
            let text = String::from_utf8(request).expect("utf8");
            let key = text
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
            // Unmasked text frame split into two writes with a delay between.
            let payload = br#"{"id":1,"ok":true,"result":{}}"#;
            let mut frame = vec![0x81, payload.len() as u8];
            frame.extend_from_slice(payload);
            let split = 5;
            stream.write_all(&frame[..split]).expect("write prefix");
            thread::sleep(Duration::from_millis(120));
            stream.write_all(&frame[split..]).expect("write suffix");
            thread::sleep(Duration::from_millis(50));
        });
        let mut client = WebSocket::connect(port, "/devtools/browser/test", Duration::from_secs(2))
            .expect("connect");
        let mut assembled = String::new();
        for _ in 0..40 {
            match client.poll(Duration::from_millis(25)).expect("poll") {
                WsRead::Timeout => continue,
                WsRead::Text(text) => {
                    assembled = text;
                    break;
                }
                WsRead::Closed => break,
            }
        }
        assert_eq!(assembled, r#"{"id":1,"ok":true,"result":{}}"#);
        server.join().expect("server");
    }
}
