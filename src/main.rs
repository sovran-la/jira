//! `sovran_jira` - the command line.
//!
//! | command | what it does |
//! |---|---|
//! | `install` | walk through Jira setup, then add this server to every MCP client found |
//! | `uninstall` | take it back out, and offer to delete the config and token |
//! | `serve` | what a client runs: speak MCP on stdio until it hangs up |
//! | `health` | say whether the config, token and Jira site actually work |
//!
//! Each hook is one call into the library, so everything it does is testable
//! without a process.

use sml_mcps::cli::{Cli, ServerEntry};
use sovran_jira::{CLIENT_ENTRY_NAME, health, server, setup};
use std::process::ExitCode;

fn main() -> ExitCode {
    // No `with_auto_approve()`: each client's own approval prompts apply. See
    // "Out of scope for v1" in docs/plans/v1.md.
    Cli::new(ServerEntry::new(CLIENT_ENTRY_NAME, &["serve"]))
        .description("Jira Cloud for MCP clients - run `install` to set it up")
        .on_install(setup::install)
        .on_uninstall(setup::uninstall)
        .on_serve(server::serve)
        .on_health(health::run)
        .run()
}
