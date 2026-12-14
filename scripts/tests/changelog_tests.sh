# shellcheck shell=bash
#
# Tests for scripts/changelog_notes.sh. Sourced by test_release_scripts.sh,
# which provides SCRIPTS, WORK, check and expect_failure.

NOTES="$SCRIPTS/changelog_notes.sh"
CL="$WORK/CHANGELOG.md"

cat >"$CL" <<'EOF'
# Changelog

Intro text that belongs to no version.

## 1.2.0

### Added

- A new tool.

## v1.1.0

- Fixed a thing.


## 1.0.0
## 0.9.0

- Old news.
EOF

r=fail
[ "$("$NOTES" 1.2.0 "$CL")" = "$(printf '### Added\n\n- A new tool.')" ] && r=ok
check "changelog_notes prints the section up to the next version heading" $r

r=fail
[ "$("$NOTES" 1.1.0 "$CL")" = "- Fixed a thing." ] && r=ok
check "changelog_notes accepts a v-prefixed heading and trims blank lines" $r

r=fail
[ "$("$NOTES" 0.9.0 "$CL")" = "- Old news." ] && r=ok
check "changelog_notes reads the last section to the end of the file" $r

r=fail
[ "$("$NOTES" 1.2.0 "$CL" | grep -c Intro)" = 0 ] && r=ok
check "changelog_notes leaves out text above the first heading" $r

r=fail
(cd "$WORK" && [ "$("$NOTES" 1.1.0)" = "- Fixed a thing." ]) && r=ok
check "changelog_notes defaults to CHANGELOG.md in the current directory" $r

expect_failure "changelog_notes fails on a version with no heading" 1 \
    "no notes under '## 3.0.0'" "$NOTES" 3.0.0 "$CL"

expect_failure "changelog_notes fails on a heading with nothing under it" 1 \
    "no notes under '## 1.0.0'" "$NOTES" 1.0.0 "$CL"

expect_failure "changelog_notes does not match a version prefix" 1 \
    "no notes under '## 1.2'" "$NOTES" 1.2 "$CL"

expect_failure "changelog_notes fails when the changelog is missing" 1 \
    "not found" "$NOTES" 1.2.0 "$WORK/nope.md"

expect_failure "changelog_notes needs a version" 2 "usage" "$NOTES" ""

expect_failure "changelog_notes rejects extra arguments" 2 "usage" \
    "$NOTES" 1.2.0 "$CL" extra
