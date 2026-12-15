//! Replays every case of `tests/fixtures/typescript-golden.json` against the Rust binary: same exit
//! status, same stdout and stderr byte for byte, and the same requests (method, path and query,
//! headers, body) as the TypeScript CLI. Regenerate the fixture with `scripts/typescript-golden.mjs`.

mod common;

use std::collections::HashMap;

use common::{Canned, MockApi, Recorded, kmerhosting};
use serde_json::Value;

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn matches_the_typescript_cli_case_by_case() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/typescript-golden.json")).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() > 100, "the fixture holds the full list of cases");
    let api = MockApi::start().await;
    let fill = |s: &str| s.replace("{BASE}", &api.base);
    let mut failures = Vec::new();

    for case in cases {
        let name = case["name"].as_str().unwrap();
        let args: Vec<String> = case["argv"].as_array().unwrap().iter().map(|a| fill(a.as_str().unwrap())).collect();
        let env: HashMap<String, String> = case["env"]
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), fill(v))))
            .collect();
        let responses = case["responses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| Canned {
                status: r["status"].as_u64().unwrap() as u16,
                headers: r["headers"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                    .collect(),
                body: r["body"].as_str().unwrap().to_string(),
            })
            .collect();
        api.reset(responses);

        let run = kmerhosting(&args, &env).await;
        let expected = &case["expected"];
        let unfill = |s: &str| s.replace(&api.base, "{BASE}");
        let expected_requests: Vec<Recorded> = expected["requests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| Recorded {
                method: text(&r["method"]).unwrap(),
                url: text(&r["url"]).unwrap(),
                accept: text(&r["accept"]),
                authorization: text(&r["authorization"]),
                content_type: text(&r["content_type"]),
                idempotency_key: text(&r["idempotency_key"]),
                body: text(&r["body"]),
            })
            .collect();

        let mut problems = Vec::new();
        if Some(run.exit as i64) != expected["exit"].as_i64() {
            problems.push(format!("exit {} instead of {}", run.exit, expected["exit"]));
        }
        if unfill(&run.stdout) != expected["stdout"].as_str().unwrap() {
            problems.push(format!(
                "stdout:\n{}\nexpected:\n{}",
                unfill(&run.stdout),
                expected["stdout"].as_str().unwrap()
            ));
        }
        if unfill(&run.stderr) != expected["stderr"].as_str().unwrap() {
            problems.push(format!(
                "stderr:\n{}\nexpected:\n{}",
                unfill(&run.stderr),
                expected["stderr"].as_str().unwrap()
            ));
        }
        let requests = api.requests();
        if requests != expected_requests {
            problems.push(format!("requests:\n{requests:#?}\nexpected:\n{expected_requests:#?}"));
        }
        if !problems.is_empty() {
            failures.push(format!("case {name:?} ({args:?}):\n{}", problems.join("\n")));
        }
    }

    assert!(
        failures.is_empty(),
        "{} of {} cases differ from the TypeScript CLI:\n\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}
