//! Round trip tests of the two file formats, on all JSON models of the repository and on small
//! models built by hand.
//!
//! The JSON round trip preserves everything that a JSON file can hold. The XML round trip
//! preserves everything except the parts listed by [`BmaModel::xml_expressiveness_issues`].

use crate::{
    BmaDecimal, BmaLayout, BmaLayoutVariable, BmaModel, BmaNetwork, BmaVariable,
    XmlExpressivenessIssue,
};
use std::collections::{BTreeMap, BTreeSet};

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
fn json_read_write_read_gives_an_equal_model_for_all_repository_models() {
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

/// A coordinate with 17 significant digits changes its last digit when it is converted through
/// an `f64`.
#[test]
fn seventeen_digit_coordinates_survive_the_round_trip() {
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

/// The model that the XML round trip of `model` should give: the reported issues are applied,
/// followed by the documented changes of the layout entries that are not reported. A difference
/// that is neither stays in the result, so a comparison with the real round trip finds it.
fn expected_after_xml(mut model: BmaModel) -> BmaModel {
    let mut repeated = BTreeSet::new();
    for issue in model.xml_expressiveness_issues() {
        let entries = model.layout_mut().variables_mut();
        // Changes that concern an existing entry apply to the first one with the given id.
        let first = |id: u32| entries.iter().position(|entry| entry.id() == id).unwrap();
        match issue {
            XmlExpressivenessIssue::NetworkVariableDuplicate { variable_id } => {
                repeated.insert(variable_id);
            }
            XmlExpressivenessIssue::LayoutVariableDescription { variable_id, .. } => {
                let index = first(variable_id);
                entries[index].set_description("");
            }
            XmlExpressivenessIssue::LayoutVariableNameDiffers {
                variable_id,
                kept_name,
                ..
            } => {
                let index = first(variable_id);
                entries[index].set_name(kept_name);
            }
            XmlExpressivenessIssue::LayoutVariableNotInNetwork { variable_id } => {
                let index = first(variable_id);
                entries.remove(index);
            }
            XmlExpressivenessIssue::LayoutVariableDuplicate { variable_id } => {
                let last = entries.iter().rposition(|entry| entry.id() == variable_id);
                entries.remove(last.unwrap());
            }
            XmlExpressivenessIssue::MetadataKey { key } => {
                model.metadata_mut().remove(&key);
            }
        }
    }

    // One entry per network variable, in the order of the network.
    let mut entries = std::mem::take(model.layout_mut().variables_mut());
    let mut ordered = Vec::new();
    for variable in model.network().variables() {
        let id = variable.id();
        let index = entries.iter().position(|entry| entry.id() == id);
        ordered.push(match index {
            None => BmaLayoutVariable::new(id, variable.name(), None),
            Some(index) if repeated.contains(&id) => {
                let mut entry = entries[index].clone();
                entry.set_name(variable.name());
                entry
            }
            Some(index) => entries.remove(index),
        });
    }
    entries.retain(|entry| !repeated.contains(&entry.id()));
    // Whatever remains here should have been reported.
    ordered.append(&mut entries);
    *model.layout_mut().variables_mut() = ordered;
    model
}

#[test]
fn xml_round_trip_changes_nothing_beyond_what_is_reported() {
    let mut count = 0;
    let mut clean = 0;
    let mut equal = 0;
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
        }
        if first == second {
            equal += 1;
        }
        assert_eq!(
            expected_after_xml(first),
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
        (clean, equal),
        (35, 35),
        "the number of models with an empty report, and of those that stay exactly equal"
    );
}

/// The changes that no model of the repository shows: missing, reordered, unknown and duplicate
/// layout entries, and duplicate network variables.
#[test]
fn xml_round_trip_of_unusual_layouts_changes_only_what_is_documented() {
    // The id and the name of each variable or layout entry.
    type Items<'a> = &'a [(u32, &'a str)];
    let network = |ids: Items| {
        let variables = ids
            .iter()
            .map(|(id, name)| BmaVariable::new_boolean(*id, name, None))
            .collect();
        BmaNetwork::new(variables, Vec::new())
    };
    let unique = network(&[(1, "a"), (2, "b"), (3, "c")]);
    let duplicate = network(&[(1, "a"), (2, "b"), (1, "c")]);
    // The network, the layout entries, and the number of reported issues.
    let cases: [(&BmaNetwork, Items, usize); 8] = [
        (&unique, &[], 0),
        (&unique, &[(2, "b")], 0),
        (&unique, &[(3, "c"), (1, "a"), (2, "b")], 0),
        (&unique, &[(1, "a"), (7, "x"), (7, "x")], 2),
        (&unique, &[(3, "x"), (1, "a"), (3, "c"), (3, "y")], 3),
        (&duplicate, &[], 1),
        (&duplicate, &[(2, "b"), (1, "c")], 2),
        (&duplicate, &[(1, "a"), (1, "c")], 2),
    ];
    for (network, entries, issues) in cases {
        let mut layout = BmaLayout::default();
        for (index, (id, name)) in entries.iter().enumerate() {
            let mut entry = BmaLayoutVariable::new(*id, name, None);
            // A different position in every entry shows which one was kept.
            let x = u32::try_from(index).unwrap() + 1;
            entry.set_position((BmaDecimal::from(x), BmaDecimal::from(0)));
            layout.variables_mut().push(entry);
        }
        let model = BmaModel::new(network.clone(), layout, BTreeMap::default());
        assert_eq!(
            model.xml_expressiveness_issues().len(),
            issues,
            "{entries:?}"
        );
        let xml = model.to_xml_string().unwrap();
        let back = BmaModel::from_xml_string(&xml).unwrap();
        assert_eq!(back, expected_after_xml(model), "{entries:?}");
    }
}

#[test]
fn zoom_pan_and_layout_survive_when_present() {
    let network = BmaNetwork::new(vec![BmaVariable::new_boolean(1, "a", None)], Vec::new());
    let mut layout = BmaLayout::default();
    // Every XML `<Variable>` carries its layout information, so a model whose
    // network variable has no layout entry comes back from the round trip with a
    // default one (see [`BmaModel::to_xml_string`]). Give the variable an entry here.
    layout
        .variables_mut()
        .push(BmaLayoutVariable::new(1, "a", None));
    layout.set_zoom_level(Some(BmaDecimal::from_str("44.76").unwrap()));
    layout.set_pan(Some((
        BmaDecimal::from_str("-3.5").unwrap(),
        BmaDecimal::from_str("428").unwrap(),
    )));
    let model = BmaModel::new(network, layout, BTreeMap::default());

    let xml = model.to_xml_string().unwrap();
    assert!(
        xml.contains("<Layout>"),
        "the Layout element should be written"
    );
    let back = BmaModel::from_xml_string(&xml).unwrap();
    assert_eq!(model, back, "zoom and pan should survive the round trip");
}

#[test]
fn unexpressible_parts_are_reported_and_are_the_only_ones_lost() {
    let network = BmaNetwork::new(vec![BmaVariable::new_boolean(1, "a", None)], Vec::new());
    let mut layout = BmaLayout::default();
    layout
        .variables_mut()
        .push(BmaLayoutVariable::new(1, "the layout name", None));
    layout.variables_mut()[0].set_description("a description XML cannot hold");
    let mut metadata = BTreeMap::new();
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
        back.metadata().get("biocheck_version").map(String::as_str),
        Some("3")
    );
    assert!(!back.metadata().contains_key("x-custom"));
    // And nothing else changed.
    assert_eq!(expected_after_xml(model), back);
}

/// XML can hold the zoom level without the pan and the other way around.
#[test]
fn zoom_and_pan_are_independent_in_xml() {
    let network = BmaNetwork::new(vec![BmaVariable::new_boolean(1, "a", None)], Vec::new());
    let zoom = BmaDecimal::from_str("44.76");
    let pan = Some((BmaDecimal::from(3), BmaDecimal::from(-4)));
    for (zoom, pan) in [(None, None), (zoom, None), (None, pan), (zoom, pan)] {
        let entry = BmaLayoutVariable::new(1, "a", None);
        let layout = BmaLayout::from_parts(vec![entry], Vec::new(), String::new(), zoom, pan);
        let model = BmaModel::new(network.clone(), layout, BTreeMap::default());
        let xml = model.to_xml_string().unwrap();
        assert_eq!(BmaModel::from_xml_string(&xml).unwrap(), model, "{xml}");
    }
}

/// The JSON format has no place for the metadata, the zoom level and the pan. Nothing else is
/// lost, and the compact and the pretty output hold the same model.
#[test]
fn json_drops_only_the_metadata_and_the_canvas_settings() {
    let network = BmaNetwork::new(vec![BmaVariable::new_boolean(1, "a", None)], Vec::new());
    let mut expected = BmaModel::new(network, BmaLayout::default(), BTreeMap::default());
    expected.layout_mut().set_description("a description");
    let mut model = expected.clone();
    model.layout_mut().set_zoom_level(Some(BmaDecimal::from(2)));
    model
        .layout_mut()
        .set_pan(Some((BmaDecimal::from(3), BmaDecimal::from(4))));
    model.set_metadata(BTreeMap::from([("key".to_string(), "value".to_string())]));

    let compact = model.to_json_string().unwrap();
    assert_eq!(BmaModel::from_json_string(&compact).unwrap(), expected);
    let pretty = model.to_json_string_pretty().unwrap();
    assert_eq!(BmaModel::from_json_string(&pretty).unwrap(), expected);
}
