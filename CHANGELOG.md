# Changelog

Before 1.0, versioning is `0.BREAKING.FEATUREORFIX`. Compatible additions and
fixes increment the last component; breaking changes increment the middle one
and reset the last to zero. A change counts as breaking by its effect on
existing users and their configs, not by its intent.

To release, set `version` in `Cargo.toml` and add its section here in the same
pull request, then run the Release workflow (`docs/release/setup.md`). The
workflow publishes this section as the GitHub release notes.

## 0.1.0

The first release: a Jira Cloud MCP server, set up with one command.

- `sovran_jira install` walks through setup in the terminal: the Jira site
  (trimmed from any pasted Jira link), the account email, a classic API token
  checked against Jira on the spot, and the projects you use, one of them the
  default. It then adds the server to Claude Desktop, Claude Code, Cursor,
  Windsurf, VS Code and Codex, or only the clients named with `--client`.
- Seven tools: `jira_search`, `jira_view`, `jira_create` (including sub-tasks
  and children of an Epic), `jira_edit`, `jira_comment`, `jira_link` and
  `jira_transition`.
- Descriptions and comments are written in markdown and converted to Jira's
  document format, and back again when reading. Issue keys from the configured
  projects become Jira links.
- `sovran_jira health` checks the settings, the token and each project;
  `sovran_jira uninstall` removes the server and, if asked, its settings.
- The token is kept in `~/.sovran/jira/token`, readable only by you, and is
  refused if other users can read it.
- Installed with Homebrew (`sovran-la/tap`) or `cargo install sovran_jira`.
