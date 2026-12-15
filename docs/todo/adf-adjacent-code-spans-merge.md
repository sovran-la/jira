# Adjacent code nodes render as one code span

**Where:** `src/adf/inline_writer.rs` (the code-span rendering, via
`src/adf/escape.rs`).

**What is wrong:** two adjacent ADF text nodes that both carry the `code` mark
but differ in another mark (so they aren't merged) are written back to back,
each as its own code span. CommonMark reads the backticks between them as part
of one longer code span, so the text and its marks change on the next parse.

**Trigger (verified on 0.1.1's tree):** ADF
`[text "c" code, text "c" code+strong]` renders as `` `c``c` ``, which
re-parses as one code node with text ``c``c``. Editing the viewed markdown and
writing it back through `jira_edit` stores the backticks as text. Found by the
emphasis fuzz test added for 0.1.1, which excludes this shape for now; it
predates that change.

**Fix:** separate adjacent code spans so neither run of backticks touches the
other (for example, merge them into one span when the only difference is a
mark markdown can't put on code, or pick fence lengths that can't pair across
the boundary), and add the trigger to the fuzz test's inputs.
