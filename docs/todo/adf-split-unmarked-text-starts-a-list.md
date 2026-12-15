# Split unmarked text nodes can render as list or heading syntax

**Where:** `src/adf/inline_md.rs`, `render_within`: with no marks to check,
it returns before the step that joins adjacent unmarked text nodes, so each
node is escaped on its own.

**What is wrong:** line-start escaping looks at one text node at a time. When
a paragraph's text is split across nodes, the marker a later node completes
is never escaped. The paragraph then re-parses as a list, and its text is
lost.

**Trigger (verified on 0.1.1's tree):** ADF paragraph
`[text "1", text "."]` renders as `1.`, which re-parses as an empty ordered
list. `"1"` then `")"` does the same. The fix round for the 0.1.1 review found
it in 7 of 200k random paragraphs, with the same result before and after that
change. Jira normally merges adjacent text nodes with the same marks, so it
needs unusual ADF to show up.

**Fix:** join adjacent text nodes with identical marks
(`inline_adf::merge`) before the first write in `render_within`, and add the
trigger as a test. Also check other line-start markers that could be split
(`#`, `-`, `+`, `>`).
