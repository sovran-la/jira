use super::*;
use crate::jira::TransportError;
use crate::setup::account::{self, Account, MAX_TRIES, TOKEN_PAGE};

pub(super) struct Asked {
    pub(super) result: Result<Account, Stop>,
    pub(super) out: String,
    /// The credentials each `/myself` client was built with.
    pub(super) credentials: Vec<Option<Credentials>>,
}

pub(super) fn ask(
    fake: &FakeJira,
    lines: &str,
    tokens: &[&str],
    email: Option<&str>,
    saved: Option<&str>,
) -> Asked {
    let credentials = RefCell::new(Vec::new());
    let connect = |site: &str, given: Option<&Credentials>| {
        assert_eq!(site, SITE);
        credentials.borrow_mut().push(given.cloned());
        fake.client()
    };
    let (result, out) = with_prompt(lines, tokens, |p| {
        account::ask(p, SITE, email, saved, &connect)
    });
    Asked {
        result,
        out,
        credentials: credentials.into_inner(),
    }
}

pub(super) fn creds(email: &str, token: &str) -> Option<Credentials> {
    Some(Credentials {
        email: email.into(),
        token: token.into(),
    })
}

#[test]
fn test_sign_in_confirms_who_the_token_belongs_to() {
    let fake = FakeJira::new();
    myself(&fake, "Ada Lovelace", Some(EMAIL));
    let asked = ask(&fake, &format!("{EMAIL}\n\n"), &[TOKEN], None, None);
    let account = asked.result.unwrap();
    assert_eq!(account.display_name, "Ada Lovelace");
    assert_eq!(account.email_shown, EMAIL);
    assert_eq!(account.credentials.email, EMAIL);
    assert_eq!(account.credentials.token, TOKEN);
    assert_eq!(asked.credentials, [creds(EMAIL, TOKEN)]);
    assert!(
        asked
            .out
            .contains("Signed in as Ada Lovelace (you@acme.com). Is that right? [Y/n] "),
        "{}",
        asked.out
    );
    assert!(!asked.out.contains(TOKEN), "{}", asked.out);
    assert_eq!(paths_sent(&fake), ["/rest/api/3/myself"]);
    fake.assert_done();
}

#[test]
fn test_the_token_page_and_its_three_notes_are_printed() {
    let fake = FakeJira::new();
    myself(&fake, "Ada", Some(EMAIL));
    let asked = ask(&fake, &format!("{EMAIL}\ny\n"), &[TOKEN], None, None);
    asked.result.unwrap();
    let expected = format!(
        "  {TOKEN_PAGE}\n\
         \x20 - Make sure the browser is signed in to the Atlassian account you use on acme.atlassian.net.\n\
         \x20 - Press \"Create API token\", not \"Create API token with scopes\".\n\
         \x20 - Pick the longest expiry offered.\n"
    );
    assert!(asked.out.contains(&expected), "{}", asked.out);
    assert_eq!(
        TOKEN_PAGE,
        "https://id.atlassian.com/manage-profile/security/api-tokens"
    );
}

#[test]
fn test_a_hidden_email_address_shows_the_one_typed() {
    let fake = FakeJira::new();
    myself(&fake, "Ada", None);
    let asked = ask(&fake, &format!("{EMAIL}\n\n"), &[TOKEN], None, None);
    assert_eq!(asked.result.unwrap().email_shown, EMAIL);
    assert!(
        asked.out.contains("Signed in as Ada (you@acme.com)."),
        "{}",
        asked.out
    );
}

#[test]
fn test_a_401_asks_again_with_the_email_as_default() {
    let fake = FakeJira::new();
    rejected(&fake);
    myself(&fake, "Ada", Some(EMAIL));
    // First try: a typo'd email. Second: the right one, typed fresh.
    let lines = format!("typo@acme.com\n{EMAIL}\n\n");
    let asked = ask(&fake, &lines, &["wrong-token", TOKEN], None, None);
    let account = asked.result.unwrap();
    assert_eq!(account.credentials.token, TOKEN);
    assert_eq!(
        asked.credentials,
        [creds("typo@acme.com", "wrong-token"), creds(EMAIL, TOKEN)]
    );
    assert!(
        asked.out.contains("Try again (2 tries left)."),
        "{}",
        asked.out
    );
    assert!(
        asked
            .out
            .contains("Email you sign in to Jira with [typo@acme.com]: "),
        "{}",
        asked.out
    );
    // The notes are printed once per pass, not once per try.
    assert_eq!(asked.out.matches(TOKEN_PAGE).count(), 1, "{}", asked.out);
    assert!(!asked.out.contains("wrong-token"), "{}", asked.out);
}

#[test]
fn test_three_401s_stop_and_send_nothing_more() {
    let fake = FakeJira::new();
    for _ in 0..MAX_TRIES {
        rejected(&fake);
    }
    let asked = ask(
        &fake,
        &format!("{EMAIL}\n\n\n"),
        &["a", "b", "c"],
        None,
        None,
    );
    match asked.result {
        Err(Stop::Failed(message)) => {
            assert!(
                message.contains("rejected the email and API token 3 times"),
                "{message}"
            )
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fake.requests().len(), MAX_TRIES);
    assert!(
        asked.out.contains("Try again (1 try left)."),
        "{}",
        asked.out
    );
    fake.assert_done();
}

#[test]
fn test_a_rejected_saved_token_is_not_offered_again() {
    let fake = FakeJira::new();
    rejected(&fake);
    myself(&fake, "Ada", Some(EMAIL));
    let asked = ask(
        &fake,
        "\n\n\n",
        &["", TOKEN],
        Some(EMAIL),
        Some("old-token"),
    );
    asked.result.unwrap();
    assert_eq!(
        asked.credentials,
        [creds(EMAIL, "old-token"), creds(EMAIL, TOKEN)]
    );
    assert_eq!(
        asked
            .out
            .matches("press Enter to keep the saved one")
            .count(),
        1,
        "{}",
        asked.out
    );
}

#[test]
fn test_wrong_account_goes_back_to_the_email() {
    let fake = FakeJira::new();
    myself(&fake, "Someone Else", Some("else@acme.com"));
    myself(&fake, "Ada", Some(EMAIL));
    let lines = format!("{EMAIL}\nn\n\ny\n");
    let asked = ask(&fake, &lines, &["other-account-token", TOKEN], None, None);
    let account = asked.result.unwrap();
    assert_eq!(account.display_name, "Ada");
    assert_eq!(account.credentials.token, TOKEN);
    assert!(
        asked.out.contains("different Atlassian account"),
        "{}",
        asked.out
    );
    assert!(
        asked
            .out
            .contains("Email you sign in to Jira with [you@acme.com]: "),
        "{}",
        asked.out
    );
    assert_eq!(asked.credentials.len(), 2);
    fake.assert_done();
}

#[test]
fn test_rerun_keeps_the_email_and_saved_token_and_still_checks_them() {
    let fake = FakeJira::new();
    myself(&fake, "Ada", Some(EMAIL));
    let asked = ask(&fake, "\n\n", &[""], Some(EMAIL), Some(TOKEN));
    let account = asked.result.unwrap();
    assert_eq!(account.credentials.token, TOKEN);
    assert_eq!(asked.credentials, [creds(EMAIL, TOKEN)]);
    assert!(!asked.out.contains(TOKEN), "{}", asked.out);
    assert!(asked.out.contains("[you@acme.com]: "), "{}", asked.out);
}

#[test]
fn test_other_sign_in_errors_stop_at_once() {
    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .fail(TransportError::Connect("reset".into()));
    let asked = ask(&fake, &format!("{EMAIL}\n"), &[TOKEN], None, None);
    match asked.result {
        Err(Stop::Failed(message)) => {
            assert!(message.contains("Couldn't sign in"), "{message}");
            assert!(message.contains("reset"), "{message}");
        }
        other => panic!("{other:?}"),
    }

    let fake = FakeJira::new();
    fake.on(Method::Get, "/rest/api/3/myself")
        .reply(503, json!({"errorMessages": ["down for maintenance"]}));
    let asked = ask(&fake, &format!("{EMAIL}\n"), &[TOKEN], None, None);
    match asked.result {
        Err(Stop::Failed(message)) => {
            assert!(message.contains("down for maintenance"), "{message}")
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn test_end_of_input_at_each_prompt_stops() {
    // At the email.
    let fake = FakeJira::new();
    let asked = ask(&fake, "", &[], None, None);
    assert!(is_eof(&asked.result.unwrap_err()));
    assert!(fake.requests().is_empty());

    // At the token.
    let asked = ask(&fake, &format!("{EMAIL}\n"), &[], None, None);
    assert!(is_eof(&asked.result.unwrap_err()));
    assert!(fake.requests().is_empty());

    // At the confirm.
    myself(&fake, "Ada", Some(EMAIL));
    let asked = ask(&fake, &format!("{EMAIL}\n"), &[TOKEN], None, None);
    assert!(is_eof(&asked.result.unwrap_err()));
}

#[test]
fn test_credentials_debug_hides_the_token() {
    let credentials = Credentials {
        email: EMAIL.into(),
        token: TOKEN.into(),
    };
    let debug = format!("{credentials:?}");
    assert!(!debug.contains(TOKEN), "{debug}");
    assert!(debug.contains(EMAIL), "{debug}");
}
