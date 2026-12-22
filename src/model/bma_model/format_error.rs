use thiserror::Error;

/// Why reading or writing the text of a BMA model failed.
///
/// The variant says which of the two file formats was involved. The error holds plain data and
/// not the error types of the JSON and XML libraries used internally, so those libraries can be
/// updated or replaced without breaking the callers.
#[derive(Clone, Debug, Error, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum BmaFormatError {
    /// The JSON text could not be read, or the model could not be written as JSON.
    #[error("the JSON could not be read or written: {message}")]
    #[non_exhaustive]
    Json {
        /// What went wrong. When the position is known, the message mentions it as well.
        message: String,
        /// The line and the column (both counted from one) at which reading stopped, or `None`
        /// when the problem is not tied to a place in the text.
        position: Option<(usize, usize)>,
    },
    /// The XML text could not be read, or the model could not be written as XML.
    #[error("the XML could not be read or written: {message}")]
    #[non_exhaustive]
    Xml {
        /// What went wrong. When the position is known, the message mentions it.
        message: String,
    },
}

// These are not `From` implementations, because a trait implementation is always public and
// would make the two libraries a part of the API.
impl BmaFormatError {
    pub(crate) fn from_json_error(error: &serde_json::Error) -> Self {
        BmaFormatError::Json {
            message: error.to_string(),
            // The library reports line zero when it does not know the position.
            position: (error.line() > 0).then(|| (error.line(), error.column())),
        }
    }

    pub(crate) fn from_xml_error(error: &serde_xml_rs::Error) -> Self {
        BmaFormatError::Xml {
            message: error.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{BmaFormatError, BmaModel};

    #[test]
    fn json_error_holds_the_position() {
        let error = BmaModel::from_json_string("{\n  \"Model\": !\n}").unwrap_err();
        let BmaFormatError::Json { message, position } = &error else {
            panic!("expected a JSON error, got {error:?}");
        };
        assert_eq!(*position, Some((2, 12)));
        assert!(error.to_string().contains(message.as_str()));
    }

    #[test]
    fn xml_error_holds_the_message() {
        let error = BmaModel::from_xml_string("<Model><Variables></Model>").unwrap_err();
        let BmaFormatError::Xml { message } = &error else {
            panic!("expected an XML error, got {error:?}");
        };
        assert!(!message.is_empty());
        assert!(error.to_string().contains(message.as_str()));
    }
}
