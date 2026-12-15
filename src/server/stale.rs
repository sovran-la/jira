//! The note a tool reply carries when the setup no longer matches what the
//! agent was last told about it.
//!
//! MCP sends `instructions` once, at `initialize`, and has no way to resend
//! them. Tool calls reread the setup every time, so after `install` runs in
//! a terminal the tools work while the instructions still say nothing is set
//! up, or list the old projects. So `serve` remembers what its instructions
//! described ([`Described`]), and the first successful reply built from a
//! setup that differs in what they list (the site, the projects, the
//! default) carries the current list as a second text block. That becomes
//! what the agent was told: later calls with the same setup add nothing, and
//! the next change notes again.
//!
//! Only successful replies carry it. A gate or a failure keeps the note for
//! the next reply that works, so it's never lost behind an error. The names
//! come from one lookup per change, the same one the instructions make; when
//! it fails, the keys are listed alone.

use super::context::Session;
use super::instructions::{project_list, project_names, use_keys};
use crate::config::Config;
use std::sync::{Mutex, PoisonError};

/// What a listing of the setup told the agent: the parts of the config the
/// instructions and the note show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Described {
    site: String,
    default_project: String,
    projects: Vec<String>,
}

impl Described {
    /// What a listing of `config` tells the agent.
    pub fn of(config: &Config) -> Self {
        Self {
            site: config.site.clone(),
            default_project: config.default_project.clone(),
            projects: config.projects.clone(),
        }
    }
}

/// What the agent was last told, for a context that tracks it.
pub(super) struct Told(Mutex<Option<Described>>);

impl Told {
    /// The startup instructions described `described`; `None` when they
    /// said nothing works yet.
    pub(super) fn new(described: Option<Described>) -> Self {
        Self(Mutex::new(described))
    }

    /// The note for a reply built from `session`, when its setup isn't what
    /// the agent was last told; it is from then on. `None` otherwise, without
    /// calling Jira.
    pub(super) fn note(&self, session: &Session) -> Option<String> {
        let now = Described::of(&session.config);
        let mut told = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if told.as_ref() == Some(&now) {
            return None;
        }
        let note = note(session);
        *told = Some(now);
        Some(note)
    }
}

/// The current setup as the instructions would list it, said to replace
/// them.
fn note(session: &Session) -> String {
    let config = &session.config;
    let names = project_names(session);
    format!(
        "Note: sovran_jira's setup changed after this server started, so its instructions \
         are out of date; use this instead. Jira Cloud at {}. The user's regular projects \
         (key - name):\n{}{}",
        config.site,
        project_list(config, names.as_ref(), "just now"),
        use_keys(config)
    )
}
