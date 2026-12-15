use super::*;

fn part(name: &str, bytes: &[u8]) -> FilePart {
    FilePart {
        file_name: name.into(),
        bytes: bytes.to_vec(),
    }
}

#[test]
fn test_one_part_named_file_with_the_bytes_untouched() {
    let bytes = b"\x00\x01binary\r\n--not-a-boundary\xff";
    let (content_type, body) = encode(&part("report.pdf", bytes));
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .expect("multipart content type");
    let mut expected = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; \
         filename=\"report.pdf\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    expected.extend_from_slice(bytes);
    expected.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    assert_eq!(body, expected);
}

#[test]
fn test_an_empty_file_is_still_one_part() {
    let (content_type, body) = encode(&part("empty.txt", b""));
    let boundary = content_type.rsplit('=').next().unwrap();
    let text = String::from_utf8(body).unwrap();
    assert!(
        text.ends_with(&format!("\r\n\r\n\r\n--{boundary}--\r\n")),
        "{text:?}"
    );
}

#[test]
fn test_quotes_and_line_breaks_in_the_name_cannot_break_the_header() {
    let (_, body) = encode(&part("a\"b\r\nX-Evil: 1.txt", b"x"));
    let text = String::from_utf8(body).unwrap();
    assert!(
        text.contains("filename=\"a%22b%0D%0AX-Evil: 1.txt\"\r\n"),
        "{text:?}"
    );
    assert_eq!(text.matches("\r\n").count(), 6, "{text:?}");
}

#[test]
fn test_non_ascii_names_are_sent_as_utf8() {
    let (_, body) = encode(&part("résumé.pdf", b"x"));
    assert!(
        String::from_utf8(body)
            .unwrap()
            .contains("filename=\"résumé.pdf\"")
    );
}

#[test]
fn test_the_boundary_never_occurs_in_the_content() {
    // Content that contains the prefix every boundary starts with still gets
    // a boundary that isn't in it.
    let bytes = b"sovran-jira-0-0-0 sovran-jira-";
    for _ in 0..50 {
        let (content_type, _) = encode(&part("x", bytes));
        let boundary = content_type.rsplit('=').next().unwrap();
        assert!(!contains(bytes, boundary.as_bytes()));
    }
}

#[test]
fn test_boundaries_differ_between_calls() {
    let first = encode(&part("x", b"y")).0;
    let second = encode(&part("x", b"y")).0;
    assert_ne!(first, second);
}

#[test]
fn test_contains() {
    assert!(contains(b"abcdef", b"cde"));
    assert!(!contains(b"abcdef", b"xyz"));
    assert!(!contains(b"ab", b"abc"));
}
