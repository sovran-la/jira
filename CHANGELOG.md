# Changelog

Before 1.0, versioning is `0.BREAKING.FEATUREORFIX`. Compatible additions and
fixes increment the last component; breaking changes increment the middle one
and reset the last to zero. A change counts as breaking by its effect on
existing users, their configs, and code that uses the crate as a library,
not by its intent.

To release, set `version` in `Cargo.toml` (and the version pinned in
`src/lib.rs`'s test) and add its section here in the same pull request, then
run the Release workflow (`docs/release/setup.md`). The workflow publishes
this section as the GitHub release notes.

## 0.2.0

New fields and tools: priority, due dates, components and fix versions,
watchers, attachments, and deleting issues. Your 0.1 setup keeps working as
it is; rerun `sovran_jira install` only if you want to choose where
downloaded attachments go.

- `jira_create` and `jira_edit` set the priority, due date, components and
  fix versions. Names are matched to what the issue's project offers, in any
  case, and a name that doesn't match lists the ones that do. A due date is a
  real calendar date like `2027-01-15`. On `jira_edit`, `none` clears the due
  date, an empty list clears components or fix versions, and `assignee: none`
  unassigns the issue.
- `jira_view` also shows the due date, components, fix versions, how many
  people are watching, and the attachments with their sizes and IDs, each
  only when there is one.
- `jira_watch` lists an issue's watchers, and adds or removes one (you, by
  default).
- `jira_attach` uploads a file from your computer to an issue, up to 25 MB.
  The path must be a full one, and the reply names the real file that was
  sent, after following any links. Files in sovran_jira's own config
  directory (`~/.sovran/jira`, where your API token is kept) are refused, so
  an assistant can't be talked into uploading your token. That covers links
  into the directory, `..`, other paths to the same file (macOS's
  `/System/Volumes/Data` form, or a hard link), and, when your token or
  config is itself a link to a file kept elsewhere, that file's own path. A
  copy of the token kept somewhere else is not recognized.
- `jira_attachment` lists an issue's attachments, downloads one (up to
  100 MB) into your download folder under the issue key, never replacing a
  file already there, or deletes one.
- `jira_delete` deletes an issue, and its sub-tasks only when asked to.
- Deleting an issue or an attachment always asks you first, in your MCP
  client's own confirmation dialog, naming what will go; the assistant can't
  answer for you. A client that can't show that dialog can't delete through
  sovran_jira, and you get a link to do it in Jira instead.
- `sovran_jira install` asks where downloaded attachments should go, offering
  `~/Downloads/sovran_jira`, and keeps the answer as `download_dir` in
  `~/.sovran/jira/config.toml`. A setup from 0.1, without it, uses that
  default.
- For code that uses the crate as a library: `config::Config`,
  `jira::Request`, `jira::issues::IssueFields` and `setup::Setup` gained
  fields, so struct literals of them need updating.

0.1.1 was never released on its own, so this release also ships its fixes,
listed under 0.1.1 in
[CHANGELOG.md](https://github.com/sovran-la/jira/blob/main/CHANGELOG.md).

## 0.1.1

Not released on its own; these changes first shipped in 0.2.0.

Fixes, and a faster server. Nothing to change in your setup.

- Running `sovran_jira install` while an MCP client already has the server
  running now reaches the agent too: the next tool reply lists your projects
  and default, where before the agent kept being told the server wasn't set
  up until the client restarted.
- Tool calls reuse their connection to Jira instead of opening a new one each
  time, so calls after the first are quicker. A new token or site is still
  picked up on the next call.
- Bold, italic and strikethrough shown by `jira_view` now survive being edited
  and written back. Some placements used to come back as stray `**` or `_`
  with the formatting lost. Where the converter finds no way to write a mark
  that reads back the same (bold on a lone `.` right after a word, for
  example), it leaves that mark off rather than showing stray symbols.
- A status lozenge or attachment shown as `[DONE]` or `[attachment: x.png]`
  and followed by text in parentheses no longer turns into a link when
  written back.
- The `jira_create`, `jira_edit` and `jira_comment` descriptions now say which
  issue keys become links: those of your configured projects, plus full Jira
  links to any issue.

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
