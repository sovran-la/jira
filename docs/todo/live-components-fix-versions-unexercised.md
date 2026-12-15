# Unverified live: setting real components and fix versions

**Where:** `tests/live/fields.rs`,
`test_components_and_fix_versions_or_the_projects_refusal`, and the
`components` and `fix_versions` arguments of `jira_create` and `jira_edit`.

**What is unknown:** the test has two branches. When the project offers
components or versions, it sets the first one, reads it back, then clears it
with `[]`. When it offers none, it checks the tool's refusal instead. The live
project used for the 0.2.0 run has no components and no versions, so only the
refusal branch ran against real Jira. Setting and clearing real values is
covered by the offline tests against the fake, but Jira's own handling of the
`{"components": [{"id": ...}]}` and `{"fixVersions": [{"id": ...}]}` writes, and
of `[]` to clear them, hasn't been seen live.

**To settle it:** add one component and one version to the live project by
hand (the suite never changes project settings), run the live suite, and check
that both branches' first arm ran. Then record the result in
`docs/live-tests.md`.
