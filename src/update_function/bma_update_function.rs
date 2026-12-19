use crate::update_function::expression_parser::parse_bma_formula;
use crate::update_function::{
    AggregateFn, ArithOp, BmaExpressionNodeData, InvalidBmaExpression, Literal, UnaryFn,
};
use crate::utils::take_if_not_blank;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt::{Display, Formatter};
use std::sync::Arc;

/// A wrapper type that stores [`BmaExpressionNodeData`] using an atomic reference counter
/// such that it can be safely cloned without data duplication, or shared between threads
/// (e.g. when using Python/JavaScript bindings).
///
/// # Deep formulas
///
/// The `Clone`, `Debug`, `PartialEq`, `Hash`, `Display` and `Drop` implementations of this type
/// walk the tree with an explicit work list, not with the call stack: a formula that nests
/// thousands of groups — deep enough to parse, since the parser guards its own depth — can be
/// printed, compared, hashed, cloned and dropped without overflowing the stack. The one
/// exception is `Drop` of a *shared* subtree (a subexpression cloned into two places): the
/// shared part is released by the standard recursive drop glue, so a deep shared subtree keeps
/// the stack cost; a formula read from a file is never shared, and the guarantee covers it.
pub struct BmaUpdateFunction(Arc<BmaExpressionNodeData>);

impl Clone for BmaUpdateFunction {
    /// Cloning is a reference-count bump: the tree is shared, not copied, so cloning never
    /// walks it.
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

// Whether the iterative drop is already running on this thread. The placeholder values the
// drop leaves behind (`mk_constant(0)` and the shallow `Arc`s) are dropped through the same
// `drop` when they go out of scope; without the guard each of those drops would start the
// iterative drop again, and the recursion would never end.
thread_local! {
    static ITERATIVE_DROP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Drop for BmaUpdateFunction {
    /// Drops the whole subtree without recursion: the uniquely-owned nodes are detached into
    /// an explicit work list, and each is released only after its own children are gone. A
    /// chain of a hundred thousand operators therefore cannot overflow the stack here. A
    /// subtree that is still shared when its turn comes is released by the standard drop glue
    /// (see the type documentation).
    fn drop(&mut self) {
        if ITERATIVE_DROP.with(|running| running.replace(true)) {
            // Already inside the iterative drop: this value is one of the shallow
            // placeholders, and releasing it is the compiler's field-drop work.
            return;
        }
        let taken = std::mem::replace(self, Self::mk_constant(0));
        let mut pending: Vec<Self> = vec![taken];
        while let Some(mut node) = pending.pop() {
            // The inner `Arc` moves out through `replace` on the field (a type with `Drop`
            // cannot be partially moved); the node left behind holds a shallow constant.
            let arc = std::mem::replace(
                &mut node.0,
                Arc::new(BmaExpressionNodeData::Terminal(Literal::Const(0))),
            );
            let data = match Arc::try_unwrap(arc) {
                Ok(data) => data,
                // Shared: hand it to the standard glue and move on.
                Err(shared) => {
                    drop(shared);
                    continue;
                }
            };
            match data {
                BmaExpressionNodeData::Terminal(_) => {}
                BmaExpressionNodeData::Unary(_, child) => pending.push(child),
                BmaExpressionNodeData::Arithmetic(_, left, right) => {
                    pending.push(left);
                    pending.push(right);
                }
                BmaExpressionNodeData::Aggregation(_, children) => {
                    pending.extend(children);
                }
            }
            // `data` holds no children any more; releasing it is shallow work.
        }
        ITERATIVE_DROP.with(|running| running.set(false));
    }
}

/// One piece of the printing or debugging work list. The data frame holds a reference-counted
/// handle to the node, so building the work list never walks the tree.
enum Frame {
    Text(String),
    Function(BmaUpdateFunction),
    Data(Arc<BmaExpressionNodeData>),
}

impl std::fmt::Debug for BmaUpdateFunction {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut out = String::new();
        let mut stack: Vec<Frame> = vec![Frame::Function(self.clone())];
        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Text(text) => out.push_str(&text),
                Frame::Function(function) => {
                    stack.push(Frame::Text(")".to_string()));
                    stack.push(Frame::Data(Arc::clone(&function.0)));
                    stack.push(Frame::Text("BmaUpdateFunction(".to_string()));
                }
                Frame::Data(data) => {
                    for piece in node_data_debug_frames(data.as_ref()) {
                        stack.push(piece);
                    }
                }
            }
        }
        f.write_str(&out)
    }
}

/// The `Debug` pieces of one node, in printing order; children come as [`Frame::Function`]
/// tasks so the walk stays iterative.
fn node_data_debug_frames(data: &BmaExpressionNodeData) -> Vec<Frame> {
    // Built in REVERSE printing order: the stack pops last-in first.
    match data {
        BmaExpressionNodeData::Terminal(literal) => {
            vec![Frame::Text(format!("{literal:?}"))]
        }
        BmaExpressionNodeData::Unary(op, child) => vec![
            Frame::Text(")".to_string()),
            Frame::Function(child.clone()),
            Frame::Text(", ".to_string()),
            Frame::Text(format!("{op:?}")),
            Frame::Text("Unary(".to_string()),
        ],
        BmaExpressionNodeData::Arithmetic(op, left, right) => vec![
            Frame::Text(")".to_string()),
            Frame::Function(right.clone()),
            Frame::Text(", ".to_string()),
            Frame::Function(left.clone()),
            Frame::Text(format!("{op:?}")),
            Frame::Text("Arithmetic(".to_string()),
        ],
        BmaExpressionNodeData::Aggregation(op, children) => {
            let mut frames = vec![Frame::Text("]".to_string())];
            for (index, child) in children.iter().enumerate().rev() {
                frames.push(Frame::Function(child.clone()));
                if index > 0 {
                    frames.push(Frame::Text(", ".to_string()));
                }
            }
            frames.push(Frame::Text("[".to_string()));
            frames.push(Frame::Text(", ".to_string()));
            frames.push(Frame::Text(format!("{op:?}")));
            frames.push(Frame::Text("Aggregation(".to_string()));
            frames
        }
    }
}

impl PartialEq for BmaUpdateFunction {
    /// Structural equality of the trees, walked with an explicit stack of pairs, so a chain of
    /// a hundred thousand operators cannot overflow the stack.
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        let mut pending: Vec<(&BmaExpressionNodeData, &BmaExpressionNodeData)> =
            vec![(self.0.as_ref(), other.0.as_ref())];
        while let Some((left, right)) = pending.pop() {
            let same = match (left, right) {
                (BmaExpressionNodeData::Terminal(a), BmaExpressionNodeData::Terminal(b)) => a == b,
                (
                    BmaExpressionNodeData::Unary(op_a, child_a),
                    BmaExpressionNodeData::Unary(op_b, child_b),
                ) => {
                    if op_a == op_b {
                        pending.push((child_a.as_data(), child_b.as_data()));
                        true
                    } else {
                        false
                    }
                }
                (
                    BmaExpressionNodeData::Arithmetic(op_a, left_a, right_a),
                    BmaExpressionNodeData::Arithmetic(op_b, left_b, right_b),
                ) => {
                    if op_a == op_b {
                        pending.push((left_a.as_data(), left_b.as_data()));
                        pending.push((right_a.as_data(), right_b.as_data()));
                        true
                    } else {
                        false
                    }
                }
                (
                    BmaExpressionNodeData::Aggregation(op_a, children_a),
                    BmaExpressionNodeData::Aggregation(op_b, children_b),
                ) if op_a == op_b && children_a.len() == children_b.len() => {
                    for (a, b) in children_a.iter().zip(children_b.iter()) {
                        pending.push((a.as_data(), b.as_data()));
                    }
                    true
                }
                _ => false,
            };
            if !same {
                return false;
            }
        }
        true
    }
}

impl Eq for BmaUpdateFunction {}

impl std::hash::Hash for BmaUpdateFunction {
    /// Hashes the same data as [`PartialEq`] compares, and in the same order, so equal
    /// functions always get equal hashes. The walk is iterative.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let mut pending: Vec<&BmaExpressionNodeData> = vec![self.0.as_ref()];
        while let Some(node) = pending.pop() {
            std::mem::discriminant(node).hash(state);
            match node {
                BmaExpressionNodeData::Terminal(literal) => literal.hash(state),
                BmaExpressionNodeData::Unary(op, child) => {
                    op.hash(state);
                    pending.push(child.as_data());
                }
                BmaExpressionNodeData::Arithmetic(op, left, right) => {
                    op.hash(state);
                    pending.push(left.as_data());
                    pending.push(right.as_data());
                }
                BmaExpressionNodeData::Aggregation(op, children) => {
                    op.hash(state);
                    children.len().hash(state);
                    for child in children.iter().rev() {
                        pending.push(child.as_data());
                    }
                }
            }
        }
    }
}

/// Utility data access.
impl BmaUpdateFunction {
    /// Get a reference to the underlying [`BmaExpressionNodeData`].
    #[must_use]
    pub fn as_data(&self) -> &BmaExpressionNodeData {
        self.0.as_ref()
    }

    /// Build a string representation of this update function compatible with BMA format.
    #[must_use]
    pub fn as_bma_string(&self) -> String {
        self.to_string()
    }
}

/// Utility constructors and methods
impl BmaUpdateFunction {
    /// Create a "unary" [`BmaUpdateFunction`] from the given arguments.
    ///
    /// See also [`BmaExpressionNodeData::Unary`].
    #[must_use]
    pub fn mk_unary(op: UnaryFn, child: &BmaUpdateFunction) -> BmaUpdateFunction {
        BmaExpressionNodeData::Unary(op, child.clone()).into()
    }

    /// Create a "binary" arithmetic [`BmaUpdateFunction`] from the given arguments.
    ///
    /// See also [`BmaExpressionNodeData::Arithmetic`].
    #[must_use]
    pub fn mk_arithmetic(
        op: ArithOp,
        left: &BmaUpdateFunction,
        right: &BmaUpdateFunction,
    ) -> BmaUpdateFunction {
        BmaExpressionNodeData::Arithmetic(op, left.clone(), right.clone()).into()
    }

    /// Create a [`BmaUpdateFunction`] representing an integer constant.
    ///
    /// See also [`BmaExpressionNodeData::Terminal`] and [`Literal::Const`].
    #[must_use]
    pub fn mk_constant(constant_val: i32) -> BmaUpdateFunction {
        BmaExpressionNodeData::Terminal(Literal::Const(constant_val)).into()
    }

    /// Create a [`BmaUpdateFunction`] representing a variable (using an ID).
    ///
    /// See also [`BmaExpressionNodeData::Terminal`] and [`Literal::Var`].
    #[must_use]
    pub fn mk_variable(var_id: u32) -> BmaUpdateFunction {
        BmaExpressionNodeData::Terminal(Literal::Var(var_id)).into()
    }

    /// Create a [`BmaUpdateFunction`] representing an aggregation operator
    /// applied to given arguments.
    ///
    /// Precondition: The list of inner nodes must not be empty!
    #[must_use]
    pub fn mk_aggregation(op: AggregateFn, inner_nodes: &[BmaUpdateFunction]) -> BmaUpdateFunction {
        assert!(!inner_nodes.is_empty(), "At least one argument required.");
        BmaExpressionNodeData::Aggregation(op, inner_nodes.to_vec()).into()
    }

    /// Return true if this function is a constant.
    ///
    /// Note that this only performs a syntactic check. Something like `0 - 0` will not be
    /// considered constant in this case.
    #[must_use]
    pub fn is_constant(&self) -> bool {
        self.as_constant().is_some()
    }

    /// If this function represents a constant, return its value; otherwise return `None`.
    ///
    /// Note that this only performs a syntactic check. Something like `0 - 0` will not be
    /// considered constant in this case.
    #[must_use]
    pub fn as_constant(&self) -> Option<i32> {
        match self.as_data() {
            BmaExpressionNodeData::Terminal(Literal::Const(value)) => Some(*value),
            _ => None,
        }
    }
}

impl BmaUpdateFunction {
    /// Parse new [`BmaUpdateFunction`] tree directly from a string representation.
    ///
    /// Arg `variable_id_hint` is a map of variable IDs to their names. It is needed because there
    /// are some weird format differences between different variants, and a variable can be
    /// referenced by either its ID or its name. We convert everything to IDs
    /// for easier processing.
    pub fn parse_with_hint(
        expression: &str,
        variable_id_hint: &[(u32, String)],
    ) -> Result<BmaUpdateFunction, InvalidBmaExpression> {
        parse_bma_formula(expression, variable_id_hint)
            .map_err(|e| InvalidBmaExpression::from_parser_error(e, expression.to_string()))
    }

    /// The same as [`BmaUpdateFunction::parse_with_hint`], but if the string is empty, the
    /// method returns `None`.
    #[must_use]
    pub fn parse_optional_with_hint(
        expression: &str,
        variable_id_hint: &[(u32, String)],
    ) -> Option<Result<BmaUpdateFunction, InvalidBmaExpression>> {
        let expression = take_if_not_blank(expression)?;
        Some(BmaUpdateFunction::parse_with_hint(
            expression.as_str(),
            variable_id_hint,
        ))
    }
}

impl TryFrom<&str> for BmaUpdateFunction {
    type Error = InvalidBmaExpression;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::parse_with_hint(value, &[])
    }
}

impl AsRef<BmaExpressionNodeData> for BmaUpdateFunction {
    fn as_ref(&self) -> &BmaExpressionNodeData {
        self.as_data()
    }
}

impl From<BmaExpressionNodeData> for BmaUpdateFunction {
    fn from(value: BmaExpressionNodeData) -> Self {
        BmaUpdateFunction(Arc::new(value))
    }
}

impl Display for BmaUpdateFunction {
    /// Writes the formula with an explicit work list, so a deeply nested formula prints
    /// without overflowing the stack. The text is the one the recursive implementation wrote:
    /// a unary operator applies to a parenthesised argument, an arithmetic operator is written
    /// between parentheses, an aggregation separates its arguments with `", "`.
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut out = String::new();
        let mut stack: Vec<Frame> = vec![Frame::Function(self.clone())];
        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Text(text) => out.push_str(&text),
                Frame::Function(function) => {
                    stack.push(Frame::Data(Arc::clone(&function.0)));
                }
                Frame::Data(data) => match data.as_ref() {
                    BmaExpressionNodeData::Terminal(literal) => {
                        out.push_str(&literal.to_string());
                    }
                    BmaExpressionNodeData::Unary(op, arg) => {
                        stack.push(Frame::Text(")".to_string()));
                        stack.push(Frame::Function(arg.clone()));
                        stack.push(Frame::Text("(".to_string()));
                        stack.push(Frame::Text(op.to_string()));
                    }
                    BmaExpressionNodeData::Arithmetic(op, arg1, arg2) => {
                        stack.push(Frame::Text(")".to_string()));
                        stack.push(Frame::Function(arg2.clone()));
                        stack.push(Frame::Text(format!(" {op} ")));
                        stack.push(Frame::Function(arg1.clone()));
                        stack.push(Frame::Text("(".to_string()));
                    }
                    BmaExpressionNodeData::Aggregation(op, args) => {
                        stack.push(Frame::Text(")".to_string()));
                        for (index, arg) in args.iter().enumerate().rev() {
                            stack.push(Frame::Function(arg.clone()));
                            if index > 0 {
                                stack.push(Frame::Text(", ".to_string()));
                            }
                        }
                        stack.push(Frame::Text("(".to_string()));
                        stack.push(Frame::Text(op.to_string()));
                    }
                },
            }
        }
        f.write_str(&out)
    }
}

impl Serialize for BmaUpdateFunction {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.to_string().as_str())
    }
}

impl<'de> Deserialize<'de> for BmaUpdateFunction {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        BmaUpdateFunction::try_from(value.as_str()).map_err(serde::de::Error::custom)
    }
}
