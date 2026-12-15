//! The response shapes for an issue's attachments and watchers.

use super::types::User;
use serde::Deserialize;

/// One entry of an issue's `attachment` field, or of
/// `POST /rest/api/3/issue/{key}/attachments`' reply.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    /// Jira sends it as a string; a number is read too.
    #[serde(deserialize_with = "string_or_number")]
    pub id: String,
    #[serde(default)]
    pub filename: String,
    /// In bytes.
    pub size: Option<u64>,
    pub mime_type: Option<String>,
    pub created: Option<String>,
    pub author: Option<User>,
}

/// An issue's `watches` field: how many watch it, and whether the signed-in
/// account does.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watches {
    #[serde(default)]
    pub watch_count: u64,
    #[serde(default)]
    pub is_watching: bool,
}

/// `GET /rest/api/3/issue/{key}/watchers`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watchers {
    #[serde(default)]
    pub watch_count: u64,
    #[serde(default)]
    pub is_watching: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub watchers: Vec<User>,
}

impl Watchers {
    /// Whether the account `account_id` is among those listed.
    pub fn includes(&self, account_id: &str) -> bool {
        self.watchers
            .iter()
            .any(|user| user.account_id == account_id)
    }
}

fn string_or_number<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Id {
        Text(String),
        Number(u64),
    }
    Ok(match Id::deserialize(deserializer)? {
        Id::Text(text) => text,
        Id::Number(number) => number.to_string(),
    })
}

/// A field that may come as `null` as well as missing: either is
/// `T::default()`.
pub(crate) fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}
