# A list item whose first child is a list may be rejected by Jira

**Where:** `src/adf/nesting.rs` / `src/adf/frames.rs` (markdown → ADF list
items) and the strict test checker `src/adf/tests/validity.rs`.

**What is wrong:** the published `@atlaskit/adf-schema` `full.json` lets a
`listItem` hold its children in any order, so `- - x` (an item whose first
child is a nested list) validates and the checker accepts it. Older ProseMirror
`listItem` specs require the first child to be a paragraph, codeBlock or
mediaSingle. If Jira's server-side validator enforces that content expression,
such a body is refused with a 400.

**Trigger:** `jira_comment` or `jira_create` with markdown like `- - nested
first` or `1. - x`. This can't be verified without a live site.

**Fix:** in the live suite, post a comment with `- - x` and see whether Jira
accepts it. If it doesn't, insert an empty paragraph before a leading nested
list (or merge the list into the previous item) in `nesting.rs`, and tighten the
checker to require a paragraph, codeBlock or mediaSingle first.
