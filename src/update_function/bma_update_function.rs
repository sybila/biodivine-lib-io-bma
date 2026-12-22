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
/// Printing, comparing, hashing, evaluating and dropping a function, and collecting its
/// variables, walk the tree with an explicit work list, not with the call stack. A formula that
/// nests thousands of groups or chains thousands of operators therefore does not overflow the
/// stack. Cloning does not walk the tree at all.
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
    /// subtree that is still used by another function stays alive.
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
            // `into_inner` returns the data to exactly one of the owners, even when several
            // threads release the same node at once.
            let Some(data) = Arc::into_inner(arc) else {
                continue; // Another function still uses this node.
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

impl std::fmt::Debug for BmaUpdateFunction {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "BmaUpdateFunction({:?})", self.as_data())
    }
}

impl PartialEq for BmaUpdateFunction {
    /// Structural equality of the trees.
    fn eq(&self, other: &Self) -> bool {
        self.as_data() == other.as_data()
    }
}

impl Eq for BmaUpdateFunction {}

impl std::hash::Hash for BmaUpdateFunction {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_data().hash(state);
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

/// One piece of the printing work list: text to write, or a sub-expression to print.
enum Frame<'a> {
    Text(String),
    Function(&'a BmaUpdateFunction),
}

impl Display for BmaUpdateFunction {
    /// Writes the formula in the BMA format: a unary operator applies to a parenthesized
    /// argument, an arithmetic operator is written between parentheses, and an aggregation
    /// separates its arguments with `", "`.
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut stack = vec![Frame::Function(self)];
        while let Some(frame) = stack.pop() {
            let function = match frame {
                Frame::Text(text) => {
                    f.write_str(&text)?;
                    continue;
                }
                Frame::Function(function) => function,
            };
            // The stack returns the last frame first, so the frames are pushed in reverse.
            match function.as_data() {
                BmaExpressionNodeData::Terminal(literal) => write!(f, "{literal}")?,
                BmaExpressionNodeData::Unary(op, arg) => {
                    write!(f, "{op}(")?;
                    stack.push(Frame::Text(")".to_string()));
                    stack.push(Frame::Function(arg));
                }
                BmaExpressionNodeData::Arithmetic(op, left, right) => {
                    f.write_str("(")?;
                    stack.push(Frame::Text(")".to_string()));
                    stack.push(Frame::Function(right));
                    stack.push(Frame::Text(format!(" {op} ")));
                    stack.push(Frame::Function(left));
                }
                BmaExpressionNodeData::Aggregation(op, args) => {
                    write!(f, "{op}(")?;
                    stack.push(Frame::Text(")".to_string()));
                    for (index, arg) in args.iter().enumerate().rev() {
                        stack.push(Frame::Function(arg));
                        if index > 0 {
                            stack.push(Frame::Text(", ".to_string()));
                        }
                    }
                }
            }
        }
        Ok(())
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
