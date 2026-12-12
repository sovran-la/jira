//! The questions `install` asks: a line, a hidden token, yes/no and pick-one,
//! over any `BufRead`/`Write` so every prompt is testable with scripted input.
//!
//! Every prompt shows the current value, and Enter keeps it. End of input at
//! any prompt is [`Stop::Eof`], never a retry, so a closed stdin can't loop.

use std::fmt;
use std::io::{self, BufRead, Write};

/// Why the walkthrough stopped without writing anything.
#[derive(Debug)]
pub enum Stop {
    /// Input ended (Ctrl-D, a closed pipe) before setup finished.
    Eof,
    /// Stdin isn't a terminal, so there is nobody to answer.
    NotATerminal,
    /// The user said no at the recap.
    Declined,
    /// A check failed; the message is a full sentence saying what and why.
    Failed(String),
    /// Reading or writing the terminal failed.
    Io(io::Error),
    /// Saving failed and putting the old files back failed too, so the
    /// state directory needs a look. The only variant where something changed.
    SaveFailed(String),
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Eof => f.write_str("Input ended before setup finished.")?,
            Self::NotATerminal => f.write_str(
                "sovran_jira install asks questions, so it has to be run in a terminal, \
                 with nothing piped into it.",
            )?,
            Self::Declined => f.write_str("Setup cancelled.")?,
            Self::Failed(message) => f.write_str(message)?,
            Self::Io(err) => write!(f, "Couldn't use the terminal ({err}).")?,
            Self::SaveFailed(message) => return f.write_str(message),
        }
        f.write_str(" Nothing was changed.")
    }
}

impl std::error::Error for Stop {}

impl From<io::Error> for Stop {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Where a token is read from with echo off. The real one is the terminal;
/// tests script it.
pub trait HiddenInput {
    /// One line, not echoed, without its line ending. `Ok(None)` at end of
    /// input.
    fn read_hidden(&mut self) -> io::Result<Option<String>>;
}

/// The terminal, through `rpassword`: `/dev/tty` with echo off, restored on
/// every exit path.
pub struct TerminalHidden;

impl HiddenInput for TerminalHidden {
    fn read_hidden(&mut self) -> io::Result<Option<String>> {
        match rpassword::read_password() {
            Ok(line) => Ok(Some(line)),
            // Ctrl-D on an empty line. Ctrl-C re-raises SIGINT inside
            // rpassword, so `Interrupted` only arrives if that was caught.
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::UnexpectedEof | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            Err(err) => Err(err),
        }
    }
}

/// How many empty answers the token prompt takes, with no saved token to keep,
/// before it stops. The terminal can't tell a closed `/dev/tty` from Enter, so
/// this is what keeps that case from looping.
pub const EMPTY_TOKEN_LIMIT: usize = 3;

/// The terminal the walkthrough talks to.
pub struct Prompt<'a> {
    input: &'a mut dyn BufRead,
    out: &'a mut dyn Write,
    hidden: &'a mut dyn HiddenInput,
}

impl<'a> Prompt<'a> {
    pub fn new(
        input: &'a mut dyn BufRead,
        out: &'a mut dyn Write,
        hidden: &'a mut dyn HiddenInput,
    ) -> Self {
        Self { input, out, hidden }
    }

    /// Print one line.
    pub fn say(&mut self, text: impl fmt::Display) -> Result<(), Stop> {
        writeln!(self.out, "{text}")?;
        Ok(())
    }

    /// Ask `question`; `current` is shown and Enter keeps it. Without a
    /// current value an empty answer asks again. Trimmed.
    pub fn line(&mut self, question: &str, current: Option<&str>) -> Result<String, Stop> {
        loop {
            let answer = match current {
                Some(current) => self.ask(&format!("{question} [{current}]: "))?,
                None => self.ask(&format!("{question}: "))?,
            };
            match (answer.is_empty(), current) {
                (false, _) => return Ok(answer),
                (true, Some(current)) => return Ok(current.to_string()),
                (true, None) => {}
            }
        }
    }

    /// Ask `question`; an empty answer is `None`. Trimmed.
    pub fn optional_line(&mut self, question: &str) -> Result<Option<String>, Stop> {
        let answer = self.ask(question)?;
        Ok((!answer.is_empty()).then_some(answer))
    }

    /// `[Y/n]` or `[y/N]`; Enter takes `default`. Anything but y/yes/n/no
    /// asks again.
    pub fn yes_no(&mut self, question: &str, default: bool) -> Result<bool, Stop> {
        let hint = if default { "[Y/n]" } else { "[y/N]" };
        loop {
            let answer = self
                .ask(&format!("{question} {hint} "))?
                .to_ascii_lowercase();
            match answer.as_str() {
                "" => return Ok(default),
                "y" | "yes" => return Ok(true),
                "n" | "no" => return Ok(false),
                _ => self.say("Please answer y or n.")?,
            }
        }
    }

    /// Pick one of `count` numbered choices (already printed). Returns the
    /// 0-based index. `default` (0-based) is shown and Enter takes it.
    pub fn pick(
        &mut self,
        question: &str,
        count: usize,
        default: Option<usize>,
    ) -> Result<usize, Stop> {
        loop {
            let prompt = match default {
                Some(index) => format!("{question} [{}]: ", index + 1),
                None => format!("{question} [1-{count}]: "),
            };
            let answer = self.ask(&prompt)?;
            match (answer.parse::<usize>(), default) {
                (Ok(n), _) if (1..=count).contains(&n) => return Ok(n - 1),
                (_, Some(index)) if answer.is_empty() => return Ok(index),
                _ => self.say(format!("Please enter a number from 1 to {count}."))?,
            }
        }
    }

    /// Read the API token with echo off. With `saved`, Enter keeps the saved
    /// one (`None`); the token itself is never shown either way.
    pub fn token(&mut self, saved: bool) -> Result<Option<String>, Stop> {
        let question = if saved {
            "API token (hidden; press Enter to keep the saved one): "
        } else {
            "API token (hidden as you type or paste): "
        };
        for _ in 0..EMPTY_TOKEN_LIMIT {
            write!(self.out, "{question}")?;
            self.out.flush()?;
            let Some(answer) = self.hidden.read_hidden()? else {
                return Err(Stop::Eof);
            };
            let answer = answer.trim();
            if !answer.is_empty() {
                return Ok(Some(answer.to_string()));
            }
            if saved {
                return Ok(None);
            }
        }
        Err(Stop::Failed("No API token was entered.".into()))
    }

    /// Write `prompt`, read one line, trim it. End of input is [`Stop::Eof`].
    fn ask(&mut self, prompt: &str) -> Result<String, Stop> {
        write!(self.out, "{prompt}")?;
        self.out.flush()?;
        let mut line = String::new();
        if self.input.read_line(&mut line)? == 0 {
            // Finish the prompt's line so whatever is printed next starts clean.
            writeln!(self.out)?;
            return Err(Stop::Eof);
        }
        Ok(line.trim().to_string())
    }
}
