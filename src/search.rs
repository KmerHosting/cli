//! `kmerhosting domains search`: the public availability and price search, without an API key.

use serde_json::{Map, Value};

use crate::client::{CliError, Result, body_text, fetch_url, header};
use crate::js;

pub const DEFAULT_SEARCH_URL: &str = "https://api.kmerhosting.com";

/// Calls `GET <base>/api/domain-search?domains=a,b` with no `Authorization` header and returns the
/// parsed answer (`{}` for an empty body, `{ "message": text }` for a body that is not JSON).
pub async fn search(http: &reqwest::Client, names: &[String], base_url: Option<&str>) -> Result<Value> {
    let list: Vec<&str> = names.iter().map(|name| js::trim(name)).filter(|name| !name.is_empty()).collect();
    if list.is_empty() || list.len() > 20 {
        return Err("Pass between 1 and 20 domain names to `domains search`.".into());
    }
    let base = base_url.unwrap_or(DEFAULT_SEARCH_URL).trim_end_matches('/');
    let query: String = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("domains", &list.join(","))
        .finish();
    let url = fetch_url(&format!("{base}/api/domain-search?{query}"))?;
    let response = http
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|_| CliError::from("fetch failed"))?;
    let status = response.status();
    let retry_after = header(response.headers(), "Retry-After");
    let text = body_text(response).await?;
    let payload = if text.is_empty() {
        Value::Object(Map::new())
    } else {
        serde_json::from_str(&text).unwrap_or_else(|_| {
            let mut map = Map::new();
            map.insert("message".into(), Value::String(text));
            Value::Object(map)
        })
    };
    if !status.is_success() {
        let status = status.as_u16();
        let code = match js::read(Some(&payload), "error")? {
            Some(Value::String(code)) => code.clone(),
            _ if status == 429 => "search_rate_limited".into(),
            _ => "request_failed".into(),
        };
        let message = match js::prop(Some(&payload), "message") {
            Some(Value::String(message)) => message.clone(),
            _ => format!("Domain search failed with status {status}."),
        };
        let retry = retry_after
            .filter(|r| !r.is_empty())
            .map(|r| format!(" Retry in {r}s."))
            .unwrap_or_default();
        return Err(CliError::Message(format!("{message} ({code}, HTTP {status}){retry}")));
    }
    Ok(payload)
}

/// `searchRows(results)`: one `domain`, `status`, `registration_usd`, `renewal_usd` row per result.
/// A value JavaScript would leave `undefined` is `null` here; both print as `-`.
pub fn rows(results: &Value) -> Result<Value> {
    let Value::Array(entries) = results else {
        return Err("results.map is not a function".into());
    };
    let mut rows = Vec::with_capacity(entries.len());
    for entry in entries {
        let registrar = js::nullish(js::read(Some(entry), "registrar")?);
        let domain = js::prop(Some(entry), "domainName");
        let price = js::nullish(js::prop(Some(entry), "price"));
        let status = match js::nullish(js::prop(registrar, "status")) {
            Some(status) => status.clone(),
            None if js::truthy(js::prop(registrar, "available")) => Value::String("available".into()),
            None => Value::String("unavailable".into()),
        };
        let registration = js::nullish(js::prop(price, "registration_price_usd")).or_else(|| js::prop(registrar, "customerPriceUsd"));
        let mut row = Map::new();
        row.insert("domain".into(), domain.cloned().unwrap_or(Value::Null));
        row.insert("status".into(), status);
        row.insert("registration_usd".into(), registration.cloned().unwrap_or(Value::Null));
        row.insert(
            "renewal_usd".into(),
            js::prop(price, "renewal_price_usd").cloned().unwrap_or(Value::Null),
        );
        rows.push(Value::Object(row));
    }
    Ok(Value::Array(rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builds_rows_like_the_typescript_cli() {
        let results = json!([
            { "domainName": "example.com", "registrar": { "status": "available" }, "price": { "registration_price_usd": 12.5, "renewal_price_usd": 14 } },
            { "domainName": "example.cm", "registrar": { "available": false, "customerPriceUsd": 20 }, "price": null },
            { "domainName": "taken.cm", "registrar": { "available": true } },
            5
        ]);
        assert_eq!(
            rows(&results).unwrap(),
            json!([
                { "domain": "example.com", "status": "available", "registration_usd": 12.5, "renewal_usd": 14 },
                { "domain": "example.cm", "status": "unavailable", "registration_usd": 20, "renewal_usd": null },
                { "domain": "taken.cm", "status": "available", "registration_usd": null, "renewal_usd": null },
                { "domain": null, "status": "unavailable", "registration_usd": null, "renewal_usd": null }
            ])
        );
        assert_eq!(
            rows(&json!([null])).unwrap_err_message(),
            "Cannot read properties of null (reading 'registrar')"
        );
        assert_eq!(rows(&json!({})).unwrap_err_message(), "results.map is not a function");
    }

    trait ErrMessage {
        fn unwrap_err_message(self) -> String;
    }

    impl ErrMessage for Result<Value> {
        fn unwrap_err_message(self) -> String {
            match self {
                Err(CliError::Message(message)) => message,
                other => panic!("expected an error, got {other:?}"),
            }
        }
    }
}
