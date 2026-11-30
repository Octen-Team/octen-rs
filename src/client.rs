use std::sync::Arc;
use std::time::Duration;

use reqwest::Method;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::config::{ClientBuilder, RequestOptions};
use crate::envelope::{request_id_of_body, strip_bom};
use crate::error::Error;
use crate::transport::Transport;

/// The Octen API client. Cloning is cheap and clones share one connection pool.
///
/// ```no_run
/// # async fn run() -> Result<(), octen::Error> {
/// let client = octen::Client::from_env()?; // reads OCTEN_API_KEY
/// # Ok(()) }
/// ```
#[derive(Debug, Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    transport: Transport,
    timeout: Option<Duration>,
}

/// A request body the client can send: it checks its own required inputs before anything is sent.
pub(crate) trait Params: Serialize {
    fn validate(&self) -> Result<(), Error>;
}

impl Client {
    /// A client with this API key and the default settings.
    pub fn new(api_key: impl Into<String>) -> Result<Self, Error> {
        Self::builder().api_key(api_key).build()
    }

    /// A client whose API key comes from the `OCTEN_API_KEY` environment variable.
    pub fn from_env() -> Result<Self, Error> {
        Self::builder().build()
    }

    /// A builder for the base URL, timeout, retries, headers or HTTP client.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    pub(crate) fn from_parts(transport: Transport, timeout: Option<Duration>) -> Self {
        Self {
            inner: Arc::new(Inner { transport, timeout }),
        }
    }

    /// Validates and posts `params` to `path` (one segment, such as `/search`); see [`Client::request`].
    pub(crate) async fn post<P: Params, R: DeserializeOwned>(
        &self,
        path: &str,
        params: &P,
        opts: Option<&RequestOptions>,
        default_timeout: Duration,
    ) -> Result<(R, bytes::Bytes, Option<String>), Error> {
        let segment = path.trim_start_matches('/');
        self.request(
            Method::POST,
            &[segment],
            &[],
            Some(params),
            true,
            opts,
            default_timeout,
        )
        .await
    }

    /// Validates and sends `body` as JSON (none when `None`) to the escaped `path_segments` with
    /// `query`, then decodes the successful envelope into `R`, returning the raw body and the
    /// `x-request-id` header too. The attempt timeout is the call's, else the client's, else `default_timeout`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn request<P: Params, R: DeserializeOwned>(
        &self,
        method: Method,
        path_segments: &[&str],
        query: &[(&str, String)],
        body: Option<&P>,
        idempotent: bool,
        opts: Option<&RequestOptions>,
        default_timeout: Duration,
    ) -> Result<(R, bytes::Bytes, Option<String>), Error> {
        if let Some(params) = body {
            params.validate()?;
        }
        if let Some(o) = opts {
            o.check()?;
        }
        let body = body
            .map(|params| {
                serde_json::to_vec(params).map_err(|e| {
                    Error::validation(
                        "params",
                        format!("The params cannot be encoded as JSON: {e}"),
                    )
                })
            })
            .transpose()?;
        let timeout = opts
            .and_then(|o| o.timeout)
            .or(self.inner.timeout)
            .unwrap_or(default_timeout);
        let extra = opts.map(|o| o.headers.as_slice()).unwrap_or_default();
        let transport = &self.inner.transport;
        let url = transport.url(path_segments, query)?;
        let ok = transport
            .send(
                method,
                url,
                body.map(Into::into),
                idempotent,
                timeout,
                extra,
            )
            .await?;
        match serde_json::from_slice::<R>(strip_bom(&ok.body)) {
            Ok(r) => {
                let header_id = ok
                    .headers
                    .get("x-request-id")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned);
                Ok((r, ok.body, header_id))
            }
            Err(source) => Err(Error::Decode {
                source,
                request_id: request_id_of_body(&ok.headers, &ok.body),
                body: ok.body,
            }),
        }
    }
}

#[cfg(test)]
mod tests;
