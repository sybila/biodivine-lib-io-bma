use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serializer};
use std::str::FromStr;

/// Reads a decimal number, in plain or scientific notation.
fn parse_decimal<E: serde::de::Error>(text: &str) -> Result<Decimal, E> {
    // The decimal library also reads scientific notation, but it refuses or rounds some numbers
    // with many digits that it reads correctly in plain notation.
    let plain = to_plain_notation(text);
    Decimal::from_str(plain.as_deref().unwrap_or(text)).map_err(|_| {
        E::custom(format!(
            "`{text}` is not a decimal number, or it is out of the supported range"
        ))
    })
}

/// Converts a number such as `12.5e-3` to plain notation (`0.0125`) by moving the decimal
/// point, which keeps all digits. Returns `None` when the text is not a number in scientific
/// notation, or when the number is far too large for a `Decimal`.
fn to_plain_notation(text: &str) -> Option<String> {
    // A `Decimal` has at most 29 digits before the point and 28 digits after it. This margin
    // bounds the number of zeros that are written.
    const MARGIN: i64 = 40;

    let (mantissa, exponent) = text.split_once(['e', 'E'])?;
    let exponent: i64 = i64::from(exponent.parse::<i32>().ok()?);
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", mantissa.strip_prefix('+').unwrap_or(mantissa)),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fraction}");
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }

    let significant = digits.trim_start_matches('0');
    let leading_zeros = i64::try_from(digits.len() - significant.len()).ok()?;
    // The number of digits before the decimal point; negative when zeros follow the point.
    let point = i64::try_from(whole.len()).ok()? - leading_zeros + exponent;
    if significant.is_empty() || point < -MARGIN {
        return Some("0".to_string());
    }
    if point > MARGIN {
        return None;
    }
    if point <= 0 {
        let zeros = "0".repeat(usize::try_from(-point).ok()?);
        return Some(format!("{sign}0.{zeros}{significant}"));
    }
    let point = usize::try_from(point).ok()?;
    if point >= significant.len() {
        Some(format!("{sign}{significant:0<point$}"))
    } else {
        let (whole, fraction) = significant.split_at(point);
        Some(format!("{sign}{whole}.{fraction}"))
    }
}

/// A `Decimal` that serializes to a JSON number as the exact decimal text of its
/// value, and deserializes from a JSON number (or a quoted number) as that exact
/// decimal, without going through `f64`.
///
/// This exists for the layout coordinates. They used to travel
/// `f64 -> Decimal::from_f64 -> Decimal::to_f64 -> f64` on every round trip, and
/// `Decimal::from_f64` trims the value to about 16 significant digits — a heuristic
/// that is not the inverse of `Decimal::to_f64`. Reading, writing and reading again
/// could therefore change the last digit of a coordinate (14 of the repository's 52
/// models were affected), breaking the round-trip equality the format should have.
///
/// With `serde_json`'s `arbitrary_precision` feature the number text is kept as
/// written, so a coordinate read from a file is stored exactly and written back
/// exactly. A number with more digits than `Decimal` can hold (about 28) is rounded.
/// Text that is not a number, and a number beyond the range of `Decimal`, is an error.
#[derive(Clone, Debug, Default)]
pub(crate) struct JsonDecimal(pub(crate) Decimal);

impl serde::Serialize for JsonDecimal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let text = self.0.to_string();
        let number = text
            .parse::<serde_json::Number>()
            .map_err(serde::ser::Error::custom)?;
        number.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for JsonDecimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let text = match &value {
            serde_json::Value::Number(number) => number.as_str(),
            serde_json::Value::String(string) => string.trim_matches('"'),
            other => {
                return Err(<D::Error as serde::de::Error>::custom(format!(
                    "expected a number, but got {other}"
                )));
            }
        };
        parse_decimal(text).map(JsonDecimal)
    }
}

#[cfg(test)]
mod tests {
    use super::{JsonDecimal, to_plain_notation};
    use crate::{BmaFormatError, BmaModel};
    use rust_decimal::Decimal;
    use std::str::FromStr;

    #[test]
    fn json_decimal_round_trips_exactly() {
        // A coordinate with 17 significant digits — the shape that broke the old
        // `f64` round trip.
        let json = "283.57984357092943";
        let value: JsonDecimal = serde_json::from_str(json).unwrap();
        assert_eq!(value.0, Decimal::from_str("283.57984357092943").unwrap());
        let written = serde_json::to_string(&value).unwrap();
        assert_eq!(written, "283.57984357092943");
    }

    #[test]
    fn json_decimal_accepts_quoted_numbers_and_exponents() {
        let quoted: JsonDecimal = serde_json::from_str("\"\\\"1.5\\\"\"").unwrap();
        assert_eq!(quoted.0, Decimal::from_str("1.5").unwrap());
        let exponent: JsonDecimal = serde_json::from_str("1e5").unwrap();
        assert_eq!(exponent.0, Decimal::from_str("100000").unwrap());
    }

    #[test]
    fn overlong_numbers_are_rounded_to_the_nearest_decimal() {
        // More significant digits than `Decimal` can hold. All digits that fit are kept.
        for (text, expected) in [
            (
                "283.12345678901234567890123456789012",
                "283.12345678901234567890123457",
            ),
            (
                "12345678901234567890123456789012345678e-10",
                "1234567890123456789012345678.9",
            ),
            (
                "-0.0012345678901234567890123456789012345e+5",
                "-123.45678901234567890123456789",
            ),
            (
                "1234567890123456789012345678901234567890e-60",
                "0.0000000000000000000012345679",
            ),
            ("1234567890123456789012345678901234567890e-90", "0"),
            ("0.5e-1000000000", "0"),
            ("0e1000000000", "0"),
        ] {
            let value: JsonDecimal = serde_json::from_str(text).unwrap();
            assert_eq!(value.0, Decimal::from_str(expected).unwrap(), "{text}");
        }
    }

    #[test]
    fn plain_notation_moves_the_decimal_point() {
        for (text, expected) in [
            ("12.5e-3", Some("0.0125")),
            ("12.5e0", Some("12.5")),
            ("-12.5E1", Some("-125")),
            ("+0.0125e+5", Some("1250")),
            (".5e1", Some("5")),
            ("1e999999999", None),
            ("1.5", None),
            ("e5", None),
            ("1.2.3e5", None),
            ("1e5e5", None),
        ] {
            assert_eq!(to_plain_notation(text).as_deref(), expected, "{text}");
        }
    }

    #[test]
    fn numbers_below_the_precision_are_rounded() {
        let long: JsonDecimal =
            serde_json::from_str("1.50000000000000000000000000000000001").unwrap();
        assert_eq!(long.0, Decimal::from_str("1.5").unwrap());
        let tiny: JsonDecimal = serde_json::from_str("1e-40").unwrap();
        assert_eq!(tiny.0, Decimal::ZERO);
    }

    #[test]
    fn exponents_keep_all_digits() {
        // An `f64` cannot hold this many digits.
        let value: JsonDecimal = serde_json::from_str("1.2345678901234567890123e2").unwrap();
        assert_eq!(
            value.0,
            Decimal::from_str("123.45678901234567890123").unwrap()
        );
    }

    #[test]
    fn invalid_numbers_are_errors() {
        for json in ["\"abc\"", "\"\"", "\"NaN\"", "1e300", "true", "null"] {
            let result = serde_json::from_str::<JsonDecimal>(json);
            assert!(result.is_err(), "`{json}` was read as {result:?}");
        }
    }

    #[test]
    fn invalid_coordinates_are_format_errors() {
        let json = |x: &str| {
            format!(
                r#"{{"Model":{{"Name":"","Variables":[],"Relationships":[]}},
                "Layout":{{"Variables":[{{"Id":1,"Name":"a","PositionX":{x},"PositionY":0}}]}}}}"#
            )
        };
        assert!(BmaModel::from_json_string(&json("1.5")).is_ok());
        let error = BmaModel::from_json_string(&json("\"abc\"")).unwrap_err();
        assert!(matches!(error, BmaFormatError::Json { .. }));
        assert!(error.to_string().contains("abc"), "{error}");

        let xml = |x: &str| {
            format!(
                r#"<Model Name=""><Variables><Variable Id="1" Name="a"><RangeFrom>0</RangeFrom>
                <RangeTo>1</RangeTo><PositionX>{x}</PositionX></Variable></Variables></Model>"#
            )
        };
        assert!(BmaModel::from_xml_string(&xml(" 1.5 ")).is_ok());
        for invalid in ["abc", "1e300"] {
            let error = BmaModel::from_xml_string(&xml(invalid)).unwrap_err();
            assert!(matches!(error, BmaFormatError::Xml { .. }));
            assert!(error.to_string().contains(invalid), "{error}");
        }
    }
}

/// A `Decimal` for the XML side: XML values are strings, so this serializes to the
/// exact decimal text and deserializes from it under the same rules as [`JsonDecimal`].
#[derive(Clone, Debug, Default)]
pub(crate) struct XmlDecimal(pub(crate) Decimal);

impl serde::Serialize for XmlDecimal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.to_string())
    }
}

impl<'de> Deserialize<'de> for XmlDecimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse_decimal(text.trim()).map(XmlDecimal)
    }
}
