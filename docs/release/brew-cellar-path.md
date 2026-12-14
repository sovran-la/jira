# The Homebrew Cellar path on Linux (resolved)

**Resolved in `sml_mcps` 0.7.5**, which sovran_jira now requires. When the
binary sits under `<prefix>/Cellar/<formula>/<version>/`, the harness writes
`<prefix>/opt/<formula>/...` into client configs, as long as that resolves to
the same file. The rest of this file is the original investigation, kept for
the record.

The plan's "The binary path must survive `brew upgrade`" asks whether
`sovran_jira install`, run as the Homebrew binary, writes the versioned Cellar
path into client configs. On macOS it does not. On Linux it does, and the next
`brew upgrade` breaks every client. The fix belongs in `sml_mcps`; nothing here
works around it.

## What `install` writes

`sml_mcps` 0.7.4 writes `ServerEntry::command()` as each client's `command`,
and that is `std::env::current_exe()` as-is (`src/cli/install/mod.rs`). Rust's
`current_exe()` is:

- **macOS**: `_NSGetExecutablePath`, the path the process was exec'd by, not
  canonicalized. A symlink stays a symlink.
- **Linux**: `read_link("/proc/self/exe")`, which the kernel always resolves to
  the real file. A symlink is never what comes back.

## The experiment (macOS, Apple silicon, Homebrew 7.0.16)

The binary was built with `cargo build --release --locked`, packaged with
`scripts/package.sh` and installed through a local tap (`brew tap-new`) whose
formula `scripts/formula.sh` generated with a `file://` base URL. So the
archive, formula and install are the ones a release produces; only the URL
differs. After install, `/opt/homebrew/bin/sovran_jira` was a symlink to
`../Cellar/sovran_jira/0.1.0/bin/sovran_jira`.

Two observations, both with `HOME` pointed at an empty temporary directory:

1. **The real binary.** `sovran_jira install` was run on a pty under `expect`
   and held at its first prompt. The kernel's record of the exec path
   (`sysctl KERN_PROCARGS2`, which is what dyld returns from
   `_NSGetExecutablePath`) was read, then a fake site was given so the
   walkthrough stopped with "Nothing was changed". The walkthrough can't be
   completed against a fake site: the client only speaks HTTPS with the bundled
   webpki roots.
2. **The harness itself.** A probe binary calling
   `sml_mcps::cli::ServerEntry::command()` (path dependency on sml_mcps 0.7.4)
   was installed through the same tap the same way and launched the same ways.

| Launched as | exec path (real binary) | `ServerEntry::command()` (probe) |
|---|---|---|
| `/opt/homebrew/bin/sovran_jira install` | `/opt/homebrew/bin/sovran_jira` | `/opt/homebrew/bin/<bin>` |
| bare `sovran_jira install`, `PATH=/opt/homebrew/bin:~/.cargo/bin:...` | `/opt/homebrew/bin/sovran_jira` | `/opt/homebrew/bin/<bin>` |
| bare name, `PATH=/opt/homebrew/bin:/usr/bin:/bin` | - | `/opt/homebrew/bin/<bin>` |
| `./<bin>` from `/opt/homebrew/bin` | - | `/opt/homebrew/bin/<bin>` |
| `/opt/homebrew/opt/<name>/bin/<bin>` | - | `/opt/homebrew/opt/<name>/bin/<bin>` |

A bare name resolves to the full `PATH` entry (the shell or `execvp` builds
`<dir>/<name>`), so it gives the same answer as the absolute symlink. In the
owner's login shell `/opt/homebrew/bin` comes before `~/.cargo/bin`, so a bare
`sovran_jira` is the Homebrew copy when both are installed. With the order
reversed, the bare name would write the cargo path, which is also stable.

Then the local formula was bumped to 0.1.1 and `brew upgrade` run:

- Homebrew's post-upgrade cleanup removed `Cellar/sovran_jira/0.1.0`.
- `/opt/homebrew/bin/sovran_jira` (the path written on macOS) now points at
  0.1.1 and runs: exit 0.
- `/opt/homebrew/opt/sovran_jira/bin/sovran_jira` runs: exit 0.
- `/opt/homebrew/Cellar/sovran_jira/0.1.0/bin/sovran_jira` is gone: exit 127.

**macOS result: the path `install` writes survives `brew upgrade`.**

## Linux

Not run under a real Linux Homebrew install. A container check showed the
mechanism: a binary in `/c/0.1.0/bin/x`, symlinked from `/b/x` and launched
both as `/b/x` and as a bare `x` on `PATH`, has
`/proc/<pid>/exe = /c/0.1.0/bin/x` both times. Since `current_exe()` on Linux
is that link, `sovran_jira install` from a Linux Homebrew prefix writes
`/home/linuxbrew/.linuxbrew/Cellar/sovran_jira/<version>/bin/sovran_jira`.
The upgrade above shows that path is deleted by the next `brew upgrade`, after
which every client fails to start the server until `sovran_jira install` is
re-run. (Re-running does fix it: `check_existing` compares the stored command
with `command()` and rewrites a stale one.)

macOS hits the same failure only if someone launches the Cellar path directly,
which nothing in the install flow suggests.

## Suggested fix in sml_mcps (owner's change)

Additive, so 0.7.x consumers keep their behavior unless they opt in or the
path really is a Cellar path:

1. In `ServerEntry::command()`, when the canonical `current_exe()` has the shape
   `<prefix>/Cellar/<formula>/<version>/bin/<bin>`, prefer the stable path
   `<prefix>/opt/<formula>/bin/<bin>` if it exists and canonicalizes to the
   same file. `opt/<formula>` is the link Homebrew keeps for exactly this (it
   is what `opt_bin` means in formulae and what services reference), and it
   survives upgrades and `brew unlink`. Fall back to `<prefix>/bin/<bin>` under
   the same check, then to today's behavior. This needs no knowledge of the
   prefix (`/opt/homebrew`, `/usr/local`, `/home/linuxbrew/.linuxbrew`): it is
   the parent of `Cellar`.
2. Optionally, a `ServerEntry::with_command(path)` override, so a server can
   pin the command itself. The plan prefers the harness doing the right thing,
   so this is secondary.

Tests for (1): a temp tree with `Cellar/x/1.0/bin/x`, `opt/x -> ../Cellar/x/1.0`
and `bin/x -> ../Cellar/x/1.0/bin/x`, checking the function picks `opt` and
falls back correctly when `opt` is missing or points elsewhere. The resolution
should take the exe path as an argument so it is testable without being a
Homebrew binary.

## What to do here once sml_mcps has it

Bump the `sml_mcps` requirement, then re-run this experiment on Linux (a
Linux Homebrew install from the tap, then an upgrade) before announcing Linux
Homebrew support.
