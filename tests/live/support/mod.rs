//! What every live test shares: the environment gate, a ready [`AppContext`]
//! over the real client, the run ID that tags every issue, tool calls, reads
//! straight from Jira, and polling for Jira's eventually consistent search.

mod cleanup;
mod confirm;
mod env;
mod recover;
#[cfg(test)]
mod recover_tests;
mod scratch;
#[cfg(test)]
mod tests;

pub use cleanup::Cleanup;
pub use confirm::Answer;
pub use env::Env;
pub use recover::{find_created, matching_keys, record_created, run_jql, search_all};
pub use scratch::Scratch;

use serde_json::Value;
use sml_mcps::{CallToolResult, Content};
use sovran_jira::config::Config;
use sovran_jira::jira::{Client, HttpJira, Request};
use sovran_jira::server::AppContext;
use sovran_jira::tools::confirm::Confirm;
use sovran_jira::tools::{
    AttachTool, AttachmentTool, CommentTool, CreateTool, DeleteTool, EditTool, LinkTool,
    SearchTool, TransitionTool, ViewTool, WatchTool,
};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Every summary the suite writes starts with this, then the run ID and `]`.
pub const PREFIX: &str = "[sovran_jira live";

/// How long to wait for Jira's search index to catch up.
pub const SEARCH_DEADLINE: Duration = Duration::from_secs(90);

/// Unique to this process: `r<unix seconds>p<pid>`, one word to Jira's text
/// search, so JQL can find this run's issues and nobody else's.
pub fn run_id() -> &'static str {
    static RUN: OnceLock<String> = OnceLock::new();
    RUN.get_or_init(|| {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        format!("r{secs}p{}", std::process::id())
    })
}

/// One live test's view of the site.
pub struct Live {
    pub site: String,
    pub project: String,
    pub client: Client,
    pub context: AppContext,
    /// Declared after `client` and `context` so it drops after them; it
    /// holds its own client.
    pub cleanup: Cleanup,
    /// Local files: what tests upload, and `download_dir`.
    pub scratch: Scratch,
    email: String,
    test: String,
}

impl Live {
    /// Ready for `test`, or `None` (after a one-line note) when the suite
    /// isn't switched on.
    pub fn start(test: &str) -> Option<Self> {
        let env = match Env::from_process() {
            Ok(env) => env,
            Err(missing) => {
                eprintln!("skipping live test {test}: {missing} is not set");
                return None;
            }
        };
        let client = Client::new(HttpJira::new(&env.site, &env.email, &env.token));
        let scratch = Scratch::new(test);
        let config = Config {
            site: env.site.clone(),
            email: env.email.clone(),
            default_project: env.project.clone(),
            projects: vec![env.project.clone()],
            download_dir: Some(scratch.downloads().to_string_lossy().into_owned()),
        };
        Some(Self {
            scratch,
            context: AppContext::ready(config, client.clone()),
            cleanup: Cleanup::new(client.clone()),
            client,
            site: env.site,
            project: env.project,
            email: env.email,
            test: test.to_string(),
        })
    }

    /// The same site and email with `token` instead of the real one.
    pub fn context_with_token(&self, token: &str) -> (AppContext, Client) {
        let client = Client::new(HttpJira::new(&self.site, &self.email, token));
        (AppContext::ready(self.config(), client.clone()), client)
    }

    /// The real client and setup, refusing uploads from `dir` the way the
    /// server refuses its own config directory.
    pub fn context_protecting(&self, dir: &Path) -> AppContext {
        AppContext::ready(self.config(), self.client.clone()).protecting(dir)
    }

    /// The config [`Live::start`] built.
    fn config(&self) -> Config {
        Config {
            site: self.site.clone(),
            email: self.email.clone(),
            default_project: self.project.clone(),
            projects: vec![self.project.clone()],
            download_dir: Some(self.scratch.downloads().to_string_lossy().into_owned()),
        }
    }

    /// `[sovran_jira live <run>] <test>: <what>`.
    pub fn summary(&self, what: &str) -> String {
        format!("{PREFIX} {}] {}: {what}", run_id(), self.test)
    }

    /// Call tool `name` the way the server does, from a client that can't
    /// confirm (so nothing is ever deleted by it).
    pub fn call(&self, name: &str, args: Value) -> CallToolResult {
        call(name, args, &self.context)
    }

    /// Call tool `name` with `answer` at the confirmation dialog.
    pub fn call_answering(&self, name: &str, args: Value, answer: &Answer) -> CallToolResult {
        call_with(name, args, &self.context, answer)
    }

    /// `jira_create` with `args`, recording the new key for cleanup before
    /// anything is asserted. Returns the key and the reply.
    ///
    /// A reply that names no key may still have made an issue (a read-back
    /// failed after the POST, or the POST's response was lost), so the test
    /// fails only after [`Live::recover`] has looked for it.
    #[track_caller]
    pub fn create(&self, args: Value) -> (String, String) {
        let summary = args["summary"].as_str().map(str::to_string);
        let result = self.call("jira_create", args);
        let reply = text(&result);
        let Some(key) = record_created(&self.cleanup, "jira_create", &reply) else {
            match summary {
                Some(summary) => self.recover(&summary, &reply),
                None => panic!("no issue key in jira_create's reply: {reply}"),
            }
        };
        assert!(!result.is_error, "jira_create failed: {reply}");
        (key, reply)
    }

    /// A `jira_create` sent `summary` and its `reply` named no key. Poll for
    /// issues with exactly that summary (see [`find_created`]), record every
    /// one for cleanup, then fail the test.
    #[track_caller]
    pub fn recover(&self, summary: &str, reply: &str) -> ! {
        let why = format!("jira_create's reply named no key: {reply}");
        let keys = find_created(&self.client, &self.project, summary, SEARCH_DEADLINE, &why);
        for key in &keys {
            self.cleanup.record(key);
        }
        panic!(
            "jira_create's reply named no key, but it made {} (recorded for cleanup): {reply}",
            keys.join(", ")
        );
    }

    /// `GET /rest/api/3/issue/{key}?fields=<fields>`, as Jira sent it.
    #[track_caller]
    pub fn issue(&self, key: &str, fields: &str) -> Value {
        self.get(&Request::get(format!("/rest/api/3/issue/{key}")).query("fields", fields))
    }

    /// Any GET, as Jira sent it.
    #[track_caller]
    pub fn get(&self, request: &Request) -> Value {
        self.client
            .json("live read", request)
            .unwrap_or_else(|err| panic!("{err}"))
    }
}

/// Call tool `name` with `args` against `context`, from a client that
/// can't confirm.
pub fn call(name: &str, args: Value, context: &AppContext) -> CallToolResult {
    call_with(name, args, context, &Answer::unable())
}

/// Call tool `name` with `args` against `context`, `confirm` answering.
pub fn call_with(
    name: &str,
    args: Value,
    context: &AppContext,
    confirm: &dyn Confirm,
) -> CallToolResult {
    match name {
        "jira_search" => SearchTool.call(args, context),
        "jira_view" => ViewTool.call(args, context),
        "jira_create" => CreateTool.call(args, context),
        "jira_edit" => EditTool.call(args, context),
        "jira_comment" => CommentTool.call(args, context),
        "jira_link" => LinkTool.call(args, context),
        "jira_transition" => TransitionTool.call(args, context),
        "jira_watch" => WatchTool.call(args, context),
        "jira_attach" => AttachTool.call(args, context),
        "jira_attachment" => AttachmentTool::default().call(args, context, confirm),
        "jira_delete" => DeleteTool.call(args, context, confirm),
        other => panic!("no tool {other}"),
    }
}

/// The single text block of `result`.
pub fn text(result: &CallToolResult) -> String {
    match result.content.as_slice() {
        [Content::Text { text, .. }] => text.clone(),
        _ => panic!(
            "expected one text block, got {} blocks",
            result.content.len()
        ),
    }
}

/// `result`'s text, asserting it isn't an error.
#[track_caller]
pub fn ok(result: CallToolResult) -> String {
    let body = text(&result);
    assert!(!result.is_error, "unexpected error result: {body}");
    body
}

/// The key a create reply names: `Created ENG-1 ...` (also in the
/// "Created ENG-1, but ..." errors), or `"key"` in a `raw: true` reply.
pub fn created_key(reply: &str) -> Option<String> {
    if let Ok(value) = serde_json::from_str::<Value>(reply) {
        return value.get("key").and_then(Value::as_str).map(str::to_string);
    }
    let rest = reply.split_once("Created ")?.1;
    let key: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let (project, number) = key.rsplit_once('-')?;
    let valid =
        !project.is_empty() && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    valid.then_some(key)
}

/// Call `probe` until it returns `Some`, for at most `deadline`, backing off
/// from half a second to five. Panics naming `what` when time runs out.
#[track_caller]
pub fn poll<T>(what: &str, deadline: Duration, mut probe: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    let mut wait = Duration::from_millis(500);
    loop {
        if let Some(found) = probe() {
            return found;
        }
        assert!(
            start.elapsed() < deadline,
            "gave up after {}s waiting for {what}",
            deadline.as_secs()
        );
        std::thread::sleep(wait);
        wait = (wait * 2).min(Duration::from_secs(5));
    }
}
