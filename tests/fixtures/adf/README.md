# ADF fixtures

Hand-built ADF documents in the shape Jira Cloud's REST API v3 returns for
issue descriptions and comments (`fields.description`, `body` on comments):
`localId`s, mentions with `accountId`-style ids and `text`, `mediaSingle`
wrapping `media` with `id`/`type`/`collection`, panels, status lozenges,
tables with `colwidth` and `isNumberColumnEnabled`, `inlineCard`s and code
blocks with a language. They were not pulled from a live site; the shapes
follow Atlassian's published ADF structure reference. The expected markdown
for each lives next to it as `<name>.md`, checked by `src/adf/tests/fixtures.rs`.
