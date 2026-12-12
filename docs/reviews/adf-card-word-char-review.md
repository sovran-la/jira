# Review: smart-link card next to a word character (PR #3)

Review date: 2026-12-12. Full review, the only round this change gets.

## Summary

The commit fixes `docs/todo/adf-card-before-word-character.md`. A card that a
word character would run into now renders as `[url](url)`, and markdown → ADF
reads an inline link whose whole text is its own site browse URL back as a
card. The ADF → markdown half (`card_md.rs`) is solid. Across about 150,000
fuzzed card-adjacency documents in five block contexts, no card that
round-tripped at `db4a5df` breaks at `97fb67d`. Card-identity failures drop
from 103,885 to 15,850. With the F-03 one-liner applied, no card changes or
disappears at all. Both todo triggers are fixed, and the required neighbours
are tested with exact markdown and ADF.

The markdown → ADF half (`links.rs`) has one real regression. Its node-count
truncation assumes every `Text` event inside a candidate link became a child
node. Inside an image's alt text that is false, so ordinary text **before**
the image is deleted and a card appears in its place (F-01). The PR's claim
that "ADF → markdown never writes a link mark in that form" is also false: a
link mark whose text is split across nodes renders as `[url](url)` and now
comes back as a card (F-02).

## Scope and Evidence

- **Reviewed:** base `db4a5df3c7d3773d8a3361a403c55ef59cda0eb5`, head
  `97fb67d46a6ffc64e94533551c180280f11af8b5`, range `db4a5df..97fb67d`. That
  is one commit, 14 files, +876/−90. The PR #3 head SHA matches
  `97fb67d46a6ffc64e94533551c180280f11af8b5`. The PR is an open draft in a
  private repo.
- **Uncommitted inputs:** none reviewed. `docs/loops/` is untracked and was
  not read. This report is the only file the review added.
- **Contract:** the deleted todo (`git show
  db4a5df:docs/todo/adf-card-before-word-character.md`) and the brief's
  requirements. Settled rules: `docs/reviews/v1-review.md` R-01, R-03 and
  R-11, and the `src/adf/mod.rs` docs. There is no REVIEW.md or AGENTS.md.
- **Independence:** I formed the findings before reading the PR description.
  The PR's central claim ("a link mark never renders as `[url](url)`") is
  refuted by F-02.
- **CI (`gh pr checks 3`):** macos-latest pass, ubuntu-latest pass.
- **Local checks:** run in an isolated copy at
  `/Users/bsneed/work/sovran.la/jira-adfcard-review-probe`, made with `git
  archive 97fb67d`, using the target dir from the brief:
  - `cargo test`: 473 + 0 + 4 + 2 + 3 passed, 0 failed.
  - `cargo clippy --all-targets -- -D warnings`: clean.
  - `cargo fmt --check`: clean.
- **Probes** (integration tests in the probe copy, using only the public
  `markdown_to_adf` and `adf_to_markdown`):
  1. **Adjacency fuzz.** 17 card URLs: plain, query, fragment, `_`, `*`,
     `|`, `&`, `&amp;`, `(b)`, trailing `)`, `!`, `~~`, `` ` ``, `[y]`,
     `é`, http, and upper-case host. 42 neighbour texts, with marks none,
     strong, em, strike, code and link, plus hardBreak, mention, date, card,
     emoji and status. Shapes: card alone, card+neighbour, neighbour+card,
     and plain or bold prefix+card+neighbour. Each shape ran in a paragraph,
     heading, table cell, list item and blockquote: 149,685 documents. The
     same probe ran against a `db4a5df` copy.
     - Card-identity failures, excluding the by-design case where a text
       neighbour `ENG-8` becomes a card: base 103,885, head 13,100. All of
       the head's failures also fail at base, so there are no regressions.
     - All remaining head failures come from the URLs ending in `)`, `!`,
       `(b)` or `[y]` (F-03).
     - Whole-ADF differences new at head: 0. Every newly differing case was a
       card failure at base.
     - Second-round instabilities new at head: 65. These are the
       already-documented `adf-unreopenable-emphasis` todo, reached now that
       round 1 succeeds.
  2. **Markdown shapes.** Image wrapping a self-link (F-01). Title
     attribute, soft break inside the link text, tight list, task list,
     quote, table cell, heading. Entities (`&#45;`, `&amp;`) and escapes in
     the link text. Nested `[[u](u)](u)`, lowercase key, `ENG-1x`,
     `ENG-1/`, `:443`, and leading or trailing space in the link text. All
     behave as intended except the image case.
  3. **Link-mark shapes from ADF** (F-02): split link text, underline, a
     trailing `\n`, link+mention+link, and link+card.
  4. **Panic probe:** malformed neighbours (non-objects, missing or
     non-string text, bad marks, empty, `https://` and multibyte URLs) on
     both sides of a card in five URL variants. No panics.
  5. **Mutation testing** of the new logic. There were 14 hand mutants
     against `src/adf`. 12 were killed by the PR's tests. M3 (always treat
     newly opened delimiters as separate) survives, and I showed it is not
     equivalent (F-04). M11 (drop the link arm of `open_before`) survives;
     it only changes the chosen form, and both forms are correct (F-04,
     note).
  6. **Fix validation:** I applied the three suggested fixes below in the
     probe copy. The targeted repros pass, the full existing suite still
     passes, and the adjacency fuzz then shows 0 card-identity failures.
- **File sizes:**
  - `card_md.rs` 179, `links.rs` 95, `card_forms.rs` 111,
    `card_neighbours.rs` 206 and `link_cards.rs` 218 lines.
  - `to_adf.rs` shrank from 308 to 302 lines. `from_adf.rs` is unchanged at
    303. Both were already over 300 at base; neither grew.
- **Other constraints:**
  - No async or Tokio, no new dependencies, no version bump.
  - Nothing employer-specific in the diff (grep came back clean).
  - Only the one todo file was deleted.
  - No existing assertion changed: `fixed_point.rs` only widened
    visibility, and `round_trip.rs` only added corpus entries.
- **Not verified:** behaviour against real Jira (no network, as the brief
  required).

## Checklist Results

### 1. Panic & Crash Paths

No issues found. I checked `card_md.rs`:
- `nodes[p]` with `p = i - 1`, reached via `checked_sub`.
- `nodes[..i]`.
- `chars().next_back()` instead of byte slicing.
- `rsplit` on chars in `ends_in_url`.

I also checked `links.rs`, where `children.len() - self.nodes` is guarded
by `self.nodes > children.len()`. The panic probe with malformed and
multibyte neighbours ran clean. `level as u8` in `to_adf.rs` is correct:
pulldown-cmark 0.13.6 declares `H1 = 1`.

### 2. Concurrency & Thread Safety

Not applicable: pure, single-threaded conversion functions.

### 3. Resource Management

No issues found. The fuzz covered the new string building; no unbounded
growth beyond the input.

### 4. Error Handling & System Boundaries

F-01 (markdown input crossing into the builder corrupts adjacent nodes). No
other issues: malformed ADF neighbours degrade to OPAQUE, as documented.

### 5. Input Validation & Security

No issues found. There are no new capabilities (network, subprocess, env,
filesystem) and no new dependencies. In the explicit form, the link
destination escapes `\`, `|` and `&` and wraps `<>` when needed. I verified
URLs containing `|`, `&amp;`, `(b)`, `*` and `_` inside table cells
(`test_card_urls_with_markdown_characters_round_trip`, plus the fuzz).

### 6. Semantic Correctness

F-01, F-02, F-03.

### 7. Architecture & Design

No issues found. Moving the rendering decision into `card_md.rs` and the
link-to-card rule into `links.rs` keeps `to_adf.rs` and `inline_items.rs`
from growing, as the brief asked. Putting the "same card" policy next to
`smart_links` (which owns the reparse rules) is the right owner. The
event-observer design of `CardLink` is the source of F-01: it counts events
instead of measuring what the builder actually produced. The suggested fix
keeps the design and adds the missing guard.

### 8. Test Quality

F-04. Otherwise strong:
- Tests assert exact markdown and exact ADF.
- Both todo triggers are present: `test_todo_triggers_keep_the_same_card`
  covers the letter case and the `**…ENG-7**1.` bold/digit case.
- The required neighbours are all covered: letter, digit, `_`, punctuation
  (bare key kept), end of paragraph. So are text split across nodes and
  word characters before the card.
- Negative cases for the new md → ADF rule are thorough.
- The tests would fail without the fix: they pin the `[url](url)` form, and
  the base fuzz shows these shapes losing the card.

### 9. Code Organization

F-05 (nit, docs). `card_md::following` is about 45 lines, but it is one
decision procedure and readable; not flagged.

## Findings

### F-01 — Major — a self-link inside an image's alt text deletes text before the image

`src/adf/links.rs:88-94`, `src/adf/to_adf.rs:141`, and the
`Event::Text` arm at `src/adf/links.rs:64-69`.

- **Violated requirement:** markdown → ADF must keep the author's content.
  The brief's own focus question: does truncating `children` always remove
  exactly the link's own nodes? It does not.
- **Mechanism:**
  1. `Start(Image)` resets the candidate, but a `Start(Link)` nested inside
     the image's alt text creates a new one.
  2. The builder sends that link's `Text` events to `image.alt`, so no
     child nodes are pushed. `CardLink` still counts them.
  3. At `End(Link)`, `replace` truncates `nodes` unrelated children (the
     text before the image) and pushes a card.
  4. The image then adds its alt text as a link.
- **Reproduced (regression; `db4a5df` is correct):**
  - Input `foo ![a [https://acme.atlassian.net/browse/ENG-1](https://acme.atlassian.net/browse/ENG-1)](http://img/x.png)`:
    - **Actual:** `[card ENG-1, link("a https://…/ENG-1" → img)]`. The text
      `"foo "` is gone and a card was invented.
    - **Expected (base):** `[text "foo ", link("a https://…/ENG-1" → img)]`.
  - Input `foo **bar** ![[U](U)](http://img/x.png) baz`: the `" "` between
    `bar` and the image is replaced by a card.
  - The number of nodes deleted equals the number of text events in the
    inner link. Escapes or entities in its text, such as `ENG\-1`, delete
    several preceding nodes.
- **Suggested fix:** do not replace while an image is open, for example
  `self.link.take().filter(|_| self.image.is_none())` at `to_adf.rs:141`.
  Validated in the probe copy. A more robust alternative is to record
  `top().children.len()` at `Start(Link)` and, at `End(Link)`, require
  `children.len() - start == nodes` before truncating.
- **Test to add:** both repros above, asserting the exact base ADF.

### F-02 — Minor — a link mark split across text nodes now comes back as a card

`src/adf/inline_md.rs:98-103`; the false invariant is in the
`src/adf/links.rs:8-9` docs and the PR description.

- **Violated requirement:** the settled rule in `mod.rs` that a markdown
  link keeps its link mark. Also the PR's stated safety argument: "a link
  mark never renders like that."
- **Mechanism:** `Writer::run` writes `<href>` only when the run is a single
  `Item::Text`. A link whose text equals its href but arrives as two text
  nodes therefore renders as `[url](url)`. Two triggers:
  - two nodes with identical link marks;
  - one part also carrying a mark markdown drops, such as `underline` or
    `textColor`.

  At `db4a5df` that came back as a link mark. Now it comes back as a card.
- **Reproduced:** ADF `[link("https://acme.atlassian.net/browse/", U), link("ENG-1", U)]`,
  with `U = https://acme.atlassian.net/browse/ENG-1`:
  - **Rendered:** `[https://acme.atlassian.net/browse/ENG-1](https://acme.atlassian.net/browse/ENG-1)`
  - **Actual:** `[inlineCard U]`
  - **Expected:** `[link(U, U)]`

  The same happens when the second node also carries `underline`.
- **Impact:** a partly coloured or underlined self-link from Jira's editor
  turns into a smart card on a `jira_view` → `jira_edit` round trip. The
  URL is unchanged, so the effect is cosmetic or semantic, not data loss.
- **Suggested fix:** in `run`, write `<href>` when all items are unmarked
  `Item::Text` and their concatenation equals `href`. Validated in the probe
  copy: the existing suite still passes. Add the two repros to
  `link_cards::test_link_marks_to_browse_urls_never_come_back_as_cards`.

### F-03 — Minor (pre-existing, but in the rewritten decision) — the bare-URL form drops trailing punctuation that belongs to the URL

`src/adf/card_md.rs:36`.

- **Violated claim:** the module docs say the bare URL is used "where it
  would read the whole URL as one token". The `After::Joins` arm checks
  that with `url_token`. The `After::Separate` arm returns `true` without
  checking.
- **Mechanism:** `url_token` trims trailing `.,:;!?')]}`. A card whose URL
  ends in one of those characters is written bare in two situations: at
  the end of a paragraph, and before a hardBreak, code, a link or newly
  opened bold. It then comes back as a card to a shorter URL plus loose
  text.
- **Reproduced (same at `db4a5df`):**
  - `[card …/browse/ENG-7?x=1)]` renders as `…?x=1)` and comes back as
    `[card …?x=1, text ")"]`.
  - The same happens with `?x=!`, `?a=(b)` and `?x=[y]`. This class
    accounts for every card-identity failure left in the fuzz.
- **Suggested fix:** `After::Separate => smart_links::url_token(url) == url`,
  which falls through to the explicit form. This is a one-liner, validated
  in the probe copy: 0 card-identity failures afterwards, and the existing
  suite passes. Add the four URLs as `card_forms` cases (alone, before bold,
  before a hardBreak). If you prefer to keep this PR to its todo, record it
  as a new todo instead.

### F-04 — Minor — a non-equivalent mutant of the delimiter-sharing check survives the suite

`src/adf/card_md.rs:95-100`.

- **What's missing:** no test exercises a card that shares an open bold run
  with a word after it, where the text before the card is
  non-alphanumeric.
- **Mutation evidence:** replacing the `shared` check with `if true` (M3)
  leaves all 84 adf tests green, but breaks the case below.
- **Discriminating input:** `[strong "(", card ENG-7, strong "x"]`:
  - **Original:** `**([url](url)x**`, which round-trips.
  - **Mutant:** `**(https://…/ENG-7x**`, which comes back as plain bold
    text. The card is lost.
- **Suggested fix:** add that input to
  `test_formatting_further_back_decides_the_form`.
- **Note:** M11 (dropping the `"text" if has_mark(prev, "link")` arm) also
  survives. It changes
  `[**l.**](https://e.com)https://…/ENG-7**x**` to the explicit form, which
  is also correct. A test pinning the bold-link-before case would document
  why the arm exists.

### F-05 — Nit — the docs say `<url>` for every non-browse URL

`src/adf/mod.rs:35`, `src/adf/card_md.rs:9`.

- **Problem:** `card()` also uses `[url](url)` for a non-browse URL that is
  not autolinkable (spaces, `\`, control characters). Separately, the
  `links.rs:8-9` invariant text is false (see F-02).
- **Suggested fix:** write "`<url>` for any other autolinkable URL, else
  `[url](url)`", and correct the `links.rs` sentence once F-02 is fixed.

## Severity Summary

| Severity | Findings |
|---|---|
| Critical | none |
| Major | F-01: `src/adf/links.rs:88-94`, `src/adf/to_adf.rs:141` |
| Minor | F-02: `src/adf/inline_md.rs:98-103`, `src/adf/links.rs:8-9` |
| Minor | F-03: `src/adf/card_md.rs:36` (pre-existing behaviour) |
| Minor | F-04: `src/adf/card_md.rs:95-100` (test gap) |
| Nit | F-05: `src/adf/mod.rs:35`, `src/adf/card_md.rs:9` |

## Context (not findings)

- Bold punctuation **before** a card (`**.**ENG-7@Bob`) still loses its bold
  on the second round. That is `docs/todo/adf-unreopenable-emphasis.md`, and
  the generic "delimiter between a word character and punctuation" exception
  in `mod.rs` still covers it. The commit removed only the "card followed by
  bold punctuation" wording, which the `After::Lost` rule now handles.
- **Choosing `[url](url)` over `<url>`.** The reasoning is sound: autolinks
  are pinned as link marks by the settled rule. Once F-02 is fixed, the
  invariant the choice relies on actually holds.

## What's Done Well

- `card()` tries the plainest form first. Every punctuation, space and edge
  case keeps today's bare key, which is exactly what the brief required.
- The neighbour model is correct across marks, code, links, breaks and
  opaque nodes. The fuzz found no adjacency case that `card_md` gets wrong
  apart from the pre-existing F-03.
- `explicit()` escapes `|` and `&` in the destination. Because of that,
  table cells and entity-looking queries are safe, and they are tested.
- The `!`-before-`[` guard was extended to the new raw `[` form and tested
  (`test_bang_before_an_explicit_card_is_not_an_image`).
- `CardLink` correctly rejects formatted text, code, breaks, reference,
  autolink and email links, other hosts, non-autolinkable destinations, and
  the no-site case. The negative tests are thorough.
- The refactor shrank `to_adf.rs` and kept every file in scope under the
  limit.
