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
| `auth` | A wrong token: `myself()` is `Unauthorized`, and every tool returns the "rerun install" reply, not marked as an error, with nothing written. |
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
  that header as a 401.
- Jira stores the ADF it is sent, adding only an empty `attrs` to table
  cells. It accepts `- - x`.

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
issues in that project. The project needs a sub-task type, `Epic` and
`Story` types, and at least two statuses its issues can move between.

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
`SOVRAN_JIRA_LIVE_PROJECT`. If any is missing, its first step fails rather
than letting every test skip. The regular CI workflow never sets them, so
the live tests skip there.

## Cleanup guarantee

Every issue the suite creates has a summary starting
`[sovran_jira live <run ID>] <test>:`. The run ID (`r<unix seconds>p<pid>`)
is unique to the process. Each test records an issue's key the moment the
create reply names it. When the test ends, pass or panic, its guard
deletes exactly those issues, newest first, with `deleteSubtasks=true`. A
key that is already gone counts as deleted. A delete that fails fails the
test, unless the test is already failing; then the delete failure is printed
instead.

The suite never edits, links to, transitions or deletes an issue it didn't
create. Every search is limited to the project and the run ID, so parallel
tests, and parallel runs, don't see each other's issues.

To check a project was left as found, count the issues any run left behind,
before and after:

```sh
cargo test --test live census -- --ignored --nocapture
```

It prints `census: N issue(s) match ...`, with their keys, and changes
nothing. A test killed outright (SIGKILL, a crash) can't run its guard. The
census finds what it left, and the run ID in each summary says which run
it was.
