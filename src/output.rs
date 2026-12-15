//! Human-readable output (`printHuman` in the TypeScript CLI).
//!
//! A list of objects becomes a table of at most 8 columns, each at most 32 characters wide; any other
//! list prints one value per line; an object prints `key: value` lines; anything else prints as is.
//! `null` and missing values print as `-`, nested values as compact JSON.

use serde_json::Value;

use crate::js;

const MAX_COLUMNS: usize = 8;
const MAX_WIDTH: usize = 32;

/// `formatValue(value)`.
pub fn format_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "-".into(),
        Some(v @ (Value::Object(_) | Value::Array(_))) => js::stringify(v),
        Some(v) => js::string(v),
    }
}

/// `printHuman(value)`, as the lines `console.log` would write.
pub fn human_lines(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) if items.is_empty() => vec!["No results.".into()],
        Some(Value::Array(items)) => match items.iter().map(Value::as_object).collect::<Option<Vec<_>>>() {
            Some(rows) => table(&rows),
            None => items.iter().map(|item| format_value(Some(item))).collect(),
        },
        Some(Value::Object(map)) => js::ordered_keys(map)
            .into_iter()
            .map(|key| format!("{key}: {}", format_value(map.get(key))))
            .collect(),
        other => vec![format_value(other)],
    }
}

fn table(rows: &[&serde_json::Map<String, Value>]) -> Vec<String> {
    let mut keys: Vec<&String> = Vec::new();
    for row in rows {
        for key in js::ordered_keys(row) {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    keys.truncate(MAX_COLUMNS);
    let widths: Vec<usize> = keys
        .iter()
        .map(|key| {
            let longest = rows.iter().map(|row| js::length(&format_value(row.get(*key)))).max().unwrap_or(0);
            js::length(key).max(longest).min(MAX_WIDTH)
        })
        .collect();
    let mut lines = Vec::with_capacity(rows.len() + 2);
    lines.push(
        keys.iter()
            .zip(&widths)
            .map(|(key, width)| js::pad_end(key, js::length(key), *width))
            .collect::<Vec<_>>()
            .join("  "),
    );
    lines.push(widths.iter().map(|width| "-".repeat(*width)).collect::<Vec<_>>().join("  "));
    for row in rows {
        let cells: Vec<String> = keys
            .iter()
            .zip(&widths)
            .map(|(key, width)| {
                let (cell, len) = js::slice(&format_value(row.get(*key)), MAX_WIDTH);
                js::pad_end(&cell, len, *width)
            })
            .collect();
        lines.push(cells.join("  "));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prints_a_table_like_the_typescript_cli() {
        let rows = json!([
            { "id": "a", "n": 1.0, "deep": { "x": [1] } },
            { "id": "a-very-long-identifier-that-goes-past-the-limit", "extra": null }
        ]);
        assert_eq!(
            human_lines(Some(&rows)),
            vec![
                "id                                n  deep       extra",
                "--------------------------------  -  ---------  -----",
                "a                                 1  {\"x\":[1]}  -    ",
                "a-very-long-identifier-that-goes  -  -          -    ",
            ]
        );
    }

    #[test]
    fn prints_lists_objects_and_scalars() {
        assert_eq!(human_lines(Some(&json!([]))), vec!["No results."]);
        assert_eq!(human_lines(Some(&json!(["a", 2, null, [1], {}]))), vec!["a", "2", "-", "[1]", "{}"]);
        assert_eq!(
            human_lines(Some(&json!({ "b": true, "1": null, "a": { "k": 1 } }))),
            vec!["1: -", "b: true", "a: {\"k\":1}"]
        );
        assert_eq!(human_lines(Some(&json!("text"))), vec!["text"]);
        assert_eq!(human_lines(None), vec!["-"]);
        assert_eq!(human_lines(Some(&json!({}))), Vec::<String>::new());
    }
}
