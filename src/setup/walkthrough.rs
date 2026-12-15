//! The whole `install` conversation, steps 1 to 5 with the download folder
//! after the projects, over any terminal, client factory, state directory
//! and home directory. Nothing is written until the recap gets a yes.

use super::prompt::{HiddenInput, Prompt, Stop};
use super::save::save;
use super::{Connect, account, downloads, projects, site};
use crate::config::{Config, Paths};
use crate::secret;
use std::io::{BufRead, Write};
use std::path::Path;

/// What the walkthrough runs against.
pub struct Setup<'a> {
    /// Where the config and token are read from and written to.
    pub paths: &'a Paths,
    /// Builds a client for a site: anonymous for `serverInfo`, signed in after.
    pub connect: &'a Connect<'a>,
    /// Names of the MCP clients the harness will write entries into.
    pub clients: &'a [String],
    /// The home directory: `~` in answers, and where the default download
    /// folder, `~/Downloads/sovran_jira`, is.
    pub home: &'a Path,
}

/// Run the walkthrough. `Ok` means the config and token were written and the
/// harness should go on to write client entries; every `Err` left both files
/// as they were.
pub fn run(
    input: &mut impl BufRead,
    out: &mut impl Write,
    hidden: &mut impl HiddenInput,
    setup: &Setup<'_>,
) -> Result<(), Stop> {
    let mut prompt = Prompt::new(input, out, hidden);
    let (config, saved_token) = existing(&mut prompt, setup.paths)?;
    prompt.say("Setting up sovran_jira. Press Enter to keep a value shown in [brackets].")?;
    prompt.say("")?;

    let site = site::ask(&mut prompt, config.as_ref().map(|c| c.site.as_str()))?;
    site::check(&(setup.connect)(&site, None), &site)?;

    let account = account::ask(
        &mut prompt,
        &site,
        config.as_ref().map(|c| c.email.as_str()),
        saved_token.as_deref(),
        setup.connect,
    )?;
    let client = (setup.connect)(&site, Some(&account.credentials));

    prompt.say("")?;
    let (keys, default) = match &config {
        Some(config) => (
            config.projects.clone(),
            Some(config.default_project.as_str()),
        ),
        None => (Vec::new(), None),
    };
    let chosen = projects::ask(&mut prompt, &client, &keys, default)?;

    prompt.say("")?;
    let current_downloads = config.as_ref().and_then(|c| c.download_dir.as_deref());
    let download_dir = downloads::ask(&mut prompt, setup.home, current_downloads)?;

    let new_config = Config {
        site,
        email: account.credentials.email.clone(),
        default_project: chosen.default.clone(),
        projects: chosen.projects.iter().map(|p| p.key.clone()).collect(),
        download_dir: Some(download_dir.to_string_lossy().into_owned()),
    };
    recap(&mut prompt, &new_config, &account, &chosen, setup.clients)?;
    let question = if setup.clients.is_empty() {
        "Save this?"
    } else {
        "Save this and add sovran_jira to those MCP clients?"
    };
    if !prompt.yes_no(question, true)? {
        return Err(Stop::Declined);
    }
    save(setup.paths, &new_config, &account.credentials.token)?;
    prompt.say(format!(
        "Saved {} and {}.",
        setup.paths.config_file().display(),
        setup.paths.token_file().display()
    ))?;
    prompt.say("")
}

/// The config and token from a previous install, if usable. One that can't be
/// read is mentioned and treated as absent: rerunning install is the fix.
fn existing(
    prompt: &mut Prompt<'_>,
    paths: &Paths,
) -> Result<(Option<Config>, Option<String>), Stop> {
    let config = match Config::load(paths) {
        Ok(config) => config,
        Err(err) => {
            prompt.say(format!("Note: {err}. It will be replaced."))?;
            None
        }
    };
    let token = match secret::read(paths) {
        Ok(token) => token,
        Err(err) => {
            prompt.say(format!(
                "Note: the saved API token can't be used ({err}). You'll be asked for a new one."
            ))?;
            None
        }
    };
    Ok((config, token))
}

/// Step 5: everything that's about to be saved, minus the token.
fn recap(
    prompt: &mut Prompt<'_>,
    config: &Config,
    account: &account::Account,
    chosen: &projects::Chosen,
    clients: &[String],
) -> Result<(), Stop> {
    prompt.say("")?;
    prompt.say("Ready to save:")?;
    prompt.say(format!("  Site:          {}", config.site))?;
    prompt.say(format!(
        "  Signed in as:  {} ({})",
        account.display_name, account.email_shown
    ))?;
    for (n, project) in chosen.projects.iter().enumerate() {
        let heading = if n == 0 { "Projects:" } else { "" };
        let mark = if project.key == chosen.default {
            " (default)"
        } else {
            ""
        };
        prompt.say(format!(
            "  {heading:<14} {}{mark}",
            projects::label(project)
        ))?;
    }
    if let Some(dir) = &config.download_dir {
        prompt.say(format!("  Downloads:     {dir}"))?;
    }
    let clients = if clients.is_empty() {
        "none found on this machine".to_string()
    } else {
        clients.join(", ")
    };
    prompt.say(format!("  MCP clients:   {clients}"))?;
    prompt.say("")
}
