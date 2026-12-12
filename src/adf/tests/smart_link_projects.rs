//! Bare keys link only for configured projects; browse URLs on the site
//! always do.

use serde_json::{Value, json};

use super::{SITE, assert_valid, text};
use crate::adf::markdown_to_adf;

fn content(markdown: &str, projects: &[&str]) -> Value {
    let projects: Vec<String> = projects.iter().map(|p| p.to_string()).collect();
    let doc = markdown_to_adf(markdown, SITE, &projects);
    assert_valid(&doc);
    doc["content"][0]["content"].clone()
}

fn card_url(url: &str) -> Value {
    json!({"type": "inlineCard", "attrs": {"url": url}})
}

fn card(key: &str) -> Value {
    card_url(&format!("{SITE}/browse/{key}"))
}

#[test]
fn test_technical_tokens_are_not_issue_keys() {
    let markdown = "Uses UTF-8 and SHA-256, see ISO-8601, COVID-19, GPT-4 and HTTP-2.";
    assert_eq!(content(markdown, &["ENG", "OPS"]), json!([text(markdown)]));
}

#[test]
fn test_unconfigured_project_keys_stay_text() {
    assert_eq!(
        content("DATA-7 and ENG-1", &["ENG"]),
        json!([text("DATA-7 and "), card("ENG-1")])
    );
    // A project whose key starts like a configured one is still another one.
    assert_eq!(
        content("ENGX-1 EN-1", &["ENG"]),
        json!([text("ENGX-1 EN-1")])
    );
    assert_eq!(content("ENG-1", &[]), json!([text("ENG-1")]));
}

#[test]
fn test_configured_project_keys_link() {
    assert_eq!(
        content("ENG-1, OPS-22; X1-3 Y_Z-4", &["ENG", "OPS", "X1", "Y_Z"]),
        json!([
            card("ENG-1"),
            text(", "),
            card("OPS-22"),
            text("; "),
            card("X1-3"),
            text(" "),
            card("Y_Z-4"),
        ])
    );
    // Configuring a project that looks like a token is the user's choice.
    assert_eq!(content("UTF-8", &["UTF"]), json!([card("UTF-8")]));
}

#[test]
fn test_config_case_is_ignored_but_text_must_be_uppercase() {
    assert_eq!(content("ENG-1", &["eng"]), json!([card("ENG-1")]));
    assert_eq!(content("ENG-1", &[" Eng "]), json!([card("ENG-1")]));
    assert_eq!(content("eng-1", &["eng"]), json!([text("eng-1")]));
    assert_eq!(content("ENG-1", &[""]), json!([text("ENG-1")]));
}

#[test]
fn test_browse_urls_link_whatever_the_project() {
    let url = "https://acme.atlassian.net/browse/DATA-7";
    assert_eq!(content(url, &["ENG"]), json!([card_url(url)]));
    assert_eq!(content(url, &[]), json!([card_url(url)]));
    assert_eq!(
        content("http://ACME.atlassian.net/browse/UTF-8?x=1", &[]),
        json!([card_url("https://acme.atlassian.net/browse/UTF-8?x=1")])
    );
    let other = "https://other.atlassian.net/browse/ENG-1";
    assert_eq!(content(other, &["ENG"]), json!([text(other)]));
}
