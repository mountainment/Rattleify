# A stand-in for `serde_json`

Rattle has no package manager and no procedural macros, so it can't build the real `serde_json`. This crate is built under the name `serde_json` in its place. It is safe Rust on `std` alone: no dependency, no `unsafe`, no build script.

It has the part of the real crate that works on JSON values and text: `Value`, `Map`, `Number`, `json!`, `from_str`, `from_value`, `to_value`, `to_string` and `to_string_pretty`. A source that uses only that part compiles against either crate and gets the same answers.

It has no serde. In place of `Serialize` and `Deserialize` it has two traits of its own, `ToJson` and `FromJson`. A type that derives serde's traits has no place here.

It was written against `serde_json` 1.0.157 with the features `preserve_order` and `float_roundtrip`, and is compared with that release by the tests in `tests/shim` of rattleify. Where this page says "the same", those tests check it. Where they don't, it says so.

## Features

| Feature | Meaning |
|---|---|
| `preserve_order` | As in the real crate. With it an object keeps its keys in the order in which they were added. Without it they are sorted. |

Numbers are always read the way the real crate reads them with `float_roundtrip`: to the nearest float. The real crate's other features (`arbitrary_precision`, `raw_value`, `unbounded_depth`) are not here.

## What it has

| Item | What is there |
|---|---|
| `from_str` | Reads a text into any type with `FromJson`. The same texts are accepted and refused, with the same message, line and column, and the same limit of 128 on nesting. |
| `to_string`, `to_string_pretty` | Write any type with `ToJson`. The text is the real crate's byte for byte, floats included. |
| `to_value`, `from_value` | Between a `Value` and a type with one of the two traits. A mismatch gives the real crate's message, such as ``invalid type: string "a", expected u8``. |
| `json!` | The real macro's grammar: `null`, `true`, `false`, arrays, objects, any expression as a value, and a literal, an expression or a parenthesized expression as a key. A value is borrowed, not moved. |
| `Value` | The six variants. `get`, `get_mut`, `take`, every `is_*` and `as_*` method, indexing with `[...]` by `usize`, `&str` and `String` for reading and writing, `Display` (`{:#}` is the pretty form), `Debug`, `Default`, `FromStr`, `Clone`, `==`. |
| `Value` conversions | `From` for the integer types up to 64 bits, `f32`, `f64`, `bool`, `String`, `&str`, `Cow<str>`, `Number`, `Map`, `Vec<T>`, `&[T]`, `()` and `Option<T>`. `FromIterator<T>`. `==` with `&str`, `String`, `bool` and every number type, both ways round. |
| `Map<String, Value>` | `new`, `with_capacity`, `clear`, `get`, `get_mut`, `get_key_value`, `contains_key`, `insert`, `shift_insert`, `remove`, `remove_entry`, `swap_remove`, `swap_remove_entry`, `shift_remove`, `shift_remove_entry`, `append`, `entry`, `len`, `is_empty`, `iter`, `iter_mut`, `keys`, `values`, `values_mut`, `into_values`, `retain`, `sort_keys`, indexing by `&str` and `&String`, `FromIterator`, `Extend`, `IntoIterator` for the map and for references to it, `==` in any order, `Debug`, `Clone`, `Default`. |
| `map::Entry` | `key`, `or_insert`, `or_insert_with`, `and_modify`. `VacantEntry` has `key` and `insert`. `OccupiedEntry` has `key`, `get`, `get_mut`, `into_mut`, `insert`, `remove`, `swap_remove` and `shift_remove`. |
| `Number` | `is_i64`, `is_u64`, `is_f64`, `as_i64`, `as_u64`, `as_f64`, `from_f64`, `From` for the integer types up to 64 bits, `Display`, `Debug`, `==`. As in the real crate, `2` and `2.0` are not equal, and `1u64` and `1i64` are. |
| `Error`, `Result`, `error::Category` | `line`, `column`, `classify`, `is_syntax`, `is_eof`, `is_data`, `is_io`, `Display`, `Debug`, `std::error::Error`. |
| `ToJson`, `FromJson` | The two traits, public at the crate's root. See below. |

### The two traits

`ToJson` has one method, `to_json(&self) -> Value`. It is implemented for `Value`, `Map<String, Value>`, `Number`, `String`, `&str`, `Cow<str>`, `char`, `bool`, `()`, the integer types up to 64 bits, `f32`, `f64`, `Option<T>`, `Vec<T>`, `&[T]`, and for `&T` and `&mut T` of any of them.

`FromJson` has one method, `from_json(value: Value) -> Result<Self>`. It is implemented for `Value`, `Number`, `Map<String, Value>`, `String`, `bool`, `()`, the integer types up to 64 bits, `f32`, `f64`, `Option<T>` and `Vec<T>`.

A type of your own can implement either by hand, and then it goes wherever the built-in ones go: into `json!`, `to_string`, `from_str`, `Vec` and `Option`.

## What it lacks

Code that uses any of these does not compile against this crate.

- **serde.** No `Serialize`, `Deserialize`, `Serializer` or `Deserializer`, no derives, no `serde_json::ser` or `serde_json::de` modules, no `Deserializer::from_str`, no `StreamDeserializer`.
- **Readers and writers.** No `from_reader`, `from_slice`, `to_writer`, `to_vec` or their pretty forms. Text in, text out.
- **Other types as JSON.** Tuples, arrays of a fixed length, `Box`, `HashMap`, `BTreeMap`, `u128` and `i128` have neither trait. A fixed array can go in as a slice.
- **On `Value`:** `pointer`, `pointer_mut`, `sort_all_objects`, `Hash`, `From<[T; N]>`, `FromIterator<(K, V)>`, and `==` with a bare `str` (compare with a `&str`).
- **On `Map`:** `Hash`, lookups by anything but `&str` (a `&String` works where a `&str` is wanted), and `remove_entry` with its `swap_` and `shift_` forms on an `OccupiedEntry`. The iterators have `next` and `next_back` and nothing else of their own, so `map.iter().len()` is not there. `map.len()` is.
- **On `Number`:** `as_i128`, `as_u128`, `from_i128`, `from_u128`, `FromStr`, `Hash`.
- **On `Error`:** `io_error_kind`, and the conversion into `std::io::Error`. `is_io` is always false.
- **`RawValue`** and everything else behind a feature of the real crate.

## Known differences

Where both crates compile the same source and can still differ:

1. **`to_string` and `to_string_pretty` of an `f32`** print the digits of the `f64` that it widens to: `0.10000000149011612`, where the real crate prints `0.1`. This holds inside a `Vec` or an `Option` too. Through a `Value` there is no difference: `json!`, `to_value` and `Value::from` widen an `f32` in both crates.
2. **`from_str::<f32>`** reads the text as an `f64` and rounds that. The real crate reads it straight into an `f32`. So a number too large for an `f32` is an infinity here and `number out of range` there, and a text within a hair of the middle of two neighbouring `f32`s can become the other neighbour. `from_value::<f32>` is the same in both.
3. **`from_str` into a type that the JSON doesn't fit** gives the real crate's message without its place: `invalid type: integer `5`, expected a string`, where the real crate adds ` at line 1 column 1`. `line()` and `column()` are 0. If a text is both malformed and the wrong type, this crate reports the malformation, and the real crate reports whichever comes first in the text.
4. **`swap_remove`, `shift_remove`** and their `_entry` forms exist without `preserve_order` too, where the real crate has them only with it. Without the feature they remove the key and the rest stays sorted.
5. **`to_string`, `to_string_pretty` and `to_value` take `T`**, where the real ones take `&T` (and `to_value` takes `T`). Pass a reference, as the real ones want, and the same call compiles for both. Clippy may then call the reference needless.
6. **An exponent has a sign**: `1e+21`, `1e-7`. That is what 1.0.157 prints. Earlier releases of the real crate printed `1e21`. To stand in for one of those, turn off the constant `PLUS_BEFORE_EXPONENT` in `src/number.rs`. This claim about earlier releases is not tested.
7. **A long `json!`** costs the compiler two macro steps for an entry of an object with a one-token key, where the real macro costs three. So every literal that the real macro takes this one takes, and some longer ones: with the compiler's usual limit of 128, the real macro stops between 36 and 40 entries, and this one takes 48.

## Limits and costs

- An object is a `Vec` of entries. With `preserve_order` a lookup walks it, so it costs time in proportion to the number of keys. Without the feature the entries are sorted, a lookup is a binary search, and an `insert` of a new key moves the entries after it. There is no hash table.
- Reading stops at 128 levels of nesting with `recursion limit exceeded`, as the real crate does. Writing is not recursive, and takes a value of any depth.
- `Clone`, `==`, `Debug` and dropping a `Value` go down one call for each level of nesting, as in the real crate. A value that code builds by hand hundreds of thousands of levels deep can run out of stack there.
- `to_string` of a `Value` copies the value before it writes it.
- Arithmetic that takes its size from the input is checked or saturating, so no text or value should be able to overflow an integer. The tests run hostile numbers and a few thousand damaged documents with overflow checks on.

## What it needs from `std`

Everything here is ordinary, but a young `std` may not have all of it yet. The parts that matter most are first.

- **`{}` of an `f64`** has to print the fewest digits that read back as the same float, and of several such the nearest. This crate takes those digits and lays them out again itself, so it doesn't matter whether `std` writes an exponent or which of two equally near texts it picks.
- **`str::parse::<f64>()`** has to give the nearest float for any JSON number text, with any number of digits and an exponent.
- **`f64::to_bits`**, `is_finite`, `is_infinite`, and casts between the number types.
- Integers: `checked_add`, `checked_mul`, `saturating_add`, `saturating_sub`, `saturating_mul`, `wrapping_sub`, and `TryFrom` between the integer types.
- Text: `String::from_utf8`, `str::get` with a range, `as_bytes`, `bytes`, `chars`, `push`, `push_str`, `cmp`.
- `Vec`: `push`, `pop`, `insert`, `remove`, `swap_remove`, `last`, `last_mut`, `clear`, `with_capacity`, `sort_by`, and the iterator types `std::slice::Iter`, `std::slice::IterMut` and `std::vec::IntoIter` with `next` and `next_back`.
- `std::mem::take` and `std::mem::replace`.
- `std::fmt`: `Display`, `Debug`, `write!`, `format!`, `Formatter::write_str`, `Formatter::alternate`, and `Formatter::debug_map` with `entries` and `finish`.
- Traits: `From`, `Into`, `TryFrom`, `FromIterator`, `Extend`, `IntoIterator`, `Iterator`, `DoubleEndedIterator`, `Default`, `Clone`, `PartialEq`, `Eq`, `std::ops::Index`, `std::ops::IndexMut`, `std::str::FromStr`, `std::error::Error`.
- `std::borrow::Cow<str>`, `std::cmp::Ordering`, and the macros `vec!`, `panic!` and `stringify!`.

It is not the real crate. What it lacks doesn't compile, and it can differ from the real one where its tests don't look. Not affiliated with serde_json or its authors.
