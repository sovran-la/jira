//! # Sovran Jira MCP server
//!
//! Jira Cloud issues for MCP clients: search, view, create, edit, comment,
//! link and transition, over the REST API v3 with an email and API token.
//! `sovran_jira install` is the whole setup; see `docs/plans/v1.md`.
//!
//! ## Layout
//!
//! | module | job |
//! |---|---|
//! | [`config`] | `~/.sovran/jira/config.toml`, and where the rest of the state lives |
//! | [`secret`] | the API token file: read, write, delete, and its `0600` check |
//! | [`setup`] | the `install` walkthrough and the `uninstall` cleanup |
//! | [`health`] | what `health` checks, and how it says so |
//! | [`server`] | tool registration, and the stdio loop |
//! | [`jira`] | the REST client, response shapes, and name lookups |
//! | [`adf`] | markdown ↔ Atlassian Document Format |
//! | [`tools`] | the seven `jira_*` tools |

pub mod adf;
pub mod config;
pub mod health;
pub mod jira;
pub mod secret;
pub mod server;
pub mod setup;
pub mod tools;

/// What clients see in `initialize`.
pub const SERVER_NAME: &str = "sovran-jira";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The key `install` writes into MCP client configs, and so the name every
/// tool call is namespaced by.
pub const CLIENT_ENTRY_NAME: &str = "sovran_jira";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_version_is_the_package_version() {
        assert_eq!(SERVER_VERSION, "0.1.1");
    }

    #[test]
    fn test_the_entry_name_matches_the_binary() {
        // The plan names both `sovran_jira`; a mismatch would have users
        // typing one name and seeing another in their client.
        assert_eq!(CLIENT_ENTRY_NAME, "sovran_jira");
    }
}
