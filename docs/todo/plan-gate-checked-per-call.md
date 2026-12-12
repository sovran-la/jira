# The plan says the gate is checked at `serve` time; it is checked per call

**Where:** `docs/plans/v1.md`, "When nothing is configured" ("If the config or
token is missing at `serve` time ..."), against `AppContext::from_paths` /
`session()` in `src/server/context.rs`.

**What is wrong:** to fix review finding R-04, the server now reads the config
and token on every tool call, so a user who runs `sovran_jira install` (or
replaces an expired token) after the client started the server is picked up on
the next call. The plan still describes a one-time check at `serve` time.

**Trigger:** anyone reading the plan expects a server started before install to
keep answering "not set up" until the client restarts it. It doesn't.

**Fix:** reword the section to "If the config or token is missing when a tool
is called ...", and note that it is reread on every call so rerunning install
takes effect without a client restart.
