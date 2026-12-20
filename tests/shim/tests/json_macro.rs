//! `json!`: each call is written once and handed to the stand-in's macro and to
//! the real crate's. Both values have to print the same.

use std::borrow::Cow;
use std::cell::RefCell;

/// Checks that both values print the same, and gives that text.
fn check(mine: serde_json::Value, theirs: real::Value) -> String {
    // Without `preserve_order` the stand-in sorts the keys of an object.
    #[cfg(not(feature = "preserve_order"))]
    let theirs = {
        let mut theirs = theirs;
        theirs.sort_all_objects();
        theirs
    };
    assert_eq!(mine.to_string(), theirs.to_string());
    assert_eq!(format!("{mine:#}"), format!("{theirs:#}"));
    assert_eq!(format!("{mine:?}"), format!("{theirs:?}"));
    mine.to_string()
}

/// The same tokens through both macros.
macro_rules! same {
    ($($json:tt)+) => {
        check(serde_json::json!($($json)+), real::json!($($json)+))
    };
}

struct Point {
    x: i32,
    label: String,
}

fn add(left: i64, right: i64) -> i64 {
    left + right
}

const KEY: &str = "constant";

#[test]
fn literals() {
    assert_eq!(same!(null), "null");
    assert_eq!(same!(true), "true");
    assert_eq!(same!(false), "false");
    assert_eq!(same!(0), "0");
    assert_eq!(same!(-1), "-1");
    assert_eq!(same!(1.5), "1.5");
    assert_eq!(same!(-0.0), "-0.0");
    assert_eq!(same!(1e3), "1000.0");
    assert_eq!(same!(1e21), "1e+21");
    assert_eq!(same!(0xD800), "55296");
    assert_eq!(same!(0b1010), "10");
    assert_eq!(same!(1_000_000), "1000000");
    assert_eq!(same!(1u8), "1");
    assert_eq!(same!(2.5f32), "2.5");
    assert_eq!(same!(0.1f32), "0.10000000149011612");
    assert_eq!(same!(u64::MAX), "18446744073709551615");
    assert_eq!(same!(i64::MIN), "-9223372036854775808");
    assert_eq!(same!(f64::NAN), "null");
    assert_eq!(same!(f64::INFINITY), "null");
    assert_eq!(same!(f32::NEG_INFINITY), "null");
    assert_eq!(same!("text"), "\"text\"");
    assert_eq!(same!("q\"\n\u{1}"), "\"q\\\"\\n\\u0001\"");
    assert_eq!(same!('c'), "\"c\"");
    assert_eq!(same!(()), "null");
    assert_eq!(same!([]), "[]");
    assert_eq!(same!({}), "{}");
}

#[test]
fn arrays() {
    assert_eq!(same!([null]), "[null]");
    assert_eq!(same!([true]), "[true]");
    assert_eq!(same!([false]), "[false]");
    assert_eq!(same!([[]]), "[[]]");
    assert_eq!(same!([{}]), "[{}]");
    assert_eq!(same!([1]), "[1]");
    assert_eq!(same!([1,]), "[1]");
    assert_eq!(same!([null,]), "[null]");
    assert_eq!(same!([[],]), "[[]]");
    assert_eq!(same!([{},]), "[{}]");
    assert_eq!(same!([1, 2, 3]), "[1,2,3]");
    assert_eq!(same!([1, 2, 3,]), "[1,2,3]");
    assert_eq!(same!([null, true, false]), "[null,true,false]");
    assert_eq!(same!([[], [[]], {}, [{}]]), "[[],[[]],{},[{}]]");
    assert_eq!(
        same!([1 + 2, null, "a".len(), true, {"k": [false]}, -1, [1.5, "x"], false, add(1, 2)]),
        "[3,null,1,true,{\"k\":[false]},-1,[1.5,\"x\"],false,3]"
    );
    assert_eq!(
        same!([-1, -2.5, !true, 1 < 2, 2 * (3 + 4), 7 % 4, 1i64 << 40]),
        "[-1,-2.5,false,true,14,3,1099511627776]"
    );
    assert_eq!(same!([[[[[[[[1]]]]]]]]), "[[[[[[[[1]]]]]]]]");
}

#[test]
fn objects() {
    assert_eq!(same!({"a": null}), "{\"a\":null}");
    assert_eq!(same!({"a": true}), "{\"a\":true}");
    assert_eq!(same!({"a": false}), "{\"a\":false}");
    assert_eq!(same!({"a": []}), "{\"a\":[]}");
    assert_eq!(same!({"a": {}}), "{\"a\":{}}");
    assert_eq!(same!({"a": 1}), "{\"a\":1}");
    assert_eq!(same!({"a": null,}), "{\"a\":null}");
    assert_eq!(same!({"a": true,}), "{\"a\":true}");
    assert_eq!(same!({"a": false,}), "{\"a\":false}");
    assert_eq!(same!({"a": [1],}), "{\"a\":[1]}");
    assert_eq!(same!({"a": {"b": 1},}), "{\"a\":{\"b\":1}}");
    assert_eq!(same!({"a": 1 + 1,}), "{\"a\":2}");
    assert_eq!(
        same!({"a": null, "b": true, "c": false, "d": [], "e": {}, "f": 1 + 1, "g": "x"}),
        "{\"a\":null,\"b\":true,\"c\":false,\"d\":[],\"e\":{},\"f\":2,\"g\":\"x\"}"
    );
    assert_eq!(
        same!({
            "a": {
                "b": {
                    "c": [1, {"d": null}],
                },
            },
            "e": [],
        }),
        "{\"a\":{\"b\":{\"c\":[1,{\"d\":null}]}},\"e\":[]}"
    );
    // Of two entries with one key, the first keeps its place and the second
    // gives the value.
    assert_eq!(same!({"a": 1, "b": 2, "a": 3}), "{\"a\":3,\"b\":2}");
    assert_eq!(
        same!({"": 0, "a\"b": 1, "é😀": 2}),
        "{\"\":0,\"a\\\"b\":1,\"é😀\":2}"
    );
}

#[cfg(feature = "preserve_order")]
#[test]
fn objects_keep_the_order_they_are_written_in() {
    assert_eq!(
        same!({"zebra": 1, "apple": {"m": 1, "b": 2}, "mango": [{"y": 1, "x": 2}], "apple": 0}),
        "{\"zebra\":1,\"apple\":0,\"mango\":[{\"y\":1,\"x\":2}]}"
    );
}

#[test]
fn keys() {
    let name = "variable";
    let owned = String::from("owned");
    let point = Point {
        x: 1,
        label: "field".to_string(),
    };
    let pair = ("first", 2);
    assert_eq!(same!({ name: 1 }), "{\"variable\":1}");
    assert_eq!(same!({ KEY: 1 }), "{\"constant\":1}");
    assert_eq!(same!({ owned.clone(): 1 }), "{\"owned\":1}");
    assert_eq!(same!({ &owned: 1 }), "{\"owned\":1}");
    assert_eq!(same!({ owned.as_str(): 1 }), "{\"owned\":1}");
    assert_eq!(same!({ point.label.clone(): point.x }), "{\"field\":1}");
    assert_eq!(same!({ pair.0: pair.1 }), "{\"first\":2}");
    assert_eq!(same!({ format!("k{}", 1): 1 }), "{\"k1\":1}");
    assert_eq!(same!({ "abc".replace("a", "b"): 1 }), "{\"bbc\":1}");
    assert_eq!(
        same!({ name.to_uppercase(): [name] }),
        "{\"VARIABLE\":[\"variable\"]}"
    );
    assert_eq!(same!({ 'c': 1 }), "{\"c\":1}");
    assert_eq!(same!({ (name): 1 }), "{\"variable\":1}");
    assert_eq!(
        same!({ (format!("{}{}", name, 1)): 1 }),
        "{\"variable1\":1}"
    );
    assert_eq!(same!({ (owned.clone() + "!"): null }), "{\"owned!\":null}");
    assert_eq!(
        same!({ (if point.x > 0 { "positive" } else { "negative" }): true }),
        "{\"positive\":true}"
    );
    assert_eq!(same!({ Cow::Borrowed("cow"): 1 }), "{\"cow\":1}");
    assert_eq!(
        same!({ name: 1, owned.clone(): 2, "literal": 3, }),
        "{\"variable\":1,\"owned\":2,\"literal\":3}".replace(
            "{\"variable\":1,\"owned\":2,\"literal\":3}",
            if cfg!(feature = "preserve_order") {
                "{\"variable\":1,\"owned\":2,\"literal\":3}"
            } else {
                "{\"literal\":3,\"owned\":2,\"variable\":1}"
            }
        )
    );
    // Nothing was moved.
    assert_eq!(owned, "owned");
    assert_eq!(point.label, "field");
}

#[test]
fn expressions() {
    let text = "hello";
    let owned = String::from("owned");
    let reference = &owned;
    let double = &reference;
    let n = 2.5f64;
    let count = 7usize;
    let signed = -9i64;
    let flag = true;
    let some: Option<String> = Some("some".to_string());
    let none: Option<&str> = text.strip_prefix("absent");
    let numbers = vec![1, 2, 3];
    let words = vec!["a".to_string(), "b".to_string()];
    let floats = vec![Some(1.5), None, Some(f64::NAN)];
    let grid = vec![vec![1u8, 2], vec![], vec![3]];
    let bytes = b"caf\xc3\xa9 \xff";
    let units: Vec<u16> = "h€😀".encode_utf16().collect();
    let units: &[u16] = &units;
    let point = Point {
        x: 3,
        label: "p".to_string(),
    };
    let pair = (1.5, "second");
    let boxed = Box::new(5);
    let cow: Cow<'_, str> = Cow::Owned("moo".to_string());

    assert_eq!(same!(text), "\"hello\"");
    assert_eq!(same!(owned), "\"owned\"");
    assert_eq!(same!(reference), "\"owned\"");
    assert_eq!(same!(double), "\"owned\"");
    assert_eq!(same!(&text), "\"hello\"");
    assert_eq!(same!(&&owned), "\"owned\"");
    assert_eq!(same!(n), "2.5");
    assert_eq!(same!(count), "7");
    assert_eq!(same!(signed), "-9");
    assert_eq!(same!(flag), "true");
    assert_eq!(same!(some), "\"some\"");
    assert_eq!(same!(none), "null");
    assert_eq!(same!(numbers), "[1,2,3]");
    assert_eq!(same!(words), "[\"a\",\"b\"]");
    assert_eq!(same!(floats), "[1.5,null,null]");
    assert_eq!(same!(grid), "[[1,2],[],[3]]");
    assert_eq!(same!(units), "[104,8364,55357,56832]");
    assert_eq!(same!(cow), "\"moo\"");
    assert_eq!(same!(*boxed), "5");
    assert_eq!(same!(&numbers[1..]), "[2,3]");
    assert_eq!(same!(&text[..2]), "\"he\"");
    assert_eq!(same!(text.to_uppercase()), "\"HELLO\"");
    assert_eq!(same!(numbers.len()), "3");
    assert_eq!(same!(numbers[0]), "1");
    assert_eq!(same!(point.x), "3");
    assert_eq!(same!(pair.0), "1.5");
    assert_eq!(same!(pair.1), "\"second\"");
    assert_eq!(same!(add(1, 2)), "3");
    assert_eq!(same!(signed as f64), "-9.0");
    assert_eq!(same!(n as i64), "2");
    assert_eq!(same!(count.to_string()), "\"7\"");
    assert_eq!(same!(format!("{}-{}", 1, 2)), "\"1-2\"");
    assert_eq!(
        same!(numbers.iter().map(|x| x * 2).collect::<Vec<i32>>()),
        "[2,4,6]"
    );
    assert_eq!(same!(String::from_utf8_lossy(bytes)), "\"café \u{fffd}\"");
    assert_eq!(
        same!(some.clone().unwrap_or_else(|| "else".to_string())),
        "\"some\""
    );
    assert_eq!(same!(none.unwrap_or("else")), "\"else\"");
    assert_eq!(
        same!(if n > 0.0 { "Infinity" } else { "-Infinity" }),
        "\"Infinity\""
    );
    assert_eq!(
        same!(match count {
            7 => "seven",
            _ => "other",
        }),
        "\"seven\""
    );
    assert_eq!(same!(Some(Some(1.5))), "1.5");
    assert_eq!(same!(None::<Vec<String>>), "null");

    // The same kinds inside an array and an object, where the macro reads them
    // token by token.
    assert_eq!(
        same!([
            text, owned, reference, n, count, signed, flag, some, none, numbers, words
        ]),
        "[\"hello\",\"owned\",\"owned\",2.5,7,-9,true,\"some\",null,[1,2,3],[\"a\",\"b\"]]"
    );
    assert_eq!(
        same!([
            &numbers[1..],
            &text[..2],
            text.to_uppercase(),
            numbers.len(),
            point.x,
            pair.1,
            add(1, 2),
            signed as f64,
            format!("{}-{}", 1, 2),
            String::from_utf8_lossy(bytes),
            if n > 0.0 { "Infinity" } else { "-Infinity" },
            units,
            cow,
            *boxed
        ]),
        "[[2,3],\"he\",\"HELLO\",3,3,\"second\",3,-9.0,\"1-2\",\"café \u{fffd}\",\"Infinity\",[104,8364,55357,56832],\"moo\",5]"
    );
    let expected = if cfg!(feature = "preserve_order") {
        "{\"$utf16\":[104,8364,55357,56832],\"text\":\"hello\",\"owned\":\"owned\",\"n\":2.5,\"words\":2,\"status\":3,\"body\":\"café \u{fffd}\",\"path\":\"he\",\"sign\":\"Infinity\",\"list\":[1,2,3],\"grid\":[[1,2],[],[3]],\"some\":\"some\",\"none\":null,\"sum\":3,\"next\":-8,\"len\":3,\"cow\":\"moo\"}"
    } else {
        "{\"$utf16\":[104,8364,55357,56832],\"body\":\"café \u{fffd}\",\"cow\":\"moo\",\"grid\":[[1,2],[],[3]],\"len\":3,\"list\":[1,2,3],\"n\":2.5,\"next\":-8,\"none\":null,\"owned\":\"owned\",\"path\":\"he\",\"sign\":\"Infinity\",\"some\":\"some\",\"status\":3,\"sum\":3,\"text\":\"hello\",\"words\":2}"
    };
    assert_eq!(
        same!({
            "$utf16": units,
            "text": text,
            "owned": owned,
            "n": n,
            "words": words.len(),
            "status": point.x,
            "body": String::from_utf8_lossy(bytes),
            "path": &text[..2],
            "sign": if n > 0.0 { "Infinity" } else { "-Infinity" },
            "list": numbers,
            "grid": grid,
            "some": some,
            "none": none,
            "sum": add(1, 2),
            "next": signed + 1,
            "len": numbers.len(),
            "cow": cow
        }),
        expected
    );

    // Everything was only borrowed.
    assert_eq!(owned, "owned");
    assert_eq!(numbers, [1, 2, 3]);
    assert_eq!(words.len(), 2);
    assert_eq!(some.as_deref(), Some("some"));
    assert_eq!(cow, "moo");
    assert_eq!(grid.len(), 3);
}

#[test]
fn a_long_object() {
    // Both macros read the entries one by one, and each entry costs some of the
    // compiler's limit on how deep a macro may go (128 unless the crate says
    // otherwise). The real macro has room for these thirty-six entries and not for
    // forty.
    let text = same!({
        "k00": 0, "k01": 1, "k02": 2, "k03": 3, "k04": 4, "k05": 5, "k06": 6, "k07": 7,
        "k08": 8, "k09": 9, "k10": 10, "k11": 11, "k12": 12, "k13": 13, "k14": 14, "k15": 15,
        "k16": 16, "k17": 17, "k18": 18, "k19": 19, "k20": 20, "k21": 21, "k22": 22, "k23": 23,
        "k24": 24, "k25": 25, "k26": 26, "k27": 27, "k28": 28, "k29": 29, "k30": 30, "k31": 31,
        "k32": 32, "k33": 33, "k34": [34], "k35": {"k": 35}
    });
    assert!(text.starts_with("{\"k00\":0,\"k01\":1,"));
    assert!(text.ends_with(",\"k34\":[34],\"k35\":{\"k\":35}}"));
    // The stand-in has room for more: here are forty-eight.
    let longer = serde_json::json!({
        "k00": 0, "k01": 1, "k02": 2, "k03": 3, "k04": 4, "k05": 5, "k06": 6, "k07": 7,
        "k08": 8, "k09": 9, "k10": 10, "k11": 11, "k12": 12, "k13": 13, "k14": 14, "k15": 15,
        "k16": 16, "k17": 17, "k18": 18, "k19": 19, "k20": 20, "k21": 21, "k22": 22, "k23": 23,
        "k24": 24, "k25": 25, "k26": 26, "k27": 27, "k28": 28, "k29": 29, "k30": 30, "k31": 31,
        "k32": 32, "k33": 33, "k34": 34, "k35": 35, "k36": 36, "k37": 37, "k38": 38, "k39": 39,
        "k40": 40, "k41": 41, "k42": 42, "k43": 43, "k44": 44, "k45": 45, "k46": [46], "k47": {"k": 47}
    });
    assert_eq!(longer.as_object().map(|object| object.len()), Some(48));
    assert_eq!(longer["k47"]["k"], 47);
    assert_eq!(longer["k21"], 21);
    let list = same!([
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, null, true, [60], {"k": 61}
    ]);
    assert!(list.ends_with(",59,null,true,[60],{\"k\":61}]"));
}

// The same code for both crates, for what can't be written once for both: values
// of the crate's own types inside the macro.
macro_rules! with_own_types {
    () => {{
        use krate::{Map, Number, Value, json};
        fn make(text: &str) -> Value {
            json!({ "made": text })
        }
        let inner = json!({"deep": [1, 2]});
        let list: Vec<Value> = vec![json!(1), json!("two"), Value::Null];
        let mut map = Map::new();
        map.insert("m".to_string(), json!(true));
        let option: Option<Value> = Some(json!([]));
        let reference = &inner;
        let number = Number::from(3);
        let built = json!({
            "again": inner,
            "by reference": reference,
            "call": make("x"),
            "entries": [map.len(), list.len()],
            "inner": inner,
            "list": list,
            "map": map,
            "nested": [inner, {"k": inner}, [make("y")]],
            "none": None::<Value>,
            "number": number,
            "option": option,
            "slice": &list[1..],
            "variant": Value::String("s".into())
        });
        // Nothing was moved: all of it is still here.
        let again = json!([inner, list, map, option, number]);
        let top = json!(inner);
        let direct = json!(make("z"));
        format!("{built}\n{again}\n{top}\n{direct}\n{built:#?}")
    }};
}

#[test]
fn values_inside_the_macro() {
    let mine = {
        use serde_json as krate;
        with_own_types!()
    };
    let theirs = {
        use real as krate;
        with_own_types!()
    };
    assert_eq!(mine, theirs);
    assert!(mine.starts_with(
        "{\"again\":{\"deep\":[1,2]},\"by reference\":{\"deep\":[1,2]},\"call\":{\"made\":\"x\"},\"entries\":[1,3],\"inner\":{\"deep\":[1,2]},\"list\":[1,\"two\",null],\"map\":{\"m\":true},\"nested\":[{\"deep\":[1,2]},{\"k\":{\"deep\":[1,2]}},[{\"made\":\"y\"}]],\"none\":null,\"number\":3,\"option\":[],\"slice\":[\"two\",null],\"variant\":\"s\"}\n\
         [{\"deep\":[1,2]},[1,\"two\",null],{\"m\":true},[],3]\n\
         {\"deep\":[1,2]}\n\
         {\"made\":\"z\"}\n"
    ));
}

// Keys and values are evaluated once each, in the order in which they are written.
macro_rules! in_order {
    () => {{
        use krate::json;
        let log = RefCell::new(Vec::new());
        let note = |name: &str| {
            log.borrow_mut().push(name.to_string());
            name.to_string()
        };
        let value = json!([
            note("a"),
            { note("k1"): note("v1"), note("k2"): [note("v2"), note("v3")], note("k3"): { note("k4"): note("v4") } },
            note("z")
        ]);
        format!("{value} {:?}", log.borrow())
    }};
}

#[test]
fn everything_is_evaluated_once_and_in_order() {
    let mine = {
        use serde_json as krate;
        in_order!()
    };
    let theirs = {
        use real as krate;
        in_order!()
    };
    assert_eq!(mine, theirs);
    assert_eq!(
        mine,
        "[\"a\",{\"k1\":\"v1\",\"k2\":[\"v2\",\"v3\"],\"k3\":{\"k4\":\"v4\"}},\"z\"] \
         [\"a\", \"k1\", \"v1\", \"k2\", \"v2\", \"v3\", \"k3\", \"k4\", \"v4\", \"z\"]"
    );
}

#[test]
fn the_macro_works_by_its_full_path_and_in_any_place() {
    // No `use`: only the crate's name.
    let value = serde_json::json!({ "a": [1, serde_json::json!(null)] });
    assert_eq!(value.to_string(), "{\"a\":[1,null]}");
    // As an argument, in a `match`, in a closure and in a constant-free function.
    fn build(n: i64) -> serde_json::Value {
        serde_json::json!({ "n": n })
    }
    let values: Vec<serde_json::Value> = (0..3).map(|n| serde_json::json!([n, build(n)])).collect();
    assert_eq!(
        serde_json::Value::Array(values).to_string(),
        "[[0,{\"n\":0}],[1,{\"n\":1}],[2,{\"n\":2}]]"
    );
    let result: Result<serde_json::Value, String> = Ok(serde_json::json!(1));
    assert_eq!(result, Ok(serde_json::json!(1)));
    let mut map = serde_json::Map::new();
    *map.entry("count").or_insert(serde_json::json!(0)) = serde_json::json!(1);
    assert_eq!(
        serde_json::json!({ "headers": map }).to_string(),
        "{\"headers\":{\"count\":1}}"
    );
}
