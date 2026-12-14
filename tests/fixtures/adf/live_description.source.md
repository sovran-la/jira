# Release checklist

Intro with **bold**, _italic_, ~~struck~~, `inline code` and a [link](https://example.com/docs).
Second line after a hard break,\
and see ENG-1 plus https://acme.atlassian.net/browse/ENG-1 for context.

## Steps

1. Build the binaries
   - macOS arm64
   - Linux x86_64
2. Tag the release
   1. Push the tag
   2. Watch CI

- Top bullet
  - Nested bullet
    - Third level

### Commands

```bash
cargo build --release
echo "done"
```

> A quoted note
> with **emphasis**.

---

| Platform | Status | Notes |
|---|---|---|
| macOS | **ready** | signed |
| Linux | `pending` | see ENG-1 |

###### Smallest heading

Trailing paragraph.
