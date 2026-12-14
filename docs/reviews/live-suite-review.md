# Review: opt-in live suite, its workflow, and the live todos (W2, live-suite-20261214)

## Summary

The change adds an opt-in live suite (`tests/live/`) that drives every tool's
`call()` over the real `HttpJira` client, a `workflow_dispatch`-only Actions
workflow, two captured ADF fixtures with offline round-trip tests, offline
replays of observed link behaviour, and one product change: the client maps
`X-Seraph-LoginReason: AUTHENTICATED_FAILED` / `AUTHENTICATION_DENIED` to
`Unauthorized` whatever the status. Overall this is careful, well-tested
work: the gate, the drop guard, the run-ID scoping and the header mapping are
all sound in their main paths, and every offline check passes. The most
important finding is a hole in the cleanup invariant (LR-01): the wrong-token
test feeds *every* tool's reply, including a project-wide search, into the
key parser the guard deletes from, so a regression can make the suite delete
an issue it did not create. Two smaller leak paths (LR-02) and a collapsed
CAPTCHA failure mode (LR-03) follow. No critical or major defects in the
product code.

## Scope and Evidence

- **Date / work:** 2026-12-14, full (single-round) review of work item W2.
- **Repo / source state:** `/Users/bsneed/work/sovran.la/jira-live`, branch
  `bsneed/live-suite`.
  - Base `7c7417df69cd89920e0a3de4cb42de431c3a8ee3`, head
    `85ea7fab20957bb3819afc3a3d4d81c360243b5f`, range `7c7417d..85ea7fa`
    (commits 18fe8b5, 49e779f, 2ab110b, 85ea7fa).
  - Uncommitted inputs: none reviewed. The untracked `docs/loops/` directory
    was present and is not part of the change; it was not reviewed.
  - PR https://github.com/sovran-la/jira/pull/5: draft, open, `headRefOid`
    equals the reviewed head.
- **Contract:** `docs/plans/v1.md` (Testing → Live) plus the owner's brief
  (nine items, assessed at the end). No `REVIEW.md` / `AGENTS.md` exist.
- **Independence:** findings were formed from the code before the PR
  description was read; the description was compared afterwards.
- **Commands (all run against the reviewed checkout, no `SOVRAN_JIRA_LIVE_*`
  variables in the environment):**
  - `cargo fmt --all -- --check` → exit 0.
  - `cargo clippy --all-targets --all-features -- -D warnings` → exit 0.
  - `cargo test --all-features` → exit 0: lib 504 passed, cli 4, live target
    29 passed / 1 ignored (census), serve 2, doc 3.
- **Mutation probes** (in an isolated `git archive` copy, removed afterwards):
  - Remove the post-429 `login_failed` check → caught by
    `test_a_failed_login_after_the_429_wait_is_unauthorized`.
  - Remove the first `login_failed` check → 6 `login_tests` fail.
  - Only honour the header on non-2xx → 3 lib tests fail (the 200 cases).
  - Cleanup deletes oldest-first → `test_cleanup_deletes_newest_first_with_subtasks` fails.
  - Probe test: `created_key("OPS-3 | Task | To Do | Created OPS-9 by mistake")`
    returns `Some("OPS-9")`, and `created_key(r#"{"key":"OPS-77"}"#)` returns
    `Some("OPS-77")` — evidence for LR-01.
- **Not verified:** nothing was run against a live Jira site (by instruction).
  Every claim about what Jira Cloud does (link direction, repeat-link 201,
  the anonymous 404/200 with the login-reason header, ADF storage, `- - x`
  accepted) is taken from the code's own observations and the PR's report of
  six green live runs; provenance of the `live_*` fixtures cannot be proven
  offline. Whether any Jira Cloud site grants anonymous write permissions
  (LR-04) is not verified.
- **PR description vs. evidence:** the counts match what I reproduced (504 /
  4 / 2 / 3 / 29). One wording inaccuracy: "29 live tests that skip" — only 13
  of the 29 are live tests that skip; the other 16 are offline harness tests
  (`support::tests`, `env::tests`, `adf::tests`) that really run. This is a
  plus, not a problem, but the description should say so.

## Checklist Results

### 1. Panic & Crash Paths

No issues found. Checked every `unwrap`/index in the new code. The live tests
panic by design (that is how they fail). `replace_key` slices at
`find()`-returned byte offsets plus `from.len()`, which are always char
boundaries. `Cleanup::drop` avoids a double panic with
`std::thread::panicking()` and recovers poisoned locks. `login_failed` does no
indexing.

### 2. Concurrency & Thread Safety

No issues found. Scope: parallel `cargo test` threads in the live target. Each
test owns its `Live`, `Cleanup` and issues; `run_id()` is a `OnceLock`.
Searches are scoped by run ID plus a per-test word (`searchable`,
`nothingcarriesthisword`), and link tests assert exactly one link on issues
no other test touches. The workflow has a `concurrency` group so two CI runs
can't interleave; local-vs-CI collisions would need the same second and PID.
The 90 s polls block only their own test thread.

### 3. Resource Management

- **LR-02** (minor): issues can leak when a create succeeds on Jira but the
  reply carries no `Created KEY`.

Otherwise no issues: no unbounded collections, no temp files outside the
opt-in `SOVRAN_JIRA_LIVE_CAPTURE` path, no subprocesses.

### 4. Error Handling & System Boundaries

- **LR-03** (minor): `AUTHENTICATION_DENIED` (CAPTCHA lockout) is collapsed
  into the "replace your token" reply.
- **LR-04** (minor, plausible): a 2xx write that Jira performed anonymously is
  reported as "token rejected".

The 429 interaction is correct: a failed-login header on the first 429 stops
without sleeping, one on the retried response is still `Unauthorized`, and
both are tested. Health and install are unaffected in their normal paths:
both sign in through `/myself`, which already returned 401 for a wrong token,
and the project checks in `health` only run after a successful sign-in. No
false positive for a valid session: Jira sets `OK` when the credentials sign
in, and `AUTHORISATION_FAILED` (a permission problem) is correctly left to
the status (tested).

### 5. Input Validation & Security

- **LR-01** (minor, but against a hard invariant): the auth test can record and
  delete an issue the run didn't create.
- **LR-06** (nit): a whitespace-only secret passes the workflow's check, and
  every test then skips green.

Token handling is clean: `Env` and `Live` deliberately don't derive `Debug`,
`HttpJira` and `Client` don't either, panic messages print `Error`s (which
carry no auth header), the workflow echoes only variable names, and GitHub
masks the secrets anyway. The workflow has `permissions: contents: read`, runs
only on `workflow_dispatch`, and reads exactly the four named secrets. No new
dependencies (`Cargo.lock` unchanged); no Tokio/async; no employer-specific
strings in the diff.

### 6. Semantic Correctness

- LR-01 also makes `docs/live-tests.md:90-92` inaccurate ("Every search is
  limited to the project and the run ID"). The auth test searches
  `project = <P>` with no run-ID limit.
- LR-02 makes `docs/live-tests.md:101-104` incomplete: only SIGKILL/crash
  leaks are mentioned.

`link_ends` and the read-back now match the pinned observation, and the
offline replays (`link_observed.rs`) assert the exact POST bodies for both
phrasings. The fixtures' offline test asserts converter output equals
Jira's stored ADF minus the empty cell `attrs`, so it does detect converter
drift. One part of it can only detect fixture edits:
`test_jira_kept_a_list_item_that_starts_with_a_list` asserts on the
checked-in fixture, so it pins the observation, not the code. That is
acceptable as documentation of the observation.

### 7. Architecture & Design

No issues found. The header mapping lives in `Client::send`, the one choke
point every call (tools, setup, health, the cleanup guard) goes through, so it
is owned by the right component. The suite builds `AppContext::ready` and
calls each tool's `call()`, the same function `Tool::execute` delegates to;
it skips only the JSON-RPC framing, which is a reasonable line for "the same
code paths". `support::call` is a hand-kept name→tool map; a new tool panics
with "no tool X" rather than being silently skipped.

### 8. Test Quality

- **LR-05** (minor): the wrong-token test doesn't check that the
  `jira_transition … to: Done` call left the status unchanged.

The rest is strong. The header mapping has both sides covered: failing
reasons in any case or list position, `OK`, `AUTHORISATION_FAILED`, a
near-miss `AUTHENTICATED_FAILEDX`, no header, and both 429 orderings. The
mutation probes above were all caught. The cleanup guard is tested offline
for order, dedupe, 404-as-deleted, failure-after-trying-all, panic-during-unwind
and empty. `poll` is tested for success and deadline. `Env` is tested for
every unset and every blank variable. The per-tool rerun-reply test asserts
exactly one request, which proves that no write follows a rejected first
call.

### 9. Code Organization

- **LR-07** (nit): a stale field-order comment in `Live`.

All new files are under 300 lines (largest: `tests/live/adf.rs` at 233; the
542-line file is fixture data). The `FIXTURES` lists in `src/adf/tests/fixtures.rs`
and `tests/live/adf.rs` duplicate the fixture names, but they serve different
crates (lib unit test vs. integration target). That is acceptable shallow
duplication.

## Findings

### LR-01 — minor — `tests/live/auth.rs:52-55` (with `tests/live/support/mod.rs:170-183`)

**What's wrong:** the wrong-token test passes the reply of *every* tool call
to `created_key` and records any hit for deletion. `created_key` accepts any
text containing `Created <KEY>` and any JSON with a top-level `"key"`. The
`jira_search` call is `project = <P>`, not limited to the run. Contract item 4
says the suite never deletes an issue the run didn't create.

**Failure scenario:** the wrong-token path regresses, or Jira stops sending
the header (the very thing this test exists to catch). The project also
allows anonymous browse. `jira_search` then returns real lines from the
project, such as `OPS-3 | Task | To Do | Created OPS-9 by mistake`. The probe
shows that `created_key` returns `OPS-9`, which is recorded. The test then
fails its assertion, and the drop guard sends
`DELETE /issue/OPS-9?deleteSubtasks=true` with the *valid* token. An
unrelated issue and its sub-tasks are deleted. The trigger needs a regression
plus an unlucky summary, but the cost is unbounded and irreversible.

**Fix:** only parse create replies. Call `created_key` only when
`name == "jira_create"`. Better still, after the loop, search for the exact
`must not exist` summary, which carries the run ID, and record what it finds.
Then fix `docs/live-tests.md:90-92`, or add the run ID to the auth search JQL
(`project = P AND summary ~ "<run id>"`), which is just as good a probe for
the anonymous-200 behaviour.

### LR-02 — minor — `tests/live/support/mod.rs:107-118`; `docs/live-tests.md:101-104`

**What's wrong:** `Live::create` records a key only if the reply names it as
`Created KEY` or as raw JSON. Two realistic paths produce an issue with no such
reply:
1. `create` with `parent`: the POST succeeds, then `confirm_parent`'s
   read-back GET fails (a transient 5xx, a 429 twice, or a timeout). The reply
   is `reading back ENG-13 to confirm its parent: …` (`src/tools/create.rs:181-185`),
   which `created_key` doesn't parse.
2. The create POST is committed by Jira but its response is lost (a call
   timeout or a connection reset).

**Failure scenario:** in `test_create_story_under_a_new_epic`, the Story's
read-back hits a 503. The Story is never recorded. The guard deletes only the
Epic, and `deleteSubtasks` doesn't reach a Story, so the Story is left in the
project. A second run does not restore it, which breaks "leave the project as
it found it". The docs say only SIGKILL/crash can leak. (In the sub-task test,
the parent's `deleteSubtasks=true` happens to catch the orphan.)

**Fix:** on a failed create in `Live::create`, fall back to a JQL search for
the exact summary sent. It is unique per call because it contains the run ID
and test name. Poll briefly, then record every key found. This only ever
finds the run's own issues. Alternatively, also parse the
`reading back KEY …` form, which covers path 1 only. Update the docs either
way.

### LR-03 — minor — `src/jira/client.rs:26-29, 67-71` (effects in `src/setup/account.rs:88-97`, `src/health/mod.rs:153-156`)

**What's wrong:** `AUTHENTICATION_DENIED` means Jira wants a CAPTCHA solved
after repeated failures. The comment at line 27 says so. The credentials may
be perfectly valid. Mapping it to `Unauthorized` gives the user
`TOKEN_REJECTED` ("Jira rejected the saved API token, or it has expired …
run sovran_jira install to replace it"). The two failure modes become
indistinguishable, and the advice is wrong for this one.

**Failure scenario:** after a burst of failed sign-ins, Jira locks the
account behind a CAPTCHA. Every tool now says the token is bad. The user runs
`install`, whose `/myself` call is also denied. `account.rs` treats that as
"Jira didn't accept that email and API token. Try again", drops the saved
token as the default, and after three tries reports "Jira rejected the email
and API token 3 times". Each try is another failed Basic-auth attempt against
a locked account. The real fix is to sign in once in a browser. Before this
change, a 403 here gave a (differently) misleading "lacks permission"
message, so this isn't a regression in kind. But the new code chose this
mapping deliberately, and it now drives the retry loop.

**Fix:** add an `ErrorKind` variant (e.g. `SignInLocked`), or a message,
for `AUTHENTICATION_DENIED`: "Jira wants a CAPTCHA solved: sign in to <site>
in a browser once, then try again". Keep `AUTHENTICATED_FAILED` as
`Unauthorized`. Have `account.rs` stop retrying on it. Add tests for the
tool reply, health and install.

### LR-04 — minor (plausible, not reproduced) — `src/jira/client.rs:67-71`

**What's wrong:** the header check runs before the status is looked at, so a
2xx write response carrying `AUTHENTICATED_FAILED` becomes `Unauthorized`.
Jira only sends that 2xx if it carried out the write as the anonymous user.
`jira_edit` (PUT first) and `jira_comment` (POST first) send their write
without a preceding read.

**Failure scenario:** a site grants anonymous users comment or edit permission
on a project, and the saved token is wrong or expired. `jira_comment` posts as
Anonymous, gets a 201 with the header, and tells the user only "Jira rejected
the saved API token". The comment exists, the user retries after reinstalling,
and it lands twice. Before this change the user was told it succeeded, which
was also wrong. I could not confirm that Jira Cloud allows anonymous write
grants today, so impact is limited to such sites.

**Fix (cheap):** for a 2xx on a non-GET method, still return `Unauthorized`,
but with a variant or message that says Jira may have applied the change as an
anonymous user, e.g. "…and Jira may have applied it anonymously; check
ENG-1". Or document the accepted limitation next to `LOGIN_FAILED`. Add a
fake-transport test for a 201 with the header on POST.

### LR-05 — minor — `tests/live/auth.rs:60-67`

**What's wrong:** the test's own contract (module doc, lines 5-6) is "send no
write that could land". It checks that the summary, comments and links are
unchanged, but not the status. It calls `jira_transition` with `to: "Done"`
and never re-reads `status`.

**Failure scenario:** a future change makes `jira_transition` POST before
reading the list, and Jira performs anonymous transitions on that site. The
issue moves to Done, the reply is still `TOKEN_REJECTED` (LR-04), and the test
passes.

**Fix:** record `status` before the wrong-token calls and assert it is
unchanged afterwards, like the summary.

### LR-06 — nit — `.github/workflows/live.yml:46-54`

**What's wrong:** the guard uses `[ -z "${!name}" ]`, but `Env::from_lookup`
trims values and treats blank as unset. A secret saved as whitespace (or a
trailing newline only) passes the check, then every live test skips and the
job is green. That defeats the comment's promise that "a run can't pass
without having tested anything".

**Fix:** trim in the check, e.g.
`if [ -z "$(printf '%s' "${!name}" | tr -d '[:space:]')" ]`. Or, more robustly,
make the test step fail on any `skipping live test` line:
`cargo test --test live -- --nocapture 2>&1 | tee out.txt; ! grep -q '^skipping live test' out.txt`
(with `set -o pipefail`).

### LR-07 — nit — `tests/live/support/mod.rs:48`

**What's wrong:** the comment says `cleanup` is "Declared last so it drops
after the rest", but `email` and `test` are declared after it. The property
that matters, dropping after `client` and `context`, holds. The comment is
just inaccurate.

**Fix:** "Declared after `client` and `context` so it drops after them; it
holds its own client." Or move the field to the end.

## Severity Summary

- **Critical:** none.
- **Major:** none.
- **Minor:**
  - LR-01 — `tests/live/auth.rs:52-55`
  - LR-02 — `tests/live/support/mod.rs:107-118`, `docs/live-tests.md:101-104`
  - LR-03 — `src/jira/client.rs:26-29, 67-71`
  - LR-04 — `src/jira/client.rs:67-71`
  - LR-05 — `tests/live/auth.rs:60-67`
- **Nit:**
  - LR-06 — `.github/workflows/live.yml:46-54`
  - LR-07 — `tests/live/support/mod.rs:48`

## Contract Items

1. **Opt-in gate, skips cleanly — met.** `tests/live/support/env.rs` requires
   all four variables (blank counts as unset) and sets no default project.
   With them unset, `cargo test --all-features` passed (live target 29 passed,
   1 ignored). Tests for each unset and each blank variable exist.
2. **Through the real client and the tools' code paths — met.**
   `Live::start` builds `Client::new(HttpJira::new(..))`, then
   `AppContext::ready`, and calls each tool's `call()`, the function
   `Tool::execute` delegates to.
3. **Coverage — met, with a small gap.** create plain / markdown / sub-task
   / Epic→Story (`issues.rs`); view, edit, comment (`issues.rs:96-144`); link
   from both sides with the same link ID, in both phrasings, plus repeats
   (`links.rs`); transition list, by name, by status name, unknown
   (`workflow.rs`); search (`search.rs`); 401 (`auth.rs`). Gap: LR-05.
4. **Own issues only, deleted even on failure, idempotent across runs —
   partly met.** The guard records before asserting, deletes newest-first,
   counts 404 as deleted, and survives panics (all tested offline). But LR-01
   lets it delete a foreign issue in a failure scenario, and LR-02 lets
   issues leak when a create's reply has no key. `deleteSubtasks=true` on its
   own can only reach sub-tasks of run-created issues, and none outside the
   run are added during a run.
5. **workflow_dispatch-only workflow reading the four secrets, names
   documented — met.** `live.yml` (`on: workflow_dispatch`, exact names, listed
   in its header comment and in `docs/live-tests.md:69-77`). Nit: LR-06.
6. **link-duplicate todo — met.** Behaviour pinned live (`links.rs`), replayed
   offline (`src/tools/tests/link_observed.rs`, exact POST bodies for both
   phrasings), docs in `link.rs` / `resolve.rs` updated, todo deleted. The code
   already said "Already linked", so no code change was needed.
7. **Real ADF fixtures — met (provenance unverifiable offline).** I read
   "Jira's own rendering of what we send" as the ADF Jira stores and returns
   on GET. `live_description` and `live_comment` cover it, with source,
   captured JSON and rendered markdown. `assert_clean` bans the live host,
   other `atlassian.net` hosts, `accountId`, `mention` and `@`. I checked the
   fixtures by hand: the only URLs are `acme.atlassian.net/browse/ENG-1` and
   `example.com/docs`. Round-trip and "converter output == stored minus cell
   attrs" tests exist offline. Todo deleted.
8. **Other todos only on live evidence — met.** Only
   `adf-list-item-first-child` was removed. Its evidence is the live assertion
   (`tests/live/adf.rs:130-132`) plus the fixture test. The eight remaining
   todos are untouched.
9. **Constraints — met.** No Tokio or async; every source file is under 300
   lines; `Cargo.toml` adds only a `[[test]]` and `Cargo.lock` is unchanged;
   no version bump; the token can't be printed (no `Debug` on `Env`, `Live`,
   `HttpJira` or `Client`; errors don't carry the auth header; the workflow
   echoes names only); no employer-specific content in the diff.

**Product change (`X-Seraph-LoginReason`) — sound in its main path.**
False positives for valid sessions: none found (Jira sends `OK`;
`AUTHORISATION_FAILED` is left to the status and tested). The 429 interaction
is correct and tested both ways. Health and install still behave, because both
go through `/myself`, which was already a 401. Caveats: LR-03 and LR-04.

## What's Done Well

- The cleanup guard is small and correct. It records before asserting,
  dedupes, deletes newest-first, treats 404 as done, and won't double-panic.
  Each of those properties has an offline test that fails when broken
  (verified by mutation).
- The header mapping sits at the single choke point, and the tool-level test
  proves that no tool sends a second request after a rejected first one.
- `link_observed.rs` turns a live observation into offline regression tests
  with Jira's real response shape. That is the right way to make the live
  suite's findings permanent.
- The fixture test compares exact JSON against what Jira stored, with the one
  observed difference explicitly modelled and itself tested
  (`test_without_jiras_cell_attrs_keeps_everything_else`). That is much
  stronger than a render-only check.
- The search polls wait for the exact expected output rather than "something
  appeared", and say why replica lag makes each one poll.
- The workflow fails on missing secrets instead of passing on skips (modulo
  LR-06), runs with `contents: read`, and is serialised by a concurrency group.
