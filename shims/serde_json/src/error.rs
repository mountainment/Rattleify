//! The error of `from_str` and of the conversions.

use std::fmt;

/// Why a JSON text could not be read, or a value could not be converted.
///
/// It prints as the real crate's error does: the message, followed by
/// `at line L column C` when a position in the text is known.
pub struct Error {
    message: String,
    category: Category,
    line: usize,
    column: usize,
}

/// `Result` with this crate's [`Error`], as `serde_json::Result` is.
pub type Result<T> = std::result::Result<T, Error>;

/// What kind of failure an [`Error`] is.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Category {
    /// Never produced here: the stand-in does no IO.
    Io,
    /// The text is not JSON.
    Syntax,
    /// The text is JSON, but not of the type that was asked for.
    Data,
    /// The text ended in the middle of a value.
    Eof,
}

impl Error {
    /// A failure at a place in the text. `line` starts at 1, and `column` counts the
    /// bytes read on that line, as the real crate counts them.
    pub(crate) fn at(message: &str, category: Category, line: usize, column: usize) -> Error {
        Error {
            message: message.to_string(),
            category,
            line,
            column,
        }
    }

    /// A failure with no place in a text, such as a value of the wrong type.
    pub(crate) fn data(message: String) -> Error {
        Error {
            message,
            category: Category::Data,
            line: 0,
            column: 0,
        }
    }

    /// The line of the failure, from 1, or 0 if it has no place in a text.
    pub fn line(&self) -> usize {
        self.line
    }

    /// The number of bytes read on that line when the failure was found.
    pub fn column(&self) -> usize {
        self.column
    }

    /// The kind of failure.
    pub fn classify(&self) -> Category {
        self.category
    }

    /// Always false: the stand-in does no IO.
    pub fn is_io(&self) -> bool {
        self.category == Category::Io
    }

    /// Whether the text is not JSON.
    pub fn is_syntax(&self) -> bool {
        self.category == Category::Syntax
    }

    /// Whether the text is JSON of another type than was asked for.
    pub fn is_data(&self) -> bool {
        self.category == Category::Data
    }

    /// Whether the text ended too soon.
    pub fn is_eof(&self) -> bool {
        self.category == Category::Eof
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            f.write_str(&self.message)
        } else {
            write!(
                f,
                "{} at line {} column {}",
                self.message, self.line, self.column
            )
        }
    }
}

// The real crate prints its error this way too, since `unwrap` shows it.
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Error({:?}, line: {}, column: {})",
            self.message, self.line, self.column
        )
    }
}

impl std::error::Error for Error {}
