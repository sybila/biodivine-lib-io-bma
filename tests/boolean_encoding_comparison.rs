//! Compares the two multi-valued-to-Boolean conversions of a BMA model:
//!
//!  1. the conversion of this library (`src/model/bma_model/into_aeon.rs`,
//!     `BooleanNetwork::try_from(&BmaModel)`), and
//!  2. the encoding of `biodivine-lib-io-logical`: `bma::to_logical` reads the model into a
//!     `LogicalModel`, and `LogicalModel::boolean_encoding()` applies the one-level-at-a-time
//!     encoding — variable `x` with maximum `m` becomes bits `x_b1`..`x_bm`, the value of a
//!     state is its highest active bit, and bit `k` updates to `(t_k & x_b(k-1)) | x_b(k+1)`.
//!
//! The two encodings are the same encoding — the io-logical one was modelled on this one — but
//! they are built by independent code, so the test checks that they agree.
//!
//! # Valid states
//!
//! The encoding represents a multi-valued variable by bits whose *canonical* patterns are
//! descending runs: bit `k` means "level at least `k`", so in a valid state every bit below the
//! highest active one is active as well — `(1,0,0)` is level 1, `(1,1,0)` is level 2, `(0,0,0)`
//! is the minimum. The two conversions may agree only on those canonical patterns: on a pattern
//! that is not a canonical encoding of any level (say `(0,1,0)` for a variable with levels
//! 0..=2) the two functions are unconstrained and may differ without either side being wrong.
//! The test therefore compares the two conversions **restricted to valid states**, in two ways:
//!
//!  * an exact BDD check — for every encoded bit, the two next-state conditions are compared
//!    under the validity constraint "bit `k` implies bit `k-1`" of every multi-valued variable.
//!    This covers *every* valid state at once, with no sampling and no cap; a difference is
//!    reported with a witness state;
//!  * the per-state check — for every target variable, the combinations of its regulators are
//!    enumerated, one level per variable (a valid pattern per variable by construction: the bits
//!    are derived from the level, never chosen directly), and the encoded next-state bits are
//!    compared state by state, with a witness printed on a difference. Combinations above
//!    [`ENUMERATION_CAP`] are sampled with a fixed seed instead — a reduced check, printed as
//!    such, never a silent skip.
//!
//! Constants (a variable whose range is a single value) are handled separately: this library's
//! encoding gives a constant one dummy bit with a constant update function that no dynamics
//! reads — the test asserts exactly that — while io-logical holds the constant as a variable of
//! maximum level 0. Neither contributes a state dimension.
//!
//! # Model set and gating
//!
//! The test walks the repository's own model set: every `*.json` of `models/json-repo`,
//! `models/json-export-from-repo` and `models/json-export-from-tool` (52 files, the set the
//! repository's serde tests walk). Every model lands in exactly one bucket, and the buckets sum
//! to the number of files found — nothing is silently dropped:
//!
//!  * **equal** — both conversions succeeded and agree on every valid state;
//!  * **failed** — a conversion refused the model. Each failure is printed with its error and
//!    the reason it is or is not acceptable. Failures of models outside the
//!    [`KNOWN_UNSAFE_MODELS`] set fail the test.
//!
//! The enumeration mode (exhaustive or sampled) and the counts are printed per model.
//!
//! The test runs only with `BMA_MODELS_REQUIRE=1` set; without it, it prints a visible skip and
//! returns, so a direct `cargo test` without the flag does not fail. `scripts/verify.sh` runs
//! it with the flag set, and then a missing `models/` directory is an error, not a skip.
#![cfg(feature = "param-bn")]

use biodivine_lib_bdd::{Bdd, BddVariable, BddVariableSet, BddVariableSetBuilder};
use biodivine_lib_io_bma::BmaModel;
use biodivine_lib_io_logical::bma as logical_bma;
use biodivine_lib_io_logical::{Condition, UpdateFunction, Variable};
use biodivine_lib_param_bn::{BinaryOp, BooleanNetwork, FnUpdate, VariableId};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// The exhaustive-enumeration cap: a target whose regulator combinations number at most this
/// many is checked in every one of them. Beyond it the test samples [`SAMPLES`] combinations
/// with a fixed seed instead. The cap keeps the run time proportional to the model set; the
/// exact BDD check above covers every state either way.
const ENUMERATION_CAP: u128 = 4096;
/// The number of sampled states when the cap is exceeded.
const SAMPLES: u128 = 4096;
/// The seed of the sampler, so the sampled check is reproducible.
const SAMPLE_SEED: u64 = 0x4D41_4F44_454C_5331; // "MODEL_S1"

/// The three models this library's own test suite (`basic_binarization_test`) marks as unsafe:
/// their constant nodes carry update functions the conversion does not accept. A conversion
/// failure of one of them is expected and accepted; a failure of any *other* model fails the
/// test.
const KNOWN_UNSAFE_MODELS: &[&str] = &[
    "models/json-export-from-repo/Skin2D_5X2_TF.json",
    "models/json-export-from-repo/Skin2D_5X2.json",
    "models/json-export-from-tool/Leukaemia.json",
];

/// The number of JSON models of the repository's model set. Pinned: the files are tracked in
/// this repository, so a change to the set must be a change to this test.
const EXPECTED_MODELS: usize = 52;
/// The number of those models that are multi-valued (some variable's maximum level is above 1)
/// — the set the comparison is about. Pinned as above.
const EXPECTED_MULTI_VALUED: usize = 41;

/// Why a model did not reach the comparison, or that it reached it and agreed.
#[derive(Debug, Clone)]
enum Bucket {
    /// Both conversions succeeded and agree on every valid state.
    Equal,
    /// A conversion refused the model: which side, the error, and whether that is acceptable.
    Failed {
        side: &'static str,
        error: String,
        note: String,
    },
}

/// What the comparison of one model found, for the per-model report line.
struct Outcome {
    path: String,
    multi_valued: bool,
    variables: usize,
    /// The encoded bits compared (constants excluded).
    bits: usize,
    /// The bits equal on *every* state — stronger than the requirement; informational.
    bits_full_equal: usize,
    /// The target variables whose states were enumerated.
    targets: usize,
    /// The enumerated states checked.
    states: u128,
    exhaustive_targets: usize,
    sampled_targets: usize,
    bucket: Bucket,
}

/// One encoded bit: which BMA variable and level it is the bit of, the two sides' variable for
/// it, and its place in the shared BDD variable set.
struct BitInfo {
    var_id: u32,
    /// The BMA level this bit is for (`min + 1` .. `max`).
    level: u32,
    /// This library's conversion variable for the bit.
    network_var: VariableId,
    /// The index of the io-logical encoded variable for the bit.
    encoded_index: usize,
    /// The shared BDD variable (assigned after the variable set is built).
    bdd_var: BddVariable,
}

/// One BMA variable and its two sides: the level range, the io-logical variable indices (one
/// for a constant or a Boolean, one per bit otherwise), and this library's variables.
struct VarInfo {
    var_id: u32,
    min: u32,
    max: u32,
    /// The io-logical encoded variable indices, lowest bit first.
    encoded_indices: Vec<usize>,
    /// This library's conversion variables, lowest bit first; empty for a constant, whose
    /// dummy variable is tracked separately.
    network_vars: Vec<VariableId>,
}

/// A seeded sampler, so the reduced check is reproducible.
struct XorShift64(u64);

impl XorShift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A value in `0..bound` (`bound > 0`). The modulo bias is irrelevant for a test sampler.
    fn below(&mut self, bound: u128) -> u128 {
        u128::from(self.next_u64()) % bound
    }
}

/// The test: every JSON model of the repository's model set, in its bucket, tallied.
#[test]
fn boolean_encodings_agree_on_valid_states_of_every_repo_model() {
    let require = std::env::var("BMA_MODELS_REQUIRE").is_ok();
    if !require {
        println!(
            "skipped: set BMA_MODELS_REQUIRE=1 to run the Boolean-encoding comparison \
             (scripts/verify.sh runs it with the flag set)"
        );
        return;
    }
    // With the flag set the data is mandatory: a vacuous skip inside CI is not a pass.
    assert!(
        Path::new("models").is_dir(),
        "BMA_MODELS_REQUIRE is set but ./models is missing — the repository's model set \
         (models/json-repo, models/json-export-from-repo, models/json-export-from-tool) must \
         be present"
    );

    let mut paths: Vec<String> = Vec::new();
    for folder in [
        "models/json-repo",
        "models/json-export-from-repo",
        "models/json-export-from-tool",
    ] {
        let entries = std::fs::read_dir(folder).unwrap_or_else(|e| {
            panic!("cannot read {folder}: {e} — the model set is tracked in this repository")
        });
        let mut folder_paths: Vec<String> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            })
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        folder_paths.sort();
        paths.extend(folder_paths);
    }
    paths.sort();
    assert_eq!(
        paths.len(),
        EXPECTED_MODELS,
        "the model set changed: found {} JSON models, the test pins {EXPECTED_MODELS}",
        paths.len()
    );

    let mut outcomes: Vec<Outcome> = Vec::new();
    for path in &paths {
        outcomes.push(compare_model(path));
    }

    let mut equal = 0usize;
    let mut failed = 0usize;
    let mut multi_valued = 0usize;
    for outcome in &outcomes {
        if outcome.multi_valued {
            multi_valued += 1;
        }
        if KNOWN_UNSAFE_MODELS.contains(&outcome.path.as_str())
            && matches!(outcome.bucket, Bucket::Equal)
        {
            println!(
                "{}: converts after all — the repository's own suite (basic_binarization_test) \
                 skips it, but the conversion succeeds and the two encodings agree",
                outcome.path
            );
        }
        match &outcome.bucket {
            Bucket::Equal => {
                equal += 1;
                println!(
                    "{}: equal — {} variables, {} bits compared, {} of them equal on every \
                     state; {} targets, {} states checked ({} exhaustive, {} sampled)",
                    outcome.path,
                    outcome.variables,
                    outcome.bits,
                    outcome.bits_full_equal,
                    outcome.targets,
                    outcome.states,
                    outcome.exhaustive_targets,
                    outcome.sampled_targets,
                );
            }
            Bucket::Failed { side, error, note } => {
                failed += 1;
                println!(
                    "{}: FAILED ON {side} — {error}\n    acceptable: {note}",
                    outcome.path
                );
            }
        }
    }

    // Every model is in exactly one bucket, and the buckets sum to the number of files found.
    assert_eq!(
        equal + failed,
        outcomes.len(),
        "every model is in exactly one bucket"
    );
    assert_eq!(
        multi_valued, EXPECTED_MULTI_VALUED,
        "the multi-valued set changed: found {multi_valued} multi-valued models, the test pins \
         {EXPECTED_MULTI_VALUED}"
    );
    println!(
        "tally: {} models found, {multi_valued} multi-valued, {equal} equal, {failed} failed",
        outcomes.len()
    );

    // A conversion failure outside the known-unsafe set is a regression, not an accepted
    // failure; and the known-unsafe models must fail on this library's side, for the reason
    // the repository's own suite gives.
    for outcome in &outcomes {
        match &outcome.bucket {
            Bucket::Equal => {}
            Bucket::Failed { side, .. } => {
                if KNOWN_UNSAFE_MODELS.contains(&outcome.path.as_str()) {
                    assert_eq!(
                        *side, "the BMA library",
                        "{} failed on the io-logical side; the known-unsafe set is about this \
                         library's conversion",
                        outcome.path
                    );
                } else {
                    panic!(
                        "{} failed a conversion outside the known-unsafe set: {:?}",
                        outcome.path, outcome.bucket
                    );
                }
            }
        }
    }
}

/// Reads, converts and compares one model. A conversion refusal is an outcome, not a crash; a
/// difference on a valid state is a crash, because it is a bug in one of the two conversions.
fn compare_model(path: &str) -> Outcome {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    let model =
        BmaModel::from_json_string(&text).unwrap_or_else(|e| panic!("cannot parse {path}: {e}"));
    compare_parsed(path, &model)
}

/// The comparison of an already-parsed model; the fixture test and the repository models go
/// through exactly the same code.
fn compare_parsed(path: &str, model: &BmaModel) -> Outcome {
    let variables = model.network().variables();
    let multi_valued = variables.iter().any(|variable| variable.max_level() > 1);

    let base = |bucket| Outcome {
        path: path.to_owned(),
        multi_valued,
        variables: variables.len(),
        bits: 0,
        bits_full_equal: 0,
        targets: 0,
        states: 0,
        exhaustive_targets: 0,
        sampled_targets: 0,
        bucket,
    };

    // Side 1: this library's own conversion.
    let library_side = BooleanNetwork::try_from(model);
    // Side 2: io-logical's reading of the model, then its encoding. The comparison is about the
    // two encodings, not about the reading's default table limit, which is raisable for exactly
    // this kind of model: the largest function table of the repository's model set has 78,125
    // rows (seven regulators of range 0..=4 in `Metabolism demo.json`), so the limit is raised
    // to 2^20 — still a bound, and far above every table the set holds.
    let options = logical_bma::BmaImportOptions::new().with_table_size_limit(1 << 20);
    let io_side = logical_bma::to_logical_with(model, &options)
        .map(|conversion| conversion.value().clone().boolean_encoding());

    let (network, encoded) = match (library_side, io_side) {
        (Ok(network), Ok(encoded)) => (network, encoded),
        (Err(error), _) => {
            let note = if KNOWN_UNSAFE_MODELS.contains(&path) {
                "accepted: this library's own test suite (basic_binarization_test) skips this \
                 model as one whose constant nodes carry update functions the conversion does \
                 not accept"
                    .to_owned()
            } else {
                "NOT accepted: no known reason".to_owned()
            };
            return base(Bucket::Failed {
                side: "the BMA library",
                error: error.to_string(),
                note,
            });
        }
        (Ok(_), Err(error)) => {
            return base(Bucket::Failed {
                side: "io-logical",
                error: error.to_string(),
                note: "NOT accepted: io-logical reads every model this library converts".to_owned(),
            });
        }
    };

    // The pairing, by construction order on both sides: this library declares one Boolean
    // variable per level `min+1..=max` of every variable (one dummy variable for a constant),
    // in the order of `network.variables`; io-logical imports one variable per BMA variable in
    // the same order (maximum level `max - min`, `0` for a constant), and `boolean_encoding`
    // replaces each variable of maximum level above 1 by its bits, in place.
    let network_vars: Vec<VariableId> = network.variables().collect();
    let encoded_vars: &[Variable] = encoded.variables();
    let expected_network_vars: usize = variables
        .iter()
        .map(|variable| usize::max(1, (variable.max_level() - variable.min_level()) as usize))
        .sum();
    assert_eq!(
        network_vars.len(),
        expected_network_vars,
        "{path}: the conversion produced {} variables, the encoding expects {expected_network_vars}",
        network_vars.len()
    );

    let mut var_infos: Vec<VarInfo> = Vec::new();
    let mut bit_infos: Vec<BitInfo> = Vec::new();
    // The dummy variable of every constant, by BMA variable id.
    let mut constant_vars: HashMap<u32, VariableId> = HashMap::new();
    let mut network_walk = network_vars.iter().copied();
    let mut encoded_walk = 0usize;
    for variable in variables {
        let (min, max) = (variable.min_level(), variable.max_level());
        let width = max - min;
        if width == 0 {
            // A constant: one dummy variable on each side.
            let network_var = network_walk
                .next()
                .unwrap_or_else(|| panic!("{path}: the conversion ran out of variables"));
            let name = network.get_variable_name(network_var).clone();
            assert!(
                name.starts_with(&format!("v{}", variable.id()))
                    && name.ends_with(&format!("_b{min}")),
                "{path}: unexpected variable name {name} for the constant {}",
                variable.id()
            );
            // The library's constant function must be a constant, and no dynamics may read the
            // dummy — asserted below, when the shared BDD set turns every other function into a
            // BDD (a reference to the dummy fails the lookup there).
            let function = network
                .get_update_function(network_var)
                .clone()
                .unwrap_or_else(|| {
                    panic!(
                        "{path}: the constant {} has no update function",
                        variable.id()
                    )
                });
            assert!(
                matches!(function, FnUpdate::Const(_)),
                "{path}: the constant {} has the non-constant update function {function:?}",
                variable.id()
            );
            constant_vars.insert(variable.id(), network_var);
            var_infos.push(VarInfo {
                var_id: variable.id(),
                min,
                max,
                encoded_indices: vec![encoded_walk],
                network_vars: Vec::new(),
            });
            encoded_walk += 1;
            continue;
        }

        let mut encoded_indices = Vec::new();
        let mut network_group = Vec::new();
        for offset in 0..width {
            let level = min + 1 + offset;
            let network_var = network_walk
                .next()
                .unwrap_or_else(|| panic!("{path}: the conversion ran out of variables"));
            let name = network.get_variable_name(network_var).clone();
            assert!(
                name.starts_with(&format!("v{}", variable.id()))
                    && name.ends_with(&format!("_b{level}")),
                "{path}: unexpected variable name {name} for level {level} of {}",
                variable.id()
            );
            encoded_indices.push(encoded_walk);
            encoded_walk += 1;
            network_group.push(network_var);
            bit_infos.push(BitInfo {
                var_id: variable.id(),
                level,
                network_var,
                encoded_index: encoded_walk - 1,
                bdd_var: BddVariable::from_index(0), // replaced below
            });
        }
        var_infos.push(VarInfo {
            var_id: variable.id(),
            min,
            max,
            encoded_indices,
            network_vars: network_group,
        });
    }
    assert!(
        network_walk.next().is_none(),
        "{path}: the conversion produced more variables than the encoding"
    );
    assert_eq!(
        encoded_walk,
        encoded_vars.len(),
        "{path}: the two sides hold a different number of variables"
    );

    // The shared BDD variable set: one variable per encoded bit, in the walk order.
    let mut builder = BddVariableSetBuilder::new();
    for bit in &mut bit_infos {
        let name = format!("v{}_b{}", bit.var_id, bit.level);
        bit.bdd_var = builder.make_variable(&name);
    }
    let set = builder.build();

    // The lookups the two conversions need: this library's variables by BDD variable, and the
    // io-logical encoded variables by name (a condition names a variable by its identifier).
    let mut network_var_to_bdd: HashMap<VariableId, BddVariable> = HashMap::new();
    for bit in &bit_infos {
        network_var_to_bdd.insert(bit.network_var, bit.bdd_var);
    }
    // The name of every encoded variable, and the maximum level of the variable it stands for:
    // 1 for a bit or a kept Boolean variable, 0 for a constant.
    let mut encoded_by_name: HashMap<&str, (usize, u32)> = HashMap::new();
    for info in &var_infos {
        if info.max == info.min {
            encoded_by_name.insert(
                encoded_vars[info.encoded_indices[0]].identifier().as_str(),
                (info.encoded_indices[0], 0),
            );
        } else {
            for index in &info.encoded_indices {
                encoded_by_name.insert(encoded_vars[*index].identifier().as_str(), (*index, 1));
            }
        }
    }
    // The BDD variable of every encoded index (none for a constant).
    let mut bdd_by_encoded_index: HashMap<usize, BddVariable> = HashMap::new();
    for bit in &bit_infos {
        bdd_by_encoded_index.insert(bit.encoded_index, bit.bdd_var);
    }

    // The validity constraint: for every multi-valued variable, bit `k` implies bit `k-1`.
    let mut valid = set.mk_true();
    for info in &var_infos {
        let width = info.max - info.min;
        if width < 2 {
            continue;
        }
        for offset in 1..width {
            let higher = bdd_by_encoded_index[&(info.encoded_indices[offset as usize])];
            let lower = bdd_by_encoded_index[&(info.encoded_indices[offset as usize - 1])];
            let implication = set.mk_var(higher).not().or(&set.mk_var(lower));
            valid = valid.and(&implication);
        }
    }

    // The exact check: per bit, the two next-state conditions agree on every valid state.
    let mut bits_full_equal = 0usize;
    for bit in &bit_infos {
        let function = network
            .get_update_function(bit.network_var)
            .as_ref()
            .unwrap_or_else(|| {
                panic!(
                    "{path}: level {} of {} has no update function",
                    bit.level, bit.var_id
                )
            });
        let from_library = fn_update_to_bdd(
            function,
            &network_var_to_bdd,
            &set,
            path,
            bit.var_id,
            bit.level,
        );
        let from_io_logical = specified_to_bdd(
            encoded_vars[bit.encoded_index].update_function(),
            &encoded_by_name,
            &bdd_by_encoded_index,
            &set,
            path,
            bit.var_id,
            bit.level,
        );
        let difference = from_library.xor(&from_io_logical);
        if difference.is_false() {
            bits_full_equal += 1;
            continue;
        }
        let on_a_valid_state = difference.and(&valid);
        assert!(
            on_a_valid_state.is_false(),
            "{path}: the bit {}_b{} of variable {} differs on a VALID state (witness bits \
             {:?}); the two encodings must agree wherever the bit pattern is a canonical \
             encoding of a level",
            bit.var_id,
            bit.level,
            bit.var_id,
            on_a_valid_state
                .sat_valuations()
                .next()
                .map(|valuation| valuation.as_vector().to_vec()),
        );
    }

    // The per-state check: enumerate the regulator combinations of every target.
    let mut rng = XorShift64(SAMPLE_SEED);
    let mut targets = 0usize;
    let mut states = 0u128;
    let mut exhaustive_targets = 0usize;
    let mut sampled_targets = 0usize;
    for info in &var_infos {
        let (min, max) = (info.min, info.max);
        if max == min {
            continue; // constants are checked above
        }
        targets += 1;

        // The regulators: the ones the model declares, and the ones the formula mentions (the
        // io-logical reading takes the regulators from the formula's references). Plus the
        // target itself: both encodings mask a bit with its neighbours.
        let variable = model
            .network()
            .find_variable(info.var_id)
            .expect("the variable comes from this network");
        let mut regulators: HashSet<u32> = model.network().regulators(info.var_id, &None).collect();
        if let Some(biodivine_lib_io_bma::Formula::Valid(function)) = variable.formula() {
            regulators.extend(function.collect_variables());
        }
        regulators.insert(info.var_id);
        let regulators: Vec<u32> = {
            let mut sorted: Vec<u32> = regulators.into_iter().collect();
            sorted.sort_unstable();
            sorted
        };
        let spans: Vec<u128> = regulators
            .iter()
            .map(|id| {
                let regulator = model
                    .network()
                    .find_variable(*id)
                    .unwrap_or_else(|| panic!("{path}: unknown regulator {id}"));
                u128::from(regulator.max_level() - regulator.min_level()) + 1
            })
            .collect();
        let mut total: u128 = 1;
        for span in &spans {
            total = total.saturating_mul(*span);
        }

        // The indices to check: every combination up to the cap, or a seeded sample beyond it.
        let indices: Vec<u128> = if total <= ENUMERATION_CAP {
            exhaustive_targets += 1;
            (0..total).collect()
        } else {
            sampled_targets += 1;
            (0..SAMPLES)
                .map(|_| {
                    let mut index = 0u128;
                    for span in spans.iter().rev() {
                        index = index * *span + rng.below(*span);
                    }
                    index
                })
                .collect()
        };

        for index in indices {
            states += 1;
            // The level of every variable: the enumerated one for a regulator, the minimum for
            // the rest. One level per variable is a valid pattern by construction — the bits of
            // both encodings are derived from the level, never chosen directly.
            let mut levels: BTreeMap<u32, u32> = BTreeMap::new();
            for variable in variables {
                levels.insert(variable.id(), variable.min_level());
            }
            let mut remainder = index;
            for (position, id) in regulators.iter().enumerate() {
                let digit = remainder % spans[position];
                remainder /= spans[position];
                let regulator = model.network().find_variable(*id).unwrap();
                levels.insert(*id, regulator.min_level() + u32::try_from(digit).unwrap());
            }

            // This library's side: one Boolean per variable.
            let mut assignment: HashMap<VariableId, bool> = HashMap::new();
            for entry in &constant_vars {
                // The dummy bit of a constant: `true`, the value the encoding's own valuation
                // gives it. No function reads it (asserted by the BDD check above).
                assignment.insert(*entry.1, true);
            }
            for entry in &var_infos {
                if entry.network_vars.is_empty() {
                    continue;
                }
                let level = levels[&entry.var_id];
                for (offset, network_var) in entry.network_vars.iter().enumerate() {
                    let bit_level = entry.min + 1 + u32::try_from(offset).unwrap();
                    assignment.insert(*network_var, bit_level <= level);
                }
            }

            // io-logical's side: levels by variable name (a bit stands for 0 or 1, a constant
            // for its only level 0).
            let mut named_levels: HashMap<&str, u32> = HashMap::new();
            for entry in &var_infos {
                if entry.encoded_indices.is_empty() {
                    continue;
                }
                if entry.max == entry.min {
                    named_levels.insert(
                        encoded_vars[entry.encoded_indices[0]].identifier().as_str(),
                        0,
                    );
                } else {
                    let level = levels[&entry.var_id];
                    for (offset, encoded_index) in entry.encoded_indices.iter().enumerate() {
                        let bit_level = entry.min + 1 + u32::try_from(offset).unwrap();
                        named_levels.insert(
                            encoded_vars[*encoded_index].identifier().as_str(),
                            u32::from(bit_level <= level),
                        );
                    }
                }
            }

            // Compare the next-state bits of the target, one by one.
            for (offset, network_var) in info.network_vars.iter().enumerate() {
                let bit_level = min + 1 + u32::try_from(offset).unwrap();
                let function = network.get_update_function(*network_var).as_ref().unwrap();
                let next_library = function.evaluate(&assignment).unwrap_or_else(|| {
                    panic!(
                        "{path}: the update function of {}_b{} references \
                        an unassigned variable or a parameter",
                        info.var_id, bit_level
                    )
                });

                let encoded_index = info.encoded_indices[offset];
                let next_io = evaluate_specified(
                    encoded_vars[encoded_index].update_function(),
                    &named_levels,
                    path,
                    info.var_id,
                    bit_level,
                );
                let next_io_bit = next_io >= 1;

                assert_eq!(
                    next_library, next_io_bit,
                    "{path}: on a valid state the bit {}_b{} of variable {} updates differently \
                     (library: {next_library}, io-logical: {next_io_bit} — selected level {next_io}); \
                     state (id: level): {:?}",
                    info.var_id, bit_level, info.var_id, levels,
                );
            }
        }
    }

    base(Bucket::Equal).with_counts(
        bit_infos.len(),
        bits_full_equal,
        targets,
        states,
        exhaustive_targets,
        sampled_targets,
    )
}

impl Outcome {
    fn with_counts(
        mut self,
        bits: usize,
        bits_full_equal: usize,
        targets: usize,
        states: u128,
        exhaustive_targets: usize,
        sampled_targets: usize,
    ) -> Self {
        self.bits = bits;
        self.bits_full_equal = bits_full_equal;
        self.targets = targets;
        self.states = states;
        self.exhaustive_targets = exhaustive_targets;
        self.sampled_targets = sampled_targets;
        self
    }
}

/// This library's next-state function as a BDD over the shared variable set. A reference to a
/// variable outside the set is a reference to a constant's dummy — the assertion that no
/// dynamics reads a constant.
fn fn_update_to_bdd(
    function: &FnUpdate,
    network_var_to_bdd: &HashMap<VariableId, BddVariable>,
    set: &BddVariableSet,
    path: &str,
    var_id: u32,
    level: u32,
) -> Bdd {
    match function {
        FnUpdate::Const(value) => {
            if *value {
                set.mk_true()
            } else {
                set.mk_false()
            }
        }
        FnUpdate::Var(variable) => match network_var_to_bdd.get(variable) {
            Some(bdd_var) => set.mk_var(*bdd_var),
            None => panic!(
                "{path}: the update function of {}_b{} references the variable {:?}, which is \
                 a constant's dummy — no dynamics may read a constant",
                var_id, level, variable
            ),
        },
        FnUpdate::Not(inner) => {
            fn_update_to_bdd(inner, network_var_to_bdd, set, path, var_id, level).not()
        }
        FnUpdate::Binary(op, left, right) => {
            let left = fn_update_to_bdd(left, network_var_to_bdd, set, path, var_id, level);
            let right = fn_update_to_bdd(right, network_var_to_bdd, set, path, var_id, level);
            match op {
                BinaryOp::And => left.and(&right),
                BinaryOp::Or => left.or(&right),
                BinaryOp::Xor => left.xor(&right),
                BinaryOp::Iff => left.iff(&right),
                BinaryOp::Imp => left.not().or(&right),
            }
        }
        FnUpdate::Param(..) => panic!(
            "{path}: the update function of {}_b{} references an implicit parameter; the \
             conversion is expected to produce none",
            var_id, level
        ),
    }
}

/// io-logical's next-state function of one encoded variable as a BDD over the shared variable
/// set: the first matching term wins, and the default when none matches.
fn specified_to_bdd(
    function: &UpdateFunction,
    encoded_by_name: &HashMap<&str, (usize, u32)>,
    bdd_by_encoded_index: &HashMap<usize, BddVariable>,
    set: &BddVariableSet,
    path: &str,
    var_id: u32,
    level: u32,
) -> Bdd {
    match function {
        UpdateFunction::Unknown => panic!(
            "{path}: the encoded variable {}_b{} has an unknown update function; the reading \
             succeeded, so every variable must have one",
            var_id, level
        ),
        UpdateFunction::Specified {
            terms,
            default_level,
        } => {
            let mut selected = set.mk_false();
            let mut covered = set.mk_false();
            for term in terms {
                let condition = condition_to_bdd(
                    term.condition(),
                    encoded_by_name,
                    bdd_by_encoded_index,
                    set,
                    path,
                    var_id,
                    level,
                );
                if term.level().value() >= 1 {
                    // First match wins: the term selects unless an earlier one covers the state.
                    selected = selected.or(&condition.and_not(&covered));
                }
                covered = covered.or(&condition);
            }
            if default_level.value() >= 1 {
                selected = selected.or(&covered.not());
            }
            selected
        }
    }
}

/// An io-logical condition as a BDD over the shared variable set. Every variable a condition
/// of an encoded model names is either a bit or a kept Boolean variable (maximum level 1, so
/// its level *is* its bit) or a constant (maximum level 0, so its level is the fixed 0).
fn condition_to_bdd(
    condition: &Condition,
    encoded_by_name: &HashMap<&str, (usize, u32)>,
    bdd_by_encoded_index: &HashMap<usize, BddVariable>,
    set: &BddVariableSet,
    path: &str,
    var_id: u32,
    level: u32,
) -> Bdd {
    match condition {
        Condition::True => set.mk_true(),
        Condition::False => set.mk_false(),
        Condition::Comparison {
            variable,
            operator,
            level: threshold,
        } => {
            let (encoded_index, maximum) = *encoded_by_name
                .get(variable.as_str())
                .unwrap_or_else(|| panic!(
                    "{path}: the condition of {}_b{} names the variable {:?}, which the encoded \
                     model does not define",
                    var_id, level, variable
                ));
            if maximum == 0 {
                // A constant: its level is the fixed 0.
                let holds = compare(0, *operator, threshold.value());
                return if holds { set.mk_true() } else { set.mk_false() };
            }
            let bdd_var = *bdd_by_encoded_index
                .get(&encoded_index)
                .expect("a variable of maximum level 1 is a bit and has a BDD variable");
            let bit = set.mk_var(bdd_var);
            // The variable's level is its bit: 0 when off, 1 when on.
            let threshold = threshold.value();
            match operator {
                biodivine_lib_io_logical::ComparisonOperator::Less => {
                    if threshold == 0 {
                        set.mk_false()
                    } else if threshold == 1 {
                        bit.not()
                    } else {
                        set.mk_true()
                    }
                }
                biodivine_lib_io_logical::ComparisonOperator::LessOrEqual => {
                    if threshold >= 1 {
                        set.mk_true()
                    } else {
                        bit.not()
                    }
                }
                biodivine_lib_io_logical::ComparisonOperator::Equal => {
                    if threshold == 0 {
                        bit.not()
                    } else if threshold == 1 {
                        bit
                    } else {
                        set.mk_false()
                    }
                }
                biodivine_lib_io_logical::ComparisonOperator::GreaterOrEqual => {
                    if threshold == 0 {
                        set.mk_true()
                    } else if threshold == 1 {
                        bit
                    } else {
                        set.mk_false()
                    }
                }
                biodivine_lib_io_logical::ComparisonOperator::Greater => {
                    if threshold == 0 {
                        bit
                    } else {
                        set.mk_false()
                    }
                }
            }
        }
        Condition::And(conditions) => {
            let mut result = set.mk_true();
            for condition in conditions {
                result = result.and(&condition_to_bdd(
                    condition,
                    encoded_by_name,
                    bdd_by_encoded_index,
                    set,
                    path,
                    var_id,
                    level,
                ));
            }
            result
        }
        Condition::Or(conditions) => {
            let mut result = set.mk_false();
            for condition in conditions {
                result = result.or(&condition_to_bdd(
                    condition,
                    encoded_by_name,
                    bdd_by_encoded_index,
                    set,
                    path,
                    var_id,
                    level,
                ));
            }
            result
        }
        Condition::Not(inner) => condition_to_bdd(
            inner,
            encoded_by_name,
            bdd_by_encoded_index,
            set,
            path,
            var_id,
            level,
        )
        .not(),
        Condition::Call { function, .. } => panic!(
            "{path}: the condition of {}_b{} calls the uninterpreted function `{function}`; a \
             BMA model has no such functions",
            var_id, level
        ),
    }
}

/// The comparison of one level with a threshold, for the constant case.
fn compare(
    level: u32,
    operator: biodivine_lib_io_logical::ComparisonOperator,
    threshold: u32,
) -> bool {
    use biodivine_lib_io_logical::ComparisonOperator;
    match operator {
        ComparisonOperator::Less => level < threshold,
        ComparisonOperator::LessOrEqual => level <= threshold,
        ComparisonOperator::Equal => level == threshold,
        ComparisonOperator::GreaterOrEqual => level >= threshold,
        ComparisonOperator::Greater => level > threshold,
    }
}

/// io-logical's next state of one encoded variable under a named-level assignment: the first
/// matching term wins, the default when none matches.
fn evaluate_specified(
    function: &UpdateFunction,
    named_levels: &HashMap<&str, u32>,
    path: &str,
    var_id: u32,
    level: u32,
) -> u32 {
    match function {
        UpdateFunction::Unknown => panic!(
            "{path}: the encoded variable {}_b{} has an unknown update function",
            var_id, level
        ),
        UpdateFunction::Specified {
            terms,
            default_level,
        } => {
            for term in terms {
                if evaluate_condition(term.condition(), named_levels, path, var_id, level) {
                    return term.level().value();
                }
            }
            default_level.value()
        }
    }
}

/// An io-logical condition under a named-level assignment.
fn evaluate_condition(
    condition: &Condition,
    named_levels: &HashMap<&str, u32>,
    path: &str,
    var_id: u32,
    level: u32,
) -> bool {
    match condition {
        Condition::True => true,
        Condition::False => false,
        Condition::Comparison {
            variable,
            operator,
            level: threshold,
        } => {
            let actual = *named_levels.get(variable.as_str()).unwrap_or_else(|| {
                panic!(
                    "{path}: the condition of {}_b{} names the variable {:?}, which the state \
                     does not assign",
                    var_id, level, variable
                )
            });
            compare(actual, *operator, threshold.value())
        }
        Condition::And(conditions) => conditions
            .iter()
            .all(|condition| evaluate_condition(condition, named_levels, path, var_id, level)),
        Condition::Or(conditions) => conditions
            .iter()
            .any(|condition| evaluate_condition(condition, named_levels, path, var_id, level)),
        Condition::Not(inner) => !evaluate_condition(inner, named_levels, path, var_id, level),
        Condition::Call { function, .. } => panic!(
            "{path}: the condition of {}_b{} calls the uninterpreted function `{function}`",
            var_id, level
        ),
    }
}

/// A small hand-written model, to check the comparison machinery itself: two Boolean variables
/// and one two-valued variable, the last driven by the first. Run unconditionally (no model
/// set, no flag) so a regression in the machinery fails even where the repository data is not
/// present.
#[test]
fn the_comparison_machinery_agrees_on_a_handwritten_model() {
    let model_text = r#"<?xml version="1.0" encoding="utf-8"?>
<AnalysisInput ModelName="Encoding comparison fixture">
    <Variables>
        <Variable Id="1">
            <Name>a</Name>
            <RangeFrom>0</RangeFrom>
            <RangeTo>1</RangeTo>
            <Function>var(3)</Function>
        </Variable>
        <Variable Id="2">
            <Name>b</Name>
            <RangeFrom>0</RangeFrom>
            <RangeTo>1</RangeTo>
            <Function>1-var(1)</Function>
        </Variable>
        <Variable Id="3">
            <Name>c</Name>
            <RangeFrom>0</RangeFrom>
            <RangeTo>2</RangeTo>
            <Function>var(1) + var(2)</Function>
        </Variable>
    </Variables>
    <Relationships>
        <Relationship Id="1">
            <FromVariableId>3</FromVariableId>
            <ToVariableId>1</ToVariableId>
            <Type>Activator</Type>
        </Relationship>
        <Relationship Id="2">
            <FromVariableId>1</FromVariableId>
            <ToVariableId>2</ToVariableId>
            <Type>Inhibitor</Type>
        </Relationship>
        <Relationship Id="3">
            <FromVariableId>1</FromVariableId>
            <ToVariableId>3</ToVariableId>
            <Type>Activator</Type>
        </Relationship>
        <Relationship Id="4">
            <FromVariableId>2</FromVariableId>
            <ToVariableId>3</ToVariableId>
            <Type>Activator</Type>
        </Relationship>
    </Relationships>
</AnalysisInput>"#;
    let model = BmaModel::from_xml_string(model_text).expect("the fixture is well-formed");
    let outcome = compare_parsed("handwritten fixture", &model);
    assert!(
        matches!(outcome.bucket, Bucket::Equal),
        "the hand-written fixture did not compare equal: {:?}",
        outcome.bucket
    );
    assert!(
        outcome.bits > 0 && outcome.targets > 0,
        "the machinery found nothing to compare"
    );
}
