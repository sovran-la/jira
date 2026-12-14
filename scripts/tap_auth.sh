#!/usr/bin/env bash
#
# Choose how the release workflow authenticates to the Homebrew tap.
#
#   TAP_DEPLOY_KEY=... TAP_TOKEN=... scripts/tap_auth.sh
#
# Prints `ssh` when TAP_DEPLOY_KEY is set (it wins when both are), `token`
# when only TAP_TOKEN is, and fails naming both secrets when neither is. Only
# whether each is empty is looked at; neither value is ever printed.

set -euo pipefail

if [ -n "${TAP_DEPLOY_KEY:-}" ]; then
    echo ssh
elif [ -n "${TAP_TOKEN:-}" ]; then
    echo token
else
    echo "error: neither the TAP_DEPLOY_KEY nor the TAP_TOKEN secret is set, so the" \
        "Homebrew tap cannot be updated. See docs/release/setup.md." >&2
    exit 1
fi
