#!/usr/bin/env bash
#
# Tests for scripts/package.sh and scripts/formula.sh.
#
#   scripts/tests/test_release_scripts.sh
#
# Needs bash, tar, ruby, and shasum or sha256sum. Runs in a temporary directory under
# $TMPDIR and exits non-zero if any check fails.

set -euo pipefail

SCRIPTS=$(cd "$(dirname "$0")/.." && pwd)
PACKAGE="$SCRIPTS/package.sh"
FORMULA="$SCRIPTS/formula.sh"
TARGETS="aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu"

command -v ruby >/dev/null || { echo "error: ruby is required" >&2; exit 1; }

WORK=$(mktemp -d "${TMPDIR:-/tmp}/release-scripts-test.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

failures=0
checks=0

check() {
    checks=$((checks + 1))
    if [ "$2" = ok ]; then
        echo "ok   - $1"
    else
        echo "FAIL - $1"
        failures=$((failures + 1))
    fi
}

# Run a command that must fail with exit status $2; stderr must contain $3.
expect_failure() {
    local name=$1 want_status=$2 want_err=$3 status=0
    shift 3
    "$@" >"$WORK/out" 2>"$WORK/err" || status=$?
    if [ "$status" -eq "$want_status" ] && grep -qF -- "$want_err" "$WORK/err" &&
        [ ! -s "$WORK/out" ]; then
        check "$name" ok
    else
        echo "     status $status (want $want_status), stderr: $(cat "$WORK/err")"
        check "$name" fail
    fi
}

# A stand-in for the real binary.
FAKE="$WORK/fake_sovran_jira"
printf '#!/bin/sh\necho fake sovran_jira\n' >"$FAKE"
chmod 755 "$FAKE"

# --- package.sh ---------------------------------------------------------------

DIST="$WORK/dist"
for target in $TARGETS; do
    "$PACKAGE" "$FAKE" 1.2.3 "$target" "$DIST" >"$WORK/printed"
done
TARBALL="$DIST/sovran_jira-1.2.3-aarch64-apple-darwin.tar.gz"

r=fail; [ "$(cat "$WORK/printed")" = "$DIST/sovran_jira-1.2.3-x86_64-unknown-linux-gnu.tar.gz" ] && r=ok
check "package prints the tarball path" $r

r=ok
for target in $TARGETS; do
    [ -f "$DIST/sovran_jira-1.2.3-$target.tar.gz" ] || r=fail
    [ -f "$DIST/sovran_jira-1.2.3-$target.tar.gz.sha256" ] || r=fail
done
check "package writes a tarball and .sha256 per target" $r

r=fail; [ "$(tar -tzf "$TARBALL")" = sovran_jira ] && r=ok
check "archive holds only sovran_jira at its root" $r

r=fail; tar -tvzf "$TARBALL" | grep -q '^-rwxr-xr-x' && r=ok
check "archive entry is mode 755" $r

mkdir "$WORK/unpacked"
tar -xzf "$TARBALL" -C "$WORK/unpacked"
r=fail
[ -x "$WORK/unpacked/sovran_jira" ] && cmp -s "$FAKE" "$WORK/unpacked/sovran_jira" && r=ok
check "extracted binary is executable and identical to the input" $r

if command -v shasum >/dev/null; then verify() { shasum -a 256 -c "$@"; }; else verify() { sha256sum -c "$@"; }; fi
r=fail; (cd "$DIST" && verify "$(basename "$TARBALL").sha256" >/dev/null) && r=ok
check "the .sha256 verifies the tarball" $r

r=fail
grep -Eq '^[0-9a-f]{64}  sovran_jira-1\.2\.3-aarch64-apple-darwin\.tar\.gz$' "$TARBALL.sha256" && r=ok
check ".sha256 is '<hash>  <file name>' with no directory" $r

r=fail; [ -z "$(find "$DIST" -name '.stage.*')" ] && r=ok
check "package leaves no staging directory behind" $r

mkdir "$WORK/cwd"
(cd "$WORK/cwd" && "$PACKAGE" "$FAKE" 1.2.3 x86_64-unknown-linux-gnu >/dev/null)
r=fail; [ -f "$WORK/cwd/dist/sovran_jira-1.2.3-x86_64-unknown-linux-gnu.tar.gz" ] && r=ok
check "package defaults to ./dist" $r

printf 'plain\n' >"$WORK/not_executable"
chmod 644 "$WORK/not_executable"
expect_failure "package rejects too few arguments" 2 usage "$PACKAGE" "$FAKE" 1.2.3
expect_failure "package rejects too many arguments" 2 usage "$PACKAGE" "$FAKE" 1.2.3 t d extra
expect_failure "package rejects a missing binary" 1 "binary not found" \
    "$PACKAGE" "$WORK/nope" 1.2.3 x86_64-unknown-linux-gnu "$WORK/d"
expect_failure "package rejects a non-executable binary" 1 "not executable" \
    "$PACKAGE" "$WORK/not_executable" 1.2.3 x86_64-unknown-linux-gnu "$WORK/d"
expect_failure "package rejects a v-prefixed version" 1 "must not start with 'v'" \
    "$PACKAGE" "$FAKE" v1.2.3 x86_64-unknown-linux-gnu "$WORK/d"
expect_failure "package rejects an empty version" 1 "invalid version" \
    "$PACKAGE" "$FAKE" "" x86_64-unknown-linux-gnu "$WORK/d"
expect_failure "package rejects a version with a slash" 1 "invalid version" \
    "$PACKAGE" "$FAKE" 1.2/3 x86_64-unknown-linux-gnu "$WORK/d"
expect_failure "package rejects a target with a space" 1 "invalid target" \
    "$PACKAGE" "$FAKE" 1.2.3 "x86_64 linux" "$WORK/d"

# --- formula.sh ---------------------------------------------------------------

"$FORMULA" --version 1.2.3 --dist "$DIST" >"$WORK/default.rb"
"$FORMULA" --version 1.2.3 --dist "$DIST" --base-url "file://$DIST/" >"$WORK/local.rb"

r=fail; ruby -c "$WORK/default.rb" >/dev/null && ruby -c "$WORK/local.rb" >/dev/null && r=ok
check "generated formulas pass ruby -c" $r

# "<os> <arch> url|sha256 <value>" for every url and sha256 line, by the
# on_<os> / on_<arch> blocks they sit in.
sources() {
    awk '
        /^  on_(macos|linux) do$/ { os = $1; sub("on_", "", os) }
        /^    on_(arm|intel) do$/ { arch = $1; sub("on_", "", arch) }
        /^      (url|sha256) "/ { v = $2; gsub("\"", "", v); print os, arch, $1, v }
    ' "$1"
}

expected_sources() {
    local base=$1 os arch target
    for target in $TARGETS; do
        case $target in *apple*) os=macos ;; *) os=linux ;; esac
        case $target in aarch64*) arch=arm ;; *) arch=intel ;; esac
        echo "$os $arch url $base/sovran_jira-1.2.3-$target.tar.gz"
        echo "$os $arch sha256 $(awk '{ print $1 }' "$DIST/sovran_jira-1.2.3-$target.tar.gz.sha256")"
    done
}

r=fail
[ "$(sources "$WORK/default.rb" | sort)" = \
    "$(expected_sources https://github.com/sovran-la/jira/releases/download/v1.2.3 | sort)" ] && r=ok
check "each platform block has its release URL and its own sha256" $r

r=fail
[ "$(sources "$WORK/local.rb" | sort)" = "$(expected_sources "file://$DIST" | sort)" ] && r=ok
check "--base-url replaces the URL base (trailing slash dropped)" $r

r=fail; [ "$(sources "$WORK/default.rb" | wc -l | tr -d ' ')" = 8 ] && r=ok
check "formula has exactly four url/sha256 pairs" $r

has() { grep -qF -- "$2" "$1"; }

CARGO="$SCRIPTS/../Cargo.toml"
cargo_value() { sed -n "s/^$1 = \"\(.*\)\"\$/\1/p" "$CARGO" | head -n 1; }

r=fail
has "$WORK/default.rb" 'class SovranJira < Formula' &&
    has "$WORK/default.rb" '  version "1.2.3"' &&
    has "$WORK/default.rb" "  desc \"$(cargo_value description)\"" &&
    has "$WORK/default.rb" "  homepage \"$(cargo_value repository)\"" &&
    has "$WORK/default.rb" '  license "MIT"' && r=ok
check "class, version, desc, homepage and license come out right" $r

r=fail; has "$WORK/default.rb" '    bin.install "sovran_jira"' && r=ok
check "install puts the prebuilt binary in bin" $r

r=fail
! grep -Eq 'depends_on|cargo|system "cargo"' "$WORK/default.rb" && r=ok
check "formula has no Rust dependency or source build" $r

r=fail
has "$WORK/default.rb" '  def caveats' && has "$WORK/default.rb" '        sovran_jira install' && r=ok
check "caveats tell the user to run sovran_jira install" $r

r=fail
has "$WORK/default.rb" '    assert_match "install", shell_output("#{bin}/sovran_jira --help")' && r=ok
check "test block runs sovran_jira --help" $r

expect_failure "formula requires --version" 1 "--version is required" \
    "$FORMULA" --dist "$DIST"
expect_failure "formula requires --dist" 1 "--dist is required" \
    "$FORMULA" --version 1.2.3
expect_failure "formula rejects a missing dist directory" 1 "dist directory not found" \
    "$FORMULA" --version 1.2.3 --dist "$WORK/nope"
expect_failure "formula rejects an unknown flag" 2 usage \
    "$FORMULA" --version 1.2.3 --dist "$DIST" --bogus
expect_failure "formula rejects a flag missing its value" 2 usage \
    "$FORMULA" --version 1.2.3 --dist
expect_failure "formula rejects a v-prefixed version" 1 "must not start with 'v'" \
    "$FORMULA" --version v1.2.3 --dist "$DIST"
expect_failure "formula fails when a version has no checksums" 1 "missing checksum file" \
    "$FORMULA" --version 9.9.9 --dist "$DIST"

PARTIAL="$WORK/partial"
cp -R "$DIST" "$PARTIAL"
rm "$PARTIAL/sovran_jira-1.2.3-x86_64-unknown-linux-gnu.tar.gz.sha256"
expect_failure "formula fails, printing nothing, when one checksum is missing" 1 \
    "x86_64-unknown-linux-gnu.tar.gz.sha256" "$FORMULA" --version 1.2.3 --dist "$PARTIAL"

echo "not-a-hash  sovran_jira-1.2.3-x86_64-unknown-linux-gnu.tar.gz" \
    >"$PARTIAL/sovran_jira-1.2.3-x86_64-unknown-linux-gnu.tar.gz.sha256"
expect_failure "formula rejects a malformed checksum" 1 "not a sha256" \
    "$FORMULA" --version 1.2.3 --dist "$PARTIAL"

# A copy of the scripts beside a Cargo.toml of our own, for metadata edge cases.
fake_root() {
    rm -rf "$WORK/root"
    mkdir -p "$WORK/root/scripts"
    cp "$FORMULA" "$WORK/root/scripts/formula.sh"
    printf '[package]\n%s\nrepository = "https://example.com/r"\nlicense = "MIT"\n' "$1" \
        >"$WORK/root/Cargo.toml"
}

# Single quotes on purpose: these are Ruby interpolations, not shell ones.
# shellcheck disable=SC2016
fake_root 'description = "Say #{oops} and #$x now"'
"$WORK/root/scripts/formula.sh" --version 1.2.3 --dist "$DIST" >"$WORK/escaped.rb"
r=fail
# shellcheck disable=SC2016
ruby -c "$WORK/escaped.rb" >/dev/null &&
    [ "$(ruby -e "$(grep '^  desc ' "$WORK/escaped.rb" | sed 's/^  desc /print /')")" = \
        'Say #{oops} and #$x now' ] && r=ok
check "desc is escaped so Ruby does not interpolate it" $r

fake_root 'description = "Say \"hi\""'
expect_failure "formula refuses a Cargo.toml value with a TOML escape" 1 "TOML escape" \
    "$WORK/root/scripts/formula.sh" --version 1.2.3 --dist "$DIST"

fake_root "description = \"$(printf '%080d' 0)\""
expect_failure "formula rejects a description of 80 characters" 1 "under 80" \
    "$WORK/root/scripts/formula.sh" --version 1.2.3 --dist "$DIST"

fake_root ''
expect_failure "formula fails when Cargo.toml has no description" 1 "no description" \
    "$WORK/root/scripts/formula.sh" --version 1.2.3 --dist "$DIST"

# --- tap_auth.sh --------------------------------------------------------------

TAP_AUTH="$SCRIPTS/tap_auth.sh"
tap_auth() { env -u TAP_DEPLOY_KEY -u TAP_TOKEN "$@" "$TAP_AUTH" 2>"$WORK/err"; }

r=fail; [ "$(tap_auth TAP_DEPLOY_KEY=k)" = ssh ] && r=ok
check "tap_auth picks ssh with only the deploy key" $r

r=fail; [ "$(tap_auth TAP_TOKEN=t)" = token ] && r=ok
check "tap_auth picks token with only the token" $r

r=fail; [ "$(tap_auth TAP_DEPLOY_KEY=k TAP_TOKEN=t)" = ssh ] && r=ok
check "tap_auth prefers the deploy key when both are set" $r

r=fail; [ "$(tap_auth TAP_DEPLOY_KEY= TAP_TOKEN=t)" = token ] && r=ok
check "tap_auth treats an empty deploy key as unset" $r

r=fail
out=$(tap_auth TAP_DEPLOY_KEY=secret-key TAP_TOKEN=secret-token)
! grep -q secret "$WORK/err" && [ "$out" = ssh ] && r=ok
check "tap_auth never prints a secret" $r

expect_failure "tap_auth fails, naming both secrets, when neither is set" 1 \
    "neither the TAP_DEPLOY_KEY nor the TAP_TOKEN secret is set" \
    env -u TAP_DEPLOY_KEY -u TAP_TOKEN "$TAP_AUTH"
r=fail; grep -qF docs/release/setup.md "$WORK/err" && r=ok
check "tap_auth's failure points at docs/release/setup.md" $r

expect_failure "tap_auth fails when both are empty" 1 "TAP_TOKEN" \
    env TAP_DEPLOY_KEY= TAP_TOKEN= "$TAP_AUTH"

echo
echo "$checks checks, $failures failed"
[ "$failures" -eq 0 ]
