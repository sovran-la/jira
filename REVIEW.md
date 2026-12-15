# REVIEW.md

The standing checklist for reviewing any PR in this repository, and how to
report. Read [`AGENTS.md`](AGENTS.md) first: its hard rules are part of the
contract for every PR. A brief adds the task-specific contract (usually a
plan in `docs/plans/` or a todo in `docs/todo/`); it doesn't replace this.

Tags in parentheses, such as (v1 R-01), point at the past finding behind a
check. `v1`, `0.1.1`, `0.2.0`, `live`, `card` and `release` are
`docs/reviews/v1-review.md`, `0.1.1-review.md`, `0.2.0-review.md`,
`live-suite-review.md`, `adf-card-word-char-review.md` and
`release-review.md`. H1–H7 and X1 are the upload-hardening rounds, recorded
in PR #13's description. Read a finding when you want the full story.

## Rules

- **Correctness and safety first.** Token exposure, unconfirmed or wrong
  deletes, data loss and wrong results outrank everything else. Style comes
  last.
- **Reject on evidence, not taste.** Every finding needs a violated
  requirement (the plan, the brief, `AGENTS.md`, a doc's own claim) or a
  concrete failure with a realistic trigger. A preference with neither is
  not a finding.
- **Reproduce what you can.** Prefer a probe or a mutant to an argument.
  Say which findings are reproduced and which come from inspection.
- **Form findings before reading the PR description**, then check every
  claim in it against what you found. A false claim is a finding.
- **Scope.** A real bug the PR didn't cause and doesn't touch goes to
  `docs/todo/<area>-<slug>.md`, not into the PR. Say so in the report and
  name the todo. A pre-existing bug in code the PR rewrote is in scope; mark
  it pre-existing.
- **Plan wording is noted, not blocking.** When the only problem is how a
  plan words something the code does correctly, record it as a nit or a
  minor and don't hold the PR on it. The plan is the owner's document.
- **Don't change the PR.** Write only your report. Run probes and mutants in
  an isolated copy (`git archive <head> | tar -x -C <scratch>`) with its own
  `CARGO_TARGET_DIR`, and delete it afterwards.
- **No live Jira** unless the brief says so. Say what that leaves
  unverified.
- **Re-reviews** cover the fixes and the code they touch, and give every
  prior finding a status (fixed and verified, fixed, rejected, open) with
  the evidence. A round that finds no new correctness or safety issue says
  so plainly.

## Checklist

Go through every area. Write "No issues found" with one line on what you
checked when an area is clean; skip only areas the diff can't reach, and
say why.

### Credential and token safety

- [ ] The token never reaches output, logs, errors, panics, `Debug`, test
      output, fixtures or the network beyond the configured site's `Basic`
      header. New types that hold it don't derive `Debug` (live review §5).
- [ ] The token file is still written by `write_atomic` (`O_EXCL` temp,
      mode set before any byte, fsync, rename), `0600` in a `0700`
      directory, and refused on read when group- or world-readable.
- [ ] Redirects don't carry `Authorization`. That is `ureq`'s default
      (`RedirectAuthHeaders::Never`), not something the code sets, so a
      change to the agent's config or a `ureq` upgrade can lose it;
      `test_a_download_follows_a_redirect_without_the_credentials` pins it.
- [ ] The site stays `https://` (loopback excepted for stubs) (v1 R-15).
- [ ] Nothing new can send local bytes except through `read_file` in
      `src/tools/attach.rs`, behind `protect::check`.
- [ ] Workflows read only the secrets they name, print only names, and run
      with least permissions (live LR-06, release review).

### Path handling

- [ ] Paths are compared by components (`Path::starts_with`), never as
      strings: `jira-other`, `jira2`, `jira.bak` are siblings, not inside.
- [ ] Every check runs on the **canonical** path, and runs before
      `metadata`, size, `open` or read. Tests prove the order with an
      unreadable or oversized protected file.
- [ ] Path equality is not enough on macOS: `/System/Volumes/Data/...` is
      a firmlink that `canonicalize` keeps. Containment that matters is
      decided by `(dev, ino)` too (H1, critical). The device half is tested,
      not just the inode (H7).
- [ ] Symlinks pointing **out** of a protected directory, chains, and hard
      links are covered: compare against each entry's identity, links
      followed (H2).
- [ ] Failure modes are deliberate and tested: absent means nothing to
      protect, unreadable fails closed with the reason, dangling entries are
      skipped.
- [ ] Opening only after checking for a regular file, so FIFOs and sockets
      can't hang the single-threaded server (0.2.0 R5).
- [ ] Downloads: names from `safe_name`, the key from Jira, never
      overwriting (`create_new`, `hard_link` claim), temp files removed on
      every failure path, caps enforced on the stream (0.2.0 §5.3).
- [ ] Size limits hold when a file grows between check and read (0.2.0 R3).

### ADF ↔ markdown round-trips

- [ ] Output is valid against the ADF schema's allowed children, not just
      the in-repo checker. A checker looser than the schema hides bugs
      (v1 R-01, R-02).
- [ ] No content is lost: text before or after a construct, marks the
      writer could have kept (0.1.1 F-02, card review F-01).
- [ ] markdown → ADF → markdown is stable for the shapes touched. Claims
      like "fixed point after one round" or "a mark is only dropped where no
      form could write it" are tested or narrowed (v1 R-11, 0.1.1 F-03).
- [ ] Smart links: only configured projects' bare keys become cards, so
      `UTF-8` and `SHA-256` stay text (v1 R-03). A link mark stays a link
      mark; a card stays the same card (card review F-02, F-03).
- [ ] New behaviour is fuzzed or swept where a table of cases can't cover
      the space, and old vs new is compared on the same corpus.

### Jira API semantics

- [ ] Link direction: after "X blocks Y", X shows `outwardIssue` Y. An
      outward phrase sends `inwardIssue = from`. Repeating a link returns
      201 and adds nothing (`docs/live-tests.md`).
- [ ] A wrong token is a 401 only from `/myself`. Elsewhere Jira answers as
      an anonymous user (404 on a read, 200 with no issues on a search)
      with `X-Seraph-LoginReason: AUTHENTICATED_FAILED`, which the client
      maps to unauthorized. `AUTHENTICATION_DENIED` is a CAPTCHA lockout,
      not a bad token (live LR-03); a 2xx write with a failed login may
      have run anonymously (LR-04).
- [ ] Paginated endpoints: is the answer on page 1? Look up exact keys
      first (v1 R-08).
- [ ] Field writes resolve names through `editmeta` (edit) or `createmeta`
      (create). A field missing from the metadata is refused before any
      write. A 0.1-style call fetches no metadata (0.2.0 §6).
- [ ] Read-backs confirm what was written, and can't pass on state that was
      already there (v1 R-10). IDs and keys compare correctly (v1 R-06).
- [ ] Name matching is exact (case-insensitive) and a lone fuzzy result is
      not taken silently (v1 R-07).
- [ ] Filtering is at the source: JQL, `maxResults`, `orderBy`, `keys=`,
      `fields=`. No over-fetch then filter.
- [ ] Startup network calls can't block `initialize` (v1 R-05).

### Error messages for the calling agent

- [ ] The reader is an agent relaying to a user. Each failure says what was
      attempted (the `Failure` action prefix), what went wrong, and what to
      do next.
- [ ] Sign-in failures are non-error instructions to relay; everything else
      is `isError`. The advice is right for the cause (live LR-03).
- [ ] A refusal says nothing was sent or changed. A no-match lists the
      allowed values.
- [ ] Messages don't contradict themselves ("25.0 MB; attaches up to
      25.0 MB", 0.2.0 R3) and don't promise a fix that can't work (v1 R-04).

### Destructive operations and elicitation

- [ ] Deletes require `supports_elicitation(ElicitationMode::Form)`
      checked before any read, and only `Accept` with `confirm` exactly
      `true` deletes. Decline, cancel, `"true"`, `1`, missing: no DELETE.
- [ ] No fallback and no model-supplied confirmation: `deny_unknown_fields`
      rejects a `confirm` argument, and no schema offers one.
- [ ] Every outcome is asserted on the requests sent, not the reply text.
- [ ] Deleting tools carry `destructiveHint: true`; nothing else does.
- [ ] Live tests delete only what the same test created, and parse keys
      only from `jira_create` replies (live LR-01, LR-02).

### Output size and compactness

- [ ] Replies stay compact: one line per issue in search, lines shown only
      when the field is set, `raw: true` as the escape hatch.
- [ ] Limits are bounded and rejected when out of range, not clamped.
- [ ] Nothing unbounded is held in memory or returned: bodies, downloads
      (streamed), uploads (capped), comment counts.
- [ ] Work per call stays proportional to the input; note quadratic paths
      on large but realistic documents (0.1.1 §7).

### Test quality

- [ ] Each test fails when the code it covers is broken. Check by mutation:
      remove or invert each new guard, branch and comparison, run the
      suite, and report every surviving non-equivalent mutant with the
      input that tells them apart (0.2.0 R3, R4; 0.1.1 F-04; card F-04).
      Explain why a survivor is equivalent when you claim it is.
- [ ] Both sides are tested: the refusal and the success next to it.
- [ ] Platform-specific tests actually ran (`--nocapture`, no `skipping`
      line), and branches only one CI OS can reach are called out.
- [ ] No real home, `~/.sovran/jira` or `~/Downloads`; no process-env
      mutation; deadlines on anything that can hang (v1 R-14).
- [ ] No existing assertion weakened, deleted or skipped without a stated
      requirement.
- [ ] The test oracle itself is right (v1 R-02).

### Versioning and the CHANGELOG

- [ ] The bump follows `0.BREAKING.FEATUREORFIX` by effect on users,
      configs **and library code**: a new field on a public all-`pub`
      struct is breaking (0.2.0 R1, H5).
- [ ] A release PR moves `Cargo.toml`, `Cargo.lock`, the pin in
      `src/lib.rs` and a `CHANGELOG.md` section together (0.1.1 F-01).
- [ ] The CHANGELOG section is user-facing, accurate, and warns library
      users of changed public types.

### Docs describe behaviour accurately

- [ ] Every doc that describes the change was updated: README, CHANGELOG,
      the plan, tool descriptions, `docs/live-tests.md` (X1).
- [ ] No claim exceeds the code: "always", "however the path reaches
      them", "never" are checked against the limits (H1, 0.1.1 F-03).
- [ ] Comments and module docs match the code they sit on (live LR-07,
      release R5).
- [ ] `docs/reviews/` is unchanged (H4).
- [ ] Prose wrapped at about 80 columns; tables render (0.2.0 R2, R6).

### File size and hygiene

- [ ] Every touched file is under ~300 lines; files already over must not
      grow (release R6).
- [ ] No Tokio or async runtime; every new dependency justified in
      `Cargo.toml`; MSRV 1.88 still builds (`cargo +1.88 check
      --all-targets --locked`).
- [ ] Grep the diff, commit messages and PR body for employer or company
      names, internal hosts, ticket IDs and AI attribution. Examples use
      `acme.atlassian.net`, `ENG`, `OPS`.
- [ ] Dead code, including on non-Unix builds (H6), and stale comments.

## Severity

| Severity | Meaning here |
|---|---|
| **Critical** | The token can leave the machine, Jira data can be deleted or changed without the user's confirmation, or a hard rule's purpose is defeated in a default setup on a supported platform. Blocks the PR. (H1) |
| **Major** | Wrong result, lost content or a regression on realistic input; a safety guard bypassed in a realistic non-default setup; a broken build or CI; a test oracle that lets bad output pass. Blocks the PR. (H2, v1 R-01–R-04, 0.1.1 F-01) |
| **Minor** | Wrong only in edge cases; misleading errors; docs that claim more than the code does; a guard with no test that fails without it. Fix or reject with a reason. (0.2.0 R3, live LR-01–LR-05) |
| **Nit** | Wording, wrapping, stale comments, dead code with no effect, a test gap for a branch that is correct and low risk. Fix or reject with a reason. (0.2.0 R6, H6, H7) |

Mark a finding **pre-existing** when the base has the same bug.

## Report format

```markdown
# Review: <subject> (PR #<n>, round <r>)

## Summary
What the change does, the most important findings, and a one-line verdict.

## Scope and Evidence
- Date, round, and full or follow-up.
- Base and head SHAs; the PR's head matches (`gh pr view <n> --json headRefOid`).
- Uncommitted inputs: none, or what.
- Contract: plan, brief, AGENTS.md, this file.
- Independence: findings formed before reading the PR description.
- Commands run, each with its result (fmt, clippy, tests with counts, MSRV, CI).
- Probes and mutants, each with its result.
- Not verified, and why.

## Prior Finding Resolutions   (re-reviews only)
| ID | Status | Evidence |

## Checklist Results
One subsection per area above: findings by ID, or "No issues found" and
what was checked.

## Findings
### <ID> (<severity>[, pre-existing]): <one-line statement>
- **Where:** `path:line[-line]`
- **Requirement:** what it violates.
- **Failure scenario:** concrete input or state → the wrong result.
- **Evidence:** reproduced (how), or inspection only.
- **Suggested fix:** the change, and the test that should fail without it.

## Severity Summary
Each severity with its IDs and locations, or "none".

## Verdict
Ready, or not ready and why. Name any todos to file.
```

Number findings with one prefix per review series (`R1`, `R2`, … or the
prefix the brief gives), and never reuse an ID across rounds of the same PR.
Write the report where the brief says. Round reports for a loop go under
the git-ignored `docs/loops/<loop>/`; a review of record goes in
`docs/reviews/` only when the brief asks for it.
