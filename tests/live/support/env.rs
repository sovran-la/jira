//! The four environment variables that switch the live suite on. With any of
//! them unset or blank, every live test skips; there is no default project,
//! so the suite never writes anywhere it wasn't pointed at.

pub const SITE_VAR: &str = "SOVRAN_JIRA_LIVE_SITE";
pub const EMAIL_VAR: &str = "SOVRAN_JIRA_LIVE_EMAIL";
pub const TOKEN_VAR: &str = "SOVRAN_JIRA_LIVE_TOKEN";
pub const PROJECT_VAR: &str = "SOVRAN_JIRA_LIVE_PROJECT";

/// The live site's settings. Deliberately not `Debug`: it holds the token.
pub struct Env {
    pub site: String,
    pub email: String,
    pub token: String,
    pub project: String,
}

impl Env {
    /// Read from the process environment.
    pub fn from_process() -> Result<Self, &'static str> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Read through `lookup`; `Err` names the first variable that is unset
    /// or blank. Values are trimmed and the site loses a trailing `/`.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, &'static str> {
        let get = |name: &'static str| {
            lookup(name)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .ok_or(name)
        };
        Ok(Self {
            site: get(SITE_VAR)?.trim_end_matches('/').to_string(),
            email: get(EMAIL_VAR)?,
            token: get(TOKEN_VAR)?,
            project: get(PROJECT_VAR)?.to_uppercase(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn all() -> HashMap<&'static str, &'static str> {
        HashMap::from([
            (SITE_VAR, "https://acme.atlassian.net/"),
            (EMAIL_VAR, " you@acme.com "),
            (TOKEN_VAR, "secret"),
            (PROJECT_VAR, "eng"),
        ])
    }

    fn read(vars: &HashMap<&'static str, &'static str>) -> Result<Env, &'static str> {
        Env::from_lookup(|name| vars.get(name).map(|v| v.to_string()))
    }

    #[test]
    fn test_all_four_set_reads_them_trimmed() {
        let env = read(&all()).unwrap_or_else(|name| panic!("{name} reported missing"));
        assert_eq!(env.site, "https://acme.atlassian.net");
        assert_eq!(env.email, "you@acme.com");
        assert_eq!(env.token, "secret");
        assert_eq!(env.project, "ENG");
    }

    #[test]
    fn test_each_unset_variable_switches_the_suite_off() {
        for name in [SITE_VAR, EMAIL_VAR, TOKEN_VAR, PROJECT_VAR] {
            let mut vars = all();
            vars.remove(name);
            assert_eq!(read(&vars).err(), Some(name));
        }
    }

    #[test]
    fn test_each_blank_variable_switches_the_suite_off() {
        for name in [SITE_VAR, EMAIL_VAR, TOKEN_VAR, PROJECT_VAR] {
            let mut vars = all();
            vars.insert(name, "  ");
            assert_eq!(read(&vars).err(), Some(name));
        }
    }
}
