# Release setup

How a sovran_jira release gets made, and the one-time setup it needs.

Pushing a `v<version>` tag runs `.github/workflows/release.yml`, which:

1. checks the tag matches `version` in `Cargo.toml` and runs
   `cargo publish --dry-run --locked` (never a real publish);
2. builds `sovran_jira` for aarch64/x86_64 macOS and aarch64/x86_64 Linux and
   packages each with `scripts/package.sh`;
3. creates the GitHub release for the tag with the four tarballs and their
   `.sha256` files;
4. writes `Formula/sovran_jira.rb` in `sovran-la/homebrew-tap` with
   `scripts/formula.sh` and pushes it to the tap's `main`. Pre-release tags
   (`v1.2.3-rc.1`) skip this step.

Step 4 needs write access to the tap, which the workflow's own token doesn't
have. That is the one-time setup below.

## One-time setup

### The tap repository

`sovran-la/homebrew-tap` must exist, be public, and have a `main` branch with
at least one commit (a README is enough). The workflow checks out `main` and
creates `Formula/` itself if it is missing.

### Write access to the tap

Choose **one** of the two options. The workflow looks for `TAP_DEPLOY_KEY`
first and falls back to `TAP_TOKEN`; **if both secrets are set, the deploy key
wins** and the token is ignored. With neither, the tap job fails with an error
naming both secrets and pointing here.

#### Option A: deploy key (needs the org policy changed first)

Deploy keys are disabled by policy on the `sovran-la` organization, so first an
org owner has to allow them in the organization's settings (an enterprise
policy, if there is one, can also block them). After that, from any directory
outside a repository:

```sh
ssh-keygen -t ed25519 -N "" -C "sovran_jira release" -f tap_deploy_key
gh repo deploy-key add tap_deploy_key.pub --repo sovran-la/homebrew-tap \
  --allow-write --title "sovran_jira release"
gh secret set TAP_DEPLOY_KEY --repo sovran-la/jira < tap_deploy_key
rm tap_deploy_key tap_deploy_key.pub
```

The deploy key must be **write-enabled** (`--allow-write`, or "Allow write
access" in the tap's Settings → Deploy keys). The private key goes only into the
secret; nothing needs a copy afterwards. A deploy key does not expire and
reaches only the one repository.

#### Option B: fine-grained personal access token

On GitHub: Settings → Developer settings → Personal access tokens →
Fine-grained tokens → Generate new token, with:

- **Resource owner:** `sovran-la`. If the organization requires approval for
  fine-grained tokens, an org owner has to approve it before it works.
- **Expiration:** a date you will remember. Fine-grained tokens expire (at
  most a year out unless the org allows longer), and once this one does, the
  tap job fails until the secret is replaced with a new token.
- **Repository access:** Only select repositories → `sovran-la/homebrew-tap`,
  and nothing else.
- **Repository permissions:** Contents → **Read and write**. Metadata →
  Read-only is added automatically. Leave every other permission at No access.

Then store it on this repository, pasting the token when prompted:

```sh
gh secret set TAP_TOKEN --repo sovran-la/jira
```

The workflow passes it to `actions/checkout`, which keeps it in the tap
clone's git config so the push uses it. Actions masks it in logs, and the
workflow never prints it.

### Make `sovran-la/jira` public

The formula downloads the tarballs from this repository's GitHub releases.
Those URLs only work for users once `sovran-la/jira` is public; until then,
`brew install` fails with a 404 for everyone outside the org.

## Cutting a release

1. Set `version` in `Cargo.toml`, merge to `main`, and make sure CI and the live
   suite (see `docs/plans/v1.md`, "Testing") pass.
2. Tag the merge commit and push the tag:

   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```

3. Watch the Release workflow. A tag that doesn't match `Cargo.toml` fails at
   Verify, before anything is built.

Re-running a run is safe, and never changes what is already published:

- If the release already exists, only the tarball and `.sha256` pairs it is
  missing are uploaded; published assets are never replaced. A release with
  half a pair (a tarball without its `.sha256`, or the reverse) fails the job.
- The tap's formula takes its checksums from the published release, not from
  the run's own build, so it always matches what users download.
- The tap is never downgraded: a run for a version older than the formula's
  leaves it alone. A run for the same version rewrites it from the published
  checksums, which commits nothing unless they changed.
- Tap jobs from different tags run one at a time. GitHub keeps only one of
  them waiting, so if a third tag's tap job queues up behind a running one, it
  cancels the waiting one; re-run that cancelled job.

Packaging isn't byte-for-byte reproducible, so a rebuild never reproduces the
published tarballs. To publish different bytes under the same tag, for example
a fixed build, delete the release first (`gh release delete v0.1.0`; this
keeps the tag), then re-run the workflow. Do that before anyone installs it:
until the tap job pushes the new checksums, `brew install` fails with a
checksum mismatch.

Publishing to crates.io is separate and manual: `cargo publish --locked` from
the tagged commit, after the workflow's dry run has passed.

## Verifying a release

```sh
brew install sovran-la/tap/sovran_jira
brew test sovran_jira
sovran_jira install
```

`brew install` should print the caveat telling you to run
`sovran_jira install`. After that, on macOS, check that the client configs
point at the stable `/opt/homebrew/bin/sovran_jira` and not a versioned
`Cellar` path. On Linux they currently get the `Cellar` path, which the next
`brew upgrade` deletes; see `docs/release/brew-cellar-path.md`.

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
