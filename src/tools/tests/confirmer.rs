//! A scripted [`Confirm`]: whether the client can confirm, the answers it
//! gives in order, and a record of every question asked.

use crate::tools::confirm::Confirm;
use serde_json::{Value, json};
use sml_mcps::{ElicitAction, ElicitResult, McpError};
use std::cell::RefCell;
use std::collections::VecDeque;

pub(in crate::tools) struct Scripted {
    can: bool,
    answers: RefCell<VecDeque<sml_mcps::Result<ElicitResult>>>,
    /// Given when `answers` runs out; `None` panics instead.
    fallback: Option<ElicitResult>,
    asked: RefCell<Vec<(String, Value)>>,
}

impl Scripted {
    /// A client without form elicitation; asking it panics.
    pub(in crate::tools) fn unable() -> Self {
        Self::with(false, Vec::new(), None)
    }

    /// Answers `answers`, in order, then panics if asked again.
    pub(in crate::tools) fn answering(answers: Vec<sml_mcps::Result<ElicitResult>>) -> Self {
        Self::with(true, answers, None)
    }

    /// Declines whatever is asked, however often.
    pub(in crate::tools) fn declining() -> Self {
        Self::with(true, Vec::new(), Some(decline()))
    }

    fn with(
        can: bool,
        answers: Vec<sml_mcps::Result<ElicitResult>>,
        fallback: Option<ElicitResult>,
    ) -> Self {
        Self {
            can,
            answers: RefCell::new(answers.into()),
            fallback,
            asked: RefCell::new(Vec::new()),
        }
    }

    /// Every `(message, schema)` asked, in order.
    pub(in crate::tools) fn asked(&self) -> Vec<(String, Value)> {
        self.asked.borrow().clone()
    }
}

impl Confirm for Scripted {
    fn can_confirm(&self) -> bool {
        self.can
    }

    fn ask(&self, message: &str, schema: Value) -> sml_mcps::Result<ElicitResult> {
        assert!(self.can, "asked a client that declared no form elicitation");
        self.asked.borrow_mut().push((message.to_string(), schema));
        match self.answers.borrow_mut().pop_front() {
            Some(answer) => answer,
            None => Ok(self
                .fallback
                .clone()
                .unwrap_or_else(|| panic!("asked more often than scripted: {message}"))),
        }
    }
}

fn result(action: ElicitAction, content: Option<Value>) -> ElicitResult {
    let content = content.map(|value| match value {
        Value::Object(map) => map,
        other => panic!("content must be an object, got {other}"),
    });
    ElicitResult {
        action,
        content,
        meta: None,
    }
}

/// `accept` with `confirm: true`.
pub(in crate::tools) fn yes() -> sml_mcps::Result<ElicitResult> {
    Ok(result(ElicitAction::Accept, Some(json!({"confirm": true}))))
}

/// `accept` with `content` as given.
pub(in crate::tools) fn accept(content: Value) -> sml_mcps::Result<ElicitResult> {
    Ok(result(ElicitAction::Accept, Some(content)))
}

/// `accept` with no content at all.
pub(in crate::tools) fn accept_empty() -> sml_mcps::Result<ElicitResult> {
    Ok(result(ElicitAction::Accept, None))
}

pub(in crate::tools) fn decline() -> ElicitResult {
    result(ElicitAction::Decline, Some(json!({"confirm": true})))
}

pub(in crate::tools) fn cancel() -> sml_mcps::Result<ElicitResult> {
    Ok(result(ElicitAction::Cancel, None))
}

/// No answer: the request timed out.
pub(in crate::tools) fn timeout() -> sml_mcps::Result<ElicitResult> {
    Err(McpError::Timeout("no answer within 120s".into()))
}
