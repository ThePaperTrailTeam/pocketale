use std::fmt;

/// A fault in the data of a data.win file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file does not start with `FORM`.
    BadMagic,
    /// The data stops before the end of the item that `what` names.
    Truncated { at: usize, what: &'static str },
    /// A pointer at `at` points to `target`, which is outside the file.
    BadPointer { at: usize, target: usize },
    /// The string at `at` is not UTF-8.
    Utf8 { at: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::BadMagic => write!(f, "the file does not start with FORM"),
            Error::Truncated { at, what } => {
                write!(f, "the data stops at byte {at}, in the {what}")
            }
            Error::BadPointer { at, target } => {
                write!(
                    f,
                    "the pointer at byte {at} points outside the file, to byte {target}"
                )
            }
            Error::Utf8 { at } => write!(f, "the string at byte {at} is not UTF-8"),
        }
    }
}

impl std::error::Error for Error {}
