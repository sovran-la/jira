//! A one-request HTTP stub on 127.0.0.1: records the request line and the
//! `Authorization` header and answers with a fixed JSON body. Accepting is
//! bounded by a deadline, so a server that never calls fails the test
//! instead of leaving a thread blocked forever.

use super::DEADLINE;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// What the stub was sent.
#[derive(Debug)]
pub struct Seen {
    pub request_line: String,
    pub authorization: Option<String>,
}

/// Listening; `url` is `http://127.0.0.1:<port>`.
pub struct Stub {
    pub url: String,
    seen: Receiver<Seen>,
}

impl Stub {
    /// Answer one request with `status` and `body`.
    pub fn once(status: &str, body: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
        listener.set_nonblocking(true).expect("nonblocking");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let status = status.to_string();
        let (sender, seen) = mpsc::channel();
        std::thread::spawn(move || {
            let end = Instant::now() + DEADLINE;
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
                    Err(_) => return,
                }
            };
            stream.set_nonblocking(false).expect("blocking");
            stream.set_read_timeout(Some(DEADLINE)).expect("timeout");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut request_line = String::new();
            let _ = reader.read_line(&mut request_line);
            let (mut authorization, mut length) = (None, 0usize);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap_or((&line, ""));
                match name.trim().to_ascii_lowercase().as_str() {
                    "authorization" => authorization = Some(value.trim().to_string()),
                    "content-length" => length = value.trim().parse().unwrap_or(0),
                    _ => {}
                }
            }
            let _ = reader
                .by_ref()
                .take(length as u64)
                .read_to_end(&mut Vec::new());
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sender.send(Seen {
                request_line: request_line.trim().to_string(),
                authorization,
            });
        });
        Self { url, seen }
    }

    /// The request, within [`DEADLINE`].
    pub fn seen(&self) -> Seen {
        self.seen
            .recv_timeout(DEADLINE)
            .expect("the stub got no request within the deadline")
    }
}
