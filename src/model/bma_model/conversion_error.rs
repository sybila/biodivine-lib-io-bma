use crate::update_function::EvaluationError;
use thiserror::Error;

/// Why a conversion between the BMA types and the types of `biodivine-lib-param-bn` failed.
///
/// Used in both directions: from [`BmaModel`](crate::BmaModel) to
/// [`BooleanNetwork`](biodivine_lib_param_bn::BooleanNetwork) and back. For example, a network
/// with uninterpreted functions has no BMA equivalent:
///
/// ```
/// use biodivine_lib_io_bma::{BmaModel, BooleanNetworkConversionError};
/// use biodivine_lib_param_bn::BooleanNetwork;
///
/// let network = BooleanNetwork::try_from("a -> b\n$a: true\n$b: f(a)").unwrap();
/// assert_eq!(
///     BmaModel::try_from(&network).unwrap_err(),
///     BooleanNetworkConversionError::ExplicitParameters {
///         names: vec!["f".to_string()]
///     }
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Error)]
#[non_exhaustive]
pub enum BooleanNetworkConversionError {
    /// The network uses uninterpreted functions, which BMA cannot express.
    #[error("the Boolean network uses the uninterpreted functions {names:?}")]
    ExplicitParameters {
        /// The names of the uninterpreted functions, in the order of the network.
        names: Vec<String>,
    },
    /// Some variables of the network have no update function.
    #[error("the variables {variables:?} of the Boolean network have no update function")]
    ImplicitParameters {
        /// The names of the variables, in the order of the network.
        variables: Vec<String>,
    },
    /// A single update function uses uninterpreted functions, which BMA cannot express.
    #[error("the update function uses {count} uninterpreted function(s)")]
    ParametrizedFunction {
        /// The number of different uninterpreted functions in the update function.
        count: usize,
    },
    /// An update function of the BMA model could not be evaluated.
    #[error("a BMA update function cannot be evaluated: {0}")]
    Evaluation(#[from] EvaluationError),
    /// The function table of a BMA variable does not describe a function.
    #[error("the function table of the BMA variable `{var_id}` is not valid: {reason}")]
    InvalidFunctionTable {
        /// The variable with the invalid table.
        var_id: u32,
        /// What is wrong with the table.
        reason: String,
    },
    /// The converted model was refused by `biodivine-lib-param-bn`.
    #[error("the converted Boolean network is not valid: {message}")]
    InvalidNetwork {
        /// The message of `biodivine-lib-param-bn`, which reports its errors as text.
        message: String,
    },
}

impl BooleanNetworkConversionError {
    /// Wraps an error message of `biodivine-lib-param-bn`.
    pub(crate) fn invalid_network(message: String) -> Self {
        BooleanNetworkConversionError::InvalidNetwork { message }
    }
}
