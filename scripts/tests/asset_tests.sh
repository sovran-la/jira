# shellcheck shell=bash
#
# Tests for scripts/missing_assets.sh. Sourced by test_release_scripts.sh,
# which provides SCRIPTS, WORK, DIST (all four 1.2.3 targets), TARGETS, check
# and expect_failure.

# --- missing_assets.sh --------------------------------------------------------

MISSING="$SCRIPTS/missing_assets.sh"

# Asset names for the given targets, tarball and .sha256 each.
assets_for() {
    local t
    for t in "$@"; do
        echo "sovran_jira-1.2.3-$t.tar.gz"
        echo "sovran_jira-1.2.3-$t.tar.gz.sha256"
    done
}

# Every asset name for all four targets.
all_assets() {
    # TARGETS is a space-separated list, split on purpose.
    # shellcheck disable=SC2086
    assets_for $TARGETS
}

r=fail
out=$(printf '' | "$MISSING" "$DIST") &&
    [ "$(printf '%s\n' "$out" | sort)" = "$(all_assets | sed "s#^#$DIST/#" | sort)" ] && r=ok
check "missing_assets lists every pair for a release with no assets" $r

r=fail; out=$(all_assets | "$MISSING" "$DIST") && [ -z "$out" ] && r=ok
check "missing_assets lists nothing when every asset is published" $r

r=fail
out=$(assets_for aarch64-apple-darwin x86_64-unknown-linux-gnu | "$MISSING" "$DIST/") &&
    [ "$(printf '%s\n' "$out" | sort)" = \
        "$(assets_for x86_64-apple-darwin aarch64-unknown-linux-gnu | sed "s#^#$DIST/#" | sort)" ] && r=ok
check "missing_assets lists only the pairs the release lacks" $r

r=fail
out=$( (assets_for aarch64-apple-darwin; echo notes.txt; echo "sovran_jira-1.2.3-x86_64-apple-darwin.tar.gz.bak") |
    "$MISSING" "$DIST") && printf '%s\n' "$out" | grep -qxF "$DIST/sovran_jira-1.2.3-x86_64-apple-darwin.tar.gz" &&
    [ "$(printf '%s\n' "$out" | wc -l | tr -d ' ')" = 6 ] && r=ok
check "missing_assets matches whole names, not prefixes" $r

expect_failure "missing_assets fails when only a tarball is published" 1 \
    "only one of sovran_jira-1.2.3-x86_64-apple-darwin.tar.gz" \
    sh -c "echo sovran_jira-1.2.3-x86_64-apple-darwin.tar.gz | '$MISSING' '$DIST'"
expect_failure "missing_assets fails when only a .sha256 is published" 1 "Delete the release" \
    sh -c "echo sovran_jira-1.2.3-aarch64-unknown-linux-gnu.tar.gz.sha256 | '$MISSING' '$DIST'"

mkdir -p "$WORK/no-sum" "$WORK/empty-dist"
cp "$DIST/sovran_jira-1.2.3-aarch64-apple-darwin.tar.gz" "$WORK/no-sum/"
expect_failure "missing_assets fails when a tarball has no checksum file" 1 "no checksum file" \
    sh -c "printf '' | '$MISSING' '$WORK/no-sum'"
expect_failure "missing_assets fails on a dist with no tarballs" 1 "no tarballs" \
    sh -c "printf '' | '$MISSING' '$WORK/empty-dist'"
expect_failure "missing_assets fails on a missing dist" 1 "dist directory not found" \
    sh -c "printf '' | '$MISSING' '$WORK/nope'"
expect_failure "missing_assets rejects no arguments" 2 usage "$MISSING" </dev/null
