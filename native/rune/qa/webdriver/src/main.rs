//! One synthetic page, no public browser API. This is a separate QA executable.
#![forbid(unsafe_code)]
use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const PAGE: &str = "data:text/html,%3Ctitle%3EPeaks%20Rune%20QA%3C%2Ftitle%3E";
const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
const LIMIT: u64 = 65536;

fn request_port(input: &[u8]) -> Option<u16> {
    let message: Value = serde_json::from_slice(input).ok()?;
    let port = u16::try_from(message["port"].as_u64()?).ok()?;
    (port > 0 && message == json!({"id":1,"command":"check_local_page","port":port}))
        .then_some(port)
}

fn response(input: impl Read) -> Option<Value> {
    let mut reader = std::io::BufReader::new(input.take(LIMIT));
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        if std::io::BufRead::read_until(&mut reader, b'\n', &mut header).ok()? == 0
            || header.len() > 8192
        {
            return None;
        }
    }
    let bytes = header.as_slice();
    let (headers, _) = std::str::from_utf8(bytes).ok()?.split_once("\r\n\r\n")?;
    let mut lines = headers.lines();
    if !lines.next()?.starts_with("HTTP/1.1 200 ") {
        return None;
    }
    let mut length = None;
    for line in lines {
        let (key, value) = line.split_once(':')?;
        if key.eq_ignore_ascii_case("content-length") {
            if length.is_some() {
                return None;
            }
            length = Some(value.trim().parse::<usize>().ok()?);
        }
    }
    let length = length?;
    if length > LIMIT as usize - header.len() {
        return None;
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let mut doc: Value = serde_json::from_slice(&body).ok()?;
    doc.as_object_mut()?.remove("value")
}

enum Step<'a> {
    Start,
    Page(&'a str),
    Title(&'a str),
    End(&'a str),
}
fn step(port: u16, step: Step<'_>) -> Option<Value> {
    let (method, path, body) = match step {
        Step::Start => (
            "POST",
            "/session".to_owned(),
            json!({"capabilities":{"alwaysMatch":{
                "browserName":"chrome","goog:chromeOptions":{"binary":CHROME,
                "args":["--headless=new","--no-first-run","--disable-background-networking"]}
            }}})
            .to_string(),
        ),
        Step::Page(id) => (
            "POST",
            format!("/session/{id}/url"),
            json!({"url":PAGE}).to_string(),
        ),
        Step::Title(id) => ("GET", format!("/session/{id}/title"), String::new()),
        Step::End(id) => ("DELETE", format!("/session/{id}"), String::new()),
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut socket = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok()?;
    socket
        .set_read_timeout(Some(Duration::from_secs(15)))
        .ok()?;
    socket
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    write!(socket,"{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).ok()?;
    response(socket)
}

fn check(port: u16) -> bool {
    let Some(start) = step(port, Step::Start) else {
        return false;
    };
    let Some(id) = start["sessionId"].as_str() else {
        return false;
    };
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    let ok = start["capabilities"]["browserVersion"] == "159.0.8154.112"
        && step(port, Step::Page(id)) == Some(Value::Null)
        && step(port, Step::Title(id)) == Some(json!("Peaks Rune QA"));
    // End even if the version or the local page did not match.
    step(port, Step::End(id)) == Some(Value::Null) && ok
}

fn main() {
    let mut input = Vec::new();
    let ok = std::env::args_os().len() == 1
        && io::stdin().take(257).read_to_end(&mut input).is_ok()
        && input.len() <= 256
        && request_port(&input).is_some_and(check);
    println!("{}", json!({"id":1,"result":{"passed":ok}}));
    if !ok {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_fixed_check() {
        let mut v = json!({"id":1,"command":"check_local_page","port":5089});
        assert_eq!(request_port(v.to_string().as_bytes()), Some(5089));
        for n in [0, -1, 65536] {
            v["port"] = json!(n);
            assert_eq!(request_port(v.to_string().as_bytes()), None);
        }
        v["port"] = json!(5089);
        v["url"] = json!("https://example.invalid");
        assert_eq!(request_port(v.to_string().as_bytes()), None);
    }
    #[test]
    fn bounded_success_only() {
        let ok = "HTTP/1.1 200 OK\r\nContent-Length: 14\r\n\r\n{\"value\":null}";
        assert_eq!(response(ok.as_bytes()), Some(Value::Null));
        assert!(response(ok.replace("200", "302").as_bytes()).is_none());
        assert!(response(ok.replace("14", "12").as_bytes()).is_none());
        assert!(response(&vec![0; 65537][..]).is_none());
    }
}
