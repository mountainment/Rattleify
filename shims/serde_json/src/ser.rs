//! Writing JSON text, and the conversion that `json!`, `to_value` and `to_string`
//! put every value through.

use crate::error::Result;
use crate::map::Map;
use crate::number::Number;
use crate::value::Value;
use std::borrow::Cow;

/// A type that can become a [`Value`].
///
/// This stands in for serde's `Serialize`, which the real crate uses here. It has
/// impls for the JSON types themselves, text, numbers, `bool`, `()`, `Option`,
/// `Vec`, slices and references to any of them.
pub trait ToJson {
    /// The JSON value of this.
    fn to_json(&self) -> Value;
}

/// Converts to a [`Value`]. It never fails here, and returns a `Result` only
/// because the real one does.
pub fn to_value<T: ToJson>(value: T) -> Result<Value> {
    Ok(value.to_json())
}

/// Writes compact JSON, with no spaces. It never fails here.
///
/// It takes its argument by value, where the real one takes `&T`. Pass a
/// reference, as for the real one, and the two mean the same.
pub fn to_string<T: ToJson>(value: T) -> Result<String> {
    let json = value.to_json();
    let mut out = String::new();
    write_value(&mut out, &json, false);
    Ok(out)
}

/// Writes JSON over several lines, indented by two spaces. It never fails here.
pub fn to_string_pretty<T: ToJson>(value: T) -> Result<String> {
    let json = value.to_json();
    let mut out = String::new();
    write_value(&mut out, &json, true);
    Ok(out)
}

// The impl for `&T` below goes through this function, so that it plainly calls the
// impl of `T` and not itself.
fn json_of<T: ToJson>(value: &T) -> Value {
    value.to_json()
}

impl ToJson for Value {
    fn to_json(&self) -> Value {
        self.clone()
    }
}

impl ToJson for Map<String, Value> {
    fn to_json(&self) -> Value {
        Value::Object(self.clone())
    }
}

impl ToJson for Number {
    fn to_json(&self) -> Value {
        Value::Number(self.clone())
    }
}

impl ToJson for String {
    fn to_json(&self) -> Value {
        Value::String(self.clone())
    }
}

impl ToJson for &str {
    fn to_json(&self) -> Value {
        Value::String((*self).to_string())
    }
}

impl<'a> ToJson for Cow<'a, str> {
    fn to_json(&self) -> Value {
        match self {
            Cow::Borrowed(text) => Value::String((*text).to_string()),
            Cow::Owned(text) => Value::String(text.clone()),
        }
    }
}

impl ToJson for char {
    fn to_json(&self) -> Value {
        let mut text = String::new();
        text.push(*self);
        Value::String(text)
    }
}

impl ToJson for bool {
    fn to_json(&self) -> Value {
        Value::Bool(*self)
    }
}

impl ToJson for () {
    fn to_json(&self) -> Value {
        Value::Null
    }
}

// A float that is an infinity or a NaN becomes `null`, as `Value::from` makes it.
macro_rules! number_to_json {
    ($($ty:ident)*) => {$(
        impl ToJson for $ty {
            fn to_json(&self) -> Value {
                Value::from(*self)
            }
        }
    )*};
}

number_to_json! { i8 i16 i32 i64 isize u8 u16 u32 u64 usize f32 f64 }

impl<T: ToJson> ToJson for Option<T> {
    fn to_json(&self) -> Value {
        match self {
            Some(value) => json_of(value),
            None => Value::Null,
        }
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn to_json(&self) -> Value {
        let mut items = Vec::with_capacity(self.len());
        for item in self {
            items.push(json_of(item));
        }
        Value::Array(items)
    }
}

impl<T: ToJson> ToJson for &[T] {
    fn to_json(&self) -> Value {
        let mut items = Vec::with_capacity(self.len());
        for item in self.iter() {
            items.push(json_of(item));
        }
        Value::Array(items)
    }
}

impl<T: ToJson> ToJson for &T {
    fn to_json(&self) -> Value {
        json_of::<T>(*self)
    }
}

impl<T: ToJson> ToJson for &mut T {
    fn to_json(&self) -> Value {
        json_of::<T>(&**self)
    }
}

/// An array or an object that is being written, and which of its items is next.
struct Open<'a> {
    value: &'a Value,
    next: usize,
}

/// Appends the JSON text of `root`.
///
/// It keeps its own stack of the arrays and objects that it is inside, and doesn't
/// call itself, so a deep value can't run the program's stack out.
pub(crate) fn write_value(out: &mut String, root: &Value, pretty: bool) {
    let mut stack: Vec<Open<'_>> = Vec::new();
    write_start(out, root, &mut stack);
    loop {
        let depth = stack.len();
        let (container, index) = match stack.last_mut() {
            Some(open) => {
                let index = open.next;
                open.next = index + 1;
                (open.value, index)
            }
            None => return,
        };
        match container {
            Value::Array(items) => match items.get(index) {
                Some(item) => {
                    write_separator(out, index, depth, pretty);
                    write_start(out, item, &mut stack);
                }
                None => {
                    stack.pop();
                    write_end(out, ']', depth, pretty);
                }
            },
            Value::Object(map) => match map.entry_at(index) {
                Some(entry) => {
                    write_separator(out, index, depth, pretty);
                    write_string(out, entry.0);
                    out.push(':');
                    if pretty {
                        out.push(' ');
                    }
                    write_start(out, entry.1, &mut stack);
                }
                None => {
                    stack.pop();
                    write_end(out, '}', depth, pretty);
                }
            },
            // Only arrays and objects that have items are put on the stack.
            _ => return,
        }
    }
}

/// Writes a value that has no items whole, and the opening bracket of any other,
/// which then goes on the stack.
fn write_start<'a>(out: &mut String, value: &'a Value, stack: &mut Vec<Open<'a>>) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => out.push_str(&number.text()),
        Value::String(text) => write_string(out, text),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
            } else {
                out.push('[');
                stack.push(Open { value, next: 0 });
            }
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
            } else {
                out.push('{');
                stack.push(Open { value, next: 0 });
            }
        }
    }
}

/// What comes before the item at `index` of a container at `depth`.
fn write_separator(out: &mut String, index: usize, depth: usize, pretty: bool) {
    if index > 0 {
        out.push(',');
    }
    if pretty {
        write_line_start(out, depth);
    }
}

/// The closing bracket of a container at `depth`, which had items.
fn write_end(out: &mut String, bracket: char, depth: usize, pretty: bool) {
    if pretty {
        write_line_start(out, depth.saturating_sub(1));
    }
    out.push(bracket);
}

fn write_line_start(out: &mut String, depth: usize) {
    out.push('\n');
    let mut level = 0;
    while level < depth {
        out.push_str("  ");
        level += 1;
    }
}

/// Appends a JSON string. Copied from the real crate: only `"`, `\` and the
/// characters below U+0020 are escaped, the latter as `\b`, `\t`, `\n`, `\f`,
/// `\r` or else `\u00` and two lower-case hex digits.
pub(crate) fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            _ => {
                let code = character as u32;
                if code < 0x20 {
                    out.push_str("\\u00");
                    out.push(hex_digit(code / 16));
                    out.push(hex_digit(code % 16));
                } else {
                    out.push(character);
                }
            }
        }
    }
    out.push('"');
}

/// The lower-case hex digit of a number below 16.
fn hex_digit(value: u32) -> char {
    match value {
        0 => '0',
        1 => '1',
        2 => '2',
        3 => '3',
        4 => '4',
        5 => '5',
        6 => '6',
        7 => '7',
        8 => '8',
        9 => '9',
        10 => 'a',
        11 => 'b',
        12 => 'c',
        13 => 'd',
        14 => 'e',
        _ => 'f',
    }
}
