//! The acceptance round trips: a model read through the wrapper, written back and read again,
//! is equal — for the JSON format on every model of the repository's tool-export set, and for
//! the XML format on every model whose `xml_expressiveness_issues` is empty (the format's own
//! contract: the reported losses are exactly what the round trip drops).

mod common;

use std::path::Path;

use biodivine_lib_io_bma::BmaModel;
use biodivine_lib_io_bma_py_sys::PyBmaModel;
use pyo3::prelude::*;

/// Every JSON model of the repository reads, writes and reads back equal through the wrapper.
#[test]
fn json_round_trip_is_equal() {
    Python::attach(|py| {
        let io = common::bma_module(py).expect("the module registers");
        let bma_model = io.getattr("BmaModel").expect("the class is there");
        let dir = common::models_dir("json-export-from-tool");
        let mut count = 0;
        for entry in std::fs::read_dir(&dir).expect("the model directory reads") {
            let path = entry.expect("the entry reads").path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{} reads: {e}", path.display()));
            let first = bma_model
                .call_method1("from_json_string", (text.as_str(),))
                .unwrap_or_else(|e| {
                    panic!("{} does not read through the wrapper: {e}", path.display())
                });
            let pretty: String = first
                .call_method0("to_json_string_pretty")
                .expect("the model writes as pretty JSON")
                .extract()
                .expect("the text is a string");
            let second = bma_model
                .call_method1("from_json_string", (pretty.as_str(),))
                .unwrap_or_else(|e| {
                    panic!(
                        "the written JSON of {} does not read back: {e}",
                        path.display()
                    )
                });

            // The equality the wrapper reports, and the Rust equality behind it.
            let equal = first
                .call_method1("__eq__", (second.clone(),))
                .expect("the comparison runs");
            assert!(
                equal.extract::<bool>().expect("a boolean"),
                "the round trip changed the model of {}",
                path.display()
            );
            // The class identity both ways: the object is the wrapper's own class, and the
            // Rust model behind it is the library's.
            let first: PyBmaModel = first.extract().expect("the wrapper's class");
            let second: PyBmaModel = second.extract().expect("the wrapper's class");
            assert_eq!(
                first.rust_model(),
                second.rust_model(),
                "the Rust models of {} differ after the round trip",
                path.display()
            );
            count += 1;
        }
        assert_eq!(
            count, 16,
            "expected the 16 JSON models of the repository's tool-export set, found {count}"
        );
    });
}

/// Every XML model whose expressiveness report is empty survives the XML round trip equal.
#[test]
fn xml_round_trip_is_equal_when_nothing_is_reported() {
    Python::attach(|py| {
        let io = common::bma_module(py).expect("the module registers");
        let bma_model = io.getattr("BmaModel").expect("the class is there");
        let dir = common::models_dir("xml-repo");
        let mut read = 0;
        let mut clean = 0;
        for entry in std::fs::read_dir(&dir).expect("the model directory reads") {
            let path = entry.expect("the entry reads").path();
            if path.extension().is_none_or(|ext| ext != "xml") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{} reads: {e}", path.display()));
            let first = bma_model
                .call_method1("from_xml_string", (text.as_str(),))
                .unwrap_or_else(|e| {
                    panic!("{} does not read through the wrapper: {e}", path.display())
                });
            read += 1;
            let issues: Vec<pyo3::Bound<'_, pyo3::types::PyDict>> = first
                .call_method0("xml_expressiveness_issues")
                .expect("the report computes")
                .extract()
                .expect("the report is a list of dictionaries");
            if !issues.is_empty() {
                continue;
            }
            clean += 1;
            let xml: String = first
                .call_method0("to_xml_string")
                .expect("the model writes as XML")
                .extract()
                .expect("the text is a string");
            let second = bma_model
                .call_method1("from_xml_string", (xml.as_str(),))
                .unwrap_or_else(|e| {
                    panic!(
                        "the written XML of {} does not read back: {e}",
                        path.display()
                    )
                });
            let equal = first
                .call_method1("__eq__", (second.clone(),))
                .expect("the comparison runs");
            assert!(
                equal.extract::<bool>().expect("a boolean"),
                "a model with an empty expressiveness report changed in the XML round trip at {}",
                path.display()
            );
        }
        assert_eq!(
            (read, clean),
            (17, 17),
            "the number of XML models of the repository, and of those with an empty report"
        );
    });
}

/// The repository's own models also round-trip through the pure Rust path, so the wrapper's
/// reading is the library's reading (the wrapper holds what the file says).
#[test]
fn the_wrapper_reads_what_the_library_reads() {
    Python::attach(|py| {
        let io = common::bma_module(py).expect("the module registers");
        let bma_model = io.getattr("BmaModel").expect("the class is there");
        let path = Path::new(
            common::models_dir("json-export-from-tool")
                .to_str()
                .expect("a path"),
        )
        .join("ToyModelUnstable.json");
        let text = std::fs::read_to_string(&path).expect("the model reads");
        let wrapped: PyBmaModel = bma_model
            .call_method1("from_json_string", (text.as_str(),))
            .expect("the model reads through the wrapper")
            .extract()
            .expect("the wrapper's class");
        let direct = BmaModel::from_json_string(&text).expect("the model reads directly");
        assert_eq!(wrapped.rust_model(), &direct);
    });
}
