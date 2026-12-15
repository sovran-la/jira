//! An HTTP stub on 127.0.0.1 for a few requests: records each request line
//! and `Authorization` header and answers with the next fixed JSON body, one
//! connection per request (it says `Connection: close`). Accepting is
//! bounded by a deadline, so a server that never calls fails the test
//! instead of leaving a thread blocked forever.

use super::DEADLINE;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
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
    /// Answer one request per `(status, body)`, in order.
    pub fn replies(replies: &[(&'static str, &'static str)]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
        listener.set_nonblocking(true).expect("nonblocking");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let replies = replies.to_vec();
        let (sender, seen) = mpsc::channel();
        std::thread::spawn(move || {
            let end = Instant::now() + DEADLINE;
            for (status, body) in replies {
                let stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(_) if Instant::now() < end => {
                            std::thread::sleep(Duration::from_millis(10))
                        }
                        Err(_) => return,
                    }
                };
                if sender.send(answer(stream, status, body)).is_err() {
                    return;
                }
            }
        });
        Self { url, seen }
    }

    /// A request already received, without waiting.
    pub fn try_seen(&self) -> Option<Seen> {
        self.seen.try_recv().ok()
    }

    /// The next request, within [`DEADLINE`].
    pub fn seen(&self) -> Seen {
        self.seen
            .recv_timeout(DEADLINE)
            .expect("the stub got no request within the deadline")
    }
}

/// Read one request from `stream` and answer it with `status` and `body`.
fn answer(mut stream: TcpStream, status: &str, body: &str) -> Seen {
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
    Seen {
        request_line: request_line.trim().to_string(),
        authorization,
    }
}
