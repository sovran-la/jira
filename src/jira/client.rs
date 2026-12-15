//! [`Client`]: everything between a tool and the transport. Sends through any
//! [`Jira`], waits out one 429, maps statuses to [`Error`], decodes JSON.

use super::error::{Error, ErrorKind};
use super::transport::{Jira, Method, Request, Response, TransportError};
use serde::de::DeserializeOwned;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

#[cfg(test)]
mod download_tests;
#[cfg(test)]
mod lockout_tests;
#[cfg(test)]
mod login_tests;
#[cfg(test)]
mod retry_tests;
#[cfg(test)]
mod tests;

/// Wait used when a 429 has no usable `Retry-After`.
pub const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(5);

/// Longest wait honored from `Retry-After`; anything longer is cut to this.
pub const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

/// The header Jira Cloud sets when the credentials sent didn't sign in.
pub const LOGIN_REASON: &str = "x-seraph-loginreason";

/// [`LOGIN_REASON`] values that mean the credentials were refused: a wrong
/// or expired token (`AUTHENTICATED_FAILED`), or sign-in locked behind a
/// CAPTCHA after too many failures (`AUTHENTICATION_DENIED`).
pub const LOGIN_FAILED: [&str; 2] = ["AUTHENTICATED_FAILED", "AUTHENTICATION_DENIED"];

/// The [`LOGIN_FAILED`] value for a CAPTCHA lockout.
pub const SIGN_IN_DENIED: &str = "AUTHENTICATION_DENIED";

type Sleep = dyn Fn(Duration) + Send + Sync;

/// The shared logic over a [`Jira`] transport. Cheap to clone.
#[derive(Clone)]
pub struct Client {
    transport: Arc<dyn Jira>,
    sleep: Arc<Sleep>,
}

impl Client {
    /// Over `transport`, sleeping for real on a 429.
    pub fn new(transport: impl Jira + 'static) -> Self {
        Self {
            transport: Arc::new(transport),
            sleep: Arc::new(std::thread::sleep),
        }
    }

    /// Replace how the 429 wait is spent; tests record it instead.
    pub fn with_sleep(mut self, sleep: impl Fn(Duration) + Send + Sync + 'static) -> Self {
        self.sleep = Arc::new(sleep);
        self
    }

    /// Send `request` and return the 2xx response. `action` says what was
    /// being attempted and prefixes any error.
    ///
    /// A 429 waits for `Retry-After` (see [`retry_after`]) and retries once; a
    /// second 429 is [`ErrorKind::RateLimited`]. Every other non-2xx maps
    /// through [`Error`]'s rules.
    ///
    /// A response whose [`LOGIN_REASON`] says the credentials failed is an
    /// error whatever its status (see [`refused_sign_in`]). Jira Cloud
    /// answers only `/myself` with a 401 for a wrong token; elsewhere it
    /// carries on as an anonymous user, so an issue read is a 404 ("does not
    /// exist") and a search a 200 with no issues. Pinned by the live suite.
    pub fn send(&self, action: &str, request: &Request) -> Result<Response, Error> {
        self.exchange(action, request, || self.transport.send(request))
    }

    /// [`Client::send`] for a download: a 2xx body goes to `sink` as it
    /// arrives (see [`Jira::download`]) and the returned body is empty.
    /// Statuses, the 429 retry and sign-in failures are handled as
    /// [`Client::send`] handles them; nothing reaches `sink` before a 2xx.
    pub fn download(
        &self,
        action: &str,
        request: &Request,
        sink: &mut dyn Write,
    ) -> Result<Response, Error> {
        self.exchange(action, request, || self.transport.download(request, sink))
    }

    /// The rules [`Client::send`] documents, over `once`, which sends the
    /// request one time.
    fn exchange(
        &self,
        action: &str,
        request: &Request,
        mut once: impl FnMut() -> Result<Response, TransportError>,
    ) -> Result<Response, Error> {
        let mut send_once =
            || once().map_err(|err| Error::new(action, ErrorKind::Unreachable(err)));
        let mut response = send_once()?;
        if let Some(kind) = refused_sign_in(request, &response) {
            return Err(Error::new(action, kind));
        }
        if response.status == 429 {
            let wait = retry_after(&response);
            (self.sleep)(wait);
            response = send_once()?;
            if let Some(kind) = refused_sign_in(request, &response) {
                return Err(Error::new(action, kind));
            }
            if response.status == 429 {
                return Err(Error::new(action, ErrorKind::RateLimited { waited: wait }));
            }
        }
        if response.is_success() {
            Ok(response)
        } else {
            Err(Error::from_status(action, &response))
        }
    }

    /// [`Client::send`], then decode the body as `T`.
    pub fn json<T: DeserializeOwned>(&self, action: &str, request: &Request) -> Result<T, Error> {
        let response = self.send(action, request)?;
        decode(action, &response)
    }

    /// [`Client::send`] for calls whose success has no body worth reading
    /// (Jira's 204s on edit, transition and link).
    pub fn send_ignoring_body(&self, action: &str, request: &Request) -> Result<(), Error> {
        self.send(action, request).map(|_| ())
    }
}

/// Whether [`LOGIN_REASON`] holds one of [`LOGIN_FAILED`]. Jira may send
/// several comma-separated reasons; any one failing counts.
pub fn login_failed(response: &Response) -> bool {
    LOGIN_FAILED
        .iter()
        .any(|reason| has_login_reason(response, reason))
}

/// The error a response whose [`LOGIN_REASON`] says the credentials failed
/// stands for, or `None` when they didn't:
///
/// - a 2xx to anything but a GET is [`ErrorKind::AppliedAnonymously`]: Jira
///   ran the write as the anonymous user, so it may have landed;
/// - otherwise [`SIGN_IN_DENIED`] (a CAPTCHA lockout) is
///   [`ErrorKind::SignInLocked`], and a wrong or expired token
///   [`ErrorKind::Unauthorized`].
pub fn refused_sign_in(request: &Request, response: &Response) -> Option<ErrorKind> {
    if !login_failed(response) {
        return None;
    }
    let sign_in_locked = has_login_reason(response, SIGN_IN_DENIED);
    Some(if response.is_success() && request.method != Method::Get {
        ErrorKind::AppliedAnonymously { sign_in_locked }
    } else if sign_in_locked {
        ErrorKind::SignInLocked
    } else {
        ErrorKind::Unauthorized
    })
}

/// Whether [`LOGIN_REASON`] lists `reason`, in any case.
fn has_login_reason(response: &Response, reason: &str) -> bool {
    response.header_value(LOGIN_REASON).is_some_and(|value| {
        value
            .split(',')
            .any(|listed| listed.trim().eq_ignore_ascii_case(reason))
    })
}

/// Decode `response`'s body as `T`, or [`ErrorKind::Decode`].
pub fn decode<T: DeserializeOwned>(action: &str, response: &Response) -> Result<T, Error> {
    serde_json::from_slice(&response.body)
        .map_err(|err| Error::new(action, ErrorKind::Decode(err.to_string())))
}

/// How long a 429 asks us to wait: `Retry-After` as whole seconds, capped at
/// [`MAX_RETRY_AFTER`]; [`DEFAULT_RETRY_AFTER`] when the header is absent or
/// isn't a number of seconds (the HTTP-date form included, which Jira Cloud
/// doesn't send). A number too large for a `u64` is still a number: capped.
pub fn retry_after(response: &Response) -> Duration {
    let Some(value) = response.header_value("retry-after").map(str::trim) else {
        return DEFAULT_RETRY_AFTER;
    };
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return DEFAULT_RETRY_AFTER;
    }
    value.parse::<u64>().map_or(MAX_RETRY_AFTER, |secs| {
        Duration::from_secs(secs).min(MAX_RETRY_AFTER)
    })
}
