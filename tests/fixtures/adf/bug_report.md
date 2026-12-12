## Steps to reproduce

1. Run `acme sync --all` against staging
2. Watch the logs
   - **worker** restarts every *30s*

Expected: [DONE] Actual: [BLOCKED]

```log
ERROR worker: connection reset (os error 54)
INFO  worker: restarting in 30s
```

Introduced by ENG-412, see also https://acme.atlassian.net/browse/OPS-77?focusedCommentId=10234. cc @Sam Rivera

[attachment: worker-restarts.png]
