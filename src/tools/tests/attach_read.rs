//! `jira_attach`'s reading of the file to upload: the read is bounded, so a
//! file that grows past the limit after its size was checked is refused
//! rather than sent cut short.

use crate::tools::Failure;
use crate::tools::attach::{MAX_UPLOAD, read_capped};
use std::io::{self, Read};
use std::path::Path;

const AT: &str = "/Users/ada/report.pdf";

fn refusal(result: Result<Vec<u8>, Failure>) -> String {
    match result {
        Err(Failure::Message(message)) => message,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// A reader that fails on its first read.
struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("disk on fire"))
    }
}

#[test]
fn test_a_file_of_exactly_the_limit_is_read_whole() {
    let bytes = read_capped(io::repeat(7).take(MAX_UPLOAD), MAX_UPLOAD, Path::new(AT)).unwrap();
    assert_eq!(bytes.len() as u64, MAX_UPLOAD);
    assert!(bytes.iter().all(|&b| b == 7));
}

#[test]
fn test_a_file_one_byte_past_the_limit_is_refused_as_having_grown() {
    let message = refusal(read_capped(
        io::repeat(7).take(MAX_UPLOAD + 1),
        MAX_UPLOAD,
        Path::new(AT),
    ));
    assert_eq!(
        message,
        "/Users/ada/report.pdf grew past 25.0 MB while it was being read, the most \
         sovran_jira attaches. Nothing was uploaded."
    );
}

#[test]
fn test_an_endless_file_is_refused_without_reading_it_all() {
    let message = refusal(read_capped(io::repeat(0), 10, Path::new(AT)));
    assert!(message.contains("grew past"), "{message}");
}

#[test]
fn test_small_and_empty_files_come_back_exactly() {
    let bytes = read_capped(&b"hello"[..], 5, Path::new(AT)).unwrap();
    assert_eq!(bytes, b"hello");
    let bytes = read_capped(&b""[..], 5, Path::new(AT)).unwrap();
    assert_eq!(bytes, b"");
    let message = refusal(read_capped(&b"hello!"[..], 5, Path::new(AT)));
    assert!(message.contains("grew past"), "{message}");
}

#[test]
fn test_a_read_error_names_the_file() {
    let message = refusal(read_capped(Broken, 5, Path::new(AT)));
    assert_eq!(message, "Can't read /Users/ada/report.pdf: disk on fire");
}
