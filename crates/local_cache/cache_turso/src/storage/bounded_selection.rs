//! Speculative sort-index windows for partition filters. Every partition of a
//! profile shares the sort index, so one window tests each candidate against
//! the predicate of its own partition. A window that
//! cannot prove a full page reads on from its last candidate, never returning
//! the ones before again, by an amount sized from the hit rate it saw, up to
//! `MAX_CANDIDATES` per fact source. Filters sparser than that fall back to the
//! set-based SQL plan. Optimistic facts hold only pending local writes, so
//! their window runs out long before the cap; when the snapshot holds none,
//! neither that window nor the per-candidate shadow probe runs. Both plans run
//! inside the caller's read transaction over the same snapshot. Inside a tie a
//! continuation seeks to the tie's value and steps over the index entries of
//! the tied candidates already read, at a fraction of a returned candidate's
//! cost each.

use super::*;
use crate::sql::Ordinals;
use predicate_index::{IndexQuery, PartitionPredicate, ReferenceHit};

const MIN_CANDIDATES: usize = 64;
const CANDIDATES_PER_RESULT: usize = 2;
/// The widest window tried before the set-based plan. At a few microseconds per
/// candidate this stays well under what the set-based plan costs on a large
/// cache, and it keeps a sparse filter from walking the whole sort index.
const MAX_CANDIDATES: usize = 4_096;
/// The most a window's total grows in one step, so one unlucky estimate cannot
/// jump straight to the cap.
const MAX_GROWTH: usize = 8;

pub(super) fn select(
    connection: &Db,
    query: &ValidatedIndexQuery,
    excluded_optimistic: &[i64],
    include_sort: bool,
) -> Result<driver::Rows, TursoStorageError> {
    let compile = || {
        if include_sort {
            compile_predicate_selection(query, excluded_optimistic, true)
        } else {
            compile_predicate_sql(query)
        }
    };
    // A computed order reads its sort index when it has one and the window
    // proves the page; otherwise only the set-based plan reads it.
    if let Some(sort_key) = &query.as_query().sort_key {
        let plan = match &sort_key.index {
            None => property_sort_window::SortPlan::SetBased,
            Some(_) => {
                match property_sort_window::try_select(connection, query, excluded_optimistic)? {
                    Ok(hits) => {
                        property_sort_window::record(property_sort_window::SortPlan::Window);
                        return Ok(rows(hits, include_sort));
                    }
                    Err(reason) => property_sort_window::SortPlan::Fallback(reason),
                }
            }
        };
        property_sort_window::record(plan);
        let (sql, parameters) = compile();
        return driver::query(connection, &sql, parameters);
    }
    if listed_within_window(connection, query.as_query())? {
        let (sql, parameters) = compile();
        // Turso can refuse the set-based SQL (a residual it flattens past the
        // parser's depth) where the window's prepares: then take the window.
        if let Some(mut statement) = driver::prepare_unless_refused(connection, &sql)? {
            return driver::query_prepared(&mut statement, parameters);
        }
    }
    if let Some(hits) = try_select(connection, query, excluded_optimistic)? {
        return Ok(rows(hits, include_sort));
    }
    let (sql, parameters) = compile();
    driver::query(connection, &sql, parameters)
}

/// A window's hits as the set-based SQL returns its rows.
fn rows(hits: Vec<ReferenceHit>, include_sort: bool) -> driver::Rows {
    hits.into_iter()
        .map(|hit| {
            let mut row = vec![text(hit.record_key.as_str())];
            if include_sort {
                row.push(Value::from_i64(hit.sort_value));
            }
            row
        })
        .collect()
}

/// Whether every partition the query searches starts from a list of exact
/// values (an id list) whose facts number no more than the first window's
/// candidates. The set-based plan then reads those facts through the lookup
/// index, never more rows than the first window would, while a window walks
/// the sort index and tests each candidate against the whole list, which past
/// a few dozen values costs far more than the facts themselves: 500 channel
/// ids took 40 to 200 ms in windows and 5 ms set-based. Both plans answer the
/// same rows in the same order, so this only chooses the cheaper one.
pub(super) fn listed_within_window(
    connection: &Db,
    query: &IndexQuery,
) -> Result<bool, TursoStorageError> {
    let mut lists = Vec::new();
    for partition in searched_partitions(query) {
        let seed =
            conjunction::split(&partition.predicate).map_or(&partition.predicate, |(seed, _)| seed);
        let mut list = match seed {
            PredicateExpr::Exact { attribute, value } => (attribute, vec![value]),
            PredicateExpr::Or(_, _) => match alternatives::exact_alternatives(seed) {
                Some(list) => list,
                None => return Ok(false),
            },
            _ => return Ok(false),
        };
        // A repeated value would count its facts twice.
        list.1
            .sort_by(|left, right| left.as_bytes().cmp(right.as_bytes()));
        list.1
            .dedup_by(|left, right| left.as_bytes() == right.as_bytes());
        lists.push(list);
    }
    // A single value per partition is what the window tests cheaply.
    if !lists.iter().any(|(_, values)| values.len() > 1) {
        return Ok(false);
    }
    let budget = candidate_budget(query);
    // Driven from the values: one lookup-index seek each. `value IN (...)`
    // would scan every fact of the attribute and test it against the list.
    let mut parameters = Vec::new();
    let mut wanted = Vec::new();
    let mut ordinals = Ordinals::new();
    let names: Vec<_> = lists.iter().map(|_| ordinals.take()).collect();
    for ((_, values), name) in lists.iter().zip(&names) {
        parameters.extend(
            values
                .iter()
                .map(|value| Value::from_blob(value.as_bytes().to_vec())),
        );
        wanted.push(crate::sql!(
            "{name}(value) AS (VALUES {rows})",
            name = Sql::numbered("w", *name),
            rows = Sql::repeat("(?)", values.len(), ", ")
        ));
    }
    let mut branches = Vec::new();
    for ((attribute, _), name) in lists.iter().zip(&names) {
        parameters.push(text(attribute.as_str()));
        branches.push(crate::sql!(
            "SELECT 1 FROM {name} AS w CROSS JOIN exact_facts AS f INDEXED BY exact_facts_lookup_idx ON f.attribute = ? AND f.value = w.value",
            name = Sql::numbered("w", *name)
        ));
    }
    parameters.push(Value::from_i64(
        i64::try_from(budget.saturating_add(1)).unwrap_or(i64::MAX),
    ));
    let rows = driver::query(
        connection,
        &crate::sql!(
            "WITH {wanted} SELECT count(*) FROM ({branches} LIMIT ?)",
            wanted = Sql::join(&wanted, ", "),
            branches = Sql::join(&branches, " UNION ALL ")
        ),
        parameters,
    )?;
    match rows.as_slice() {
        [row] => Ok(usize::try_from(required_i64(row, 0)?).is_ok_and(|facts| facts <= budget)),
        _ => Err(invariant()),
    }
}

fn candidate_budget(query: &IndexQuery) -> usize {
    (usize::from(query.limit) * CANDIDATES_PER_RESULT).clamp(MIN_CANDIDATES, MAX_CANDIDATES)
}

/// The next window after `budget` candidates found `hits` matches short of a
/// page: enough, at the hit rate seen so far, for the page and a quarter more,
/// growing at least twofold and at most `MAX_GROWTH`-fold. `None` when even
/// the cap cannot hold a page at that rate, so the set-based plan runs now
/// instead of after another wasted window.
fn next_budget(budget: usize, hits: usize, limit: usize) -> Option<usize> {
    if budget >= MAX_CANDIDATES {
        return None;
    }
    if hits > 0 && budget.saturating_mul(limit) / hits > MAX_CANDIDATES {
        return None;
    }
    let wanted = budget
        .saturating_mul(limit.saturating_mul(5))
        .div_ceil(hits.max(1).saturating_mul(4));
    Some(
        wanted
            .clamp(budget.saturating_mul(2), budget.saturating_mul(MAX_GROWTH))
            .min(MAX_CANDIDATES),
    )
}

/// Only a positive conjunct constrains the candidate window. Keep the inclusive
/// timestamp boundary; the full predicate still handles record-key ties exactly.
fn cursor_bound(expr: &PredicateExpr, query: &IndexQuery) -> Option<i64> {
    match expr {
        PredicateExpr::After {
            attribute,
            value,
            direction,
            ..
        } if attribute == &query.sort_attribute && direction == &query.sort_direction => {
            Some(*value)
        }
        PredicateExpr::And(left, right) => {
            match (cursor_bound(left, query), cursor_bound(right, query)) {
                (Some(left), Some(right)) => Some(match query.sort_direction {
                    SortDirection::Asc => left.max(right),
                    SortDirection::Desc => left.min(right),
                }),
                (left, right) => left.or(right),
            }
        }
        _ => None,
    }
}

/// The partitions a query can match: one whose predicate matches nothing
/// adds no candidates.
fn searched_partitions(query: &IndexQuery) -> impl Iterator<Item = &PartitionPredicate> {
    query
        .partitions
        .iter()
        .filter(|partition| !matches!(partition.predicate, PredicateExpr::None))
}

/// The cursor bound every searched partition shares: the loosest of theirs,
/// or none when any partition has none. Each candidate still meets its own
/// partition's full predicate.
fn window_bound(query: &IndexQuery) -> Option<i64> {
    let mut bound: Option<i64> = None;
    for partition in searched_partitions(query) {
        let value = cursor_bound(&partition.predicate, query)?;
        bound = Some(bound.map_or(value, |bound| match query.sort_direction {
            SortDirection::Asc => bound.min(value),
            SortDirection::Desc => bound.max(value),
        }));
    }
    bound
}

/// `terms` joined by `OR` as a balanced tree, so the SQL nests by the
/// logarithm of the partition count instead of the count.
fn balanced_or(terms: &[Sql]) -> Sql {
    match terms {
        [] => crate::sql!("0"),
        [term] => term.clone(),
        _ => {
            let (left, right) = terms.split_at(terms.len() / 2);
            crate::sql!(
                "({left} OR {right})",
                left = balanced_or(left),
                right = balanced_or(right)
            )
        }
    }
}

/// A window's last candidate in index order: its sort value and document id.
#[derive(Clone, Copy)]
struct Position {
    value: i64,
    document: i64,
}

/// `budget` candidates in index order, starting after `after` when a previous
/// window of the same source already read up to it. `pending` says whether the
/// snapshot holds any optimistic document; without one no authority candidate
/// can be shadowed, so the per-candidate shadow probe is left out.
fn candidate_sql(
    query: &IndexQuery,
    source: conjunction::FactSource,
    excluded_optimistic: &[i64],
    after: Option<Position>,
    budget: usize,
    pending: bool,
) -> (Sql, Vec<Value>) {
    let (facts, index, documents) = match source {
        conjunction::FactSource::Authority => {
            ("sort_facts", "sort_facts_lookup_idx", "index_documents")
        }
        conjunction::FactSource::Optimistic => (
            "optimistic_sort_facts",
            "optimistic_sort_facts_lookup_idx",
            "optimistic_index_documents",
        ),
    };
    let direction = match query.sort_direction {
        SortDirection::Asc => "ASC",
        SortDirection::Desc => "DESC",
    };
    let mut parameters = vec![text(query.sort_attribute.as_str())];
    // A continuation lies inside the cursor's range already, so its position
    // replaces the cursor bound: the value range keeps the index seek, and the
    // document id skips the part of the tie the previous window read.
    let boundary = if let Some(after) = after {
        parameters.extend([
            Value::from_i64(after.value),
            Value::from_i64(after.value),
            Value::from_i64(after.document),
        ]);
        match query.sort_direction {
            SortDirection::Asc => " AND value >= ? AND (value > ? OR document_id > ?)",
            SortDirection::Desc => " AND value <= ? AND (value < ? OR document_id < ?)",
        }
    } else if let Some(value) = window_bound(query) {
        parameters.push(Value::from_i64(value));
        match query.sort_direction {
            SortDirection::Asc => " AND value >= ?",
            SortDirection::Desc => " AND value <= ?",
        }
    } else {
        ""
    };
    parameters.extend([
        Value::from_i64(i64::try_from(budget).unwrap_or(i64::MAX)),
        text(query.profile.token().as_str()),
    ]);
    let shadow = match source {
        // Any shadow suppresses authority, even a deleted, uncertain, or moved one.
        conjunction::FactSource::Authority if !pending => Sql::new(),
        conjunction::FactSource::Authority => crate::sql!(
            " AND NOT EXISTS (SELECT 1 FROM optimistic_index_documents AS o WHERE o.record_key = d.record_key)"
        ),
        conjunction::FactSource::Optimistic if !excluded_optimistic.is_empty() => {
            parameters.extend(excluded_optimistic.iter().copied().map(Value::from_i64));
            crate::sql!(
                " AND d.id NOT IN ({placeholders})",
                placeholders = Sql::placeholders(excluded_optimistic.len())
            )
        }
        conjunction::FactSource::Optimistic => Sql::new(),
    };
    let mut joins = conjunction::ExactJoins::new(source);
    let partitions = searched_partitions(query)
        .map(|partition| {
            parameters.push(text(partition.partition.as_str()));
            let predicate =
                conjunction::joined_condition(&partition.predicate, &mut parameters, &mut joins);
            crate::sql!("(d.partition = ? AND ({predicate}))", predicate)
        })
        .collect::<Vec<_>>();
    let partitions = balanced_or(&partitions);
    let (joins, join_parameters) = joins.finish();
    parameters.extend(join_parameters);
    // Bound BEFORE scope/predicate probes. A sparse query cannot turn this
    // speculation into a full-index walk. Ordering document_id with value lets
    // Turso walk the existing index without sorting the corpus. Record-key
    // ordering is resolved only after proving the entire cutoff tie is present.
    let sql = crate::sql!(
        "WITH candidates AS MATERIALIZED (SELECT document_id, value FROM {facts} INDEXED BY {index} WHERE attribute = ?{boundary} ORDER BY value {direction}, document_id {direction} LIMIT ?) SELECT d.record_key, s.value, s.document_id, CASE WHEN d.profile = ? AND d.state = 0{shadow} AND ({partitions}) THEN 1 ELSE 0 END FROM candidates AS s CROSS JOIN {documents} AS d ON d.id = s.document_id{joins}",
        facts,
        index,
        boundary,
        direction,
        shadow,
        partitions,
        documents,
        joins
    );
    (sql, parameters)
}

/// One fact source's candidates read so far, in index order.
struct Window {
    source: conjunction::FactSource,
    /// Candidates read, across every continuation.
    read: usize,
    /// The last read returned fewer rows than it asked for: no more candidates.
    exhausted: bool,
    last: Option<Position>,
    hits: Vec<ReferenceHit>,
}

impl Window {
    fn new(source: conjunction::FactSource) -> Self {
        Self {
            source,
            read: 0,
            exhausted: false,
            last: None,
            hits: Vec::new(),
        }
    }

    /// Reads the next `count` candidates after the last one read. Returns
    /// false, reading nothing, when Turso refuses the SQL: it joins every
    /// partition's predicate into one expression, which can nest deeper than
    /// Turso parses.
    fn extend(
        &mut self,
        connection: &Db,
        query: &IndexQuery,
        excluded_optimistic: &[i64],
        count: usize,
        pending: bool,
    ) -> Result<bool, TursoStorageError> {
        let (sql, parameters) = candidate_sql(
            query,
            self.source,
            excluded_optimistic,
            self.last,
            count,
            pending,
        );
        let Some(mut statement) = driver::prepare_unless_refused(connection, &sql)? else {
            return Ok(false);
        };
        let rows = driver::query_prepared(&mut statement, parameters)?;
        self.read += rows.len();
        self.exhausted = rows.len() < count;
        for row in rows {
            if row.len() != 4 {
                return Err(invariant());
            }
            let position = Position {
                value: required_i64(&row, 1)?,
                document: required_i64(&row, 2)?,
            };
            let later = self.last.is_none_or(|last| {
                let order = (position.value, position.document).cmp(&(last.value, last.document));
                match query.sort_direction {
                    SortDirection::Asc => order.is_gt(),
                    SortDirection::Desc => order.is_lt(),
                }
            });
            if later {
                self.last = Some(position);
            }
            if required_i64(&row, 3)? == 1 {
                self.hits.push(ReferenceHit {
                    record_key: PredicateRecordKey::new(required_text(&row, 0)?)
                        .map_err(|_| invariant())?,
                    sort_value: position.value,
                });
            }
        }
        Ok(true)
    }

    /// Every candidate up to `cutoff` is read: the window ran out, or its last
    /// candidate lies strictly past the cutoff, so the cutoff's whole tie is in.
    fn proves(&self, cutoff: Option<i64>, direction: &SortDirection) -> bool {
        self.exhausted
            || cutoff
                .zip(self.last)
                .is_some_and(|(cutoff, last)| match direction {
                    SortDirection::Asc => last.value > cutoff,
                    SortDirection::Desc => last.value < cutoff,
                })
    }
}

/// Whether the snapshot holds any optimistic document, of any profile.
pub(super) fn has_optimistic_documents(connection: &Db) -> Result<bool, TursoStorageError> {
    let rows = driver::query(
        connection,
        "SELECT EXISTS (SELECT 1 FROM optimistic_index_documents)",
        Vec::new(),
    )?;
    match rows.as_slice() {
        [row] => Ok(required_i64(row, 0)? != 0),
        _ => Err(invariant()),
    }
}

/// Reads both fact sources' windows, continuing any that cannot yet prove the
/// page past the candidates it already read, until every window is exhausted
/// or reaches past the page's cutoff.
pub(super) fn try_select(
    connection: &Db,
    query: &ValidatedIndexQuery,
    excluded_optimistic: &[i64],
) -> Result<Option<Vec<ReferenceHit>>, TursoStorageError> {
    let query = query.as_query();
    if searched_partitions(query).next().is_none() {
        return Ok(None);
    }
    let limit = usize::from(query.limit);
    let mut budget = candidate_budget(query);
    // Optimistic documents exist only while local writes are pending. With
    // none in this snapshot, nothing shadows authority and the optimistic
    // window would read nothing, so only the authority window runs.
    let pending = has_optimistic_documents(connection)?;
    let mut windows = vec![Window::new(conjunction::FactSource::Authority)];
    if pending {
        windows.push(Window::new(conjunction::FactSource::Optimistic));
    }
    // SQL Turso refuses takes the set-based plan, which compiles each
    // partition on its own.
    for window in &mut windows {
        if !window.extend(connection, query, excluded_optimistic, budget, pending)? {
            return Ok(None);
        }
    }
    loop {
        let mut hits = windows
            .iter()
            .flat_map(|window| window.hits.iter())
            .collect::<Vec<_>>();
        hits.sort_by(|left, right| {
            let value = match query.sort_direction {
                SortDirection::Asc => left.sort_value.cmp(&right.sort_value),
                SortDirection::Desc => right.sort_value.cmp(&left.sort_value),
            };
            value.then_with(|| match query.tie_break_direction {
                SortDirection::Asc => left.record_key.cmp(&right.record_key),
                SortDirection::Desc => right.record_key.cmp(&left.record_key),
            })
        });
        let cutoff = hits.get(limit - 1).map(|hit| hit.sort_value);
        if windows
            .iter()
            .all(|window| window.proves(cutoff, &query.sort_direction))
        {
            return Ok(Some(hits.into_iter().take(limit).cloned().collect()));
        }
        // A window short of a full page sizes the next one by its hit rate; one
        // that holds a page but ends inside the cutoff's tie only doubles, since
        // its hit rate says nothing about how wide the tie is.
        let next = if cutoff.is_some() {
            (budget < MAX_CANDIDATES).then(|| budget.saturating_mul(2).min(MAX_CANDIDATES))
        } else {
            next_budget(budget, hits.len(), limit)
        };
        let Some(next) = next else {
            return Ok(None);
        };
        budget = next;
        for window in &mut windows {
            if !window.proves(cutoff, &query.sort_direction) {
                let count = budget.saturating_sub(window.read);
                if !window.extend(connection, query, excluded_optimistic, count, pending)? {
                    return Ok(None);
                }
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod test;
