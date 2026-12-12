//! A one-thread HTTP/1.1 stub on 127.0.0.1 for the transport tests: serves
//! canned raw responses, one per connection, and records what arrived.

use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread::JoinHandle;

/// One request as the stub saw it.
#[derive(Debug)]
pub(super) struct Seen {
    pub(super) method: String,
    pub(super) target: String,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: Vec<u8>,
}

impl Seen {
    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Serves `replies` (raw HTTP responses) to one connection each, in order,
/// and hands back what each request looked like.
pub(super) struct Stub {
    pub(super) url: String,
    server: JoinHandle<Vec<Seen>>,
}

impl Stub {
    pub(super) fn start(replies: Vec<String>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            replies
                .into_iter()
                .map(|reply| {
                    let (mut stream, _) = listener.accept().expect("accept");
                    let seen = read_request(&mut stream);
                    stream.write_all(reply.as_bytes()).expect("write reply");
                    seen
                })
                .collect()
        });
        Self { url, server }
    }

    pub(super) fn seen(self) -> Vec<Seen> {
        self.server.join().expect("stub thread")
    }
}

fn read_request(stream: &mut TcpStream) -> Seen {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap().to_string();
    let target = parts.next().unwrap().to_string();
    let mut headers = Vec::new();
    loop {
        line.clear();
        reader.read_line(&mut line).unwrap();
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        let (name, value) = trimmed.split_once(':').unwrap();
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }
    let seen = Seen {
        method,
        target,
        headers,
        body: Vec::new(),
    };
    assert_eq!(
        seen.header("transfer-encoding"),
        None,
        "stub reads Content-Length bodies only"
    );
    let length: usize = seen
        .header("content-length")
        .map_or(0, |v| v.parse().unwrap());
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    Seen { body, ..seen }
}

pub(super) fn reply(status: u16, headers: &[(&str, &str)], body: &str) -> String {
    let mut text = format!("HTTP/1.1 {status} Whatever\r\n");
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    text
}

pub(super) fn ok_json(body: &Value) -> String {
    reply(
        200,
        &[("Content-Type", "application/json")],
        &body.to_string(),
    )
}
