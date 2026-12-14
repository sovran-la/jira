# Release setup

How a sovran_jira release gets made, and the one-time setup it needs.

Releases are cut by running `.github/workflows/release.yml` by hand on `main`.
It releases whatever version `Cargo.toml` already says, with the notes already
under that version's heading in `CHANGELOG.md`. In order, it:

1. **Verify:** reads the version and refuses to go on if `v<version>` is
   already tagged or `CHANGELOG.md` has no notes for it. Then it runs
   `cargo publish --dry-run --locked`.
2. **Build:** builds `sovran_jira` for aarch64/x86_64 macOS and aarch64/x86_64
   Linux, and packages each with `scripts/package.sh`.
3. **Publish:** publishes the crate to crates.io, once every build has
   succeeded.
4. **GitHub release:** creates the `v<version>` tag on the commit the run built,
   and the GitHub release with the four tarballs, their `.sha256` files, and the
   changelog notes plus install instructions.
5. **Homebrew tap:** writes `Formula/sovran_jira.rb` in `sovran-la/homebrew-tap`
   with `scripts/formula.sh` and pushes it to the tap's `main`. Pre-releases
   (`1.2.3-rc.1`) skip this step.

The tag is created by the workflow, not pushed by hand. A tag that a workflow
pushes doesn't start another workflow, so the whole release has to live in one.

## One-time setup

### crates.io token

Step 3 publishes with a crates.io API token stored as the `CARGO_REGISTRY_TOKEN`
secret. On <https://crates.io/settings/tokens>, create a token with:

- **Name:** something like `sovran-la/jira release`.
- **Scopes:** `publish-update` only.
- **Crates:** `sovran_jira` only.
- **Expiration:** your choice. When it expires, the Publish job fails until the
  secret is replaced.

Then store it, pasting the token when prompted:

```sh
gh secret set CARGO_REGISTRY_TOKEN --repo sovran-la/jira
```

### Write access to the tap

Step 5 needs write access to `sovran-la/homebrew-tap`, which the workflow's own
token doesn't have. The workflow looks for `TAP_DEPLOY_KEY` first and falls
back to `TAP_TOKEN`; **if both secrets are set, the deploy key wins**. With
neither, the tap job fails with an error naming both secrets and pointing here.

**This repository uses a deploy key.** It's named "sovran_jira release", is
write-enabled on `sovran-la/homebrew-tap`, and its private half is the
`TAP_DEPLOY_KEY` secret here. To replace it, delete the old one in the tap's
Settings → Deploy keys, then from any directory outside a repository:

```sh
ssh-keygen -t ed25519 -N "" -C "sovran_jira release" -f tap_deploy_key
gh repo deploy-key add tap_deploy_key.pub --repo sovran-la/homebrew-tap \
  --allow-write --title "sovran_jira release"
gh secret set TAP_DEPLOY_KEY --repo sovran-la/jira < tap_deploy_key
rm tap_deploy_key tap_deploy_key.pub
```

Deploy keys only work while the `sovran-la` organization allows them (Settings
→ Member privileges → Deploy keys). New organizations start with them off.

The alternative is a fine-grained personal access token: owner `sovran-la`,
only `sovran-la/homebrew-tap`, Contents read and write, nothing else, stored
with `gh secret set TAP_TOKEN --repo sovran-la/jira`. It expires, so the tap job
fails once it does until the secret is replaced.

### The tap repository

`sovran-la/homebrew-tap` must exist, be public, and have a `main` branch with
at least one commit. The workflow creates `Formula/` itself if it is missing.
`sovran-la/jira` must be public too, since the formula downloads the tarballs
from its releases.

## Cutting a release

1. In one pull request, set `version` in `Cargo.toml` (see the versioning rule
   at the top of `CHANGELOG.md`) and add a `## <version>` section to
   `CHANGELOG.md` saying what changed. Merge it once CI passes.
2. Run the live suite against the test site (`docs/live-tests.md`):

   ```sh
   gh workflow run live.yml --repo sovran-la/jira
   ```

3. Run the release:

   ```sh
   gh workflow run release.yml --repo sovran-la/jira
   ```

4. Watch it with `gh run watch`. A version that is already tagged, or has no
   changelog notes, fails at Verify before anything is built.

Re-running failed jobs (`gh run rerun <id> --failed`) is safe, and never
changes what is already published:

- **Publish** skips a version that is already on crates.io; crates.io versions
  are permanent.
- **GitHub release:** if the release already exists, only the tarball and
  `.sha256` pairs it is missing are uploaded; published assets are never
  replaced. A release with half a pair (a tarball without its `.sha256`, or the
  reverse) fails the job.
- **Homebrew tap:** the formula takes its checksums from the published release,
  not from the run's own build, so it always matches what users download. The
  tap is never downgraded: a run for a version older than the formula's leaves
  it alone, and a run for the same version commits nothing unless the
  checksums changed.

Start a fresh run (`gh workflow run`) only for a version that hasn't been
tagged yet. Once the tag exists, Verify refuses it; finish that release by
re-running its own failed jobs instead.

GitHub's macOS runners sometimes sit queued long enough that the job is
cancelled before it starts. That isn't a build failure: re-run the failed jobs.

Packaging isn't byte-for-byte reproducible, so a rebuild never reproduces the
published tarballs. To publish different bytes for a released version, release
a new version instead.

## Verifying a release

Homebrew refuses formulae from third-party taps until the tap is trusted, so a
first install takes four commands:

```sh
brew tap sovran-la/tap
brew trust sovran-la/tap
brew install sovran_jira
sovran_jira install
```

`brew install` should print the caveat telling you to run
`sovran_jira install`. After that, check that the client configs point at the
stable `/opt/homebrew/bin/sovran_jira` (or `<prefix>/opt/sovran_jira/bin/...`
on Linux), not a versioned `Cellar` path; see
`docs/release/brew-cellar-path.md`.

Each tarball's checksum can also be checked by hand from the release assets:

```sh
shasum -a 256 -c sovran_jira-0.1.0-aarch64-apple-darwin.tar.gz.sha256
```

## Testing the formula locally

`scripts/formula.sh` takes `--base-url`, so a local tap can install tarballs
built by `scripts/package.sh` without a GitHub release:

```sh
scripts/formula.sh --version 0.1.0 --dist /path/to/dist \
  --base-url file:///path/to/dist > Formula/sovran_jira.rb
```

The script tests run with `scripts/tests/test_release_scripts.sh`; CI runs
them, and shellcheck, on every pull request.
