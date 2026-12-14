#!/usr/bin/env bash
#
# Print the Homebrew formula for a sovran_jira release.
#
#   scripts/formula.sh --version <version> --dist <dir> [--base-url <url>]
#
# <dir> holds the .sha256 files scripts/package.sh wrote for all four targets.
# --base-url is where the tarballs are downloaded from; it defaults to the
# GitHub release for the tag, and a file:// URL points a local test tap at a
# dist directory instead. desc, homepage and license come from Cargo.toml.
#
# The formula installs the prebuilt binary, so users need no Rust toolchain.
# It has no `version` line: Homebrew reads the version from the url file names,
# and scripts/tap_should_update.sh reads it back from them too.

set -euo pipefail

NAME=sovran_jira
ROOT=$(cd "$(dirname "$0")/.." && pwd)

usage() {
    echo "usage: $0 --version <version> --dist <dir> [--base-url <url>]" >&2
    exit 2
}

fail() {
    echo "error: $*" >&2
    exit 1
}

version=
dist=
base_url=
while [ $# -gt 0 ]; do
    case $1 in
        --version | --dist | --base-url)
            [ $# -ge 2 ] || usage
            case $1 in
                --version) version=$2 ;;
                --dist) dist=$2 ;;
                --base-url) base_url=$2 ;;
            esac
            shift 2
            ;;
        *) usage ;;
    esac
done

[ -n "$version" ] || fail "--version is required"
[ -n "$dist" ] || fail "--dist is required"
[ -d "$dist" ] || fail "dist directory not found: $dist"
case $version in
    v*) fail "version must not start with 'v': $version" ;;
    *[!0-9A-Za-z.+-]*) fail "invalid version: '$version'" ;;
esac

base_url=${base_url:-https://github.com/sovran-la/jira/releases/download/v$version}
base_url=${base_url%/}

# The first `key = "value"` in Cargo.toml, which is the [package] table's. This
# reads the raw TOML text, so a value with an escape in it is refused rather
# than copied through undecoded.
cargo_field() {
    local value
    value=$(sed -n "s/^$1 = \"\(.*\)\"\$/\1/p" "$ROOT/Cargo.toml" | head -n 1)
    [ -n "$value" ] || fail "Cargo.toml has no $1"
    case $value in
        *\\*) fail "Cargo.toml $1 has a TOML escape, which this script does not decode" ;;
    esac
    printf '%s' "$value"
}

# Escape for a Ruby double-quoted string literal.
ruby_string() {
    printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/#/\\#/g'
}

# One assignment per lookup: a failure nested inside another command
# substitution would be lost.
desc=$(cargo_field description)
homepage=$(cargo_field repository)
license=$(cargo_field license)
# brew style (FormulaAudit/Desc) rejects a desc of 80 characters or more.
[ ${#desc} -lt 80 ] || fail "Cargo.toml description is ${#desc} characters; Homebrew needs under 80"
desc=$(ruby_string "$desc")
homepage=$(ruby_string "$homepage")
license=$(ruby_string "$license")

# The sha256 of one target's tarball, from the .sha256 package.sh wrote.
sha256_for() {
    local file="$dist/$NAME-$version-$1.tar.gz.sha256" sum
    [ -f "$file" ] || fail "missing checksum file: $file"
    sum=$(awk 'NR == 1 { print $1 }' "$file")
    case $sum in
        *[!0-9a-f]*) fail "not a sha256 in $file: '$sum'" ;;
    esac
    [ ${#sum} -eq 64 ] || fail "not a sha256 in $file: '$sum'"
    printf '%s' "$sum"
}

# One url/sha256 pair, indented for an on_<os> { on_<arch> } block.
# Runs in a command substitution, which does not inherit `set -e`, hence the
# explicit `|| exit`.
source_for() {
    local url sum
    url=$(ruby_string "$base_url/$NAME-$version-$1.tar.gz") || exit 1
    sum=$(sha256_for "$1") || exit 1
    printf '      url "%s"\n' "$url"
    printf '      sha256 "%s"\n' "$sum"
}

# Build every block before printing, so a missing checksum prints nothing.
mac_arm=$(source_for aarch64-apple-darwin)
mac_intel=$(source_for x86_64-apple-darwin)
linux_arm=$(source_for aarch64-unknown-linux-gnu)
linux_intel=$(source_for x86_64-unknown-linux-gnu)

cat <<EOF
class SovranJira < Formula
  desc "$desc"
  homepage "$homepage"
  license "$license"

  on_macos do
    on_arm do
$mac_arm
    end
    on_intel do
$mac_intel
    end
  end

  on_linux do
    on_arm do
$linux_arm
    end
    on_intel do
$linux_intel
    end
  end

  def install
    bin.install "$NAME"
  end

  def caveats
    <<~EOS
      To set up Jira and add $NAME to your MCP clients, run:
        $NAME install
    EOS
  end

  test do
    assert_match "install", shell_output("#{bin}/$NAME --help")
  end
end
EOF
