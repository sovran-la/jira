# ADF → markdown writes emphasis delimiters CommonMark can't reopen

**Where:** `src/adf/inline_md.rs`, `Writer::open` / `close_to`.

**What is wrong:** when a marked run sits flush against unmarked text or a
punctuation-only run, the renderer writes `**`/`_` delimiters that aren't left-
or right-flanking by CommonMark's rules. On the next parse they are literal
asterisks and underscores, so the bold or italic is lost and stray `**` appear
in the text. This is the main reason generated documents aren't a round-trip
fixed point.

**Triggers (verified by the fixer):**
- markdown `alpha***x***` renders as `alpha**_x_**`, which re-parses with a
  literal `**`;
- ADF `[text "a", text "." with strong]` renders as `a**.**`, which re-parses as
  literal text;
- `**x****ENG-12**`.

Fix R-01 (headings inside a quote or list item become bold paragraphs) makes
this more frequent. A card can't carry marks, so it splits the bold, for
example `OPS-3**! é**`.

**Fix:** either have the renderer move transparent items (cards, hard breaks)
inside the delimiters of the neighbouring text when that is safe, or fall back
to `<strong>`-free forms. Alternatively, have `to_adf` drop marks markdown
can't express. Add the triggers above as round-trip tests.
