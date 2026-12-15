//! The live suite's stand-in for the user at a confirmation dialog: it can
//! confirm or not, answers every question the same way, and records what
//! it was asked. Nothing in the suite deletes without one that says yes.

use serde_json::{Value, json};
use sml_mcps::{ElicitAction, ElicitResult};
use sovran_jira::tools::confirm::Confirm;
use std::cell::RefCell;

pub struct Answer {
    can: bool,
    yes: bool,
    asked: RefCell<Vec<String>>,
}

impl Answer {
    /// A client without form elicitation.
    pub fn unable() -> Self {
        Self::with(false, false)
    }

    /// A user who ticks confirm and accepts.
    pub fn yes() -> Self {
        Self::with(true, true)
    }

    /// A user who declines.
    pub fn no() -> Self {
        Self::with(true, false)
    }

    fn with(can: bool, yes: bool) -> Self {
        Self {
            can,
            yes,
            asked: RefCell::new(Vec::new()),
        }
    }

    /// Every message asked, in order.
    pub fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }
}

impl Confirm for Answer {
    fn can_confirm(&self) -> bool {
        self.can
    }

    fn ask(&self, message: &str, _schema: Value) -> sml_mcps::Result<ElicitResult> {
        assert!(self.can, "asked a client that can't confirm: {message}");
        self.asked.borrow_mut().push(message.to_string());
        let (action, content) = if self.yes {
            let Value::Object(content) = json!({"confirm": true}) else {
                unreachable!()
            };
            (ElicitAction::Accept, Some(content))
        } else {
            (ElicitAction::Decline, None)
        };
        Ok(ElicitResult {
            action,
            content,
            meta: None,
        })
    }
}
