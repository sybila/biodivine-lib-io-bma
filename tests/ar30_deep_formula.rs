//! Regression tests for the deep-formula guarantee (API review AR-30): a formula that nests
//! thousands of groups — deep enough to parse, since the parser guards its own depth — must be
//! printable, comparable, hashable, clonable and droppable without using the call stack. The
//! operations run here on a thread with a small stack: any recursion proportional to the depth
//! overflows it, and an iterative implementation does not notice the difference.

use std::hash::{Hash, Hasher};

use biodivine_lib_io_bma::update_function::BmaUpdateFunction;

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
fn ar30_deep_formula_operations_run_on_a_small_stack() {
    const DEPTH: usize = 10_000;
    let formula = deep_formula(DEPTH);
    // Parsing runs on the library's own large-stack thread; the caller's stack is never at risk.
    let parsed = BmaUpdateFunction::parse_with_hint(&formula, &[])
        .expect("a formula within the parser's limit parses");

    // Everything below runs on a thread with a 256 KiB stack: a recursive implementation of any
    // of these operations overflows it at this depth.
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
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
            let mut left = std::collections::hash_map::DefaultHasher::new();
            let mut right = std::collections::hash_map::DefaultHasher::new();
            parsed.hash(&mut left);
            again.hash(&mut right);
            assert_eq!(left.finish(), right.finish());
            // Cloning: a reference-count bump, and the clone compares equal.
            let cloned = parsed.clone();
            assert_eq!(cloned, parsed);
            // The node data clones iteratively too.
            let data = parsed.as_data().clone();
            assert_eq!(data, *parsed.as_data());
            // Dropping `parsed` and `cloned` happens when this closure returns.
        })
        .expect("the thread spawns")
        .join()
        .expect("the thread did not panic");
}

/// A deep formula read from a model behaves the same way through the model's own API.
#[test]
fn ar30_deep_formula_in_a_model_round_trips_on_a_small_stack() {
    const DEPTH: usize = 10_000;
    let formula = deep_formula(DEPTH);
    let json = format!(
        r#"{{"Model":{{"Variables":[{{"Id":1,"Name":"x","RangeFrom":0,"RangeTo":1,"Formula":"{formula}"}}],"Relationships":[]}}}}"#
    );
    let model = biodivine_lib_io_bma::BmaModel::from_json_string(&json).expect("the model reads");
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let written = model.to_json_string().expect("the model writes");
            let again = biodivine_lib_io_bma::BmaModel::from_json_string(&written)
                .expect("the written model reads");
            assert_eq!(again, model);
        })
        .expect("the thread spawns")
        .join()
        .expect("the thread did not panic");
}
