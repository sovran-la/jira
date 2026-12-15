//! `jira_watch` against the real site: remove, add and list the account's
//! own watch on a suite-created issue, each read back from Jira's watcher
//! list, and the "nothing changed" replies when it is already so.

use crate::support::{Live, ok};
use serde_json::{Value, json};
use sovran_jira::jira::Request;

fn watching(live: &Live, key: &str) -> bool {
    let watchers: Value = live.get(&Request::get(format!("/rest/api/3/issue/{key}/watchers")));
    watchers["isWatching"].as_bool().expect("isWatching")
}

#[test]
fn test_remove_add_and_list_my_own_watch() {
    let Some(live) = Live::start("watch me") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("watch target")}));

    // A creator usually starts out watching; either way, end up not.
    let reply = ok(live.call("jira_watch", json!({"key": key, "action": "remove"})));
    assert!(
        reply.ends_with(&format!(" is no longer watching {key} (confirmed)."))
            || reply.ends_with(&format!(" isn't watching {key}; nothing changed.")),
        "{reply}"
    );
    assert!(!watching(&live, &key));
    let reply = ok(live.call(
        "jira_watch",
        json!({"key": key, "action": "remove", "user": "me"}),
    ));
    assert!(
        reply.ends_with(&format!(" isn't watching {key}; nothing changed.")),
        "{reply}"
    );

    let reply = ok(live.call("jira_watch", json!({"key": key, "action": "add"})));
    assert!(
        reply.ends_with(&format!(" is now watching {key} (confirmed).")),
        "{reply}"
    );
    assert!(watching(&live, &key));
    let reply = ok(live.call("jira_watch", json!({"key": key, "action": "add"})));
    assert!(
        reply.ends_with(&format!(" is already watching {key}; nothing changed.")),
        "{reply}"
    );

    let me = live.client.myself().expect("myself");
    let list = ok(live.call("jira_watch", json!({"key": key, "action": "list"})));
    assert!(list.starts_with(&format!("{key} has 1 watcher")), "{list}");
    assert!(
        list.contains(&format!("(account ID {})", me.account_id)),
        "{list}"
    );
    let view = ok(live.call("jira_view", json!({"key": key, "comments": 0})));
    assert!(view.contains("\nWatchers: 1\n"), "{view}");

    ok(live.call("jira_watch", json!({"key": key, "action": "remove"})));
    assert!(!watching(&live, &key));
    let list = ok(live.call("jira_watch", json!({"key": key, "action": "list"})));
    assert_eq!(list, format!("Nobody is watching {key}."));
}
