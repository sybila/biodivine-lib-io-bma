//! A model with validation errors can still be read, written and validated, and no other operation
//! panics on it. The test checks this on many small random models, most of which are broken.

use crate::{
    BmaLayoutContainer, BmaLayoutVariable, BmaModel, BmaModelError, BmaRelationship, BmaVariable,
    Validation,
};
use std::collections::{BTreeMap, BTreeSet};

/// A deterministic generator of pseudo-random numbers (xorshift).
struct Random(u64);

impl Random {
    /// A number between `0` and `bound - 1`.
    fn below(&mut self, bound: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from((self.0 >> 32) % u64::from(bound)).unwrap()
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[usize::try_from(self.below(u32::try_from(items.len()).unwrap())).unwrap()]
    }

    /// A JSON list with fewer than `bound` items.
    fn list(&mut self, bound: u32, item: fn(&mut Random) -> String) -> String {
        let items: Vec<String> = (0..self.below(bound)).map(|_| item(self)).collect();
        format!("[{}]", items.join(","))
    }

    /// The identifiers come from a small set, so many of them are duplicate or missing.
    fn model(&mut self) -> String {
        let variables = self.list(5, |r| {
            let formulas = [
                "",
                "",
                "0",
                "7",
                "-1",
                "var(0)",
                "var(1) - var(2)",
                "avg(var(0), var(1))",
                "1 / var(1)",
                "var(a)",
                "var(b) + 1",
                "var(9)",
                "min(",
                "2 +",
            ];
            format!(
                r#"{{"Id":{},"Name":"{}","RangeFrom":{},"RangeTo":{},"Formula":"{}"}}"#,
                r.below(4),
                r.pick(&["a", "b", ""]),
                r.below(3),
                r.below(4),
                r.pick(&formulas)
            )
        });
        let relationships = self.list(6, |r| {
            format!(
                r#"{{"Id":{},"FromVariable":{},"ToVariable":{},"Type":"{}"}}"#,
                r.below(8),
                r.below(4),
                r.below(4),
                r.pick(&["Activator", "Inhibitor", "Other"])
            )
        });
        let layout_variables = self.list(5, |r| {
            format!(
                r#"{{"Id":{},"Name":"{}","Type":"{}","ContainerId":{},"PositionX":0,"PositionY":0}}"#,
                r.below(4), r.pick(&["a", "b", ""]), r.pick(&["Default", "Constant", "Other"]), r.below(3)
            )
        });
        let containers = self.list(3, |r| {
            format!(
                r#"{{"Id":{},"Name":"c","Size":1,"PositionX":0,"PositionY":0}}"#,
                r.below(3)
            )
        });
        format!(
            r#"{{"Model":{{"Variables":{variables},"Relationships":{relationships}}},"Layout":{{"Variables":{layout_variables},"Containers":{containers}}}}}"#
        )
    }
}

/// Calls the operations that take the identifier of an object, and edits the model with them.
fn use_model(model: &mut BmaModel, id: u32) {
    let network = model.network_mut();
    let levels: BTreeMap<u32, u32> = network.variables().iter().map(|v| (v.id(), 1)).collect();
    let _ = network.evaluate(id, &levels);
    let _ = network.build_function_table(id);
    let _ = network.build_default_update_function(id);
    if network.find_variable(id).is_some() {
        network.set_default_function(id);
    }
    let _ = network.remove_variable(id);
    let _ = network.add_variable(BmaVariable::new_boolean(id, "new", None));
    let _ = network.remove_relationship(id);
    let _ = network.add_relationship(BmaRelationship::new_activator(id, id, 0));
    network.populate_missing_functions();
    let layout = model.layout_mut();
    let _ = layout.remove_variable(id);
    let _ = layout.add_variable(BmaLayoutVariable::new(id, "new", Some(id)));
    let _ = layout.remove_container(id);
    let _ = layout.add_container(BmaLayoutContainer::new(id, "new"));
}

#[test]
fn broken_models_never_cause_a_panic() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let mut problems = BTreeSet::new();
    let mut valid = 0;
    for _ in 0..5_000 {
        let json = random.model();
        let model = BmaModel::from_json_string(&json).unwrap();
        let found = model.validate().unwrap();
        valid += u32::from(found.is_empty());
        problems.extend(found.iter().map(BmaModelError::code));

        let written = model.to_json_string().unwrap();
        assert_eq!(
            BmaModel::from_json_string(&written).unwrap(),
            model,
            "{json}"
        );
        let _ = model.xml_expressiveness_issues();
        let from_xml = BmaModel::from_xml_string(&model.to_xml_string().unwrap()).unwrap();
        let _ = from_xml.validate();

        for id in 0..4 {
            let mut edited = model.clone();
            use_model(&mut edited, id);
            let _ = edited.validate();
        }
    }
    // The models cover every kind of problem, and some of them have none.
    assert!(valid > 0);
    assert_eq!(problems.len(), 20, "{problems:?}");
}
