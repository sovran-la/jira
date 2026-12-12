//! Markdown escaping for ADF → markdown: text that re-parses to the same
//! text, code spans that survive any content, and link destinations.

/// Appends `text` to `out` with markdown-significant characters escaped.
///
/// `block_start` turns on the rules for the first characters of a line in a
/// paragraph (`#`, `>`, `-`, `+`, `=`, `1.`), which only matter there; it
/// applies when `out` is empty or ends a line. Leading spaces and tabs at a
/// line start are dropped, as markdown would drop them.
pub(super) fn push_text(out: &mut String, text: &str, block_start: bool) {
    let at_line_start = block_start && (out.is_empty() || out.ends_with('\n'));
    let text = if at_line_start {
        text.trim_start_matches([' ', '\t'])
    } else {
        text
    };
    let chars: Vec<char> = text.chars().collect();
    let ordered_marker = if at_line_start {
        ordered_marker_at(&chars)
    } else {
        None
    };
    let mut prev = out.chars().next_back();
    for (i, &c) in chars.iter().enumerate() {
        let next = chars.get(i + 1).copied();
        let escape = match c {
            '\\' | '`' | '*' | '[' | ']' | '<' | '|' | '~' => true,
            // Underscores inside a word cannot open or close emphasis, so
            // `snake_case` stays readable.
            '_' => {
                !(prev.is_some_and(char::is_alphanumeric)
                    && next.is_some_and(char::is_alphanumeric))
            }
            // Only an `&` that could start an entity reference.
            '&' => next.is_some_and(|n| n.is_ascii_alphanumeric() || n == '#'),
            '#' | '>' | '+' | '-' | '=' => at_line_start && i == 0,
            '.' | ')' => ordered_marker == Some(i),
            _ => false,
        };
        if escape {
            out.push('\\');
        }
        out.push(if c == '\n' { ' ' } else { c });
        prev = Some(c);
    }
}

/// Escaped text with no line-start rules, as a new string.
pub(super) fn text(text: &str) -> String {
    let mut out = String::new();
    push_text(&mut out, text, false);
    out
}

/// Index of the `.` or `)` in a leading `123.` / `123)` that would start an
/// ordered list.
fn ordered_marker_at(chars: &[char]) -> Option<usize> {
    let digits = chars.iter().take_while(|c| c.is_ascii_digit()).count();
    let marker = chars.get(digits)?;
    (digits > 0 && matches!(marker, '.' | ')')).then_some(digits)
}

/// A code span holding `code` exactly: the fence is one backtick longer than
/// any run inside, and padding keeps edge backticks and spaces intact.
/// Line breaks become spaces, as markdown would make them. In a table cell,
/// `|` is escaped even here (GFM splits cells before parsing code spans).
pub(super) fn code_span(code: &str, in_table: bool) -> String {
    let code = code.replace(['\n', '\r'], " ");
    let code = if in_table {
        code.replace('|', "\\|")
    } else {
        code
    };
    let fence = "`".repeat(longest_run(&code, '`') + 1);
    let all_spaces = code.chars().all(|c| c == ' ');
    let pad = code.starts_with('`')
        || code.ends_with('`')
        || (!all_spaces && code.starts_with(' ') && code.ends_with(' '));
    let pad = if pad { " " } else { "" };
    format!("{fence}{pad}{code}{pad}{fence}")
}

/// The longest run of `c` in `s`.
pub(super) fn longest_run(s: &str, c: char) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for ch in s.chars() {
        run = if ch == c { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    longest
}

/// A link destination: bare when it is safe, in `<...>` when it has spaces
/// or brackets. Backslashes are doubled either way, since markdown reads
/// `\` before punctuation as an escape.
pub(super) fn link_destination(href: &str) -> String {
    let href = href.replace('\\', "\\\\").replace(['\n', '\r'], "");
    if href.contains([' ', '\t', '<', '>', '(', ')']) {
        format!("<{}>", href.replace('<', "\\<").replace('>', "\\>"))
    } else {
        href
    }
}

/// Whether `<href>` would re-parse as a link to exactly `href`.
pub(super) fn autolinkable(href: &str) -> bool {
    let lower = href.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && href.len() > "https://".len()
        && !href
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '\\'))
}
