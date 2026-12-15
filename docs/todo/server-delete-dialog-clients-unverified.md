# Unverified: which clients show the delete confirmation

**Where:** `jira_delete` and `jira_attachment`'s `delete` action, through
`src/tools/confirm.rs`. Both ask for confirmation with MCP form elicitation
(`elicitation/create`). If the client didn't declare form elicitation, they
refuse and delete nothing.

**What is unknown:** the elicitation round trip is tested against the server
over stdio, and the live suite answers the dialog through its test seam. No
real MCP client has been checked. Nobody has confirmed which of Claude Desktop,
Claude Code, Cursor, Windsurf, VS Code and Codex declare form elicitation, show
the dialog with its message and `confirm` checkbox, and send back `accept`
with `confirm: true` when the user ticks it. In a client that doesn't declare
the capability, deletes always refuse. That is safe, but users of that client
can't delete through sovran_jira at all.

**Trigger:** in each client, ask the agent to delete an issue made for the
purpose.

**To settle it:** record for each client whether it refuses, shows the
dialog, and deletes only after the box is ticked and the form is accepted.
List the clients that work in the README.
