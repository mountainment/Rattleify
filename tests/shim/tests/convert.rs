//! The conversions: `to_string`, `to_string_pretty` and `to_value` of ordinary
//! Rust values, `from_value` and `from_str` into them, and the two traits that
//! stand in for serde's.

// The real `to_string` takes `&T`, so that is how a port calls it. The stand-in's
// takes `T`, and these tests call it the port's way.
#![allow(clippy::needless_borrows_for_generic_args)]

use serde_json::{FromJson, ToJson};
use std::borrow::Cow;

// The two functions that generated code is built on. They are generic over the
// stand-in's traits, so they are written for the stand-in alone.
pub fn to_json<T: ToJson>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}

pub fn from_json<T: FromJson>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("TypeError: {e}"))
}

/// Writes one value with both crates in every way there is, checks that the texts
/// are equal, and gives the compact one.
macro_rules! text_of {
    ($value:expr) => {{
        let mine = serde_json::to_string(&$value).unwrap();
        let theirs = real::to_string(&$value).unwrap();
        assert_eq!(mine, theirs);
        assert_eq!(
            serde_json::to_string_pretty(&$value).unwrap(),
            real::to_string_pretty(&$value).unwrap()
        );
        let my_value = serde_json::to_value(&$value).unwrap();
        let their_value = real::to_value(&$value).unwrap();
        assert_eq!(my_value.to_string(), their_value.to_string());
        assert_eq!(format!("{my_value:?}"), format!("{their_value:?}"));
        assert_eq!(to_json(&$value), Ok(theirs));
        assert_eq!(ToJson::to_json(&$value), my_value);
        mine
    }};
}

#[test]
fn rust_values_are_written_the_same() {
    assert_eq!(text_of!(true), "true");
    assert_eq!(text_of!(false), "false");
    assert_eq!(text_of!(()), "null");
    assert_eq!(text_of!('c'), "\"c\"");
    assert_eq!(text_of!('"'), "\"\\\"\"");
    assert_eq!(text_of!('\u{1f600}'), "\"\u{1f600}\"");
    assert_eq!(text_of!("text"), "\"text\"");
    assert_eq!(text_of!(""), "\"\"");
    assert_eq!(
        text_of!("tab\there \u{7f} \u{1} é"),
        "\"tab\\there \u{7f} \\u0001 é\""
    );
    assert_eq!(text_of!(String::from("owned")), "\"owned\"");
    assert_eq!(text_of!(&String::from("borrowed")), "\"borrowed\"");
    assert_eq!(text_of!(&&"twice"), "\"twice\"");
    assert_eq!(text_of!(Cow::Borrowed("cow")), "\"cow\"");
    assert_eq!(
        text_of!(Cow::<str>::Owned("owned cow".to_string())),
        "\"owned cow\""
    );

    assert_eq!(text_of!(0u8), "0");
    assert_eq!(text_of!(u8::MAX), "255");
    assert_eq!(text_of!(i8::MIN), "-128");
    assert_eq!(text_of!(u16::MAX), "65535");
    assert_eq!(text_of!(i16::MIN), "-32768");
    assert_eq!(text_of!(u32::MAX), "4294967295");
    assert_eq!(text_of!(i32::MIN), "-2147483648");
    assert_eq!(text_of!(u64::MAX), "18446744073709551615");
    assert_eq!(text_of!(i64::MIN), "-9223372036854775808");
    assert_eq!(text_of!(i64::MAX), "9223372036854775807");
    assert_eq!(text_of!(usize::MAX), usize::MAX.to_string());
    assert_eq!(text_of!(isize::MIN), isize::MIN.to_string());
    assert_eq!(text_of!(-1i64), "-1");

    assert_eq!(text_of!(1.0f64), "1.0");
    assert_eq!(text_of!(-0.0f64), "-0.0");
    assert_eq!(text_of!(0.1f64), "0.1");
    assert_eq!(text_of!(1e21f64), "1e+21");
    assert_eq!(text_of!(1e-7f64), "1e-7");
    assert_eq!(text_of!(153596401214599.62f64), "153596401214599.62");
    assert_eq!(text_of!(f64::MAX), "1.7976931348623157e+308");
    assert_eq!(text_of!(f64::NAN), "null");
    assert_eq!(text_of!(f64::INFINITY), "null");
    assert_eq!(text_of!(f64::NEG_INFINITY), "null");

    assert_eq!(text_of!(Some(5u8)), "5");
    assert_eq!(text_of!(None::<u8>), "null");
    assert_eq!(text_of!(Some(Some("x"))), "\"x\"");
    assert_eq!(text_of!(Some(None::<bool>)), "null");
    assert_eq!(text_of!(Some(())), "null");
    assert_eq!(text_of!(Vec::<u8>::new()), "[]");
    assert_eq!(text_of!(vec![1u8, 2, 3]), "[1,2,3]");
    assert_eq!(text_of!(vec![1.5f64, -0.0, f64::NAN]), "[1.5,-0.0,null]");
    assert_eq!(text_of!(vec!["a", "b"]), "[\"a\",\"b\"]");
    assert_eq!(text_of!(vec![String::from("a")]), "[\"a\"]");
    assert_eq!(text_of!(vec![Some(1i64), None]), "[1,null]");
    assert_eq!(
        text_of!(vec![vec![1u16], vec![], vec![2, 3]]),
        "[[1],[],[2,3]]"
    );
    assert_eq!(text_of!(vec![(), ()]), "[null,null]");
    assert_eq!(text_of!(Some(vec![true, false])), "[true,false]");

    let numbers = vec![10i32, 20, 30];
    let units: Vec<u16> = "h€😀".encode_utf16().collect();
    let words = [String::from("x"), String::from("y")];
    assert_eq!(text_of!(numbers), "[10,20,30]");
    assert_eq!(text_of!(&numbers), "[10,20,30]");
    assert_eq!(text_of!(&numbers[..]), "[10,20,30]");
    assert_eq!(text_of!(&numbers[1..]), "[20,30]");
    assert_eq!(text_of!(&numbers[3..]), "[]");
    assert_eq!(text_of!(numbers.as_slice()), "[10,20,30]");
    assert_eq!(text_of!(&units[..]), "[104,8364,55357,56832]");
    assert_eq!(text_of!(&words[..]), "[\"x\",\"y\"]");
    assert_eq!(text_of!(numbers.first()), "10");
    assert_eq!(text_of!(numbers.get(9)), "null");

    // Over several lines.
    assert_eq!(
        serde_json::to_string_pretty(&vec![vec![1u8], vec![]]).unwrap(),
        "[\n  [\n    1\n  ],\n  []\n]"
    );
}

#[test]
fn the_functions_take_what_the_real_ones_take() {
    let x: f64 = 0.30000000000000004;
    let n: i32 = -7;
    let text = String::from("owned");
    let slice: &[u16] = &[1, 2];
    // By reference, as the real functions want it.
    assert_eq!(
        serde_json::to_string(&x).unwrap(),
        real::to_string(&x).unwrap()
    );
    assert_eq!(serde_json::to_string(&x).unwrap(), "0.30000000000000004");
    assert_eq!(
        serde_json::to_string(&text).unwrap(),
        real::to_string(&text).unwrap()
    );
    assert_eq!(
        serde_json::to_string(text.as_str()).unwrap(),
        real::to_string(text.as_str()).unwrap()
    );
    assert_eq!(
        serde_json::to_string("literal").unwrap(),
        real::to_string("literal").unwrap()
    );
    assert_eq!(
        serde_json::to_string(slice).unwrap(),
        real::to_string(slice).unwrap()
    );
    assert_eq!(serde_json::to_string(&slice).unwrap(), "[1,2]");
    assert_eq!(
        serde_json::to_string_pretty(&n).unwrap(),
        real::to_string_pretty(&n).unwrap()
    );
    // `to_value` takes a value or a reference in both.
    assert_eq!(
        serde_json::to_value(x).unwrap().to_string(),
        real::to_value(x).unwrap().to_string()
    );
    assert_eq!(
        serde_json::to_value(&text).unwrap().to_string(),
        real::to_value(&text).unwrap().to_string()
    );
    assert_eq!(serde_json::to_value(text.clone()).unwrap(), "owned");
    // `Value::from` of what a port has at hand.
    assert_eq!(
        serde_json::Value::from(n as i64).to_string(),
        real::Value::from(n as i64).to_string()
    );
    assert_eq!(serde_json::Value::from(n as i64), -7);
    assert_eq!(
        serde_json::Value::from(x).to_string(),
        real::Value::from(x).to_string()
    );
    assert_eq!(serde_json::Value::from(1e21).to_string(), "1e+21");
    assert_eq!(serde_json::Value::from(f64::NAN), serde_json::Value::Null);

    // The generic functions, with the types they are used with.
    assert_eq!(to_json(&x), Ok("0.30000000000000004".to_string()));
    assert_eq!(to_json(&n), Ok("-7".to_string()));
    assert_eq!(to_json(&text), Ok("\"owned\"".to_string()));
    assert_eq!(to_json(&"str"), Ok("\"str\"".to_string()));
    assert_eq!(to_json(&slice), Ok("[1,2]".to_string()));
    assert_eq!(
        to_json(&vec![Some(1.5), None]),
        Ok("[1.5,null]".to_string())
    );
    assert_eq!(
        to_json(&serde_json::json!({"a": [1]})),
        Ok("{\"a\":[1]}".to_string())
    );
    assert_eq!(from_json::<f64>("2.5"), Ok(2.5));
    assert_eq!(from_json::<i64>("-3"), Ok(-3));
    assert_eq!(from_json::<String>("\"s\""), Ok("s".to_string()));
    assert_eq!(from_json::<Vec<u16>>("[104, 8364]"), Ok(vec![104, 8364]));
    assert_eq!(from_json::<Option<bool>>("null"), Ok(None));
    assert_eq!(
        from_json::<serde_json::Value>("[1]"),
        Ok(serde_json::json!([1]))
    );
    assert_eq!(
        from_json::<u8>("300"),
        Err("TypeError: invalid value: integer `300`, expected u8".to_string())
    );
    assert_eq!(
        from_json::<String>("5"),
        Err("TypeError: invalid type: integer `5`, expected a string".to_string())
    );
    assert_eq!(
        from_json::<f64>("[1,"),
        Err("TypeError: EOF while parsing a value at line 1 column 3".to_string())
    );
}

// A type of a port's own can have the two traits by hand, and then it goes
// wherever the built-in types go.
#[derive(Debug, PartialEq)]
struct Point {
    x: i64,
    label: String,
}

impl ToJson for Point {
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "label": self.label, "x": self.x })
    }
}

impl FromJson for Point {
    fn from_json(value: serde_json::Value) -> serde_json::Result<Point> {
        let x = serde_json::from_value(value["x"].clone())?;
        let label = serde_json::from_value(value["label"].clone())?;
        Ok(Point { x, label })
    }
}

#[test]
fn a_type_can_have_the_traits_by_hand() {
    let point = Point {
        x: 3,
        label: "p".to_string(),
    };
    assert_eq!(to_json(&point), Ok("{\"label\":\"p\",\"x\":3}".to_string()));
    assert_eq!(
        to_json(&vec![Some(&point), None]),
        Ok("[{\"label\":\"p\",\"x\":3},null]".to_string())
    );
    assert_eq!(
        serde_json::json!([point, {"p": point}]).to_string(),
        "[{\"label\":\"p\",\"x\":3},{\"p\":{\"label\":\"p\",\"x\":3}}]"
    );
    assert_eq!(
        from_json::<Point>("{\"x\": 3, \"label\": \"p\"}"),
        Ok(point)
    );
    assert_eq!(
        from_json::<Vec<Option<Point>>>("[null, {\"x\": 1, \"label\": \"q\"}]"),
        Ok(vec![
            None,
            Some(Point {
                x: 1,
                label: "q".to_string()
            })
        ])
    );
    assert_eq!(
        from_json::<Point>("{\"x\": \"3\"}"),
        Err("TypeError: invalid type: string \"3\", expected i64".to_string())
    );
}

// A known difference, kept here so that it is not a surprise: `to_string` of an
// `f32` prints the digits of the `f64` that it widens to, as `to_value` and
// `json!` do in both crates. The real `to_string` prints the fewest digits that
// give the `f32` back.
#[test]
fn single_floats_are_written_with_their_double_digits() {
    assert_eq!(
        serde_json::to_string(&0.1f32).unwrap(),
        "0.10000000149011612"
    );
    assert_eq!(real::to_string(&0.1f32).unwrap(), "0.1");
    assert_eq!(serde_json::to_string(&1e13f32).unwrap(), "9999999827968.0");
    assert_eq!(real::to_string(&1e13f32).unwrap(), "1e+13");
    // Where the `f32` is a short number as an `f64` too, there is no difference.
    for value in [0.0f32, -0.0, 0.5, 2.5, -1.25, 100.0, 16777216.0, 0.015625] {
        assert_eq!(
            serde_json::to_string(&value).unwrap(),
            real::to_string(&value).unwrap()
        );
    }
    // And through a `Value` there is none at all.
    for value in [0.1f32, 1e13, 3.4028235e38, 1e-45, f32::NAN, 16777217.0] {
        assert_eq!(
            serde_json::to_value(value).unwrap().to_string(),
            real::to_value(value).unwrap().to_string()
        );
        assert_eq!(
            serde_json::json!(value).to_string(),
            real::json!(value).to_string()
        );
        assert_eq!(
            serde_json::Value::from(value).to_string(),
            real::Value::from(value).to_string()
        );
    }
}

/// The texts that every type below is asked to come from. The keys of an object
/// are in sorted order, so that both feature modes show them alike.
const TEXTS: &[&str] = &[
    "null",
    "true",
    "false",
    "0",
    "1",
    "-1",
    "127",
    "128",
    "255",
    "256",
    "-128",
    "-129",
    "32767",
    "32768",
    "65535",
    "65536",
    "-32768",
    "-32769",
    "2147483647",
    "2147483648",
    "4294967295",
    "4294967296",
    "-2147483648",
    "-2147483649",
    "9223372036854775807",
    "9223372036854775808",
    "18446744073709551615",
    "18446744073709551616",
    "-9223372036854775808",
    "-9223372036854775809",
    "0.0",
    "-0",
    "-0.0",
    "1.0",
    "1.5",
    "-2.5",
    "0.1",
    "1e2",
    "1e21",
    "1e-7",
    "1e300",
    "-1e300",
    "5e-324",
    "123456789012345680000",
    "959649356033534.25",
    "0.000001",
    "16777217",
    "1152921573326323713",
    "-1152921573326323713",
    "3.4028235e38",
    "3.4028236e38",
    "1e39",
    "\"\"",
    "\"text\"",
    "\"5\"",
    "\"q\\\"\\n\\u00e9\"",
    "[]",
    "[1]",
    "[1, 2, 3]",
    "[1, 300]",
    "[1, \"a\"]",
    "[null]",
    "[null, 1]",
    "[[1], [2, 3]]",
    "[[1], 2]",
    "[\"a\", \"b\"]",
    "[true, false]",
    "[1.5, 2]",
    "[{}]",
    "[{\"a\": 1}, {}]",
    "[[]]",
    "{}",
    "{\"a\": 1}",
    "{\"a\": [1], \"b\": {\"c\": null}}",
];

/// Texts that are not JSON, for which the typed `from_str` only has to refuse in
/// both crates.
const BROKEN: &[&str] = &[
    "",
    " ",
    "[1,",
    "[1 2]",
    "\"abc",
    "tru",
    "nul",
    "1 2",
    "{\"a\":}",
    "{\"a\" 1}",
    "[1,]",
    "01",
    "1.",
    "-",
    "\"\\x\"",
    "\"\\ud800\"",
    "nullx",
    "[null,",
    "{",
    "1e400",
    "\u{feff}1",
    "[\"a\", }",
];

// Tries one text as every type in the list: through a `Value` with `from_value`,
// and straight from the text with `from_str`. Each call adds a line to one of the
// two logs. It is written out for each type, because the real crate's functions
// are bounded by serde's traits and the stand-in's by its own.
macro_rules! convert_each {
    ($by_value:ident, $by_text:ident, $text:ident; $($ty:ty),* $(,)?) => {$(
        {
            let name = stringify!($ty).replace(' ', "");
            match krate::from_str::<krate::Value>($text) {
                Ok(value) => {
                    let line = match krate::from_value::<$ty>(value) {
                        Ok(got) => format!("{name} from {}: ok {:?}", $text, got),
                        Err(error) => format!(
                            "{name} from {}: {} | {:?} | at {} {} | {}{}{}{}",
                            $text,
                            error,
                            error,
                            error.line(),
                            error.column(),
                            flag(error.is_data()),
                            flag(error.is_syntax()),
                            flag(error.is_eof()),
                            flag(error.is_io()),
                        ),
                    };
                    $by_value.push(line);
                }
                Err(_) => $by_value.push(format!("{name} from {}: not JSON", $text)),
            }
            let line = match krate::from_str::<$ty>($text) {
                Ok(got) => (true, format!("{name} from {}: ok {:?}", $text, got)),
                Err(error) => (false, format!("{name} from {}: {}", $text, error)),
            };
            $by_text.push(line);
        }
    )*};
}

fn flag(yes: bool) -> char {
    if yes { 'y' } else { 'n' }
}

macro_rules! conversions {
    () => {
        use super::{BROKEN, TEXTS, flag};
        use krate::{Map, Number, Value};

        /// The lines of `from_value`, and the lines of the typed `from_str` with
        /// whether each was accepted.
        pub fn read() -> (Vec<String>, Vec<(bool, String)>) {
            let mut by_value = Vec::new();
            let mut by_text = Vec::new();
            for text in TEXTS.iter().chain(BROKEN) {
                let text: &str = text;
                convert_each!(
                    by_value, by_text, text;
                    Value,
                    Number,
                    Map<String, Value>,
                    String,
                    bool,
                    (),
                    i8,
                    i16,
                    i32,
                    i64,
                    isize,
                    u8,
                    u16,
                    u32,
                    u64,
                    usize,
                    f32,
                    f64,
                    Option<bool>,
                    Option<u8>,
                    Option<f32>,
                    Option<String>,
                    Option<()>,
                    Option<Option<i64>>,
                    Option<Value>,
                    Option<Number>,
                    Option<Vec<String>>,
                    Vec<u8>,
                    Vec<i64>,
                    Vec<f64>,
                    Vec<String>,
                    Vec<bool>,
                    Vec<()>,
                    Vec<Value>,
                    Vec<Number>,
                    Vec<Vec<u8>>,
                    Vec<Option<u8>>,
                    Vec<Map<String, Value>>,
                );
            }
            (by_value, by_text)
        }

        /// The crate's own types through `to_string`, `to_string_pretty` and
        /// `to_value`.
        pub fn written() -> String {
            let value: Value =
                krate::from_str("{\"a\":[1,2.5,\"x\",null,true],\"b\":{\"c\":{}},\"d\":-0.0}").unwrap();
            let map: Map<String, Value> = value.as_object().unwrap().clone();
            let number = Number::from(7u8);
            let float = Number::from_f64(1e21).unwrap();
            let list = vec![value.clone(), Value::Null, Value::from("s")];
            let mut out = Vec::new();
            out.push(krate::to_string(&value).unwrap());
            out.push(krate::to_string(&&value).unwrap());
            out.push(krate::to_string(&map).unwrap());
            out.push(krate::to_string(&number).unwrap());
            out.push(krate::to_string(&float).unwrap());
            out.push(krate::to_string(&list).unwrap());
            out.push(krate::to_string(&list[1..]).unwrap());
            out.push(krate::to_string(&Some(&value)).unwrap());
            out.push(krate::to_string(&None::<Value>).unwrap());
            out.push(krate::to_string(&vec![Some(number.clone()), None]).unwrap());
            out.push(krate::to_string(&vec![map.clone(), Map::new()]).unwrap());
            out.push(krate::to_string(&Value::Null).unwrap());
            out.push(krate::to_string(&Value::from("text")).unwrap());
            out.push(krate::to_string_pretty(&value).unwrap());
            out.push(krate::to_string_pretty(&map).unwrap());
            out.push(krate::to_string_pretty(&list).unwrap());
            out.push(krate::to_string_pretty(&number).unwrap());
            out.push(krate::to_string_pretty(&Map::new()).unwrap());
            out.push(krate::to_string_pretty(&Vec::<Value>::new()).unwrap());
            out.push(format!("{:?}", krate::to_value(&value).unwrap()));
            out.push(format!("{:?}", krate::to_value(value.clone()).unwrap()));
            out.push(format!("{:?}", krate::to_value(&map).unwrap()));
            out.push(format!("{:?}", krate::to_value(map.clone()).unwrap()));
            out.push(format!("{:?}", krate::to_value(&number).unwrap()));
            out.push(format!("{:?}", krate::to_value(float).unwrap()));
            out.push(format!("{:?}", krate::to_value(&list).unwrap()));
            out.push(format!("{:?}", krate::to_value(&list[..2]).unwrap()));
            out.push(format!("{:?}", krate::to_value(Some(number)).unwrap()));
            // `to_value` gives back an equal value, and `from_value` takes it back.
            out.push(format!("{}", krate::to_value(&value).unwrap() == value));
            out.push(format!(
                "{}",
                krate::from_value::<Value>(value.clone()).unwrap() == value
            ));
            out.push(format!(
                "{}",
                krate::from_value::<Map<String, Value>>(value.clone()).unwrap() == map
            ));
            out.join("\n")
        }
    };
}

mod mine {
    use serde_json as krate;
    conversions!();
}

mod theirs {
    use real as krate;
    conversions!();
}

#[test]
fn values_become_rust_values_the_same() {
    let (mine, _) = mine::read();
    let (theirs, _) = theirs::read();
    assert_eq!(mine.len(), theirs.len());
    assert_eq!(mine.len(), (TEXTS.len() + BROKEN.len()) * 38);
    let mut accepted = 0;
    let mut refused = 0;
    for (mine, theirs) in mine.iter().zip(&theirs) {
        assert_eq!(mine, theirs);
        if mine.contains(": ok ") {
            accepted += 1;
        } else if !mine.ends_with(": not JSON") {
            refused += 1;
        }
    }
    assert!(accepted > 500, "only {accepted} accepted");
    assert!(refused > 1500, "only {refused} refused");

    // A few of the lines, as written here.
    for line in [
        "u8 from 255: ok 255",
        "u8 from 256: invalid value: integer `256`, expected u8 | Error(\"invalid value: integer `256`, expected u8\", line: 0, column: 0) | at 0 0 | ynnn",
        "u8 from -1: invalid value: integer `-1`, expected u8 | Error(\"invalid value: integer `-1`, expected u8\", line: 0, column: 0) | at 0 0 | ynnn",
        "u8 from 1.0: invalid type: floating point `1.0`, expected u8 | Error(\"invalid type: floating point `1.0`, expected u8\", line: 0, column: 0) | at 0 0 | ynnn",
        "i64 from 9223372036854775807: ok 9223372036854775807",
        "f64 from 1: ok 1.0",
        "f32 from 16777217: ok 16777216.0",
        "f32 from 1e39: ok inf",
        "String from \"text\": ok \"text\"",
        "String from null: invalid type: null, expected a string | Error(\"invalid type: null, expected a string\", line: 0, column: 0) | at 0 0 | ynnn",
        "bool from 1: invalid type: integer `1`, expected a boolean | Error(\"invalid type: integer `1`, expected a boolean\", line: 0, column: 0) | at 0 0 | ynnn",
        "() from null: ok ()",
        "Option<u8> from null: ok None",
        "Option<Option<i64>> from 1: ok Some(Some(1))",
        "Vec<u8> from [1, 2, 3]: ok [1, 2, 3]",
        "Vec<u8> from [1, 300]: invalid value: integer `300`, expected u8 | Error(\"invalid value: integer `300`, expected u8\", line: 0, column: 0) | at 0 0 | ynnn",
        "Vec<u8> from {}: invalid type: map, expected a sequence | Error(\"invalid type: map, expected a sequence\", line: 0, column: 0) | at 0 0 | ynnn",
        "Vec<Option<u8>> from [null, 1]: ok [None, Some(1)]",
        "Number from \"5\": invalid type: string \"5\", expected a JSON number | Error(\"invalid type: string \\\"5\\\", expected a JSON number\", line: 0, column: 0) | at 0 0 | ynnn",
        "Map<String,Value> from {\"a\": 1}: ok {\"a\": Number(1)}",
        "Map<String,Value> from [1]: invalid type: sequence, expected a map | Error(\"invalid type: sequence, expected a map\", line: 0, column: 0) | at 0 0 | ynnn",
    ] {
        assert!(mine.iter().any(|mine| mine == line), "no line {line}");
    }
}

#[test]
fn texts_become_rust_values_the_same() {
    let (_, mine) = mine::read();
    let (_, theirs) = theirs::read();
    assert_eq!(mine.len(), theirs.len());
    let mut with_place = 0;
    let mut too_large = 0;
    for (mine, theirs) in mine.iter().zip(&theirs) {
        // A known difference. The real crate reads the text of an `f32` straight
        // into an `f32`, and refuses a number that is too large for one. The
        // stand-in reads an `f64` and rounds it, which gives an infinity.
        if mine.0 && !theirs.0 {
            assert!(mine.1.starts_with("f32 from ") || mine.1.starts_with("Option<f32> from "));
            assert!(
                mine.1.ends_with("inf") || mine.1.ends_with("inf)"),
                "{}",
                mine.1
            );
            assert!(theirs.1.contains(": number out of range at line 1 column "));
            too_large += 1;
            continue;
        }
        // Otherwise both take the text or both refuse it.
        assert_eq!(mine.0, theirs.0, "{} | {}", mine.1, theirs.1);
        if mine.0 {
            assert_eq!(mine.1, theirs.1);
            continue;
        }
        // A text that is JSON and the wrong type: the real crate says the same and
        // then where in the text it was. The stand-in reads the whole text before
        // it looks at the type, so it has no place to give.
        let text = &mine.1[mine.1.find(" from ").unwrap() + 6..mine.1.find(": ").unwrap()];
        if serde_json::from_str::<serde_json::Value>(text).is_ok() {
            assert!(
                theirs.1.starts_with(&mine.1)
                    && theirs.1[mine.1.len()..].starts_with(" at line 1 column "),
                "{} | {}",
                mine.1,
                theirs.1
            );
            with_place += 1;
        }
    }
    assert!(with_place > 1500, "only {with_place}");
    // `1e300`, `-1e300`, `3.4028236e38` and `1e39`, as `f32` and as `Option<f32>`.
    assert_eq!(too_large, 8);

    // The other half of that difference: a text a hair above the middle of two
    // neighbouring `f32`s. Read straight into an `f32` it is the upper one. As an
    // `f64` it is the middle itself, which then rounds to the lower one.
    let hair_above = "1.0000000596046447753906251";
    assert_eq!(real::from_str::<f32>(hair_above).unwrap(), 1.0000001);
    assert_eq!(serde_json::from_str::<f32>(hair_above).unwrap(), 1.0);
    // Through a `Value` the real crate rounds twice too.
    let value: real::Value = real::from_str(hair_above).unwrap();
    assert_eq!(real::from_value::<f32>(value).unwrap(), 1.0);
}

#[test]
fn the_crates_own_types_are_written_the_same() {
    let mine = mine::written();
    assert_eq!(mine, theirs::written());
    assert!(mine.starts_with(
        "{\"a\":[1,2.5,\"x\",null,true],\"b\":{\"c\":{}},\"d\":-0.0}\n\
         {\"a\":[1,2.5,\"x\",null,true],\"b\":{\"c\":{}},\"d\":-0.0}\n\
         {\"a\":[1,2.5,\"x\",null,true],\"b\":{\"c\":{}},\"d\":-0.0}\n\
         7\n\
         1e+21\n"
    ));
    assert!(mine.ends_with("true\ntrue\ntrue"));
}

#[test]
fn an_error_is_an_ordinary_error() {
    fn read(text: &str) -> Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
        let value = serde_json::from_str(text)?;
        Ok(value)
    }
    fn is_an_error<T: std::error::Error + Send + Sync + 'static>() {}
    is_an_error::<serde_json::Error>();
    assert_eq!(read("[1]").unwrap().to_string(), "[1]");
    assert_eq!(
        read("[1").unwrap_err().to_string(),
        "EOF while parsing a list at line 1 column 2"
    );
    let result: serde_json::Result<u8> = serde_json::from_str("true");
    let error = result.unwrap_err();
    let theirs = real::from_value::<u8>(real::Value::Bool(true)).unwrap_err();
    assert_eq!(error.to_string(), theirs.to_string());
    assert_eq!(
        format!("{error}"),
        "invalid type: boolean `true`, expected u8"
    );
    assert_eq!(format!("{error:?}"), format!("{theirs:?}"));
    assert_eq!(error.line(), 0);
    assert_eq!(error.column(), 0);
    assert!(error.is_data());
    assert_eq!(
        format!("{:?}", serde_json::error::Category::Data),
        format!("{:?}", real::error::Category::Data)
    );
    assert_eq!(error.classify(), serde_json::error::Category::Data);
}
