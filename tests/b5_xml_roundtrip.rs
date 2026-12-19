//! Regression tests for defect B5: reading a JSON model, writing it as XML and
//! reading it back never gave an equal model (0 of the repository's 52 models),
//! although the network part was always equal.
//!
//! Three causes, all fixed:
//!
//! 1. The XML export converted the network variables alone, so every layout
//!    entry — type, position, container, cell — was dropped (the XML format
//!    stores the functional and layout information of a variable together).
//! 2. The `Layout` element was written unconditionally, turning "no zoom/pan"
//!    into "zoom 0, pan (0, 0)" on the way back.
//! 3. The coordinates travelled through `f64` like the JSON ones did before
//!    defect B4's fix; they are now exact decimal text (`XmlDecimal`).
//!
//! What remains is not expressible in the BMA XML format at all: the XML
//! `<Variable>` element has no description and stores exactly one name per
//! variable, and metadata survives only under the three keys `biocheck_version`,
//! `created_date` and `modified_date`. [`BmaModel::xml_expressiveness_issues`]
//! lists those parts, and the tests below check that the round trip changes
//! nothing beyond them — for every one of the 52 repository models.

use biodivine_lib_io_bma::{BmaLayout, BmaModel, BmaNetwork, BmaVariable, XmlExpressivenessIssue};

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
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Apply to a model exactly the differences the report says the XML
/// representation cannot preserve, so that it can be compared with the result
/// of the round trip.
fn without_reported_losses(mut model: BmaModel) -> BmaModel {
    for issue in model.xml_expressiveness_issues() {
        match issue {
            XmlExpressivenessIssue::LayoutVariableDescription { variable_id, .. } => {
                if let Some(lv) = model
                    .layout
                    .variables
                    .iter_mut()
                    .find(|v| v.id == variable_id)
                {
                    lv.description = String::new();
                }
            }
            XmlExpressivenessIssue::LayoutVariableNameDiffers {
                variable_id,
                kept_name,
                ..
            } => {
                if let Some(lv) = model
                    .layout
                    .variables
                    .iter_mut()
                    .find(|v| v.id == variable_id)
                {
                    lv.name = kept_name;
                }
            }
            XmlExpressivenessIssue::MetadataKey { key } => {
                model.metadata.remove(&key);
            }
            // The enum is `#[non_exhaustive]`; a future variant cannot occur here
            // because the round trip below is asserted equal for the current ones.
            _ => {}
        }
    }
    model
}

#[test]
fn b5_xml_round_trip_changes_nothing_beyond_what_is_reported() {
    let mut count = 0;
    let mut clean = 0;
    for path in model_files() {
        count += 1;
        let data = std::fs::read_to_string(&path).unwrap();
        let first = BmaModel::from_json_string(&data)
            .unwrap_or_else(|e| panic!("{} does not read: {e}", path.display()));
        let xml = first
            .to_xml_string()
            .unwrap_or_else(|e| panic!("{} does not write as XML: {e}", path.display()));
        let second = BmaModel::from_xml_string(&xml)
            .unwrap_or_else(|e| panic!("the XML of {} does not read back: {e}", path.display()));

        let issues = first.xml_expressiveness_issues();
        if issues.is_empty() {
            clean += 1;
            assert_eq!(
                first,
                second,
                "a model with no reported loss changed in the XML round trip at {}",
                path.display()
            );
        }
        assert_eq!(
            without_reported_losses(first),
            second,
            "the XML round trip of {} changed something beyond the reported losses",
            path.display()
        );
    }
    assert_eq!(
        count, 52,
        "expected the repository's 52 JSON models, found {count}"
    );
    // 17 of the 52 models carry a layout description or a layout name that
    // differs from the network name; the other 35 round-trip exactly.
    assert_eq!(
        clean, 35,
        "expected 35 of the 52 models to round-trip to an exactly equal model"
    );
}

#[test]
fn b5_zoom_pan_and_layout_survive_when_present() {
    use rust_decimal::Decimal;
    use std::str::FromStr;

    let network = BmaNetwork::new(vec![BmaVariable::new_boolean(1, "a", None)], Vec::new());
    let mut layout = BmaLayout::default();
    // Every XML `<Variable>` carries its layout information, so a model whose
    // network variable has no layout entry comes back from the round trip with a
    // default one fabricated (an asymmetry of the XML format, recorded in
    // findings.md; real BMA models always describe their layout). Use the
    // realistic shape here.
    layout
        .variables
        .push(biodivine_lib_io_bma::BmaLayoutVariable::new(1, "a", None));
    layout.zoom_level = Some(Decimal::from_str("44.76").unwrap());
    layout.pan = Some((
        Decimal::from_str("-3.5").unwrap(),
        Decimal::from_str("428").unwrap(),
    ));
    let model = BmaModel::new(network, layout, Default::default());

    let xml = model.to_xml_string().unwrap();
    assert!(
        xml.contains("<Layout>"),
        "the Layout element should be written"
    );
    let back = BmaModel::from_xml_string(&xml).unwrap();
    assert_eq!(model, back, "zoom and pan should survive the round trip");
}

#[test]
fn b5_unexpressible_parts_are_reported_and_are_the_only_ones_lost() {
    let network = BmaNetwork::new(vec![BmaVariable::new_boolean(1, "a", None)], Vec::new());
    let mut layout = BmaLayout::default();
    layout
        .variables
        .push(biodivine_lib_io_bma::BmaLayoutVariable::new(
            1,
            "the layout name",
            None,
        ));
    layout.variables[0].description = "a description XML cannot hold".to_string();
    let mut metadata = std::collections::BTreeMap::new();
    metadata.insert("x-custom".to_string(), "1".to_string());
    metadata.insert("biocheck_version".to_string(), "3".to_string());
    let model = BmaModel::new(network, layout, metadata);

    let issues = model.xml_expressiveness_issues();
    assert_eq!(
        issues,
        vec![
            XmlExpressivenessIssue::LayoutVariableDescription {
                variable_id: 1,
                description: "a description XML cannot hold".to_string(),
            },
            XmlExpressivenessIssue::LayoutVariableNameDiffers {
                variable_id: 1,
                kept_name: "a".to_string(),
                dropped_name: "the layout name".to_string(),
            },
            XmlExpressivenessIssue::MetadataKey {
                key: "x-custom".to_string()
            },
        ]
    );

    let xml = model.to_xml_string().unwrap();
    let back = BmaModel::from_xml_string(&xml).unwrap();
    // The three known metadata keys survive; the custom one does not.
    assert_eq!(
        back.metadata.get("biocheck_version").map(String::as_str),
        Some("3")
    );
    assert!(!back.metadata.contains_key("x-custom"));
    // And nothing else changed.
    assert_eq!(without_reported_losses(model), back);
}
