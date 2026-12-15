//! Asking the user, not the model, to confirm a delete: an MCP form
//! elicitation, which the client shows in its own UI. There is no fallback.
//! A client that didn't declare form elicitation can't confirm anything, and
//! a confirmation the model could type, such as a `confirm` argument, is no
//! confirmation at all.
//!
//! [`Confirm`] is the seam: the server's [`ToolEnv`] in real use, a scripted
//! answer in tests.

use serde_json::Value;
use sml_mcps::{ElicitAction, ElicitResult, ElicitSchema, ElicitationMode, ToolEnv};

/// The form's one field: a required boolean.
pub const FIELD: &str = "confirm";

/// Where a confirmation comes from.
pub trait Confirm {
    /// Whether the client declared form elicitation at `initialize`.
    fn can_confirm(&self) -> bool;

    /// Show `message` with the form `schema` and wait for the answer.
    fn ask(&self, message: &str, schema: Value) -> sml_mcps::Result<ElicitResult>;
}

impl Confirm for ToolEnv<'_> {
    fn can_confirm(&self) -> bool {
        self.client_capabilities()
            .supports_elicitation(ElicitationMode::Form)
    }

    fn ask(&self, message: &str, schema: Value) -> sml_mcps::Result<ElicitResult> {
        self.elicit_form(message, schema)
    }
}

/// What came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    /// `accept` with `confirm: true`, and nothing else.
    Confirmed,
    /// Anything that isn't a yes; says what the user did.
    NotConfirmed(&'static str),
    /// No answer arrived (an error or a timeout); says why.
    Failed(String),
}

/// The form: one required boolean, [`FIELD`], unticked by default, titled
/// `title`.
pub(crate) fn schema(title: &str) -> Value {
    ElicitSchema::new()
        .boolean(FIELD, |field| {
            field
                .title(title)
                .description("Tick to confirm. This can't be undone.")
                .default(false)
        })
        .required(FIELD)
        .build()
}

/// Ask through `confirm`. Only an accepted form whose [`FIELD`] is the
/// boolean `true` is a yes; `"true"`, a missing field, a decline or a cancel
/// are not.
pub(crate) fn ask(confirm: &dyn Confirm, message: &str, title: &str) -> Answer {
    match confirm.ask(message, schema(title)) {
        Err(err) => Answer::Failed(err.to_string()),
        Ok(result) => match result.action {
            ElicitAction::Accept => {
                let ticked = result
                    .accepted_content()
                    .and_then(|content| content.get(FIELD))
                    == Some(&Value::Bool(true));
                if ticked {
                    Answer::Confirmed
                } else {
                    Answer::NotConfirmed("the user didn't tick confirm")
                }
            }
            ElicitAction::Decline => Answer::NotConfirmed("the user declined"),
            ElicitAction::Cancel => Answer::NotConfirmed("the user dismissed the confirmation"),
        },
    }
}
