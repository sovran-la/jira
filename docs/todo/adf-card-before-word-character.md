# A smart-link card directly followed by a word character can change issue

**Where:** `src/adf/inline_items.rs` (`card`) and `src/adf/smart_links.rs`
(`key_stands_alone`, `split`).

**What is wrong:** an `inlineCard` for a browse URL that is immediately
followed by a letter or digit can't be rendered in a form that re-parses as the
same card. The bare key fails (`ENG-7x` isn't a key), and so does the URL
(`https://.../browse/ENG-7x` is a different URL). With a digit it is worse: the
card silently becomes a link to a different issue.

**Trigger (verified):**
- ADF `[card .../browse/ENG-7, text "x"]` renders as `https://.../ENG-7x`, which
  comes back as text.
- Markdown `**https://acme.atlassian.net/browse/ENG-7**1.` loses the bold on
  the card, renders as `...ENG-71.`, and comes back as a card to **ENG-71**.

Jira's own editor produces the first shape, so it arrives through `jira_view`
and goes back out through `jira_edit`.

**Fix:** when a card is followed by a word character, render it with a
separator markdown keeps, such as `<https://.../browse/ENG-7>`. Or write the
card as an explicit markdown link to its URL. Then add the triggers as
round-trip tests, including the digit case.
