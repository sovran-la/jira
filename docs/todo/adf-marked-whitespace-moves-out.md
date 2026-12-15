# Marked whitespace moves out of its emphasis on a round trip

**Where:** `src/adf/inline_writer.rs` / `src/adf/inline_md.rs` (delimiters are
closed and reopened around whitespace).

**What is wrong:** whitespace that carries a mark, at a point where the marks
change, is written outside the delimiters, because a delimiter run next to a
space can't open or close. The text survives; the whitespace loses its mark.
Visible only as a change in the stored ADF, not in what Jira shows, but it
means a viewed-and-edited document isn't identical to the original.

**Trigger (verified on 0.1.1's tree):** markdown `*x y ~~a_b~~*` (one italic
run with a struck part) renders as `*x y* *~~a_b~~*`; the space before the
struck part is no longer italic. The emphasis fuzz test added for 0.1.1 also
found whitespace-only marked text nodes, including one next to a hard break in
a heading, that take two rounds to settle. It excludes them for now; the
behavior predates that change.

**Fix:** decide whether this is worth fixing at all (it is invisible in Jira).
If so, keep whitespace inside an enclosing run where one spans it, and add the
fuzz exclusions back as inputs.
