use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serializer};
use std::str::FromStr;

/// A `Decimal` that serializes to a JSON number as the exact decimal text of its
/// value, and deserializes from a JSON number (or a quoted number) as that exact
/// decimal, without going through `f64`.
///
/// This exists for the layout coordinates (defect B4). They used to travel
/// `f64 -> Decimal::from_f64 -> Decimal::to_f64 -> f64` on every round trip, and
/// `Decimal::from_f64` trims the value to about 16 significant digits — a heuristic
/// that is not the inverse of `Decimal::to_f64`. Reading, writing and reading again
/// could therefore change the last digit of a coordinate (14 of the repository's 52
/// models were affected), breaking the round-trip equality the format should have.
///
/// With `serde_json`'s `arbitrary_precision` feature the number text is kept as
/// written, so a coordinate read from a file is stored exactly and written back
/// exactly. A number that `Decimal` cannot hold exactly (more than 28 significant
/// digits, or an exponent beyond its range) falls back to the old lossy `f64`
/// conversion, so such a file still reads.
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
        let decimal = Decimal::from_str(text).unwrap_or_else(|_| {
            crate::utils::decimal_or_default(text.parse::<f64>().unwrap_or_default())
        });
        Ok(JsonDecimal(decimal))
    }
}

#[cfg(test)]
mod tests {
    use super::JsonDecimal;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    #[test]
    fn json_decimal_round_trips_exactly() {
        // A coordinate with 17 significant digits — the shape that broke the old
        // `f64` round trip (defect B4).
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
    fn json_decimal_falls_back_for_overlong_numbers() {
        // More than 28 significant digits: `Decimal` cannot hold it exactly, so the
        // value falls back to the lossy `f64` conversion instead of failing.
        let long: JsonDecimal = serde_json::from_str("1.00000000000000000000000000001").unwrap();
        assert_ne!(long.0, Decimal::default());
    }
}

/// A `Decimal` for the XML side: XML values are strings, so this serializes to the
/// exact decimal text and deserializes from it, without the `f64` detour that made
/// the JSON coordinates unstable (defect B4) and would make the XML coordinates
/// unstable in the same way (defect B5).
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
        let text = text.trim();
        let decimal = std::str::FromStr::from_str(text).unwrap_or_else(|_| {
            crate::utils::decimal_or_default(text.parse::<f64>().unwrap_or_default())
        });
        Ok(XmlDecimal(decimal))
    }
}
