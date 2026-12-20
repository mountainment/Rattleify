# A stand-in for `serde_json`

Rattle has no package manager and no procedural macros, so it can't build the real `serde_json`. This crate is built under the name `serde_json` in its place. It is safe Rust on `std` alone.

It has the part of the real crate that works on JSON values and text: `Value`, `Map`, `Number`, `json!`, `from_str`, `from_value`, `to_value`, `to_string` and `to_string_pretty`. A source that uses only that part compiles against either crate.

It has no serde. In place of `Serialize` and `Deserialize` it has two traits of its own, `ToJson` and `FromJson`, with impls for the JSON types, text, numbers, `bool`, `()`, `Option` and `Vec`. A type that derives serde's traits has no place here.

The feature `preserve_order` means what it means in the real crate: with it an object keeps its keys in the order in which they were added, and without it they are sorted.

It is not the real crate. What it lacks doesn't compile, and it can differ from the real one where its tests don't look. Not affiliated with serde_json or its authors.
