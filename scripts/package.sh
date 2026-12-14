#!/usr/bin/env bash
#
# Package a built sovran_jira binary for one target.
#
#   scripts/package.sh <binary> <version> <target> [dist-dir]
#
# Writes <dist-dir>/sovran_jira-<version>-<target>.tar.gz, holding only the
# executable `sovran_jira` at the archive root, and a .sha256 beside it in
# `shasum -a 256` format so `shasum -a 256 -c` verifies it from <dist-dir>.
# dist-dir defaults to ./dist.
#
# The release workflow and local Homebrew testing both use this, so it sticks
# to bash 3.2 and tools that behave the same on macOS (BSD) and Linux (GNU).

set -euo pipefail

NAME=sovran_jira

usage() {
    echo "usage: $0 <binary> <version> <target> [dist-dir]" >&2
    exit 2
}

fail() {
    echo "error: $*" >&2
    exit 1
}

[ $# -ge 3 ] && [ $# -le 4 ] || usage

binary=$1
version=$2
target=$3
dist=${4:-dist}

[ -f "$binary" ] || fail "binary not found: $binary"
[ -x "$binary" ] || fail "binary is not executable: $binary"

# The version and target end up in a file name and a URL, so keep them to the
# characters a semver version and a target triple actually use.
case $version in
    v*) fail "version must not start with 'v': $version" ;;
    "" | *[!0-9A-Za-z.+-]*) fail "invalid version: '$version'" ;;
esac
case $target in
    "" | *[!0-9A-Za-z._-]*) fail "invalid target: '$target'" ;;
esac

mkdir -p "$dist"
dist=$(cd "$dist" && pwd)
archive="$NAME-$version-$target.tar.gz"

stage=$(mktemp -d "$dist/.stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT

cp "$binary" "$stage/$NAME"
chmod 755 "$stage/$NAME"

# COPYFILE_DISABLE keeps macOS tar from adding AppleDouble (._*) entries.
(cd "$stage" && COPYFILE_DISABLE=1 tar -czf "$dist/$archive" "$NAME")
# shasum ships with macOS; minimal Linux images may only have coreutils'
# sha256sum, which writes the same "<hash>  <file>" line.
if command -v shasum >/dev/null; then
    sha256() { shasum -a 256 "$@"; }
else
    sha256() { sha256sum "$@"; }
fi
(cd "$dist" && sha256 "$archive" > "$archive.sha256")

echo "$dist/$archive"
