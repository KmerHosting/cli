//! A local HTTP server standing in for the KmerHosting API, and a way to run the built binary.

#![allow(dead_code)]

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::Response;

/// A canned response: status, headers and raw body.
#[derive(Clone, Debug)]
pub struct Canned {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Canned {
    pub fn json(status: u16, body: &str) -> Self {
        Canned {
            status,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: body.into(),
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

/// A request the server received, with the headers the CLI sets.
#[derive(Clone, Debug, PartialEq)]
pub struct Recorded {
    pub method: String,
    pub url: String,
    pub accept: Option<String>,
    pub authorization: Option<String>,
    pub content_type: Option<String>,
    /// `<uuid>` when the key is a random UUID v4.
    pub idempotency_key: Option<String>,
    pub body: Option<String>,
}

#[derive(Default)]
struct Shared {
    queue: VecDeque<Canned>,
    requests: Vec<Recorded>,
}

#[derive(Clone)]
pub struct MockApi {
    pub base: String,
    shared: Arc<Mutex<Shared>>,
}

impl MockApi {
    pub async fn start() -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let app = Router::new().fallback(handle).with_state(shared.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        MockApi {
            base: format!("http://{addr}"),
            shared,
        }
    }

    /// Replaces the queued responses and forgets the recorded requests.
    pub fn reset(&self, responses: Vec<Canned>) {
        let mut shared = self.shared.lock().unwrap();
        shared.queue = responses.into();
        shared.requests.clear();
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.shared.lock().unwrap().requests.clone()
    }
}

fn is_uuid_v4(value: &str) -> bool {
    let groups: Vec<&str> = value.split('-').collect();
    let lengths = [8, 4, 4, 4, 12];
    groups.len() == 5
        && groups
            .iter()
            .zip(lengths)
            .all(|(g, n)| g.len() == n && g.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        && groups[2].starts_with('4')
        && matches!(groups[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b')
}

async fn handle(State(shared): State<Arc<Mutex<Shared>>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let header = |name: &str| parts.headers.get(name).map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
    let body = to_bytes(body, usize::MAX).await.unwrap();
    let recorded = Recorded {
        method: parts.method.to_string(),
        url: parts.uri.path_and_query().map(|p| p.to_string()).unwrap_or_default(),
        accept: header("accept"),
        authorization: header("authorization"),
        content_type: header("content-type"),
        idempotency_key: header("idempotency-key").map(|k| if is_uuid_v4(&k) { "<uuid>".into() } else { k }),
        body: if body.is_empty() {
            None
        } else {
            Some(String::from_utf8_lossy(&body).into_owned())
        },
    };
    let canned = {
        let mut shared = shared.lock().unwrap();
        shared.requests.push(recorded);
        shared.queue.pop_front()
    }
    .unwrap_or_else(|| Canned::json(200, r#"{"data":{"unexpected":true},"request_id":"req_unexpected"}"#));
    let mut response = Response::new(Body::from(canned.body));
    *response.status_mut() = StatusCode::from_u16(canned.status).unwrap();
    for (name, value) in canned.headers {
        response.headers_mut().append(
            HeaderName::from_bytes(name.as_bytes()).unwrap(),
            HeaderValue::from_str(&value).unwrap(),
        );
    }
    response
}

/// What a run of the binary produced.
#[derive(Debug)]
pub struct Run {
    pub exit: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Runs the built `kmerhosting` binary with only the given environment variables.
pub async fn kmerhosting(args: &[String], env: &HashMap<String, String>) -> Run {
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_kmerhosting"))
        .args(args)
        .env_clear()
        .envs(env)
        .output()
        .await
        .expect("the kmerhosting binary runs");
    Run {
        exit: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

pub fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}
