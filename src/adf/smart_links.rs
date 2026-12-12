//! Smart links: bare issue keys of the configured projects and
//! `https://<site>/browse/KEY` URLs in text become ADF `inlineCard`s, and an `inlineCard` pointing at a browse URL
//! renders back as its bare key.
//!
//! Hand-written rather than a regex: the grammar is two tokens, and the word
//! boundary rules (what may sit next to a key) are easier to read as code.

/// The configured Jira site, reduced to what smart links need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Site {
    /// Scheme and host, no trailing slash: `https://acme.atlassian.net`.
    base: String,
    /// Lowercased host (with port, if one was given), for comparisons.
    host: String,
    /// Uppercased project keys whose bare issue keys become cards.
    projects: Vec<String>,
}

impl Site {
    /// Parses a configured site such as `https://acme.atlassian.net` or a bare
    /// `acme.atlassian.net` (taken as https). Anything after the host is
    /// ignored. `None` when there is no usable host, in which case no smart
    /// links are made at all.
    pub(crate) fn parse(site: &str) -> Option<Site> {
        let site = site.trim();
        let (scheme, rest) = split_scheme(site).unwrap_or(("https", site));
        let host = host_of(rest);
        if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c == '@') {
            return None;
        }
        let host = host.to_ascii_lowercase();
        Some(Site {
            base: format!("{scheme}://{host}"),
            host,
            projects: Vec::new(),
        })
    }

    /// Links bare keys of these projects. Keys are compared ignoring ASCII
    /// case, since Jira's are always uppercase but a hand-edited config may
    /// not be; the text itself must still spell the key in uppercase.
    pub(crate) fn with_projects(mut self, projects: &[String]) -> Site {
        self.projects = projects
            .iter()
            .map(|p| p.trim().to_ascii_uppercase())
            .filter(|p| !p.is_empty())
            .collect();
        self
    }

    /// Whether `key` (`PROJ-123`) belongs to a configured project.
    fn is_project_key(&self, key: &str) -> bool {
        let project = key.rsplit_once('-').map_or(key, |(project, _)| project);
        self.projects.iter().any(|p| p == project)
    }

    /// The browse URL for `key` on this site.
    fn browse_url(&self, key: &str, suffix: &str) -> String {
        format!("{}/browse/{key}{suffix}", self.base)
    }

    /// If `url` is a browse URL on this site (http or https, any host case),
    /// the canonical form of it on the configured base, query and fragment
    /// kept. Otherwise `None`.
    pub(crate) fn canonical_browse_url(&self, url: &str) -> Option<String> {
        let (_, rest) = split_scheme(url)?;
        let host = host_of(rest);
        if !host.eq_ignore_ascii_case(&self.host) {
            return None;
        }
        let (key, suffix) = browse_path(&rest[host.len()..])?;
        Some(self.browse_url(key, suffix))
    }
}

/// A piece of text after smart-link scanning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Piece<'a> {
    Text(&'a str),
    /// An `inlineCard` with this URL.
    Card(String),
}

/// Splits `text` into plain text and smart links. `before` and `after` are
/// the characters next to `text` in the surrounding inline content (`None` at
/// the edges or next to a non-text node), so a key split across two text
/// nodes is judged by its real neighbours.
///
/// Rules:
/// - `http://` or `https://` URLs run to the next whitespace, `<`, `>` or `"`,
///   minus trailing sentence punctuation. A browse URL on `site` becomes a
///   card; any other URL is left as text and nothing inside it is scanned.
/// - An issue key is `[A-Z][A-Z0-9_]*-[0-9]+`, not preceded by a letter,
///   digit, `_`, `-` or `/`, and not followed by a letter, digit or `_`. It
///   becomes a card only when its project is one of the site's configured
///   projects, so `UTF-8`, `SHA-256` and `ISO-8601` stay text.
pub(crate) fn split<'a>(
    text: &'a str,
    site: Option<&Site>,
    before: Option<char>,
    after: Option<char>,
) -> Vec<Piece<'a>> {
    let Some(site) = site else {
        return vec![Piece::Text(text)];
    };
    let mut pieces = Vec::new();
    let mut last = 0;
    let mut i = 0;
    let mut prev = before;
    while i < text.len() {
        let rest = &text[i..];
        let after_word = prev.is_none_or(|c| !c.is_alphanumeric());
        if after_word && split_scheme(rest).is_some() {
            let token = url_token(rest);
            if let Some(url) = site.canonical_browse_url(token) {
                push_text(&mut pieces, &text[last..i]);
                pieces.push(Piece::Card(url));
                last = i + token.len();
            }
            // Other URLs are skipped whole so no key inside them is linked.
            i += token.len().max(1);
            prev = text[..i].chars().next_back();
            continue;
        }
        let key = key_len(rest).filter(|len| site.is_project_key(&rest[..*len]));
        if let Some(len) = key {
            let next = rest[len..].chars().next().or(after);
            if key_stands_alone(prev, next) {
                push_text(&mut pieces, &text[last..i]);
                pieces.push(Piece::Card(site.browse_url(&rest[..len], "")));
                i += len;
                last = i;
                prev = rest[..len].chars().next_back();
                continue;
            }
        }
        let c = rest.chars().next().unwrap_or(' ');
        i += c.len_utf8();
        prev = Some(c);
    }
    push_text(&mut pieces, &text[last..]);
    pieces
}

/// The issue key of a browse URL on any host, when the URL is exactly
/// `http(s)://<host>/browse/KEY` with nothing after the key. Used when
/// rendering ADF, which does not know which site it came from.
pub(crate) fn browse_key(url: &str) -> Option<&str> {
    match browse_parts(url)? {
        (key, "") => Some(key),
        _ => None,
    }
}

/// Whether `url` is a browse URL on any host, query and fragment allowed.
pub(crate) fn is_browse_url(url: &str) -> bool {
    browse_parts(url).is_some()
}

/// The key and the query or fragment after it, of a browse URL on any host.
fn browse_parts(url: &str) -> Option<(&str, &str)> {
    let (_, rest) = split_scheme(url.trim())?;
    let host = host_of(rest);
    if host.is_empty() {
        return None;
    }
    browse_path(&rest[host.len()..])
}

/// Whether a bare key between these neighbouring characters is read as a
/// key by [`split`].
pub(crate) fn key_stands_alone(before: Option<char>, after: Option<char>) -> bool {
    before.is_none_or(may_precede_key) && after.is_none_or(|c| !is_word(c))
}

fn push_text<'a>(pieces: &mut Vec<Piece<'a>>, text: &'a str) {
    if !text.is_empty() {
        pieces.push(Piece::Text(text));
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn may_precede_key(c: char) -> bool {
    !(is_word(c) || c == '-' || c == '/')
}

/// `("https", "acme.atlassian.net/browse/ENG-1")` for an http(s) URL.
fn split_scheme(s: &str) -> Option<(&'static str, &str)> {
    for scheme in ["https", "http"] {
        // Compared as bytes: `s` may hold multi-byte characters anywhere, and
        // slicing a `str` mid-character panics. An ASCII match means
        // `prefix_len` is a character boundary.
        let prefix_len = scheme.len() + 3;
        let matches = s.as_bytes().get(..prefix_len).is_some_and(|head| {
            head[..scheme.len()].eq_ignore_ascii_case(scheme.as_bytes())
                && &head[scheme.len()..] == b"://"
        });
        if matches {
            return Some((scheme, &s[prefix_len..]));
        }
    }
    None
}

/// The host (and port) at the start of a scheme-less URL.
fn host_of(rest: &str) -> &str {
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    &rest[..end]
}

/// `/browse/KEY` followed by nothing, a query or a fragment: the key and the
/// rest.
fn browse_path(path: &str) -> Option<(&str, &str)> {
    let after = path.strip_prefix("/browse/")?;
    let len = key_len(after)?;
    let suffix = &after[len..];
    if suffix.is_empty() || suffix.starts_with(['?', '#']) {
        Some((&after[..len], suffix))
    } else {
        None
    }
}

/// Byte length of the issue key at the start of `s`, if one is there. Does
/// not look at what follows the digits; callers check that boundary.
fn key_len(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    if !bytes.first()?.is_ascii_uppercase() {
        return None;
    }
    let project = bytes
        .iter()
        .take_while(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || **b == b'_')
        .count();
    if bytes.get(project) != Some(&b'-') {
        return None;
    }
    let digits = bytes[project + 1..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    (digits > 0).then_some(project + 1 + digits)
}

/// The URL at the start of `s`: up to whitespace, `<`, `>` or `"`, without
/// trailing punctuation that more likely ends the sentence.
pub(crate) fn url_token(s: &str) -> &str {
    let end = s
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
        .unwrap_or(s.len());
    s[..end].trim_end_matches(['.', ',', ':', ';', '!', '?', '\'', ')', ']', '}'])
}
