# Jira's behaviour on a duplicate issue-link POST is not pinned

**Where:** `src/tools/link.rs` (read-back after `POST /rest/api/3/issueLink`)
and `src/jira/resolve.rs` (`link_ends`).

**What is wrong:** `jira_link` handles two outcomes when the requested link
already exists:
- Jira adds a second entry, and the read-back reports "Linked".
- Jira keeps the one it has, and the read-back reports "Already linked".

Which one real Jira Cloud does is untested. More importantly, the
inward/outward mapping in `link_ends`, and the model of the GET shape the
read-back relies on, are reasoned from the docs, not pinned against a real
site. The plan requires the live suite to pin that.

**Trigger:** calling `jira_link` twice with the same arguments on a real site,
or any link on a real site if the mapping model is wrong. If both the POST
mapping and the GET model were backwards together, the read-back would confirm
a link that reads the wrong way.

**Fix:** in the opt-in live suite (plan step 7), create a link for an
asymmetric type (`blocks` / `is blocked by`) in both phrasings. Assert how each
reads in Jira's UI-facing fields, then repeat the same call and record whether
a duplicate entry appears. Adjust `link_ends` or the reply wording to match.
