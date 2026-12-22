//! Tests of formulas that nest thousands of groups or chain thousands of operators. Such formulas
//! occur in practice (binarization of multi-valued models produces them), and a stack overflow
//! aborts the whole process. The operations therefore run on a thread with a small stack, where
//! any recursion proportional to the size of the formula overflows.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};

use crate::update_function::BmaUpdateFunction;
use crate::{BmaDecimal, BmaModel};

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
            let valuation = BTreeMap::from([(1, BmaDecimal::from(3u32))]);
            assert_eq!(parsed.evaluate_raw(&valuation), Ok(BmaDecimal::from(3u32)));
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
            let valuation = BTreeMap::from([(1, BmaDecimal::from(1u32))]);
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

/// The printed form of an operator chain nests a group for every operator, so the limit applies
/// to chains as well. The parser itself does not recurse on them, whatever their length.
#[test]
fn too_long_operator_chains_are_an_error() {
    let chain = |length: usize| vec!["var(1)"; length].join(" * ");
    let parse = |formula: String| {
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || BmaUpdateFunction::parse_with_hint(&formula, &[]))
            .expect("the thread spawns")
            .join()
            .expect("the thread did not panic")
    };

    // The variable adds one level to the 19,999 operators.
    let longest = parse(chain(20_000)).expect("a chain at the limit parses");
    assert_eq!(parse(longest.to_string()), Ok(longest));

    for length in [20_001, 200_000] {
        let error = parse(chain(length)).expect_err("the chain is too long");
        assert!(error.message().contains("chain"), "{}", error.message());
    }
}

/// Every kind of group can nest up to the limit without overflowing the parsing thread.
#[test]
fn every_kind_of_group_parses_at_the_limit() {
    for (open, close) in [("-(", ")"), ("abs(", ")"), ("min(1, ", ")"), ("(1 + ", ")")] {
        let formula = format!("{}1{}", open.repeat(20_000), close.repeat(20_000));
        let parsed = BmaUpdateFunction::parse_with_hint(&formula, &[]);
        assert!(parsed.is_ok(), "groups that start with `{open}`");
    }
}

/// Nesting deeper than the hard limit is a clean error; the process survives.
#[test]
fn deeply_nested_parentheses_are_an_error_not_an_abort() {
    // One level above the hard limit of the parser.
    let depth = 20_001;
    let formula = format!("{}x{}", "(".repeat(depth), ")".repeat(depth));
    let result = BmaUpdateFunction::parse_with_hint(&formula, &[]);
    let error = result.expect_err("a formula deeper than the limit must be an error");
    let message = error.to_string();
    assert!(
        message.contains("nest"),
        "the error should explain the nesting problem, got: {message}"
    );
    // Reaching this point at all proves the process did not abort.
}

/// Deep but bounded formulas still parse: they run on the dedicated parsing thread.
/// The library's own multi-valued-to-Boolean conversion produces formulas of this
/// depth for the large corpus models (the deepest nests 10,194 levels).
#[test]
fn deep_but_bounded_formula_parses_on_the_large_stack_thread() {
    let depth = 1_000;
    let formula = format!("{}var(1){}", "(".repeat(depth), ")".repeat(depth));
    let parsed = BmaUpdateFunction::parse_with_hint(&formula, &[])
        .expect("a formula within the limit must parse");
    // The tree survives display, comparison and dropping on the caller's stack.
    assert_eq!(
        parsed,
        BmaUpdateFunction::parse_with_hint(&formula, &[]).unwrap()
    );
    assert_eq!(parsed.to_string(), "var(1)");
}

/// The same guarantee through the model reading path: a model whose formula nests
/// too deep is read successfully, with the formula recorded as an invalid
/// expression — never an abort.
#[test]
fn model_with_deep_formula_is_read_as_an_invalid_expression() {
    let depth = 20_001;
    let formula = format!("{}x{}", "(".repeat(depth), ")".repeat(depth));
    let json = format!(
        r#"{{"Model":{{"Variables":[{{"Id":1,"Name":"x","RangeFrom":0,"RangeTo":1,"Formula":"{formula}"}}],"Relationships":[]}}}}"#
    );
    let model =
        BmaModel::from_json_string(&json).expect("the model reads; only the formula is invalid");
    let var = &model.network().variables()[0];
    let invalid = var
        .formula()
        .and_then(|formula| formula.as_invalid())
        .expect("the deep formula must be recorded as an invalid expression");
    assert!(invalid.message().contains("nest"));
}
