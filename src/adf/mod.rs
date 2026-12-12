//! Markdown ↔ Atlassian Document Format. Markdown → ADF for everything written
//! (via `pulldown-cmark`), ADF → markdown so `jira_view` reads cleanly, and
//! bare issue keys and browse URLs turned into smart links.
