//! Steps 2 and 3: the email, the API token, `/myself`, and the "is this you?"
//! confirm that catches a token made under the wrong Atlassian account.

use super::prompt::{Prompt, Stop};
use super::{Connect, Credentials};
use crate::jira::ErrorKind;

/// Where classic API tokens are made.
pub const TOKEN_PAGE: &str = "https://id.atlassian.com/manage-profile/security/api-tokens";

/// How many times Jira may reject the email and token before setup stops.
pub const MAX_TRIES: usize = 3;

/// Who the credentials belong to, as Jira says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub credentials: Credentials,
    pub display_name: String,
    /// Jira's `emailAddress` when it shares it, else the email typed in.
    /// Profile visibility settings often hide it.
    pub email_shown: String,
}

/// Ask for the email and token until `/myself` accepts them and the user
/// agrees it's them. `current_email` and `saved_token` are the values from a
/// previous install; Enter keeps them, and they are still checked.
///
/// A token Jira rejected, or one that signed in as the wrong person, is not
/// offered again: Enter-to-keep would only repeat the same answer. A CAPTCHA
/// lockout stops setup at once (see [`sign_in_locked`]).
pub fn ask(
    prompt: &mut Prompt<'_>,
    site: &str,
    current_email: Option<&str>,
    saved_token: Option<&str>,
    connect: &Connect<'_>,
) -> Result<Account, Stop> {
    let mut email_default = current_email.map(str::to_string);
    let mut saved = saved_token.map(str::to_string);
    loop {
        let (credentials, user) = sign_in(prompt, site, &mut email_default, &mut saved, connect)?;
        let email_shown = user
            .email_address
            .filter(|email| !email.trim().is_empty())
            .unwrap_or_else(|| credentials.email.clone());
        let question = format!(
            "Signed in as {} ({email_shown}). Is that right?",
            user.display_name
        );
        if prompt.yes_no(&question, true)? {
            return Ok(Account {
                credentials,
                display_name: user.display_name,
                email_shown,
            });
        }
        saved = None;
        prompt.say(
            "Then the token was made while signed in to a different Atlassian account. \
             Starting again from the email.",
        )?;
    }
}

/// One pass of steps 2 and 3, with up to [`MAX_TRIES`] rejections.
fn sign_in(
    prompt: &mut Prompt<'_>,
    site: &str,
    email_default: &mut Option<String>,
    saved: &mut Option<String>,
    connect: &Connect<'_>,
) -> Result<(Credentials, crate::jira::types::User), Stop> {
    let mut notes_shown = false;
    for try_number in 1..=MAX_TRIES {
        let email = prompt.line("Email you sign in to Jira with", email_default.as_deref())?;
        *email_default = Some(email.clone());
        if !notes_shown {
            token_notes(prompt, site)?;
            notes_shown = true;
        }
        let token = match (prompt.token(saved.is_some())?, saved.as_ref()) {
            (Some(token), _) => token,
            (None, Some(saved)) => saved.clone(),
            (None, None) => unreachable!("Prompt::token keeps only when a token is saved"),
        };
        let credentials = Credentials { email, token };
        match connect(site, Some(&credentials)).myself() {
            Ok(user) => return Ok((credentials, user)),
            Err(err) if err.kind == ErrorKind::Unauthorized => {
                *saved = None;
                let left = MAX_TRIES - try_number;
                if left > 0 {
                    prompt.say(format!(
                        "Jira didn't accept that email and API token. Try again \
                         ({left} {} left).",
                        if left == 1 { "try" } else { "tries" }
                    ))?;
                }
            }
            Err(err) if err.kind == ErrorKind::SignInLocked => {
                return Err(Stop::Failed(sign_in_locked(site)));
            }
            Err(err) => {
                return Err(Stop::Failed(format!("Couldn't sign in to {site}: {err}.")));
            }
        }
    }
    Err(Stop::Failed(format!(
        "Jira rejected the email and API token {MAX_TRIES} times. Check that the token \
         was made while signed in as that email, then run sovran_jira install again."
    )))
}

/// Why setup stops on a CAPTCHA lockout: another try is another failed
/// sign-in against a locked account, and the fix is in the browser.
pub fn sign_in_locked(site: &str) -> String {
    format!(
        "Jira has locked sign-in for this account behind a CAPTCHA after too many failed \
         attempts. Sign in to {site} once in a browser to clear it, then run sovran_jira \
         install again."
    )
}

/// The token page and the three notes, with the site named.
fn token_notes(prompt: &mut Prompt<'_>, site: &str) -> Result<(), Stop> {
    let host = site.strip_prefix("https://").unwrap_or(site);
    prompt.say("")?;
    prompt.say("Next, a Jira API token. Make one here:")?;
    prompt.say(format!("  {TOKEN_PAGE}"))?;
    prompt.say(format!(
        "  - Make sure the browser is signed in to the Atlassian account you use on {host}."
    ))?;
    prompt.say("  - Press \"Create API token\", not \"Create API token with scopes\".")?;
    prompt.say("  - Pick the longest expiry offered.")?;
    prompt.say("")
}
