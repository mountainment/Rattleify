//! Numbers: how they print, read and compare. The stand-in against the real crate.

// The real `to_string` takes `&T`, so that is how a port calls it. The stand-in's
// takes `T`, and these tests call it the port's way.
#![allow(clippy::needless_borrows_for_generic_args)]
// Some floats here are written with every digit that they have, to show that they
// sit exactly in the middle of two shorter texts.
#![allow(clippy::excessive_precision)]

use serde_json::Value;

/// A xorshift generator, so that every run makes the same numbers.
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

    fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }
}

/// Checks that both crates print a float the same, and that the stand-in reads
/// its own text back as the same float.
fn same_float(x: f64) {
    let mine = serde_json::Number::from_f64(x);
    let theirs = real::Number::from_f64(x);
    let (mine, theirs) = match (mine, theirs) {
        (Some(mine), Some(theirs)) => (mine, theirs),
        (None, None) => {
            assert!(!x.is_finite());
            return;
        }
        _ => panic!("only one crate takes {x:e}"),
    };
    let text = mine.to_string();
    assert_eq!(text, theirs.to_string(), "{x:e}, bits {:#x}", x.to_bits());
    assert_eq!(format!("{mine:?}"), format!("{theirs:?}"));
    // As a value and through `to_string`, against the real crate's own.
    assert_eq!(Value::from(x).to_string(), real::Value::from(x).to_string());
    assert_eq!(
        serde_json::to_string(&x).unwrap(),
        real::to_string(&x).unwrap()
    );
    assert_eq!(serde_json::to_string(&x).unwrap(), text);
    let back: Value = serde_json::from_str(&text).unwrap();
    assert!(back.is_f64(), "{text} should read as a float");
    assert_eq!(back.as_f64().unwrap().to_bits(), x.to_bits(), "{text}");
}

fn neighbours(x: f64) -> [f64; 5] {
    let bits = x.to_bits();
    [
        x,
        f64::from_bits(bits.wrapping_add(1)),
        f64::from_bits(bits.wrapping_add(2)),
        f64::from_bits(bits.wrapping_sub(1)),
        f64::from_bits(bits.wrapping_sub(2)),
    ]
}

#[test]
fn floats_print_as_written_here() {
    // Written by hand from the real crate's output, so that the comparisons below
    // are not two wrongs that agree.
    let cases: &[(f64, &str)] = &[
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (1.0, "1.0"),
        (-1.0, "-1.0"),
        (0.1, "0.1"),
        (0.3, "0.3"),
        (1.5, "1.5"),
        (100.0, "100.0"),
        (123456.789, "123456.789"),
        (0.1 + 0.2, "0.30000000000000004"),
        // From 0.00001 up to 1000000000000000.0 there is no exponent.
        (1e-5, "0.00001"),
        (1.234e-5, "0.00001234"),
        (9.999999999999999e-6, "9.999999999999999e-6"),
        (1e-6, "1e-6"),
        (1.5e-7, "1.5e-7"),
        (1e15, "1000000000000000.0"),
        (999999999999999.9, "999999999999999.9"),
        (9999999999999998.0, "9999999999999998.0"),
        (1e16, "1e+16"),
        (1.5e16, "1.5e+16"),
        (1e21, "1e+21"),
        (1e100, "1e+100"),
        (1.5e300, "1.5e+300"),
        (f64::MAX, "1.7976931348623157e+308"),
        (f64::MIN, "-1.7976931348623157e+308"),
        (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
        (5e-324, "5e-324"),
        (-5e-324, "-5e-324"),
        (18446744073709551616.0, "1.8446744073709552e+19"),
        // Exactly between two shortest texts: the even one, not the higher one.
        (959649356033534.25, "959649356033534.2"),
        (959649356033534.75, "959649356033534.8"),
        (2263286315535.90625, "2263286315535.9062"),
        (-11952702976318.8125, "-11952702976318.812"),
        (2.98023223876953125e-8, "2.9802322387695312e-8"),
    ];
    for (x, text) in cases {
        let number = serde_json::Number::from_f64(*x).unwrap();
        assert_eq!(number.to_string(), *text);
        same_float(*x);
    }
}

// The floats that a port's own test printed and took apart again. Two of them,
// 153596401214599.62 and -25.728225708007812, are exactly between two shortest
// texts, where the standard `{}` and the real crate differ.
#[test]
fn the_listed_floats_print_the_same() {
    // The texts are the real crate's (1.0.157), copied by hand.
    let cases: &[(f64, &str)] = &[
        (1e21, "1e+21"),
        (123456789012345680000.0, "1.2345678901234568e+20"),
        (1e-7, "1e-7"),
        (0.000001, "1e-6"),
        (5e-324, "5e-324"),
        (1.7976931348623157e308, "1.7976931348623157e+308"),
        (2.5e-7, "2.5e-7"),
        (9007199254740993.0, "9007199254740992.0"),
        (1e300, "1e+300"),
        (153596401214599.62, "153596401214599.62"),
        (-25.728225708007812, "-25.728225708007812"),
        (1e16, "1e+16"),
        (1e15, "1000000000000000.0"),
        (1.5e16, "1.5e+16"),
        (9999999999999998.0, "9999999999999998.0"),
        (0.00001, "0.00001"),
        (0.000012345, "0.000012345"),
        (1.0, "1.0"),
        (-0.0, "-0.0"),
        (0.1, "0.1"),
        (0.30000000000000004, "0.30000000000000004"),
        (100.0, "100.0"),
        (1e5, "100000.0"),
        (123456.789, "123456.789"),
        (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
        (f64::MAX, "1.7976931348623157e+308"),
        (f64::EPSILON, "2.220446049250313e-16"),
    ];
    for (x, text) in cases {
        assert_eq!(serde_json::to_string(x).unwrap(), *text);
        assert_eq!(real::to_string(x).unwrap(), *text);
        assert_eq!(Value::from(*x).to_string(), *text);
        assert_eq!(real::Value::from(*x).to_string(), *text);
        same_float(*x);
        same_float(-*x);
    }
    let mut random = Random(0x6A09_E667_F3BC_C908);
    for _ in 0..5_000 {
        let x = f64::from_bits(random.next());
        if x.is_finite() {
            assert_eq!(
                serde_json::to_string(&x).unwrap(),
                real::to_string(&x).unwrap(),
                "bits {:#x}",
                x.to_bits()
            );
            assert_eq!(
                Value::from(x).to_string(),
                real::Value::from(x).to_string(),
                "bits {:#x}",
                x.to_bits()
            );
        }
    }
}

#[test]
fn edge_floats_print_the_same() {
    let mut count = 0;
    // Every power of ten, and the floats around it.
    for power in -330..=308 {
        for digit in ["1", "1.5", "2", "2.5", "5", "9", "9.5", "9.999999999999999"] {
            let x: f64 = format!("{digit}e{power}").parse().unwrap();
            for neighbour in neighbours(x) {
                if neighbour.is_finite() {
                    same_float(neighbour);
                    same_float(-neighbour);
                    count += 1;
                }
            }
        }
    }
    // Every power of two, and the floats around it. Below such a power the floats
    // are twice as close as above it.
    for exponent in -1074..=1023 {
        let x = 2f64.powi(exponent);
        for neighbour in neighbours(x) {
            if neighbour.is_finite() {
                same_float(neighbour);
                count += 1;
            }
        }
    }
    // Integers around the place where floats stop holding each one.
    for base in [1u64 << 52, 1 << 53, 1 << 54, 1 << 62, 1 << 63, u64::MAX] {
        for offset in 0..40 {
            same_float(base.wrapping_sub(20).wrapping_add(offset) as f64);
            count += 1;
        }
    }
    for x in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        same_float(x);
    }
    assert!(count > 15_000, "only {count}");
}

#[test]
fn random_floats_print_the_same() {
    let mut random = Random(0x853C_49E6_748F_EA9B);
    let mut finite = 0;
    // Any bits at all.
    for _ in 0..60_000 {
        let x = f64::from_bits(random.next());
        if x.is_finite() {
            finite += 1;
        }
        same_float(x);
    }
    assert!(finite > 59_000);
    // Floats that are written without an exponent, and a little past both ends.
    for _ in 0..30_000 {
        let exponent = 1023 - 20 + random.below(77);
        let sign = random.below(2) << 63;
        same_float(f64::from_bits(
            sign | (exponent << 52) | (random.next() >> 12),
        ));
    }
    // Floats with few bits, which are often exactly between two shortest texts.
    for _ in 0..30_000 {
        let bits = 1 + random.below(53);
        let mantissa = random.next() >> (64 - bits);
        let exponent = random.below(140) as i32 - 100;
        same_float(mantissa as f64 * 2f64.powi(exponent));
    }
    // Subnormal floats.
    for _ in 0..10_000 {
        same_float(f64::from_bits(random.next() >> (12 + random.below(52))));
    }
    // Floats that were an `f32`.
    for _ in 0..20_000 {
        let narrow = f32::from_bits(random.next() as u32);
        if narrow.is_finite() {
            same_float(narrow as f64);
        }
    }
    // Floats that are short decimals.
    for _ in 0..20_000 {
        let digits = 1 + random.below(17) as u32;
        let mantissa = random.below(10u64.pow(digits));
        let exponent = random.below(640) as i32 - 330;
        let x: f64 = format!("{mantissa}e{exponent}").parse().unwrap();
        if x.is_finite() {
            same_float(x);
        }
    }
}

#[test]
fn single_floats_become_the_same_values() {
    let mut random = Random(0xDA94_2042_E4DD_58B5);
    let mut cases = vec![
        0.0f32,
        -0.0,
        0.1,
        1.1,
        16777216.0,
        f32::MAX,
        f32::MIN_POSITIVE,
        1e-45,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    for _ in 0..5_000 {
        cases.push(f32::from_bits(random.next() as u32));
    }
    for x in cases {
        // An `f32` is widened, and keeps the digits of the `f64`.
        let mine = Value::from(x);
        let theirs = real::Value::from(x);
        assert_eq!(mine.to_string(), theirs.to_string(), "{x:e}");
        assert_eq!(mine.is_null(), !x.is_finite());
        assert_eq!(serde_json::json!(x).to_string(), real::json!(x).to_string());
        assert_eq!(
            serde_json::json!([x, { "k": x }]).to_string(),
            real::json!([x, { "k": x }]).to_string()
        );
        assert_eq!(mine == x, theirs == x, "{x:e}");
        assert_eq!(mine == x as f64, theirs == x as f64, "{x:e}");
    }
}

/// Adds the numbers at both ends of each integer type, and by zero.
macro_rules! push_limits {
    ($all:ident: $($ty:ident)*) => {$(
        for value in [<$ty>::MIN, <$ty>::MIN + 1, 0, 1, <$ty>::MAX - 1, <$ty>::MAX] {
            $all.push((format!("{}::{}", stringify!($ty), value), Number::from(value)));
        }
    )*};
}

// The same code for both crates: `mine::report()` and `theirs::report()`.
macro_rules! number_reports {
    () => {
        use krate::{Number, Value};

        fn line(out: &mut String, name: &str, number: Number) {
            out.push_str(&format!(
                "{name}: {number} {number:?} {} {} {} {:?} {:?} {:?}\n",
                number.is_i64(),
                number.is_u64(),
                number.is_f64(),
                number.as_i64(),
                number.as_u64(),
                number.as_f64().map(f64::to_bits),
            ));
            let value = Value::Number(number.clone());
            out.push_str(&format!(
                "  as a value: {value} {value:?} {} {} {} {} {:?} {:?} {:?}\n",
                value.is_number(),
                value.is_i64(),
                value.is_u64(),
                value.is_f64(),
                value.as_i64(),
                value.as_u64(),
                value.as_f64().map(f64::to_bits),
            ));
            assert_eq!(value.as_number(), Some(&number));
            assert_eq!(Value::from(number.clone()), value);
        }

        pub fn numbers() -> Vec<(String, Number)> {
            let mut all: Vec<(String, Number)> = Vec::new();
            push_limits! { all: i8 i16 i32 i64 isize u8 u16 u32 u64 usize }
            for value in [-1i64, -2, 255, 256, 65535, 4294967296, 9007199254740993] {
                all.push((format!("i64::{value}"), Number::from(value)));
            }
            for value in [
                0.0f64,
                -0.0,
                1.0,
                -1.0,
                0.5,
                255.0,
                9007199254740992.0,
                9223372036854775807.0,
                18446744073709551615.0,
                -9223372036854775808.0,
                1e300,
                -1e-300,
            ] {
                all.push((format!("f64::{value:e}"), Number::from_f64(value).unwrap()));
            }
            all
        }

        pub fn report() -> String {
            let mut out = String::new();
            let all = numbers();
            for (name, number) in &all {
                line(&mut out, name, number.clone());
            }
            // Which numbers are equal: an integer is never equal to a float.
            for (left_name, left) in &all {
                for (right_name, right) in &all {
                    if left == right && left_name != right_name {
                        out.push_str(&format!("{left_name} == {right_name}\n"));
                    }
                }
            }
            for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                out.push_str(&format!("{value}: {:?}\n", Number::from_f64(value)));
            }
            out
        }

        /// What a number text is read as.
        pub fn read(text: &str) -> String {
            match krate::from_str::<Value>(text) {
                Ok(value) => format!(
                    "{value} {} {} {} {:?} {:?} {:?}",
                    value.is_i64(),
                    value.is_u64(),
                    value.is_f64(),
                    value.as_i64(),
                    value.as_u64(),
                    value.as_f64().map(f64::to_bits),
                ),
                Err(error) => format!("error: {error}"),
            }
        }
    };
}

mod mine {
    use serde_json as krate;
    number_reports!();
}

mod theirs {
    use real as krate;
    number_reports!();
}

#[test]
fn numbers_answer_the_same() {
    let mine = mine::report();
    let theirs = theirs::report();
    assert_eq!(mine, theirs);
    assert!(mine.lines().count() > 200);
    // A few lines by hand.
    assert!(mine.contains("u64::18446744073709551615: 18446744073709551615 Number(18446744073709551615) false true false None Some(18446744073709551615) Some("));
    assert!(mine.contains("i64::-9223372036854775808: -9223372036854775808 Number(-9223372036854775808) true false false Some(-9223372036854775808) None Some("));
    assert!(mine.contains(
        "f64::1e0: 1.0 Number(1.0) false false true None None Some(4607182418800017408)"
    ));
    assert!(mine.contains("i8::0 == u64::0\n"));
    assert!(mine.contains("f64::0e0 == f64::-0e0\n"));
    assert!(!mine.contains("i8::1 == f64::1e0\n"));
    assert!(mine.contains("NaN: None\n"));
}

// The same comparisons for both crates: which pairs are equal, by name.
macro_rules! equalities {
    () => {{
        use krate::{Number, Value, json};
        let values: Vec<(&str, Value)> = vec![
            ("json!(2)", json!(2)),
            ("json!(2.0)", json!(2.0)),
            ("json!(2u8)", json!(2u8)),
            ("json!(2i64)", json!(2i64)),
            ("json!(2u64)", json!(2u64)),
            ("json!(2.0f32)", json!(2.0f32)),
            ("json!(1u64)", json!(1u64)),
            ("json!(1i64)", json!(1i64)),
            ("json!(1.0)", json!(1.0)),
            ("json!(-1)", json!(-1)),
            ("json!(-1.0)", json!(-1.0)),
            ("json!(0)", json!(0)),
            ("json!(0.0)", json!(0.0)),
            ("json!(-0.0)", json!(-0.0)),
            ("json!(u64::MAX)", json!(u64::MAX)),
            ("json!(u64::MAX as f64)", json!(u64::MAX as f64)),
            ("json!(i64::MIN)", json!(i64::MIN)),
            ("json!(i64::MIN as f64)", json!(i64::MIN as f64)),
            ("json!(\"2\")", json!("2")),
            ("json!(null)", json!(null)),
            ("Value::from(2usize)", Value::from(2usize)),
            (
                "Value::Number(Number::from(2i8))",
                Value::Number(Number::from(2i8)),
            ),
            ("from_str(\"2\")", krate::from_str("2").unwrap()),
            ("from_str(\"2.0\")", krate::from_str("2.0").unwrap()),
            ("from_str(\"2e0\")", krate::from_str("2e0").unwrap()),
            ("from_str(\"-0\")", krate::from_str("-0").unwrap()),
        ];
        let mut out = String::new();
        for (left_name, left) in &values {
            for (right_name, right) in &values {
                if left == right {
                    out.push_str(&format!("{left_name} == {right_name}\n"));
                }
            }
            // Against plain numbers too.
            out.push_str(&format!(
                "{left_name}: {} {} {} {} {} {} {}\n",
                *left == 2,
                *left == 2u64,
                *left == 2.0,
                *left == 2.0f32,
                2 == *left,
                2.0 == *left,
                *left == -0.0,
            ));
        }
        out
    }};
}

#[test]
fn equal_numbers_are_the_same_ones() {
    use serde_json::json;
    // An integer and a float are different numbers, whatever their values.
    assert!(json!(2) != json!(2.0));
    assert!(json!(1u64) == json!(1i64));
    assert!(json!(0.0) == json!(-0.0));
    assert!(json!(u64::MAX) != json!(u64::MAX as f64));
    assert_eq!(real::json!(2) != real::json!(2.0), json!(2) != json!(2.0));
    assert_eq!(
        real::json!(1u64) == real::json!(1i64),
        json!(1u64) == json!(1i64)
    );
    let mine = {
        use serde_json as krate;
        equalities!()
    };
    let theirs = {
        use real as krate;
        equalities!()
    };
    assert_eq!(mine, theirs);
    assert!(mine.contains("json!(2) == json!(2u64)\n"));
    assert!(mine.contains("json!(2) == from_str(\"2\")\n"));
    assert!(mine.contains("json!(2.0) == from_str(\"2e0\")\n"));
    assert!(!mine.contains("json!(2) == json!(2.0)\n"));
    assert!(!mine.contains("json!(2.0) == json!(2)\n"));
    // A value that holds an integer still equals a plain float of that size.
    assert!(mine.contains("json!(2): true true true true true true false\n"));
    assert!(mine.contains("json!(2.0): false false true true false true false\n"));
}

const NUMBER_TEXTS: &[&str] = &[
    // The floats of `the_listed_floats_print_the_same`, as text.
    "1e21",
    "123456789012345680000.0",
    "123456789012345680000",
    "1e-7",
    "0.000001",
    "5e-324",
    "1.7976931348623157e308",
    "2.5e-7",
    "9007199254740992",
    "9007199254740993",
    "9007199254740993.0",
    "1e300",
    "153596401214599.62",
    "153596401214599.63",
    "153596401214599.625",
    "-25.728225708007812",
    "-25.728225708007813",
    "1e16",
    "1e15",
    "1.5e16",
    "9999999999999998.0",
    "0.00001",
    "0.000012345",
    "1.0",
    "-0",
    "-0.0",
    "0.1",
    "0.30000000000000004",
    "100.0",
    "1e5",
    "1E5",
    "1e+5",
    "123456.789",
    "2.2250738585072014e-308",
    "2.220446049250313e-16",
    "2.5e-308",
    "-4.1726790544706925e-305",
    "1e400",
    "1e+21",
    "1.2345678901234568e+20",
    "0",
    "-0",
    "0.0",
    "-0.0",
    "1",
    "-1",
    "1.0",
    "1e0",
    "1E0",
    "9223372036854775807",
    "9223372036854775808",
    "-9223372036854775808",
    "-9223372036854775809",
    "18446744073709551615",
    "18446744073709551616",
    "18446744073709551615.0",
    "-18446744073709551616",
    "9007199254740993",
    "9007199254740993.0",
    "9007199254740993e0",
    "184467440737095516150",
    "0.1",
    "1e400",
    "-1e400",
    "1e-400",
    "1e309",
    "1e308",
    "1.7976931348623157e308",
    "1.7976931348623158e308",
    "1.7976931348623159e308",
    "2.2250738585072011e-308",
    "2.2250738585072012e-308",
    "2.2250738585072014e-308",
    "4.9406564584124654e-324",
    "2.4703282292062327e-324",
    "2.4703282292062328e-324",
    "0.000001",
    "1e23",
    "8.5e-324",
    "6.5e-324",
    "7.4109846876186981626485318930233205854758970392148714663837852375101326090531312779794975454245398856969484704316857659638998506553390969459816219401617281718945106978546710679176872575177347315553307795408549809608457500958111373034747658096871009590975442271004757307809711118935784838675653998783503015228055934046593739791790738723868299395818481660169122019456499931289798411362062484498678713572180352209017023903285791732520220528974020802906854021606612375549983402671300035812486479041385743401875520901590172592547146296175134159774938718574737870961645638908718119841271673056017045493004705269590165763776884908267986972573366521765567941072508764337560846003984904972149117463085539556354188641513168478436313080237596295773983001708984374999e-324",
    "7.4109846876186981626485318930233205854758970392148714663837852375101326090531312779794975454245398856969484704316857659638998506553390969459816219401617281718945106978546710679176872575177347315553307795408549809608457500958111373034747658096871009590975442271004757307809711118935784838675653998783503015228055934046593739791790738723868299395818481660169122019456499931289798411362062484498678713572180352209017023903285791732520220528974020802906854021606612375549983402671300035812486479041385743401875520901590172592547146296175134159774938718574737870961645638908718119841271673056017045493004705269590165763776884908267986972573366521765567941072508764337560846003984904972149117463085539556354188641513168478436313080237596295773983001708984375e-324",
];

#[test]
fn number_texts_read_the_same() {
    for text in NUMBER_TEXTS {
        assert_eq!(mine::read(text), theirs::read(text), "{text}");
    }
    assert_eq!(
        mine::read("-0"),
        "-0.0 false false true None None Some(9223372036854775808)"
    );
    assert_eq!(
        mine::read("18446744073709551615"),
        "18446744073709551615 false true false None Some(18446744073709551615) Some(4895412794951729152)"
    );
    assert_eq!(
        mine::read("1e400"),
        "error: number out of range at line 1 column 5"
    );
    assert_eq!(
        mine::read("9007199254740993"),
        "9007199254740993 true true false Some(9007199254740993) Some(9007199254740993) Some(4845873199050653696)"
    );
    assert_eq!(mine::read("1E5"), mine::read("1e+5"));
    assert!(mine::read("1e+5").starts_with("100000.0 false false true "));
    assert!(mine::read("-0.0").starts_with("-0.0 false false true "));
    assert!(mine::read("2.5e-308").starts_with("2.5e-308 "));
    assert!(mine::read("-4.1726790544706925e-305").starts_with("-4.1726790544706925e-305 "));

    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for _ in 0..40_000 {
        let mut text = String::new();
        if random.below(3) == 0 {
            text.push('-');
        }
        // Up to 25 digits, so that some integers pass 64 bits.
        let whole = if random.below(4) == 0 {
            1 + random.below(25)
        } else {
            1 + random.below(6)
        };
        for place in 0..whole {
            let digit = if place == 0 && whole > 1 {
                1 + random.below(9)
            } else {
                random.below(10)
            };
            text.push((b'0' + digit as u8) as char);
        }
        if random.below(2) == 0 {
            text.push('.');
            let fraction = if random.below(5) == 0 {
                1 + random.below(40)
            } else {
                1 + random.below(10)
            };
            for _ in 0..fraction {
                text.push((b'0' + random.below(10) as u8) as char);
            }
        }
        if random.below(3) == 0 {
            text.push(if random.below(2) == 0 { 'e' } else { 'E' });
            match random.below(3) {
                0 => text.push('+'),
                1 => text.push('-'),
                _ => {}
            }
            text.push_str(&random.below(340).to_string());
        }
        assert_eq!(mine::read(&text), theirs::read(&text), "{text}");
    }
}

/// The digits of a float, all of them: `{:.1100}` is exact.
fn exact(x: f64) -> (String, String) {
    let text = format!("{x:.1100}");
    let (whole, fraction) = text.split_once('.').unwrap();
    (
        whole.to_string(),
        fraction.trim_end_matches('0').to_string(),
    )
}

/// Half of the sum of two decimal numbers, digit by digit.
fn midpoint(a: &(String, String), b: &(String, String)) -> String {
    let whole = a.0.len().max(b.0.len()) + 1;
    let fraction = a.1.len().max(b.1.len()) + 1;
    let digits = |n: &(String, String)| -> Vec<u8> {
        let mut all = vec![0u8; whole - n.0.len()];
        all.extend(n.0.bytes().map(|byte| byte - b'0'));
        all.extend(n.1.bytes().map(|byte| byte - b'0'));
        all.resize(whole + fraction, 0);
        all
    };
    let (a, b) = (digits(a), digits(b));
    let mut sum = vec![0u8; whole + fraction];
    let mut carry = 0;
    for place in (0..whole + fraction).rev() {
        let total = a[place] + b[place] + carry;
        sum[place] = total % 10;
        carry = total / 10;
    }
    assert_eq!(carry, 0);
    let mut half = String::new();
    let mut rest = 0;
    for (place, digit) in sum.iter().enumerate() {
        if place == whole {
            half.push('.');
        }
        let value = rest * 10 + digit;
        half.push((b'0' + value / 2) as char);
        rest = value % 2;
    }
    assert_eq!(rest, 0);
    let half = half.trim_start_matches('0').trim_end_matches('0');
    if half.starts_with('.') {
        format!("0{half}0")
    } else {
        format!("{half}0")
    }
}

#[test]
fn texts_between_two_floats_read_the_same() {
    let mut random = Random(0x1BAD_5EED_0DDB_A115);
    let mut cases: Vec<f64> = vec![
        0.0,
        5e-324,
        1e-323,
        f64::MIN_POSITIVE,
        2.225073858507201e-308,
        1.0,
        0.1,
        9007199254740992.0,
        1e22,
        1e23,
        8.98846567431158e307,
        1.7976931348623155e308,
    ];
    for _ in 0..600 {
        cases.push(f64::from_bits(random.next() >> 1));
    }
    for _ in 0..200 {
        cases.push(f64::from_bits(
            (1023 - 10 + random.below(70)) << 52 | random.next() >> 12,
        ));
    }
    let mut checked = 0;
    for x in cases {
        let above = f64::from_bits(x.to_bits() + 1);
        if !above.is_finite() {
            continue;
        }
        // Exactly halfway between two floats, which goes to the one with the even
        // last bit. Then a hair above, and a hair below.
        let half = midpoint(&exact(x), &exact(above));
        let more = format!("{half}1");
        let mut less = half.clone().into_bytes();
        for byte in less.iter_mut().rev() {
            match *byte {
                b'.' => {}
                b'0' => *byte = b'9',
                _ => {
                    *byte -= 1;
                    break;
                }
            }
        }
        let less = format!("{}9999", String::from_utf8(less).unwrap());
        // 1000.0 has become 0999.9, which is no JSON number.
        let less = match less.strip_prefix('0') {
            Some(rest) if !rest.starts_with('.') => rest.to_string(),
            _ => less,
        };
        let even = if x.to_bits() % 2 == 0 { x } else { above };
        for (text, expected) in [(&half, even), (&more, above), (&less, x)] {
            let mine = mine::read(text);
            assert_eq!(mine, theirs::read(text), "{text}");
            let value: Value = match serde_json::from_str(text) {
                Ok(value) => value,
                Err(error) => panic!("{text}: {error}"),
            };
            assert_eq!(
                value.as_f64().unwrap().to_bits(),
                expected.to_bits(),
                "{text}"
            );
            // With an exponent too, which moves the point.
            let shifted = format!("{text}e-3");
            assert_eq!(mine::read(&shifted), theirs::read(&shifted), "{shifted}");
            checked += 1;
        }
    }
    assert!(checked > 2_000);

    // Past the largest float: halfway to the next power of two is out of range,
    // and a hair below that is the largest float.
    let top = exact(f64::MAX);
    let step = exact(2f64.powi(970));
    let half = midpoint(&top, &top);
    assert_eq!(half.trim_end_matches('0').trim_end_matches('.'), top.0);
    let mut over = top.0.clone().into_bytes();
    let mut add = step.0.clone().into_bytes();
    while add.len() < over.len() {
        add.insert(0, b'0');
    }
    let mut carry = 0;
    for place in (0..over.len()).rev() {
        let total = (over[place] - b'0') + (add[place] - b'0') + carry;
        over[place] = b'0' + total % 10;
        carry = total / 10;
    }
    assert_eq!(carry, 0);
    let over = String::from_utf8(over).unwrap();
    assert_eq!(mine::read(&over), theirs::read(&over));
    assert_eq!(
        mine::read(&over),
        "error: number out of range at line 1 column 309"
    );
    let under = format!("{}.9999", top.0);
    assert_eq!(mine::read(&under), theirs::read(&under));
    assert!(mine::read(&under).starts_with("1.7976931348623157e+308 "));
}
