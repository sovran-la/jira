# Review: release workflow and Homebrew formula (PR #4)

## Summary

The branch adds four things:

- a tag-triggered release workflow: verify, then four native or cross builds, then a GitHub release, then a Homebrew tap update;
- three small bash scripts, which package one target, generate the formula, and pick the tap credential;
- a test script with 47 checks;
- docs for the one-time setup and for the `brew upgrade` path experiment.

It meets every item in the contract (C1–C5) and every constraint I could check:

- the workflows are clean under actionlint;
- the scripts pass shellcheck, and their tests pass under bash 3.2 and bash 5;
- the x86_64 macOS cross-build on Apple silicon works;
- `cargo publish --dry-run --locked` passes.

**I found no critical or major issue, and no defect in secret or credential handling.**

The most important finding is R1. Packaging is not reproducible: the same binary packaged twice gives two different sha256s. So when the release job is re-run after the tap has been updated, it replaces the published tarballs and the tap's sha256s go stale. The docs call re-runs safe.

I could not verify the end-to-end run: a real tag push, and the tap push with either credential. The brief does not allow it.

## Scope and Evidence

- **Review date:** 2026-12-14. Single full review round.
- **Reviewed range:**
  - base `7c7417df69cd89920e0a3de4cb42de431c3a8ee3` (main);
  - head `4aa45ad0a9540c83aa861aa488844f0247a57e50` (`bsneed/release`);
  - diff: `git diff 7c7417d..4aa45ad`;
  - commits: f6e781e, c2c47aa, 4aa45ad.
- **Uncommitted inputs:** none reviewed. The only untracked path, `docs/loops/`, belongs to the coordinator and is out of scope.
- **PR:** sovran-la/jira#4, draft. Its head is `4aa45ad`, the SHA reviewed.
- **CI when checked:**

  | Job | State |
  |---|---|
  | `release scripts` | pass |
  | `ubuntu-latest` | pass |
  | `macos-latest` | **pending** |
- **Contract:**
  - the owner's brief: C1–C5 plus the constraints;
  - `docs/plans/v1.md`, sections "Distribution" and "The binary path must survive `brew upgrade`";
  - the repo has no REVIEW.md or AGENTS.md.
- **Independence:** I wrote my findings from the contract and the code before reading the PR description. The description's claims agree with what I found. I did not verify its binary-size figure (9.7 MB → 6.6 MB).

### Commands run and results

| Check | Result |
|---|---|
| `scripts/tests/test_release_scripts.sh` (Homebrew bash 5, `TMPDIR` under scratch) | 47 checks, 0 failed |
| Same, under `/bin/bash` 3.2.57 | exit 0 |
| `shellcheck scripts/*.sh scripts/tests/*.sh` | clean |
| `actionlint` v1.7.12 with shellcheck, on `release.yml` and `ci.yml` | no findings |
| `cargo build --release --locked --target x86_64-apple-darwin` on arm64 macOS, `MACOSX_DEPLOYMENT_TARGET=11.0`, aws-lc-sys 0.48.0 | success, 0 warnings |
| The x86_64 binary from that build | Mach-O x86_64, `minos 11.0`; `arch -x86_64 sovran_jira --help` exits 0 and its output contains `install` |
| `cargo publish --dry-run --locked --allow-dirty`, with `--allow-dirty` only for the coordinator's untracked `docs/loops/` | packaged 162 files, verify build OK, upload aborted as a dry run |
| `scripts/formula.sh` output through `ruby -c` | Syntax OK; content read by eye |
| `brew ruby -e 'Version.detect(<release url>)'` (Homebrew 7.0.16) | `0.1.0` for every generated URL; `0.2.0-rc.1` for an rc URL |
| `brew style` on the generated formula | **Unverified.** brew refuses formula paths outside a tap, and with `HOMEBREW_DEVELOPER` set it applied only generic Ruby cops. I did not create a tap, because that changes global brew state. |
| Packaging the same binary twice, 1.2 s apart | two different sha256s (evidence for R1) |
| `gh repo view` | `sovran-la/jira` is PRIVATE. `sovran-la/homebrew-tap` is PUBLIC, default branch `main`, holds only `README.md`, and has no CI. |
| Grep of the diff and commit messages for employer names, AI attribution, and tokio/smol | none, apart from one false positive ("generated with a `file://`") |
| Files touched under `tests/`, `.github/workflows/live*` or `docs/todo/` | none |
| `Cargo.toml` diff | only `description` and a new `[profile.release]`; version is still 0.1.0 |

### Mutation probes

I ran these on an isolated copy of `scripts/` and `Cargo.toml`. The ordinary checks in `test_release_scripts.sh` caught every mutant:

| Mutant | Checks that failed |
|---|---|
| Swap the macOS arm and intel blocks in `formula.sh` | 2 |
| Drop `\|\| exit 1` in `source_for` | 3 |
| Make `tap_auth.sh` ignore `TAP_DEPLOY_KEY` | 3 |
| Change the description limit from `-lt 80` to `-lt 81` | 1 |
| Drop the `#` escape in `ruby_string` | 1 |

### Not verified

- **A real tag-triggered run.** That covers the GitHub release, the tap checkout and push over SSH or HTTPS, and the `if:` that skips the tap for pre-releases. The brief forbids pushing tags, creating releases, and writing to the tap. Neither the tap push nor the credential path runs before the first real `v0.1.0` release, because rc tags skip the tap.
- **Whether `ubuntu-22.04-arm` runs jobs for a private repository.** GitHub's free arm64 Linux runners started out for public repos only. The documented order (make the repo public, then tag) avoids the question. A test tag pushed while the repo is still private may queue or fail on that job.
- **Whether `actions/upload-artifact@v4` accepts the same artifact names on a re-run of a run.** Not tested. It bears on the "re-run is safe" claim, along with R1.
- **`brew audit` and `brew style` with the formula cops.** See R3.
- **The workflow's inline shell.** That is the tag/version match, the tarball count, the pre-release detection, and the "Formula already up to date" path. No test covers it. I checked it by reading it and with actionlint and shellcheck only.

## Checklist Results

### 1. Panic & Crash Paths

Not applicable to Rust: the diff changes no Rust source.

For the shell, I traced every failure path in the three scripts:

- Each `fail` runs inside a command substitution.
- Its non-zero status reaches the outer `set -e` through a plain assignment or an explicit `|| exit 1`.
- The `|| exit 1` mutant shows the tests depend on this.

No issues found.

### 2. Concurrency & Thread Safety

- R2 (minor): an older tag's run can overwrite a newer formula. Details under section 7.

Otherwise no issues found. Jobs are ordered by `needs`. Runs for the same tag are serialized (`cancel-in-progress: false`).

### 3. Resource Management

No issues found.

- `package.sh` creates its staging directory inside `dist` and removes it on EXIT, and a test checks that nothing is left behind.
- The test script removes `$WORK` on EXIT.
- The tap job's `auth-error` file sits in the runner workspace and goes away with it.

### 4. Error Handling & System Boundaries

- R1 (minor): re-runs `--clobber` the published assets. Details under section 6.

Otherwise no issues found:

- `tap_auth.sh` fails with a message that names both secrets and points at `docs/release/setup.md`, as C2 asks.
- `formula.sh` refuses all of these, and prints nothing when it does:
  - a malformed or missing checksum;
  - a Cargo.toml value with a TOML escape;
  - a description of 80 or more characters.
- A tag that doesn't match `Cargo.toml` fails in Verify, before any build starts.
- The release job checks that there are exactly four tarballs.

### 5. Input Validation & Security

No issues found.

- **Secrets:**
  - `TAP_DEPLOY_KEY` and `TAP_TOKEN` reach the choosing step only as environment variables.
  - `tap_auth.sh` only tests whether each is empty and never prints either; a test checks this.
  - The workflow hands them to `actions/checkout` as `ssh-key` or `token`. checkout configures git with them (`core.sshCommand` or an extraheader) and does not echo them.
- **Permissions:**
  - The workflow default is `contents: read`.
  - Only the release job gets `contents: write`.
  - The tap uses its own credential, not the workflow token.
- **Injection:**
  - `github.ref_name` reaches the shell through an environment variable (`TAG`), not inline `${{ }}`.
  - The only inline expressions in `run:` blocks are static matrix values.
- **Path and string safety:**
  - Both scripts whitelist the characters allowed in a version and a target.
  - desc, homepage and license are escaped for Ruby, including `#`, so nothing interpolates. A test covers this.
- **The public tap:**
  - The generated formula holds only the `sovran-la/jira` URLs, Cargo metadata and sha256s.
  - Commits are made as github-actions[bot].
  - Nothing is employer-specific.
- **Capabilities:** the new network writes (the GitHub release and the tap push) are the requested behavior.
- **Dependencies:** no new crates, and no Tokio or async.

### 6. Semantic Correctness

#### Contract trace

| Req | What it needs | Implementation | Check |
|---|---|---|---|
| C1 | Trigger on `v*`; four targets; tarballs and checksums; GitHub release | `release.yml:7-131`, `package.sh` | actionlint; script tests; local x86_64 cross build |
| C2 | Tap update; credential choice; clear failure; both setups documented | `release.yml:133-199`, `tap_auth.sh`, `setup.md` | 7 tap_auth tests, plus a mutation; the push itself is unverified (no live run) |
| C3 | `cargo publish --dry-run` only | `release.yml:47-48` | ran it locally; no real `cargo publish` anywhere in the diff |
| C4 | Prebuilt install; caveats; harmless test | `formula.sh:116-156` | script tests; `ruby -c` |
| C5 | Plan updated; brew write-up | `v1.md`, `brew-cellar-path.md` | read; sml_mcps claims spot-checked (below) |

#### The brew write-up

I checked its claims against sml_mcps 0.7.4 in the cargo registry:

- `ServerEntry::command()` is `current_exe()` displayed as-is, with no canonicalization (`src/cli/install/mod.rs:189-193`).
- `check_existing` reports `NeedsUpdate` when the stored command differs (`src/cli/install/json_client.rs:140-146`).

Both claims are accurate. The Linux conclusion rests on a container symlink check, not a real Linuxbrew install, and the doc says so. The upgrade cleanup it relies on is Homebrew's default behavior on both platforms. The conclusions follow from the evidence it cites.

#### R1 (minor): re-runs replace the published assets with different bytes

- **Where:** `.github/workflows/release.yml:122-124` and `docs/release/setup.md:97-100`.
- **What happens:** if the release already exists, the job uploads freshly built tarballs with `gh release upload --clobber`.
- **Why the bytes change:**
  - Packaging is not reproducible. Packaging the same binary 1.2 s apart gave two different sha256s, because tar records file mtimes.
  - A rebuild may also pick up a newer `stable` toolchain.
- **Trigger:** "Re-run all jobs" on a release whose tap job has already pushed the formula.
- **Impact:**
  - Until the tap job pushes the new sums, `brew install` and `brew upgrade` fail with a SHA256 mismatch for every user.
  - If that tap job then fails, for example because `TAP_TOKEN` has expired (setup.md itself names this as an expected failure), the tap stays broken.
- **The doc claim:** setup.md says "Re-running a failed run is safe: an existing release has its assets replaced." That holds only for "Re-run failed jobs" when the tap step has not yet succeeded.
- **Fix:**
  1. Don't overwrite published assets. When the release exists, upload only the files that are missing (no `--clobber`), or fail and tell the owner to delete the release before rebuilding.
  2. In the tap job, read the sha256s from the release itself (`gh release download "$TAG" -p '*.sha256' -D dist`) rather than from this run's artifacts. Then the formula always matches what is published.
  3. Reword the re-run paragraph in setup.md to match.

### 7. Architecture & Design

#### What is sound

- Each script does one job, and the workflow keeps its own logic thin.
- The credential choice lives in a tested script and comes out as a step output. That is the right workaround for `if:` not being able to read secrets.
- The formula's metadata comes from Cargo.toml.
- The Linux targets build natively, so aws-lc-sys needs no cross C toolchain.
- The pre-release split is consistent. The release job tests `VERSION` for `-`, the tap job tests `ref_name`, and Verify guarantees that `ref_name` is `v$VERSION`.

#### R2 (minor): an older tag's run can downgrade the tap formula

- **Where:** `.github/workflows/release.yml:14-16` and `179-199`.
- **What happens:** the tap job writes the formula for its own tag without checking what is already there, and the concurrency group is per tag.
- **Trigger:** re-running v0.1.0's workflow after v0.1.1 has shipped, for example to retry or rebuild it. The job checks out the tap's `main`, writes a 0.1.0 formula, sees a diff, and pushes. Two tags pushed close together race the same way.
- **Impact:**
  - New installs get 0.1.0.
  - Existing 0.1.1 users stay where they are: the formula version is lower than what they have installed, so Homebrew doesn't see them as outdated.
  - Nobody gets later fixes until the next release.
- **Fix:**
  1. Before writing, read the `version` from the existing `tap/Formula/sovran_jira.rb`.
  2. If the new version is not newer (for example by `sort -V`), skip with a notice and exit 0.
  3. Optionally, give the tap job one global group, `concurrency: homebrew-tap`.

### 8. Test Quality

No issues found in the script tests. They check the real requirements, not incidental output:

- each platform block gets its own URL and sha256, parsed block by block;
- the archive's layout and file mode;
- the `.sha256` file verifies the tarball under `shasum -c`;
- nothing is printed on failure;
- the Ruby escaping works, checked by evaluating the generated string in Ruby rather than grepping for it;
- the credential precedence, including empty values.

All five mutation probes were caught.

Coverage gaps, which are context rather than findings:

- The workflow's inline shell is untested (see "Not verified").
- CI runs the script tests on Linux only. I ran them under macOS bash 3.2 by hand.

### 9. Code Organization

#### R3 (nit): the formula's `version` line is redundant

- **Where:** `scripts/formula.sh:120`, which emits `version "$version"`.
- **Why it matters:**
  - Homebrew already scans the version from the URL: `Version.detect` returns `0.1.0` for every generated URL.
  - Homebrew's audit reports a `version` that matches the URL scan as redundant.
  - It is not a runtime problem, and the tap has no CI running `brew audit` today.
- **Fix:** drop the line, along with the assertion for it at `scripts/tests/test_release_scripts.sh:164`.

#### R4 (nit): the release notes offer install commands that may not work yet

- **Where:** `.github/workflows/release.yml:128`.
- **The cargo line:**
  - The notes offer `cargo install sovran_jira`.
  - crates.io publishing is manual and happens after the workflow (`setup.md:102-103`), so at release time that command usually fails.
- **The brew line on pre-releases:**
  - Pre-releases skip the tap.
  - So the `brew install sovran-la/tap/sovran_jira` line installs the previous stable version, not the pre-release.
- **Fix:** drop the cargo line (or add it to the notes once the crate is published), and leave the brew line out of pre-release notes.

#### R5 (nit): two stale comments

- `.github/workflows/release.yml:4-5` says the one-time setup is "the tap deploy key". It is now a deploy key or `TAP_TOKEN`.
- `scripts/tests/test_release_scripts.sh:3` says "Tests for scripts/package.sh and scripts/formula.sh", but the file also tests `tap_auth.sh`.

#### R6 (nit): `docs/plans/v1.md` is over the size limit

- **Where:** `docs/plans/v1.md`.
- **Problem:** the file grew from 303 to 335 lines, against the constraint that files stay under ~300 lines. It was already at the limit before this change.
- **Fix:** cut "What is built" down to a pointer at `docs/release/setup.md`, which already lists the same steps.

## Severity Summary

| Severity | ID | Finding | Location |
|---|---|---|---|
| Critical | — | none | — |
| Major | — | none | — |
| Minor | R1 | Re-runs `--clobber` the published assets with non-reproducible bytes, so the tap's checksums go stale | `.github/workflows/release.yml:122-124`, `docs/release/setup.md:97-100` |
| Minor | R2 | An older tag's run can overwrite a newer formula in the tap | `.github/workflows/release.yml:14-16`, `179-199` |
| Nit | R3 | Redundant `version` in the formula | `scripts/formula.sh:120` |
| Nit | R4 | Release notes offer `cargo install` before publish, and brew on pre-releases | `.github/workflows/release.yml:128` |
| Nit | R5 | Stale comments | `.github/workflows/release.yml:4-5`, `scripts/tests/test_release_scripts.sh:3` |
| Nit | R6 | `docs/plans/v1.md` is at 335 lines | `docs/plans/v1.md` |

There is no correctness or safety issue on the normal path: one tag, one successful run. Both minor findings need a re-run, or runs out of order, to trigger.

## What's Done Well

- **The credential choice.** It lives in a tested script with a step output, the right pattern given that `if:` can't read secrets. Its error message names both secrets and the setup doc, exactly as C2 asks.
- **`formula.sh` fails cleanly.** It builds every block before printing anything, so a partial failure emits nothing, and the tests prove it.
- **Ruby escaping.** Escaping `#` closes a real interpolation hole, and the test evaluates the result in Ruby instead of grepping for it.
- **Deployment target.** `MACOSX_DEPLOYMENT_TARGET` is pinned so the C code aws-lc-sys compiles agrees with rustc. I confirmed the binary's minimum macOS is 11.0.
- **Linux builds.** Native arm Linux builds avoid a cross C toolchain altogether.
- **The brew write-up.**
  - It separates what was observed (macOS) from what was inferred (Linux).
  - It cites the exact sml_mcps code, which I checked.
  - It proposes an additive, prefix-agnostic fix with a test plan.
- **Pre-releases and Verify.** Pre-release handling agrees across jobs, and Verify fails before any build spends runner time.
