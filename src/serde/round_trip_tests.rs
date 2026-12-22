//! Regression tests for defect B4: reading a BMA JSON model, writing it and
//! reading it again changed the model in 14 of the repository's 52 JSON models.
//!
//! The cause was the layout coordinates: they travelled `f64 -> Decimal::from_f64`
//! when reading and `Decimal::to_f64` when writing, and `Decimal::from_f64` trims
//! the value to about 16 significant digits — a heuristic that is not the inverse
//! of `Decimal::to_f64`, so the last digit of a coordinate could shift on every
//! round trip (the network part, whose formulas are text and whose ids are
//! integers, was always equal). The coordinates now travel as exact decimal text
//! (`serde::decimal::JsonDecimal` with `serde_json`'s `arbitrary_precision`), so
//! every one of the 52 models round-trips to an equal model, and writing is
//! stable: writing the re-read model gives the same bytes again.
//!
//! The 52 models are the ones the crate's own `serde::tests::test_json_models_have_no_errors`
//! walks: every `*.json` file of `models/json-repo`, `models/json-export-from-repo`
//! and `models/json-export-from-tool` (9 + 27 + 16).

use biodivine_lib_io_bma::BmaModel;

fn model_files() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for folder in [
        "./models/json-repo",
        "./models/json-export-from-repo",
        "./models/json-export-from-tool",
    ] {
        for entry in std::fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

#[test]
fn b4_json_read_write_read_gives_an_equal_model_for_all_repository_models() {
    let mut count = 0;
    for path in model_files() {
        count += 1;
        let data = std::fs::read_to_string(&path).unwrap();
        let first = BmaModel::from_json_string(&data)
            .unwrap_or_else(|e| panic!("{} does not read: {e}", path.display()));
        let written = first
            .to_json_string()
            .unwrap_or_else(|e| panic!("{} does not write: {e}", path.display()));
        let second = BmaModel::from_json_string(&written)
            .unwrap_or_else(|e| panic!("the written {} does not read back: {e}", path.display()));
        assert_eq!(
            first,
            second,
            "reading, writing and reading again changed the model at {}",
            path.display()
        );
        let rewritten = second.to_json_string().unwrap();
        assert_eq!(
            written,
            rewritten,
            "writing the re-read model changed the bytes at {}",
            path.display()
        );
    }
    assert_eq!(
        count, 52,
        "expected the repository's 52 JSON models, found {count}"
    );
}

/// The exact case the defect was found on: a coordinate with 17 significant digits
/// survived the old `f64` round trip with a different last digit.
#[test]
fn b4_seventeen_digit_coordinates_survive_the_round_trip() {
    let json = r#"{"Model":{"Name":"t","Variables":[{"Id":1,"Name":"a","RangeFrom":0,"RangeTo":1,"Formula":"0"}],"Relationships":[]},
                  "Layout":{"Variables":[{"Id":1,"Name":"a","PositionX":283.57984357092943,"PositionY":1165.668207542635,"Angle":294.8731848482922}],"Containers":[],"Description":""}}"#;
    let first = BmaModel::from_json_string(json).unwrap();
    let written = first.to_json_string().unwrap();
    assert!(
        written.contains("283.57984357092943"),
        "the coordinate text was lost: {written}"
    );
    let second = BmaModel::from_json_string(&written).unwrap();
    assert_eq!(first, second);
}
