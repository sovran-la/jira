# Live tests

`tests/live/` is an opt-in suite that runs every `jira_*` tool against a
real Jira Cloud project. It is the only thing that pins how real Jira
behaves: link direction, transitions, what a wrong token looks like, and
how Jira stores the ADF we send. Run it before every release.

It goes through the same code the server does. It builds the real client
(`HttpJira` over `ureq`), wraps it in `AppContext::ready`, and calls each
tool's `call` with JSON arguments. Every outcome is checked by reading the
issue back from Jira, not only from the tool's reply.

## What it covers

| Module | Covers |
|---|---|
| `issues` | create: a plain Task; one with a markdown description; a sub-task under a parent; an Epic, then a Story under it. Then view, edit (summary, description, labels) and comment, each read back. |
| `links` | `blocks` and `is blocked by`, read from both issues' `issuelinks` and from `jira_view`. Repeating a link, in either phrasing, adds nothing. |
| `workflow` | Listing transitions matches Jira's own list. Moving by transition name, then by status name in another case, lands in that status. An unknown name lists the options and moves nothing. |
| `search` | One line per issue, `limit` and its "more match" note, extra `fields`, no matches. Jira's index lags writes, so it polls with a 90 s deadline. |
| `auth` | A wrong token: `myself()` is `Unauthorized`, and every tool returns the "rerun install" reply, not marked as an error, with nothing written: the summary, comments, links, status, watchers and attachments are unchanged, and the issue isn't deleted even with a user who says yes. |
| `fields` | Priority and due date on create, shown by view, changed and cleared by edit; `assignee: none` unassigns; an unknown priority lists the allowed ones; impossible due dates are refused. Components and fix versions are set and cleared where the project uses them, and refused with nothing written (on create, before the issue is made) where it doesn't. |
| `watch` | Removing, adding and listing the account's own watch, each read back from Jira's watcher list, and the "nothing changed" replies when it already was so. |
| `attachments` | Uploading a scratch file through a symlink (the reply names the real file), seeing it in view and the list, downloading it twice (`name (2).txt` the second time), and deleting it: refused without a dialog, kept when the user declines, gone when they say yes. An attachment ID from another issue is refused for download and delete. A file in a protected directory (the server protects its config directory) is refused, directly and through a symlink, and the issue gains no attachment. |
| `delete` | Refused without a dialog, kept when the user declines, deleted (then a 404) when they say yes. An issue with a sub-task is refused before asking unless `include_subtasks` is set, then both go. |
| `adf` | Markdown → our ADF → what Jira stores → markdown. It checks the result against the captured fixtures in `tests/fixtures/adf/live_*` (see that directory's README), including a list item whose first child is a list (`- - x`). |

What it pinned on Jira Cloud (2026-12):

- After "X blocks Y", X lists the link with `outwardIssue` Y. Y lists the
  same link ID with `inwardIssue` X.
- POSTing a link that already exists, in either phrasing, returns 201 and
  adds nothing, so `jira_link` says "Already linked".
- A wrong token gets a 401 only from `/myself`. Everywhere else Jira serves
  the request as an anonymous user, marked
  `X-Seraph-LoginReason: AUTHENTICATED_FAILED`. An issue read is then a 404
  "does not exist", and a search is a 200 with no issues. The client treats
  that header as a 401. Not seen live, and handled from what the header
  means: `AUTHENTICATION_DENIED` (sign-in locked behind a CAPTCHA) gets its
  own "sign in once in a browser" reply, and a 2xx to a write with a failed
  sign-in says Jira may have applied it anonymously.
- Jira stores the ADF it is sent, adding only an empty `attrs` to table
  cells. It accepts `- - x`.
- A team-managed project lists no `components` or `fixVersions` in its
  create or edit metadata, so `jira_create` and `jira_edit` refuse them
  before writing anything.

## Running it locally

It runs only when all four variables are set. If any one is unset or blank,
each test prints `skipping live test <name>: <VAR> is not set` and passes,
so a plain `cargo test` stays offline. No project is assumed.

| Variable | Value |
|---|---|
| `SOVRAN_JIRA_LIVE_SITE` | The site, e.g. `https://acme.atlassian.net` |
| `SOVRAN_JIRA_LIVE_EMAIL` | The Atlassian account email the token belongs to |
| `SOVRAN_JIRA_LIVE_TOKEN` | A classic (unscoped) API token for that account |
| `SOVRAN_JIRA_LIVE_PROJECT` | The key of a throwaway project the suite may write in |

The account needs permission to create, edit, link, transition and delete
issues in that project, and to add and delete attachments and watchers. The
project needs a sub-task type, `Epic` and `Story` types, and at least two
statuses its issues can move between.

To reuse an installed setup without putting the token on the command line
or in your shell history:

```sh
SOVRAN_JIRA_LIVE_SITE=https://acme.atlassian.net \
SOVRAN_JIRA_LIVE_EMAIL="$(sed -n 's/^email = "\(.*\)"/\1/p' ~/.sovran/jira/config.toml)" \
SOVRAN_JIRA_LIVE_TOKEN="$(cat ~/.sovran/jira/token)" \
SOVRAN_JIRA_LIVE_PROJECT=ENG \
cargo test --test live
```

`SOVRAN_JIRA_LIVE_CAPTURE=<dir>` makes the ADF test write fresh fixtures
instead of comparing (see `tests/fixtures/adf/README.md`).

## In GitHub Actions

`.github/workflows/live.yml` runs only the live target, and only when
started by hand (`workflow_dispatch`, no inputs). It reads four repository
secrets with the same names as the variables: `SOVRAN_JIRA_LIVE_SITE`,
`SOVRAN_JIRA_LIVE_EMAIL`, `SOVRAN_JIRA_LIVE_TOKEN` and
`SOVRAN_JIRA_LIVE_PROJECT`. If any is missing or blank, its first step fails
rather than letting every test skip, and the test step fails if any test
prints a `skipping live test` line. The regular CI workflow never sets them, so
the live tests skip there.

## Confirmations and local files

`jira_delete` and `jira_attachment`'s delete need the user to confirm in
the client's own dialog. The suite stands in for that user with
`support::Answer`: `unable` (a client with no dialog, what
`Live::call` uses), `no` (declines) or `yes`. Only `Live::call_answering`
with `yes` can delete, and the suite only does that to an issue the same
test created, or to an attachment the same test uploaded to it.

Each test gets its own `support::Scratch` folder under the system temp
directory: the files it uploads are written there, and `download_dir` points
at its `downloads/` folder. It is removed when the test ends, and the suite
reads and writes no other local files.

## Cleanup guarantee

Every issue the suite creates has a summary starting
`[sovran_jira live <run ID>] <test>:`. The run ID (`r<unix seconds>p<pid>`)
is unique to the process. Each test records an issue's key the moment the
create reply names it. Only `jira_create` replies are read for keys. If a
create's reply names no key (its read-back failed after the POST, or the
POST's response was lost), the test searches the project for this run's
issues for up to 90 s, records every one whose summary is exactly the one it
sent, and then fails. When the test ends, pass or panic, its guard
deletes exactly those issues, newest first, with `deleteSubtasks=true`. A
key that is already gone counts as deleted. A delete that fails fails the
test, unless the test is already failing; then the delete failure is printed
instead.

The suite never edits, links to, transitions, watches, attaches to or
deletes an issue it didn't create. Attachments go only on its own issues,
and go with them. Every search is limited to the project and the run ID, the
wrong-token test's included, so parallel tests, and parallel runs, don't see
each other's issues.

To check a project was left as found, count the issues any run left behind,
before and after:

```sh
cargo test --test live census -- --ignored --nocapture
```

It prints `census: N issue(s) match ...`, with their keys, and changes
nothing. Two things can still leave an issue behind: a test killed outright
(SIGKILL, a crash) can't run its guard, and a create that named no key and
didn't show up in search within 90 s isn't recorded (the test fails saying
so). The census finds what either left, and the run ID in each summary says
which run it was.
