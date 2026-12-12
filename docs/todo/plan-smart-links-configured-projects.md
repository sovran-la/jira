# The plan says every bare issue key becomes an inlineCard

**Where:** `docs/plans/v1.md`, "Markdown and ADF" ("Bare issue keys and
`https://<site>/browse/KEY` URLs → `inlineCard`"), against
`src/adf/smart_links.rs` (`Site::is_project_key`).

**What is wrong:** to fix review finding R-03 (`UTF-8`, `SHA-256` and
`ISO-8601` became cards to issues that don't exist), only bare keys whose
project prefix is one of the configured `projects` are linked. Browse URLs on
the site are still always linked. The plan describes the old rule.

**Trigger:** anyone reading the plan, or writing the live suite from it,
expects `DATA-7` from an unconfigured project to become a card, and it doesn't.

**Fix:** reword the bullet to "Bare issue keys of the configured projects, and
`https://<site>/browse/KEY` URLs for any project → `inlineCard` (smart links)".
