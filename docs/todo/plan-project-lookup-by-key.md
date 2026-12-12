# The plan's install step 4 no longer describes the project lookup

**Where:** `docs/plans/v1.md`, "Install walkthrough", step 4 ("Each entry is
looked up with `GET /rest/api/3/project/search?query=<entry>`"), against
`src/setup/projects.rs` and `Client::project_by_key` in `src/jira/api.rs`.

**What is wrong:** to fix review finding R-08 (an exact key could sit past the
first page of a `query` search on a large site), install now looks each entry
up as an exact key first with `project/search?keys=<ENTRY uppercased>`, and
only falls back to `project/search?query=<entry>` when that finds nothing. The
plan still describes the `query` search alone, so the plan and the code
disagree.

**Trigger:** anyone reading the plan to understand or test install step 4
expects one request per entry. They see two for every entry that isn't an
exact key, for example `keys=PLATFORM TEAM` and then `query=Platform Team`.

**Fix:** update step 4 to say: "Each entry is first looked up as an exact key
(`project/search?keys=<ENTRY>`); otherwise with
`project/search?query=<entry>`:".
