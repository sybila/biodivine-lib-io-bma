//! Building a large function table lets other Python threads run, and a signal interrupts it.
//!
//! Signal handlers only run on the thread that started the interpreter, so this file must contain
//! a single test.

mod common;

use pyo3::prelude::*;

#[test]
fn a_signal_interrupts_building_a_function_table() {
    Python::attach(|py| {
        let globals = pyo3::types::PyDict::new(py);
        let io = common::bma_module(py).expect("the module registers");
        globals.set_item("io", io).unwrap();
        let script = cr#"
import _thread, signal, threading

signal.signal(signal.SIGINT, signal.default_int_handler)

# The table of the variable 0 has 4^8 rows, which takes over 0.5 s in a debug build.
network = io.BmaNetwork(
    [io.BmaVariable(id, "v", 0, 3, None) for id in range(9)],
    [io.BmaRelationship.new_activator(id, id, 0) for id in range(1, 9)],
)

# The timer thread can only send the signal if the computation releases the GIL.
timer = threading.Timer(0.05, _thread.interrupt_main)
timer.start()
try:
    network.build_function_table(0)
except KeyboardInterrupt as error:
    # Without cancellation, Python raises its own `KeyboardInterrupt` after the computation ends.
    assert "CancelPython" in str(error), repr(error)
else:
    raise AssertionError("the signal did not interrupt the computation")
"#;
        py.run(script, Some(&globals), None)
            .expect("the script runs");
    });
}
