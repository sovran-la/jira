#!/usr/bin/env bash
#
# Decide whether the release workflow should write a formula to the tap.
#
#   scripts/tap_should_update.sh <version> <existing formula>
#
# Prints one word, with a line saying why on stderr:
#
#   update   the formula file doesn't exist, or <version> is newer than the
#            version it installs;
#   refresh  <version> is the same version. Rewriting it from the published
#            checksums changes nothing on a plain re-run, but fixes the sums
#            after a release was deleted and rebuilt with new bytes;
#   skip     <version> is older, so an old tag's run never downgrades the tap.
#
# Fails when either version can't be read.
#
# The formula has no `version` line (Homebrew reads it from the URL), so the
# existing version comes from its url lines, which must all agree.
#
# Versions compare as semver: numeric components numerically, a pre-release
# below its release (1.0.0-rc.1 < 1.0.0), and build metadata (+...) ignored.

set -euo pipefail
# String comparisons below are byte order, whatever the runner's locale.
LC_ALL=C

NAME=sovran_jira

fail() {
    echo "error: $*" >&2
    exit 1
}

[ $# -eq 2 ] || { echo "usage: $0 <version> <existing formula>" >&2; exit 2; }
new=$1
formula=$2

# Exits unless $1 is <digits>(.<digits>)* with an optional -<pre-release> and
# +<build>, the pre-release being dot-separated [0-9A-Za-z-] identifiers.
check_version() {
    local core=${1%%[-+]*} rest pre
    case $core in '' | .* | *. | *..* | *[!0-9.]*) fail "invalid version: '$1'" ;; esac
    rest=${1#"$core"}
    pre=${rest%%+*}
    case $pre in
        '') ;;
        -) fail "invalid version: '$1'" ;;
        -*) case ${pre#-} in .* | *. | *..* | *[!0-9A-Za-z.-]*) fail "invalid version: '$1'" ;; esac ;;
    esac
    case $rest in *+) fail "invalid version: '$1'" ;; esac
}

# Prints -1, 0 or 1 for two digit strings of any length.
cmp_num() {
    local a=${1#"${1%%[!0]*}"} b=${2#"${2%%[!0]*}"}
    a=${a:-0}
    b=${b:-0}
    if [ ${#a} -ne ${#b} ]; then
        [ ${#a} -lt ${#b} ] && echo -1 || echo 1
    elif [ "$a" = "$b" ]; then
        echo 0
    elif [[ $a < $b ]]; then
        echo -1
    else
        echo 1
    fi
}

# Prints -1, 0 or 1 for two pre-release identifiers: numeric ones compare
# numerically and sort below alphanumeric ones, which compare in byte order.
cmp_ident() {
    case $1 in *[!0-9]*) local an=0 ;; *) local an=1 ;; esac
    case $2 in *[!0-9]*) local bn=0 ;; *) local bn=1 ;; esac
    if [ $an = 1 ] && [ $bn = 1 ]; then
        cmp_num "$1" "$2"
    elif [ $an = 1 ]; then
        echo -1
    elif [ $bn = 1 ]; then
        echo 1
    elif [ "$1" = "$2" ]; then
        echo 0
    elif [[ $1 < $2 ]]; then
        echo -1
    else
        echo 1
    fi
}

# Prints -1, 0 or 1 comparing two dot-separated lists with $3 as the per-item
# comparison. Missing items count as $4: `0` for a version core, where 1.2
# equals 1.2.0, and empty for a pre-release, where the shorter list is lower.
cmp_lists() {
    local a=$1 b=$2 cmp=$3 pad=$4 x y r
    while [ -n "$a" ] || [ -n "$b" ]; do
        x=${a%%.*} y=${b%%.*}
        case $a in *.*) a=${a#*.} ;; *) a= ;; esac
        case $b in *.*) b=${b#*.} ;; *) b= ;; esac
        if [ -z "$x" ] && [ -z "$pad" ]; then echo -1; return; fi
        if [ -z "$y" ] && [ -z "$pad" ]; then echo 1; return; fi
        r=$("$cmp" "${x:-$pad}" "${y:-$pad}")
        [ "$r" = 0 ] || { echo "$r"; return; }
    done
    echo 0
}

# Prints -1, 0 or 1 for two versions check_version accepts.
cmp_version() {
    local a=${1%%+*} b=${2%%+*} r apre='' bpre=''
    case $a in *-*) apre=${a#*-} ;; esac
    case $b in *-*) bpre=${b#*-} ;; esac
    r=$(cmp_lists "${a%%-*}" "${b%%-*}" cmp_num 0)
    if [ "$r" != 0 ]; then
        echo "$r"
    elif [ -z "$apre" ] && [ -z "$bpre" ]; then
        echo 0
    elif [ -z "$apre" ]; then
        echo 1
    elif [ -z "$bpre" ]; then
        echo -1
    else
        cmp_lists "$apre" "$bpre" cmp_ident ''
    fi
}

check_version "$new"

if [ ! -e "$formula" ]; then
    echo "No formula in the tap yet; writing $new." >&2
    echo update
    exit 0
fi

# The version in each url line's file name, between "<name>-" and "-<target>".
versions=$(sed -n -E \
    "s#^ *url \".*/$NAME-([0-9A-Za-z.+-]+)-(aarch64|x86_64)-(apple-darwin|unknown-linux-gnu)\\.tar\\.gz\"\$#\\1#p" \
    "$formula" | sort -u)
[ -n "$versions" ] || fail "no release url with a version in $formula"
[ "$(printf '%s\n' "$versions" | wc -l | tr -d ' ')" = 1 ] ||
    fail "the url lines in $formula disagree on the version: $(printf '%s\n' "$versions" | tr '\n' ' ')"
old=$versions
check_version "$old"

case $(cmp_version "$new" "$old") in
    1)
        echo "The tap's formula is at $old; writing $new." >&2
        echo update
        ;;
    0)
        echo "The tap's formula is already at $old; rewriting it, which changes" \
            "nothing unless the release's checksums have." >&2
        echo refresh
        ;;
    *)
        echo "Leaving the tap's formula at $old: $new is older." >&2
        echo skip
        ;;
esac
