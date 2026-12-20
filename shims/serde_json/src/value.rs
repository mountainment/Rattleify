//! Any JSON value, and how to read it, index it, compare it and build it.

use crate::error::Error;
use std::borrow::Cow;
use std::fmt;

pub use crate::de::from_value;
pub use crate::map::Map;
pub use crate::number::Number;
pub use crate::ser::to_value;

/// Any JSON value.
#[derive(Clone, PartialEq, Eq)]
pub enum Value {
    /// `null`
    Null,
    /// `true` or `false`
    Bool(bool),
    /// A number: see [`Number`].
    Number(Number),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Value>),
    /// An object.
    Object(Map<String, Value>),
}

/// What indexing a missing key or index refers to.
static NULL: Value = Value::Null;

// Copied from the real crate, so that a failed `assert_eq!` reads the same:
// `Object {"a": Array [Number(1), String("x"), Null, Bool(true)]}`.
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => f.write_str("Null"),
            Value::Bool(boolean) => write!(f, "Bool({})", boolean),
            Value::Number(number) => fmt::Debug::fmt(number, f),
            Value::String(string) => write!(f, "String({:?})", string),
            Value::Array(items) => {
                f.write_str("Array ")?;
                fmt::Debug::fmt(items, f)
            }
            Value::Object(map) => {
                f.write_str("Object ")?;
                fmt::Debug::fmt(map, f)
            }
        }
    }
}

/// `{}` writes compact JSON, and `{:#}` writes it over several lines, indented by
/// two spaces.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        crate::ser::write_value(&mut out, self, f.alternate());
        f.write_str(&out)
    }
}

// Written out, and not derived, so that the enum needs no `#[default]` mark.
#[allow(clippy::derivable_impls)]
impl Default for Value {
    fn default() -> Value {
        Value::Null
    }
}

impl std::str::FromStr for Value {
    type Err = Error;

    fn from_str(text: &str) -> Result<Value, Error> {
        crate::de::from_str(text)
    }
}

impl Value {
    /// The value at a key of an object or at an index of an array.
    ///
    /// `None` if this is neither, or has no such key or index.
    pub fn get<I: Index>(&self, index: I) -> Option<&Value> {
        index.index_into(self)
    }

    /// As [`Value::get`], to change the value.
    pub fn get_mut<I: Index>(&mut self, index: I) -> Option<&mut Value> {
        index.index_into_mut(self)
    }

    /// Whether this is an object.
    pub fn is_object(&self) -> bool {
        self.as_object().is_some()
    }

    /// The object, if this is one.
    pub fn as_object(&self) -> Option<&Map<String, Value>> {
        match self {
            Value::Object(map) => Some(map),
            _ => None,
        }
    }

    /// The object, to change, if this is one.
    pub fn as_object_mut(&mut self) -> Option<&mut Map<String, Value>> {
        match self {
            Value::Object(map) => Some(map),
            _ => None,
        }
    }

    /// Whether this is an array.
    pub fn is_array(&self) -> bool {
        self.as_array().is_some()
    }

    /// The array, if this is one.
    pub fn as_array(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    /// The array, to change, if this is one.
    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Value>> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    /// Whether this is a string.
    pub fn is_string(&self) -> bool {
        self.as_str().is_some()
    }

    /// The text, if this is a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text.as_str()),
            _ => None,
        }
    }

    /// Whether this is a number.
    pub fn is_number(&self) -> bool {
        self.as_number().is_some()
    }

    /// The number, if this is one.
    pub fn as_number(&self) -> Option<&Number> {
        match self {
            Value::Number(number) => Some(number),
            _ => None,
        }
    }

    /// Whether this is an integer between `i64::MIN` and `i64::MAX`.
    pub fn is_i64(&self) -> bool {
        match self {
            Value::Number(number) => number.is_i64(),
            _ => false,
        }
    }

    /// Whether this is an integer between zero and `u64::MAX`.
    pub fn is_u64(&self) -> bool {
        match self {
            Value::Number(number) => number.is_u64(),
            _ => false,
        }
    }

    /// Whether this is a float. An integer is not.
    pub fn is_f64(&self) -> bool {
        match self {
            Value::Number(number) => number.is_f64(),
            _ => false,
        }
    }

    /// The integer, if this is one that fits.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Number(number) => number.as_i64(),
            _ => None,
        }
    }

    /// The integer, if this is one that is not negative.
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::Number(number) => number.as_u64(),
            _ => None,
        }
    }

    /// The number as a float, if this is a number of either kind.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(number) => number.as_f64(),
            _ => None,
        }
    }

    /// Whether this is `true` or `false`.
    pub fn is_boolean(&self) -> bool {
        self.as_bool().is_some()
    }

    /// The boolean, if this is one.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(boolean) => Some(*boolean),
            _ => None,
        }
    }

    /// Whether this is `null`.
    pub fn is_null(&self) -> bool {
        self.as_null().is_some()
    }

    /// `Some(())` if this is `null`.
    pub fn as_null(&self) -> Option<()> {
        match self {
            Value::Null => Some(()),
            _ => None,
        }
    }

    /// Takes the value, and leaves `null` in its place.
    pub fn take(&mut self) -> Value {
        std::mem::replace(self, Value::Null)
    }
}

/// What a value is, for a panic's message.
fn kind_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn member<'v>(value: &'v Value, key: &str) -> Option<&'v Value> {
    match value {
        Value::Object(map) => map.get(key),
        _ => None,
    }
}

fn member_mut<'v>(value: &'v mut Value, key: &str) -> Option<&'v mut Value> {
    match value {
        Value::Object(map) => map.get_mut(key),
        _ => None,
    }
}

// Copied from the real crate: writing to a key turns `null` into an object, adds the
// key if it is missing, and panics on any other kind of value.
fn member_or_insert<'v>(value: &'v mut Value, key: &str) -> &'v mut Value {
    if value.is_null() {
        *value = Value::Object(Map::new());
    }
    let kind = kind_name(value);
    match value {
        Value::Object(map) => map.entry(key.to_string()).or_insert(Value::Null),
        _ => panic!("cannot access key {:?} in JSON {}", key, kind),
    }
}

fn element(value: &Value, index: usize) -> Option<&Value> {
    match value {
        Value::Array(items) => items.get(index),
        _ => None,
    }
}

fn element_mut(value: &mut Value, index: usize) -> Option<&mut Value> {
    match value {
        Value::Array(items) => items.get_mut(index),
        _ => None,
    }
}

// Copied from the real crate: writing to an index never grows the array.
fn element_or_panic(value: &mut Value, index: usize) -> &mut Value {
    let kind = kind_name(value);
    match value {
        Value::Array(items) => {
            let len = items.len();
            match items.get_mut(index) {
                Some(item) => item,
                None => panic!(
                    "cannot access index {} of JSON array of length {}",
                    index, len
                ),
            }
        }
        _ => panic!("cannot access index {} of JSON {}", index, kind),
    }
}

/// What can index a [`Value`]: a `usize` for an array, and a `&str` or a `String`
/// for an object, or a reference to one of them.
pub trait Index {
    /// The value there, if this is the right kind of value and has it.
    #[doc(hidden)]
    fn index_into<'v>(&self, value: &'v Value) -> Option<&'v Value>;

    /// As `index_into`, to change the value.
    #[doc(hidden)]
    fn index_into_mut<'v>(&self, value: &'v mut Value) -> Option<&'v mut Value>;

    /// The value there, to write to: see `IndexMut` below.
    #[doc(hidden)]
    fn index_or_insert<'v>(&self, value: &'v mut Value) -> &'v mut Value;
}

impl Index for usize {
    fn index_into<'v>(&self, value: &'v Value) -> Option<&'v Value> {
        element(value, *self)
    }

    fn index_into_mut<'v>(&self, value: &'v mut Value) -> Option<&'v mut Value> {
        element_mut(value, *self)
    }

    fn index_or_insert<'v>(&self, value: &'v mut Value) -> &'v mut Value {
        element_or_panic(value, *self)
    }
}

impl Index for &str {
    fn index_into<'v>(&self, value: &'v Value) -> Option<&'v Value> {
        member(value, self)
    }

    fn index_into_mut<'v>(&self, value: &'v mut Value) -> Option<&'v mut Value> {
        member_mut(value, self)
    }

    fn index_or_insert<'v>(&self, value: &'v mut Value) -> &'v mut Value {
        member_or_insert(value, self)
    }
}

impl Index for String {
    fn index_into<'v>(&self, value: &'v Value) -> Option<&'v Value> {
        member(value, self.as_str())
    }

    fn index_into_mut<'v>(&self, value: &'v mut Value) -> Option<&'v mut Value> {
        member_mut(value, self.as_str())
    }

    fn index_or_insert<'v>(&self, value: &'v mut Value) -> &'v mut Value {
        member_or_insert(value, self.as_str())
    }
}

/// A reference to an index is one too: `&String`, `&usize`, `&&str`.
impl<T: Index> Index for &T {
    fn index_into<'v>(&self, value: &'v Value) -> Option<&'v Value> {
        T::index_into(*self, value)
    }

    fn index_into_mut<'v>(&self, value: &'v mut Value) -> Option<&'v mut Value> {
        T::index_into_mut(*self, value)
    }

    fn index_or_insert<'v>(&self, value: &'v mut Value) -> &'v mut Value {
        T::index_or_insert(*self, value)
    }
}

// Copied from the real crate: reading a missing key or index, or indexing a value
// of the wrong kind, gives `null` and doesn't panic.
impl<I> std::ops::Index<I> for Value
where
    I: Index,
{
    type Output = Value;

    fn index(&self, index: I) -> &Value {
        match index.index_into(self) {
            Some(value) => value,
            None => &NULL,
        }
    }
}

impl<I> std::ops::IndexMut<I> for Value
where
    I: Index,
{
    fn index_mut(&mut self, index: I) -> &mut Value {
        index.index_or_insert(self)
    }
}

macro_rules! value_from_integer {
    ($($ty:ident)*) => {$(
        impl From<$ty> for Value {
            fn from(n: $ty) -> Value {
                Value::Number(Number::from(n))
            }
        }
    )*};
}

value_from_integer! { i8 i16 i32 i64 isize u8 u16 u32 u64 usize }

/// An infinity or a NaN becomes `null`.
impl From<f32> for Value {
    fn from(f: f32) -> Value {
        match Number::from_f32(f) {
            Some(number) => Value::Number(number),
            None => Value::Null,
        }
    }
}

/// An infinity or a NaN becomes `null`.
impl From<f64> for Value {
    fn from(f: f64) -> Value {
        match Number::from_f64(f) {
            Some(number) => Value::Number(number),
            None => Value::Null,
        }
    }
}

impl From<bool> for Value {
    fn from(boolean: bool) -> Value {
        Value::Bool(boolean)
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::String(text)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::String(text.to_string())
    }
}

impl<'a> From<Cow<'a, str>> for Value {
    fn from(text: Cow<'a, str>) -> Value {
        match text {
            Cow::Borrowed(text) => Value::String(text.to_string()),
            Cow::Owned(text) => Value::String(text),
        }
    }
}

impl From<Number> for Value {
    fn from(number: Number) -> Value {
        Value::Number(number)
    }
}

impl From<Map<String, Value>> for Value {
    fn from(map: Map<String, Value>) -> Value {
        Value::Object(map)
    }
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(list: Vec<T>) -> Value {
        let mut items = Vec::with_capacity(list.len());
        for item in list {
            items.push(item.into());
        }
        Value::Array(items)
    }
}

impl<T: Clone + Into<Value>> From<&[T]> for Value {
    fn from(list: &[T]) -> Value {
        let mut items = Vec::with_capacity(list.len());
        for item in list {
            items.push(item.clone().into());
        }
        Value::Array(items)
    }
}

impl From<()> for Value {
    fn from(_unit: ()) -> Value {
        Value::Null
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(option: Option<T>) -> Value {
        match option {
            Some(value) => value.into(),
            None => Value::Null,
        }
    }
}

/// Collects values into an array.
impl<T: Into<Value>> FromIterator<T> for Value {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Value {
        let mut items = Vec::new();
        for item in iter {
            items.push(item.into());
        }
        Value::Array(items)
    }
}

// Copied from the real crate: a value equals a plain integer if it holds that
// integer, so `json!(1) == 1` but `json!(1.0) != 1`. Against a float, an integer
// counts as its float, so `json!(1) == 1.0`.
fn eq_integer<N: Into<Number>>(value: &Value, other: N) -> bool {
    match value {
        Value::Number(number) => *number == other.into(),
        _ => false,
    }
}

fn eq_f32(value: &Value, other: f32) -> bool {
    match value {
        Value::Number(number) => number.as_f32() == Some(other),
        _ => false,
    }
}

fn eq_f64(value: &Value, other: f64) -> bool {
    value.as_f64() == Some(other)
}

fn eq_bool(value: &Value, other: bool) -> bool {
    value.as_bool() == Some(other)
}

fn eq_str(value: &Value, other: &str) -> bool {
    value.as_str() == Some(other)
}

impl PartialEq<&str> for Value {
    fn eq(&self, other: &&str) -> bool {
        eq_str(self, other)
    }
}

impl PartialEq<Value> for &str {
    fn eq(&self, other: &Value) -> bool {
        eq_str(other, self)
    }
}

impl PartialEq<String> for Value {
    fn eq(&self, other: &String) -> bool {
        eq_str(self, other.as_str())
    }
}

impl PartialEq<Value> for String {
    fn eq(&self, other: &Value) -> bool {
        eq_str(other, self.as_str())
    }
}

macro_rules! value_eq {
    ($($check:ident [$($ty:ident)*])*) => {$($(
        impl PartialEq<$ty> for Value {
            fn eq(&self, other: &$ty) -> bool {
                $check(self, *other)
            }
        }

        impl PartialEq<Value> for $ty {
            fn eq(&self, other: &Value) -> bool {
                $check(other, *self)
            }
        }

        impl<'a> PartialEq<$ty> for &'a Value {
            fn eq(&self, other: &$ty) -> bool {
                $check(&**self, *other)
            }
        }

        impl<'a> PartialEq<$ty> for &'a mut Value {
            fn eq(&self, other: &$ty) -> bool {
                $check(&**self, *other)
            }
        }
    )*)*};
}

value_eq! {
    eq_integer [i8 i16 i32 i64 isize u8 u16 u32 u64 usize]
    eq_f32 [f32]
    eq_f64 [f64]
    eq_bool [bool]
}
