use serde::{Deserialize, Serialize};
use thiserror::Error;

/// This is an internal error type for the parsing process. The public API for this is
/// [`InvalidBmaExpression`]. The difference is that this error does
/// not contain the original input string.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Error)]
#[error("Invalid expression: {message} at position `{position}`")]
pub(crate) struct ParserError {
    pub position: usize,
    pub message: String,
}

impl ParserError {
    pub fn at(position: usize, message: impl Into<String>) -> ParserError {
        ParserError {
            position,
            message: message.into(),
        }
    }
}

/// An error raised when an update function expression is invalid and cannot be parsed correctly.
///
/// The error carries the data of the failure: the expression as it was written, the position
/// within it where the parser stopped, and what it expected there. A model read from a file
/// keeps the failure through [`Formula::Invalid`](crate::Formula::Invalid), so a reader of
/// the model can report exactly which formula of which variable does not read.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, Error)]
#[error("Invalid expression `{expression}`: {message} at position `{position}`")]
pub struct InvalidBmaExpression {
    expression: String,
    position: usize,
    message: String,
}

impl InvalidBmaExpression {
    /// The error for `expression`, which the parser refused at `position` because `message`
    /// says what it found there instead of what the grammar allows.
    pub fn new(expression: impl Into<String>, position: usize, message: impl Into<String>) -> Self {
        InvalidBmaExpression {
            expression: expression.into(),
            position,
            message: message.into(),
        }
    }

    /// The expression as it was written.
    #[must_use]
    pub fn expression_text(&self) -> &str {
        &self.expression
    }

    /// The position within the expression where the parser stopped.
    #[must_use]
    pub fn position(&self) -> usize {
        self.position
    }

    /// What the parser found instead of what the grammar allows.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    pub(crate) fn from_parser_error(error: ParserError, expression: String) -> Self {
        InvalidBmaExpression {
            expression,
            position: error.position,
            message: error.message,
        }
    }
}
