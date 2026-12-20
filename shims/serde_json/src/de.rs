//! Reading JSON text, and the conversion that `from_str` and `from_value` end with.
//!
//! The reader takes the same steps as the real crate's, in the same order, so it
//! accepts and refuses the same texts, and reports a refusal with the same message
//! and at the same place.

use crate::error::{Category, Error, Result};
use crate::map::Map;
use crate::number::Number;
use crate::value::Value;

/// A type that can be made from a [`Value`].
///
/// This stands in for serde's `Deserialize`, which the real crate uses here. It has
/// impls for the JSON types themselves, `String`, numbers, `bool`, `()`, `Option`
/// and `Vec`.
pub trait FromJson: Sized {
    /// Makes this from a JSON value, or says why the value doesn't fit.
    fn from_json(value: Value) -> Result<Self>;
}

/// Reads one JSON value from a text, which may have white space around it.
///
/// For a type other than [`Value`], the text is read as a `Value` first and then
/// converted, so that failure has no line or column.
pub fn from_str<T: FromJson>(text: &str) -> Result<T> {
    let mut parser = Parser {
        text,
        bytes: text.as_bytes(),
        index: 0,
        remaining_depth: 128,
    };
    let value = parser.parse_value()?;
    parser.end()?;
    T::from_json(value)
}

/// Converts a [`Value`] to another type.
pub fn from_value<T: FromJson>(value: Value) -> Result<T> {
    T::from_json(value)
}

/// What is wrong with a text. Each has the real crate's message.
#[derive(Clone, Copy)]
enum Code {
    EofWhileParsingList,
    EofWhileParsingObject,
    EofWhileParsingString,
    EofWhileParsingValue,
    ExpectedColon,
    ExpectedListCommaOrEnd,
    ExpectedObjectCommaOrEnd,
    ExpectedSomeIdent,
    ExpectedSomeValue,
    InvalidEscape,
    InvalidNumber,
    NumberOutOfRange,
    InvalidUnicodeCodePoint,
    ControlCharacterWhileParsingString,
    KeyMustBeAString,
    LoneLeadingSurrogateInHexEscape,
    TrailingComma,
    TrailingCharacters,
    UnexpectedEndOfHexEscape,
    RecursionLimitExceeded,
}

fn message(code: Code) -> &'static str {
    match code {
        Code::EofWhileParsingList => "EOF while parsing a list",
        Code::EofWhileParsingObject => "EOF while parsing an object",
        Code::EofWhileParsingString => "EOF while parsing a string",
        Code::EofWhileParsingValue => "EOF while parsing a value",
        Code::ExpectedColon => "expected `:`",
        Code::ExpectedListCommaOrEnd => "expected `,` or `]`",
        Code::ExpectedObjectCommaOrEnd => "expected `,` or `}`",
        Code::ExpectedSomeIdent => "expected ident",
        Code::ExpectedSomeValue => "expected value",
        Code::InvalidEscape => "invalid escape",
        Code::InvalidNumber => "invalid number",
        Code::NumberOutOfRange => "number out of range",
        Code::InvalidUnicodeCodePoint => "invalid unicode code point",
        Code::ControlCharacterWhileParsingString => {
            "control character (\\u0000-\\u001F) found while parsing a string"
        }
        Code::KeyMustBeAString => "key must be a string",
        Code::LoneLeadingSurrogateInHexEscape => "lone leading surrogate in hex escape",
        Code::TrailingComma => "trailing comma",
        Code::TrailingCharacters => "trailing characters",
        Code::UnexpectedEndOfHexEscape => "unexpected end of hex escape",
        Code::RecursionLimitExceeded => "recursion limit exceeded",
    }
}

fn category(code: Code) -> Category {
    match code {
        Code::EofWhileParsingList
        | Code::EofWhileParsingObject
        | Code::EofWhileParsingString
        | Code::EofWhileParsingValue => Category::Eof,
        _ => Category::Syntax,
    }
}

/// The number of a decimal digit.
fn digit_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        _ => None,
    }
}

/// The number of a hex digit of either case.
fn hex_value(byte: u8) -> Option<u32> {
    match byte {
        b'0'..=b'9' => Some((byte - b'0') as u32),
        b'a'..=b'f' => Some((byte - b'a') as u32 + 10),
        b'A'..=b'F' => Some((byte - b'A') as u32 + 10),
        _ => None,
    }
}

/// Appends the UTF-8 bytes of a code point, which is never a surrogate here.
fn push_utf8(buffer: &mut Vec<u8>, code: u32) {
    if code < 0x80 {
        buffer.push(code as u8);
    } else if code < 0x800 {
        buffer.push((0xC0 | (code >> 6)) as u8);
        buffer.push((0x80 | (code & 0x3F)) as u8);
    } else if code < 0x10000 {
        buffer.push((0xE0 | (code >> 12)) as u8);
        buffer.push((0x80 | ((code >> 6) & 0x3F)) as u8);
        buffer.push((0x80 | (code & 0x3F)) as u8);
    } else {
        buffer.push((0xF0 | (code >> 18)) as u8);
        buffer.push((0x80 | ((code >> 12) & 0x3F)) as u8);
        buffer.push((0x80 | ((code >> 6) & 0x3F)) as u8);
        buffer.push((0x80 | (code & 0x3F)) as u8);
    }
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    /// How many bytes have been read.
    index: usize,
    /// How many more arrays and objects may open inside each other, plus one.
    /// It starts at 128, as in the real crate, so 127 may be open at once.
    remaining_depth: u8,
}

impl<'a> Parser<'a> {
    /// The next byte, which stays unread.
    fn peek(&self) -> Option<u8> {
        if self.index < self.bytes.len() {
            Some(self.bytes[self.index])
        } else {
            None
        }
    }

    /// The next byte, or 0 at the end of the text.
    fn peek_or_null(&self) -> u8 {
        if self.index < self.bytes.len() {
            self.bytes[self.index]
        } else {
            0
        }
    }

    /// The next byte as a digit, if it is one.
    fn peek_digit(&self) -> Option<u8> {
        digit_value(self.peek_or_null())
    }

    /// Reads the byte that `peek` showed.
    fn eat(&mut self) {
        if self.index < self.bytes.len() {
            self.index += 1;
        }
    }

    /// Reads the next byte.
    fn next(&mut self) -> Option<u8> {
        let byte = self.peek();
        self.eat();
        byte
    }

    /// A failure at the last byte read.
    fn error(&self, code: Code) -> Error {
        self.error_after(code, self.index)
    }

    /// A failure at the byte that `peek` showed, or at the end of the text.
    fn peek_error(&self, code: Code) -> Error {
        let mut read = self.index;
        if read < self.bytes.len() {
            read += 1;
        }
        self.error_after(code, read)
    }

    /// A failure after `read` bytes. As in the real crate, the line counts from 1,
    /// and the column is the number of bytes read on that line.
    fn error_after(&self, code: Code, read: usize) -> Error {
        let mut line = 1;
        let mut column = 0;
        let mut index = 0;
        while index < read && index < self.bytes.len() {
            if self.bytes[index] == b'\n' {
                line += 1;
                column = 0;
            } else {
                column += 1;
            }
            index += 1;
        }
        Error::at(message(code), category(code), line, column)
    }

    /// Skips white space, and gives the byte after it, which stays unread.
    fn parse_whitespace(&mut self) -> Option<u8> {
        loop {
            match self.peek() {
                Some(b' ') | Some(b'\n') | Some(b'\t') | Some(b'\r') => self.eat(),
                other => return other,
            }
        }
    }

    /// Checks that nothing but white space is left.
    fn end(&mut self) -> Result<()> {
        match self.parse_whitespace() {
            Some(_) => Err(self.peek_error(Code::TrailingCharacters)),
            None => Ok(()),
        }
    }

    fn parse_value(&mut self) -> Result<Value> {
        let peek = match self.parse_whitespace() {
            Some(byte) => byte,
            None => return Err(self.peek_error(Code::EofWhileParsingValue)),
        };
        match peek {
            b'n' => {
                self.eat();
                self.parse_ident("ull")?;
                Ok(Value::Null)
            }
            b't' => {
                self.eat();
                self.parse_ident("rue")?;
                Ok(Value::Bool(true))
            }
            b'f' => {
                self.eat();
                self.parse_ident("alse")?;
                Ok(Value::Bool(false))
            }
            b'-' => {
                self.eat();
                self.parse_number(false)
            }
            b'0'..=b'9' => self.parse_number(true),
            b'"' => {
                self.eat();
                let text = self.parse_string()?;
                Ok(Value::String(text))
            }
            b'[' => {
                self.open()?;
                let items = self.parse_array()?;
                self.close();
                Ok(Value::Array(items))
            }
            b'{' => {
                self.open()?;
                let map = self.parse_object()?;
                self.close();
                Ok(Value::Object(map))
            }
            _ => Err(self.peek_error(Code::ExpectedSomeValue)),
        }
    }

    /// Reads the opening bracket of an array or an object, unless too many are
    /// open already. This is what bounds how deep `parse_value` calls itself.
    fn open(&mut self) -> Result<()> {
        if self.remaining_depth <= 1 {
            return Err(self.peek_error(Code::RecursionLimitExceeded));
        }
        self.remaining_depth -= 1;
        self.eat();
        Ok(())
    }

    /// Reads the closing bracket, which `parse_array` or `parse_object` has seen.
    fn close(&mut self) {
        self.remaining_depth = self.remaining_depth.saturating_add(1);
        self.eat();
    }

    /// Reads the rest of `null`, `true` or `false`.
    fn parse_ident(&mut self, rest: &str) -> Result<()> {
        for expected in rest.bytes() {
            match self.next() {
                None => return Err(self.error(Code::EofWhileParsingValue)),
                Some(byte) => {
                    if byte != expected {
                        return Err(self.error(Code::ExpectedSomeIdent));
                    }
                }
            }
        }
        Ok(())
    }

    /// Reads the items of an array, up to its `]`, which stays unread.
    fn parse_array(&mut self) -> Result<Vec<Value>> {
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let peek = match self.parse_whitespace() {
                Some(byte) => byte,
                None => return Err(self.peek_error(Code::EofWhileParsingList)),
            };
            if peek == b']' {
                return Ok(items);
            }
            if first {
                first = false;
            } else if peek == b',' {
                self.eat();
                match self.parse_whitespace() {
                    Some(b']') => return Err(self.peek_error(Code::TrailingComma)),
                    Some(_) => {}
                    None => return Err(self.peek_error(Code::EofWhileParsingValue)),
                }
            } else {
                return Err(self.peek_error(Code::ExpectedListCommaOrEnd));
            }
            let item = self.parse_value()?;
            items.push(item);
        }
    }

    /// Reads the entries of an object, up to its `}`, which stays unread.
    ///
    /// Copied from the real crate: of two entries with one key, the first keeps
    /// its place and the second gives the value.
    fn parse_object(&mut self) -> Result<Map<String, Value>> {
        let mut map = Map::new();
        let mut first = true;
        loop {
            let peek = match self.parse_whitespace() {
                Some(byte) => byte,
                None => return Err(self.peek_error(Code::EofWhileParsingObject)),
            };
            if peek == b'}' {
                return Ok(map);
            }
            if first {
                first = false;
                if peek != b'"' {
                    return Err(self.peek_error(Code::KeyMustBeAString));
                }
            } else if peek == b',' {
                self.eat();
                match self.parse_whitespace() {
                    Some(b'"') => {}
                    Some(b'}') => return Err(self.peek_error(Code::TrailingComma)),
                    Some(_) => return Err(self.peek_error(Code::KeyMustBeAString)),
                    None => return Err(self.peek_error(Code::EofWhileParsingValue)),
                }
            } else {
                return Err(self.peek_error(Code::ExpectedObjectCommaOrEnd));
            }
            self.eat();
            let key = self.parse_string()?;
            match self.parse_whitespace() {
                Some(b':') => self.eat(),
                Some(_) => return Err(self.peek_error(Code::ExpectedColon)),
                None => return Err(self.peek_error(Code::EofWhileParsingObject)),
            }
            let value = self.parse_value()?;
            map.insert(key, value);
        }
    }

    /// Reads a string whose opening quote has been read.
    fn parse_string(&mut self) -> Result<String> {
        let mut buffer: Vec<u8> = Vec::new();
        loop {
            match self.next() {
                None => return Err(self.error(Code::EofWhileParsingString)),
                Some(b'"') => break,
                Some(b'\\') => self.parse_escape(&mut buffer)?,
                Some(byte) => {
                    if byte < 0x20 {
                        return Err(self.error(Code::ControlCharacterWhileParsingString));
                    }
                    buffer.push(byte);
                }
            }
        }
        // The bytes are those of the text, which is UTF-8, and of whole characters
        // from escapes, so this can't fail.
        match String::from_utf8(buffer) {
            Ok(text) => Ok(text),
            Err(_) => Err(self.error(Code::InvalidUnicodeCodePoint)),
        }
    }

    /// Reads an escape whose `\` has been read.
    fn parse_escape(&mut self, buffer: &mut Vec<u8>) -> Result<()> {
        let escape = match self.next() {
            Some(byte) => byte,
            None => return Err(self.error(Code::EofWhileParsingString)),
        };
        match escape {
            b'"' => buffer.push(b'"'),
            b'\\' => buffer.push(b'\\'),
            b'/' => buffer.push(b'/'),
            b'b' => buffer.push(0x08),
            b'f' => buffer.push(0x0C),
            b'n' => buffer.push(b'\n'),
            b'r' => buffer.push(b'\r'),
            b't' => buffer.push(b'\t'),
            b'u' => return self.parse_unicode_escape(buffer),
            _ => return Err(self.error(Code::InvalidEscape)),
        }
        Ok(())
    }

    /// Reads the rest of a `\u` escape, and of the second one if the first is half
    /// of a pair. Copied from the real crate: a half without its other half is
    /// refused, and the message says "leading" for either half.
    fn parse_unicode_escape(&mut self, buffer: &mut Vec<u8>) -> Result<()> {
        let first = self.parse_hex4()?;
        match first {
            // The first half of a pair: the second has to follow.
            0xD800..=0xDBFF => {}
            0xDC00..=0xDFFF => {
                return Err(self.error(Code::LoneLeadingSurrogateInHexEscape));
            }
            _ => {
                push_utf8(buffer, first);
                return Ok(());
            }
        }
        match self.next() {
            None => return Err(self.error(Code::EofWhileParsingString)),
            Some(b'\\') => {}
            Some(_) => return Err(self.error(Code::UnexpectedEndOfHexEscape)),
        }
        match self.next() {
            None => return Err(self.error(Code::EofWhileParsingString)),
            Some(b'u') => {}
            Some(_) => return Err(self.error(Code::UnexpectedEndOfHexEscape)),
        }
        let second = self.parse_hex4()?;
        match second {
            0xDC00..=0xDFFF => {
                let code = (((first - 0xD800) << 10) | (second - 0xDC00)) + 0x10000;
                push_utf8(buffer, code);
                Ok(())
            }
            _ => Err(self.error(Code::LoneLeadingSurrogateInHexEscape)),
        }
    }

    /// Reads four hex digits. Copied from the real crate: it takes the four bytes
    /// at once, so with fewer left it reports the end of the text.
    fn parse_hex4(&mut self) -> Result<u32> {
        if self.bytes.len() - self.index < 4 {
            self.index = self.bytes.len();
            return Err(self.error(Code::EofWhileParsingString));
        }
        let mut code: u32 = 0;
        let mut valid = true;
        let mut count = 0;
        while count < 4 {
            match hex_value(self.peek_or_null()) {
                Some(digit) => code = code * 16 + digit,
                None => valid = false,
            }
            self.eat();
            count += 1;
        }
        if valid {
            Ok(code)
        } else {
            Err(self.error(Code::InvalidEscape))
        }
    }

    /// Reads a number whose `-`, if it has one, has been read.
    ///
    /// Copied from the real crate: an integer that fits is kept as a `u64` or an
    /// `i64`, and any other number is a float, also `-0` and an integer too long
    /// for 64 bits. A number too large for a float is refused.
    fn parse_number(&mut self, positive: bool) -> Result<Value> {
        let start = self.index;
        // The digits so far as an integer, until they no longer fit.
        let mut integer: Option<u64> = Some(0);
        // Whether every digit so far is a zero.
        let mut all_zero = true;
        let first = match self.next() {
            Some(byte) => byte,
            None => return Err(self.error(Code::EofWhileParsingValue)),
        };
        match first {
            b'0' => {
                // There can be only one leading zero.
                if self.peek_digit().is_some() {
                    return Err(self.peek_error(Code::InvalidNumber));
                }
            }
            b'1'..=b'9' => {
                all_zero = false;
                integer = Some((first - b'0') as u64);
                while let Some(digit) = self.peek_digit() {
                    self.eat();
                    integer = match integer {
                        Some(value) => match value.checked_mul(10) {
                            Some(tens) => tens.checked_add(digit as u64),
                            None => None,
                        },
                        None => None,
                    };
                }
            }
            _ => return Err(self.error(Code::InvalidNumber)),
        }
        let mut is_float = false;
        if self.peek_or_null() == b'.' {
            is_float = true;
            self.eat();
            let mut any_digit = false;
            while let Some(digit) = self.peek_digit() {
                self.eat();
                any_digit = true;
                if digit != 0 {
                    all_zero = false;
                }
            }
            if !any_digit {
                return match self.peek() {
                    Some(_) => Err(self.peek_error(Code::InvalidNumber)),
                    None => Err(self.peek_error(Code::EofWhileParsingValue)),
                };
            }
        }
        let mark = self.peek_or_null();
        if mark == b'e' || mark == b'E' {
            is_float = true;
            self.eat();
            let mut positive_exponent = true;
            let sign = self.peek_or_null();
            if sign == b'+' {
                self.eat();
            } else if sign == b'-' {
                self.eat();
                positive_exponent = false;
            }
            let first_digit = match self.next() {
                Some(byte) => byte,
                None => return Err(self.error(Code::EofWhileParsingValue)),
            };
            let mut exponent: i32 = match digit_value(first_digit) {
                Some(digit) => digit as i32,
                None => return Err(self.error(Code::InvalidNumber)),
            };
            while let Some(digit) = self.peek_digit() {
                self.eat();
                let grown = match exponent.checked_mul(10) {
                    Some(tens) => tens.checked_add(digit as i32),
                    None => None,
                };
                match grown {
                    Some(value) => exponent = value,
                    None => {
                        // The exponent is past an `i32`. The real crate stops here:
                        // the number is far too large, or else it is zero.
                        if !all_zero && positive_exponent {
                            return Err(self.error(Code::NumberOutOfRange));
                        }
                        while self.peek_digit().is_some() {
                            self.eat();
                        }
                        return self.float(if positive { 0.0 } else { -0.0 });
                    }
                }
            }
        }
        // The digits as an integer, if the number is written as one and fits.
        let whole = if is_float { None } else { integer };
        if let Some(value) = whole {
            if positive {
                return Ok(Value::Number(Number::from(value)));
            }
            // `-0` is a float, since no integer is a negative zero.
            if value == 0 {
                return self.float(-0.0);
            }
            if value <= 9_223_372_036_854_775_808 {
                let negated = 0i64.wrapping_sub(value as i64);
                return Ok(Value::Number(Number::from(negated)));
            }
            return self.float(-(value as f64));
        }
        // The standard parser gives the nearest float to the digits, as the real
        // crate does with its feature `float_roundtrip`.
        let digits = match self.text.get(start..self.index) {
            Some(digits) => digits,
            None => return Err(self.error(Code::InvalidNumber)),
        };
        let parsed: f64 = match digits.parse::<f64>() {
            Ok(parsed) => parsed,
            Err(_) => return Err(self.error(Code::InvalidNumber)),
        };
        if parsed.is_infinite() {
            return Err(self.error(Code::NumberOutOfRange));
        }
        self.float(if positive { parsed } else { -parsed })
    }

    fn float(&self, value: f64) -> Result<Value> {
        match Number::from_f64(value) {
            Some(number) => Ok(Value::Number(number)),
            None => Err(self.error(Code::NumberOutOfRange)),
        }
    }
}

/// How serde names a value that has the wrong type.
fn unexpected(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(boolean) => format!("boolean `{}`", boolean),
        Value::Number(number) => {
            if number.is_f64() {
                format!("floating point `{}`", number)
            } else {
                format!("integer `{}`", number)
            }
        }
        Value::String(text) => format!("string {:?}", text),
        Value::Array(_) => "sequence".to_string(),
        Value::Object(_) => "map".to_string(),
    }
}

fn invalid_type(value: &Value, expected: &str) -> Error {
    Error::data(format!(
        "invalid type: {}, expected {}",
        unexpected(value),
        expected
    ))
}

fn invalid_value(value: &Value, expected: &str) -> Error {
    Error::data(format!(
        "invalid value: {}, expected {}",
        unexpected(value),
        expected
    ))
}

impl FromJson for Value {
    fn from_json(value: Value) -> Result<Value> {
        Ok(value)
    }
}

impl FromJson for Number {
    fn from_json(value: Value) -> Result<Number> {
        match value {
            Value::Number(number) => Ok(number),
            other => Err(invalid_type(&other, "a JSON number")),
        }
    }
}

impl FromJson for Map<String, Value> {
    fn from_json(value: Value) -> Result<Map<String, Value>> {
        match value {
            Value::Object(map) => Ok(map),
            other => Err(invalid_type(&other, "a map")),
        }
    }
}

impl FromJson for String {
    fn from_json(value: Value) -> Result<String> {
        match value {
            Value::String(text) => Ok(text),
            other => Err(invalid_type(&other, "a string")),
        }
    }
}

impl FromJson for bool {
    fn from_json(value: Value) -> Result<bool> {
        match value {
            Value::Bool(boolean) => Ok(boolean),
            other => Err(invalid_type(&other, "a boolean")),
        }
    }
}

impl FromJson for () {
    fn from_json(value: Value) -> Result<()> {
        match value {
            Value::Null => Ok(()),
            other => Err(invalid_type(&other, "unit")),
        }
    }
}

// An integer has to be written as one, and has to fit: `1.0` is not a `u8`.
macro_rules! integer_from_json {
    ($($ty:ident)*) => {$(
        impl FromJson for $ty {
            fn from_json(value: Value) -> Result<$ty> {
                let name = stringify!($ty);
                let fitted = match &value {
                    Value::Number(number) => match number.as_u64() {
                        Some(unsigned) => <$ty>::try_from(unsigned).ok(),
                        None => match number.as_i64() {
                            Some(signed) => <$ty>::try_from(signed).ok(),
                            None => return Err(invalid_type(&value, name)),
                        },
                    },
                    _ => return Err(invalid_type(&value, name)),
                };
                match fitted {
                    Some(integer) => Ok(integer),
                    None => Err(invalid_value(&value, name)),
                }
            }
        }
    )*};
}

integer_from_json! { i8 i16 i32 i64 isize u8 u16 u32 u64 usize }

// A float may be written as an integer.
impl FromJson for f64 {
    fn from_json(value: Value) -> Result<f64> {
        match value.as_f64() {
            Some(float) => Ok(float),
            None => Err(invalid_type(&value, "f64")),
        }
    }
}

// An integer becomes the nearest `f32` in one step, as in the real crate. Going
// through an `f64` would round twice, and now and then give the other neighbour.
impl FromJson for f32 {
    fn from_json(value: Value) -> Result<f32> {
        if let Some(unsigned) = value.as_u64() {
            return Ok(unsigned as f32);
        }
        if let Some(signed) = value.as_i64() {
            return Ok(signed as f32);
        }
        match value.as_f64() {
            Some(float) => Ok(float as f32),
            None => Err(invalid_type(&value, "f32")),
        }
    }
}

impl<T: FromJson> FromJson for Option<T> {
    fn from_json(value: Value) -> Result<Option<T>> {
        match value {
            Value::Null => Ok(None),
            other => match T::from_json(other) {
                Ok(inner) => Ok(Some(inner)),
                Err(error) => Err(error),
            },
        }
    }
}

impl<T: FromJson> FromJson for Vec<T> {
    fn from_json(value: Value) -> Result<Vec<T>> {
        match value {
            Value::Array(items) => {
                let mut list = Vec::with_capacity(items.len());
                for item in items {
                    list.push(T::from_json(item)?);
                }
                Ok(list)
            }
            other => Err(invalid_type(&other, "a sequence")),
        }
    }
}
