//! Turns the recording that Rust Anything keeps with a port into tests of its logic.
//!
//! The recording, `cases.jsonl`, has what the original program gave for each call. Each
//! case becomes a call of the port's function with those arguments, written as Rust
//! literals, and a check of what comes back. Rattle then builds and runs them as `#[test]`
//! functions, so its build of the logic is checked against the original program.

use crate::manifest::Package;
use crate::model::Skipped;
use crate::port::{self, Split};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use syn::{FnArg, GenericArgument, Item, PathArguments, ReturnType, Type, Visibility};

/// The module of the replayed cases, in the logic's own crate.
pub const MODULE: &str = "rattle_replay";
/// How many of a function's cases are replayed.
const MOST: usize = 1000;
/// How many cases one test function checks. The first that differs ends its test.
const TOGETHER: usize = 100;

pub struct Replayed {
    /// The module's text, if any case can be replayed.
    pub text: Option<String>,
    /// How many cases it replays.
    pub cases: usize,
    pub tests: usize,
    pub skipped: Vec<Skipped>,
    pub notes: Vec<String>,
}

/// A type that a recorded value can be written as.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// An integer type, by the name that the test calls it.
    Int(String),
    Float(String),
    Bool,
    Text,
    /// `&str`
    TextRef,
    /// `&[u8]`, which a C string comes as.
    Bytes,
    List(Box<Kind>),
    /// `&[T]`
    Slice(Box<Kind>),
    Maybe(Box<Kind>),
    Ref(Box<Kind>),
    Tuple(Vec<Kind>),
    /// `serde_json::Value`
    Json,
    Unit,
}

struct Function {
    name: String,
    params: Vec<(String, Kind)>,
    returns: Kind,
    /// It returns a `Result`, and `returns` is what its `Ok` holds.
    fallible: bool,
}

/// C's integer and float types, as x86-64 Linux has them.
const C_TYPES: &[(&str, &str)] = &[
    ("c_char", "i8"),
    ("c_schar", "i8"),
    ("c_uchar", "u8"),
    ("c_short", "i16"),
    ("c_ushort", "u16"),
    ("c_int", "i32"),
    ("c_uint", "u32"),
    ("c_long", "i64"),
    ("c_ulong", "u64"),
    ("c_longlong", "i64"),
    ("c_ulonglong", "u64"),
    ("c_float", "f32"),
    ("c_double", "f64"),
];
const INTEGERS: &[&str] = &[
    "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize",
];

/// Writes the replay of a port's recording, if it has one.
pub fn write(package: &Package, split: &Split, language: Option<&str>) -> Option<Replayed> {
    let recording = fs::read_to_string(package.dir.join(port::RECORDING_FILE)).ok()?;
    let mut replayed = Replayed {
        text: None,
        cases: 0,
        tests: 0,
        skipped: Vec::new(),
        notes: Vec::new(),
    };
    let has_json = split.outside.iter().any(|one| one.name == "serde_json");
    let functions = split
        .port_file
        .as_ref()
        .and_then(|file| fs::read_to_string(package.dir.join(file)).ok())
        .and_then(|text| syn::parse_file(&text).ok())
        .map(|file| functions(&file, has_json))
        .unwrap_or_default();

    let mut skipped: BTreeMap<String, usize> = BTreeMap::new();
    let mut skip = |reason: String| *skipped.entry(reason).or_default() += 1;
    // Each function's cases, in the recording's order.
    let mut order: Vec<&str> = Vec::new();
    let mut checks: BTreeMap<&str, Vec<Check>> = BTreeMap::new();
    let mut total = 0;
    for (index, line) in recording.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        total += 1;
        let Ok(case) = serde_json::from_str::<Value>(line) else {
            skip("a line that isn't JSON".to_string());
            continue;
        };
        if case.get("class").is_some() {
            skip("a case of a class, which has no one call to replay".to_string());
            continue;
        }
        let Some(recorded) = case.get("fn").and_then(Value::as_str) else {
            skip("a line without a function's name".to_string());
            continue;
        };
        let Some(function) = functions.get(&snake_case(recorded)) else {
            skip(format!(
                "`{recorded}`: `src/port.rs` has no `pub fn {}` whose types a literal can have",
                snake_case(recorded)
            ));
            continue;
        };
        let name = function.name.as_str();
        match check(function, &case, index + 1) {
            Ok(check) => {
                let list = checks.entry(name).or_default();
                if list.is_empty() {
                    order.push(name);
                }
                if list.len() < MOST {
                    list.push(check);
                } else {
                    skip(format!("`{recorded}`: more than its first {MOST} cases"));
                }
            }
            Err(reason) => skip(format!("`{recorded}`: {reason}")),
        }
    }

    let mut body = String::new();
    // JSON from these languages has one kind of number: what they write for 2.0 is 2. So
    // is JSON whose language isn't known.
    let mut same = Same {
        one_number: matches!(
            language,
            None | Some("TypeScript" | "JavaScript" | "Go" | "C#" | "Swift")
        ),
        ..Same::default()
    };
    for name in order {
        let function = &functions[name.trim_start_matches("r#")];
        let list = &checks[name];
        same.add(&function.returns);
        let plain: Vec<&Check> = list.iter().filter(|check| !check.panics).collect();
        let shown = name.trim_start_matches("r#");
        for (number, group) in plain.chunks(TOGETHER).enumerate() {
            let _ = writeln!(body, "\n#[test]\nfn {shown}_{}() {{", number + 1);
            for check in group {
                let _ = writeln!(body, "    {}", check.text);
            }
            body.push_str("}\n");
            replayed.tests += 1;
        }
        // The original threw, and the port's function has no `Result` to say so with.
        for check in list.iter().filter(|check| check.panics) {
            let _ = writeln!(
                body,
                "\n#[test]\n#[should_panic]\nfn {shown}_fails_at_line_{}() {{\n    {}\n}}",
                check.line, check.text
            );
            replayed.tests += 1;
        }
        replayed.cases += list.len();
    }

    replayed.skipped = skipped
        .into_iter()
        .map(|(reason, cases)| Skipped { reason, cases })
        .collect();
    let file = format!("{MODULE}.rs");
    if replayed.cases == 0 {
        replayed.notes.push(format!(
            "`{}` has {total} cases, and none could be written as a test. `rattleify scan` lists why.",
            port::RECORDING_FILE
        ));
        return Some(replayed);
    }
    replayed.notes.push(format!(
        "`{file}` replays {} of the {total} cases in `{}` as {}, which `bazel test //...` runs. They are checked by running them, not by proof.",
        replayed.cases,
        port::RECORDING_FILE,
        crate::manifest::count(replayed.tests, "test", "tests"),
    ));

    let mut text = format!(
        "//! What the original program did, as tests of the port. `rattleify init` wrote this from\n//! `{}`, and writes it again when that changes. Cargo doesn't read this file.\n//!\n//! Each line calls the port with a recorded case's arguments and checks what it gives. The\n//! number is the case's line in `{}`.\n\n#![allow(unused_parens)]\n\nuse crate::port;\n",
        port::RECORDING_FILE,
        port::RECORDING_FILE,
    );
    text.push_str(&same.text());
    text.push_str(&body);
    replayed.text = Some(text);
    Some(replayed)
}

/// One case as a statement of a test.
struct Check {
    text: String,
    line: usize,
    /// The statement is a call that has to panic.
    panics: bool,
}

fn check(function: &Function, case: &Value, line: usize) -> Result<Check, String> {
    let empty = Vec::new();
    let given = case.get("args").and_then(Value::as_array).unwrap_or(&empty);
    let named = case.get("kwargs").and_then(Value::as_object);
    if given.len() > function.params.len() {
        return Err("more arguments than the port's function takes".to_string());
    }
    if ["args_after", "stdout", "post"]
        .iter()
        .any(|key| case.get(key).is_some())
    {
        return Err(
            "the call changed an argument or printed, which a check of its result doesn't show"
                .to_string(),
        );
    }
    let mut arguments = Vec::new();
    for (index, (name, kind)) in function.params.iter().enumerate() {
        let value = given
            .get(index)
            .or_else(|| named.and_then(|named| named.get(name)));
        match value {
            Some(value) => arguments.push(literal(kind, value)?),
            None if matches!(kind, Kind::Maybe(_)) => arguments.push("None".to_string()),
            None => return Err("fewer arguments than the port's function takes".to_string()),
        }
    }
    if let Some(named) = named
        && let Some(unknown) = named
            .keys()
            .find(|key| !function.params.iter().any(|(name, _)| name == *key))
    {
        return Err(format!(
            "a keyword argument `{unknown}` that the port's function doesn't have"
        ));
    }
    let call = format!("port::{}({})", function.name, arguments.join(", "));

    let (text, panics) = if let Some(want) = case.get("ok") {
        let want = literal(&function.returns, want)?;
        let helper = if function.fallible {
            "check_ok"
        } else {
            "check"
        };
        (format!("{helper}({call}, {want}, {line});"), false)
    } else if let Some(error) = case.get("error") {
        // Where the C original crashed, its behavior was undefined, and a port has its own.
        if error
            .as_str()
            .is_some_and(|text| text.starts_with("crash:"))
        {
            return Err("the original crashed there, which a port isn't held to".to_string());
        }
        // PHP names the caller when it refuses an argument's type at the call itself, and
        // the caller of a recorded call is Rust Anything's driver. The function never ran.
        if error
            .as_str()
            .is_some_and(|text| text.contains("/.rust-anything/driver."))
        {
            return Err(
                "the original's language refused the call before the function ran, which is the bindings' to do"
                    .to_string(),
            );
        }
        if function.fallible {
            (format!("check_err({call}, {line});"), false)
        } else {
            (format!("let _ = {call};"), true)
        }
    } else {
        return Err("a case with neither a result nor an error".to_string());
    };
    Ok(Check { text, line, panics })
}

/// The `pub fn`s of `src/port.rs` whose arguments and result a literal can have, by name.
fn functions(file: &syn::File, has_json: bool) -> BTreeMap<String, Function> {
    let mut found = BTreeMap::new();
    for item in &file.items {
        let Item::Fn(item) = item else {
            continue;
        };
        let signature = &item.sig;
        if !matches!(item.vis, Visibility::Public(_))
            || signature.asyncness.is_some()
            || matches!(signature.safety, syn::Safety::Unsafe(_))
            || !signature.generics.params.is_empty()
        {
            continue;
        }
        let params: Option<Vec<(String, Kind)>> = signature
            .inputs
            .iter()
            .map(|input| {
                let FnArg::Typed(input) = input else {
                    return None;
                };
                let syn::Pat::Ident(name) = &*input.pat else {
                    return None;
                };
                Some((name.ident.to_string(), kind(&input.ty, has_json)?))
            })
            .collect();
        let (returns, fallible) = match &signature.output {
            ReturnType::Default => (Some(Kind::Unit), false),
            ReturnType::Type(_, ty) => match generic(ty, "Result") {
                Some(ok) => (kind(ok, has_json), true),
                None => (kind(ty, has_json), false),
            },
        };
        // What comes back is compared by value, so it can't be borrowed.
        let owned = returns.as_ref().is_some_and(|kind| !kind.borrows());
        if let (Some(params), Some(returns), true) = (params, returns, owned) {
            let name = signature.ident.to_string();
            found.insert(
                name.trim_start_matches("r#").to_string(),
                Function {
                    name,
                    params,
                    returns,
                    fallible,
                },
            );
        }
    }
    found
}

impl Kind {
    fn borrows(&self) -> bool {
        match self {
            Kind::TextRef | Kind::Bytes | Kind::Slice(_) | Kind::Ref(_) => true,
            Kind::List(inner) | Kind::Maybe(inner) => inner.borrows(),
            Kind::Tuple(parts) => parts.iter().any(Kind::borrows),
            _ => false,
        }
    }
}

/// The first type argument of `name<..>`, such as the `T` of `Option<T>`.
fn generic<'a>(ty: &'a Type, name: &str) -> Option<&'a Type> {
    let Type::Path(path) = ty else {
        return None;
    };
    let last = path.path.segments.last()?;
    if last.ident != name {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &last.arguments else {
        return None;
    };
    arguments.args.iter().find_map(|argument| match argument {
        GenericArgument::Type(ty) => Some(ty),
        _ => None,
    })
}

fn kind(ty: &Type, has_json: bool) -> Option<Kind> {
    match ty {
        Type::Paren(inner) => kind(&inner.elem, has_json),
        Type::Group(inner) => kind(&inner.elem, has_json),
        Type::Tuple(tuple) if tuple.elems.is_empty() => Some(Kind::Unit),
        Type::Tuple(tuple) => tuple
            .elems
            .iter()
            .map(|part| kind(part, has_json))
            .collect::<Option<Vec<Kind>>>()
            .map(Kind::Tuple),
        Type::Reference(reference) if reference.mutability.is_none() => match &*reference.elem {
            Type::Path(path) if path.path.is_ident("str") => Some(Kind::TextRef),
            Type::Slice(slice) => match kind(&slice.elem, has_json)? {
                Kind::Int(name) if name == "u8" => Some(Kind::Bytes),
                other => Some(Kind::Slice(Box::new(other))),
            },
            other => Some(Kind::Ref(Box::new(kind(other, has_json)?))),
        },
        Type::Path(path) if path.qself.is_none() => {
            let segments: Vec<String> = path
                .path
                .segments
                .iter()
                .map(|segment| segment.ident.to_string())
                .collect();
            let last = segments.last()?.as_str();
            let from_std =
                segments.len() == 1 || matches!(segments[0].as_str(), "std" | "core" | "alloc");
            if let Some(inner) = generic(ty, "Option") {
                return Some(Kind::Maybe(Box::new(kind(inner, has_json)?)));
            }
            if let Some(inner) = generic(ty, "Vec") {
                return Some(Kind::List(Box::new(kind(inner, has_json)?)));
            }
            if !matches!(path.path.segments.last()?.arguments, PathArguments::None) {
                return None;
            }
            if last == "Value" && has_json && (segments.len() == 1 || segments[0] == "serde_json") {
                return Some(Kind::Json);
            }
            if !from_std {
                return None;
            }
            if let Some((name, real)) = C_TYPES.iter().find(|(name, _)| *name == last) {
                // The test's module doesn't have the port's imports, so the full path.
                let full = format!("std::ffi::{name}");
                return Some(if real.starts_with('f') {
                    Kind::Float(full)
                } else {
                    Kind::Int(full)
                });
            }
            if segments.len() > 1 {
                return (last == "String").then_some(Kind::Text);
            }
            match last {
                "String" => Some(Kind::Text),
                "bool" => Some(Kind::Bool),
                "f32" | "f64" => Some(Kind::Float(last.to_string())),
                _ if INTEGERS.contains(&last) => Some(Kind::Int(last.to_string())),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A recorded value as a Rust expression of a type.
fn literal(kind: &Kind, value: &Value) -> Result<String, String> {
    // Rust Anything writes what JSON can't hold as an object with one `$` key.
    let marker = value
        .as_object()
        .filter(|object| object.len() == 1)
        .and_then(|object| object.iter().next())
        .filter(|(key, _)| key.starts_with('$'));
    let unfit = |what: &str| {
        let shown = value.to_string();
        let shown: String = if shown.chars().count() > 40 {
            shown.chars().take(40).chain("..".chars()).collect()
        } else {
            shown
        };
        format!("{what} can't be written from `{shown}`")
    };
    match kind {
        Kind::Maybe(inner) => {
            if value.is_null() || marker.is_some_and(|(key, _)| key == "$undefined") {
                Ok("None".to_string())
            } else {
                Ok(format!("Some({})", literal(inner, value)?))
            }
        }
        Kind::Int(name) => {
            // Python's and Ruby's integers come as digits once they pass 64 bits, and JS's
            // BigInt always does.
            let digits = match marker {
                Some((key, Value::String(digits))) if key == "$int" || key == "$bigint" => {
                    serde_json::from_str::<Value>(digits).ok()
                }
                Some(_) => return Err(unfit("an integer")),
                None => None,
            };
            let value = digits.as_ref().unwrap_or(value);
            let number = match (value.as_i64(), value.as_u64(), value.as_f64()) {
                (Some(number), _, _) => format!("{number}i64"),
                (_, Some(number), _) => format!("{number}u64"),
                // JSON has one kind of number, so a whole one may come with a fraction.
                (_, _, Some(number))
                    if digits.is_none() && number.fract() == 0.0 && number.abs() < 9.0e15 =>
                {
                    format!("{}i64", number as i64)
                }
                _ => return Err(unfit("an integer")),
            };
            // A cast wraps, as passing the value to the original's own type does.
            Ok(format!("({number} as {name})"))
        }
        Kind::Float(name) => {
            let number = match marker {
                Some((key, Value::String(text))) if key == "$num" => match text.as_str() {
                    "NaN" => f64::NAN,
                    "Infinity" => f64::INFINITY,
                    "-Infinity" => f64::NEG_INFINITY,
                    "-0" => -0.0,
                    _ => return Err(unfit("a number")),
                },
                Some(_) => return Err(unfit("a number")),
                None => value.as_f64().ok_or_else(|| unfit("a number"))?,
            };
            Ok(if number.is_nan() {
                format!("{name}::NAN")
            } else if number.is_infinite() && number > 0.0 {
                format!("{name}::INFINITY")
            } else if number.is_infinite() {
                format!("{name}::NEG_INFINITY")
            } else if name == "f64" {
                format!("({number:?}f64)")
            } else {
                format!("({number:?}f64 as {name})")
            })
        }
        Kind::Bool => value
            .as_bool()
            .map(|flag| flag.to_string())
            .ok_or_else(|| unfit("a `bool`")),
        Kind::Text => Ok(format!(
            "String::from({})",
            quoted(value.as_str().ok_or_else(|| unfit("a `String`"))?)
        )),
        Kind::TextRef => Ok(quoted(value.as_str().ok_or_else(|| unfit("a `&str`"))?)),
        Kind::Bytes => {
            let value = bytes_of(marker).unwrap_or(value);
            let bytes: Vec<String> = match value {
                Value::String(text) => text.bytes().map(|byte| format!("{byte}u8")).collect(),
                Value::Array(items) => items
                    .iter()
                    .map(|item| {
                        item.as_u64()
                            .filter(|byte| *byte < 256)
                            .map(|byte| format!("{byte}u8"))
                            .ok_or_else(|| unfit("bytes"))
                    })
                    .collect::<Result<_, _>>()?,
                _ => return Err(unfit("bytes")),
            };
            Ok(if bytes.is_empty() {
                "&[0u8; 0][..]".to_string()
            } else {
                format!("&[{}][..]", bytes.join(", "))
            })
        }
        Kind::List(inner) | Kind::Slice(inner) => {
            let value = match &**inner {
                Kind::Int(name) if name == "u8" => bytes_of(marker).unwrap_or(value),
                _ => value,
            };
            let items: Vec<String> = match (value, &**inner) {
                // A C string, or bytes that were recorded as text.
                (Value::String(text), Kind::Int(name)) if name == "u8" => {
                    text.bytes().map(|byte| format!("{byte}u8")).collect()
                }
                (Value::Array(items), _) => items
                    .iter()
                    .map(|item| literal(inner, item))
                    .collect::<Result<_, _>>()?,
                _ => return Err(unfit("a list")),
            };
            let list = if items.is_empty() {
                "Vec::new()".to_string()
            } else {
                format!("vec![{}]", items.join(", "))
            };
            Ok(if matches!(kind, Kind::Slice(_)) {
                format!("&{list}[..]")
            } else {
                list
            })
        }
        Kind::Ref(inner) => Ok(format!("&{}", literal(inner, value)?)),
        Kind::Tuple(parts) => {
            // Python's tuples come under a marker, to tell them from its lists.
            let items = marker
                .filter(|(key, _)| *key == "$tuple")
                .map_or(value, |(_, items)| items)
                .as_array()
                .filter(|items| items.len() == parts.len())
                .ok_or_else(|| unfit("a tuple"))?;
            let items: Vec<String> = parts
                .iter()
                .zip(items)
                .map(|(part, item)| literal(part, item))
                .collect::<Result<_, _>>()?;
            Ok(format!("({},)", items.join(", ")))
        }
        // A `Value` carries Rust Anything's markers as they are written.
        Kind::Json => {
            if !whole_markers(value) {
                return Err(
                    "a marker in the value isn't whole, so only Rust Anything's bridge knows what the port gets"
                        .to_string(),
                );
            }
            Ok(format!(
                "serde_json::from_str::<serde_json::Value>({}).unwrap()",
                quoted(&value.to_string())
            ))
        }
        Kind::Unit => {
            if value.is_null() || marker.is_some_and(|(key, _)| key == "$undefined") {
                Ok("()".to_string())
            } else {
                Err(unfit("`()`"))
            }
        }
    }
}

/// The keys that Rust Anything marks a value with that JSON can't hold.
const MARKERS: &[&str] = &[
    "$undefined",
    "$num",
    "$bigint",
    "$int",
    "$utf16",
    "$date",
    "$map",
    "$set",
    "$bytes",
    "$buffer",
    "$typed",
    "$object",
    "$path",
    "$tuple",
    "$function",
    "$symbol",
    "$cycle",
    "$regexp",
    "$error",
];

/// Whether each marker in a JSON value is one: an object with that key alone, and for a
/// number or `undefined` the words that stand for it. A recording also has objects that
/// only look like markers, from inputs that were made up to test the original, and what
/// the port is handed for those is the bridge's own business.
fn whole_markers(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().all(whole_markers),
        Value::Object(object) => {
            let marked = object.keys().any(|key| MARKERS.contains(&key.as_str()));
            if marked {
                if object.len() != 1 {
                    return false;
                }
                let whole = match object.iter().next() {
                    Some((key, Value::String(word))) if key == "$num" => {
                        matches!(word.as_str(), "NaN" | "Infinity" | "-Infinity" | "-0")
                    }
                    Some((key, inner)) if key == "$num" || key == "$undefined" => {
                        key == "$undefined" && inner == &Value::Bool(true)
                    }
                    _ => true,
                };
                if !whole {
                    return false;
                }
            }
            object.values().all(whole_markers)
        }
        _ => true,
    }
}

/// The list in a marker for bytes, as a `Uint8Array` or a `Buffer` is recorded.
fn bytes_of<'a>(marker: Option<(&String, &'a Value)>) -> Option<&'a Value> {
    marker
        .filter(|(key, _)| matches!(key.as_str(), "$bytes" | "$buffer"))
        .map(|(_, list)| list)
}

/// A Rust string literal.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' || c == '\u{feff}' => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A name as Rust Anything has a port's function spell it: `fuzzyScore` and `ParseURL`
/// become `fuzzy_score` and `parse_url`.
fn snake_case(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (index, &letter) in letters.iter().enumerate() {
        if letter.is_uppercase() && index > 0 {
            let before = letters[index - 1];
            let after = letters.get(index + 1);
            let starts_word = before.is_lowercase()
                || before.is_ascii_digit()
                || (before.is_uppercase() && after.is_some_and(|after| after.is_lowercase()));
            if starts_word && !out.ends_with('_') {
                out.push('_');
            }
        }
        if letter == '-' || letter == '.' || letter == '$' {
            out.push('_');
        } else {
            out.extend(letter.to_lowercase());
        }
    }
    out
}

/// The comparison that the tests use: equal, but for floats, where NaN is the same as NaN
/// and 0.0 isn't the same as -0.0, as in the recording.
#[derive(Default)]
struct Same {
    /// Each plain type that is compared, under the type that it is on x86-64 Linux, so
    /// that `c_int` and `i32` get one impl between them.
    plain: BTreeMap<String, String>,
    floats: BTreeMap<String, String>,
    lists: bool,
    options: bool,
    tuples: Vec<usize>,
    /// Whether JSON values are compared.
    json: bool,
    /// Whether the original's language has one kind of number, so that its JSON can't tell
    /// 2 from 2.0.
    one_number: bool,
}

impl Same {
    fn add(&mut self, kind: &Kind) {
        let real = |name: &str| {
            let short = name.rsplit("::").next().unwrap_or(name);
            C_TYPES
                .iter()
                .find(|(alias, _)| *alias == short)
                .map_or(short, |(_, real)| real)
                .to_string()
        };
        match kind {
            Kind::Int(name) => {
                self.plain.entry(real(name)).or_insert(name.clone());
            }
            Kind::Float(name) => {
                self.floats.entry(real(name)).or_insert(name.clone());
            }
            Kind::Bool => {
                self.plain.insert("bool".to_string(), "bool".to_string());
            }
            Kind::Text => {
                self.plain
                    .insert("String".to_string(), "String".to_string());
            }
            Kind::Json => self.json = true,
            Kind::Unit => {
                self.plain.insert("()".to_string(), "()".to_string());
            }
            Kind::List(inner) => {
                self.lists = true;
                self.add(inner);
            }
            Kind::Maybe(inner) => {
                self.options = true;
                self.add(inner);
            }
            Kind::Tuple(parts) => {
                if !self.tuples.contains(&parts.len()) {
                    self.tuples.push(parts.len());
                }
                for part in parts {
                    self.add(part);
                }
            }
            Kind::TextRef | Kind::Bytes | Kind::Slice(_) | Kind::Ref(_) => {}
        }
    }

    fn text(&self) -> String {
        let mut out =
            String::from("\ntrait Same {\n    fn same(&self, other: &Self) -> bool;\n}\n");
        for name in self.plain.values() {
            let _ = write!(
                out,
                "\nimpl Same for {name} {{\n    fn same(&self, other: &Self) -> bool {{\n        self == other\n    }}\n}}\n"
            );
        }
        for name in self.floats.values() {
            let _ = write!(
                out,
                "\nimpl Same for {name} {{\n    fn same(&self, other: &Self) -> bool {{\n        (self.is_nan() && other.is_nan()) || self.to_bits() == other.to_bits()\n    }}\n}}\n"
            );
        }
        if self.json {
            // An object's keys are compared in any order, as the original's objects are.
            let numbers = if self.one_number {
                "            // The original's language has one kind of number, so 2 and 2.0 are one result.\n            (serde_json::Value::Number(a), serde_json::Value::Number(b)) => {\n                a == b || ((a.is_f64() || b.is_f64()) && a.as_f64() == b.as_f64())\n            }\n"
            } else {
                ""
            };
            let _ = write!(
                out,
                "\nimpl Same for serde_json::Value {{\n    fn same(&self, other: &Self) -> bool {{\n        match (self, other) {{\n{numbers}            (serde_json::Value::Array(a), serde_json::Value::Array(b)) => {{\n                if a.len() != b.len() {{\n                    return false;\n                }}\n                let mut at = 0;\n                while at < a.len() {{\n                    if !a[at].same(&b[at]) {{\n                        return false;\n                    }}\n                    at += 1;\n                }}\n                true\n            }}\n            (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {{\n                if a.len() != b.len() {{\n                    return false;\n                }}\n                for (key, value) in a.iter() {{\n                    match b.get(key.as_str()) {{\n                        Some(found) if value.same(found) => {{}}\n                        _ => return false,\n                    }}\n                }}\n                true\n            }}\n            _ => self == other,\n        }}\n    }}\n}}\n"
            );
        }
        if self.lists {
            out.push_str(
                "\nimpl<T: Same> Same for Vec<T> {\n    fn same(&self, other: &Self) -> bool {\n        if self.len() != other.len() {\n            return false;\n        }\n        let mut at = 0;\n        while at < self.len() {\n            if !self[at].same(&other[at]) {\n                return false;\n            }\n            at += 1;\n        }\n        true\n    }\n}\n",
            );
        }
        if self.options {
            out.push_str(
                "\nimpl<T: Same> Same for Option<T> {\n    fn same(&self, other: &Self) -> bool {\n        match (self, other) {\n            (Some(a), Some(b)) => a.same(b),\n            (None, None) => true,\n            _ => false,\n        }\n    }\n}\n",
            );
        }
        for &size in &self.tuples {
            let letters: Vec<String> = (0..size).map(|index| format!("T{index}")).collect();
            let bounds: Vec<String> = letters
                .iter()
                .map(|letter| format!("{letter}: Same"))
                .collect();
            let parts: Vec<String> = (0..size)
                .map(|index| format!("self.{index}.same(&other.{index})"))
                .collect();
            let _ = write!(
                out,
                "\nimpl<{}> Same for ({},) {{\n    fn same(&self, other: &Self) -> bool {{\n        {}\n    }}\n}}\n",
                bounds.join(", "),
                letters.join(", "),
                parts.join(" && "),
            );
        }
        let recording = port::RECORDING_FILE;
        let _ = write!(
            out,
            "\n#[allow(dead_code)]\nfn check<T: Same>(got: T, want: T, line: u32) {{\n    assert!(\n        got.same(&want),\n        \"the port differs from the recording at {recording} line {{}}\",\n        line\n    );\n}}\n\n#[allow(dead_code)]\nfn check_ok<T: Same, E>(got: Result<T, E>, want: T, line: u32) {{\n    match got {{\n        Ok(got) => check(got, want, line),\n        Err(_) => panic!(\n            \"the port fails where the original didn't, at {recording} line {{}}\",\n            line\n        ),\n    }}\n}}\n\n#[allow(dead_code)]\nfn check_err<T, E>(got: Result<T, E>, line: u32) {{\n    assert!(\n        got.is_err(),\n        \"the port gives a result where the original failed, at {recording} line {{}}\",\n        line\n    );\n}}\n"
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(text: &str) -> Option<Kind> {
        kind(&syn::parse_str::<Type>(text).unwrap(), true)
    }

    fn value(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn names_follow_rust_anything() {
        assert_eq!(snake_case("fuzzyScore"), "fuzzy_score");
        assert_eq!(snake_case("ParseURL"), "parse_url");
        assert_eq!(snake_case("parseURLFast"), "parse_url_fast");
        assert_eq!(snake_case("mean3"), "mean3");
        assert_eq!(snake_case("word_counts"), "word_counts");
        assert_eq!(snake_case("Slugify"), "slugify");
    }

    #[test]
    fn types_that_a_literal_can_have() {
        let int = |name: &str| Kind::Int(name.to_string());
        assert_eq!(kind_of("c_int"), Some(int("std::ffi::c_int")));
        assert_eq!(
            kind_of("std::ffi::c_double"),
            Some(Kind::Float("std::ffi::c_double".into()))
        );
        assert_eq!(
            kind_of("Option<&[u8]>"),
            Some(Kind::Maybe(Box::new(Kind::Bytes)))
        );
        assert_eq!(
            kind_of("Vec<Vec<i64>>"),
            Some(Kind::List(Box::new(Kind::List(Box::new(int("i64"))))))
        );
        assert_eq!(kind_of("&str"), Some(Kind::TextRef));
        assert_eq!(kind_of("serde_json::Value"), Some(Kind::Json));
        assert_eq!(kind_of("crate::js::RegExp"), None);
        assert_eq!(kind_of("HashMap<String, i64>"), None);
        assert_eq!(kind_of("&mut String"), None);
    }

    #[test]
    fn values_become_literals() {
        let int = Kind::Int("std::ffi::c_int".into());
        let written = |kind: &Kind, text: &str| literal(kind, &value(text)).unwrap();
        assert_eq!(
            written(&int, "9223372036854775807"),
            "(9223372036854775807i64 as std::ffi::c_int)"
        );
        assert_eq!(
            written(&int, "18446744073709551615"),
            "(18446744073709551615u64 as std::ffi::c_int)"
        );
        assert_eq!(written(&int, "3.0"), "(3i64 as std::ffi::c_int)");
        // A float is the one that the recording's digits are nearest to, however small.
        let float = Kind::Float("f64".into());
        assert_eq!(written(&float, "2.5e-308"), "(2.5e-308f64)");
        assert_eq!(
            written(&float, "-4.1726790544706925e-305"),
            "(-4.1726790544706925e-305f64)"
        );
        assert!(literal(&int, &value("3.5")).is_err());
        let float = Kind::Float("f64".into());
        assert_eq!(written(&float, "1"), "(1.0f64)");
        assert_eq!(written(&float, "1e21"), "(1e21f64)");
        assert_eq!(written(&float, r#"{"$num": "NaN"}"#), "f64::NAN");
        assert_eq!(written(&float, r#"{"$num": "-0"}"#), "(-0.0f64)");
        assert_eq!(
            written(&Kind::Text, r#""a\"b\u0001é""#),
            "String::from(\"a\\\"b\\u{1}é\")"
        );
        let bytes = Kind::Maybe(Box::new(Kind::Bytes));
        assert_eq!(written(&bytes, r#""Hi""#), "Some(&[72u8, 105u8][..])");
        assert_eq!(written(&bytes, "null"), "None");
        let pair = Kind::Tuple(vec![Kind::Bool, Kind::Float("f64".into())]);
        assert_eq!(
            written(&pair, r#"{"$tuple": [true, 2]}"#),
            "(true, (2.0f64),)"
        );
        let list = Kind::List(Box::new(Kind::Bool));
        assert_eq!(written(&list, "[true, false]"), "vec![true, false]");
        assert_eq!(written(&list, "[]"), "Vec::new()");
        assert_eq!(
            written(&Kind::Json, r#"{"a": {"$num": "NaN"}}"#),
            "serde_json::from_str::<serde_json::Value>(\"{\\\"a\\\":{\\\"$num\\\":\\\"NaN\\\"}}\").unwrap()"
        );
        assert_eq!(
            written(&Kind::Bytes, r#"{"$bytes": [1, 255]}"#),
            "&[1u8, 255u8][..]"
        );
        let wide = Kind::Int("i64".into());
        assert_eq!(
            written(&wide, r#"{"$int": "-9223372036854775808"}"#),
            "(-9223372036854775808i64 as i64)"
        );
        assert!(literal(&wide, &value(r#"{"$int": "99999999999999999999999"}"#)).is_err());
    }
}
