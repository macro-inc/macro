//! The hits of a query ordered by a [`SortKey`]: each matching document with
//! the value [`SortKey::value`] computes, read by point probes of its facts'
//! primary keys. The window plan walks one sort fact's index and cannot order
//! by a computed value, so these queries always take the set-based plan.

use predicate_index::{
    SORT_KEY_MISSING_PRIMARY, SORT_KEY_PRIMARY_LIMIT, SORT_KEY_SECONDARY_MAX, SortDirection,
    SortKey, SortKeyPrimary,
};
use turso_core::Value;

use super::text;
use crate::sql::Sql;

const SECONDARY_SCALE: i64 = SORT_KEY_SECONDARY_MAX + 1;

/// The tables one fact source reads.
struct Source {
    id: &'static str,
    documents: &'static str,
    sort_facts: &'static str,
    sort_key: &'static str,
    exact_facts: &'static str,
    exact_key: &'static str,
}

const SOURCES: [Source; 2] = [
    Source {
        id: "0",
        documents: "index_documents",
        sort_facts: "sort_facts",
        sort_key: "sqlite_autoindex_sort_facts_1",
        exact_facts: "exact_facts",
        exact_key: "sqlite_autoindex_exact_facts_1",
    },
    Source {
        id: "1",
        documents: "optimistic_index_documents",
        sort_facts: "optimistic_sort_facts",
        sort_key: "sqlite_autoindex_optimistic_sort_facts_1",
        exact_facts: "optimistic_exact_facts",
        exact_key: "sqlite_autoindex_optimistic_exact_facts_1",
    },
];

/// `value` divided by `divisor` and rounded down, as `i64::div_euclid` does for
/// a positive divisor (SQL division truncates toward zero).
fn floor_div(value: &'static str, divisor: Sql) -> Sql {
    crate::sql!(
        "(({value} - ((({value}) % {divisor}) + {divisor}) % {divisor}) / {divisor})",
        value,
        divisor
    )
}

/// Pack a present `primary`, its absence test, and the secondary microseconds
/// as [`predicate_index::pack_sort_key`] does.
fn pack(missing: Sql, primary: Sql, direction: SortDirection) -> Sql {
    let sign = match direction {
        SortDirection::Asc => "",
        SortDirection::Desc => "-",
    };
    crate::sql!(
        "(CASE WHEN {missing} THEN {absent} ELSE {sign}MAX(-{limit}, MIN({limit}, {primary})) END) * {scale} + ({max} - MAX(0, MIN({max}, {seconds})))",
        missing,
        absent = Sql::constant::<SORT_KEY_MISSING_PRIMARY>(),
        sign,
        limit = Sql::constant::<SORT_KEY_PRIMARY_LIMIT>(),
        primary,
        scale = Sql::constant::<SECONDARY_SCALE>(),
        max = Sql::constant::<SORT_KEY_SECONDARY_MAX>(),
        seconds = floor_div("COALESCE(u.value, 0)", Sql::constant::<1_000_000>()),
    )
}

/// Push the CTEs that give `hits(record_key, value)` for the documents in
/// `matches(source, document_id)`, with their parameters.
pub(super) fn push_hits(
    ctes: &mut Vec<Sql>,
    parameters: &mut Vec<Value>,
    matches: &Sql,
    hits: &Sql,
    ranks: Sql,
    sort_key: &SortKey,
) {
    let secondary = text(sort_key.secondary.as_str());
    let selects = match &sort_key.primary {
        SortKeyPrimary::Date {
            instant,
            whole_day,
            whole_day_offset_minutes,
        } => {
            let minute = || Sql::constant::<60_000_000>();
            let primary = crate::sql!(
                "COALESCE({instant}, {whole_day} - ?)",
                instant = floor_div("i.value", minute()),
                whole_day = floor_div("w.value", minute()),
            );
            let value = pack(
                Sql::from("i.value IS NULL AND w.value IS NULL"),
                primary,
                sort_key.direction,
            );
            SOURCES
                .iter()
                .map(|source| {
                    parameters.extend([
                        Value::from_i64(i64::from(*whole_day_offset_minutes)),
                        text(instant.as_str()),
                        text(whole_day.as_str()),
                        secondary.clone(),
                    ]);
                    crate::sql!(
                        "SELECT d.record_key, {value} FROM {matches} AS m CROSS JOIN {documents} AS d ON m.source = {id} AND d.id = m.document_id LEFT JOIN {sort_facts} AS i INDEXED BY {sort_key} ON i.document_id = m.document_id AND i.attribute = ? LEFT JOIN {sort_facts} AS w INDEXED BY {sort_key} ON w.document_id = m.document_id AND w.attribute = ? LEFT JOIN {sort_facts} AS u INDEXED BY {sort_key} ON u.document_id = m.document_id AND u.attribute = ?",
                        value = &value,
                        matches,
                        documents = source.documents,
                        id = source.id,
                        sort_facts = source.sort_facts,
                        sort_key = source.sort_key,
                    )
                })
                .collect::<Vec<_>>()
        }
        SortKeyPrimary::Rank {
            attribute,
            ranks: values,
        } => {
            let rank_name = ranks;
            let rows = if values.is_empty() {
                Sql::from("SELECT NULL, NULL WHERE 0")
            } else {
                for rank in values {
                    parameters.push(Value::from_blob(rank.value.as_bytes().to_vec()));
                    parameters.push(Value::from_i64(rank.rank));
                }
                Sql::repeat("SELECT ?, ?", values.len(), " UNION ALL ")
            };
            ctes.push(crate::sql!(
                "{rank_name}(value, rank) AS MATERIALIZED ({rows})",
                rank_name = &rank_name,
                rows
            ));
            let value = pack(
                Sql::from("MIN(r.rank) IS NULL"),
                Sql::from("MIN(r.rank)"),
                sort_key.direction,
            );
            SOURCES
                .iter()
                .map(|source| {
                    parameters.extend([secondary.clone(), text(attribute.as_str())]);
                    crate::sql!(
                        "SELECT d.record_key, {value} FROM {matches} AS m CROSS JOIN {documents} AS d ON m.source = {id} AND d.id = m.document_id LEFT JOIN {sort_facts} AS u INDEXED BY {sort_key} ON u.document_id = m.document_id AND u.attribute = ? LEFT JOIN {exact_facts} AS f INDEXED BY {exact_key} ON f.document_id = m.document_id AND f.attribute = ? LEFT JOIN {rank_name} AS r ON r.value = f.value GROUP BY m.document_id, d.record_key, u.value",
                        value = &value,
                        matches,
                        documents = source.documents,
                        id = source.id,
                        sort_facts = source.sort_facts,
                        sort_key = source.sort_key,
                        exact_facts = source.exact_facts,
                        exact_key = source.exact_key,
                        rank_name = &rank_name,
                    )
                })
                .collect::<Vec<_>>()
        }
    };
    ctes.push(crate::sql!(
        "{hits}(record_key, value) AS MATERIALIZED ({union})",
        hits,
        union = Sql::join(selects, " UNION ALL "),
    ));
}
