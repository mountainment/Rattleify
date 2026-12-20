//! A small stand-in for the crate `serde_json`, written for Rattle.
//!
//! Rattle has no package manager and no procedural macros, so it can't build the
//! real `serde_json`. This crate has the part of its API that works on JSON values
//! and text: [`Value`], [`Map`], [`Number`], [`json!`], [`from_str`], [`to_string`]
//! and [`to_string_pretty`]. Build it under the name `serde_json`, and a source that
//! uses only that part compiles against either crate and behaves the same.
//!
//! It has no serde. In place of `Serialize` and `Deserialize` it has two small
//! traits of its own, [`ToJson`] and [`FromJson`], with impls for the JSON types,
//! text, numbers, `bool`, `()`, `Option` and `Vec`. A type of your own that derives
//! serde's traits has no place here.
//!
//! The feature `preserve_order` means what it means in the real crate: with it an
//! object keeps its keys in the order in which they were added, and without it they
//! are sorted. Reading numbers is as the real crate's `float_roundtrip` does it.
//!
//! The `README.md` beside this crate lists what is covered and what differs.

#![forbid(unsafe_code)]

mod de;
pub mod error;
pub mod map;
mod number;
mod ser;
pub mod value;

pub use crate::de::{FromJson, from_str, from_value};
pub use crate::error::{Error, Result};
pub use crate::map::Map;
pub use crate::number::Number;
pub use crate::ser::{ToJson, to_string, to_string_pretty, to_value};
pub use crate::value::Value;

/// Builds a [`Value`] from JSON written in the source.
///
/// ```
/// # use serde_json::json;
/// let name = "Ada";
/// let value = json!({
///     "name": name,
///     "tags": ["a", "b"],
///     "age": 36,
///     "address": null
/// });
/// assert_eq!(value["tags"][1], "b");
/// ```
///
/// A value or a key may be any expression. A value's type has to have [`ToJson`],
/// and the macro only borrows it. A key's type has to convert to a `String`. A key
/// that is more than one token and has a `:` or a `,` in it goes in parentheses.
#[macro_export]
macro_rules! json {
    ($($json:tt)+) => {
        $crate::json_internal!($($json)+)
    };
}

// The rules follow the real crate's, which read the tokens one by one. They differ
// in what they write: each call writes one expression and no statement, where the
// real crate's writes a `let` and a row of `insert` calls for an object. And an
// entry takes two calls here and three there, so a literal that is not too long
// for the real macro is not too long for this one.
//
// `json_internal!(@array [done,] rest)` reads the items of an array.
// `json_internal!(@object (done) (key so far) (rest) (rest))` reads the entries of
// an object, where `done` is the expression of the object so far. The rest is
// there twice so that one copy can be matched and the other reported in an error.
#[macro_export]
#[doc(hidden)]
macro_rules! json_internal {
    // Every item is read, and the last had a comma after it.
    (@array [$($elems:expr,)*]) => {
        vec![$($elems,)*]
    };

    // Every item is read, and the last had no comma after it.
    (@array [$($elems:expr),*]) => {
        vec![$($elems),*]
    };

    // The next item is `null`.
    (@array [$($elems:expr,)*] null $($rest:tt)*) => {
        $crate::json_internal!(@array [$($elems,)* $crate::json_internal!(null)] $($rest)*)
    };

    // The next item is `true`.
    (@array [$($elems:expr,)*] true $($rest:tt)*) => {
        $crate::json_internal!(@array [$($elems,)* $crate::json_internal!(true)] $($rest)*)
    };

    // The next item is `false`.
    (@array [$($elems:expr,)*] false $($rest:tt)*) => {
        $crate::json_internal!(@array [$($elems,)* $crate::json_internal!(false)] $($rest)*)
    };

    // The next item is an array.
    (@array [$($elems:expr,)*] [$($array:tt)*] $($rest:tt)*) => {
        $crate::json_internal!(@array [$($elems,)* $crate::json_internal!([$($array)*])] $($rest)*)
    };

    // The next item is an object.
    (@array [$($elems:expr,)*] {$($map:tt)*} $($rest:tt)*) => {
        $crate::json_internal!(@array [$($elems,)* $crate::json_internal!({$($map)*})] $($rest)*)
    };

    // The next item is an expression with a comma after it.
    (@array [$($elems:expr,)*] $next:expr, $($rest:tt)*) => {
        $crate::json_internal!(@array [$($elems,)* $crate::json_internal!($next),] $($rest)*)
    };

    // The last item is an expression with no comma after it.
    (@array [$($elems:expr,)*] $last:expr) => {
        $crate::json_internal!(@array [$($elems,)* $crate::json_internal!($last)])
    };

    // The comma after the item that was just read.
    (@array [$($elems:expr),*] , $($rest:tt)*) => {
        $crate::json_internal!(@array [$($elems,)*] $($rest)*)
    };

    // Something else after the item that was just read.
    (@array [$($elems:expr),*] $unexpected:tt $($rest:tt)*) => {
        $crate::json_unexpected!($unexpected)
    };

    // Every entry is read, and the last had a comma after it.
    (@object ($object:expr) () () ()) => {
        $crate::Value::Object($object)
    };

    // The next value is `null`: with a comma after it, as the last entry, or with
    // something else after it. The same three follow for each kind of value.
    (@object ($object:expr) ($($key:tt)+) (: null , $($rest:tt)*) $copy:tt) => {
        $crate::json_internal!(
            @object
            ($crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!(null)))
            () ($($rest)*) ($($rest)*)
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: null) $copy:tt) => {
        $crate::Value::Object(
            $crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!(null))
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: null $unexpected:tt $($rest:tt)*) $copy:tt) => {
        $crate::json_unexpected!($unexpected)
    };

    // The next value is `true`.
    (@object ($object:expr) ($($key:tt)+) (: true , $($rest:tt)*) $copy:tt) => {
        $crate::json_internal!(
            @object
            ($crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!(true)))
            () ($($rest)*) ($($rest)*)
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: true) $copy:tt) => {
        $crate::Value::Object(
            $crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!(true))
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: true $unexpected:tt $($rest:tt)*) $copy:tt) => {
        $crate::json_unexpected!($unexpected)
    };

    // The next value is `false`.
    (@object ($object:expr) ($($key:tt)+) (: false , $($rest:tt)*) $copy:tt) => {
        $crate::json_internal!(
            @object
            ($crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!(false)))
            () ($($rest)*) ($($rest)*)
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: false) $copy:tt) => {
        $crate::Value::Object(
            $crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!(false))
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: false $unexpected:tt $($rest:tt)*) $copy:tt) => {
        $crate::json_unexpected!($unexpected)
    };

    // The next value is an array.
    (@object ($object:expr) ($($key:tt)+) (: [$($array:tt)*] , $($rest:tt)*) $copy:tt) => {
        $crate::json_internal!(
            @object
            ($crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!([$($array)*])))
            () ($($rest)*) ($($rest)*)
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: [$($array:tt)*]) $copy:tt) => {
        $crate::Value::Object(
            $crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!([$($array)*]))
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: [$($array:tt)*] $unexpected:tt $($rest:tt)*) $copy:tt) => {
        $crate::json_unexpected!($unexpected)
    };

    // The next value is an object.
    (@object ($object:expr) ($($key:tt)+) (: {$($map:tt)*} , $($rest:tt)*) $copy:tt) => {
        $crate::json_internal!(
            @object
            ($crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!({$($map)*})))
            () ($($rest)*) ($($rest)*)
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: {$($map:tt)*}) $copy:tt) => {
        $crate::Value::Object(
            $crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!({$($map)*}))
        )
    };
    (@object ($object:expr) ($($key:tt)+) (: {$($map:tt)*} $unexpected:tt $($rest:tt)*) $copy:tt) => {
        $crate::json_unexpected!($unexpected)
    };

    // The next value is an expression with a comma after it.
    (@object ($object:expr) ($($key:tt)+) (: $value:expr , $($rest:tt)*) $copy:tt) => {
        $crate::json_internal!(
            @object
            ($crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!($value)))
            () ($($rest)*) ($($rest)*)
        )
    };

    // The last value is an expression with no comma after it.
    (@object ($object:expr) ($($key:tt)+) (: $value:expr) $copy:tt) => {
        $crate::Value::Object(
            $crate::__private::with($object, $crate::__private::key($($key)+), $crate::json_internal!($value))
        )
    };

    // The last entry has no value. No rule takes no tokens, so this reports
    // "unexpected end of macro invocation".
    (@object ($object:expr) ($($key:tt)+) (:) $copy:tt) => {
        $crate::json_internal!()
    };

    // The last entry has no colon and no value. As above.
    (@object ($object:expr) ($($key:tt)+) () $copy:tt) => {
        $crate::json_internal!()
    };

    // A colon with no key before it. This reports "no rules expected the token `:`".
    (@object ($object:expr) () (: $($rest:tt)*) ($colon:tt $($copy:tt)*)) => {
        $crate::json_unexpected!($colon)
    };

    // A comma inside a key. This reports "no rules expected the token `,`".
    (@object ($object:expr) ($($key:tt)*) (, $($rest:tt)*) ($comma:tt $($copy:tt)*)) => {
        $crate::json_unexpected!($comma)
    };

    // The key is a whole expression in parentheses.
    (@object ($object:expr) () (($key:expr) : $($rest:tt)*) $copy:tt) => {
        $crate::json_internal!(@object ($object) ($key) (: $($rest)*) (: $($rest)*))
    };

    // A colon can't be part of a key.
    (@object ($object:expr) ($($key:tt)*) (: $($unexpected:tt)+) $copy:tt) => {
        $crate::json_expect_expr_comma!($($unexpected)+)
    };

    // Moves one more token into the key.
    (@object ($object:expr) ($($key:tt)*) ($tt:tt $($rest:tt)*) $copy:tt) => {
        $crate::json_internal!(@object ($object) ($($key)* $tt) ($($rest)*) ($($rest)*))
    };

    // What a whole value is.

    (null) => {
        $crate::Value::Null
    };

    (true) => {
        $crate::Value::Bool(true)
    };

    (false) => {
        $crate::Value::Bool(false)
    };

    ([]) => {
        $crate::Value::Array(vec![])
    };

    ([ $($tt:tt)+ ]) => {
        $crate::Value::Array($crate::json_internal!(@array [] $($tt)+))
    };

    ({}) => {
        $crate::Value::Object($crate::Map::new())
    };

    ({ $($tt:tt)+ }) => {
        $crate::json_internal!(@object ($crate::Map::new()) () ($($tt)+) ($($tt)+))
    };

    // Any other expression is borrowed and converted.
    ($other:expr) => {
        $crate::__private::value_of(&$other)
    };
}

// Takes no tokens, so that a call with a token reports that token.
#[macro_export]
#[doc(hidden)]
macro_rules! json_unexpected {
    () => {};
}

// Takes an expression and a comma, so that a call without them says so.
#[macro_export]
#[doc(hidden)]
macro_rules! json_expect_expr_comma {
    ($e:expr , $($tt:tt)*) => {};
}

/// What `json!` calls. Not for other use.
#[doc(hidden)]
pub mod __private {
    use crate::map::Map;
    use crate::ser::ToJson;
    use crate::value::Value;

    /// The value of an expression in a `json!`.
    pub fn value_of<T: ToJson>(value: &T) -> Value {
        value.to_json()
    }

    /// The key of an entry in a `json!`.
    pub fn key<K: Into<String>>(key: K) -> String {
        key.into()
    }

    /// The object of a `json!` with one more entry. A key that the object has
    /// already keeps its place and gets the new value, as with `insert`.
    pub fn with(mut object: Map<String, Value>, key: String, value: Value) -> Map<String, Value> {
        object.insert(key, value);
        object
    }
}
