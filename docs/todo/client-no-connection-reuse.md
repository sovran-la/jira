# A new HTTP agent per tool call means no connection reuse

**Where:** `src/server/context.rs` (`session()` builds the client through the
`connect` hook on every call) and `src/jira/http.rs` (`HttpJira::new` creates a
new `ureq::Agent`).

**What is wrong:** since config and token are reread on every call (review
finding R-04), every tool call builds a fresh `HttpJira`, so a fresh ureq
`Agent` with an empty connection pool. Connections aren't reused across calls,
and each call pays a new TCP and TLS handshake to the Jira site.

**Trigger:** any two tool calls in one session. Each costs an extra round trip
or two of handshake latency (often 100-300 ms on a distant site), and more when
one tool makes several requests in sequence across calls.

**Fix:** cache the built client in the context keyed by (site, email, token).
Reuse it while the values read from disk are unchanged, and rebuild it when
they change. A test asserts that `connect` runs once for two calls with
unchanged files and again after the token file changes.
