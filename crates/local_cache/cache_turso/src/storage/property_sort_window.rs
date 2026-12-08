//! Sort-index windows for property sorts (`predicate_index::SortKeyIndex`).
//! A sort key computed per match makes the set-based plan read every match;
//! these read the sort facts that hold the key in order and stop near the
//! page, as `bounded_selection` does for a single sort fact, and fall back to
//! the set-based plan when they cannot prove the page.
//!
//! - A date key walks one packed fact per task. A whole day is held at UTC
//!   midnight and sorts its offset's minutes from there, so the walk reads on
//!   until nothing unread can sort before the page's last row, then orders
//!   what it read by the exact key.
//! - An option key walks each rank's options in rank order (options of one
//!   rank together), skipping a task in all but its lowest-ranked option, and
//!   then the update-time facts for tasks with no ranked option.
//!
//! Every window reads authority and, while local writes are pending, the
//! optimistic facts, exactly as `bounded_selection` does, with the same
//! budgets: `max(64, 2 * rows wanted)` candidates first, growing to
//! `MAX_CANDIDATES` at most.

use super::*;
use predicate_index::{
    ExactValue, IndexQuery, PartitionPredicate, ReferenceHit, SORT_KEY_SECONDARY_BITS, SortKey,
    SortKeyIndex, SortKeyPrimary, SortKeyWalk, pack_sort_key,
};

/// How a property-sorted query was answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortPlan {
    /// A sort-index window proved the page.
    Window,
    /// A sort-index window could not, so the set-based plan answered.
    Fallback(SortFallback),
    /// The key has no sort index (a custom definition): the set-based plan.
    SetBased,
}

/// Why a sort-index window gave way to the set-based plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortFallback {
    /// The query searches documents the index does not cover.
    Scope,
    /// Whole days near the page's end could still sort into it.
    Margin,
    /// The page's last key is tied past the cap.
    Cap,
    /// Too few matches for a page within the cap.
    Sparse,
    /// Tasks without a ranked option are too sparse in update order.
    NullBand,
    /// A document holds the index's unproven fact, so it may lack facts.
    Unproven,
    /// Turso refused a window's SQL.
    Refused,
}

impl SortPlan {
    /// The name hosts report (`soup.cache.sort_plan`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::SetBased => "set-based",
            Self::Fallback(SortFallback::Scope) => "fallback:scope",
            Self::Fallback(SortFallback::Margin) => "fallback:margin",
            Self::Fallback(SortFallback::Cap) => "fallback:cap",
            Self::Fallback(SortFallback::Sparse) => "fallback:sparse",
            Self::Fallback(SortFallback::NullBand) => "fallback:null-band",
            Self::Fallback(SortFallback::Unproven) => "fallback:unproven",
            Self::Fallback(SortFallback::Refused) => "fallback:refused",
        }
    }
}

thread_local! {
    /// The plan of the last property-sorted selection on this thread, until
    /// storage takes it (`TursoStorage::take_sort_plan`).
    static LAST_PLAN: std::cell::Cell<Option<SortPlan>> = const { std::cell::Cell::new(None) };
}

/// Records how a property-sorted selection was answered.
pub(super) fn record(plan: SortPlan) {
    LAST_PLAN.with(|last| last.set(Some(plan)));
}

/// The plan [`record`] last noted on this thread, clearing it.
pub(super) fn take_recorded() -> Option<SortPlan> {
    LAST_PLAN.with(std::cell::Cell::take)
}

const MIN_CANDIDATES: usize = 64;
const CANDIDATES_PER_RESULT: usize = 2;
const MAX_CANDIDATES: usize = 4_096;
const MAX_GROWTH: usize = 8;

fn candidate_budget(wanted: usize) -> usize {
    wanted
        .saturating_mul(CANDIDATES_PER_RESULT)
        .clamp(MIN_CANDIDATES, MAX_CANDIDATES)
}

/// As `bounded_selection::next_budget`: enough at the hit rate seen for the
/// rows wanted and a quarter more, at least double, at most `MAX_GROWTH`
/// times, `None` past the cap.
fn next_budget(budget: usize, hits: usize, wanted: usize) -> Option<usize> {
    if budget >= MAX_CANDIDATES {
        return None;
    }
    if hits > 0 && budget.saturating_mul(wanted) / hits > MAX_CANDIDATES {
        return None;
    }
    let target = budget
        .saturating_mul(wanted.saturating_mul(5))
        .div_ceil(hits.max(1).saturating_mul(4));
    Some(
        target
            .clamp(budget.saturating_mul(2), budget.saturating_mul(MAX_GROWTH))
            .min(MAX_CANDIDATES),
    )
}

/// How a walked fact's value becomes the exact key.
#[derive(Clone)]
enum Exact {
    /// A packed date: plus `shift` for a whole day, a document with the
    /// `day` fact and without the `instant` one, which the key reads first.
    Date {
        instant: Token,
        day: Token,
        shift: i64,
    },
    /// A rank's packed update time: plus the rank's part of the key.
    Offset(i64),
    /// An update time in microseconds, for a document without a key.
    Missing(SortDirection),
}

impl Exact {
    fn value(&self, stored: i64, whole_day: bool) -> i64 {
        match self {
            Self::Date { shift, .. } if whole_day => stored.saturating_add(*shift),
            Self::Date { .. } => stored,
            Self::Offset(offset) => stored.saturating_add(*offset),
            Self::Missing(direction) => pack_sort_key(None, *direction, Some(stored)),
        }
    }

    /// The lowest key a fact read after `stored` in walk order can have.
    fn lower_bound(&self, stored: i64) -> i64 {
        match self {
            Self::Date { shift, .. } => stored.saturating_add((*shift).min(0)),
            other => other.value(stored, false),
        }
    }
}

/// One fact walked in index order.
struct Walk<'a> {
    attribute: Token,
    /// Index order: descending only for update times.
    descending: bool,
    exact: Exact,
    /// Skip documents with any of these values of the attribute.
    exclude: Option<(&'a Token, Vec<&'a ExactValue>)>,
}

#[derive(Clone, Copy)]
struct Position {
    value: i64,
    document: i64,
}

struct Window<'a> {
    walk: &'a Walk<'a>,
    source: conjunction::FactSource,
    read: usize,
    exhausted: bool,
    last: Option<Position>,
    hits: Vec<ReferenceHit>,
}

fn candidate_sql(
    query: &IndexQuery,
    walk: &Walk<'_>,
    source: conjunction::FactSource,
    excluded_optimistic: &[i64],
    after: Option<Position>,
    budget: usize,
    pending: bool,
) -> (Sql, Vec<Value>) {
    let (facts, index, facts_key, documents, exact, exact_key) = match source {
        conjunction::FactSource::Authority => (
            "sort_facts",
            "sort_facts_lookup_idx",
            "sqlite_autoindex_sort_facts_1",
            "index_documents",
            "exact_facts",
            "sqlite_autoindex_exact_facts_1",
        ),
        conjunction::FactSource::Optimistic => (
            "optimistic_sort_facts",
            "optimistic_sort_facts_lookup_idx",
            "sqlite_autoindex_optimistic_sort_facts_1",
            "optimistic_index_documents",
            "optimistic_exact_facts",
            "sqlite_autoindex_optimistic_exact_facts_1",
        ),
    };
    let direction = if walk.descending { "DESC" } else { "ASC" };
    let mut parameters = vec![text(walk.attribute.as_str())];
    let boundary = if let Some(after) = after {
        parameters.extend([
            Value::from_i64(after.value),
            Value::from_i64(after.value),
            Value::from_i64(after.document),
        ]);
        if walk.descending {
            " AND value <= ? AND (value < ? OR document_id < ?)"
        } else {
            " AND value >= ? AND (value > ? OR document_id > ?)"
        }
    } else {
        ""
    };
    parameters.extend([
        Value::from_i64(i64::try_from(budget).unwrap_or(i64::MAX)),
        text(query.profile.token().as_str()),
    ]);
    let shadow = match source {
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
    let partitions = query
        .partitions
        .iter()
        .filter(|partition| !matches!(partition.predicate, PredicateExpr::None))
        .map(|partition| {
            parameters.push(text(partition.partition.as_str()));
            let predicate =
                conjunction::joined_condition(&partition.predicate, &mut parameters, &mut joins);
            crate::sql!("(d.partition = ? AND ({predicate}))", predicate)
        })
        .collect::<Vec<_>>();
    let partitions = Sql::join(&partitions, " OR ");
    let exclude = match &walk.exclude {
        Some((attribute, values)) if !values.is_empty() => {
            parameters.push(text(attribute.as_str()));
            parameters.extend(
                values
                    .iter()
                    .map(|value| Value::from_blob(value.as_bytes().to_vec())),
            );
            crate::sql!(
                " AND NOT EXISTS (SELECT 1 FROM {exact} AS e INDEXED BY {exact_key} WHERE e.document_id = d.id AND e.attribute = ? AND e.value IN ({placeholders}))",
                exact,
                exact_key,
                placeholders = Sql::placeholders(values.len())
            )
        }
        _ => Sql::new(),
    };
    let day = match &walk.exact {
        Exact::Date { instant, day, .. } => {
            parameters.push(text(day.as_str()));
            parameters.push(text(instant.as_str()));
            crate::sql!(
                "EXISTS (SELECT 1 FROM {facts} AS w INDEXED BY {facts_key} WHERE w.document_id = s.document_id AND w.attribute = ?) AND NOT EXISTS (SELECT 1 FROM {facts} AS w INDEXED BY {facts_key} WHERE w.document_id = s.document_id AND w.attribute = ?)",
                facts,
                facts_key
            )
        }
        _ => crate::sql!("0"),
    };
    let (joins, join_parameters) = joins.finish();
    parameters.extend(join_parameters);
    let sql = crate::sql!(
        "WITH candidates AS MATERIALIZED (SELECT document_id, value FROM {facts} INDEXED BY {index} WHERE attribute = ?{boundary} ORDER BY value {direction}, document_id {direction} LIMIT ?) SELECT d.record_key, s.value, s.document_id, CASE WHEN d.profile = ? AND d.state = 0{shadow} AND ({partitions}){exclude} THEN 1 ELSE 0 END, {day} FROM candidates AS s CROSS JOIN {documents} AS d ON d.id = s.document_id{joins}",
        facts,
        index,
        boundary,
        direction,
        shadow,
        partitions,
        exclude,
        day,
        documents,
        joins
    );
    (sql, parameters)
}

impl<'a> Window<'a> {
    fn new(walk: &'a Walk<'a>, source: conjunction::FactSource) -> Self {
        Self {
            walk,
            source,
            read: 0,
            exhausted: false,
            last: None,
            hits: Vec::new(),
        }
    }

    /// Reads the next `count` candidates; false, reading nothing, when Turso
    /// refuses the SQL.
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
            self.walk,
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
            if row.len() != 5 {
                return Err(invariant());
            }
            let position = Position {
                value: required_i64(&row, 1)?,
                document: required_i64(&row, 2)?,
            };
            let later = self.last.is_none_or(|last| {
                let order = (position.value, position.document).cmp(&(last.value, last.document));
                if self.walk.descending {
                    order.is_lt()
                } else {
                    order.is_gt()
                }
            });
            if later {
                self.last = Some(position);
            }
            if required_i64(&row, 3)? == 1 {
                self.hits.push(ReferenceHit {
                    record_key: PredicateRecordKey::new(required_text(&row, 0)?)
                        .map_err(|_| invariant())?,
                    sort_value: self
                        .walk
                        .exact
                        .value(position.value, required_i64(&row, 4)? == 1),
                });
            }
        }
        Ok(true)
    }

    /// Nothing unread can sort at or before `cutoff`.
    fn proves(&self, cutoff: Option<i64>) -> bool {
        self.exhausted
            || cutoff
                .zip(self.last)
                .is_some_and(|(cutoff, last)| self.walk.exact.lower_bound(last.value) > cutoff)
    }

    /// Would prove `cutoff` if whole days stayed where they are held.
    fn proves_unshifted(&self, cutoff: i64) -> bool {
        self.exhausted
            || self.last.is_some_and(|last| {
                let unshifted = match &self.walk.exact {
                    Exact::Date { .. } => last.value,
                    other => other.lower_bound(last.value),
                };
                unshifted > cutoff
            })
    }
}

/// The rows a group of walks gives.
enum Group {
    /// The first `wanted` rows, proved.
    Page(Vec<ReferenceHit>),
    /// Every row there is, fewer than wanted.
    All(Vec<ReferenceHit>),
    /// Not provable within the cap.
    Undecided(SortFallback),
}

fn order(query: &IndexQuery, hits: &mut [ReferenceHit]) {
    hits.sort_by(|left, right| {
        left.sort_value
            .cmp(&right.sort_value)
            .then_with(|| match query.tie_break_direction {
                SortDirection::Asc => left.record_key.cmp(&right.record_key),
                SortDirection::Desc => right.record_key.cmp(&left.record_key),
            })
    });
}

/// Reads `walks` together until their first `wanted` rows are proved.
fn read_group(
    connection: &Db,
    query: &IndexQuery,
    walks: &[Walk<'_>],
    wanted: usize,
    excluded_optimistic: &[i64],
    pending: bool,
    sparse: SortFallback,
) -> Result<Group, TursoStorageError> {
    let mut windows = Vec::new();
    for walk in walks {
        windows.push(Window::new(walk, conjunction::FactSource::Authority));
        if pending {
            windows.push(Window::new(walk, conjunction::FactSource::Optimistic));
        }
    }
    let mut budget = candidate_budget(wanted);
    for window in &mut windows {
        if !window.extend(connection, query, excluded_optimistic, budget, pending)? {
            return Ok(Group::Undecided(SortFallback::Refused));
        }
    }
    loop {
        let mut hits = windows
            .iter()
            .flat_map(|window| window.hits.iter().cloned())
            .collect::<Vec<_>>();
        order(query, &mut hits);
        // Options of one rank: a task with two of them is read twice.
        hits.dedup_by(|right, left| right.record_key == left.record_key);
        let cutoff = hits.get(wanted - 1).map(|hit| hit.sort_value);
        if windows.iter().all(|window| window.proves(cutoff)) {
            return Ok(if cutoff.is_some() {
                hits.truncate(wanted);
                Group::Page(hits)
            } else {
                Group::All(hits)
            });
        }
        let next = if cutoff.is_some() {
            (budget < MAX_CANDIDATES).then(|| budget.saturating_mul(2).min(MAX_CANDIDATES))
        } else {
            next_budget(budget, hits.len(), wanted)
        };
        let Some(next) = next else {
            return Ok(Group::Undecided(match cutoff {
                None => sparse,
                Some(cutoff) if windows.iter().all(|window| window.proves_unshifted(cutoff)) => {
                    SortFallback::Margin
                }
                Some(_) => SortFallback::Cap,
            }));
        };
        budget = next;
        for window in &mut windows {
            if !window.proves(cutoff) {
                let count = budget.saturating_sub(window.read);
                if !window.extend(connection, query, excluded_optimistic, count, pending)? {
                    return Ok(Group::Undecided(SortFallback::Refused));
                }
            }
        }
    }
}

/// Whether `expr` holds only for documents with this exact fact.
fn requires(expr: &PredicateExpr, attribute: &Token, value: &ExactValue) -> bool {
    match expr {
        PredicateExpr::Exact {
            attribute: held,
            value: held_value,
        } => held == attribute && held_value == value,
        PredicateExpr::And(left, right) => {
            requires(left, attribute, value) || requires(right, attribute, value)
        }
        _ => false,
    }
}

/// The query split at the index's scope: its own partition alone, which must
/// be searched and require the index's fact, and the other partitions it
/// searches, if any, which hold no index facts. `None` when the scope
/// partition is not searched or may match documents without the facts.
fn split_scope(
    query: &IndexQuery,
    index: &SortKeyIndex,
) -> Option<(IndexQuery, Option<IndexQuery>)> {
    let searched =
        |partition: &PartitionPredicate| !matches!(partition.predicate, PredicateExpr::None);
    let scope = query
        .partitions
        .iter()
        .find(|partition| partition.partition == index.scope.partition && searched(partition))?;
    if !requires(
        &scope.predicate,
        &index.scope.required.0,
        &index.scope.required.1,
    ) {
        return None;
    }
    let only = |keep: &dyn Fn(&PartitionPredicate) -> bool| {
        let mut part = query.clone();
        for partition in &mut part.partitions {
            if !keep(partition) {
                partition.predicate = PredicateExpr::None;
            }
        }
        part
    };
    let scoped = only(&|partition| partition.partition == index.scope.partition);
    let others = only(&|partition| partition.partition != index.scope.partition);
    let others = others.partitions.iter().any(searched).then_some(others);
    Some((scoped, others))
}

/// Whether any document, authority or shadow, holds the index's unproven
/// fact: one lookup-index probe per table.
pub(super) fn holds_unproven(
    connection: &Db,
    (attribute, value): (&Token, &ExactValue),
) -> Result<bool, TursoStorageError> {
    let rows = driver::query(
        connection,
        "SELECT EXISTS (SELECT 1 FROM exact_facts INDEXED BY exact_facts_lookup_idx WHERE attribute = ?1 AND value = ?2) OR EXISTS (SELECT 1 FROM optimistic_exact_facts INDEXED BY optimistic_exact_facts_lookup_idx WHERE attribute = ?1 AND value = ?2)",
        vec![
            text(attribute.as_str()),
            Value::from_blob(value.as_bytes().to_vec()),
        ],
    )?;
    match rows.as_slice() {
        [row] => Ok(required_i64(row, 0)? != 0),
        _ => Err(invariant()),
    }
}

/// A page of a query whose sort key has a sort index, or why the set-based
/// plan must answer it. The index's partition is walked; any other partition
/// the query searches (in Soup, the other entity kinds, which a task list
/// confines to no rows) holds no index facts, so its page reads the key per
/// match, and the two pages merge.
pub(super) fn try_select(
    connection: &Db,
    query: &ValidatedIndexQuery,
    excluded_optimistic: &[i64],
) -> Result<Result<Vec<ReferenceHit>, SortFallback>, TursoStorageError> {
    let full = query.as_query();
    let Some(SortKey {
        index: Some(index), ..
    }) = &full.sort_key
    else {
        return Err(invariant());
    };
    let Some((scoped, others)) = split_scope(full, index) else {
        return Ok(Err(SortFallback::Scope));
    };
    if holds_unproven(connection, (&index.unproven.0, &index.unproven.1))? {
        return Ok(Err(SortFallback::Unproven));
    }
    let mut hits = match walk(connection, &scoped, index, excluded_optimistic)? {
        Ok(hits) => hits,
        Err(reason) => return Ok(Err(reason)),
    };
    let Some(others) = others else {
        return Ok(Ok(hits));
    };
    let others = ValidatedIndexQuery::new(others).map_err(|_| invariant())?;
    let (sql, parameters) = compile_predicate_selection(&others, excluded_optimistic, true);
    for row in driver::query(connection, &sql, parameters)? {
        if row.len() != 2 {
            return Err(invariant());
        }
        hits.push(ReferenceHit {
            record_key: PredicateRecordKey::new(required_text(&row, 0)?)
                .map_err(|_| invariant())?,
            sort_value: required_i64(&row, 1)?,
        });
    }
    order(full, &mut hits);
    hits.truncate(usize::from(full.limit));
    Ok(Ok(hits))
}

/// [`try_select`]'s walk of the index's own partition.
fn walk(
    connection: &Db,
    query: &IndexQuery,
    index: &SortKeyIndex,
    excluded_optimistic: &[i64],
) -> Result<Result<Vec<ReferenceHit>, SortFallback>, TursoStorageError> {
    let Some(SortKey {
        primary,
        direction,
        secondary,
        ..
    }) = &query.sort_key
    else {
        return Err(invariant());
    };
    let limit = usize::from(query.limit);
    let pending = bounded_selection::has_optimistic_documents(connection)?;
    match (primary, &index.walk) {
        (
            SortKeyPrimary::Date {
                instant,
                whole_day,
                whole_day_offset_minutes,
            },
            SortKeyWalk::Date { attribute },
        ) => {
            let offset = i64::from(*whole_day_offset_minutes) << SORT_KEY_SECONDARY_BITS;
            let walk = Walk {
                attribute: attribute.clone(),
                descending: false,
                exact: Exact::Date {
                    instant: instant.clone(),
                    day: whole_day.clone(),
                    // A whole day sorts at midnight `offset` east of UTC.
                    shift: match direction {
                        SortDirection::Asc => -offset,
                        SortDirection::Desc => offset,
                    },
                },
                exclude: None,
            };
            Ok(
                match read_group(
                    connection,
                    query,
                    std::slice::from_ref(&walk),
                    limit,
                    excluded_optimistic,
                    pending,
                    SortFallback::Sparse,
                )? {
                    Group::Page(hits) | Group::All(hits) => Ok(hits),
                    Group::Undecided(reason) => Err(reason),
                },
            )
        }
        (SortKeyPrimary::Rank { attribute, ranks }, SortKeyWalk::Options { options }) => {
            let mut ranked = ranks.iter().collect::<Vec<_>>();
            ranked.sort_by_key(|rank| rank.rank);
            if *direction == SortDirection::Desc {
                ranked.reverse();
            }
            let fact = |value: &ExactValue| {
                options
                    .iter()
                    .find(|option| &option.value == value)
                    .map(|option| option.attribute.clone())
            };
            let mut page = Vec::new();
            let mut start = 0;
            while start < ranked.len() && page.len() < limit {
                let rank = ranked[start].rank;
                let end = ranked[start..]
                    .iter()
                    .position(|other| other.rank != rank)
                    .map_or(ranked.len(), |length| start + length);
                // A task belongs to its lowest-ranked option.
                let lower = ranks
                    .iter()
                    .filter(|other| other.rank < rank)
                    .map(|other| &other.value)
                    .collect::<Vec<_>>();
                let offset = pack_sort_key(Some(rank), *direction, Some(0))
                    - pack_sort_key(Some(0), SortDirection::Asc, Some(0));
                let walks = ranked[start..end]
                    .iter()
                    .map(|option| {
                        Ok(Walk {
                            attribute: fact(&option.value).ok_or_else(invariant)?,
                            descending: false,
                            exact: Exact::Offset(offset),
                            exclude: Some((attribute, lower.clone())),
                        })
                    })
                    .collect::<Result<Vec<_>, TursoStorageError>>()?;
                match read_group(
                    connection,
                    query,
                    &walks,
                    limit - page.len(),
                    excluded_optimistic,
                    pending,
                    SortFallback::Sparse,
                )? {
                    Group::Page(hits) | Group::All(hits) => page.extend(hits),
                    Group::Undecided(reason) => return Ok(Err(reason)),
                }
                start = end;
            }
            if page.len() < limit {
                // Tasks without a ranked option, latest update first.
                let walk = Walk {
                    attribute: secondary.clone(),
                    descending: true,
                    exact: Exact::Missing(*direction),
                    exclude: Some((attribute, ranks.iter().map(|rank| &rank.value).collect())),
                };
                match read_group(
                    connection,
                    query,
                    std::slice::from_ref(&walk),
                    limit - page.len(),
                    excluded_optimistic,
                    pending,
                    SortFallback::NullBand,
                )? {
                    Group::Page(hits) | Group::All(hits) => page.extend(hits),
                    Group::Undecided(reason) => return Ok(Err(reason)),
                }
            }
            Ok(Ok(page))
        }
        _ => Err(invariant()),
    }
}
