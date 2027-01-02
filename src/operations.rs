//! `kmerhosting operations` and `kmerhosting call`: every operation of the API by name.
//!
//! `operations.json` is written by `scripts/sync-operations.py` from the API's OpenAPI document,
//! the same table the SDK and the MCP server use.

use std::sync::LazyLock;

use reqwest::Method;
use serde_json::{Map, Value, json};

use crate::client::{CliError, Result, encode};

static OPERATIONS: LazyLock<Vec<Value>> =
    LazyLock::new(|| serde_json::from_str(include_str!("operations.json")).expect("operations.json lists the operations"));

/// Every operation, in the order of the OpenAPI document.
pub fn all() -> &'static [Value] {
    &OPERATIONS
}

/// The operation with this name or `operationId`.
pub fn find(name: &str) -> Option<&'static Value> {
    OPERATIONS.iter().find(|op| op["name"] == name || op["id"] == name)
}

fn text<'a>(op: &'a Value, key: &str) -> &'a str {
    op[key].as_str().unwrap_or("")
}

/// Scopes whose operations cannot be undone from the API or spend money, and need `--yes`.
const CONFIRMED_SCOPES: [&str; 4] = ["orders:write", "domains:transfer:write", "lxc:reinstall", "lxc:credentials:write"];

/// Why the operation needs `--yes`, if it does.
pub fn needs_confirmation(op: &Value) -> Option<&'static str> {
    if text(op, "scope") == "orders:write" {
        return Some("it is paid from the account credit");
    }
    if !op["write"].as_bool().unwrap_or(false) {
        return None;
    }
    let name = text(op, "name");
    if CONFIRMED_SCOPES.contains(&text(op, "scope"))
        || text(op, "method") == "DELETE"
        || ["delete", "cancel", "remove", "terminate", "reinstall", "password"]
            .iter()
            .any(|word| name.split(['.', '_']).any(|part| part == *word))
    {
        return Some("it cannot be undone from the API");
    }
    None
}

/// The lines of `kmerhosting operations [tag]`.
pub fn list(tag: Option<&str>) -> Vec<String> {
    let tag = tag.map(str::to_lowercase);
    all()
        .iter()
        .filter(|op| tag.as_deref().is_none_or(|t| text(op, "tag").to_lowercase() == t))
        .map(|op| {
            let scope = op["scope"].as_str().unwrap_or("public");
            format!("{:<44} {:<6} {}  [{scope}]", text(op, "name"), text(op, "method"), text(op, "path"))
        })
        .collect()
}

/// A `name=value` argument as JSON, typed by the field it fills.
fn typed(kind: &str, value: &str) -> Result<Value> {
    let invalid = || CliError::Message(format!("{value:?} is not a valid {kind}."));
    Ok(match kind {
        "integer" => json!(value.parse::<i64>().map_err(|_| invalid())?),
        "number" => json!(value.parse::<f64>().map_err(|_| invalid())?),
        "boolean" => match value {
            "true" | "yes" | "on" => json!(true),
            "false" | "no" | "off" => json!(false),
            _ => return Err(invalid()),
        },
        "array" | "object" => serde_json::from_str(value).map_err(|_| invalid())?,
        _ => json!(value),
    })
}

/// A request for an operation, ready to send.
#[derive(Debug, PartialEq)]
pub struct Call {
    pub method: Method,
    /// The path, with the query of a `GET`.
    pub path: String,
    pub body: Option<Value>,
    pub write: bool,
    /// The answer is a file (an invoice PDF).
    pub file: bool,
}

/// Builds the request of `kmerhosting call <operation> [name=value ...] [--data <json>]`.
pub fn prepare(op: &Value, assignments: &[String], data: Option<&str>) -> Result<Call> {
    let name = text(op, "name");
    let params: Vec<&str> = op["params"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let fields: Vec<&Value> = op["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(op["query"].as_array().into_iter().flatten())
        .collect();
    let mut members: Map<String, Value> = match data {
        None => Map::new(),
        Some(raw) => match serde_json::from_str::<Value>(raw) {
            Ok(Value::Object(object)) => object,
            _ => return Err("--data must be a JSON object.".into()),
        },
    };
    let mut path_values: Map<String, Value> = Map::new();
    for assignment in assignments {
        let Some((key, value)) = assignment.split_once('=') else {
            return Err(CliError::Message(format!("Use name=value, not {assignment:?}.")));
        };
        if params.contains(&key) {
            path_values.insert(key.into(), json!(value));
            continue;
        }
        let kind = fields
            .iter()
            .find(|f| f["name"] == key)
            .map(|f| text(f, "type"))
            .unwrap_or("string");
        members.insert(key.into(), typed(kind, value)?);
    }
    let mut path = text(op, "path").to_string();
    for param in &params {
        let value = path_values
            .get(*param)
            .or_else(|| members.get(*param))
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| CliError::Message(format!("Missing {param} for {name}.")))?
            .to_string();
        members.remove(*param);
        path = path.replace(&format!("{{{param}}}"), &encode(&value));
    }
    for field in fields.iter().filter(|f| f["required"] == true) {
        if !members.contains_key(text(field, "name")) {
            return Err(CliError::Message(format!("Missing field {} for {name}.", text(field, "name"))));
        }
    }
    let method = Method::from_bytes(text(op, "method").as_bytes()).map_err(|_| CliError::from("Unknown method."))?;
    let get = method == Method::GET;
    if get && !members.is_empty() {
        let query: Vec<String> = members
            .iter()
            .flat_map(|(key, value)| {
                let values = match value {
                    Value::Array(items) => items.clone(),
                    other => vec![other.clone()],
                };
                values.into_iter().map(move |v| {
                    let v = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
                    format!("{}={}", encode(key), encode(&v))
                })
            })
            .collect();
        path = format!("{path}?{}", query.join("&"));
    }
    Ok(Call {
        method,
        path,
        body: (!get).then(|| Value::Object(members)),
        write: op["write"].as_bool().unwrap_or(false),
        file: name.ends_with(".pdf"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn types_assignments_by_their_field() {
        let op = find("lxc.storage.purchase").unwrap();
        let call = prepare(op, &strings(&["serviceId=a b", "blocks=2"]), None).unwrap();
        assert_eq!(call.path, "/v1/lxc/instances/a%20b/storage");
        assert_eq!(call.body, Some(json!({ "blocks": 2 })));
        assert!(call.write);
        assert_eq!(needs_confirmation(op), Some("it is paid from the account credit"));
        assert!(prepare(op, &strings(&["serviceId=x", "blocks=two"]), None).is_err());
    }

    #[test]
    fn sends_get_members_as_the_query_and_checks_required_fields() {
        let op = find("support.tickets.list").unwrap();
        let call = prepare(op, &strings(&["status=open"]), None).unwrap();
        assert_eq!((call.path.as_str(), call.body), ("/v1/support/tickets?status=open", None));
        let create = find("support.tickets.create").unwrap();
        let missing = prepare(create, &strings(&["subject=DNS"]), None).unwrap_err();
        assert!(matches!(missing, CliError::Message(m) if m == "Missing field message for support.tickets.create."));
        let body = json!({ "subject": "DNS", "message": "Hi", "recipient": "support@kmerhosting.com", "priority": "high" });
        let call = prepare(create, &[], Some(&body.to_string())).unwrap();
        assert_eq!(call.body, Some(body));
        assert_eq!(needs_confirmation(create), None);
    }

    #[test]
    fn covers_pending_orders_and_failed_recharges() {
        let pay = find("billing.orders.pay").unwrap();
        let call = prepare(pay, &strings(&["token=abc"]), None).unwrap();
        assert_eq!(
            (call.path.as_str(), call.body),
            ("/v1/billing/orders/pay", Some(json!({ "token": "abc" })))
        );
        assert_eq!(needs_confirmation(pay), Some("it is paid from the account credit"));
        let orders = find("billing.orders.list").unwrap();
        assert_eq!(prepare(orders, &[], None).unwrap().path, "/v1/billing/orders");
        let abandon = find("billing.recharges.abandon").unwrap();
        let call = prepare(abandon, &[], Some(r#"{"topupIds":["r-1"]}"#)).unwrap();
        assert_eq!((call.path.as_str(), call.write), ("/v1/billing/recharges/abandon", true));
        assert!(list(Some("billing")).iter().any(|line| line.starts_with("billing.recharges.list")));
    }

    #[test]
    fn asks_for_yes_before_irreversible_changes() {
        assert!(needs_confirmation(find("lxc.domains.delete").unwrap()).is_some());
        assert!(needs_confirmation(find("domains.transfer.approve").unwrap()).is_some());
        assert!(needs_confirmation(find("lxc.domains.list").unwrap()).is_none());
        for name in ["lxc.backups.restore", "lxc.backups.enable", "lxc.backups.disable"] {
            assert!(needs_confirmation(find(name).unwrap()).is_some(), "{name}");
        }
        assert!(needs_confirmation(find("lxc.backups.run").unwrap()).is_none());
        assert!(list(Some("lxc")).iter().any(|line| line.starts_with("lxc.ssh_keys.add")));
    }

    #[test]
    fn follows_the_operations_the_api_keeps_in_the_dashboard() {
        for removed in [
            "referral.attach",
            "support.tickets.rate",
            "billing.refunds.create",
            "partner.activate",
            "affiliate.payouts.request",
        ] {
            assert!(find(removed).is_none(), "{removed} is no longer an API operation");
        }
        let usage = find("lxc.usage").unwrap();
        let call = prepare(usage, &[], None).unwrap();
        assert_eq!((call.method, call.path.as_str(), call.write), (Method::GET, "/v1/lxc/usage", false));
        let route = find("lxc.domains.create").unwrap();
        assert!(route["fields"].as_array().unwrap().iter().all(|f| f["name"] != "free"));
        let call = prepare(route, &strings(&["serviceId=s1", "domain=app.example.com"]), None).unwrap();
        assert_eq!(call.body, Some(json!({ "domain": "app.example.com" })));
    }
}
