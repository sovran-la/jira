# A status lozenge or attachment followed by `(...)` turns into a link

**Where:** `src/adf/inline_items.rs`, the `"status"` arm (`format!("[{}]", ...)`)
and the `[attachment: ...]` rendering. Both leave their outer brackets
unescaped.

**What is wrong:** the rendered `[DONE]` or `[attachment: x.png]` is followed
directly by text that starts with `(`. Markdown then reads the pair as an
inline link. When `jira_view`'s markdown is edited and written back through
`jira_edit`, the lozenge text becomes a link mark and the URL in parentheses
disappears into it.

**Trigger (verified):** ADF `[status "done", text "(https://e.com)"]` renders as
`[DONE](https://e.com)`, which re-parses as a link with text `DONE`.

**Fix:** escape the brackets in these readable fallbacks (`\[DONE\]`,
`\[attachment: x.png\]`), or put a separator before a following `(`. Add
round-trip tests for both.
