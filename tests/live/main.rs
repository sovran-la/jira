//! The opt-in live suite: every tool against a real Jira Cloud project,
//! through the real client and the tools' own `call`, with each outcome read
//! back from Jira. It only runs when all of `SOVRAN_JIRA_LIVE_SITE`,
//! `SOVRAN_JIRA_LIVE_EMAIL`, `SOVRAN_JIRA_LIVE_TOKEN` and
//! `SOVRAN_JIRA_LIVE_PROJECT` are set; otherwise each test returns after a
//! one-line skip note, so plain `cargo test` stays offline.
//!
//! Every issue a test creates is tagged `[sovran_jira live <run ID>]` and
//! deleted by that test's [`support::Cleanup`] however the test ends. Local
//! files go only in that test's [`support::Scratch`] folder. See
//! `docs/live-tests.md`.

mod adf;
mod attachments;
mod auth;
mod census;
mod delete;
mod fields;
mod issues;
mod links;
mod search;
mod support;
mod watch;
mod workflow;
