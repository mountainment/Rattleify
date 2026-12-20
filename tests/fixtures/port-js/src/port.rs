//! The Rust port of `src/labels.ts`.

#![forbid(unsafe_code)]

mod words;

use crate::js::to_index;
use serde_json::Value;

/// Port of `titleCase`.
pub fn title_case(text: String) -> String {
    let parts: Vec<String> = text.split(' ').map(words::capital).collect();
    parts.join(" ")
}

/// Port of `countLabels`: how many keys an object has, or items a list.
pub fn count_labels(labels: Value) -> i64 {
    match labels {
        Value::Object(map) => map.len() as i64,
        Value::Array(items) => items.len() as i64,
        _ => 0,
    }
}

/// Port of `pick`: the label at an index, as JS reads the number.
pub fn pick(labels: Vec<String>, at: f64) -> Option<String> {
    labels.get(to_index(at)?).cloned()
}

/// Port of `summary`: what the labels are, as an object.
pub fn summary(labels: Vec<String>) -> Value {
    serde_json::json!({
        "count": labels.len(),
        "first": labels.first(),
        "all": labels,
    })
}

/// Port of `half`. JS has one kind of number, so half of 4 is recorded as 2.
pub fn half(n: f64) -> Value {
    serde_json::json!({ "half": n / 2.0 })
}

/// Port of `firstKey`: an object's first key, in the order in which it was written.
pub fn first_key(labels: Value) -> Option<String> {
    labels.as_object()?.keys().next().cloned()
}

/// Port of `describe`.
pub async fn describe(labels: Vec<String>) -> String {
    labels.join(", ")
}
