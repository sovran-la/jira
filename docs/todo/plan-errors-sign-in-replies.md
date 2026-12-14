# The plan's Errors section doesn't mention the lockout and anonymous-write replies

**Where:** `docs/plans/v1.md`, "Errors" ("A 401 returns the \"rerun install\"
message."), against `src/jira/client.rs` (`refused_sign_in`),
`src/jira/error.rs` (`SIGN_IN_LOCKED`, `MAYBE_APPLIED_ANONYMOUSLY`) and
`Failure::into_result` in `src/tools/mod.rs`.

**What is wrong:** the live suite showed that Jira Cloud gives a wrong token a
401 only on `/myself`. Elsewhere it serves the call anonymously and marks it
with `X-Seraph-LoginReason`. The client now maps that header. With
`AUTHENTICATED_FAILED` it returns the rerun-install reply. With
`AUTHENTICATION_DENIED` (a CAPTCHA lockout) it returns its own "sign in once in
a browser" reply, and install stops instead of retrying. A 2xx write marked
that way gets "Jira may have applied this change anyway" appended. All three
are non-error replies. The plan still describes only the 401.

**Trigger:** anyone reading the plan to understand or test error handling
expects every sign-in failure to be a 401 with the rerun-install message.

**Fix:** add to "Errors": "A failed sign-in that Jira reports in
`X-Seraph-LoginReason` rather than as a 401 is treated as one. A CAPTCHA
lockout says to sign in once in a browser instead. A write Jira accepted while
signed out also says it may have been applied anonymously."
