//! Regression tests for defect B3: deeply nested parentheses in an update function
//! aborted the whole process. The recursive tokenizer and the recursive descent
//! parser used stack proportional to the nesting depth, and a stack overflow in
//! Rust is an abort that no code can catch.
//!
//! The parser now (1) refuses formulas nesting groups deeper than its limit with a
//! diagnostic, and (2) parses deep or long formulas that are within the limit on a
//! dedicated thread with a large stack, so the caller's stack is never at risk.

use biodivine_lib_io_bma::{BmaModel, update_function::BmaUpdateFunction};

/// Nesting deeper than the hard limit is a clean error; the process survives.
#[test]
fn b3_deeply_nested_parentheses_are_an_error_not_an_abort() {
    // One level above the parser's documented hard limit of 20,000. Before the fix,
    // this aborted the process with a stack overflow (the D19 class of defect).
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
fn b3_deep_but_bounded_formula_parses_on_the_large_stack_thread() {
    let depth = 1_000;
    let formula = format!("{}var(1){}", "(".repeat(depth), ")".repeat(depth));
    let parsed = BmaUpdateFunction::parse_with_hint(&formula, &[])
        .expect("a formula within the limit must parse");
    // The tree survives display, comparison and dropping on the caller's stack.
    assert_eq!(
        parsed,
        BmaUpdateFunction::parse_with_hint(&formula, &[]).unwrap()
    );
    assert!(!parsed.to_string().is_empty());
}

/// The same guarantee through the model reading path: a model whose formula nests
/// too deep is read successfully, with the formula recorded as an invalid
/// expression — never an abort.
#[test]
fn b3_model_with_deep_formula_is_read_as_an_invalid_expression() {
    let depth = 20_001;
    let formula = format!("{}x{}", "(".repeat(depth), ")".repeat(depth));
    let json = format!(
        r#"{{"Model":{{"Variables":[{{"Id":1,"Name":"x","RangeFrom":0,"RangeTo":1,"Formula":"{formula}"}}],"Relationships":[]}}}}"#
    );
    let model =
        BmaModel::from_json_string(&json).expect("the model reads; only the formula is invalid");
    let var = &model.network.variables[0];
    let invalid = var
        .formula
        .as_ref()
        .and_then(|result| result.as_ref().err())
        .expect("the deep formula must be recorded as an invalid expression");
    assert!(invalid.message.contains("nest"));
}
