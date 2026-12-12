//! Step 4: the user's regular projects, looked up by key or name, checked for
//! permissions, and one picked as the default.

use super::prompt::{Prompt, Stop};
use crate::jira::Client;
use crate::jira::types::Project;

/// The projects chosen, in the order given, and the default's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub projects: Vec<Project>,
    pub default: String,
}

/// `ENG - Engineering`.
pub fn label(project: &Project) -> String {
    format!("{} - {}", project.key, project.name)
}

/// Ask until at least one usable project is found. `current_keys` and
/// `current_default` come from a previous install: Enter keeps the list (and
/// it is looked up and checked again), and the default is preselected.
pub fn ask(
    prompt: &mut Prompt<'_>,
    client: &Client,
    current_keys: &[String],
    current_default: Option<&str>,
) -> Result<Chosen, Stop> {
    let mut current = (!current_keys.is_empty()).then(|| current_keys.join(", "));
    loop {
        let answer = prompt.line(
            "Which Jira projects do you use regularly? Comma-separated, by key or name",
            current.as_deref(),
        )?;
        let mut found: Vec<Project> = Vec::new();
        for entry in entries(&answer) {
            let Some(project) = resolve(prompt, client, &entry)? else {
                continue;
            };
            if found.iter().any(|seen| seen.key == project.key) {
                continue;
            }
            if usable(prompt, client, &project)? {
                found.push(project);
            }
        }
        if found.is_empty() {
            prompt.say("At least one project is required.")?;
            // What was there before just failed; offering it again would loop.
            current = None;
            continue;
        }
        let default = pick_default(prompt, &found, current_default)?;
        return Ok(Chosen {
            projects: found,
            default,
        });
    }
}

/// The comma-separated entries, trimmed, empty ones and case-insensitive
/// repeats dropped, so `ENG, eng` is looked up once.
pub fn entries(answer: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for entry in answer.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        if !out.iter().any(|seen| seen.eq_ignore_ascii_case(entry)) {
            out.push(entry.to_string());
        }
    }
    out
}

/// Look `entry` up: an exact key, a single match, or a pick from several.
/// No match lets the user retype it or skip it (`None`).
///
/// The key is asked for on its own first: a `query` search returns one page,
/// and on a large site the project whose key is `OPS` may not be on it.
fn resolve(prompt: &mut Prompt<'_>, client: &Client, entry: &str) -> Result<Option<Project>, Stop> {
    let lookup_failed = |err| Stop::Failed(format!("Couldn't look up projects: {err}."));
    let mut query = entry.to_string();
    loop {
        if let Some(exact) = client.project_by_key(&query).map_err(lookup_failed)? {
            prompt.say(format!("Found {}", label(&exact)))?;
            return Ok(Some(exact));
        }
        let page = client.search_projects(&query).map_err(lookup_failed)?;
        let values = page.values;
        if let Some(exact) = values.iter().find(|p| p.key.eq_ignore_ascii_case(&query)) {
            prompt.say(format!("Found {}", label(exact)))?;
            return Ok(Some(exact.clone()));
        }
        match values.len() {
            0 => {
                let retyped = prompt.optional_line(&format!(
                    "No project matches \"{query}\". Type it again, or press Enter to skip it: "
                ))?;
                match retyped {
                    Some(retyped) => query = retyped,
                    None => {
                        prompt.say(format!("Skipped \"{query}\"."))?;
                        return Ok(None);
                    }
                }
            }
            1 => {
                prompt.say(format!("Found {}", label(&values[0])))?;
                return Ok(values.into_iter().next());
            }
            count => {
                prompt.say(format!("\"{query}\" matches {count} projects:"))?;
                for (n, project) in values.iter().enumerate() {
                    prompt.say(format!("  {}. {}", n + 1, label(project)))?;
                }
                let index = prompt.pick("Which one?", count, None)?;
                return Ok(values.into_iter().nth(index));
            }
        }
    }
}

/// Browse and create permissions: no browse drops it, no create keeps it with
/// a warning. Both say so.
fn usable(prompt: &mut Prompt<'_>, client: &Client, project: &Project) -> Result<bool, Stop> {
    let permissions = client
        .my_permissions(&project.key)
        .map_err(|err| Stop::Failed(format!("Couldn't check project permissions: {err}.")))?;
    let name = label(project);
    if !permissions.can_browse() {
        prompt.say(format!(
            "Warning: this account can't browse {name}, so it was left out."
        ))?;
        return Ok(false);
    }
    if !permissions.can_create_issues() {
        prompt.say(format!(
            "Warning: this account can browse {name} but can't create issues in it. \
             It's kept, but creating issues there will fail."
        ))?;
    }
    Ok(true)
}

/// With one project, that's the default. With more, ask; a previous default
/// still in the list is preselected.
fn pick_default(
    prompt: &mut Prompt<'_>,
    found: &[Project],
    current_default: Option<&str>,
) -> Result<String, Stop> {
    if let [only] = found {
        return Ok(only.key.clone());
    }
    prompt.say("Which project is the default, used when a request names none?")?;
    for (n, project) in found.iter().enumerate() {
        prompt.say(format!("  {}. {}", n + 1, label(project)))?;
    }
    let preselect = current_default.and_then(|key| found.iter().position(|p| p.key == key));
    let index = prompt.pick("Default project", found.len(), preselect)?;
    Ok(found[index].key.clone())
}
