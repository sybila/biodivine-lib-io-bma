//! The decimal number at the API boundary of the crate.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};
use std::str::FromStr;

/// A decimal number, as the crate's API holds one.
///
/// The layout of a BMA model carries decimal numbers — positions, the rotation angle, the zoom
/// level, the pan — and the arithmetic of the evaluation normalises levels through decimals.
/// The crate's public API holds them through this newtype, so that `rust_decimal` does not
/// appear in a public signature: build one with [`BmaDecimal::from_str`],
/// [`BmaDecimal::from_f64`] or the `From` conversions, read one with [`BmaDecimal::to_f64`] or
/// [`Display`](fmt::Display). Inside the crate the decimal library is used directly.
///
/// ```
/// use biodivine_lib_io_bma::BmaDecimal;
///
/// let x = BmaDecimal::from_str("1.5").expect("a decimal");
/// assert_eq!(x.to_f64(), 1.5);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct BmaDecimal(Decimal);

impl BmaDecimal {
    /// The decimal from its text, when the text is a decimal number.
    ///
    /// Not the [`std::str::FromStr`] trait on purpose: the trait's error type would have to
    /// carry the decimal library's own error, which would make that library part of this API; an
    /// `Option` says everything a caller can act on here.
    #[allow(clippy::should_implement_trait)]
    #[must_use]
    pub fn from_str(value: &str) -> Option<Self> {
        Decimal::from_str(value).ok().map(BmaDecimal)
    }

    /// The decimal as an `f64` (lossy beyond the precision of the decimal).
    #[must_use]
    pub fn to_f64(&self) -> f64 {
        use num_traits::cast::NumCast;
        NumCast::from(self.0).unwrap_or(f64::NAN)
    }

    /// The decimal from an `f64`, or `None` when the value is not finite or its magnitude is
    /// too large for a decimal (above roughly `7.9e28`).
    #[must_use]
    pub fn from_f64(value: f64) -> Option<Self> {
        Decimal::from_f64_retain(value).map(BmaDecimal)
    }

    /// The underlying decimal, for the crate's own arithmetic.
    pub(crate) fn decimal(&self) -> Decimal {
        self.0
    }

    /// The decimal from the underlying value, for the crate's own conversion sites.
    pub(crate) fn from_decimal(value: Decimal) -> Self {
        BmaDecimal(value)
    }
}

impl From<i32> for BmaDecimal {
    fn from(value: i32) -> Self {
        BmaDecimal(Decimal::from(value))
    }
}

impl From<u32> for BmaDecimal {
    fn from(value: u32) -> Self {
        BmaDecimal(Decimal::from(value))
    }
}

impl From<i64> for BmaDecimal {
    fn from(value: i64) -> Self {
        BmaDecimal(Decimal::from(value))
    }
}

impl From<usize> for BmaDecimal {
    fn from(value: usize) -> Self {
        BmaDecimal(Decimal::from(value))
    }
}

impl Display for BmaDecimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use crate::BmaDecimal;

    #[test]
    fn conversions_from_numbers_agree_with_text() {
        let expected = BmaDecimal::from_str("7").unwrap();
        assert_eq!(BmaDecimal::from(7i32), expected);
        assert_eq!(BmaDecimal::from(7u32), expected);
        assert_eq!(BmaDecimal::from(7i64), expected);
        assert_eq!(BmaDecimal::from(7usize), expected);
        assert_eq!(BmaDecimal::from_f64(7.0), Some(expected));
        assert_eq!(expected.to_string(), "7");
        assert_eq!(BmaDecimal::from_str("seven"), None);
    }

    #[test]
    fn values_out_of_range_are_refused() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, -8e28] {
            assert_eq!(BmaDecimal::from_f64(value), None, "{value}");
        }
        assert!(BmaDecimal::from_f64(7.9e28).is_some());
    }
}
