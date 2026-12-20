//! A stand-in for the crate `serde`, written for Rattle. It goes with the stand-in for
//! `serde_json`, and is of no use alone.
//!
//! It has no data model, no derives and nothing to implement. It only gives serde's names
//! to the two traits of the JSON stand-in. So a bound such as `T: serde::Serialize` or
//! `T: serde::de::DeserializeOwned`, on a function that hands `T` to `serde_json::to_string`
//! or takes it from `serde_json::from_str`, compiles here as it does with the real crates,
//! for the types that the JSON stand-in knows: JSON values, text, numbers, `bool`, `Option`
//! and `Vec`.
//!
//! The `README.md` beside this crate says what is missing.

#![forbid(unsafe_code)]

pub use serde_json::ToJson as Serialize;

pub mod ser {
    pub use serde_json::ToJson as Serialize;
}

pub mod de {
    pub use serde_json::FromJson as DeserializeOwned;
}
