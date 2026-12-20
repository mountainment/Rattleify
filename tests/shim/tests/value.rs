//! `Value`: every way to read, index, compare, change and build one. The same code
//! runs on the stand-in and on the real crate, and has to tell the same story.
//!
//! The objects here have their keys in sorted order, so that the story is the same
//! with and without the stand-in's `preserve_order`.

// Comparing a value with an owned `String`, and both ways round, is what some of
// these tests are for.
#![allow(clippy::cmp_owned, clippy::eq_op)]

fn flag(yes: bool) -> char {
    if yes { 'y' } else { 'n' }
}

/// Compares a value with a few numbers of each integer type, in all four ways
/// that the real crate has an impl for.
macro_rules! compare_integers {
    ($out:ident, $value:ident: $($ty:ident)*) => {$(
        for other in [0 as $ty, 1 as $ty, 2 as $ty, <$ty>::MIN, <$ty>::MAX] {
            let mut copy = $value.clone();
            $out.push(flag($value == other));
            $out.push(flag(other == $value));
            $out.push(flag(&$value == other));
            $out.push(flag(&mut copy == other));
        }
        $out.push(' ');
    )*};
}

const SAMPLES: &[&str] = &[
    "null",
    "true",
    "false",
    "0",
    "1",
    "2",
    "-1",
    "127",
    "-128",
    "255",
    "256",
    "65535",
    "4294967295",
    "16777216",
    "16777217",
    "9223372036854775807",
    "-9223372036854775808",
    "18446744073709551615",
    "0.0",
    "-0.0",
    "1.0",
    "2.0",
    "1.5",
    "0.5",
    "0.1",
    "0.10000000149011612",
    "255.0",
    "1e300",
    "-1e300",
    "18446744073709551616",
    r#""""#,
    r#""a""#,
    r#""x""#,
    r#""1""#,
    r#""true""#,
    r#""null""#,
    r#""é😀\n""#,
    "[]",
    "[1]",
    "[1,2,3]",
    r#"[null,true,"a",1.5,[],{}]"#,
    "[[1,2],[3,4]]",
    r#"[{"a":1},{"a":2}]"#,
    "{}",
    r#"{"a":1}"#,
    r#"{"a":null}"#,
    r#"{"a":{"b":[10,20,{"x":"deep"}]},"b":true}"#,
    r#"{"":"empty key","0":"zero","a":[1,2]}"#,
    r#"{"a":"a","b":"b","missing":0}"#,
];

/// More texts for the table of which values are equal. These are only compared,
/// and never printed, so their keys can be in any order.
const EQUALITY_SAMPLES: &[&str] = &[
    r#"{"a":1,"b":2}"#,
    r#"{"b":2,"a":1}"#,
    r#"{"b":2,"a":1.0}"#,
    r#"{"a":1,"b":2,"c":3}"#,
    r#"{"c":3,"a":1,"b":2}"#,
    r#"{"a":{"y":[1,{"q":1,"p":2}],"x":null},"b":2}"#,
    r#"{"b":2,"a":{"x":null,"y":[1,{"p":2,"q":1}]}}"#,
    r#"{"b":2,"a":{"x":null,"y":[{"p":2,"q":1},1]}}"#,
    "[1,2]",
    "[2,1]",
    "[1.0,2]",
    "[1,2,3]",
    "1e0",
    "1E+0",
    "100e-2",
    r#""\u0061""#,
    r#"{"a":1,"a":2}"#,
    r#"{"a":2}"#,
];

// The same code for both crates: `mine::describe(..)` and `theirs::describe(..)`.
macro_rules! value_reports {
    () => {
        use super::flag;
        use krate::{Map, Number, Value, json};
        use std::borrow::Cow;
        use std::fmt::Write;

        fn shown(value: Option<&Value>) -> String {
            match value {
                Some(value) => value.to_string(),
                None => "none".to_string(),
            }
        }

        /// All that reading a value can tell.
        pub fn describe(text: &str) -> String {
            let value: Value = krate::from_str(text).unwrap();
            let mut out = String::new();
            writeln!(out, "text {text}").unwrap();
            writeln!(out, "display {value}").unwrap();
            writeln!(out, "pretty {value:#}").unwrap();
            writeln!(out, "debug {value:?}").unwrap();
            writeln!(out, "debug pretty {value:#?}").unwrap();
            writeln!(out, "to_string {}", krate::to_string(&value).unwrap()).unwrap();
            writeln!(
                out,
                "to_string_pretty {}",
                krate::to_string_pretty(&value).unwrap()
            )
            .unwrap();
            writeln!(
                out,
                "is {}{}{}{}{}{}{}{}{}",
                flag(value.is_null()),
                flag(value.is_boolean()),
                flag(value.is_number()),
                flag(value.is_string()),
                flag(value.is_array()),
                flag(value.is_object()),
                flag(value.is_i64()),
                flag(value.is_u64()),
                flag(value.is_f64()),
            )
            .unwrap();
            writeln!(
                out,
                "as {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
                value.as_null(),
                value.as_bool(),
                value.as_i64(),
                value.as_u64(),
                value.as_f64().map(f64::to_bits),
                value.as_str(),
                value.as_number().map(Number::to_string),
            )
            .unwrap();
            writeln!(
                out,
                "array {:?}",
                value
                    .as_array()
                    .map(|items| items.iter().map(Value::to_string).collect::<Vec<_>>())
            )
            .unwrap();
            writeln!(
                out,
                "object {:?}",
                value.as_object().map(|map| map
                    .iter()
                    .map(|(key, value)| format!("{key}={value}"))
                    .collect::<Vec<_>>())
            )
            .unwrap();

            // `get` and indexing, with every kind of key and index.
            let owned = String::from("a");
            for key in ["a", "b", "", "0", "missing"] {
                writeln!(
                    out,
                    "key {key:?}: {} {} {} {}",
                    shown(value.get(key)),
                    value[key],
                    shown(value.get(key.to_string())),
                    shown(value.get(&key)),
                )
                .unwrap();
            }
            writeln!(
                out,
                "owned key: {} {} {} {}",
                shown(value.get(&owned)),
                shown(value.get(owned.clone())),
                value[&owned],
                value[owned.clone()],
            )
            .unwrap();
            for index in [0usize, 1, 2, 5, usize::MAX] {
                writeln!(
                    out,
                    "index {index}: {} {} {}",
                    shown(value.get(index)),
                    value[index],
                    shown(value.get(&index)),
                )
                .unwrap();
            }
            writeln!(
                out,
                "deep: {} {} {} {} {} {} {}",
                value["a"]["b"],
                value["a"][0],
                value["a"]["b"][2]["x"],
                value[0]["a"],
                value[1][1],
                value[5][0],
                value["a"]["b"]["c"][3]["x"],
            )
            .unwrap();
            writeln!(
                out,
                "deep get: {} {}",
                shown(value.get("a").and_then(|inner| inner.get("b"))),
                shown(value.get(1).and_then(|inner| inner.get("a"))),
            )
            .unwrap();

            // Against plain values of every type that the real crate compares with.
            out.push_str("integers ");
            compare_integers!(out, value: i8 i16 i32 i64 isize u8 u16 u32 u64 usize);
            out.push('\n');
            out.push_str("floats ");
            for other in [0.0f32, -0.0, 1.0, 2.0, 1.5, 0.5, 0.1, 255.0, 16777216.0, f32::MAX] {
                let mut copy = value.clone();
                out.push(flag(value == other));
                out.push(flag(other == value));
                out.push(flag(&value == other));
                out.push(flag(&mut copy == other));
            }
            out.push(' ');
            for other in [
                0.0f64,
                -0.0,
                1.0,
                2.0,
                1.5,
                0.5,
                0.1,
                0.10000000149011612,
                255.0,
                16777217.0,
                1e300,
                9223372036854775807.0,
                18446744073709551615.0,
                f64::NAN,
                f64::INFINITY,
            ] {
                let mut copy = value.clone();
                out.push(flag(value == other));
                out.push(flag(other == value));
                out.push(flag(&value == other));
                out.push(flag(&mut copy == other));
            }
            out.push('\n');
            out.push_str("booleans ");
            for other in [true, false] {
                let mut copy = value.clone();
                out.push(flag(value == other));
                out.push(flag(other == value));
                out.push(flag(&value == other));
                out.push(flag(&mut copy == other));
            }
            out.push('\n');
            out.push_str("text ");
            for other in ["", "a", "x", "1", "true", "null", "é😀\n"] {
                out.push(flag(value == other));
                out.push(flag(other == value));
                out.push(flag(value == other.to_string()));
                out.push(flag(other.to_string() == value));
                out.push(flag(value != other));
            }
            out.push('\n');

            // A copy is equal, and prints the same.
            let copy = value.clone();
            assert!(copy == value);
            assert_eq!(copy.to_string(), value.to_string());
            out
        }

        /// Which of the texts are read as equal values.
        pub fn equalities(texts: &[&str]) -> String {
            let values: Vec<Value> = texts
                .iter()
                .map(|text| krate::from_str(text).unwrap())
                .collect();
            let mut out = String::new();
            for (row, left) in values.iter().enumerate() {
                for (column, right) in values.iter().enumerate() {
                    assert_eq!(left == right, right == left);
                    assert_eq!(left != right, !(left == right));
                    if row < column && left == right {
                        writeln!(out, "{} == {}", texts[row], texts[column]).unwrap();
                    }
                }
                assert!(left == left);
            }
            out
        }

        /// Changing a value in place, step by step.
        pub fn changes() -> String {
            let mut out = String::new();
            let mut value: Value =
                krate::from_str(r#"{"a":[1,2,3],"b":{"c":"d"},"n":null}"#).unwrap();

            *value.get_mut("a").unwrap().get_mut(0).unwrap() = json!("first");
            writeln!(out, "get_mut: {value}").unwrap();
            writeln!(
                out,
                "get_mut misses: {} {} {} {}",
                value.get_mut("missing").is_none(),
                value.get_mut(0).is_none(),
                value["a"].get_mut(3).is_none(),
                value["a"].get_mut("a").is_none(),
            )
            .unwrap();
            let key = String::from("b");
            *value.get_mut(&key).unwrap() = json!({"c": "changed"});
            writeln!(out, "get_mut by &String: {value}").unwrap();

            value["a"].as_array_mut().unwrap().push(json!(4));
            value["b"]
                .as_object_mut()
                .unwrap()
                .insert("e".to_string(), json!(false));
            writeln!(out, "as_array_mut, as_object_mut: {value}").unwrap();
            writeln!(
                out,
                "wrong kind: {} {} {} {}",
                value["a"].as_object_mut().is_none(),
                value["b"].as_array_mut().is_none(),
                value["n"].as_array_mut().is_none(),
                value["n"].as_object_mut().is_none(),
            )
            .unwrap();

            let taken = value["a"][1].take();
            writeln!(out, "take: {taken} leaves {value}").unwrap();
            let taken = value["b"].take();
            writeln!(out, "take: {taken} leaves {value}").unwrap();

            // Writing through an index: an old key, `null` that becomes an object,
            // a new key and an array's item.
            value["b"] = json!("back");
            value["n"]["x"]["y"] = json!(1);
            value["o"] = json!([]);
            value["a"][0] = json!(0);
            writeln!(out, "index_mut: {value}").unwrap();
            let key = String::from("p");
            value[&key] = json!(1);
            value[key.clone()] = json!(2);
            value["q"]["r"] = Value::from("s");
            writeln!(out, "index_mut by String: {value}").unwrap();
            value["n"]["x"]["y"] = Value::Null;
            value["n"]["x"]["y"]["z"] = json!(true);
            writeln!(out, "index_mut through null: {value}").unwrap();

            let mut root = Value::Null;
            root["a"] = json!(1);
            root["b"]["c"] = json!(2);
            writeln!(out, "from null: {root}").unwrap();
            writeln!(out, "default: {:?}", Value::default()).unwrap();
            writeln!(out, "parse: {:?}", "[1, 2]".parse::<Value>().unwrap()).unwrap();
            writeln!(
                out,
                "parse error: {}",
                "[1, 2".parse::<Value>().unwrap_err()
            )
            .unwrap();
            out
        }

        /// What writing through an index that can't be written to panics with.
        pub fn panics() -> Vec<String> {
            fn message(action: fn(&mut Value)) -> String {
                let result = std::panic::catch_unwind(|| {
                    let mut value: Value = krate::from_str(
                        r#"{"array":[1,2,3],"number":1,"object":{},"string":"s","true":true}"#,
                    )
                    .unwrap();
                    action(&mut value);
                });
                match result {
                    Ok(()) => "no panic".to_string(),
                    Err(payload) => match payload.downcast_ref::<String>() {
                        Some(text) => text.clone(),
                        None => match payload.downcast_ref::<&str>() {
                            Some(text) => text.to_string(),
                            None => "a panic with no text".to_string(),
                        },
                    },
                }
            }
            vec![
                message(|value| value[0] = json!(1)),
                message(|value| value["array"]["key"] = json!(1)),
                message(|value| value["array"][3] = json!(1)),
                message(|value| value["array"][usize::MAX] = json!(1)),
                message(|value| value["number"]["key"] = json!(1)),
                message(|value| value["number"][0] = json!(1)),
                message(|value| value["string"]["key"] = json!(1)),
                message(|value| value["string"][0] = json!(1)),
                message(|value| value["true"]["key"] = json!(1)),
                message(|value| value["true"][0] = json!(1)),
                message(|value| value["object"][0] = json!(1)),
                message(|value| value["missing"][0] = json!(1)),
                message(|value| value["array"][2] = json!(1)),
                message(|value| value["object"]["new"]["newer"] = json!(1)),
            ]
        }

        /// Every conversion into a value.
        pub fn conversions() -> String {
            let mut out = String::new();
            let mut show = |name: &str, value: Value| {
                writeln!(out, "{name}: {value:?}").unwrap();
            };
            show("i8", Value::from(-8i8));
            show("i16", Value::from(-16i16));
            show("i32", Value::from(-32i32));
            show("i64", Value::from(i64::MIN));
            show("isize", Value::from(-1isize));
            show("u8", Value::from(8u8));
            show("u16", Value::from(16u16));
            show("u32", Value::from(32u32));
            show("u64", Value::from(u64::MAX));
            show("usize", Value::from(7usize));
            show("positive i64", Value::from(5i64));
            show("f32", Value::from(1.5f32));
            show("f32 0.1", Value::from(0.1f32));
            show("f32 nan", Value::from(f32::NAN));
            show("f32 infinity", Value::from(f32::INFINITY));
            show("f64", Value::from(2.5f64));
            show("f64 whole", Value::from(3.0f64));
            show("f64 nan", Value::from(f64::NAN));
            show("f64 infinity", Value::from(f64::NEG_INFINITY));
            show("bool", Value::from(true));
            show("String", Value::from(String::from("owned")));
            show("&str", Value::from("borrowed"));
            show("Cow borrowed", Value::from(Cow::Borrowed("cow")));
            show(
                "Cow owned",
                Value::from(Cow::<str>::Owned("cow".to_string())),
            );
            show("lossy", Value::from(String::from_utf8_lossy(b"a\xffb")));
            show("Number", Value::from(Number::from(9u8)));
            show(
                "Number float",
                Value::from(Number::from_f64(9.5).unwrap()),
            );
            let mut map = Map::new();
            map.insert("k".to_string(), json!([1]));
            show("Map", Value::from(map));
            show("Vec<i32>", Value::from(vec![1, 2, 3]));
            show(
                "Vec<String>",
                Value::from(vec!["a".to_string(), "b".to_string()]),
            );
            show("Vec<&str>", Value::from(vec!["a", "b"]));
            show("Vec<Value>", Value::from(vec![json!(1), json!("x")]));
            show("Vec<Vec<u8>>", Value::from(vec![vec![1u8], vec![]]));
            show("Vec<Option<bool>>", Value::from(vec![Some(true), None]));
            show("empty Vec", Value::from(Vec::<f64>::new()));
            let numbers = [1.5f64, 2.5];
            show("&[f64]", Value::from(&numbers[..]));
            let words = ["x", "y"];
            show("&[&str]", Value::from(&words[..]));
            let values = [json!(null), json!({})];
            show("&[Value]", Value::from(&values[1..]));
            show("Some", Value::from(Some(5)));
            show("None", Value::from(None::<String>));
            show("Some(&str)", Value::from(Some("text")));
            show("nested Option", Value::from(Some(Some(1.5))));
            show("unit", Value::from(()));
            show("into", 5.into());
            show("str into", "x".into());
            show("collect", (1..4).collect::<Value>());
            show(
                "collect words",
                vec!["a", "b"].into_iter().collect::<Value>(),
            );
            show("collect none", std::iter::empty::<i32>().collect::<Value>());
            show(
                "collect values",
                vec![json!(1), json!([2])].into_iter().collect::<Value>(),
            );
            show(
                "map by Value::from",
                Value::Array([1u16, 2].into_iter().map(Value::from).collect()),
            );
            show(
                "map_or",
                Some("ns".to_string()).map_or(Value::Null, Value::String),
            );
            show("map_or none", None.map_or(Value::Null, Value::String));
            show("Value::Object", Value::Object(Map::new()));
            show(
                "Value::String as a function",
                ["a".to_string()]
                    .into_iter()
                    .map(Value::String)
                    .collect::<Value>(),
            );
            out
        }

        /// The uses of a value that the ports make, which are not in the lists above.
        pub fn port_uses() -> String {
            let mut out = String::new();
            let value: Value = krate::from_str(
                r#"{"list":["a","b"],"n":3,"name":"x","nothing":null,"t":{"u":1.5}}"#,
            )
            .unwrap();
            // Methods passed as functions.
            let names: Vec<&str> = value["list"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            writeln!(out, "{names:?}").unwrap();
            writeln!(
                out,
                "{:?} {:?} {:?} {:?}",
                value.get("n").and_then(Value::as_i64),
                value.get("n").and_then(Value::as_u64),
                value.get("n").and_then(Value::as_f64),
                value.get("list").and_then(Value::as_array).map(Vec::len),
            )
            .unwrap();
            writeln!(
                out,
                "{} {}",
                value.get("nothing").is_some_and(Value::is_null),
                value.get("absent").is_none_or(Value::is_null),
            )
            .unwrap();
            // Comparisons with values that are built on the spot.
            writeln!(
                out,
                "{} {} {} {}",
                value["name"] == Value::String("x".into()),
                value["name"] != Value::String("auto".into()),
                value.get("name") == Some(&Value::String("x".into())),
                value.get("name").cloned() == Some(Value::String("y".into())),
            )
            .unwrap();
            let chain = vec![json!("a"), json!(1), json!(null)];
            writeln!(
                out,
                "{} {} {}",
                chain.contains(&value["nothing"]),
                chain.contains(&value["n"]),
                chain.contains(&json!(1)),
            )
            .unwrap();
            // In a `Result`, a `Cow` and a format string.
            let wrapped: Result<Value, String> = Ok(json!({"a": [1]}));
            assert_eq!(wrapped, Ok(json!({"a": [1]})));
            let cow: Cow<'_, Value> = Cow::Borrowed(&value["t"]);
            let owned: Value = cow.into_owned();
            writeln!(out, "value={owned} number={}", value["n"]).unwrap();
            if let Value::Number(number) = &value["t"]["u"] {
                writeln!(
                    out,
                    "{} {} {} {}",
                    number,
                    number.is_f64(),
                    number.is_i64(),
                    number.is_u64()
                )
                .unwrap();
            }
            // The six variants, matched directly.
            for item in [&value["nothing"], &value["n"], &value["name"], &value["list"], &value["t"]] {
                let kind = match item {
                    Value::Null => "null".to_string(),
                    Value::Bool(boolean) => format!("bool {boolean}"),
                    Value::Number(number) => format!("number {number}"),
                    Value::String(text) => format!("string {text}"),
                    Value::Array(items) => format!("array of {}", items.len()),
                    Value::Object(map) => format!("object of {}", map.len()),
                };
                writeln!(out, "{kind}").unwrap();
            }
            out
        }
    };
}

mod mine {
    use serde_json as krate;
    value_reports!();
}

mod theirs {
    use real as krate;
    value_reports!();
}

#[test]
fn values_read_the_same() {
    for text in SAMPLES {
        assert_eq!(mine::describe(text), theirs::describe(text), "{text}");
    }
}

#[test]
fn a_value_reads_as_written_here() {
    // One description by hand, so that the comparison is not of two wrongs.
    let report = mine::describe(r#"{"a":{"b":[10,20,{"x":"deep"}]},"b":true}"#);
    for line in [
        "display {\"a\":{\"b\":[10,20,{\"x\":\"deep\"}]},\"b\":true}\n",
        "debug Object {\"a\": Object {\"b\": Array [Number(10), Number(20), Object {\"x\": String(\"deep\")}]}, \"b\": Bool(true)}\n",
        "is nnnnnynnn\n",
        "as None None None None None None None\n",
        "array None\n",
        "object Some([\"a={\\\"b\\\":[10,20,{\\\"x\\\":\\\"deep\\\"}]}\", \"b=true\"])\n",
        "key \"b\": true true true true\n",
        "key \"missing\": none null none none\n",
        "index 0: none null none\n",
        "deep: [10,20,{\"x\":\"deep\"}] null \"deep\" null null null null\n",
    ] {
        assert!(report.contains(line), "{line:?} is not in:\n{report}");
    }
    let report = mine::describe("1");
    for line in [
        "is nnynnnyyn\n",
        "as None None Some(1) Some(1) Some(4607182418800017408) None Some(\"1\")\n",
        "booleans nnnnnnnn\n",
    ] {
        assert!(report.contains(line), "{line:?} is not in:\n{report}");
    }
    assert!(report.contains("integers nnnnyyyynnnnnnnnnnnn "));
    let report = mine::describe(r#""a""#);
    // For each of seven texts: four ways to say equal, and one to say unequal.
    assert!(report.contains("text nnnnyyyyynnnnnynnnnynnnnynnnnynnnny\n"));
}

#[test]
fn values_are_equal_the_same() {
    let mut texts: Vec<&str> = SAMPLES.to_vec();
    texts.extend_from_slice(EQUALITY_SAMPLES);
    let mine = mine::equalities(&texts);
    assert_eq!(mine, theirs::equalities(&texts));
    // The order of an object's keys doesn't count, and that of an array's items
    // does. An integer is not a float.
    for line in [
        "{\"a\":1,\"b\":2} == {\"b\":2,\"a\":1}\n",
        "{\"a\":{\"y\":[1,{\"q\":1,\"p\":2}],\"x\":null},\"b\":2} == {\"b\":2,\"a\":{\"x\":null,\"y\":[1,{\"p\":2,\"q\":1}]}}\n",
        "1.0 == 1e0\n",
        "0.0 == -0.0\n",
        "\"a\" == \"\\u0061\"\n",
        "{\"a\":1,\"a\":2} == {\"a\":2}\n",
    ] {
        assert!(mine.contains(line), "{line:?} is not in:\n{mine}");
    }
    for line in ["1 == 1.0\n", "[1,2] == [2,1]\n", "[1,2] == [1.0,2]\n"] {
        assert!(!mine.contains(line), "{line:?} is in:\n{mine}");
    }
}

#[test]
fn values_change_the_same() {
    let mine = mine::changes();
    assert_eq!(mine, theirs::changes());
    for line in [
        "get_mut: {\"a\":[\"first\",2,3],\"b\":{\"c\":\"d\"},\"n\":null}\n",
        "take: 2 leaves {\"a\":[\"first\",null,3,4],\"b\":{\"c\":\"changed\",\"e\":false},\"n\":null}\n",
        "index_mut: {\"a\":[0,null,3,4],\"b\":\"back\",\"n\":{\"x\":{\"y\":1}},\"o\":[]}\n",
        "from null: {\"a\":1,\"b\":{\"c\":2}}\n",
        "default: Null\n",
        "parse error: EOF while parsing a list at line 1 column 5\n",
    ] {
        assert!(mine.contains(line), "{line:?} is not in:\n{mine}");
    }
}

#[test]
fn bad_writes_panic_the_same() {
    let mine = mine::panics();
    assert_eq!(mine, theirs::panics());
    assert_eq!(
        mine,
        [
            "cannot access index 0 of JSON object",
            "cannot access key \"key\" in JSON array",
            "cannot access index 3 of JSON array of length 3",
            "cannot access index 18446744073709551615 of JSON array of length 3",
            "cannot access key \"key\" in JSON number",
            "cannot access index 0 of JSON number",
            "cannot access key \"key\" in JSON string",
            "cannot access index 0 of JSON string",
            "cannot access key \"key\" in JSON boolean",
            "cannot access index 0 of JSON boolean",
            "cannot access index 0 of JSON object",
            "cannot access index 0 of JSON null",
            "no panic",
            "no panic",
        ]
    );
}

#[test]
fn values_are_built_the_same() {
    let mine = mine::conversions();
    assert_eq!(mine, theirs::conversions());
    for line in [
        "i64: Number(-9223372036854775808)\n",
        "f32 0.1: Number(0.10000000149011612)\n",
        "f64 nan: Null\n",
        "f64 whole: Number(3.0)\n",
        "lossy: String(\"a\u{fffd}b\")\n",
        "&[f64]: Array [Number(1.5), Number(2.5)]\n",
        "None: Null\n",
        "unit: Null\n",
        "collect: Array [Number(1), Number(2), Number(3)]\n",
    ] {
        assert!(mine.contains(line), "{line:?} is not in:\n{mine}");
    }
}

#[test]
fn the_ports_uses_work_the_same() {
    let mine = mine::port_uses();
    assert_eq!(mine, theirs::port_uses());
    assert_eq!(
        mine,
        "[\"a\", \"b\"]\n\
         Some(3) Some(3) Some(3.0) Some(2)\n\
         true true\n\
         true true true false\n\
         true false true\n\
         value={\"u\":1.5} number=3\n\
         1.5 true false false\n\
         null\n\
         number 3\n\
         string x\n\
         array of 2\n\
         object of 1\n"
    );
}
