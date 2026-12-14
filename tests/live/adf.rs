//! Markdown → our ADF → what Jira stores → markdown, against the real site,
//! and the source of the captured fixtures in `tests/fixtures/adf/live_*`.
//!
//! The description and comment sources there are written with the
//! placeholder site and `ENG-1`; here they are sent with the live site and a
//! key this run created, then what Jira returns on GET is normalised back
//! (site → placeholder, key → `ENG-1`) and must equal the checked-in fixture
//! and render to its markdown. With `SOVRAN_JIRA_LIVE_CAPTURE=<dir>` the
//! normalised ADF and its markdown are written to `<dir>` instead of
//! compared, which is how the fixtures were made (see the fixtures' README).
//!
//! Observed on Jira Cloud (2026-12): Jira stores the ADF it is sent, adding
//! only an empty `attrs` to table cells and headers. A list item whose first
//! child is a list (`- - x`) is accepted and stored as sent.

use crate::support::{Live, ok};
use serde_json::{Value, json};
use sovran_jira::adf::{adf_to_markdown, markdown_to_adf};
use sovran_jira::jira::Request;
use std::path::PathBuf;

/// Where the fixtures put the site and the linked issue.
const PLACEHOLDER_SITE: &str = "https://acme.atlassian.net";
const PLACEHOLDER_KEY: &str = "ENG-1";

pub const CAPTURE_VAR: &str = "SOVRAN_JIRA_LIVE_CAPTURE";

/// (name, source markdown, captured ADF, captured markdown).
const FIXTURES: [(&str, &str, &str, &str); 2] = [
    (
        "live_description",
        include_str!("../fixtures/adf/live_description.source.md"),
        include_str!("../fixtures/adf/live_description.json"),
        include_str!("../fixtures/adf/live_description.md"),
    ),
    (
        "live_comment",
        include_str!("../fixtures/adf/live_comment.source.md"),
        include_str!("../fixtures/adf/live_comment.json"),
        include_str!("../fixtures/adf/live_comment.md"),
    ),
];

/// `text` with every `from` that isn't followed by a digit (so `ENG-1` is
/// not found inside `ENG-12`) replaced by `to`.
pub fn replace_key(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(from) {
        let after = &rest[at + from.len()..];
        out.push_str(&rest[..at]);
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            out.push_str(from);
        } else {
            out.push_str(to);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The placeholders in `text` swapped for the live site and `key`.
fn to_live(text: &str, site: &str, key: &str) -> String {
    replace_key(&text.replace(PLACEHOLDER_SITE, site), PLACEHOLDER_KEY, key)
}

/// Every string in `value` with the live site and `key` swapped back for
/// the placeholders.
pub fn normalise(value: &Value, site: &str, key: &str) -> Value {
    match value {
        Value::String(text) => Value::String(replace_key(
            &text.replace(site, PLACEHOLDER_SITE),
            key,
            PLACEHOLDER_KEY,
        )),
        Value::Array(items) => {
            Value::Array(items.iter().map(|v| normalise(v, site, key)).collect())
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), normalise(v, site, key)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Fixtures hold test content only: no people, and no host but the
/// placeholder's (`site`'s included, whatever it is).
#[track_caller]
fn assert_clean(name: &str, adf: &Value, site: &str) {
    let text = adf.to_string();
    let host = site.split("://").nth(1).unwrap_or(site);
    for banned in [host, "accountId", "mention", "@"] {
        assert!(!text.contains(banned), "{name} would capture {banned:?}");
    }
    let placeholder_host = PLACEHOLDER_SITE.trim_start_matches("https://");
    assert!(
        !text.replace(placeholder_host, "").contains("atlassian.net"),
        "{name} would capture a real site's host"
    );
}

#[test]
fn test_jira_stores_what_we_send_and_it_matches_the_fixtures() {
    let Some(live) = Live::start("adf round trip") else {
        return;
    };
    let capture = std::env::var_os(CAPTURE_VAR)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let (target, _) = live.create(json!({"summary": live.summary("smart link target")}));
    let site = live.site.as_str();
    let [(_, description_source, ..), (_, comment_source, ..)] = FIXTURES;

    let (key, _) = live.create(json!({
        "summary": live.summary("rich description"),
        "description": to_live(description_source, site, &target),
    }));
    // `- - nested first` (a list item whose first child is a list) must be accepted.
    ok(live.call(
        "jira_comment",
        json!({"key": key, "body": to_live(comment_source, site, &target)}),
    ));
    let description = live.issue(&key, "description")["fields"]["description"].clone();
    let comments = live.get(&Request::get(format!("/rest/api/3/issue/{key}/comment")));
    let comment = comments["comments"][0]["body"].clone();

    let first_item = &comment["content"][1]["content"][0];
    assert_eq!(first_item["type"], "listItem");
    assert_eq!(first_item["content"][0]["type"], "bulletList", "{comment}");

    for ((name, source, json_fixture, md_fixture), stored) in
        FIXTURES.iter().zip([&description, &comment])
    {
        let captured = normalise(stored, site, &target);
        assert_clean(name, &captured, site);
        let rendered = adf_to_markdown(&captured);
        let ours = adf_to_markdown(&markdown_to_adf(source, PLACEHOLDER_SITE, &["ENG".into()]));
        assert_eq!(
            rendered, ours,
            "{name}: Jira's stored ADF renders differently from ours"
        );
        if let Some(dir) = &capture {
            let pretty = serde_json::to_string_pretty(&captured).expect("serialise");
            std::fs::write(dir.join(format!("{name}.json")), pretty + "\n").expect("write json");
            std::fs::write(dir.join(format!("{name}.md")), rendered + "\n").expect("write md");
            continue;
        }
        let fixture: Value = serde_json::from_str(json_fixture).expect("fixture json");
        assert_eq!(
            captured, fixture,
            "{name}: Jira's stored ADF changed; recapture"
        );
        assert_eq!(rendered, md_fixture.trim_end_matches('\n'), "{name}");
    }

    // And `jira_view` shows the stored description as that markdown, live keys and all.
    let view = ok(live.call("jira_view", json!({"key": key, "comments": 0})));
    let expected = to_live(
        &adf_to_markdown(&normalise(&description, site, &target)),
        site,
        &target,
    );
    assert!(
        view.ends_with(&format!("\nDescription:\n{expected}")),
        "{view}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_replace_key_leaves_longer_keys_alone() {
        assert_eq!(
            replace_key("ENG-1, ENG-12 and /browse/ENG-1.", "ENG-1", "OPS-7"),
            "OPS-7, ENG-12 and /browse/OPS-7."
        );
        assert_eq!(replace_key("ENG-1", "ENG-1", "X-2"), "X-2");
        assert_eq!(replace_key("none here", "ENG-1", "X-2"), "none here");
    }

    #[test]
    fn test_assert_clean_refuses_people_and_real_hosts() {
        let site = "https://live.example.net";
        assert_clean(
            "ok",
            &json!({"url": "https://acme.atlassian.net/browse/ENG-1"}),
            site,
        );
        for bad in [
            json!({"url": "https://live.example.net/browse/P-1"}),
            json!({"url": "https://other.atlassian.net/browse/P-1"}),
            json!({"type": "mention", "attrs": {"id": "x"}}),
            json!({"attrs": {"accountId": "x"}}),
            json!({"text": "someone@example.com"}),
        ] {
            let caught = std::panic::catch_unwind(|| assert_clean("bad", &bad, site));
            assert!(caught.is_err(), "{bad}");
        }
    }

    #[test]
    fn test_normalise_and_to_live_are_inverse_on_strings() {
        let site = "https://live.example.net";
        let live = to_live(
            "see https://acme.atlassian.net/browse/ENG-1 and ENG-1",
            site,
            "P-42",
        );
        assert_eq!(live, "see https://live.example.net/browse/P-42 and P-42");
        let back = normalise(&json!({"a": [live, 3, null]}), site, "P-42");
        assert_eq!(
            back,
            json!({"a": ["see https://acme.atlassian.net/browse/ENG-1 and ENG-1", 3, null]})
        );
    }

    #[test]
    fn test_the_checked_in_fixtures_hold_no_people_or_live_host() {
        for (name, _, json_fixture, _) in FIXTURES {
            let fixture: Value = serde_json::from_str(json_fixture).expect("fixture json");
            assert_clean(
                name,
                &fixture,
                PLACEHOLDER_SITE.replace("acme", "unused").as_str(),
            );
        }
    }
}
