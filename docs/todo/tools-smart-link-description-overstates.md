# Tool descriptions say every bare issue key becomes a link

**Where:** `src/tools/comment.rs` (the `body` description) and
`src/tools/create.rs` (the `description` description). Both say "bare issue keys
become links". Check `src/tools/edit.rs` as well.

**What is wrong:** review finding R-03 changed markdown → ADF to link only
bare keys whose project is one of the configured projects, so that `UTF-8` or
`SHA-256` don't become broken issue cards. Browse URLs still always link. The
schema descriptions the agent reads still promise every bare key.

**Trigger:** an agent writes a comment mentioning `DATA-7` from a project the
user didn't configure, expects a smart link, and gets plain text. It may then
claim the comment links the issue when it doesn't.

**Fix:** reword to "issue keys of the configured projects, and full browse
URLs, become smart links", and assert the wording in the tools/list schema
test.
