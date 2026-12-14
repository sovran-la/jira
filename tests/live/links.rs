//! `jira_link` against the real site: the direction mapping the plan says
//! must be pinned here, read from both issues' sides in Jira's own
//! `issuelinks`, and what Jira does with a link that already exists.
//!
//! Observed on Jira Cloud (2026-12): on issue X, "X blocks Y" is an entry
//! whose `outwardIssue` is Y; on Y the same link is an entry whose
//! `inwardIssue` is X, under the same link ID. POSTing a link that already
//! exists, in either phrasing, succeeds and adds nothing: both issues still
//! show exactly the one entry, with the original ID.

use crate::support::{Live, ok};
use serde_json::{Value, json};

/// One `issuelinks` entry: (link ID, type name, inward key, outward key).
type Entry = (String, String, Option<String>, Option<String>);

fn links(live: &Live, key: &str) -> Vec<Entry> {
    let issue = live.issue(key, "issuelinks");
    let entries = issue["fields"]["issuelinks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let key_of = |value: &Value| value["key"].as_str().map(str::to_string);
    entries
        .iter()
        .map(|entry| {
            (
                entry["id"].as_str().unwrap_or_default().to_string(),
                entry["type"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                key_of(&entry["inwardIssue"]),
                key_of(&entry["outwardIssue"]),
            )
        })
        .collect()
}

/// `blocker` blocks `blocked`, read from both sides; returns the link ID.
#[track_caller]
fn assert_blocks(live: &Live, blocker: &str, blocked: &str) -> String {
    let on_blocker = links(live, blocker);
    let on_blocked = links(live, blocked);
    let [(id, kind, None, Some(outward))] = on_blocker.as_slice() else {
        panic!("{blocker} should show one outward link, shows {on_blocker:?}");
    };
    assert_eq!((kind.as_str(), outward.as_str()), ("Blocks", blocked));
    assert_eq!(
        on_blocked,
        [(id.clone(), "Blocks".into(), Some(blocker.to_string()), None)],
        "{blocked} should show the same link inward"
    );
    let view = ok(live.call("jira_view", json!({"key": blocker, "comments": 0})));
    assert!(view.contains(&format!("\n- blocks {blocked} ")), "{view}");
    let view = ok(live.call("jira_view", json!({"key": blocked, "comments": 0})));
    assert!(
        view.contains(&format!("\n- is blocked by {blocker} ")),
        "{view}"
    );
    id.clone()
}

fn link(live: &Live, from: &str, relation: &str, to: &str) -> String {
    ok(live.call(
        "jira_link",
        json!({"from": from, "relation": relation, "to": to}),
    ))
}

#[test]
fn test_blocks_reads_right_from_both_sides_and_a_repeat_adds_nothing() {
    let Some(live) = Live::start("link blocks") else {
        return;
    };
    let (a, _) = live.create(json!({"summary": live.summary("blocker")}));
    let (b, _) = live.create(json!({"summary": live.summary("blocked")}));

    let reply = link(&live, &a, "blocks", &b);
    assert_eq!(reply, format!("Linked: {a} blocks {b} (confirmed on {a})."));
    let id = assert_blocks(&live, &a, &b);

    // The same link in the other phrasing: Jira keeps the one it has.
    let reply = link(&live, &b, "Is Blocked By", &a);
    assert_eq!(
        reply,
        format!(
            "Already linked: {b} is blocked by {a}. {b} showed this link before the call, \
             and Jira added no second one."
        )
    );
    assert_eq!(assert_blocks(&live, &a, &b), id);

    // The identical call again: still one entry, same ID.
    let reply = link(&live, &a, "blocks", &b);
    assert_eq!(
        reply,
        format!(
            "Already linked: {a} blocks {b}. {a} showed this link before the call, and \
             Jira added no second one."
        )
    );
    assert_eq!(assert_blocks(&live, &a, &b), id);
}

#[test]
fn test_is_blocked_by_on_a_fresh_pair_reads_right_from_both_sides() {
    let Some(live) = Live::start("link is blocked by") else {
        return;
    };
    let (c, _) = live.create(json!({"summary": live.summary("blocker")}));
    let (d, _) = live.create(json!({"summary": live.summary("blocked")}));
    let reply = link(&live, &d, "is blocked by", &c);
    assert_eq!(
        reply,
        format!("Linked: {d} is blocked by {c} (confirmed on {d}).")
    );
    assert_blocks(&live, &c, &d);
}
