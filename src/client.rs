//! The part of `@kmerhosting/sdk` 0.3.0 the CLI uses: one HTTPS call per command.
//!
//! Every request sends `Accept: application/json` and `Authorization: Bearer <key>`; a request with a
//! body adds `Content-Type: application/json`; a mutation adds `Idempotency-Key` (the one passed with
//! `--idempotency-key`, or a new UUID v4). Path segments are encoded with `encodeURIComponent`. A
//! non-2xx answer becomes [`CliError::Api`] with the message, code and request id of the API's error
//! envelope, exactly as the SDK's `KmerHostingError`, plus the `Retry-After` header when the API sends
//! one (a rate limit, or a per-account cap answered with `429 operation_quota_exceeded`).

use std::time::Duration;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{Method, header::HeaderMap};
use serde_json::Value;

use crate::js;

pub const DEFAULT_BASE_URL: &str = "https://api.kmerhosting.com";

/// Characters `encodeURIComponent` leaves as they are.
const URI_COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// `encodeURIComponent(value)`.
pub fn encode(value: &str) -> String {
    utf8_percent_encode(value, URI_COMPONENT).to_string()
}

/// What can stop a command. Both print as `Error: ...` on stderr and exit with status 1.
#[derive(Debug)]
pub enum CliError {
    /// The API answered with a non-2xx status (the SDK's `KmerHostingError`).
    Api {
        message: String,
        code: String,
        status: u16,
        request_id: Option<String>,
        /// The `Retry-After` header: seconds (or an HTTP date) to wait before trying again.
        retry_after: Option<String>,
    },
    /// Anything else: a usage error, a refused destructive action, a network failure.
    Message(String),
}

impl From<String> for CliError {
    fn from(message: String) -> Self {
        CliError::Message(message)
    }
}

impl From<&str> for CliError {
    fn from(message: &str) -> Self {
        CliError::Message(message.to_string())
    }
}

pub type Result<T> = std::result::Result<T, CliError>;

/// A response body as the SDK returns it: `None` for an empty body (`undefined`), the parsed JSON
/// value, or the text itself when it is not JSON.
pub type Payload = Option<Value>;

/// The HTTP client shared by the API calls and the public domain search.
pub fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        // Node's fetch follows up to 20 redirects and waits up to 300 s for headers and between body chunks.
        .redirect(reqwest::redirect::Policy::limited(20))
        .connect_timeout(Duration::from_secs(300))
        .read_timeout(Duration::from_secs(300))
        .user_agent(concat!("kmerhosting-cli/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| CliError::from("fetch failed"))
}

/// A parsed URL for `fetch(url)`, with the `TypeError` messages Node's fetch gives.
pub fn fetch_url(url: &str) -> Result<reqwest::Url> {
    let parsed = reqwest::Url::parse(url).map_err(|_| CliError::Message(format!("Failed to parse URL from {url}")))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CliError::Message(format!(
            "Request cannot be constructed from a URL that includes credentials: {url}"
        )));
    }
    Ok(parsed)
}

/// `response.text()`: the body decoded as UTF-8 (invalid bytes replaced, a leading BOM dropped).
pub async fn body_text(response: reqwest::Response) -> Result<String> {
    let bytes = response.bytes().await.map_err(|_| CliError::from("fetch failed"))?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_prefix('\u{FEFF}').unwrap_or(&text).to_string())
}

/// `headers.get(name)`: every value of the header joined with `", "`, or `None` when absent.
pub fn header(headers: &HeaderMap, name: &str) -> Option<String> {
    let values: Vec<String> = headers
        .get_all(name)
        .iter()
        .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
        .collect();
    if values.is_empty() { None } else { Some(values.join(", ")) }
}

pub struct Client {
    api_key: String,
    base_url: String,
    http: reqwest::Client,
}

impl Client {
    /// `new KmerHostingClient({ apiKey, baseUrl })`. An empty key is refused before any request.
    pub fn new(api_key: Option<String>, base_url: Option<String>, http: reqwest::Client) -> Result<Self> {
        let api_key = api_key.unwrap_or_default();
        if api_key.is_empty() {
            return Err("Set KMERHOSTING_API_KEY or pass apiKey to KmerHostingClient.".into());
        }
        let base_url = base_url
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_string())
            .trim_end_matches('/')
            .to_string();
        Ok(Client { api_key, base_url, http })
    }

    pub async fn get(&self, path: &str) -> Result<Payload> {
        self.request(Method::GET, path, None, None).await
    }

    /// A mutation: `idempotency_key` is `--idempotency-key` when given (an empty one sends no header).
    pub async fn mutate(&self, method: Method, path: &str, body: Option<Value>, idempotency_key: Option<&str>) -> Result<Payload> {
        let key = idempotency_key
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        self.request(method, path, body, Some(key).filter(|k| !k.is_empty())).await
    }

    /// A read sent with another method than GET (an operation that only computes, like a quote).
    pub async fn read_with(&self, method: Method, path: &str, body: Option<Value>) -> Result<Payload> {
        self.request(method, path, body, None).await
    }

    /// The bytes of a file answer (an invoice PDF).
    pub async fn download(&self, path: &str) -> Result<Vec<u8>> {
        let url = fetch_url(&format!("{}{}", self.base_url, path))?;
        let response = self
            .http
            .get(url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .send()
            .await
            .map_err(|_| CliError::from("fetch failed"))?;
        let status = response.status();
        let request_id = header(response.headers(), "X-Request-Id");
        let retry_after = header(response.headers(), "Retry-After");
        let bytes = response.bytes().await.map_err(|_| CliError::from("fetch failed"))?;
        if !status.is_success() {
            let payload = serde_json::from_slice::<Value>(&bytes).ok();
            let error = js::prop(payload.as_ref(), "error");
            return Err(CliError::Api {
                message: js::nullish(js::prop(error, "message"))
                    .map(js::string)
                    .unwrap_or_else(|| format!("KmerHosting API request failed with status {}.", status.as_u16())),
                code: js::nullish(js::prop(error, "code"))
                    .map(js::string)
                    .unwrap_or_else(|| "request_failed".into()),
                status: status.as_u16(),
                request_id: request_id.filter(|id| !id.is_empty()),
                retry_after: retry_after.filter(|r| !r.is_empty()),
            });
        }
        Ok(bytes.to_vec())
    }

    async fn request(&self, method: Method, path: &str, body: Option<Value>, idempotency_key: Option<String>) -> Result<Payload> {
        let url = fetch_url(&format!("{}{}", self.base_url, path))?;
        let mut request = self
            .http
            .request(method, url)
            .header("Accept", "application/json")
            .header("Authorization", format!("Bearer {}", self.api_key));
        if let Some(body) = &body {
            request = request.header("Content-Type", "application/json").body(js::stringify(body));
        }
        if let Some(key) = idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        let response = request.send().await.map_err(|_| CliError::from("fetch failed"))?;
        let status = response.status();
        let request_id_header = header(response.headers(), "X-Request-Id");
        let retry_after = header(response.headers(), "Retry-After");
        let text = body_text(response).await?;
        let payload = if text.is_empty() {
            None
        } else {
            Some(serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text)))
        };
        if !status.is_success() {
            let error = js::prop(payload.as_ref(), "error");
            return Err(CliError::Api {
                message: js::nullish(js::prop(error, "message"))
                    .map(js::string)
                    .unwrap_or_else(|| format!("KmerHosting API request failed with status {}.", status.as_u16())),
                code: js::nullish(js::prop(error, "code"))
                    .map(js::string)
                    .unwrap_or_else(|| "request_failed".into()),
                status: status.as_u16(),
                request_id: match js::nullish(js::prop(error, "request_id")) {
                    Some(id) => js::truthy(Some(id)).then(|| js::string(id)),
                    None => request_id_header.filter(|id| !id.is_empty()),
                },
                retry_after: retry_after.filter(|r| !r.is_empty()),
            });
        }
        Ok(payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_encode_uri_component() {
        assert_eq!(encode("a b/c?d#é"), "a%20b%2Fc%3Fd%23%C3%A9");
        assert_eq!(encode("-_.!~*'()"), "-_.!~*'()");
    }

    #[test]
    fn refuses_a_missing_or_empty_key() {
        let http = reqwest::Client::new();
        for key in [None, Some(String::new())] {
            match Client::new(key, None, http.clone()) {
                Err(CliError::Message(message)) => assert_eq!(message, "Set KMERHOSTING_API_KEY or pass apiKey to KmerHostingClient."),
                _ => panic!("expected the missing key error"),
            }
        }
        let client = Client::new(Some("kh_live_x".into()), Some("http://localhost:8787//".into()), http).unwrap();
        assert_eq!(client.base_url, "http://localhost:8787");
    }

    #[test]
    fn reports_fetch_url_errors_like_node() {
        assert!(matches!(fetch_url("/v1/account"), Err(CliError::Message(m)) if m == "Failed to parse URL from /v1/account"));
        assert!(
            matches!(fetch_url("https://u:p@example.com/v1"), Err(CliError::Message(m)) if m.starts_with("Request cannot be constructed"))
        );
        assert!(fetch_url("https://api.kmerhosting.com/v1/account").is_ok());
    }
}
