use num_traits::FromPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serializer};
use std::str::FromStr;

/// Reads a decimal number, in plain or scientific notation.
fn parse_decimal<E: serde::de::Error>(text: &str) -> Result<Decimal, E> {
    Decimal::from_str(text)
        .or_else(|_| Decimal::from_scientific(text))
        .ok()
        // The decimal library refuses some numbers with many digits or a large negative
        // exponent. These are rounded instead.
        .or_else(|| text.parse::<f64>().ok().and_then(Decimal::from_f64))
        .ok_or_else(|| {
            E::custom(format!(
                "`{text}` is not a decimal number, or it is out of the supported range"
            ))
        })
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
    use super::JsonDecimal;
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
    fn overlong_numbers_are_rounded() {
        // More significant digits than `Decimal` can hold.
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
