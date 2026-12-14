# ADF fixtures

Each `<name>.json` is an ADF document as Jira Cloud's REST API v3 returns it
for an issue description (`fields.description`) or a comment (`body`). The
markdown `jira_view` should render for it lives next to it as `<name>.md`.
`src/adf/tests/fixtures.rs` checks every pair, and checks that the rendered
markdown round-trips.

## Captured from a real site: `live_*`

`live_description` and `live_comment` came from a real Jira Cloud site.
The live suite (`tests/live/adf.rs`, see `docs/live-tests.md`) sends
`<name>.source.md` through `jira_create` (description) and `jira_comment`,
reads back what Jira stored, and normalises it. The site becomes
`https://acme.atlassian.net` and the issue key the source links to becomes
`ENG-1`. They cover headings 1-3 and 6, bold, italic, strikethrough, inline
code, links, hard breaks, nested bullet and ordered lists, a list item whose
first child is a list, code blocks with and without a language, a block
quote, a rule, a table, and smart links (`inlineCard`) from a bare key and a
browse URL. They hold test content only: no mentions, account IDs, emails or
display names. The live test refuses to capture any of those, or any host
but the placeholder.

On every live run, the suite checks that Jira's stored ADF still equals these
files and renders to the same markdown. Offline,
`test_captured_fixtures_are_what_we_send_plus_empty_cell_attrs` checks that
the converter still produces exactly what Jira stored, minus the one thing
Jira added: an empty `attrs` on each table cell.

To recapture (for example, after Jira changes how it stores ADF), run the
live ADF test with `SOVRAN_JIRA_LIVE_CAPTURE` set to this directory. It
writes `<name>.json` and `<name>.md` here instead of comparing:

```sh
SOVRAN_JIRA_LIVE_CAPTURE=tests/fixtures/adf cargo test --test live adf::
```

## Hand-built: `bug_report`, `release_notes`, `comment`

These were built by hand in the shape Atlassian's published ADF structure
reference describes, before the live suite existed. They cover what the API
can't easily create but users add in Jira's editor: `localId`s, mentions
with `accountId`-style ids, `mediaSingle` wrapping `media`, panels, status
lozenges, emoji, and tables with `colwidth` and `isNumberColumnEnabled`.
Their ids and names are made up.
