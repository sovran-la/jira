use super::*;
use crate::jira::{Response, TransportError};
use crate::setup::site;
use crate::setup::site::normalize as normalize_site;

#[test]
fn test_normalize_cuts_pasted_addresses_to_scheme_and_host() {
    let table = [
        // The plan's own example.
        (
            "https://acme.atlassian.net/jira/software/projects/ENG/boards/12?selectedIssue=ENG-317",
            SITE,
        ),
        ("acme", SITE),
        ("acme.atlassian.net", SITE),
        ("https://acme.atlassian.net", SITE),
        ("https://acme.atlassian.net/", SITE),
        ("https://acme.atlassian.net///", SITE),
        ("https://acme.atlassian.net/browse/ENG-1", SITE),
        ("https://acme.atlassian.net?x=1", SITE),
        ("https://acme.atlassian.net#frag", SITE),
        ("acme.atlassian.net/browse/ENG-1", SITE),
        ("  https://acme.atlassian.net/  \t", SITE),
        ("HTTPS://ACME.Atlassian.NET/Browse", SITE),
        ("ACME", SITE),
        // Jira Cloud is HTTPS-only, and Basic auth must never go out in the clear.
        ("http://acme.atlassian.net/browse/ENG-1", SITE),
        ("acme.atlassian.net.", SITE),
        ("https://acme.atlassian.net:443/x", SITE),
        ("https://user@acme.atlassian.net/x", SITE),
        (
            "https://acme.atlassian.net:8443/x",
            "https://acme.atlassian.net:8443",
        ),
        // A Cloud site on a custom domain is kept as is; serverInfo decides.
        ("jira.acme.com/browse/ENG-1", "https://jira.acme.com"),
        ("my-team", "https://my-team.atlassian.net"),
    ];
    for (input, expected) in table {
        assert_eq!(
            normalize_site(input).as_deref(),
            Ok(expected),
            "input {input:?}"
        );
    }
}

#[test]
fn test_normalize_rejects_what_isnt_an_address() {
    for input in [
        "",
        "   ",
        "ftp://acme.atlassian.net",
        "mailto://you@acme.com",
        "acme atlassian",
        "https://",
        "https:///path",
        "acme..atlassian.net",
        "-acme.atlassian.net",
        "acme.atlassian.net:",
        "acme.atlassian.net:abc",
        "acme_corp.atlassian.net",
        "[::1]",
    ] {
        assert!(normalize_site(input).is_err(), "accepted {input:?}");
    }
}

#[test]
fn test_ask_shows_the_trimmed_result() {
    let (result, out) = with_prompt("https://acme.atlassian.net/browse/ENG-1?x=1\n", &[], |p| {
        site::ask(p, None)
    });
    assert_eq!(result.unwrap(), SITE);
    assert!(out.contains(&format!("Using {SITE}\n")), "{out}");
}

#[test]
fn test_ask_asks_again_after_a_bad_address() {
    let (result, out) = with_prompt("ftp://x\nacme\n", &[], |p| site::ask(p, None));
    assert_eq!(result.unwrap(), SITE);
    assert!(out.contains("isn't a web address"), "{out}");
}

#[test]
fn test_ask_on_rerun_shows_the_current_site_and_enter_keeps_it() {
    let (result, out) = with_prompt("\n", &[], |p| site::ask(p, Some(SITE)));
    assert_eq!(result.unwrap(), SITE);
    assert!(out.contains(&format!("[{SITE}]: ")), "{out}");
}

#[test]
fn test_ask_stops_at_end_of_input() {
    let (result, _) = with_prompt("", &[], |p| site::ask(p, None));
    assert!(is_eof(&result.unwrap_err()));
}

#[test]
fn test_check_accepts_a_cloud_site() {
    let fake = FakeJira::new();
    cloud(&fake);
    site::check(&fake.client(), SITE).unwrap();
    assert_eq!(paths_sent(&fake), ["/rest/api/3/serverInfo"]);
}

#[test]
fn test_check_an_unreachable_site_blames_the_network() {
    for error in [
        TransportError::Connect("host not found".into()),
        TransportError::Timeout("10s".into()),
        TransportError::Tls("bad certificate".into()),
    ] {
        let fake = FakeJira::new();
        fake.on(Method::Get, "/rest/api/3/serverInfo")
            .fail(error.clone());
        let message = failed(site::check(&fake.client(), SITE));
        assert!(
            message.contains("isn't reachable from this machine")
                && message.contains("VPN or network restriction"),
            "{message}"
        );
        assert!(message.contains(&error.to_string()), "{message}");
    }
}

#[test]
fn test_check_refuses_a_site_that_isnt_cloud() {
    for kind in ["Server", "DataCenter"] {
        let fake = FakeJira::new();
        fake.on(Method::Get, "/rest/api/3/serverInfo")
            .reply(200, json!({"deploymentType": kind}));
        let message = failed(site::check(&fake.client(), SITE));
        assert!(
            message.contains("only Jira Cloud is supported"),
            "{message}"
        );
        assert!(message.contains(kind), "{message}");
    }
}

#[test]
fn test_check_says_a_non_jira_response_isnt_jira() {
    let replies = [
        Response::new(200, "<html>hello</html>"),
        Response::json(200, &json!({})),
        Response::json(200, &json!([1, 2])),
        Response::new(404, "<html>Not Found</html>"),
        Response::new(500, "oops"),
        Response::json(403, &json!({})),
    ];
    for reply in replies {
        let fake = FakeJira::new();
        fake.on(Method::Get, "/rest/api/3/serverInfo")
            .respond(reply.clone());
        let message = failed(site::check(&fake.client(), SITE));
        assert!(
            message.contains("doesn't look like a Jira site"),
            "{reply:?}: {message}"
        );
    }
}
