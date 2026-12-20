# A stand-in for `serde`

Rattle has no package manager and no procedural macros, so it can't build the real `serde`. This crate is built under the name `serde` in its place, together with the stand-in for `serde_json` that it depends on.

It exists for one pattern, which the helper modules of Rust Anything's ports use:

```rust
pub fn from_json<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("TypeError: {e}"))
}

pub fn to_json<T: serde::Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}
```

## What it has

| Name | What it is here |
|---|---|
| `serde::Serialize`, `serde::ser::Serialize` | The JSON stand-in's `ToJson` |
| `serde::de::DeserializeOwned` | The JSON stand-in's `FromJson` |

Both are implemented for JSON values, text, numbers, `bool`, `()`, `Option` and `Vec`, and for nothing else.

## What it lacks

Everything else. In particular:

- **No derives.** `#[derive(Serialize, Deserialize)]` needs a procedural macro, and Rattle has none. `rattleify scan` reports each one (R108).
- **No `Deserialize<'de>`, `Serializer` or `Deserializer`.** Code that implements serde's traits by hand, or names one of them with a lifetime, doesn't compile against this crate.
- **No other format.** The two traits speak JSON only.

Not affiliated with serde or its authors.
