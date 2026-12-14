# shellcheck shell=bash
#
# Tests for scripts/tap_auth.sh and scripts/tap_should_update.sh. Sourced by
# test_release_scripts.sh, which provides SCRIPTS, WORK, DIST, FORMULA, check
# and expect_failure.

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

# --- tap_should_update.sh -----------------------------------------------------

SHOULD="$SCRIPTS/tap_should_update.sh"

# Write $WORK/existing.rb as formula.sh would for version $1, with the URL base
# $2 if given.
formula_at() {
    local d="$WORK/tapdist/$1" t
    mkdir -p "$d"
    for t in $TARGETS; do
        printf '%064d  x\n' 0 >"$d/sovran_jira-$1-$t.tar.gz.sha256"
    done
    "$FORMULA" --version "$1" --dist "$d" ${2:+--base-url "$2"} >"$WORK/existing.rb"
}

# The tap holds version $2; check that writing $1 gives decision $3 on stdout,
# exit 0 and a reason on stderr.
expect_decision() {
    local out status=0
    formula_at "$2"
    out=$("$SHOULD" "$1" "$WORK/existing.rb" 2>"$WORK/err") || status=$?
    if [ "$status" -eq 0 ] && [ "$out" = "$3" ] && [ -s "$WORK/err" ]; then
        check "tap at $2, release $1: $3" ok
    else
        echo "     status $status, stdout '$out', stderr: $(cat "$WORK/err")"
        check "tap at $2, release $1: $3" fail
    fi
}

r=fail
out=$("$SHOULD" 1.2.3 "$WORK/no-such-formula.rb" 2>"$WORK/err") &&
    [ "$out" = update ] && grep -q "No formula" "$WORK/err" && r=ok
check "tap_should_update writes when the tap has no formula" $r

expect_decision 1.2.4 1.2.3 update
expect_decision 1.3.0 1.2.9 update
expect_decision 2.0.0 1.9.9 update
# The same version is rewritten, so a rebuilt release's new sums reach the tap.
expect_decision 1.2.3 1.2.3 refresh
expect_decision 1.2.2 1.2.3 skip
expect_decision 0.9.9 1.0.0 skip
# Numeric, not lexical: 10 > 9.
expect_decision 0.10.0 0.9.0 update
expect_decision 0.9.0 0.10.0 skip
expect_decision 1.0.10 1.0.9 update
expect_decision 10.0.0 9.99.99 update
# Leading zeros and missing components compare by value.
expect_decision 1.2 1.2.0 refresh
expect_decision 1.02.0 1.2.0 refresh
expect_decision 1.2.0.1 1.2.0 update
expect_decision 1.1.9 1.2 skip
# A pre-release sorts below its release, and above the one before.
expect_decision 1.0.0 1.0.0-rc.1 update
expect_decision 1.0.0-rc.1 1.0.0 skip
expect_decision 1.0.0-rc.1 0.9.9 update
expect_decision 1.0.0-rc.10 1.0.0-rc.9 update
expect_decision 1.0.0-rc.1 1.0.0-rc.1 refresh
expect_decision 1.0.0-rc.9 1.0.0-rc.10 skip
expect_decision 1.0.0-rc.1.1 1.0.0-rc.1 update
expect_decision 1.0.0-beta 1.0.0-alpha update
expect_decision 1.0.0-alpha 1.0.0-1 update
expect_decision 1.0.0-alpha.1 1.0.0-alpha.beta skip
# Build metadata doesn't count.
expect_decision 1.2.3+build.2 1.2.3 refresh
expect_decision 1.2.2+build.9 1.2.3 skip

formula_at 1.2.3 "file://$WORK/dist-1.2.3"
r=fail
out=$("$SHOULD" 1.2.4 "$WORK/existing.rb" 2>"$WORK/err") && [ "$out" = update ] &&
    grep -qF "at 1.2.3" "$WORK/err" && r=ok
check "tap_should_update reads the version from file:// urls" $r

formula_at 1.2.3
sed 's/sovran_jira-1\.2\.3-x86_64-unknown-linux-gnu/sovran_jira-1.2.4-x86_64-unknown-linux-gnu/' \
    "$WORK/existing.rb" >"$WORK/mixed.rb"
expect_failure "tap_should_update fails when the url lines disagree" 1 "disagree" \
    "$SHOULD" 1.2.5 "$WORK/mixed.rb"

grep -v '^ *url ' "$WORK/existing.rb" >"$WORK/no-url.rb"
expect_failure "tap_should_update fails when the formula has no release url" 1 \
    "no release url" "$SHOULD" 1.2.5 "$WORK/no-url.rb"

sed 's/sovran_jira-1\.2\.3-/sovran_jira-1..3-/' "$WORK/existing.rb" >"$WORK/bad-old.rb"
expect_failure "tap_should_update fails on an unreadable existing version" 1 \
    "invalid version: '1..3'" "$SHOULD" 1.2.5 "$WORK/bad-old.rb"

for bad in '' v1.2.3 1.2. .1.2 1..2 1.2.3- 1.2.3+ 1.2.3-rc..1 1.2.3-rc/1 1.x.3; do
    expect_failure "tap_should_update rejects the version '$bad'" 1 "invalid version" \
        "$SHOULD" "$bad" "$WORK/existing.rb"
done

expect_failure "tap_should_update rejects one argument" 2 usage "$SHOULD" 1.2.3
expect_failure "tap_should_update rejects three arguments" 2 usage "$SHOULD" 1.2.3 a b
