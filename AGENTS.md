# AGENTS.md

Standing rules for any agent working in this repository: implementers, code
reviewers and loop coordinators. A brief carries the task; this file carries
everything that holds for every task. Where a brief contradicts this file,
the brief is a mistake: stop and ask, don't treat it as an override. Code
reviewers also follow [`REVIEW.md`](REVIEW.md).

This repository is **public**. Everything you write into it is permanent.

## What sovran_jira is

A Jira Cloud [MCP](https://modelcontextprotocol.io) server, one Rust crate
(`sovran_jira`, binary and library). The user runs `sovran_jira install`
once in a terminal; it asks for the site, email, API token, projects and a
download folder, then registers the server with every MCP client it finds.
The clients then run `sovran_jira serve` over stdio and call the `jira_*`
tools: search, view, create, edit, comment, link, transition, watch, attach,
attachment and delete. Descriptions and comments are markdown on the tool
side and ADF (Atlassian Document Format) on the Jira side.

User-facing behaviour is in [`README.md`](README.md). The design is in
[`docs/plans/v1.md`](docs/plans/v1.md) and, for 0.2.0,
[`docs/plans/v0.2.md`](docs/plans/v0.2.md). Read the plan that covers your
change before making design decisions.

## Layout

| Path | What lives there |
|---|---|
| `src/lib.rs` | Module map, `SERVER_VERSION`, and the version-pin test |
| `src/main.rs` | The binary: hands the CLI to `sml_mcps` |
| `src/config.rs`, `src/config/` | `~/.sovran/jira/config.toml`, `Paths`, atomic writes (`fs.rs`), and `test_dir.rs` (`TestDir`) |
| `src/secret.rs` | The token file: read, write, delete, and its `0600` check |
| `src/setup/` | The `install` walkthrough (site, account, projects, downloads, save) and `uninstall` |
| `src/health/` | `sovran_jira health` |
| `src/server.rs`, `src/server/` | Tool registration, `AppContext` (`context.rs`), startup instructions, the stale-setup note |
| `src/jira/` | The REST layer: `Jira` transport trait, `HttpJira` (`http.rs`, blocking `ureq`), `Client` (retry, 401/429 and sign-in mapping), `FakeJira` (`fake.rs`, the recording fake every test uses), typed calls (`api.rs`, `issues.rs`, `attachments.rs`), name resolution (`resolve/`) |
| `src/adf/` | markdown ↔ ADF on `pulldown-cmark`; its own large test tree in `src/adf/tests/` |
| `src/tools/` | One file per `jira_*` tool, plus the gate (`gate.rs`), argument parsing (`args.rs`), the delete confirmation (`confirm.rs`), the upload guard (`protect.rs`) and file handling (`files.rs`, `download.rs`). Tests in `src/tools/tests/` |
| `tests/cli.rs`, `tests/serve*.rs` | Integration tests that run the real binary against a stub, with a temp `HOME` (`tests/common/`) |
| `tests/live/` | The opt-in live suite against a real Jira Cloud project ([`docs/live-tests.md`](docs/live-tests.md)) |
| `tests/fixtures/adf/` | ADF fixtures, some captured from real Jira; see its `README.md` |
| `scripts/` | Release scripts (`package.sh`, `formula.sh`, `changelog_notes.sh`, `tap_auth.sh`, …) and their tests in `scripts/tests/` |
| `.github/workflows/` | `ci.yml` (every PR), `live.yml` and `release.yml` (both run by hand) |
| `docs/plans/` | The design, one plan per release line |
| `docs/reviews/` | Past review reports. Written once, never amended |
| `docs/todo/` | Real bugs and open questions found outside a PR's scope, one file each |
| `docs/release/` | Release setup and the Homebrew path write-up |
| `docs/loops/` | Coordinator scratch space (review rounds, state). Git-ignored; never commit it |

A todo is `docs/todo/<area>-<slug>.md` with **Where**, **What is unknown**
(or what is wrong), **Trigger** where there is one, and **To settle it**.
Copy the shape of an existing one. A PR that resolves a todo deletes it.

## Build, lint, test

CI (`.github/workflows/ci.yml`) runs these on `ubuntu-latest` and
`macos-latest`. Run all of them before every commit; all must pass.

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
shellcheck scripts/*.sh scripts/tests/*.sh     # when scripts/ changes
scripts/tests/test_release_scripts.sh          # when scripts/ changes
```

The MSRV is **1.88** (`rust-version` in `Cargo.toml`; the README promises
it). The code uses let-chains, which 1.88 stabilised for edition 2024. CI
builds on stable only, so check the MSRV yourself when you touch syntax or
dependencies:

```sh
cargo +1.88 check --all-targets --locked
```

`cargo test` is offline: everything runs against `FakeJira` or a local stub.

### The live suite

`cargo test --test live` runs every tool against a real Jira Cloud project.
It creates, links, transitions and deletes its own issues there. It runs only
when all four `SOVRAN_JIRA_LIVE_SITE`, `_EMAIL`, `_TOKEN` and `_PROJECT` are
set; otherwise each test prints `skipping live test …` and passes. Coverage,
the cleanup guarantee and the census are in
[`docs/live-tests.md`](docs/live-tests.md).

- **Don't run it unless your brief says to.** It writes to a real site.
- **Credentials never pass through you.** Locally, the variables are filled
  from the installed setup with command substitution, so the token goes from
  the `0600` file into the process environment without being typed, printed
  or logged (the snippet is in `docs/live-tests.md`). Never `echo`, `cat` to
  the terminal, `env`, `set -x` or otherwise display it, and never ask for
  it in chat. In CI, `live.yml` reads four repository secrets of the same
  names; run it with `gh workflow run live.yml --repo sovran-la/jira` when
  told to.
- If you add a live test, it must only touch issues it created, record each
  key the moment the create reply names it, and keep every search scoped to
  the run ID.

## Versioning and release

The rule, as `CHANGELOG.md` states it: before 1.0, versioning is
`0.BREAKING.FEATUREORFIX`. Compatible additions and fixes increment the last
component; breaking changes increment the middle one and reset the last to
zero. A change counts as breaking by its effect on existing users, their
configs, **and code that uses the crate as a library**, not by its intent.
Adding a field to a public struct with all-`pub` fields (such as
`config::Config`) breaks struct literals, so it is breaking.

- A change that ships is released by one PR that sets `version` in
  `Cargo.toml`, updates the pin in `src/lib.rs`
  (`test_the_version_is_the_package_version`), and adds a `## <version>`
  section to `CHANGELOG.md`, all together. `Cargo.lock` follows. Only bump
  when the brief says the PR is a release; an unreleased version already in
  `Cargo.toml` takes further changes under its existing section.
- CHANGELOG sections are user-facing: what changed for someone using the
  tool, then a line for library users when public types change. The release
  workflow publishes the section verbatim as the GitHub release notes.
- Releases run from `.github/workflows/release.yml`, dispatched by hand and
  only on `main`. It verifies the tag and notes, builds four targets,
  publishes to crates.io, tags, creates the GitHub release and updates the
  Homebrew tap. See [`docs/release/setup.md`](docs/release/setup.md).
- **Agents never release.** Don't dispatch `release.yml`, push tags, run
  `cargo publish`, create GitHub releases or write to `sovran-la/homebrew-tap`.

## Hard rules

Each rule has its reason. If a task seems to need breaking one, stop and ask.

1. **Sync, on `sml_mcps`. Never add Tokio.** The server is a blocking stdio
   loop on `sml_mcps`, HTTP is blocking `ureq`. Tokio is a large dependency
   that spreads `async` through every caller for problems threads and
   channels already solve. If async is ever genuinely needed, use `smol`,
   and justify it first. Every dependency in `Cargo.toml` carries a comment
   saying why it is there; a new one needs the same, and a crate that buys
   one small function is not justified.
2. **Files stay under ~300 lines; split by concern.** Large files are hard
   to navigate and review. Split tests the way `src/tools/tests/` does
   (`attach_protect.rs`, `attach_protect_links.rs`, …), not by line count.
   A file already over the limit (`src/adf/from_adf.rs`, `docs/plans/v1.md`)
   must not grow.
3. **Exhaustive tests for every behaviour change.** Edge cases, error
   paths, and the success path too: a guard that refuses everything also
   "never lets the bad thing through". A bug fix starts with a regression
   test that fails for the reported reason. Each test must fail when the
   code it covers is broken; reviews here check that with mutants.
   - Unit tests never touch the real `~/.sovran/jira` or `~/Downloads`. Use
     `TestDir` (`src/config/test_dir.rs`) and its `paths()` for config and
     token files, `home_for` in `src/setup/tests/mod.rs` for walkthroughs,
     `TempHome` (`tests/common/mod.rs`) for the binary, and give a
     `download_dir` (a `cfg(test)` assert in `src/tools/download.rs`
     enforces it).
   - An `AppContext::ready` context protects no directory: add the test's
     config directory with `AppContext::protecting` when the test involves
     `jira_attach`. `AppContext::from_paths` protects its own.
   - Never mutate the process environment in tests; pass `HOME` to child
     processes with `Command::env`.
   - Tests that could hang (FIFOs, child processes) need a deadline, as
     `tests/common` and the FIFO tests have.
4. **The API token is never printed, logged, committed, or passed through
   chat or agent output.** It lives only in `~/.sovran/jira/token`, mode
   `0600`, in a `0700` directory, written by `write_atomic`. Types that hold
   it have no derived `Debug` (`Credentials` has a redacting one), errors
   never carry the auth header, and tests assert its absence. Keep all of
   that true. No keychain, no environment variable as a token source in the
   product.
5. **Jira Cloud only, plain API tokens only, one site.** No Data Center or
   Server, no OAuth or scoped tokens, no multi-site configs
   (`docs/plans/v1.md`, "Out of scope for v1"). Sprints, story points, custom
   fields and worklogs are permanently out of scope ("Never in scope" in
   `docs/plans/v0.2.md`): sites configure the first three differently, so
   no one shape works everywhere, and worklogs only matter to teams that
   bill hours. Don't add them, even partially.
6. **Deletes need the user's own confirmation.** `jira_delete` and
   `jira_attachment`'s delete ask through MCP form elicitation
   (`src/tools/confirm.rs`). Only an accepted form with `confirm: true`
   deletes. There is no fallback when the client can't elicit: the tool
   refuses and gives the browse link. Never add a `confirm` argument or any
   other way for the model to answer for the user.
7. **`jira_attach` refuses files in the config directory**
   (`src/tools/protect.rs`): by canonical path, and on Unix by device and
   inode against the directory and each entry, before any byte is read.
   This is what stops a prompt-injected agent uploading the token. Don't
   weaken, reorder or bypass it; anything that reads a local file to send
   it goes through `read_file` in `src/tools/attach.rs`.
8. **Filter at the source.** Narrow with JQL and API parameters
   (`maxResults`, `orderBy`, `keys=`, `fields=`), not by fetching more and
   filtering in Rust. Over-fetching hides the real cost and breaks on large
   sites. `jira_view` asking Jira for the last N comments is the pattern.
9. **Nothing specific to any employer or company.** No company or product
   names, internal hosts, ticket IDs or coworkers anywhere: code, tests,
   fixtures, docs, commits, branch names. Examples use
   `https://acme.atlassian.net` and projects `ENG` and `OPS`.
10. **No AI attribution anywhere.** No `Co-Authored-By` trailers, "generated
    with" lines, session links, or statements that content was written by
    an AI, in commits, PR titles or bodies, comments, code or docs. If a
    tool adds one, remove it.
11. **Git and PRs.**
    - Branch as `bsneed/<description>`; never commit to `main`.
    - Commit meaningful units: one feature, fix or refactor per commit, with
      a message that says why. Don't amend or force-push unless told to.
    - PRs open as drafts and stay drafts until review is done. Implementers
      never mark a PR ready; the coordinator does. Nobody merges without the
      owner's say-so.
    - Report a PR as green only when every check on its head is final and
      passing (`gh pr checks <n> --repo sovran-la/jira`).
    - Don't edit `docs/reviews/`: a report records what a review said at the
      time. Record resolutions in the PR description.
    - Real bugs found outside your task's scope go to `docs/todo/`, not into
      the PR.

## Writing

Prose (docs, comments, CHANGELOG, tool descriptions, replies the tools
return) is plain and direct, and wrapped at about 80 columns like the rest
of the repo. Say what is true and no more: reviews here have repeatedly
caught docs that claimed "always" or "however the path reaches it" for code
that did less. When behaviour changes, update every place that describes
it: README, CHANGELOG, the plan, the tool's description, `docs/live-tests.md`.
