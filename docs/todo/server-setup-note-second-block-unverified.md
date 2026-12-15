# Unverified: do other clients show a reply's second text block to the model?

**Where:** `src/server.rs` and the setup-change note added in 0.1.1. After the
setup changes under a running server, the first successful tool reply carries
the current project list as a second `text` block in the result's `content`
array.

**What is unknown:** MCP defines a tool result's `content` as an array of
content blocks, so a client that follows the spec passes every block to the
model. Claude Code does. Nobody has checked Claude Desktop, Cursor, Windsurf,
VS Code or Codex. A client that shows only the first block would hide the note,
so its agent keeps using the project list from startup until it restarts.

**Trigger:** with the server running in one of those clients, change the
projects with `sovran_jira install`, then make one tool call and ask the agent
what the configured projects are.

**To settle it:** run that check in each client. If one drops the second block,
decide between putting the note in the same text block as the reply, and
reporting the client's behaviour upstream.
