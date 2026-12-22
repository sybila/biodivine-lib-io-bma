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
/// `Debug`, `PartialEq` and `Hash` walk the tree with an explicit work list rather than with the
/// call stack, so they do not overflow the stack on a formula that nests thousands of groups.
/// `Clone` copies only this node: the sub-expressions are reference-counted and stay shared.
#[derive(Clone)]
pub enum BmaExpressionNodeData {
    Terminal(Literal),
    Unary(UnaryFn, BmaUpdateFunction),
    Arithmetic(ArithOp, BmaUpdateFunction, BmaUpdateFunction),
    Aggregation(AggregateFn, Vec<BmaUpdateFunction>),
}

impl BmaExpressionNodeData {
    /// Pushes the direct sub-expressions of this node to `target`, from left to right.
    fn push_children<'a>(&'a self, target: &mut Vec<&'a BmaExpressionNodeData>) {
        match self {
            BmaExpressionNodeData::Terminal(_) => {}
            BmaExpressionNodeData::Unary(_, child) => target.push(child.as_data()),
            BmaExpressionNodeData::Arithmetic(_, left, right) => {
                target.push(left.as_data());
                target.push(right.as_data());
            }
            BmaExpressionNodeData::Aggregation(_, children) => {
                target.extend(children.iter().map(BmaUpdateFunction::as_data));
            }
        }
    }

    /// All nodes of the tree in post-order: the sub-expressions of a node come before the node
    /// itself, from left to right. The walk does not use the call stack.
    pub(crate) fn post_order(&self) -> Vec<&BmaExpressionNodeData> {
        // Taking the last pending node first visits a node, then its children from right to
        // left. The reverse of that order is the post-order.
        let mut result = Vec::new();
        let mut pending = vec![self];
        while let Some(node) = pending.pop() {
            result.push(node);
            node.push_children(&mut pending);
        }
        result.reverse();
        result
    }

    /// How deeply the parentheses nest when the tree is printed.
    pub(crate) fn printed_nesting_depth(&self) -> usize {
        // The depths of the sub-expressions that wait for their parent node.
        let mut depths: Vec<usize> = Vec::new();
        for node in self.post_order() {
            let children = match node {
                BmaExpressionNodeData::Terminal(Literal::Const(_)) => {
                    depths.push(0);
                    continue;
                }
                BmaExpressionNodeData::Terminal(Literal::Var(_)) => 0,
                BmaExpressionNodeData::Unary(..) => 1,
                BmaExpressionNodeData::Arithmetic(..) => 2,
                BmaExpressionNodeData::Aggregation(_, children) => children.len(),
            };
            let deepest = depths.drain(depths.len() - children..).max();
            depths.push(deepest.unwrap_or(0) + 1);
        }
        depths.pop().unwrap_or(0)
    }
}

/// One piece of the debugging work list: text to write, or a node to print.
enum DebugFrame<'a> {
    Text(String),
    Node(&'a BmaExpressionNodeData),
}

impl<'a> DebugFrame<'a> {
    fn text(value: &str) -> Self {
        DebugFrame::Text(value.to_string())
    }

    /// The frames that print a sub-expression, including the name of its wrapper type.
    fn child(value: &'a BmaUpdateFunction) -> [Self; 3] {
        [
            DebugFrame::text("BmaUpdateFunction("),
            DebugFrame::Node(value.as_data()),
            DebugFrame::text(")"),
        ]
    }

    /// The frames that print one node, in printing order.
    fn node(data: &'a BmaExpressionNodeData) -> Vec<Self> {
        let mut frames = Vec::new();
        match data {
            BmaExpressionNodeData::Terminal(literal) => {
                frames.push(DebugFrame::Text(format!("Terminal({literal:?})")));
            }
            BmaExpressionNodeData::Unary(op, child) => {
                frames.push(DebugFrame::Text(format!("Unary({op:?}, ")));
                frames.extend(DebugFrame::child(child));
                frames.push(DebugFrame::text(")"));
            }
            BmaExpressionNodeData::Arithmetic(op, left, right) => {
                frames.push(DebugFrame::Text(format!("Arithmetic({op:?}, ")));
                frames.extend(DebugFrame::child(left));
                frames.push(DebugFrame::text(", "));
                frames.extend(DebugFrame::child(right));
                frames.push(DebugFrame::text(")"));
            }
            BmaExpressionNodeData::Aggregation(op, children) => {
                frames.push(DebugFrame::Text(format!("Aggregation({op:?}, [")));
                for (index, child) in children.iter().enumerate() {
                    if index > 0 {
                        frames.push(DebugFrame::text(", "));
                    }
                    frames.extend(DebugFrame::child(child));
                }
                frames.push(DebugFrame::text("])"));
            }
        }
        frames
    }
}

impl Debug for BmaExpressionNodeData {
    /// Writes the same text as a derived implementation would, on a single line.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mut stack = vec![DebugFrame::Node(self)];
        while let Some(frame) = stack.pop() {
            match frame {
                DebugFrame::Text(text) => f.write_str(&text)?,
                // The stack returns the last frame first.
                DebugFrame::Node(node) => stack.extend(DebugFrame::node(node).into_iter().rev()),
            }
        }
        Ok(())
    }
}

impl PartialEq for BmaExpressionNodeData {
    /// Structural equality of the two trees.
    fn eq(&self, other: &Self) -> bool {
        let (mut left_pending, mut right_pending) = (vec![self], vec![other]);
        while let (Some(left), Some(right)) = (left_pending.pop(), right_pending.pop()) {
            if std::ptr::eq(left, right) {
                continue; // A shared sub-expression.
            }
            let same = match (left, right) {
                (BmaExpressionNodeData::Terminal(a), BmaExpressionNodeData::Terminal(b)) => a == b,
                (BmaExpressionNodeData::Unary(a, _), BmaExpressionNodeData::Unary(b, _)) => a == b,
                (
                    BmaExpressionNodeData::Arithmetic(a, _, _),
                    BmaExpressionNodeData::Arithmetic(b, _, _),
                ) => a == b,
                (
                    BmaExpressionNodeData::Aggregation(a, a_children),
                    BmaExpressionNodeData::Aggregation(b, b_children),
                ) => a == b && a_children.len() == b_children.len(),
                _ => false,
            };
            if !same {
                return false;
            }
            // Both nodes have the same number of children, so the two lists stay aligned.
            left.push_children(&mut left_pending);
            right.push_children(&mut right_pending);
        }
        true
    }
}

impl Eq for BmaExpressionNodeData {}

impl std::hash::Hash for BmaExpressionNodeData {
    /// Hashes the same data as [`PartialEq`] compares, so equal trees have equal hashes.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let mut pending: Vec<&BmaExpressionNodeData> = vec![self];
        while let Some(node) = pending.pop() {
            std::mem::discriminant(node).hash(state);
            match node {
                BmaExpressionNodeData::Terminal(literal) => literal.hash(state),
                BmaExpressionNodeData::Unary(op, _) => op.hash(state),
                BmaExpressionNodeData::Arithmetic(op, _, _) => op.hash(state),
                BmaExpressionNodeData::Aggregation(op, children) => {
                    op.hash(state);
                    children.len().hash(state);
                }
            }
            node.push_children(&mut pending);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::update_function::{
        AggregateFn, ArithOp, BmaExpressionNodeData, BmaUpdateFunction, UnaryFn,
    };
    use std::hash::{DefaultHasher, Hash, Hasher};

    fn hash(value: &impl Hash) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    /// `min(abs(var(1)), (var(2) - 3))`
    fn example() -> BmaUpdateFunction {
        let abs = BmaUpdateFunction::mk_unary(UnaryFn::Abs, &BmaUpdateFunction::mk_variable(1));
        let minus = BmaUpdateFunction::mk_arithmetic(
            ArithOp::Minus,
            &BmaUpdateFunction::mk_variable(2),
            &BmaUpdateFunction::mk_constant(3),
        );
        BmaUpdateFunction::mk_aggregation(AggregateFn::Min, &[abs, minus])
    }

    #[test]
    fn display_and_debug_show_the_whole_tree() {
        let function = example();
        assert_eq!(function.to_string(), "min(abs(var(1)), (var(2) - 3))");
        assert_eq!(function.as_bma_string(), function.to_string());
        assert_eq!(function.as_data().printed_nesting_depth(), 3);
        let constant = BmaUpdateFunction::mk_constant(1);
        assert_eq!(constant.as_data().printed_nesting_depth(), 0);
        assert_eq!(
            format!("{function:?}"),
            "BmaUpdateFunction(Aggregation(Min, [\
             BmaUpdateFunction(Unary(Abs, BmaUpdateFunction(Terminal(Var(1))))), \
             BmaUpdateFunction(Arithmetic(Minus, BmaUpdateFunction(Terminal(Var(2))), \
             BmaUpdateFunction(Terminal(Const(3)))))]))"
        );
    }

    #[test]
    fn nodes_are_visited_after_their_children() {
        let function = example();
        let nodes: Vec<String> = function
            .as_data()
            .post_order()
            .into_iter()
            .map(|node| BmaUpdateFunction::from(node.clone()).to_string())
            .collect();
        assert_eq!(
            nodes,
            [
                "var(1)",
                "abs(var(1))",
                "var(2)",
                "3",
                "(var(2) - 3)",
                "min(abs(var(1)), (var(2) - 3))"
            ]
        );
    }

    #[test]
    fn equality_and_hash_compare_the_structure() {
        let texts = [
            "1",
            "2",
            "var(1)",
            "abs(1)",
            "ceil(1)",
            "abs(2)",
            "1 + 2",
            "2 + 1",
            "1 - 2",
            "min(1, 2)",
            "max(1, 2)",
            "min(1, 2, 2)",
            "min(1, 3)",
            "min(min(1, 2), 3)",
        ];
        for (i, left) in texts.iter().enumerate() {
            for (j, right) in texts.iter().enumerate() {
                // Parsed separately, so equal functions share no nodes.
                let a = BmaUpdateFunction::try_from(*left).unwrap();
                let b = BmaUpdateFunction::try_from(*right).unwrap();
                assert_eq!(a == b, i == j, "{left} and {right}");
                assert_eq!(a.as_data() == b.as_data(), i == j, "{left} and {right}");
                if i == j {
                    assert_eq!(hash(&a), hash(&b));
                    assert_eq!(hash(a.as_data()), hash(b.as_data()));
                }
            }
        }
    }

    #[test]
    fn clone_of_the_node_data_is_equal() {
        for text in ["1", "abs(1)", "1 + 2", "min(1, var(2), abs(3))"] {
            let function = BmaUpdateFunction::try_from(text).unwrap();
            let data: BmaExpressionNodeData = function.as_data().clone();
            assert_eq!(&data, function.as_ref());
        }
    }
}
