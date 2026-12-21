//! The GIL is released around parsing and writing: while one thread reads or writes a large
//! model, another thread gets the interpreter.
//!
//! The mechanism is `Python::detach` in every `from_*_string`, `to_*_string` and `evaluate`
//! entry point; these tests are the behavioural proof. They size the input so that a debug
//! build needs seconds (measured: about 2.8 s to read and 3.7 s to write a 100,000-variable
//! model); if the operation held the GIL, the probe thread could not run its small piece of
//! Python within the timeout. In a release build the operation is fast and the test passes
//! without discriminating — the discriminating run is the debug one `cargo test` makes.

mod common;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use pyo3::prelude::*;

/// A BMA JSON document with `n_vars` variables, each with a formula of `refs` references.
fn big_input(n_vars: usize, refs: usize) -> String {
    let mut out = String::with_capacity(n_vars * (refs * 12 + 80));
    out.push_str(r#"{"Model":{"Name":"big","Variables":["#);
    for i in 1..=n_vars {
        if i > 1 {
            out.push(',');
        }
        out.push_str(&format!(
            r#"{{"Name":"v{i}","Id":{i},"RangeFrom":0,"RangeTo":4,"Formula":""#
        ));
        for r in 0..refs {
            if r > 0 {
                out.push('+');
            }
            out.push_str(&format!("var({})", (r % n_vars) + 1));
        }
        out.push_str("\"}");
    }
    out.push_str(r#"],"Relationships":[]},"Layout":{}}"#);
    out
}

/// Reads a large model through the wrapper while a probe thread waits for the interpreter.
#[test]
fn parsing_releases_the_gil() {
    // Sized so that a debug build needs about 2.8 s to read it.
    let input = big_input(100_000, 40);

    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (probe_tx, probe_rx) = mpsc::channel::<()>();

    let parse_input = input.clone();
    let parser = std::thread::spawn(move || {
        Python::attach(|py| {
            let io = common::bma_module(py).expect("the module registers");
            let _ = started_tx.send(());
            let globals = pyo3::types::PyDict::new(py);
            globals.set_item("io", &io).unwrap();
            globals.set_item("text", &parse_input).unwrap();
            py.run(
                &std::ffi::CString::new("io.BmaModel.from_json_string(text)").unwrap(),
                Some(&globals),
                None,
            )
            .expect("the big input parses");
        });
    });

    started_rx.recv().expect("the parser started");
    std::thread::sleep(Duration::from_millis(150));

    let probe = std::thread::spawn(move || {
        Python::attach(|py| {
            py.run(c"sum(range(100))", None, None)
                .expect("a trivial evaluation")
        });
        let _ = probe_tx.send(());
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    let probe_ran = probe_rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    assert!(
        probe_ran.is_ok(),
        "the probe thread did not get the interpreter within 2 s: the read holds the GIL"
    );

    parser.join().expect("the parser thread finished");
    probe.join().expect("the probe thread finished");
}

/// Writes a large model through the wrapper while a probe thread waits for the interpreter.
#[test]
fn writing_releases_the_gil() {
    // Sized so that a debug build needs about 3.7 s to write it.
    let input = big_input(100_000, 40);

    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (probe_tx, probe_rx) = mpsc::channel::<()>();

    let parse_input = input.clone();
    let writer = std::thread::spawn(move || {
        Python::attach(|py| {
            let io = common::bma_module(py).expect("the module registers");
            let model = io
                .getattr("BmaModel")
                .unwrap()
                .call_method1("from_json_string", (parse_input,))
                .expect("the setup parses");
            let _ = started_tx.send(());
            let globals = pyo3::types::PyDict::new(py);
            globals.set_item("model", &model).unwrap();
            py.run(
                &std::ffi::CString::new("model.to_json_string()").unwrap(),
                Some(&globals),
                None,
            )
            .expect("the big model writes");
        });
    });

    started_rx.recv().expect("the writer started");
    std::thread::sleep(Duration::from_millis(150));

    let probe = std::thread::spawn(move || {
        Python::attach(|py| {
            py.run(c"sum(range(100))", None, None)
                .expect("a trivial evaluation")
        });
        let _ = probe_tx.send(());
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    let probe_ran = probe_rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    assert!(
        probe_ran.is_ok(),
        "the probe thread did not get the interpreter within 2 s: the write holds the GIL"
    );

    writer.join().expect("the writer thread finished");
    probe.join().expect("the probe thread finished");
}
