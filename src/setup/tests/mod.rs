//! Shared scaffolding for the setup tests: scripted terminal input, a hidden
//! token queue, and canned Jira replies.

mod prompt_tests;

use super::prompt::{HiddenInput, Prompt, Stop};
use std::collections::VecDeque;
use std::io::{self, Cursor};

pub(super) const TOKEN: &str = "tok-SECRET-1234567890";

/// Hidden answers in order; `None`, or running out, is end of input.
pub(super) struct Hidden(VecDeque<Option<String>>);

impl Hidden {
    pub(super) fn new(answers: &[&str]) -> Self {
        Self(answers.iter().map(|a| Some(a.to_string())).collect())
    }
}

impl HiddenInput for Hidden {
    fn read_hidden(&mut self) -> io::Result<Option<String>> {
        Ok(self.0.pop_front().flatten())
    }
}

/// Run `f` against a prompt fed `lines` and `tokens`; return its result and
/// everything printed.
pub(super) fn with_prompt<T>(
    lines: &str,
    tokens: &[&str],
    f: impl FnOnce(&mut Prompt<'_>) -> Result<T, Stop>,
) -> (Result<T, Stop>, String) {
    let mut input = Cursor::new(lines.as_bytes().to_vec());
    let mut out = Vec::new();
    let mut hidden = Hidden::new(tokens);
    let result = {
        let mut prompt = Prompt::new(&mut input, &mut out, &mut hidden);
        f(&mut prompt)
    };
    (result, String::from_utf8(out).expect("utf-8 output"))
}

/// `true` if `stop` is end of input.
pub(super) fn is_eof(stop: &Stop) -> bool {
    matches!(stop, Stop::Eof)
}
