//! Which parts of a `WHERE` the Soup `propf` expression can express.
//!
//! Soup matches a select option or an entity reference on a property, and
//! combines matches with and/or. It also has `not`, but Soup's `not` is a set
//! difference from every row, so it keeps rows whose cell is empty, while
//! SQL's `!=` drops them. Negated forms therefore never push down.
//!
//! A top-level `AND` pushes its pushable conjuncts and keeps the rest; an
//! `OR` pushes only when every side does, because a half-pushed `OR` would
//! drop rows the other side wanted. A conjunct pushes only when every column
//! it tests belongs to one relation, since each relation is fetched on its
//! own; the row id is not a property, so it never pushes. Nothing pushes
//! into `people`, whose query takes no filter.
//!
//! Nothing pushes into a left-joined relation either: filtering its read
//! narrows what the join matches, so a row with no match would survive with
//! `NULL`s where `WHERE` should drop it. Its conditions stay residual and
//! apply after the join.

use filter_ast::Expr;
use item_filters::ast::properties::{EntityRefId, PropertiesLiteral, PropertyMatchValue};

use crate::catalog::{Catalog, TableSource};
use crate::resolve::{
    Binding, ComparisonOperator, Filter, JoinKind, Relation, ResolvedJoin, Value, binding,
};

/// The expression pushed into each relation's query, indexed by relation,
/// and the filter that remains.
pub fn divide(
    catalog: &Catalog,
    filter: Filter,
    bindings: &[Binding],
    relations: &[Relation],
    joins: &[ResolvedJoin],
) -> (Vec<Option<Expr<PropertiesLiteral>>>, Option<Filter>) {
    let left_joined: Vec<usize> = joins
        .iter()
        .filter(|join| join.kind == JoinKind::Left)
        .map(|join| join.relation)
        .collect();
    let pushable = |filter: &Filter| {
        pushable(catalog, filter, bindings, relations)
            .filter(|(relation, _)| !left_joined.contains(relation))
    };
    let mut pushed: Vec<Vec<Expr<PropertiesLiteral>>> = vec![Vec::new(); relations.len()];
    let mut push_into = |relation: usize, expr: Expr<PropertiesLiteral>| {
        pushed[relation].push(expr);
    };
    let residual = match filter {
        Filter::And(parts) => {
            let mut kept = Vec::new();
            for part in parts {
                match pushable(&part) {
                    Some((relation, expr)) => push_into(relation, expr),
                    None => kept.push(part),
                }
            }
            match kept.len() {
                0 => None,
                1 => kept.pop(),
                _ => Some(Filter::And(kept)),
            }
        }
        other => match pushable(&other) {
            Some((relation, expr)) => {
                push_into(relation, expr);
                None
            }
            None => Some(other),
        },
    };
    (
        pushed
            .into_iter()
            .map(|parts| balanced(parts, Expr::and))
            .collect(),
        residual,
    )
}

/// The relation a whole filter tests and its `propf` form, or `None` if it
/// spans relations, tests `people`, or any part of it cannot be expressed.
fn pushable(
    catalog: &Catalog,
    filter: &Filter,
    bindings: &[Binding],
    relations: &[Relation],
) -> Option<(usize, Expr<PropertiesLiteral>)> {
    let mut relation = None;
    let mut spans = false;
    filter.for_each_column(&mut |key| {
        let owner = binding(bindings, key).map(|binding| binding.relation);
        match (relation, owner) {
            (None, Some(owner)) => relation = Some(owner),
            (Some(current), Some(owner)) if current == owner => {}
            _ => spans = true,
        }
    });
    let relation = relation?;
    if spans || relations.get(relation)?.source != TableSource::Database {
        return None;
    }
    Some((relation, push(catalog, filter, bindings, relations)?))
}

/// The whole filter as a `propf` expression, or `None` if any part of it
/// cannot be expressed.
fn push(
    catalog: &Catalog,
    filter: &Filter,
    bindings: &[Binding],
    relations: &[Relation],
) -> Option<Expr<PropertiesLiteral>> {
    match filter {
        Filter::Comparison {
            column,
            operator: ComparisonOperator::Equal,
            value,
        } => literal(catalog, *column, value, bindings, relations),
        Filter::In {
            column,
            values,
            negated: false,
        } => balanced(
            values
                .iter()
                .map(|value| literal(catalog, *column, value, bindings, relations))
                .collect::<Option<Vec<_>>>()?,
            Expr::or,
        ),
        Filter::Has {
            column,
            value,
            negated: false,
        } => literal(catalog, *column, value, bindings, relations),
        Filter::And(parts) => balanced(
            parts
                .iter()
                .map(|part| push(catalog, part, bindings, relations))
                .collect::<Option<Vec<_>>>()?,
            Expr::and,
        ),
        Filter::Or(parts) => balanced(
            parts
                .iter()
                .map(|part| push(catalog, part, bindings, relations))
                .collect::<Option<Vec<_>>>()?,
            Expr::or,
        ),
        _ => None,
    }
}

/// Pair adjacent terms in rounds so long associative filters have logarithmic
/// depth when cloned, serialized, or dropped.
fn balanced<T>(
    mut parts: Vec<Expr<T>>,
    combine: fn(Expr<T>, Expr<T>) -> Expr<T>,
) -> Option<Expr<T>> {
    while parts.len() > 1 {
        let mut terms = parts.into_iter();
        parts = std::iter::from_fn(|| {
            let left = terms.next()?;
            Some(match terms.next() {
                Some(right) => combine(left, right),
                None => left,
            })
        })
        .collect();
    }
    parts.pop()
}

/// A match on one option or one entity reference of the property behind a
/// key. Read-only (entity-property) columns hold no stored `DATABASE_ROW`
/// cells, so predicates on them stay residual for the fold.
fn literal(
    catalog: &Catalog,
    key: uuid::Uuid,
    value: &Value,
    bindings: &[Binding],
    relations: &[Relation],
) -> Option<Expr<PropertiesLiteral>> {
    let column = super::column_of(catalog, bindings, relations, key)?;
    if column.read_only {
        return None;
    }
    let definition = binding(bindings, key)?.column?;
    let value = match value {
        Value::Option(option) => PropertyMatchValue::SelectOption(option.into_uuid()),
        // Resolve accepted the id; the ref type rejects only quotes and
        // backslashes, which no id contains.
        Value::Entity(id) => PropertyMatchValue::EntityRef(EntityRefId::new(id.clone()).ok()?),
        _ => return None,
    };
    Some(Expr::Literal(PropertiesLiteral {
        property_definition_id: definition,
        entity_type: None,
        value,
    }))
}
