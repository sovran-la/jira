//! The local-file helpers behind the attachment tools: safe names, numbered
//! names, placing without overwriting, and the capped sink.

use crate::config::test_dir::TestDir;
use crate::tools::files::{
    Capped, FALLBACK_NAME, MAX_NAME, MAX_SUFFIX, numbered, place, safe_name, temporary,
};
use std::io::Write;

#[test]
fn test_safe_name_keeps_ordinary_names() {
    for name in [
        "report.pdf",
        "Screen Shot 2026-01-05 at 10.00.00.png",
        "a_b-c.tar.gz",
        ".env",
    ] {
        assert_eq!(safe_name(name), name);
    }
}

#[test]
fn test_safe_name_keeps_only_the_last_path_component() {
    for (name, safe) in [
        ("../../etc/passwd", "passwd"),
        ("a/b/report.pdf", "report.pdf"),
        ("..\\..\\Windows\\win.ini", "win.ini"),
        ("/absolute/path.txt", "path.txt"),
        ("dir/", FALLBACK_NAME),
        ("trailing\\", FALLBACK_NAME),
    ] {
        assert_eq!(safe_name(name), safe, "{name}");
    }
}

#[test]
fn test_safe_name_replaces_characters_outside_the_allowed_set() {
    for (name, safe) in [
        ("rep\0ort.pdf", "rep_ort.pdf"),
        ("line\nbreak.txt", "line_break.txt"),
        ("tab\there", "tab_here"),
        ("naïve café.txt", "na_ve caf_.txt"),
        ("what?*:<>|\".txt", "what_______.txt"),
        ("日本.txt", "__.txt"),
        ("emoji😀.png", "emoji_.png"),
    ] {
        assert_eq!(safe_name(name), safe, "{name:?}");
    }
}

#[test]
fn test_safe_name_never_yields_an_empty_or_dot_name() {
    for name in ["", ".", "..", "...", "   ", " . ", "a/..", "a/.", "/"] {
        assert_eq!(safe_name(name), FALLBACK_NAME, "{name:?}");
    }
}

#[test]
fn test_safe_name_trims_surrounding_spaces() {
    assert_eq!(safe_name("  report.pdf  "), "report.pdf");
}

#[test]
fn test_safe_name_shortens_long_names_keeping_the_extension() {
    let long = format!("{}.pdf", "a".repeat(500));
    let safe = safe_name(&long);
    assert_eq!(safe.chars().count(), MAX_NAME);
    assert!(safe.ends_with("aaa.pdf"), "{safe}");

    // An "extension" too long to be one is cut like the rest.
    let odd = format!("x.{}", "b".repeat(400));
    let safe = safe_name(&odd);
    assert_eq!(safe.chars().count(), MAX_NAME);
    assert!(safe.starts_with("x.bbb"), "{safe}");

    let exact = "c".repeat(MAX_NAME);
    assert_eq!(safe_name(&exact), exact);
}

#[test]
fn test_numbered_puts_the_number_before_the_extension() {
    assert_eq!(numbered("report.pdf", 1), "report.pdf");
    assert_eq!(numbered("report.pdf", 2), "report (2).pdf");
    assert_eq!(numbered("a.tar.gz", 3), "a.tar (3).gz");
    assert_eq!(numbered("README", 2), "README (2)");
    assert_eq!(numbered(".env", 2), ".env (2)");
}

#[test]
fn test_temporary_files_are_hidden_part_files_and_never_reused() {
    let dir = TestDir::new("files-temp");
    let (first, _) = temporary(dir.path(), "report.pdf").unwrap();
    let (second, _) = temporary(dir.path(), "report.pdf").unwrap();
    assert_ne!(first, second);
    for path in [&first, &second] {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(".report.pdf."), "{name}");
        assert!(name.ends_with(".part"), "{name}");
    }
}

#[test]
fn test_place_never_overwrites_and_removes_the_temporary_file() {
    let dir = TestDir::new("files-place");
    std::fs::write(dir.path().join("report.pdf"), "old").unwrap();
    std::fs::write(dir.path().join("report (2).pdf"), "older").unwrap();

    let (temp, mut file) = temporary(dir.path(), "report.pdf").unwrap();
    file.write_all(b"new").unwrap();
    drop(file);
    let placed = place(&temp, dir.path(), "report.pdf").unwrap();

    assert_eq!(placed, dir.path().join("report (3).pdf"));
    assert_eq!(std::fs::read(&placed).unwrap(), b"new");
    assert_eq!(
        std::fs::read(dir.path().join("report.pdf")).unwrap(),
        b"old"
    );
    assert_eq!(
        std::fs::read(dir.path().join("report (2).pdf")).unwrap(),
        b"older"
    );
    assert_eq!(
        TestDir::names_in(dir.path()),
        ["report (2).pdf", "report (3).pdf", "report.pdf"]
    );
}

#[test]
fn test_place_takes_the_plain_name_when_it_is_free() {
    let dir = TestDir::new("files-free");
    let (temp, _) = temporary(dir.path(), "a.txt").unwrap();
    assert_eq!(
        place(&temp, dir.path(), "a.txt").unwrap(),
        dir.path().join("a.txt")
    );
    assert_eq!(TestDir::names_in(dir.path()), ["a.txt"]);
}

#[test]
fn test_place_does_not_follow_or_replace_a_symlink_in_the_way() {
    let dir = TestDir::new("files-link");
    let target = dir.path().join("target.txt");
    std::fs::write(&target, "keep").unwrap();
    std::os::unix::fs::symlink(&target, dir.path().join("a.txt")).unwrap();
    let (temp, mut file) = temporary(dir.path(), "a.txt").unwrap();
    file.write_all(b"new").unwrap();
    drop(file);
    let placed = place(&temp, dir.path(), "a.txt").unwrap();
    assert_eq!(placed, dir.path().join("a (2).txt"));
    assert_eq!(std::fs::read(&target).unwrap(), b"keep");
}

#[test]
fn test_place_gives_up_after_max_suffix_names() {
    let dir = TestDir::new("files-full");
    for n in 1..=MAX_SUFFIX {
        std::fs::write(dir.path().join(numbered("f", n)), "").unwrap();
    }
    let (temp, _) = temporary(dir.path(), "f").unwrap();
    let error = place(&temp, dir.path(), "f").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("files named like f are already there"),
        "{error}"
    );
    assert!(
        !temp.exists(),
        "the temporary file is removed on failure too"
    );
}

#[test]
fn test_capped_takes_up_to_the_limit_exactly() {
    let mut sink = Capped::new(Vec::new(), 5);
    sink.write_all(b"abc").unwrap();
    sink.write_all(b"de").unwrap();
    assert_eq!(sink.written(), 5);
    assert!(!sink.over());
    assert_eq!(sink.into_inner(), b"abcde");
}

#[test]
fn test_capped_refuses_a_write_that_would_pass_the_limit_whole() {
    let mut sink = Capped::new(Vec::new(), 5);
    sink.write_all(b"abc").unwrap();
    assert!(sink.write_all(b"def").is_err());
    assert!(sink.over());
    assert!(sink.failed().is_none());
    assert_eq!(sink.written(), 3);
    assert_eq!(sink.into_inner(), b"abc");
}

struct Refusing;

impl Write for Refusing {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("disk full"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn test_capped_notes_what_the_inner_sink_refused() {
    let mut sink = Capped::new(Refusing, 100);
    let error = sink.write_all(b"abc").unwrap_err();
    assert_eq!(error.to_string(), "disk full");
    assert!(!sink.over());
    assert_eq!(sink.failed().unwrap().to_string(), "disk full");
    assert_eq!(sink.written(), 0);
}
