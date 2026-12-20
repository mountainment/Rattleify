//! A JSON number: a non-negative integer, a negative integer or a finite float.

use std::fmt;

/// A JSON number.
///
/// As in the real crate, an integer and a float are different numbers: `1` and `1.0`
/// print differently and are not equal.
#[derive(Clone)]
pub struct Number {
    n: N,
}

#[derive(Clone, Copy)]
enum N {
    /// Zero or more.
    PosInt(u64),
    /// Always below zero.
    NegInt(i64),
    /// Always finite.
    Float(f64),
}

// Copied from the real crate: two numbers of different kinds are never equal,
// and two floats compare as floats, so `0.0 == -0.0`.
impl PartialEq for Number {
    fn eq(&self, other: &Number) -> bool {
        match (self.n, other.n) {
            (N::PosInt(a), N::PosInt(b)) => a == b,
            (N::NegInt(a), N::NegInt(b)) => a == b,
            (N::Float(a), N::Float(b)) => a == b,
            _ => false,
        }
    }
}

// Sound because a `Number` never holds a NaN.
impl Eq for Number {}

impl Number {
    /// Whether it is an integer between `i64::MIN` and `i64::MAX`.
    pub fn is_i64(&self) -> bool {
        match self.n {
            N::PosInt(v) => v <= i64::MAX as u64,
            N::NegInt(_) => true,
            N::Float(_) => false,
        }
    }

    /// Whether it is an integer between zero and `u64::MAX`.
    pub fn is_u64(&self) -> bool {
        match self.n {
            N::PosInt(_) => true,
            N::NegInt(_) | N::Float(_) => false,
        }
    }

    /// Whether it is a float. An integer is not, even if an `f64` can hold it.
    pub fn is_f64(&self) -> bool {
        match self.n {
            N::Float(_) => true,
            N::PosInt(_) | N::NegInt(_) => false,
        }
    }

    /// The number, if it is an integer that fits.
    pub fn as_i64(&self) -> Option<i64> {
        match self.n {
            N::PosInt(n) => {
                if n <= i64::MAX as u64 {
                    Some(n as i64)
                } else {
                    None
                }
            }
            N::NegInt(n) => Some(n),
            N::Float(_) => None,
        }
    }

    /// The number, if it is an integer that is not negative.
    pub fn as_u64(&self) -> Option<u64> {
        match self.n {
            N::PosInt(n) => Some(n),
            N::NegInt(_) | N::Float(_) => None,
        }
    }

    /// The number as a float. An integer is converted, so this is always `Some`.
    pub fn as_f64(&self) -> Option<f64> {
        match self.n {
            N::PosInt(n) => Some(n as f64),
            N::NegInt(n) => Some(n as f64),
            N::Float(n) => Some(n),
        }
    }

    /// A float as a number, or `None` for an infinity or a NaN.
    pub fn from_f64(f: f64) -> Option<Number> {
        if f.is_finite() {
            Some(Number { n: N::Float(f) })
        } else {
            None
        }
    }

    // As the real crate does it: an `f32` is widened, and keeps the digits of the `f64`.
    pub(crate) fn from_f32(f: f32) -> Option<Number> {
        Number::from_f64(f as f64)
    }

    pub(crate) fn as_f32(&self) -> Option<f32> {
        match self.n {
            N::PosInt(n) => Some(n as f32),
            N::NegInt(n) => Some(n as f32),
            N::Float(n) => {
                let narrow = n as f32;
                if narrow.is_finite() {
                    Some(narrow)
                } else {
                    None
                }
            }
        }
    }

    /// The JSON text of the number.
    pub(crate) fn text(&self) -> String {
        match self.n {
            N::PosInt(u) => format!("{}", u),
            N::NegInt(i) => format!("{}", i),
            N::Float(f) => float_text(f),
        }
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text())
    }
}

impl fmt::Debug for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Number({})", self.text())
    }
}

macro_rules! number_from_unsigned {
    ($($ty:ident)*) => {$(
        impl From<$ty> for Number {
            fn from(u: $ty) -> Number {
                Number { n: N::PosInt(u as u64) }
            }
        }
    )*};
}

macro_rules! number_from_signed {
    ($($ty:ident)*) => {$(
        impl From<$ty> for Number {
            fn from(i: $ty) -> Number {
                if i < 0 {
                    Number { n: N::NegInt(i as i64) }
                } else {
                    Number { n: N::PosInt(i as u64) }
                }
            }
        }
    )*};
}

number_from_unsigned! { u8 u16 u32 u64 usize }
number_from_signed! { i8 i16 i32 i64 isize }

/// Whether a positive exponent is written with a `+`, as in `1e+21`.
///
/// The real crate writes it now. Its older releases, which printed floats with `ryu`,
/// wrote `1e21`: to stand in for one of those, turn this off. Nothing else differs.
const PLUS_BEFORE_EXPONENT: bool = true;

/// The JSON text of a finite float, digit for digit what the real crate prints:
/// the fewest digits that read back as the same float, always with a `.0`, a
/// fraction or an exponent, so that it can't be taken for an integer.
pub(crate) fn float_text(value: f64) -> String {
    // The standard `{}` gives those fewest digits, but never an exponent.
    // So take its digits, and lay them out again.
    let decimal = Decimal::of(&format!("{}", value));
    let mut out = String::new();
    if decimal.negative {
        out.push('-');
    }
    let count = decimal.digits.len() as i64;
    if count == 0 {
        out.push_str("0.0");
        return out;
    }
    // The power of ten of the first digit. From 0.00001 up to 1000000000000000.0
    // a float is written plainly, and outside that with an exponent.
    let exponent = decimal.exponent;
    match exponent {
        -5..=-1 => {
            // 1234e-6 is written 0.001234
            out.push_str("0.");
            push_zeros(&mut out, -1 - exponent);
            push_digits(&mut out, &decimal.digits);
        }
        0..=15 => {
            if count <= exponent + 1 {
                // 1234e7 is written 12340000000.0
                push_digits(&mut out, &decimal.digits);
                push_zeros(&mut out, exponent + 1 - count);
                out.push_str(".0");
            } else {
                // 1234e-2 is written 12.34
                for (place, digit) in decimal.digits.iter().enumerate() {
                    if place as i64 == exponent + 1 {
                        out.push('.');
                    }
                    out.push(*digit as char);
                }
            }
        }
        _ => {
            // 1234e30 is written 1.234e+33
            for (place, digit) in decimal.digits.iter().enumerate() {
                if place == 1 {
                    out.push('.');
                }
                out.push(*digit as char);
            }
            out.push('e');
            let size = if exponent < 0 {
                out.push('-');
                0i64.saturating_sub(exponent)
            } else {
                if PLUS_BEFORE_EXPONENT {
                    out.push('+');
                }
                exponent
            };
            out.push_str(&format!("{}", size));
        }
    }
    out
}

fn push_digits(out: &mut String, digits: &[u8]) {
    for digit in digits {
        out.push(*digit as char);
    }
}

fn push_zeros(out: &mut String, count: i64) {
    let mut written = 0;
    while written < count {
        out.push('0');
        written += 1;
    }
}

/// A decimal number as its digits and the power of ten of the first one:
/// `digits` `[1, 2, 5]` with `exponent` `-2` is 0.0125.
struct Decimal {
    negative: bool,
    /// ASCII digits with no zero at either end. Empty for zero.
    digits: Vec<u8>,
    exponent: i64,
}

impl Decimal {
    /// Reads the text that `{}` or `{:e}` gives for a finite float:
    /// a sign, digits, a fraction and an exponent, each optional.
    fn of(text: &str) -> Decimal {
        let mut negative = false;
        let mut digits: Vec<u8> = Vec::new();
        // Digits before the point, and zeros before the first other digit.
        let mut whole: i64 = 0;
        let mut leading_zeros: i64 = 0;
        let mut written_exponent: i64 = 0;
        let mut written_exponent_negative = false;
        // 0 in the whole part, 1 in the fraction, 2 in the exponent
        let mut part = 0;
        for byte in text.bytes() {
            match byte {
                b'-' => {
                    if part == 2 {
                        written_exponent_negative = true;
                    } else {
                        negative = true;
                    }
                }
                b'.' => part = 1,
                b'e' | b'E' => part = 2,
                b'0'..=b'9' => {
                    if part == 2 {
                        written_exponent = written_exponent
                            .saturating_mul(10)
                            .saturating_add((byte - b'0') as i64);
                    } else {
                        if part == 0 {
                            whole = whole.saturating_add(1);
                        }
                        if digits.is_empty() && byte == b'0' {
                            leading_zeros = leading_zeros.saturating_add(1);
                        } else {
                            digits.push(byte);
                        }
                    }
                }
                _ => {}
            }
        }
        loop {
            match digits.last() {
                Some(last) if *last == b'0' => {
                    digits.pop();
                }
                _ => break,
            }
        }
        if written_exponent_negative {
            written_exponent = 0i64.saturating_sub(written_exponent);
        }
        let exponent = whole
            .saturating_sub(leading_zeros)
            .saturating_sub(1)
            .saturating_add(written_exponent);
        Decimal {
            negative,
            digits,
            exponent,
        }
    }
}
