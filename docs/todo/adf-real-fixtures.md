# ADF fixtures are hand-built, not pulled from a real Jira site

**Where:** `tests/fixtures/adf/` (see its `README.md`) and `src/adf/tests/fixtures.rs`.

**What is wrong:** the plan's Testing section asks for "fixtures of real
descriptions pulled from Jira". The current fixtures are hand-built in the shape
Jira Cloud's REST v3 documents, because v1 was built without contacting any
real Jira site. Real payloads carry shapes the hand-built ones may miss, for
example `mediaInline`, `extension`/`bodiedExtension`, `layoutSection`,
`nestedExpand` inside table cells, and emoji nodes with `id`s.

**Trigger:** a description or comment on a real site containing one of those
node types renders differently in `jira_view` than the tests assume (dropped
text or odd layout), and no test notices.

**Fix:** when the opt-in live suite lands, pull a handful of real descriptions
and comments from the test project, sanitise names and account IDs, and replace
or extend the fixtures with them.

Origin: review finding R-12 (docs/reviews/v1-review.md).
