# Test inputs of the BMA Python wrapper crate

The tests read the repository's own sample models under `../models/`, which the repository
tracks and which no external licence restricts (they are the BMA library's own fixtures).

The remaining inputs are **hand-written** minimal BMA documents that live inline in the test
sources (`tests/errors.rs`): a two-variable network whose formula divides by zero, and a
one-variable model with a formula the parser refuses. They were written for these tests, follow
the format the library's own readers accept, and carry no third-party origin or licence.