# sovran_jira v1 review

Review date: 2026-12-12. Single full review round for PR #1 (draft), branch
`bsneed/v1`.

## Summary

`sovran_jira` is a sync, Tokio-free Jira Cloud MCP server. It has a terminal
install walkthrough, a 0600 token file, a markdown ↔ ADF converter on
pulldown-cmark, and seven `jira_*` tools behind a trait-based client with a
recording fake. Overall it is careful work. The token-file handling is solid,
the install walkthrough follows plan steps 1-5 closely, and the error mapping
and gate behaviour match the plan. The 373 tests are broad, and every one of
six targeted mutants I tried was killed.

The most important problem is in the converter. **It writes ADF that the
published ADF schema rejects** (R-01). Any heading, rule, table or nested
quote inside a blockquote fails, and so does any quote, heading, rule or table
inside a list item. Three entries in the repo's own round-trip corpus are
invalid, and they pass because the in-repo ADF checker is looser than the
schema (R-02). Two more Major issues follow:

- **R-03:** bare-key detection turns `UTF-8`, `SHA-256` and `ISO-8601` into
  smart links to issues that don't exist.
- **R-04:** the server loads the config and token once at start. The "rerun
  install, then try again" replies therefore can't work until the MCP client
  restarts the server.

## Scope and Evidence

- **Reviewed:** `main` = `5c7c9319d7c80eb318e4ee1a1e6f66fc54cf6353` (the plan
  only) through head `5b0d78bcf0a9f5f4ab81589b7303681dfc968f4d`, range
  `main...5b0d78b`, 19 commits, 111 files. The whole crate.
- **Uncommitted inputs:** none reviewed. `docs/loops/` is untracked and was
  not part of the review. This report is the only file added by the review.
- **Contract:** `docs/plans/v1.md`, plus the brief's scope list and
  constraints. The repo has no `AGENTS.md` or `REVIEW.md`. Out of scope and
  not flagged: the live suite, release workflow, Homebrew, crates.io and
  making the repo public.
- **Context limits:**
  - I could not contact a real Jira site, by design. Claims about what Jira
    accepts rest on the published ADF JSON schema
    (`@atlaskit/adf-schema` `dist/json-schema/v1/full.json`, fetched from
    unpkg) and on Jira's documented behaviour.
  - Web search was not available to me. The link-direction assessment (R-10)
    is from my own knowledge of Jira's implementation, not a fresh source.
  - I formed findings before reading the implementers' "known decisions" list
    closely. Those decisions were visible in the brief from the start.

### Commands run (all against the frozen head; target dir `…/R1/target`)

| Command | Result |
|---|---|
| `cargo test --locked` | 366 lib + 4 `tests/cli.rs` + 1 `tests/serve.rs` + 2 doc = **373 passed, 0 failed** |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` | clean |
| `cargo tree -e normal` (grep tokio/async/smol/futures/mio) | none. Direct deps: sml_mcps 0.7.4, serde, serde_json, toml 0.9, ureq 3.6 (rustls, gzip, json), pulldown-cmark 0.13 (no default features), rpassword 7. Each is justified in a `Cargo.toml` comment. |
| ADF schema validation (isolated copy + Python `jsonschema` against `full.json`) | targeted inputs 8/18 invalid; **repo corpus 3/112 invalid**; fuzz 47/5000 invalid |
| ADF fuzz (40,000 random markdown strings, isolated copy) | **no panics**. 1,164 inputs are not a fixed point after one round trip (577 excluding NBSP-only cases) |
| Mutation probes (isolated copy, one at a time) | link-end swap, dropped `orderBy`, token mode check loosened to `0o007`, parent read-back accepting any parent, `Retry-After` cap removed, `code` combined with other marks: **6/6 killed** |
| `serve` with a config pointing at a blackholed address (`https://10.255.255.1`), temp HOME | `initialize` answered after **10.0 s** (connect timeout). Process killed and reaped; no stray process. |
| `git grep` for attribution and employer strings | only "Claude Code" as an MCP client name (plan and tests); no attribution, nothing employer-specific |

`install` and `uninstall` were not run (they edit real client configs). Their
logic was reviewed through code and the unit tests, which drive them over
`BufRead`/`Write` with `FakeJira`. Every probe ran in an isolated
`git archive` copy, and the scratch space was removed afterwards (target dir
kept).

## Checklist Results

### 1. Panic & Crash Paths

No issues found. Scope: every `unwrap`/`expect`/index/slice in `src/`.

- `Request::new`'s assert is reachable only with validated keys
  (`args::issue_key`/`project_key`).
- `account.rs:83 unreachable!` is guarded by `Prompt::token`'s contract.
- `summary::when` indexes byte 10 only after `get(11..16)` succeeded.
- `smart_links::split_scheme` compares bytes before slicing.
- `unpad_marks` slices at `trim` boundaries.

The 40k-input fuzz produced no panic. `from_adf` depth caps (48/32/16) were
exercised by the repo's 2,000-deep tests.

### 2. Concurrency & Thread Safety

No issues found. One process per client. `Client` is `Arc`-shared with no
mutable state, and `FakeJira`'s mutex is test-only and never held across I/O.
The one blocking-in-a-hot-path concern is R-05: the startup network call runs
before `initialize` is read.

### 3. Resource Management

No issues found. Temp files are removed on every failure path in
`write_atomic`, covered by tests that fail at rename. The response body is
bounded by ureq's default read limit. The serve integration test reaps its
child (but see R-14 for `tests/cli.rs`).

### 4. Error Handling & System Boundaries

- **401:** returns `TOKEN_REJECTED` as a non-error result.
- **403/404/other:** report Jira's `errorMessages`/`errors` under an action
  prefix.
- **429:** waits once (capped at 60 s), then reports.
- **Non-JSON error bodies:** kept as a 200-char snippet.

All of these are tested. The decisions to gate a loose token at serve time
with the chmod fix rather than "not set up", and to reject out-of-range limits
rather than clamp them, are sound.

Findings: R-04 (the gate and 401 replies promise a fix that a running server
can't see), R-15.

### 5. Input Validation & Security

Token file security holds:

- The temp file is created with `O_EXCL`, so a pre-placed symlink at the temp
  name fails the write.
- Its mode is set at open and again with `fchmod` before any write.
- The file is fsynced, then renamed.
- The directory is created `0700` and tightened if loose.
- On read, a token with any group or other bit is refused, with a `chmod 600`
  message.
- The token is never in `Debug`, errors or output (`Credentials` has a custom
  `Debug`; the tests assert absence).
- ureq 3 does not forward `Authorization` across redirects by default.
- Install upgrades `http://` to `https://`.

There is a small time-of-check gap: `secret::read` stats, then opens by path.
It is not exploitable without write access to the 0700 directory, so it is
not a finding. Issue and project keys are validated before they go into URL
paths, so there is no path injection.

Findings: R-15 (hand-edited `http://` site in config).

### 6. Semantic Correctness

R-01, R-03, R-04, R-06, R-07, R-08, R-09, R-10, R-11.

### 7. Architecture & Design

Clean layering: transport trait → `Client` (retry and mapping) → typed calls
and resolvers → tools through one `run` gate. Setup and health share
`Connect`. The layout deviates slightly from the plan (`health/mod.rs`, extra
`jira/` files), which is fine. Files are ≤308 lines; the two over 300 are
within "about 300".

Findings: R-05 (startup network call in the initialize path), R-09.

### 8. Test Quality

Coverage of the plan's setup paths is complete: a URL table, unreachable,
non-Cloud, 401 retries and the 3-try limit, wrong account, project by key,
name, ambiguous and missing, permission warnings, rerun defaults, and
decline/EOF writing nothing. The gate is tested per tool with no request
made. Mutants were killed.

Findings: R-02 (the ADF validity oracle is wrong, so invalid output passes),
R-12 (fixtures aren't real Jira data, contrary to the plan), R-14. Missing
tests are listed under each bug finding.

### 9. Code Organization

No issues found beyond the nits. Naming and module docs are consistent and
unusually clear. There is no dead code or stale TODOs.

## Findings

### Bugs

**R-01 — Major — markdown → ADF emits schema-invalid nesting**
`src/adf/frames.rs:67,74`, `src/adf/to_adf.rs:79,89-92`

- **Requirement:** Plan, "Markdown and ADF": markdown → ADF "for everything
  written". The result must be a document Jira accepts.
- **What the schema allows:** `blockquote.content` may hold only
  paragraph/orderedList/bulletList/codeBlock/media/extension. `listItem`
  allows paragraph/lists/taskList/codeBlock/media/extension.
- **What the converter emits:** headings, rules, tables and nested
  blockquotes inside `blockquote`, and blockquotes, headings, rules and tables
  inside `listItem`.
- **Reproduced:** `> # Note`, `> ---`, `> > nested`, `- > quote`,
  `- a\n\n  # h`, and the corpus entries `"- > quote in list"`,
  `"> outer\n>\n> > inner"` and `"- | in | list |…"` all fail
  `Draft4Validator(full.json)`.
- **Failure scenario:** An agent calls `jira_comment` with
  `"> ## Heads up\n> deploy is frozen"` (a common LLM idiom). Jira v3
  validates ADF bodies and answers 400, so the comment is never posted. The
  same applies to create and edit. Not verified against a live site.
- **Fix:** Normalise when closing a `BlockQuote` or `Item` frame:
  - heading → paragraph whose text carries `strong`;
  - nested blockquote → splice its children into the parent;
  - rule → drop it, or emit a `---` text paragraph;
  - table inside a quote or item → close the container and emit the table at
    the nearest level that allows it, or render rows as paragraphs.

  Pin each case with a test using the corrected checker (R-02).

**R-03 — Major — bare-key smart links fire on ordinary technical tokens**
`src/adf/smart_links.rs:102-112,190-207`

- **Requirement:** Plan: "Bare issue keys … → `inlineCard`". `UTF-8` is not
  an issue key.
- **Reproduced:** `"Uses UTF-8 and SHA-256, see ISO-8601 and COVID-19."`
  produces four `inlineCard`s to `https://acme.atlassian.net/browse/UTF-8`
  and so on.
- **Failure scenario:** A description mentioning `UTF-8`, `SHA-256`, `GPT-4`
  or `HTTP-2` (routine in engineering text) renders in Jira as broken
  "issue not found" cards instead of the words.
- **Fix:** Only link keys whose project prefix is one of `config.projects`.
  Optionally also allow the site's known projects fetched at start. Keep
  browse URLs on the site always linked. Thread the key set into
  `markdown_to_adf` next to `site`. Add negative tests (`UTF-8`, `SHA-256`)
  and a positive test for a configured key.

**R-04 — Major — config and token are read once, so the "rerun install, then
try again" replies can't come true**
`src/server.rs:44`, `src/server/context.rs:52-81`,
`src/tools/mod.rs:96-101,119-122`

- **Requirement:** Plan, "When nothing is configured": the 401 reply says
  "rerunning `sovran_jira install` replaces it". The gate text says "run
  sovran_jira install … then try again".
- **What happens:** `AppContext::load` runs once in `serve`. Rerunning install
  rewrites the files on disk, but the running server keeps the old token, or
  keeps its `Gated` state.
- **Failure scenario:** After a year the token expires and every call returns
  `TOKEN_REJECTED`. The user runs install with a new token, the agent tries
  again, and gets `TOKEN_REJECTED` again until the client restarts the
  server. The same happens to a server started before the config existed.
- **Fix:** Load config and token at the start of each tool call. That is two
  small file reads, and keeps the gate and the 401 reply honest. Or, more
  narrowly, reload when the context is `Gated` and when a call hits 401,
  retrying once with the new token. Test: build the context from temp `Paths`
  with no files, write config and token, call a tool, and assert the request
  is made with the new credentials. The startup `instructions` can stay
  as-is.

**R-05 — Minor — the startup name lookup blocks `initialize` for up to 30 s**
`src/server.rs:44-45`, `src/server/instructions.rs:30-45`,
`src/jira/http.rs:13-16`

- **Implementer decision assessed:** fetching project names once at serve
  start via `project/search?keys=…` with a fallback to keys. The request
  shape and fallback are right, and skipping the 429 wait is right.
- **The problem:** the call uses the full `CONNECT_TIMEOUT` (10 s) and
  `CALL_TIMEOUT` (30 s), and runs before stdin is read.
- **Measured:** with the site blackholed, `initialize` was answered after
  10.0 s. If TCP connects and the response then stalls, it can take up to
  30 s.
- **Failure scenario:** off-VPN, or behind a firewall that drops packets (the
  exact case the plan names for step 1), every client session start waits
  10-30 s for the server. With a short client init timeout, the server can
  fail to load at all, which defeats the "always start and explain" gate
  design.
- **Fix:** give this one call its own `HttpJira` with a short global timeout
  (about 2-3 s connect and total), and test that the timeout used is the
  short one.

**R-06 — Minor — numeric issue IDs are accepted, then the read-back calls a
successful write a failure**
`src/tools/args.rs:37-50`, `src/tools/create.rs:99-101,167`,
`src/tools/link.rs:71-74,134`

- `issue_key` accepts all-digit IDs. `confirm_parent` compares
  `found.key == parent`, and link `confirm` compares `other.key == to`.
  Jira's read-back always returns keys.
- **Failure scenario:** `jira_create {parent: "10042"}` creates the sub-task
  under ENG-7 (id 10042), then reports "Jira shows its parent as ENG-7
  instead of 10042". `jira_link {to: "10042"}` reports "shows no link". The
  self-link guard (`from == to`) also misses an ID/key pair for the same
  issue.
- **Fix:** accept only keys for `parent`/`from`/`to`, or compare by ID too
  (`IssueRef` carries `id`). Add tests for both tools.

**R-07 — Minor — a single fuzzy user match is assigned silently**
`src/jira/resolve/assignee.rs:57-62`, `src/tools/create.rs:151`,
`src/tools/edit.rs:112`

- `user/search?query=` is a prefix/substring search. `pick_user` takes a
  lone result without checking it matches, and neither tool's output names
  the person assigned.
- **Failure scenario:** `assignee: "Ann"` with only "Annika Berg" matching
  assigns Annika, and the agent sees just "Updated ENG-4: assignee."
- The plan's "more than one match is an error" is followed. Taking an exact
  match from among several is a reasonable refinement, not a finding.
- **Fix:** require an exact display-name or email match for a lone result
  too, or echo the resolved display name in the success text
  ("assigned to Annika Berg"). Add a test.

**R-08 — Minor — install's project lookup reads only the first page**
`src/jira/api.rs:31-36`, `src/setup/projects.rs:78-86`

- `project/search?query=` returns up to 50 results ordered by key, and only
  page 1 is read.
- **Failure scenario:** on a site with many projects, entering `OPS` matches
  50+ projects by name or key. The project whose key is `OPS` may not be on
  page 1, so it isn't found as an exact key, and the "which one?" list may
  not contain it.
- **Fix:** look up the exact key first with `project/search?keys=<ENTRY>` (or
  `GET /project/{key}`), then fall back to `query`. Add a test where the
  exact key is absent from the query page.

**R-09 — Minor (owner decision) — `parent` refuses non-sub-task children**
`src/jira/resolve/issue_type.rs:63-69`

- **Implementer decision assessed:** the sub-task type rules. They match the
  plan's wording ("With `parent`, creates a sub-task"). However, Jira Cloud's
  `parent` field also makes a Story or Task a child of an Epic.
- **Failure scenario:** `jira_create {type: "Story", parent: "ENG-1"}` (ENG-1
  an Epic) is refused with "isn't a sub-task type", although Jira would
  accept it.
- **Suggestion:** keep the sub-task default when `type` is omitted. When a
  non-sub-task type is given with `parent`, send it and let `confirm_parent`
  verify. Recorded as a finding because the refusal blocks a valid
  operation. Whether to widen the plan is the owner's call.

**R-10 — Minor — link read-back is not an independent check; doc overstates
it**
`src/jira/resolve.rs:140-173`, `src/tools/link.rs:121-141`

**Is `link_ends` the right default?** Yes, to my knowledge. Jira's REST
create treats `inwardIssue` as the link's source, so
`{inwardIssue: A, outwardIssue: B, type: Blocks}` reads "A blocks B". On A,
that link appears with `outwardIssue: B`. The implemented mapping (outward
phrase → `inwardIssue = from`) and `reading` both match that. This is
unverified here (no live site, no web access), and the live suite remains
the pin.

**Is the read-back sound?** Only partly:

1. `reading` and `link_ends` come from the same reasoning. The read-back
   catches a wrong POST mapping. But if the model of the GET shape were wrong
   too, both would flip together and `confirm` would pass on a backwards
   link.
2. `confirm` accepts *any* matching link already on `from`. If the correct
   link existed before and the new POST went backwards, it still "confirms".

**Fix:** reword the `link_ends` doc ("catches a wrong create mapping; does
not prove the read model"). Read `from`'s link IDs before the POST and
confirm only on the new entry. Add a test for the pre-existing-link case.

**R-11 — Minor — the "fixed point after one round" claim is false**
`src/adf/mod.rs:26-27`, `src/adf/escape.rs:10-46`,
`src/adf/inline_md.rs:58-70,131-133`

- **Reproduced:** 1,164 of 40,000 fuzzed inputs change on the second round.
- **Realistic triggers:**
  1. A literal `!` right before a link (`Done![PR](https://x)`) renders as
     `![PR](…)`, re-parses as an image, and the `!` is lost on the next
     write.
  2. A paragraph whose only text is a non-breaking space renders as `""`:
     `char::is_whitespace`/`trim()` treat U+00A0 as whitespace, so the text
     is lost.
  3. A browse URL immediately followed by marked text loses its card.
- **Fix:** escape `!` when the next item opens a link. Trim only ASCII
  space and tab where markdown would. Add a seeded fuzz round-trip test to
  the suite, so the claim is either enforced or narrowed to "for the
  supported constructs".

**R-15 — Nit — a hand-edited `http://` site sends Basic auth in clear**
`src/config.rs:134-145`

Install upgrades to https, but `Config::validate` accepts any `site`. Add an
`https://` check to `validate` (load and save) with a test.

**R-16 — Nit — failed first save leaves `~/.sovran` behind**
`src/setup/walkthrough.rs:146-151`

`ensure_dir` creates parents recursively, but rollback removes only
`~/.sovran/jira`. This is harmless, and contrary to "nothing changed".
Remove the created parent too, or note it.

### Test gaps and test quality

**R-02 — Major — the in-repo ADF validity checker is looser than the schema
it claims to enforce**
`src/adf/tests/mod.rs:70-137` (notably `94-106`), corpus
`src/adf/tests/round_trip.rs:92,112,124`

- **The claim:** the doc says it checks "the schema rules Jira enforces".
- **What it does:** it recurses into any block under `blockquote`/`listItem`.
  The corpus therefore pins three invalid documents as passing, and every
  converter test inherits a wrong oracle. This is why R-01 shipped green.
- **Fix:** encode the schema's allowed-children sets per node (blockquote,
  listItem, tableCell/tableHeader, doc). Remove the now-invalid
  expectations, or keep the inputs with the normalised outputs once R-01 is
  fixed. Consider a test that checks every corpus and fuzz output against
  the vendored schema's content rules.

**R-12 — Minor — ADF fixtures aren't real Jira data**
`tests/fixtures/adf/README.md`

- **Requirement:** Plan, Testing: "fixtures of real descriptions pulled from
  Jira".
- **Actual:** the README says they are hand-built from the structure
  reference. That is disclosed, but it is a plan deviation. Real payloads
  carry shapes the hand-built ones may miss (`mediaInline`, `extension`,
  `layoutSection`, `nestedExpand` in tables, emoji `id`s).
- **Fix:** replace them with sanitised real payloads when the live suite
  lands, and track that as a todo.

**R-13 — Nit — health reports the wrong mode**
`src/health/mod.rs:113`

Health prints "(mode 0600)" for any accepted mode, including 0400. Print the
actual mode.

**R-14 — Nit — CLI serve test has no deadline**
`tests/cli.rs:57-108`

`read_line` and `child.wait()` have no deadline, so a regression that hangs
`serve` wedges CI. Reuse the deadline-and-reaper pattern from
`tests/serve.rs`.

## Severity Summary

- **Critical:** none.
- **Major:**
  - R-01 `src/adf/frames.rs:67,74` / `to_adf.rs:79,89-92`
  - R-02 `src/adf/tests/mod.rs:94-106`
  - R-03 `src/adf/smart_links.rs:102-112`
  - R-04 `src/server.rs:44` / `server/context.rs:52-81`
- **Minor:**
  - R-05 `src/server/instructions.rs:30-45`
  - R-06 `src/tools/create.rs:167`, `link.rs:134`
  - R-07 `src/jira/resolve/assignee.rs:62`
  - R-08 `src/setup/projects.rs:78-86`
  - R-09 `src/jira/resolve/issue_type.rs:63-69`
  - R-10 `src/jira/resolve.rs:140-173`, `tools/link.rs:121-141`
  - R-11 `src/adf/escape.rs`, `inline_md.rs`
  - R-12 `tests/fixtures/adf/README.md`
- **Nit:**
  - R-13 `src/health/mod.rs:113`
  - R-14 `tests/cli.rs:57-108`
  - R-15 `src/config.rs:134-145`
  - R-16 `src/setup/walkthrough.rs:146-151`

Total: 16 (0 critical, 4 major, 8 minor, 4 nit).

## Prior Finding Resolutions

Not applicable: first and only review round.

## Implementer decisions, assessed

| Decision | Verdict |
|---|---|
| Names fetched once at start via `project/search?keys=`, fallback to keys | Right shape and right fallback. Timeout too long (R-05). |
| Loose or unusable token/config at serve → non-error gate message with the fix | Agree. Better than sending the user to reinstall over a chmod. But see R-04: it can't clear without a restart. |
| Out-of-range limits rejected, not clamped | Agree; the schema bounds match. |
| Sub-task type rules | Plan-consistent, but over-restrictive (R-09). |
| `link_ends` mapping (outward phrase → `inwardIssue = from`) | Correct to the best of my knowledge. The read-back is weaker than its doc says (R-10). |
| Health fails only on config, token, `/myself` and default project | Agree. It matches "exits non-zero only on checks that would break a tool call". |
| Token read with rpassword | Agree. One small dependency, `/dev/tty`, terminal restored on every exit path, justified in `Cargo.toml`. |

## What's Done Well

- **`write_atomic`** gets file security right: `O_EXCL` temp file, mode set
  at open and again before any byte, fsync, rename, and cleanup on failure.
- **Save rollback**: if the config write fails after the token was written,
  the old token is put back. The `SaveFailed` path is the only "something
  changed" outcome, and it says so.
- **Walkthrough tests** cover EOF at every stage, decline, and rerun with
  Enter everywhere, each asserting nothing was written. Exactly the plan's
  list.
- **Testability**: one transport trait, one fake shared by tools, setup and
  health, and `Client::with_sleep`, so 429 waits are asserted rather than
  slept.
- **`from_adf` totality**: depth caps, no recursion on plain-text fallback,
  and malformed-input tables. No panics across 40k fuzz inputs.
- **Gate first, arguments second**: a tool that isn't set up sends nothing,
  whatever it is given.
- **Dependency discipline**: seven direct dependencies, each justified, no
  async runtime anywhere in the tree.
