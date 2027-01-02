//! The tests of the TypeScript CLI (tests/cli.test.ts), run against the built binary.

mod common;

use std::collections::HashMap;

use common::{Canned, MockApi, kmerhosting, strings};

fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[tokio::test]
async fn prints_help_without_credentials() {
    let run = kmerhosting(&strings(&["--help"]), &env(&[])).await;
    assert_eq!(run.exit, 0);
    for expected in ["KmerHosting CLI", "KMERHOSTING_API_KEY", "lxc reinstall", "kvm snapshots rollback"] {
        assert!(run.stdout.contains(expected), "{expected:?} in {:?}", run.stdout);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rejects_destructive_actions_without_yes_before_making_a_request() {
    let api = MockApi::start().await;
    let run = kmerhosting(
        &strings(&["kvm", "action", "vps-1", "stop"]),
        &env(&[("KMERHOSTING_API_KEY", "kh_test"), ("KMERHOSTING_API_URL", &api.base)]),
    )
    .await;
    assert_eq!(run.exit, 1);
    assert!(run.stderr.contains("--yes"), "{:?}", run.stderr);
    assert!(api.requests().is_empty(), "no request may leave before --yes");
}

#[tokio::test]
async fn explains_how_to_migrate_the_retired_vps_resource() {
    let run = kmerhosting(&strings(&["vps", "list"]), &env(&[("KMERHOSTING_API_KEY", "kh_test")])).await;
    assert_eq!(run.exit, 1);
    assert!(run.stderr.contains("Use `lxc`"), "{:?}", run.stderr);
    assert!(run.stderr.contains("`kvm`"), "{:?}", run.stderr);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn searches_domains_through_the_public_service_without_an_api_key() {
    let api = MockApi::start().await;
    let search_url = format!("{}/", api.base);
    let environment = env(&[("KMERHOSTING_DOMAIN_SEARCH_URL", &search_url)]);
    let answer = r#"{"results":[{"domainName":"example.com","registrar":{"status":"available"},"price":{"registration_price_usd":12.5,"renewal_price_usd":14}}]}"#;

    api.reset(vec![Canned::json(200, answer)]);
    let run = kmerhosting(&strings(&["domains", "search", "example.com", "example.cm"]), &environment).await;
    assert_eq!(run.exit, 0, "{run:?}");
    let requests = api.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "/api/domain-search?domains=example.com%2Cexample.cm");
    assert_eq!(requests[0].authorization, None);
    assert!(run.stdout.contains("example.com"));
    assert!(run.stdout.contains("available"));

    api.reset(vec![Canned::json(200, answer)]);
    let run = kmerhosting(&strings(&["domains", "search", "example.com", "--json"]), &environment).await;
    assert_eq!(run.exit, 0, "{run:?}");
    let parsed: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    assert_eq!(parsed["results"][0]["domainName"], "example.com");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reports_a_domain_search_rate_limit_with_the_retry_delay() {
    let api = MockApi::start().await;
    let environment = env(&[("KMERHOSTING_DOMAIN_SEARCH_URL", &api.base)]);
    api.reset(vec![
        Canned::json(429, r#"{"error":"search_rate_limited","message":"Too many searches."}"#).header("Retry-After", "12"),
    ]);
    let run = kmerhosting(&strings(&["domains", "search", "example.com"]), &environment).await;
    assert_eq!(run.exit, 1);
    assert!(run.stderr.contains("search_rate_limited"), "{:?}", run.stderr);
    assert!(run.stderr.contains("12s"), "{:?}", run.stderr);

    let run = kmerhosting(&strings(&["domains", "search"]), &environment).await;
    assert_eq!(run.exit, 1);
}

#[tokio::test]
async fn lists_operations_without_an_api_key() {
    let run = kmerhosting(&strings(&["operations", "billing"]), &env(&[])).await;
    assert_eq!(run.exit, 0, "{run:?}");
    assert!(run.stdout.contains("billing.recharges.create"), "{:?}", run.stdout);
    assert!(!run.stdout.contains("lxc.instances.list"));
    let run = kmerhosting(&strings(&["operations", "--json"]), &env(&[])).await;
    let listed: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    assert!(listed.as_array().unwrap().len() > 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn calls_any_operation_by_name() {
    let api = MockApi::start().await;
    let environment = env(&[("KMERHOSTING_API_KEY", "kh_test"), ("KMERHOSTING_API_URL", &api.base)]);

    api.reset(vec![Canned::json(200, r#"{"data":{"tickets":[]}}"#)]);
    let run = kmerhosting(&strings(&["call", "support.tickets.list", "status=open", "--json"]), &environment).await;
    assert_eq!(run.exit, 0, "{run:?}");
    let requests = api.requests();
    assert_eq!(
        (requests[0].method.as_str(), requests[0].url.as_str()),
        ("GET", "/v1/support/tickets?status=open")
    );
    assert_eq!(requests[0].idempotency_key, None);

    api.reset(vec![Canned::json(202, r#"{"data":{"ok":true}}"#)]);
    let purchase = ["call", "lxc.upgrade.purchase", "serviceId=s-1", "targetPlan=t2g"];
    let refused = kmerhosting(&strings(&purchase), &environment).await;
    assert_eq!(refused.exit, 1);
    assert!(refused.stderr.contains("paid from the account credit"), "{:?}", refused.stderr);
    assert!(api.requests().is_empty(), "no request may leave before --yes");

    let mut confirmed = strings(&purchase);
    confirmed.extend(strings(&["--yes", "--idempotency-key", "upgrade-0001"]));
    let run = kmerhosting(&confirmed, &environment).await;
    assert_eq!(run.exit, 0, "{run:?}");
    let requests = api.requests();
    assert_eq!(
        (requests[0].method.as_str(), requests[0].url.as_str()),
        ("POST", "/v1/lxc/instances/s-1/upgrade")
    );
    assert_eq!(requests[0].idempotency_key.as_deref(), Some("upgrade-0001"));
    assert_eq!(requests[0].body.as_deref(), Some(r#"{"targetPlan":"t2g"}"#));

    let unknown = kmerhosting(&strings(&["call", "account.delete"]), &environment).await;
    assert!(unknown.stderr.contains("Unknown operation account.delete"), "{:?}", unknown.stderr);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reports_per_account_caps_and_dashboard_only_plans() {
    let api = MockApi::start().await;
    let environment = env(&[("KMERHOSTING_API_KEY", "kh_test"), ("KMERHOSTING_API_URL", &api.base)]);

    api.reset(vec![
        Canned::json(
            429,
            r#"{"error":{"code":"operation_quota_exceeded","message":"You can open 3 support tickets a day.","request_id":"req_q"}}"#,
        )
        .header("Retry-After", "3600"),
    ]);
    let run = kmerhosting(
        &strings(&[
            "call",
            "support.tickets.create",
            "recipient=support@kmerhosting.com",
            "subject=DNS",
            "message=Hello",
        ]),
        &environment,
    )
    .await;
    assert_eq!(run.exit, 1);
    assert_eq!(
        run.stderr,
        "Error: You can open 3 support tickets a day. (operation_quota_exceeded, HTTP 429)\nRetry in 3600s.\nRequest ID: req_q\n"
    );

    api.reset(vec![Canned::json(
        403,
        r#"{"error":{"code":"free_plan_dashboard_only","message":"Free plans are managed in the Dashboard."}}"#,
    )]);
    let run = kmerhosting(&strings(&["call", "lxc.usage"]), &environment).await;
    assert_eq!(run.exit, 1);
    assert_eq!(
        run.stderr,
        "Error: Free plans are managed in the Dashboard. (free_plan_dashboard_only, HTTP 403)\n"
    );
    assert_eq!(api.requests()[0].url, "/v1/lxc/usage");

    let removed = kmerhosting(&strings(&["call", "billing.refunds.create"]), &environment).await;
    assert!(
        removed.stderr.contains("Unknown operation billing.refunds.create"),
        "{:?}",
        removed.stderr
    );
}
