//! Where a literal appears in a filter expression, for the kinds whose
//! filters switch behavior on by naming a literal.

use filter_ast::Expr;

/// Whether some literal matching `matches` sits outside every `NOT`: the
/// expression can be satisfied by an item that literal selects.
pub(crate) fn literal_outside_not<T>(
    expr: Option<&Expr<T>>,
    matches: impl Fn(&T) -> bool + Copy,
) -> bool {
    match expr {
        Some(Expr::Literal(literal)) => matches(literal),
        Some(Expr::And(a, b) | Expr::Or(a, b)) => {
            literal_outside_not(Some(a), matches) || literal_outside_not(Some(b), matches)
        }
        Some(Expr::Not(_)) | None => false,
    }
}

/// Whether some literal matching `matches` appears anywhere, negated or not.
pub(crate) fn literal_anywhere<T>(
    expr: Option<&Expr<T>>,
    matches: impl Fn(&T) -> bool + Copy,
) -> bool {
    match expr {
        Some(Expr::Literal(literal)) => matches(literal),
        Some(Expr::And(a, b) | Expr::Or(a, b)) => {
            literal_anywhere(Some(a), matches) || literal_anywhere(Some(b), matches)
        }
        Some(Expr::Not(a)) => literal_anywhere(Some(a), matches),
        None => false,
    }
}
