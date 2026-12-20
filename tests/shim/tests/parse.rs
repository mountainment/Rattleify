//! Reading and writing JSON text: the stand-in against the real crate.
//!
//! Every text goes to both parsers. Both have to accept it, and then both printers
//! have to write the same compact and indented text. Or both have to refuse it, with
//! the same message at the same line and column.

use serde_json::Value;

/// What both crates make of `text`: `true` if both accept it, and `false` if both
/// refuse it. Panics if they differ in that, in what they print or in the error.
fn same(text: &str) -> bool {
    let mine = serde_json::from_str::<Value>(text);
    let theirs = real::from_str::<real::Value>(text);
    match (mine, theirs) {
        (Ok(mine), Ok(theirs)) => {
            let theirs = in_my_order(theirs);
            let compact = serde_json::to_string(&mine).unwrap();
            let pretty = serde_json::to_string_pretty(&mine).unwrap();
            assert_eq!(compact, real::to_string(&theirs).unwrap(), "{text:?}");
            assert_eq!(pretty, real::to_string_pretty(&theirs).unwrap(), "{text:?}");
            assert_eq!(mine.to_string(), theirs.to_string(), "{text:?}");
            assert_eq!(format!("{mine:#}"), format!("{theirs:#}"), "{text:?}");
            assert_eq!(format!("{mine:?}"), format!("{theirs:?}"), "{text:?}");
            // What was printed reads back as the same value.
            let again: Value = serde_json::from_str(&compact).unwrap();
            assert_eq!(again, mine, "{text:?}");
            assert_eq!(serde_json::to_string(&again).unwrap(), compact, "{text:?}");
            let again: Value = serde_json::from_str(&pretty).unwrap();
            assert_eq!(again, mine, "{text:?}");
            true
        }
        (Err(mine), Err(theirs)) => {
            assert_eq!(mine.to_string(), theirs.to_string(), "{text:?}");
            assert_eq!(format!("{mine:?}"), format!("{theirs:?}"), "{text:?}");
            assert_eq!(mine.line(), theirs.line(), "{text:?}");
            assert_eq!(mine.column(), theirs.column(), "{text:?}");
            assert_eq!(mine.is_syntax(), theirs.is_syntax(), "{text:?}");
            assert_eq!(mine.is_eof(), theirs.is_eof(), "{text:?}");
            assert_eq!(mine.is_data(), theirs.is_data(), "{text:?}");
            assert_eq!(mine.is_io(), theirs.is_io(), "{text:?}");
            false
        }
        (Ok(mine), Err(theirs)) => {
            panic!("{text:?}: the stand-in reads {mine}, the real crate says {theirs}")
        }
        (Err(mine), Ok(theirs)) => {
            panic!("{text:?}: the stand-in says {mine}, the real crate reads {theirs}")
        }
    }
}

/// The real value with its objects in the order that the stand-in keeps them: as
/// they are with `preserve_order`, and sorted by key without it.
fn in_my_order(value: real::Value) -> real::Value {
    #[cfg(not(feature = "preserve_order"))]
    let value = {
        let mut value = value;
        value.sort_all_objects();
        value
    };
    value
}

fn nested(open: &str, close: &str, depth: usize) -> String {
    let mut text = String::new();
    for _ in 0..depth {
        text.push_str(open);
    }
    for _ in 0..depth {
        text.push_str(close);
    }
    text
}

const VALID: &[&str] = &[
    // The three names.
    "null",
    "true",
    "false",
    " null ",
    "\t\n\r true\r\n",
    // Integers, and where they stop being integers.
    "0",
    "-0",
    "1",
    "-1",
    "10",
    "123456789",
    "9007199254740993",
    "9223372036854775807",
    "9223372036854775808",
    "18446744073709551615",
    "18446744073709551616",
    "-9223372036854775808",
    "-9223372036854775809",
    "-18446744073709551615",
    "123456789012345678901234567890",
    "-123456789012345678901234567890",
    // Floats.
    "0.0",
    "-0.0",
    "0.5",
    "1.0",
    "0.1",
    "1.5e3",
    "1E5",
    "1e+5",
    "1e-5",
    "1e-6",
    "1e-7",
    "1e15",
    "1e16",
    "1e21",
    "1e22",
    "0.1e1",
    "0.00001",
    "0.000001",
    "100000000000000000000.0",
    "9007199254740993.0",
    "0.30000000000000004",
    "1.0000000000000002",
    // Halfway between two floats, and just past it.
    "1.00000000000000011102230246251565404236316680908203125",
    "1.00000000000000011102230246251565404236316680908203126",
    "2.2250738585072014e-308",
    "2.2250738585072011e-308",
    "5e-324",
    "4.9e-324",
    "2.5e-324",
    "2.4e-324",
    "1e-400",
    "-1e-400",
    "1.7976931348623157e308",
    "1.7976931348623158e308",
    "-1.7976931348623157e308",
    "123456789012345678901234567890e-10",
    "123456789012345678901234567890.123456789e+5",
    "0.000000000000000000000000000000000000001234567890123456789012345",
    // Zero with an exponent of any size.
    "0e0",
    "0e999999999999999999999",
    "-0e99999999999",
    "0.0e-99999999999",
    "0.000e+99999999999999",
    "0e2147483648",
    "1e-99999999999999999999",
    "-1e-2147483648",
    // Strings.
    r#""""#,
    r#""a""#,
    r#""hello world""#,
    r#""\u0041""#,
    r#""\u00e9""#,
    r#""\u00E9""#,
    r#""\ud83d\ude00""#,
    r#""\uD83D\uDE00""#,
    r#""\udbff\udfff""#,
    r#""\ud800\udc00""#,
    r#""\"\\\/\b\f\n\r\t""#,
    r#""\u0000""#,
    r#""\u001f""#,
    r#""\u007f""#,
    r#""\u2028\u2029""#,
    r#""\uffff""#,
    r#""\ud7ff""#,
    r#""\ue000""#,
    "\"é😀中\"",
    "\"\u{7f}\u{80}\u{2028}\"",
    r#""/""#,
    // Arrays.
    "[]",
    "[ ]",
    "[1]",
    "[1,2,3]",
    "[ 1 , 2 ]",
    "[[],[[]],{}]",
    r#"[null,true,false,"x",1.5,{"a":[]}]"#,
    "[\n1,\n2\n]",
    // Objects.
    "{}",
    "{ }",
    r#"{"a":1}"#,
    r#"{"b":1,"a":2}"#,
    r#"{"a":1,"a":2}"#,
    r#"{"a":1,"b":2,"a":3}"#,
    r#"{"b":1,"a":2,"b":3,"c":4,"a":5}"#,
    r#"{"":0}"#,
    r#"{"a":{"b":{"c":null}}}"#,
    r#"{"é":"😀"}"#,
    r#"{ "a" : 1 , "b" : [ ] }"#,
    "{\r\n\t\"a\": [\r\n\t\t1\r\n\t]\r\n}",
    r#"{"a\nb":"c\td","\u0041":"A"}"#,
    r#"{"A":1,"\u0041":2}"#,
];

const INVALID: &[&str] = &[
    // Nothing.
    "",
    " ",
    "\n",
    "\n\n  ",
    // Names that are cut short, too long or misspelled.
    "n",
    "t",
    "f",
    "nul",
    "nulx",
    "nulll",
    "NULL",
    "Null",
    "nil",
    "tru",
    "truee",
    "True",
    "fals",
    "falsey",
    "undefined",
    // Numbers.
    "01",
    "-01",
    "00",
    "-00",
    "1.",
    "0.",
    "2.",
    "1.e5",
    "1.x",
    ".5",
    "-.5",
    "+1",
    "-",
    "-x",
    "--1",
    "- 1",
    "0x10",
    "1e",
    "1e+",
    "1e-",
    "0e",
    "0e+",
    "1ex",
    "1e+x",
    "1e5.5",
    "1.5.5",
    "1 .5",
    "1_000",
    "1,",
    "Infinity",
    "-Infinity",
    "NaN",
    "\u{661}",
    "1e400",
    "-1e400",
    "1e309",
    "1.7976931348623159e308",
    "1e99999999999999999999",
    "-1e99999999999999999999",
    "1e2147483647",
    "1e2147483648",
    "0.1e2147483648",
    "0.001e99999999999",
    "123456789012345678901234567890.",
    "123456789012345678901234567890.x",
    "123456789012345678901234567890e",
    "123456789012345678901234567890e+",
    "123456789012345678901234567890ex",
    "123456789012345678901234567890e99999999999",
    "123456789012345678901234567890e400",
    "0.000000000000000000000000000000000000001e2147483648",
    // Strings.
    r#"""#,
    r#""abc"#,
    r#""\"#,
    r#""\""#,
    r#""\x""#,
    r#""\a""#,
    r#""\'""#,
    r#""\0""#,
    r#""\U0041""#,
    r#""\u""#,
    r#""\u1""#,
    r#""\u12""#,
    r#""\u123""#,
    r#""\u12g4""#,
    r#""\uzzzz""#,
    r#""\u"#,
    r#""\u00"#,
    r#""\u0041"#,
    "\"\\u00é9\"",
    r#""\ud800""#,
    r#""\ud800x""#,
    r#""\ud800\n""#,
    r#""\ud800\u0041""#,
    r#""\ud800\ud800""#,
    r#""\udc00""#,
    r#""\udfff""#,
    r#""\udc00\ud800""#,
    r#""\ud800"#,
    r#""\ud800\"#,
    r#""\ud800\u"#,
    r#""\ud800\udc0"#,
    r#""\ud83d\ude0g""#,
    r#""\ud83d\u""#,
    "\"\t\"",
    "\"a\nb\"",
    "\"\r\"",
    "\"\u{0}\"",
    "\"\u{1f}\"",
    "\"abc\u{1}",
    "'single'",
    r#""a" "b""#,
    r#""a"x"#,
    // Arrays.
    "[",
    "[ ",
    "[1",
    "[1,",
    "[1 ,",
    "[1,]",
    "[1, ]",
    "[,]",
    "[,1]",
    "[1 2]",
    "[1,,2]",
    "[1:2]",
    "]",
    "[]]",
    "[1}",
    "[\"a\"",
    "[1,2",
    "[[]",
    "[1,[2,]]",
    "[nul]",
    "[1e]",
    "[\"a]",
    // Objects.
    "{",
    "{ ",
    r#"{"a""#,
    r#"{"a":"#,
    r#"{"a":1"#,
    r#"{"a":1,"#,
    r#"{"a":1 ,"#,
    r#"{"a":1,}"#,
    r#"{"a":1, }"#,
    "{,}",
    "{a:1}",
    "{1:1}",
    "{null:1}",
    "{[]:1}",
    r#"{"a" 1}"#,
    r#"{"a":1 "b":2}"#,
    r#"{"a":1,,"b":2}"#,
    r#"{"a"}"#,
    r#"{"a":}"#,
    r#"{"a":1]"#,
    r#"{"a":1,b:2}"#,
    r#"{"a":1, 2}"#,
    r#"{"a":1,"b"}"#,
    r#"{"a":1;"b":2}"#,
    r#"{"a"::1}"#,
    r#"{"a"=1}"#,
    r#"{"a":1,"b":}"#,
    r#"{"a\"#,
    r#"{"a\u12":1}"#,
    "{'a':1}",
    "}",
    "{}}",
    // Something after the value.
    "1 2",
    "null null",
    "[] []",
    "{} x",
    "true false",
    "nullx",
    "[1] ,",
    "1\n2",
    "0 0",
    // Not JSON at all.
    "\u{feff}1",
    "\u{feff}",
    "/* c */ 1",
    "// c\n1",
    "[1, /* c */ 2]",
    "#",
    "\u{a0}1",
    "\u{b}1",
    "\u{c}1",
    "1\u{0}",
    "\u{0}",
    "<a>",
    "é",
    // On a later line, for the line and the column.
    "{\n  \"a\": 1,\n  \"b\": \n}",
    "[\n  1,\n  2,\n]",
    "[\r\n  1,\r\n  tru\r\n]",
    "\n\n\n   x",
    "{\n\"a\": \"line\nbreak\"}",
];

#[test]
fn valid_texts_read_and_print_the_same() {
    for text in VALID {
        assert!(same(text), "{text:?} should be accepted");
    }
}

#[test]
fn invalid_texts_are_refused_the_same() {
    for text in INVALID {
        assert!(!same(text), "{text:?} should be refused");
    }
}

// What a few texts are read and printed as, so that the comparison above is not
// two wrongs that agree.
#[test]
fn a_few_fixed_results() {
    let cases = [
        ("-0", "-0.0"),
        ("1E5", "100000.0"),
        ("18446744073709551616", "1.8446744073709552e+19"),
        ("-9223372036854775809", "-9.223372036854776e+18"),
        ("1e-400", "0.0"),
        (r#""\ud83d\ude00\u00e9\u001f\/""#, "\"😀é\\u001f/\""),
        (r#" { "b" : [ 1 , 2.50 ] , "a" : { } } "#, {
            if cfg!(feature = "preserve_order") {
                r#"{"b":[1,2.5],"a":{}}"#
            } else {
                r#"{"a":{},"b":[1,2.5]}"#
            }
        }),
    ];
    for (text, printed) in cases {
        let value: Value = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_string(&value).unwrap(), printed, "{text:?}");
    }
    let value: Value = serde_json::from_str(r#"{"a":[1,{"b":null}],"c":[],"d":{}}"#).unwrap();
    assert_eq!(
        serde_json::to_string_pretty(&value).unwrap(),
        "{\n  \"a\": [\n    1,\n    {\n      \"b\": null\n    }\n  ],\n  \"c\": [],\n  \"d\": {}\n}"
    );
    let error = serde_json::from_str::<Value>("[1,\n 2,]").unwrap_err();
    assert_eq!(error.to_string(), "trailing comma at line 2 column 4");
    assert_eq!(
        format!("{error:?}"),
        "Error(\"trailing comma\", line: 2, column: 4)"
    );
    assert_eq!((error.line(), error.column()), (2, 4));
    assert!(error.is_syntax());
    assert_eq!(error.classify(), serde_json::error::Category::Syntax);
    let error = serde_json::from_str::<Value>("[1").unwrap_err();
    assert!(error.is_eof());
    assert_eq!(error.classify(), serde_json::error::Category::Eof);
}

#[test]
fn nesting_stops_at_the_same_depth() {
    // 127 arrays or objects inside each other are read, and 128 are not.
    assert!(same(&nested("[", "]", 1)));
    assert!(same(&nested("[", "]", 126)));
    assert!(same(&nested("[", "]", 127)));
    assert!(!same(&nested("[", "]", 128)));
    assert!(!same(&nested("[", "]", 129)));
    assert!(same(&nested("{\"a\":", "}", 127).replace(":}", ":1}")));
    assert!(!same(&nested("{\"a\":", "}", 128).replace(":}", ":1}")));
    assert!(same(&nested("[{\"k\":", "}]", 63).replace(":}", ":0}")));
    assert!(!same(&nested("[{\"k\":", "}]", 64).replace(":}", ":0}")));
    // A closed array doesn't count: many side by side are fine.
    let mut wide = String::from("[");
    for _ in 0..500 {
        wide.push_str(&nested("[", "]", 126));
        wide.push(',');
    }
    wide.push_str("0]");
    assert!(same(&wide));
    // Unclosed, and far past the limit: refused, and not a stack overflow.
    assert!(!same(&"[".repeat(1000)));
    assert!(!same(&"[".repeat(200_000)));
    assert!(!same(&"{\"a\":".repeat(200_000)));
    assert!(!same(&nested("[", "]", 100_000)));
}

#[test]
fn hostile_numbers_dont_overflow() {
    assert!(same(&"9".repeat(300)));
    assert!(!same(&"9".repeat(5_000)));
    assert!(same(&format!("0.{}1", "0".repeat(5_000))));
    assert!(same(&format!("{}.{}", "1".repeat(300), "7".repeat(4_000))));
    assert!(!same(&format!("{}.{}", "1".repeat(400), "7".repeat(4_000))));
    assert!(same(&format!("1{}e-5000", "0".repeat(5_000))));
    assert!(!same(&format!("1e{}", "9".repeat(5_000))));
    assert!(same(&format!("1e-{}", "9".repeat(5_000))));
    assert!(same(&format!("0e{}", "9".repeat(5_000))));
    assert!(same(&format!("-0.000e+{}", "9".repeat(5_000))));
    assert!(same(&format!(
        "0.{}e{}",
        "0".repeat(3_000),
        "9".repeat(3_000)
    )));
    assert!(!same(&format!("1e+{}x", "9".repeat(100))));
}

/// A xorshift generator, so that every run makes the same texts.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }

    fn digits(&mut self, out: &mut String, count: usize) {
        for _ in 0..count {
            out.push((b'0' + self.below(10) as u8) as char);
        }
    }
}

fn random_space(random: &mut Random, out: &mut String) {
    while random.chance(15) {
        out.push_str(random.pick(&[" ", " ", "\n", "\t", "\r\n", "  "]));
    }
}

fn random_number(random: &mut Random, out: &mut String) {
    if random.chance(40) {
        out.push('-');
    }
    match random.below(10) {
        0 => out.push('0'),
        1 | 2 => out.push_str(&random.below(1000).to_string()),
        3 => out.push_str(random.pick(&[
            "9223372036854775807",
            "9223372036854775808",
            "9223372036854775809",
            "18446744073709551615",
            "18446744073709551616",
            "9007199254740992",
            "9007199254740993",
            "4294967296",
            "1000000000000000",
            "10000000000000000",
            "100000000000000000000",
            "1000000000000000000000",
        ])),
        4 => {
            // A whole number of up to 40 digits.
            out.push((b'1' + random.below(9) as u8) as char);
            let count = random.below(40);
            random.digits(out, count);
        }
        _ => {
            // A whole part, and a fraction, an exponent or both.
            if random.chance(40) {
                out.push('0');
            } else {
                out.push((b'1' + random.below(9) as u8) as char);
                let count = if random.chance(10) {
                    random.below(30)
                } else {
                    random.below(5)
                };
                random.digits(out, count);
            }
            let fraction = random.chance(70);
            if fraction {
                out.push('.');
                let count = 1 + if random.chance(10) {
                    random.below(40)
                } else {
                    random.below(8)
                };
                random.digits(out, count);
            }
            if !fraction || random.chance(40) {
                out.push_str(random.pick(&["e", "E"]));
                out.push_str(random.pick(&["", "", "+", "-", "-"]));
                let size = match random.below(4) {
                    0 => random.below(400),
                    1 => random.below(25),
                    _ => random.below(250),
                };
                // Stay below the largest float, whatever the digits are.
                let size = if out.ends_with('-') {
                    size
                } else {
                    size.min(250)
                };
                out.push_str(&size.to_string());
            }
        }
    }
}

fn random_string(random: &mut Random, out: &mut String) {
    out.push('"');
    if random.chance(30) {
        // A short one from a few, so that keys repeat.
        out.push_str(random.pick(&["a", "b", "c", "key", "", "k\\u0061"]));
    } else {
        for _ in 0..random.below(10) {
            match random.below(12) {
                0 => out.push_str(
                    random.pick(&["\\\"", "\\\\", "\\/", "\\b", "\\f", "\\n", "\\r", "\\t"]),
                ),
                1 => {
                    // Any escape that is not half of a pair.
                    let mut code = random.below(0x1_0000);
                    if (0xD800..=0xDFFF).contains(&code) {
                        code -= 0x1000;
                    }
                    if random.chance(50) {
                        out.push_str(&format!("\\u{code:04x}"));
                    } else {
                        out.push_str(&format!("\\u{code:04X}"));
                    }
                }
                2 => {
                    let high = 0xD800 + random.below(0x400);
                    let low = 0xDC00 + random.below(0x400);
                    out.push_str(&format!("\\u{high:04x}\\u{low:04X}"));
                }
                3 => out.push_str(random.pick(&[
                    "é",
                    "ß",
                    "中",
                    "😀",
                    "\u{7f}",
                    "\u{80}",
                    "\u{2028}",
                    "\u{ffff}",
                    "\u{10ffff}",
                ])),
                4 => out.push_str(random.pick(&["\\u0000", "\\u001f", "\\u0008", "\\u007F"])),
                5 => out.push(' '),
                _ => out.push((b'a' + random.below(26) as u8) as char),
            }
        }
    }
    out.push('"');
}

fn random_value(random: &mut Random, out: &mut String, depth: usize) {
    // Most documents are an array or an object, and nothing nests past six deep.
    let kind = if depth == 0 && random.chance(80) {
        7 + random.below(3)
    } else if depth >= 5 {
        random.below(7)
    } else {
        random.below(10)
    };
    let most = if depth == 0 { 12 } else { 5 };
    match kind {
        0 => out.push_str("null"),
        1 => out.push_str(random.pick(&["true", "false"])),
        2..=4 => random_number(random, out),
        5 | 6 => random_string(random, out),
        7 | 8 => {
            out.push('[');
            random_space(random, out);
            let count = random.below(most);
            for index in 0..count {
                if index > 0 {
                    out.push(',');
                    random_space(random, out);
                }
                random_value(random, out, depth + 1);
                random_space(random, out);
            }
            out.push(']');
        }
        _ => {
            out.push('{');
            random_space(random, out);
            let count = random.below(most);
            for index in 0..count {
                if index > 0 {
                    out.push(',');
                    random_space(random, out);
                }
                random_string(random, out);
                random_space(random, out);
                out.push(':');
                random_space(random, out);
                random_value(random, out, depth + 1);
                random_space(random, out);
            }
            out.push('}');
        }
    }
}

fn random_document(random: &mut Random) -> String {
    let mut text = String::new();
    random_space(random, &mut text);
    random_value(random, &mut text, 0);
    random_space(random, &mut text);
    text
}

#[test]
fn random_documents_round_trip_the_same() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut bytes = 0;
    for _ in 0..6_000 {
        let text = random_document(&mut random);
        bytes += text.len();
        assert!(same(&text), "{text:?} should be accepted");
    }
    // The generator does make documents of some size.
    assert!(bytes > 200_000, "only {bytes} bytes");
}

/// Changes a text in one place: drops, adds, replaces, swaps, repeats or cuts.
fn mutate(random: &mut Random, text: &str) -> String {
    const PIECES: &[&str] = &[
        "[", "]", "{", "}", "\"", ",", ":", "\\", " ", "\n", "0", "1", "9", ".", "e", "E", "+",
        "-", "u", "t", "n", "f", "a", "l", "s", "r", "\u{1}", "\t", "é", "\\u", "\\ud800",
        "\\udc00", "null", "true", "00", "1e999", "/", "'", "\u{0}", "d", "D", "x",
    ];
    let mut chars: Vec<char> = text.chars().collect();
    let at = random.below(chars.len() + 1);
    match random.below(7) {
        0 => {
            if at < chars.len() {
                chars.remove(at);
            }
        }
        1 | 2 => {
            let piece = random.pick(PIECES);
            for (offset, character) in piece.chars().enumerate() {
                chars.insert(at + offset, character);
            }
        }
        3 => {
            if at < chars.len() {
                let piece = random.pick(PIECES);
                chars[at] = piece.chars().next().unwrap();
            }
        }
        4 => {
            if at + 1 < chars.len() {
                chars.swap(at, at + 1);
            }
        }
        5 => {
            if at < chars.len() {
                let end = (at + 1 + random.below(6)).min(chars.len());
                let copy: Vec<char> = chars[at..end].to_vec();
                for (offset, character) in copy.into_iter().enumerate() {
                    chars.insert(at + offset, character);
                }
            }
        }
        _ => chars.truncate(at),
    }
    chars.into_iter().collect()
}

#[test]
fn mutated_documents_are_accepted_or_refused_the_same() {
    let mut random = Random(0x0123_4567_89AB_CDEF);
    let mut accepted = 0;
    let mut refused = 0;
    for _ in 0..4_000 {
        let text = random_document(&mut random);
        for _ in 0..5 {
            let mut changed = mutate(&mut random, &text);
            if random.chance(30) {
                changed = mutate(&mut random, &changed);
            }
            if same(&changed) {
                accepted += 1;
            } else {
                refused += 1;
            }
        }
    }
    // Both outcomes are well covered.
    assert!(accepted > 2_000, "only {accepted} accepted");
    assert!(refused > 2_000, "only {refused} refused");
}

#[test]
fn deep_values_print_without_recursion() {
    // The real printer calls itself for each level, so it gets a modest depth.
    let mut mine = Value::Null;
    let mut theirs = real::Value::Null;
    for level in 0..400 {
        if level % 2 == 0 {
            mine = Value::Array(vec![mine]);
            theirs = real::Value::Array(vec![theirs]);
        } else {
            let mut map = serde_json::Map::new();
            map.insert("k".to_string(), mine);
            mine = Value::Object(map);
            let mut map = real::Map::new();
            map.insert("k".to_string(), theirs);
            theirs = real::Value::Object(map);
        }
    }
    assert_eq!(
        serde_json::to_string(&mine).unwrap(),
        real::to_string(&theirs).unwrap()
    );
    assert_eq!(
        serde_json::to_string_pretty(&mine).unwrap(),
        real::to_string_pretty(&theirs).unwrap()
    );
    // The stand-in's keeps its own stack, so depth costs it nothing.
    let depth = 200_000;
    let mut deep = Value::from(7);
    for _ in 0..depth {
        deep = Value::Array(vec![deep]);
    }
    let text = deep.to_string();
    assert_eq!(text.len(), 2 * depth + 1);
    assert!(text.starts_with("[[[[") && text.ends_with("]]]]"));
    // Dropping such a value does recurse, as it does for the real crate's.
    std::mem::forget(deep);
}
