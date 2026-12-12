//! Step 1: the Jira URL. Whatever is pasted is cut down to scheme and host,
//! then `serverInfo` decides whether it is a reachable Jira Cloud site.

use super::prompt::{Prompt, Stop};
use crate::jira::{Client, ErrorKind};

/// Cut a pasted address down to `https://host[:port]`.
///
/// - A bare name with no dot (`acme`) becomes `acme.atlassian.net`.
/// - Path, query, fragment and any `user@` are dropped; the host is
///   lowercased and a trailing dot removed.
/// - `http://` is upgraded to `https://`: Jira Cloud only serves HTTPS, and
///   Basic auth over plain HTTP would send the token in the clear.
/// - `:443` is dropped; any other port is kept, since it is part of where
///   the site lives and `serverInfo` will say whether it is right.
///
/// `Err` is a sentence to show before asking again.
pub fn normalize(input: &str) -> Result<String, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("Please enter your Jira address, e.g. https://acme.atlassian.net".into());
    }
    let rest = match text.find("://") {
        Some(at) => {
            let scheme = text[..at].to_ascii_lowercase();
            if scheme != "https" && scheme != "http" {
                return Err(format!(
                    "{text} isn't a web address; Jira Cloud addresses start with https://"
                ));
            }
            &text[at + 3..]
        }
        None => text,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or_default();
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    let invalid = || format!("{text} doesn't look like a web address");
    let port = match port {
        None | Some("443") => String::new(),
        Some(port) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            format!(":{port}")
        }
        Some(_) => return Err(invalid()),
    };
    let host = host.to_ascii_lowercase();
    let host = host.trim_end_matches('.');
    let valid_label = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if !host.split('.').all(valid_label) {
        return Err(invalid());
    }
    let host = if host.contains('.') {
        host.to_string()
    } else {
        format!("{host}.atlassian.net")
    };
    Ok(format!("https://{host}{port}"))
}

/// Ask for the address until it normalizes, and show the result.
pub fn ask(prompt: &mut Prompt<'_>, current: Option<&str>) -> Result<String, Stop> {
    loop {
        let answer = prompt.line(
            "Your Jira address (paste any Jira page URL, or just the site name)",
            current,
        )?;
        match normalize(&answer) {
            Ok(site) => {
                prompt.say(format!("Using {site}"))?;
                return Ok(site);
            }
            Err(message) => prompt.say(format!("{message}."))?,
        }
    }
}

/// `GET /rest/api/3/serverInfo` on `client` (no credentials needed): the site
/// must answer, and say it is Cloud.
pub fn check(client: &Client, site: &str) -> Result<(), Stop> {
    let info = match client.server_info() {
        Ok(info) => info,
        Err(err) => {
            return Err(Stop::Failed(match err.kind {
                ErrorKind::Unreachable(cause) => format!(
                    "{site} isn't reachable from this machine; a VPN or network \
                     restriction is the usual cause ({cause})."
                ),
                kind => format!("{site} doesn't look like a Jira site ({kind})."),
            }));
        }
    };
    match info.deployment_type.as_deref() {
        Some("Cloud") => Ok(()),
        Some(other) => Err(Stop::Failed(format!(
            "{site} is Jira {other}; only Jira Cloud is supported."
        ))),
        None => Err(Stop::Failed(format!(
            "{site} doesn't look like a Jira site (its serverInfo has no deploymentType)."
        ))),
    }
}
