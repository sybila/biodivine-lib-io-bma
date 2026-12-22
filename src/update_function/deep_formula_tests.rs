//! Tests of formulas that nest thousands of groups or chain thousands of operators. Such formulas
//! occur in models that were converted from multi-valued to Boolean ones, and a stack overflow
//! aborts the whole process. The operations therefore run on a thread with a small stack, where
//! any recursion proportional to the size of the formula overflows.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};

use crate::update_function::BmaUpdateFunction;
use crate::{BmaModel, Decimal};

/// A formula nesting `depth` aggregations: `min(min(... min(var(1), var(1)) ..., var(1)), var(1))`.
fn deep_formula(depth: usize) -> String {
    let mut formula = String::from("var(1)");
    for _ in 0..depth {
        formula = format!("min({formula}, var(1))");
    }
    formula
}

/// The text the format writes for the deep formula: the same `min(` / `, ` / `)` nesting.
fn expected_text(depth: usize) -> String {
    let mut text = String::from("var(1)");
    for _ in 0..depth {
        text = format!("min({text}, var(1))");
    }
    text
}

#[test]
fn deep_formula_operations_run_on_a_small_stack() {
    const DEPTH: usize = 10_000;
    let formula = deep_formula(DEPTH);

    // Everything below runs on a thread with a 256 KiB stack: a recursive implementation of any
    // of these operations overflows it at this depth.
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let parsed = BmaUpdateFunction::parse_with_hint(&formula, &[]).unwrap();
            // Printing.
            let displayed = parsed.to_string();
            assert_eq!(displayed, expected_text(DEPTH));
            // Debug.
            let debugged = format!("{parsed:?}");
            assert!(debugged.contains("Aggregation("));
            // Comparison.
            let again = BmaUpdateFunction::parse_with_hint(&formula, &[]).unwrap();
            assert_eq!(parsed, again);
            assert_ne!(parsed, BmaUpdateFunction::mk_variable(1));
            // Hashing: equal functions hash equal.
            let mut left = std::hash::DefaultHasher::new();
            let mut right = std::hash::DefaultHasher::new();
            parsed.hash(&mut left);
            again.hash(&mut right);
            assert_eq!(left.finish(), right.finish());
            // Cloning: a reference-count bump, and the clone compares equal.
            let cloned = parsed.clone();
            assert_eq!(cloned, parsed);
            // Cloning the node data copies only the top node.
            let data = parsed.as_data().clone();
            assert_eq!(data, *parsed.as_data());
            // Collecting the variables and evaluating.
            assert_eq!(parsed.collect_variables(), BTreeSet::from([1]));
            let valuation = BTreeMap::from([(1, Decimal::from(3u32))]);
            assert_eq!(parsed.evaluate_raw(&valuation), Ok(Decimal::from(3u32)));
            // Dropping `parsed` and `cloned` happens when this closure returns.
        })
        .expect("the thread spawns")
        .join()
        .expect("the thread did not panic");
}

/// A deep formula read from a model behaves the same way through the model's own API.
#[test]
fn deep_formula_in_a_model_round_trips_on_a_small_stack() {
    const DEPTH: usize = 10_000;
    let formula = deep_formula(DEPTH);
    let json = format!(
        r#"{{"Model":{{"Variables":[{{"Id":1,"Name":"x","RangeFrom":0,"RangeTo":1,"Formula":"{formula}"}}],"Relationships":[]}}}}"#
    );
    let model = BmaModel::from_json_string(&json).expect("the model reads");
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let written = model.to_json_string().expect("the model writes");
            let again = BmaModel::from_json_string(&written).expect("the written model reads");
            assert_eq!(again, model);
        })
        .expect("the thread spawns")
        .join()
        .expect("the thread did not panic");
}

/// A long chain of operators has no nested groups, but its tree is as deep as the chain is long.
#[test]
fn long_operator_chain_runs_on_a_small_stack() {
    const LENGTH: usize = 20_000;
    let formula = vec!["var(1)"; LENGTH].join(" - ");
    let parsed = BmaUpdateFunction::parse_with_hint(&formula, &[]).expect("the formula parses");
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            assert_eq!(parsed.collect_variables(), BTreeSet::from([1]));
            let valuation = BTreeMap::from([(1, Decimal::from(1u32))]);
            let printed = parsed.to_string();
            let again = BmaUpdateFunction::parse_with_hint(&printed, &[]).unwrap();
            assert_eq!(
                parsed.evaluate_raw(&valuation),
                again.evaluate_raw(&valuation)
            );
        })
        .expect("the thread spawns")
        .join()
        .expect("the thread did not panic");
}

/// Every kind of group can nest to any depth, on a small stack.
#[test]
fn every_kind_of_group_nests_on_a_small_stack() {
    const DEPTH: usize = 100_000;
    let groups = [
        ("(", ")"),
        ("-(", ")"),
        ("abs(", ")"),
        ("min(1, ", ")"),
        ("(1 + ", ")"),
    ];
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            for (open, close) in groups {
                let formula = format!("{}1{}", open.repeat(DEPTH), close.repeat(DEPTH));
                let parsed = BmaUpdateFunction::parse_with_hint(&formula, &[]).unwrap();
                let printed = parsed.to_string();
                assert_eq!(
                    BmaUpdateFunction::parse_with_hint(&printed, &[]),
                    Ok(parsed)
                );

                // An error drops the unfinished groups.
                let unfinished = &formula[..formula.len() - 1];
                assert!(BmaUpdateFunction::parse_with_hint(unfinished, &[]).is_err());
            }
        })
        .expect("the thread spawns")
        .join()
        .expect("the thread did not panic");
}
