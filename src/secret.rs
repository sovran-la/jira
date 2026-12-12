//! The API token file, `~/.sovran/jira/token`: written `0600` in a `0700`
//! directory through a temp file and a rename, deleted on request, and refused
//! on read when group- or world-readable, the way `ssh` refuses a loose key.
