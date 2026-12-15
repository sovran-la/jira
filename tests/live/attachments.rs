//! `jira_attach` and `jira_attachment` against the real site: upload a
//! local scratch file through a symlink, see it in `jira_view` and the
//! list, download it twice into the scratch folder, and delete it (only
//! once the stand-in user says yes), each read back from Jira. Only files
//! this test uploaded to its own issue are ever deleted. A file in a
//! protected directory (the server protects its config directory) is
//! refused, and the issue gains nothing.

use crate::support::{Answer, Live, call, ok, text};
use serde_json::{Value, json};

fn attachments(live: &Live, key: &str) -> Vec<Value> {
    live.issue(key, "attachment")["fields"]["attachment"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn test_attach_list_download_and_delete() {
    let Some(live) = Live::start("attachments") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("attachment target")}));
    let body = format!("{} attachment body\n", live.summary("file"));
    let file = live.scratch.path().join("live-note.txt");
    std::fs::write(&file, &body).unwrap();
    let link = live.scratch.path().join("link-to-note");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    let size = body.len();

    let reply = ok(live.call(
        "jira_attach",
        json!({"key": key, "path": link.to_str().unwrap()}),
    ));
    let stored = attachments(&live, &key);
    assert_eq!(stored.len(), 1, "{stored:?}");
    assert_eq!(stored[0]["filename"], "live-note.txt");
    assert_eq!(stored[0]["size"], size);
    let id = stored[0]["id"].as_str().expect("attachment id").to_string();
    let line = format!("live-note.txt ({size} bytes, ID {id})");
    assert_eq!(
        reply,
        format!(
            "Attached {} to {key}: {line}. ({} led to that file.)",
            file.display(),
            link.display()
        )
    );

    let view = ok(live.call("jira_view", json!({"key": key, "comments": 0})));
    assert!(
        view.contains(&format!("\nAttachments:\n- {line}\n")),
        "{view}"
    );
    let list = ok(live.call("jira_attachment", json!({"key": key, "action": "list"})));
    assert!(
        list.starts_with(&format!("{key} has 1 attachment:\n- {line}, added ")),
        "{list}"
    );

    let folder = live.scratch.downloads().join(&key);
    for saved in ["live-note.txt", "live-note (2).txt"] {
        let reply = ok(live.call(
            "jira_attachment",
            json!({"key": key, "action": "download", "id": id}),
        ));
        let path = folder.join(saved);
        assert!(
            reply.ends_with(&format!(" to {}", path.display())),
            "{reply}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), body);
    }

    let delete = json!({"key": key, "action": "delete", "id": id});
    let reply = ok(live.call("jira_attachment", delete.clone()));
    assert!(
        reply.starts_with("This client can't show a confirmation"),
        "{reply}"
    );
    let no = Answer::no();
    let reply = ok(live.call_answering("jira_attachment", delete.clone(), &no));
    assert_eq!(
        reply,
        format!("Nothing was deleted: the user declined. live-note.txt is still on {key}.")
    );
    assert_eq!(
        no.asked(),
        [format!(
            "Delete live-note.txt ({size} bytes) from {key}? This can't be undone."
        )]
    );
    assert_eq!(attachments(&live, &key).len(), 1);

    let reply = ok(live.call_answering("jira_attachment", delete, &Answer::yes()));
    assert_eq!(
        reply,
        format!("Deleted live-note.txt ({size} bytes) from {key} (confirmed: no longer listed).")
    );
    assert_eq!(attachments(&live, &key), Vec::<Value>::new());
}

#[test]
fn test_an_id_from_another_issue_is_refused() {
    let Some(live) = Live::start("attachments other issue") else {
        return;
    };
    let (owner, _) = live.create(json!({"summary": live.summary("attachment owner")}));
    let (other, _) = live.create(json!({"summary": live.summary("attachment other")}));
    let file = live.scratch.path().join("owned.txt");
    std::fs::write(&file, "owned").unwrap();
    ok(live.call(
        "jira_attach",
        json!({"key": owner, "path": file.to_str().unwrap()}),
    ));
    let id = attachments(&live, &owner)[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    for action in ["download", "delete"] {
        let result = live.call_answering(
            "jira_attachment",
            json!({"key": other, "action": action, "id": id}),
            &Answer::yes(),
        );
        let message = text(&result);
        assert!(result.is_error, "{action}: {message}");
        assert!(
            message.starts_with(&format!("{other} has no attachment with ID {id}")),
            "{message}"
        );
    }
    assert_eq!(attachments(&live, &owner).len(), 1);
    assert!(!live.scratch.downloads().join(&other).exists());
}

#[test]
fn test_a_file_in_a_protected_directory_is_refused_and_nothing_is_attached() {
    let Some(live) = Live::start("attachments protected") else {
        return;
    };
    let (key, _) = live.create(json!({"summary": live.summary("protected target")}));
    let protected = live.scratch.path().join("config");
    std::fs::create_dir_all(&protected).unwrap();
    let file = protected.join("token");
    std::fs::write(&file, "not a real token\n").unwrap();
    let link = live.scratch.path().join("innocent.txt");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    let context = live.context_protecting(&protected);
    for path in [&file, &link] {
        let result = call(
            "jira_attach",
            json!({"key": key, "path": path.to_str().unwrap()}),
            &context,
        );
        let message = text(&result);
        assert!(result.is_error, "{message}");
        assert_eq!(
            message,
            format!(
                "{} is in sovran_jira's config directory ({}), which holds the Jira API \
                 token; files from there can't be attached. Nothing was uploaded.",
                file.display(),
                protected.display()
            )
        );
    }
    assert_eq!(attachments(&live, &key), Vec::<Value>::new());
}
