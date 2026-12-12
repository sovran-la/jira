//! [`HttpJira`]: the real [`Jira`] transport, blocking `ureq` over rustls.
//! Owns the site's base URL and the Basic auth header; every status comes
//! back as a [`Response`] (`http_status_as_error(false)`).

use super::transport::{Jira, Method, Request, Response, TransportError};
use std::time::Duration;
use ureq::{Agent, RequestBuilder};

#[cfg(test)]
mod tests;

/// How long to wait for a connection before calling the site unreachable.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long one call may take end to end.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Talks to one Jira Cloud site.
pub struct HttpJira {
    agent: Agent,
    site: String,
    authorization: Option<String>,
}

impl HttpJira {
    /// Authenticated with `email` and a classic API token over HTTP Basic.
    /// `site` is scheme and host, e.g. `https://acme.atlassian.net`; a
    /// trailing `/` is ignored.
    pub fn new(site: &str, email: &str, token: &str) -> Self {
        Self::build(
            site,
            Some(basic_auth(email, token)),
            CONNECT_TIMEOUT,
            CALL_TIMEOUT,
        )
    }

    /// [`HttpJira::new`] with its own connect and end-to-end timeouts, for a
    /// call that must give up sooner than [`CONNECT_TIMEOUT`] and
    /// [`CALL_TIMEOUT`] allow.
    pub fn with_timeouts(
        site: &str,
        email: &str,
        token: &str,
        connect: Duration,
        call: Duration,
    ) -> Self {
        Self::build(site, Some(basic_auth(email, token)), connect, call)
    }

    /// No credentials: for `serverInfo`, which install checks before it has
    /// any. Other calls will come back 401.
    pub fn anonymous(site: &str) -> Self {
        Self::build(site, None, CONNECT_TIMEOUT, CALL_TIMEOUT)
    }

    fn build(site: &str, authorization: Option<String>, connect: Duration, call: Duration) -> Self {
        let config = Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(connect))
            .timeout_global(Some(call))
            .user_agent(concat!("sovran_jira/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            agent: config.into(),
            site: site.trim_end_matches('/').to_string(),
            authorization,
        }
    }

    fn prepare<B>(&self, builder: RequestBuilder<B>, request: &Request) -> RequestBuilder<B> {
        let mut builder = builder.header("Accept", "application/json");
        if let Some(authorization) = &self.authorization {
            builder = builder.header("Authorization", authorization);
        }
        // `query` percent-encodes keys and values; spaces become %20.
        for (key, value) in &request.query {
            builder = builder.query(key, value);
        }
        builder
    }
}

impl Jira for HttpJira {
    fn send(&self, request: &Request) -> Result<Response, TransportError> {
        let url = format!("{}{}", self.site, request.path);
        let result = match request.method {
            Method::Get => self.prepare(self.agent.get(&url), request).call(),
            Method::Delete => self.prepare(self.agent.delete(&url), request).call(),
            Method::Post | Method::Put => {
                let builder = match request.method {
                    Method::Post => self.agent.post(&url),
                    _ => self.agent.put(&url),
                };
                let builder = self.prepare(builder, request);
                match &request.body {
                    Some(body) => builder.send_json(body),
                    None => builder.send_empty(),
                }
            }
        };
        let mut response = result.map_err(transport_error)?;
        let headers = response
            .headers()
            .iter()
            .map(|(name, value)| {
                let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
                (name.as_str().to_ascii_lowercase(), value)
            })
            .collect();
        let body = response.body_mut().read_to_vec().map_err(transport_error)?;
        Ok(Response {
            status: response.status().as_u16(),
            headers,
            body,
        })
    }
}

fn transport_error(err: ureq::Error) -> TransportError {
    use std::io::ErrorKind as Io;
    match err {
        ureq::Error::Timeout(_) => TransportError::Timeout(err.to_string()),
        ureq::Error::Io(io) if io.kind() == Io::TimedOut => TransportError::Timeout(io.to_string()),
        ureq::Error::Io(io) => TransportError::Connect(io.to_string()),
        ureq::Error::HostNotFound => TransportError::Connect("host not found".into()),
        ureq::Error::ConnectionFailed => TransportError::Connect(err.to_string()),
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) | ureq::Error::Pem(_) => {
            TransportError::Tls(err.to_string())
        }
        other => TransportError::Other(other.to_string()),
    }
}

/// The `Authorization` value for HTTP Basic: `Basic base64(email:token)`.
/// `ureq` has no helper for it, and a crate for twenty lines isn't worth it.
pub fn basic_auth(email: &str, token: &str) -> String {
    format!("Basic {}", base64(format!("{email}:{token}").as_bytes()))
}

/// Standard base64 (RFC 4648 section 4) with `=` padding.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 0x3f) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}
