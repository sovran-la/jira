//! Tests for the markdown ↔ ADF converter, plus the helpers they share. Every
//! converted document is also checked by [`validity::assert_valid`], which
//! encodes the ADF schema's content rules.

mod card_forms;
mod card_neighbours;
mod emphasis;
mod emphasis_drops;
mod emphasis_fuzz;
mod emphasis_sweep;
mod fixed_point;
mod fixtures;
mod from_adf;
mod from_adf_extras;
mod generated;
mod labels;
mod link_cards;
mod malformed;
mod nesting;
mod round_trip;
mod smart_link_projects;
mod smart_links;
mod to_adf;
mod to_adf_inline;
mod validity;
mod validity_checker;

pub(super) use validity::assert_valid;

use serde_json::{Value, json};

use super::{adf_to_markdown, markdown_to_adf};

pub(super) const SITE: &str = "https://acme.atlassian.net";

/// The configured project keys the tests convert with.
pub(super) fn projects() -> Vec<String> {
    ["ENG", "OPS", "X1", "Y_Z"].map(String::from).to_vec()
}

/// Markdown → ADF content (the doc's `content` array), checked for validity.
pub(super) fn to_content(markdown: &str) -> Value {
    let doc = markdown_to_adf(markdown, SITE, &projects());
    assert_valid(&doc);
    doc["content"].clone()
}

/// ADF → markdown for a list of block nodes.
pub(super) fn from_content(content: Value) -> String {
    adf_to_markdown(&json!({"type": "doc", "version": 1, "content": content}))
}

/// A paragraph holding `inline`.
pub(super) fn para(inline: Value) -> Value {
    json!({"type": "paragraph", "content": inline})
}

pub(super) fn text(text: &str) -> Value {
    json!({"type": "text", "text": text})
}

pub(super) fn marked(text: &str, marks: Value) -> Value {
    json!({"type": "text", "text": text, "marks": marks})
}

pub(super) fn card(key: &str) -> Value {
    json!({"type": "inlineCard", "attrs": {"url": format!("{SITE}/browse/{key}")}})
}

/// Asserts markdown → ADF → markdown → ADF gives the first ADF again, and
/// that the markdown is a fixed point after the first pass.
pub(super) fn assert_round_trip(markdown: &str) {
    let first = markdown_to_adf(markdown, SITE, &projects());
    assert_valid(&first);
    let rendered = adf_to_markdown(&first);
    let second = markdown_to_adf(&rendered, SITE, &projects());
    assert_eq!(
        first, second,
        "ADF changed on round trip\n--- markdown ---\n{markdown}\n--- rendered ---\n{rendered}"
    );
    let again = adf_to_markdown(&second);
    assert_eq!(
        rendered, again,
        "markdown is not a fixed point for:\n{markdown}"
    );
}
