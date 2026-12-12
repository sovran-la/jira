use super::*;
use crate::setup::prompt::EMPTY_TOKEN_LIMIT;

#[test]
fn test_line_returns_the_trimmed_answer() {
    let (result, out) = with_prompt("  hello  \n", &[], |p| p.line("Name", None));
    assert_eq!(result.unwrap(), "hello");
    assert_eq!(out, "Name: ");
}

#[test]
fn test_line_shows_the_current_value_and_enter_keeps_it() {
    let (result, out) = with_prompt("\n", &[], |p| p.line("Name", Some("ada")));
    assert_eq!(result.unwrap(), "ada");
    assert_eq!(out, "Name [ada]: ");
}

#[test]
fn test_line_with_a_current_value_takes_a_new_answer() {
    let (result, _) = with_prompt("grace\n", &[], |p| p.line("Name", Some("ada")));
    assert_eq!(result.unwrap(), "grace");
}

#[test]
fn test_line_without_a_current_value_asks_again_on_empty() {
    let (result, out) = with_prompt("\n   \nada\n", &[], |p| p.line("Name", None));
    assert_eq!(result.unwrap(), "ada");
    assert_eq!(out.matches("Name: ").count(), 3, "{out}");
}

#[test]
fn test_line_stops_at_end_of_input_instead_of_looping() {
    let (result, _) = with_prompt("\n\n", &[], |p| p.line("Name", None));
    assert!(is_eof(&result.unwrap_err()));
    let (result, _) = with_prompt("", &[], |p| p.line("Name", Some("ada")));
    assert!(is_eof(&result.unwrap_err()));
}

#[test]
fn test_optional_line_is_none_on_empty() {
    let (result, _) = with_prompt("\n", &[], |p| p.optional_line("Retype: "));
    assert_eq!(result.unwrap(), None);
    let (result, _) = with_prompt(" ops \n", &[], |p| p.optional_line("Retype: "));
    assert_eq!(result.unwrap().as_deref(), Some("ops"));
    let (result, _) = with_prompt("", &[], |p| p.optional_line("Retype: "));
    assert!(is_eof(&result.unwrap_err()));
}

#[test]
fn test_yes_no_takes_the_default_on_enter() {
    let (result, out) = with_prompt("\n", &[], |p| p.yes_no("Go?", true));
    assert!(result.unwrap());
    assert_eq!(out, "Go? [Y/n] ");
    let (result, out) = with_prompt("\n", &[], |p| p.yes_no("Go?", false));
    assert!(!result.unwrap());
    assert_eq!(out, "Go? [y/N] ");
}

#[test]
fn test_yes_no_reads_each_spelling() {
    for (answer, expected) in [
        ("y", true),
        ("Y", true),
        ("yes", true),
        ("YES", true),
        ("n", false),
        ("N", false),
        ("no", false),
        (" No ", false),
    ] {
        let (result, _) = with_prompt(&format!("{answer}\n"), &[], |p| p.yes_no("Go?", !expected));
        assert_eq!(result.unwrap(), expected, "{answer:?}");
    }
}

#[test]
fn test_yes_no_asks_again_on_anything_else() {
    let (result, out) = with_prompt("maybe\nn\n", &[], |p| p.yes_no("Go?", true));
    assert!(!result.unwrap());
    assert!(out.contains("Please answer y or n."), "{out}");
}

#[test]
fn test_yes_no_stops_at_end_of_input() {
    let (result, _) = with_prompt("maybe\n", &[], |p| p.yes_no("Go?", true));
    assert!(is_eof(&result.unwrap_err()));
}

#[test]
fn test_pick_returns_a_zero_based_index() {
    let (result, out) = with_prompt("2\n", &[], |p| p.pick("Which?", 3, None));
    assert_eq!(result.unwrap(), 1);
    assert_eq!(out, "Which? [1-3]: ");
}

#[test]
fn test_pick_asks_again_on_a_bad_number() {
    let (result, out) = with_prompt("0\n4\nx\n\n3\n", &[], |p| p.pick("Which?", 3, None));
    assert_eq!(result.unwrap(), 2);
    assert_eq!(
        out.matches("Please enter a number from 1 to 3.").count(),
        4,
        "{out}"
    );
}

#[test]
fn test_pick_enter_takes_the_default() {
    let (result, out) = with_prompt("\n", &[], |p| p.pick("Default", 3, Some(1)));
    assert_eq!(result.unwrap(), 1);
    assert_eq!(out, "Default [2]: ");
}

#[test]
fn test_pick_stops_at_end_of_input() {
    let (result, _) = with_prompt("9\n", &[], |p| p.pick("Which?", 2, None));
    assert!(is_eof(&result.unwrap_err()));
}

#[test]
fn test_token_returns_the_trimmed_token_and_never_prints_it() {
    let (result, out) = with_prompt("", &[&format!("  {TOKEN}\n")], |p| p.token(false));
    assert_eq!(result.unwrap().as_deref(), Some(TOKEN));
    assert!(!out.contains(TOKEN), "{out}");
}

#[test]
fn test_token_enter_keeps_a_saved_token() {
    let (result, out) = with_prompt("", &[""], |p| p.token(true));
    assert_eq!(result.unwrap(), None);
    assert!(out.contains("press Enter to keep the saved one"), "{out}");
}

#[test]
fn test_token_without_a_saved_one_asks_again_then_gives_up() {
    let (result, _) = with_prompt("", &["", TOKEN], |p| p.token(false));
    assert_eq!(result.unwrap().as_deref(), Some(TOKEN));

    let empties = vec![""; EMPTY_TOKEN_LIMIT];
    let (result, out) = with_prompt("", &empties, |p| p.token(false));
    match result {
        Err(Stop::Failed(message)) => assert!(message.contains("No API token"), "{message}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(out.matches("API token").count(), EMPTY_TOKEN_LIMIT, "{out}");
}

#[test]
fn test_token_stops_at_end_of_input() {
    let (result, _) = with_prompt("", &[], |p| p.token(true));
    assert!(is_eof(&result.unwrap_err()));
}

#[test]
fn test_every_stop_but_a_failed_rollback_says_nothing_changed() {
    let stops = [
        Stop::Eof,
        Stop::NotATerminal,
        Stop::Declined,
        Stop::Failed("It broke.".into()),
        Stop::Io(io::Error::other("gone")),
    ];
    for stop in stops {
        let text = stop.to_string();
        assert!(text.ends_with(" Nothing was changed."), "{text}");
    }
    let text = Stop::SaveFailed("Check it by hand.".into()).to_string();
    assert_eq!(text, "Check it by hand.");
}
