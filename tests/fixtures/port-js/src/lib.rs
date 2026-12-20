//! JS bindings for `src/labels.ts`. This is the half of a port that Rust Anything writes
//! itself, and it needs procedural macros, which Rattle doesn't have.

use napi_derive::napi;

pub mod js;
pub mod port;
mod glue;

pub use port::title_case;

#[napi(js_name = "titleCase")]
pub fn title_case_js(text: String) -> String {
    port::title_case(text)
}

#[napi(js_name = "countLabels")]
pub fn count_labels_js(labels: serde_json::Value) -> i64 {
    glue::checked(port::count_labels(labels))
}

#[napi(js_name = "pick")]
pub fn pick_js(labels: Vec<String>, at: f64) -> Option<String> {
    port::pick(labels, at)
}
