# Server instructions stay stale after an install made while serving

**Where:** `src/server.rs` (`serve` → `startup_instructions`) and
`src/server/instructions.rs`.

**What is wrong:** the `instructions` sent at `initialize` are computed once
when `serve` starts. Tool calls now reread the config and token on every call
(review finding R-04), but the instructions don't. A server that started before
setup keeps telling the agent that sovran_jira isn't set up, and lists no
projects, even after the user runs install. Tool calls work; only the
`initialize` text is wrong.

**Trigger:** start an MCP client, then run `sovran_jira install` in a terminal
without restarting the client. The agent's instructions still say "not set up"
and carry no project keys or names. The agent may then tell the user to install
again, or fail to map "the SDK project" to a key.

**Fix:** MCP has no way to resend `instructions` without a new `initialize`.
Options: make the gate reply after install (or the first successful call in a
gated-at-start session) include the project list, or add a cheap tool or
resource that lists the configured projects. Pick one and test it.
