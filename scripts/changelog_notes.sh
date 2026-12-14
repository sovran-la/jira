#!/usr/bin/env bash
#
# Print the release notes for one version from CHANGELOG.md.
#
#   scripts/changelog_notes.sh <version> [changelog]
#
# The notes are everything under the `## <version>` (or `## v<version>`)
# heading, up to the next `## ` heading, with leading and trailing blank lines
# dropped. The changelog defaults to CHANGELOG.md in the current directory.
#
# Fails, printing nothing on stdout, when the changelog is missing, the version
# has no heading, or the heading has nothing under it: a release without notes
# is a release someone forgot to write up.

set -euo pipefail

if [ $# -lt 1 ] || [ $# -gt 2 ] || [ -z "$1" ]; then
    echo "usage: $0 <version> [changelog]" >&2
    exit 2
fi

version=$1
changelog=${2:-CHANGELOG.md}

if [ ! -f "$changelog" ]; then
    echo "error: $changelog not found" >&2
    exit 1
fi

# Collects the section, then prints it from its first to its last non-blank
# line, so the trimming doesn't depend on which sed is installed.
notes=$(awk -v v="$version" '
    $0 == "## " v || $0 == "## v" v { found = 1; next }
    found && /^## / { exit }
    found {
        lines[++n] = $0
        if ($0 ~ /[^[:space:]]/) { if (!first) first = n; last = n }
    }
    END { for (i = first; first && i <= last; i++) print lines[i] }
' "$changelog")

if [ -z "$(printf '%s' "$notes" | tr -d '[:space:]')" ]; then
    echo "error: $changelog has no notes under '## $version'; write them first" >&2
    exit 1
fi

printf '%s\n' "$notes"
