//! `~/.sovran/jira/config.toml`: the site, the signed-in email, the user's
//! regular projects and the default one. Read at `serve` time, written whole by
//! `install` through a temp file and a rename. Never holds the token; that is
//! [`crate::secret`]'s.
