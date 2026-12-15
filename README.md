# sovran_jira

Jira Cloud for your AI assistant. `sovran_jira` is an
[MCP](https://modelcontextprotocol.io) server that lets Claude, Cursor, Codex
and other MCP clients search, read, create and update Jira issues. You set it up
once in a terminal, answering a few questions, and every MCP client on your
computer can use it.

- Works with **Jira Cloud** (`yourcompany.atlassian.net`). Jira Data Center and
  Server aren't supported.
- Runs on **macOS** and **Linux**.

## Why sovran_jira

There are plenty of ways to point an AI assistant at Jira. This one is built
around a few choices:

- **Any MCP client, not one assistant.** It's a standard MCP server, so
  Claude Desktop, Claude Code, Cursor, Codex, VS Code and Windsurf all get the
  same tools. Switch assistants and nothing needs porting.
- **One binary, nothing else to install.** No Python, Node, virtualenv or
  package registry to reach. Homebrew or Cargo puts a single executable on
  your machine, and that's all that runs.
- **Setup that checks itself.** One command asks a few questions, checks your
  token and every project before saving anything, and registers the server
  with each MCP client it finds. No environment variables in your shell
  profile, and no field IDs to look up.
- **Markdown that survives the trip.** What the assistant writes becomes valid
  Jira formatting, including nested lists, task lists, tables, code, quotes,
  rules, strikethrough and line breaks. What Jira holds comes back as
  markdown, and Jira-only blocks such as panels keep their text. It's tested
  against documents captured from real Jira, and a live suite runs every tool
  against a real site.
- **Careful with your account.** The token stays in a file only you can read,
  and the assistant never sees it. Deleting an issue or an attachment needs
  your confirmation in a dialog the assistant can't answer for you. It won't
  upload its own token file, even if told to.
- **Light on context.** Search returns one line per issue, an issue shows only
  the fields that are set, and raw JSON is there when the assistant asks for
  it.
- **Nothing phones home.** The only server it talks to is your Jira site. No
  telemetry.

It also leaves some things out on purpose. Sprints, story points and custom
fields are set up differently on every site, so supporting them means
configuration someone has to keep up; worklogs matter mostly to teams that
bill time. Jira Data Center and Server, and more than one site at once, are
out too. If your work depends on those, this isn't the tool for that part of
it.

## Install

### Homebrew

```sh
brew tap sovran-la/tap
brew trust sovran-la/tap
brew install sovran_jira
sovran_jira install
```

Homebrew won't install anything from a tap outside its own until you trust
that tap, which is what `brew trust` does. You only do it once, and it covers
other tools from the same tap.

Update later with `brew upgrade sovran_jira`.

### Cargo

If you have a Rust toolchain (1.88 or newer):

```sh
cargo install sovran_jira
sovran_jira install
```

## Set up

`sovran_jira install` walks you through setup in the terminal. It takes a
couple of minutes. Nothing is saved, and no MCP client is changed, until you
confirm at the end.

1. **Your Jira URL.** Paste any Jira link from your browser, such as a board
   or an issue. It's trimmed to the site, like `https://acme.atlassian.net`.
2. **Your email.** The one you sign in to Jira with.
3. **An API token.** The installer gives you the link to Atlassian's token page,
   <https://id.atlassian.com/manage-profile/security/api-tokens>. There:
   - make sure you're signed in as the same account you use for Jira,
   - press **Create API token**, *not* "Create API token with scopes",
   - pick the longest expiry offered,
   - copy the token and paste it back into the installer. It isn't shown as
     you type.

   The installer checks the token right away and shows who you're signed in
   as, so you can confirm it's the right account.
4. **Your projects.** The projects you use regularly, by key (`ENG`) or by
   name (`Engineering`), separated by commas. If you name more than one, you
   pick a default. The assistant uses the default when you don't name a
   project.
5. **A download folder.** Where attachments you ask the assistant to
   download are saved. Press Enter for `~/Downloads/sovran_jira`. Each
   issue's files go in a folder named after the issue, like
   `~/Downloads/sovran_jira/ENG-123/`.
6. **Confirm.** You see a summary of everything, plus the MCP clients found on
   your computer. Say yes and it's done.

Restart your MCP clients afterwards so they pick up the new server.

### Choosing which clients

By default, `install` adds `sovran_jira` to every MCP client it finds. To add
it to just one, name it:

```sh
sovran_jira install --client claude-code
```

The clients it knows are `claude-desktop`, `claude-code`, `cursor`,
`windsurf`, `vs-code` and `codex`. You can repeat `--client` to pick more than
one.

## Use it

Ask your assistant in plain language, for example:

- *"What's assigned to me in ENG that's still open?"*
- *"Show me ENG-123."*
- *"File a bug in ENG: the export button does nothing on Safari. Include the
  steps I just described."*
- *"Add a sub-task to ENG-123 for writing the tests."*
- *"Mark ENG-123 as blocking ENG-130."*
- *"Move ENG-123 to In Review."*
- *"Make ENG-123 high priority, due on the 15th of January."*
- *"Attach ~/Desktop/crash.log to ENG-123."*

| Tool | What it does |
|---|---|
| `jira_search` | Finds issues with a JQL query, one line per issue. |
| `jira_view` | Shows an issue: status, priority, assignee, parent, due date, components, fix versions, watchers, links, attachments, description and recent comments. |
| `jira_create` | Creates an issue from a markdown description, with a priority, due date, components and fix versions if you like. With a parent, it creates a sub-task, or a Story or Task under an Epic. |
| `jira_edit` | Changes the summary, description, assignee (or unassigns), labels, priority, due date, components or fix versions. |
| `jira_comment` | Adds a comment, written in markdown. |
| `jira_link` | Links two issues: "blocks", "relates to", "duplicates" and the like. |
| `jira_transition` | Moves an issue to a new status by name, or lists the statuses it can move to. |
| `jira_watch` | Lists an issue's watchers, or adds or removes one (you, by default). |
| `jira_attach` | Uploads a file from your computer to an issue, up to 25 MB. Never a file from sovran_jira's own config folder, where your token is kept. |
| `jira_attachment` | Lists an issue's attachments, downloads one (up to 100 MB) to your download folder, or deletes one. |
| `jira_delete` | Deletes an issue, and its sub-tasks only if asked. |

Descriptions and comments are written in markdown and converted to Jira's
format, so headings, lists, code blocks, tables and links all come through.
Issue keys from your configured projects become Jira links.

Each MCP client decides whether to ask you before the assistant uses a tool.
Reading doesn't change anything, but creating, editing, commenting, linking,
moving and attaching change your team's Jira, so you may want to keep the
approval prompts on.

Deleting an issue or an attachment always asks you, whatever the client's
settings: sovran_jira shows its own confirmation in your MCP client, naming
what will be deleted, and deletes nothing unless you confirm there. That
needs a client that can show such a dialog (MCP "form elicitation"). In a
client that can't, the assistant can't delete anything through sovran_jira;
it gives you the issue's link so you can delete it in Jira yourself.

## Change settings

Run `sovran_jira install` again. Every question starts with your current
answer, so press Enter to keep it. That's also how you replace an expired
token, since Atlassian tokens last a year at most, or change your projects.

## Check that it works

```sh
sovran_jira health
```

This checks that your settings and token are in place, that Jira accepts the
token, and that each of your projects can be reached.

## Uninstall

```sh
sovran_jira uninstall
```

This removes `sovran_jira` from your MCP clients, then offers to delete its
settings and your token. If you installed with Homebrew, then run
`brew uninstall sovran_jira`. With Cargo, run `cargo uninstall sovran_jira`.
Attachments you downloaded stay in your download folder.

## Where things are kept

| File | Holds |
|---|---|
| `~/.sovran/jira/config.toml` | Your site, email, projects and `download_dir`. No secrets. |
| `~/.sovran/jira/token` | Your API token, readable only by you (mode `0600`). |
| `~/Downloads/sovran_jira/` | Attachments you download, one folder per issue. This is the default `download_dir`; install asks, and you can choose another folder. A setup from 0.1, which has no `download_dir`, uses this one. |

`sovran_jira` refuses to use a token file that other users can read, the same
way `ssh` refuses a key that's too open. If that happens, it tells you the
`chmod` command that fixes it.

## Troubleshooting

When something is wrong, the assistant tells you what to do, and
`sovran_jira health` says the same from the terminal.

- **It says sovran_jira isn't set up on this computer**: run
  `sovran_jira install`.
- **It says Jira rejected the token, or to rerun install**: the token has
  expired or was revoked. Make a new one and run `sovran_jira install` again.
- **It says sign-in is locked behind a CAPTCHA**: Atlassian locks an account
  after too many failed sign-ins. Sign in to your Jira site once in a browser
  to clear it, then try again. The token itself may be fine.
- **The site isn't reachable during install**: your Jira may only be reachable
  on a VPN or a company network. Connect to it first.
- **The assistant doesn't see the tools**: restart the MCP client after
  installing.

## For developers

- [`docs/plans/v1.md`](docs/plans/v1.md): the design.
- [`docs/live-tests.md`](docs/live-tests.md): the opt-in test suite that runs
  against a real Jira Cloud site.
- [`docs/release/setup.md`](docs/release/setup.md): how releases and the
  Homebrew formula are made.

```sh
cargo test                  # offline: every test runs against a fake Jira
cargo test --test live      # live: needs the SOVRAN_JIRA_LIVE_* variables
```

## License

MIT. See [LICENSE.md](LICENSE.md).
