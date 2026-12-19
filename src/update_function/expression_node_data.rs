use crate::update_function::{AggregateFn, ArithOp, BmaUpdateFunction, Literal, UnaryFn};
use std::fmt::{self, Debug, Formatter};

/// Enum of possible node types in a BMA expression syntax tree.
///
/// In particular, a node type can be:
///     - A "terminal" node containing a literal (variable, constant).
///     - A "unary" node with a [`UnaryFn`] and a sub-expression.
///     - A binary "arithmetic" node, with a [`ArithOp`] and two sub-expressions.
///     - An "aggregation" node with an [`AggregateFn`] op and a list of sub-expressions.
///
/// # Deep formulas
///
/// Like [`BmaUpdateFunction`], this type implements `Clone`, `Debug`, `PartialEq` and `Hash`
/// with an explicit work list rather than with the call stack: a formula that nests thousands
/// of groups — deep enough to parse — can be cloned, printed, compared and hashed without
/// overflowing the stack. (Cloning a child is a reference-count bump of its
/// [`BmaUpdateFunction`], so the work is proportional to the number of nodes, not to their
/// depth.)
pub enum BmaExpressionNodeData {
    Terminal(Literal),
    Unary(UnaryFn, BmaUpdateFunction),
    Arithmetic(ArithOp, BmaUpdateFunction, BmaUpdateFunction),
    Aggregation(AggregateFn, Vec<BmaUpdateFunction>),
}

impl Clone for BmaExpressionNodeData {
    /// Clones the tree breadth-first and rebuilds it in reverse node order: a child always has
    /// a larger index than its parent, so it is already built when the parent is. Cloning a
    /// child is a reference-count bump, so the walk never recurses.
    fn clone(&self) -> Self {
        let mut nodes: Vec<&BmaExpressionNodeData> = vec![self];
        let mut i = 0;
        while i < nodes.len() {
            match nodes[i] {
                BmaExpressionNodeData::Terminal(_) => {}
                BmaExpressionNodeData::Unary(_, child) => nodes.push(child.as_data()),
                BmaExpressionNodeData::Arithmetic(_, left, right) => {
                    nodes.push(left.as_data());
                    nodes.push(right.as_data());
                }
                BmaExpressionNodeData::Aggregation(_, children) => {
                    nodes.extend(children.iter().map(BmaUpdateFunction::as_data));
                }
            }
            i += 1;
        }
        let mut built: Vec<BmaExpressionNodeData> =
            vec![BmaExpressionNodeData::Terminal(Literal::Const(0)); nodes.len()];
        for index in (0..nodes.len()).rev() {
            built[index] = match nodes[index] {
                BmaExpressionNodeData::Terminal(literal) => {
                    BmaExpressionNodeData::Terminal(*literal)
                }
                BmaExpressionNodeData::Unary(op, child) => {
                    BmaExpressionNodeData::Unary(*op, child.clone())
                }
                BmaExpressionNodeData::Arithmetic(op, left, right) => {
                    BmaExpressionNodeData::Arithmetic(*op, left.clone(), right.clone())
                }
                BmaExpressionNodeData::Aggregation(op, children) => {
                    BmaExpressionNodeData::Aggregation(*op, children.clone())
                }
            };
        }
        built.swap_remove(0)
    }
}

/// One piece of the debugging work list: text to write, or a child to print.
enum DebugFrame {
    Text(String),
    Child(BmaUpdateFunction),
}

/// Pushes the frames that print `data`, in reverse printing order (the stack pops last-in
/// first), so the walk stays iterative.
fn push_debug_frames(data: &BmaExpressionNodeData, stack: &mut Vec<DebugFrame>) {
    match data {
        BmaExpressionNodeData::Terminal(literal) => {
            stack.push(DebugFrame::Text(format!("{literal:?}")));
        }
        BmaExpressionNodeData::Unary(op, child) => {
            stack.push(DebugFrame::Text(")".to_string()));
            stack.push(DebugFrame::Child(child.clone()));
            stack.push(DebugFrame::Text(", ".to_string()));
            stack.push(DebugFrame::Text(format!("{op:?}")));
            stack.push(DebugFrame::Text("Unary(".to_string()));
        }
        BmaExpressionNodeData::Arithmetic(op, left, right) => {
            stack.push(DebugFrame::Text(")".to_string()));
            stack.push(DebugFrame::Child(right.clone()));
            stack.push(DebugFrame::Text(", ".to_string()));
            stack.push(DebugFrame::Child(left.clone()));
            stack.push(DebugFrame::Text(format!("{op:?}")));
            stack.push(DebugFrame::Text("Arithmetic(".to_string()));
        }
        BmaExpressionNodeData::Aggregation(op, children) => {
            stack.push(DebugFrame::Text("]".to_string()));
            for (index, child) in children.iter().enumerate().rev() {
                stack.push(DebugFrame::Child(child.clone()));
                if index > 0 {
                    stack.push(DebugFrame::Text(", ".to_string()));
                }
            }
            stack.push(DebugFrame::Text("[".to_string()));
            stack.push(DebugFrame::Text(", ".to_string()));
            stack.push(DebugFrame::Text(format!("{op:?}")));
            stack.push(DebugFrame::Text("Aggregation(".to_string()));
        }
    }
}

impl Debug for BmaExpressionNodeData {
    /// The same text the derived implementation would produce, written with an explicit work
    /// list so a deeply nested formula prints without overflowing the stack.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        let mut stack: Vec<DebugFrame> = Vec::new();
        push_debug_frames(self, &mut stack);
        while let Some(frame) = stack.pop() {
            match frame {
                DebugFrame::Text(text) => out.push_str(&text),
                DebugFrame::Child(child) => push_debug_frames(child.as_data(), &mut stack),
            }
        }
        f.write_str(&out)
    }
}

impl PartialEq for BmaExpressionNodeData {
    /// Structural equality, walked with an explicit stack of pairs, so a chain of a hundred
    /// thousand operators cannot overflow the stack.
    fn eq(&self, other: &Self) -> bool {
        let mut pending: Vec<(&BmaExpressionNodeData, &BmaExpressionNodeData)> =
            vec![(self, other)];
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

impl Eq for BmaExpressionNodeData {}

impl std::hash::Hash for BmaExpressionNodeData {
    /// Hashes the same data as [`PartialEq`] compares, and in the same order, so equal trees
    /// always get equal hashes. The walk is iterative.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let mut pending: Vec<&BmaExpressionNodeData> = vec![self];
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
