//! Property date sort facts (`item_filter_index::properties::date_sort_fact`)
//! and the markers that say they are current. The Soup property projection
//! (`soup_filter_cache_adapter`'s properties module) writes them with each
//! document; a cache written before they existed gets them here, from the
//! property records it already holds, so date sorts can read it locally.
//!
//! As with the Mail attachment facts, the host writes them between requests,
//! one bounded batch per transaction ([`step`]), the storage reports their
//! attributes as backfilling until the last batch, and `derived_sorts`
//! records where the batches stand. A build without the facts drops the
//! entry, and the next open of this build starts over.
//!
//! A batch gives each complete authoritative Soup document the date facts
//! of the property records its row facts (`property-row:{definition}`) name,
//! in place of any it held, and the markers. A document a record of which
//! the cache does not hold, or holds in a shape the projection would refuse,
//! keeps what it has: without its markers, date sorts read the server for
//! it (`date_sort_fence`). So do shadows, whose next composition gives them
//! facts: the batches never rewrite optimistic state.
//!
//! The same batches then give each complete task of the batch the sort index
//! facts (`item_filter_index::properties::derive_sort_index`) its stored facts
//! now give, so the index is written once its dates are current. Its sorts
//! read the server until the last batch.

use super::*;
use crate::sql::Sql;
use cache_core::identity;
use cache_core::value::{CacheValue, Record};
use derived_sorts::{AUTHORITATIVE, Tables};
use item_filter_index::properties::{
    date_facts_marker, date_sort_fact, derive_sort_index, document_date_facts_marker,
    is_sort_index_attribute,
};
use item_filter_index::vocabulary;
use predicate_index::{ExactFact, IntegerFact};
use uuid::Uuid;

/// Documents read per batch.
pub(super) const BATCH_SIZE: usize = 64;
/// Property records decoded at a time.
const RECORD_BATCH_SIZE: usize = 512;
/// Facts written per statement.
const INSERT_BATCH_SIZE: usize = 128;
/// Every property row fact sorts between these.
const ROW_FACTS: (&str, &str) = ("property-row:", "property-row;");
/// Every property date sort fact sorts between these.
const DATE_FACTS: (&str, &str) = ("property-date-", "property-date.");

/// The partitions of the Soup profile whose documents hold property facts.
fn partitions() -> [Token; 5] {
    [
        vocabulary::document_partition(),
        vocabulary::project_partition(),
        vocabulary::chat_partition(),
        vocabulary::database_row_partition(),
        vocabulary::channel_partition(),
    ]
}

/// The batch the backfill writes next: complete authoritative documents of
/// `partitions()[partition]` with ids after `after`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Position {
    partition: usize,
    after: i64,
}

impl Position {
    /// The first batch.
    pub(super) const START: Self = Self {
        partition: 0,
        after: 0,
    };

    /// The partition's index and the id, dot-separated; empty at the start,
    /// which is never recorded.
    pub(super) fn encode(self) -> String {
        if self == Self::START {
            return String::new();
        }
        format!("{}.{}", self.partition, self.after)
    }

    /// The position [`Self::encode`] wrote, or `None` for anything else.
    pub(super) fn decode(encoded: &str) -> Option<Self> {
        let (partition, after) = encoded.split_once('.')?;
        let partition = partition.parse().ok()?;
        let after = after.parse().ok()?;
        (partition < partitions().len() && after >= 0).then_some(Self { partition, after })
    }
}

/// What one batch did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Step {
    /// The batch after it, `None` once the facts are written.
    pub(super) next: Option<Position>,
    /// The documents it read.
    pub(super) documents: u64,
}

/// Writes one batch at `position`, inside the caller's write transaction.
pub(super) fn step(connection: &Db, position: Position) -> Result<Step, TursoStorageError> {
    let partitions = partitions();
    let partition = partitions.get(position.partition).ok_or_else(invariant)?;
    let (documents, last) = backfill_batch(connection, partition.as_str(), position.after)?;
    let next = match last {
        Some(after) if documents == BATCH_SIZE => Some(Position {
            partition: position.partition,
            after,
        }),
        _ if position.partition + 1 < partitions.len() => Some(Position {
            partition: position.partition + 1,
            after: 0,
        }),
        _ => None,
    };
    Ok(Step {
        next,
        documents: u64::try_from(documents).map_err(|_| invariant())?,
    })
}

/// The facts one document gets.
#[derive(Default)]
struct Derived {
    markers: Vec<ExactFact>,
    sorts: Vec<IntegerFact>,
}

fn backfill_batch(
    connection: &Db,
    partition: &str,
    after: i64,
) -> Result<(usize, Option<i64>), TursoStorageError> {
    let Tables {
        documents,
        exact,
        sorts,
        ..
    } = AUTHORITATIVE;
    let profile = vocabulary::profile_v6();
    // Seeks the scope index (profile, partition, state, id).
    let rows = driver::query(
        connection,
        &crate::sql!(
            "SELECT id FROM {documents} WHERE profile = ?1 AND partition = ?2 AND state = 0 AND id > ?3 ORDER BY id LIMIT ?4",
            documents
        ),
        vec![
            text(profile.token().as_str()),
            text(partition),
            Value::from_i64(after),
            Value::from_i64(i64::try_from(BATCH_SIZE).map_err(|_| invariant())?),
        ],
    )?;
    let ids = rows
        .iter()
        .map(|row| required_i64(row, 0))
        .collect::<Result<Vec<_>, _>>()?;
    let rows_of = row_facts(connection, exact, &ids)?;
    let keys = rows_of
        .values()
        .flatten()
        .filter_map(|(_, key)| key.clone())
        .collect::<BTreeSet<_>>();
    let records = property_records(connection, keys)?;
    let derived = ids
        .iter()
        .filter_map(|id| {
            derive(rows_of.get(id).map_or(&[][..], Vec::as_slice), &records)
                .map(|derived| (*id, derived))
        })
        .collect::<Vec<_>>();
    let written = derived.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    if !written.is_empty() {
        delete_range(connection, sorts, &written, DATE_FACTS, None)?;
        let marker = document_date_facts_marker().value;
        delete_range(
            connection,
            exact,
            &written,
            ROW_FACTS,
            Some(marker.as_bytes()),
        )?;
        insert(
            connection,
            exact,
            derived.iter().flat_map(|(id, derived)| {
                derived.markers.iter().map(|fact| {
                    (
                        *id,
                        fact.attribute.as_str(),
                        Value::from_blob(fact.value.as_bytes().to_vec()),
                    )
                })
            }),
        )?;
        insert(
            connection,
            sorts,
            derived.iter().flat_map(|(id, derived)| {
                derived
                    .sorts
                    .iter()
                    .map(|fact| (*id, fact.attribute.as_str(), Value::from_i64(fact.value)))
            }),
        )?;
        derived_sorts::mark_over_limit_incomplete(
            connection,
            &AUTHORITATIVE,
            exact,
            document_date_facts_marker().attribute.as_str(),
            Some(&written),
        )?;
    }
    if partition == vocabulary::document_partition().as_str() {
        write_sort_index(connection, &ids)?;
    }
    Ok((ids.len(), ids.last().copied()))
}

/// Every sort index fact sorts between these.
const SORT_INDEX_FACTS: (&str, &str) = ("psort-", "psort.");

/// Gives each complete authoritative document of `ids` the sort index facts
/// its stored facts give, in place of those it holds.
fn write_sort_index(connection: &Db, ids: &[i64]) -> Result<(), TursoStorageError> {
    let Tables {
        documents,
        exact,
        sorts,
        ..
    } = AUTHORITATIVE;
    if ids.is_empty() {
        return Ok(());
    }
    let rows = driver::query(
        connection,
        &crate::sql!(
            "SELECT id, record_key FROM {documents} WHERE id IN ({ids})",
            documents,
            ids = derived_sorts::placeholders(1, ids.len())
        ),
        ids.iter().copied().map(Value::from_i64).collect(),
    )?;
    let mut keys = Vec::with_capacity(rows.len());
    let mut by_key = BTreeMap::new();
    for row in rows {
        let key = PredicateRecordKey::new(required_text(&row, 1)?).map_err(|_| invariant())?;
        by_key.insert(key.clone(), required_i64(&row, 0)?);
        keys.push(key);
    }
    let mut changed = Vec::new();
    for state in load_projection_states(connection, &keys)?
        .into_iter()
        .flatten()
    {
        let ProjectionState::Complete(mut document) = state else {
            continue;
        };
        if derive_sort_index(&mut document) {
            let id = *by_key.get(&document.record_key).ok_or_else(invariant)?;
            changed.push((id, document));
        }
    }
    if changed.is_empty() {
        return Ok(());
    }
    let written = changed.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    delete_range(connection, sorts, &written, SORT_INDEX_FACTS, None)?;
    delete_range(connection, exact, &written, SORT_INDEX_FACTS, None)?;
    insert(
        connection,
        exact,
        changed.iter().flat_map(|(id, document)| {
            document
                .exact_facts
                .iter()
                .filter(|fact| is_sort_index_attribute(&fact.attribute))
                .map(|fact| {
                    (
                        *id,
                        fact.attribute.as_str(),
                        Value::from_blob(fact.value.as_bytes().to_vec()),
                    )
                })
        }),
    )?;
    insert(
        connection,
        sorts,
        changed.iter().flat_map(|(id, document)| {
            document
                .sort_facts
                .iter()
                .filter(|fact| is_sort_index_attribute(&fact.attribute))
                .map(|fact| (*id, fact.attribute.as_str(), Value::from_i64(fact.value)))
        }),
    )?;
    // Every task holds the due date's ascending fact or, unproven, the
    // unproven fact: one of them names each document the facts added to.
    let due = item_filter_index::properties::sort_index_date_attribute(
        item_filter_index::properties::DUE_DATE,
        SortDirection::Asc,
    );
    derived_sorts::mark_over_limit_incomplete(
        connection,
        &AUTHORITATIVE,
        sorts,
        due.as_str(),
        Some(&written),
    )?;
    derived_sorts::mark_over_limit_incomplete(
        connection,
        &AUTHORITATIVE,
        exact,
        item_filter_index::properties::sort_index_unproven_attribute().as_str(),
        Some(&written),
    )?;
    Ok(())
}

/// Each document's property rows: the definition, and the property record
/// key a row fact names (`None` for a value that names none, such as a
/// marker).
#[expect(
    clippy::type_complexity,
    reason = "a map of rows by document read once per batch"
)]
fn row_facts(
    connection: &Db,
    exact: &'static str,
    ids: &[i64],
) -> Result<BTreeMap<i64, Vec<(Uuid, Option<String>)>>, TursoStorageError> {
    let mut rows = BTreeMap::new();
    if ids.is_empty() {
        return Ok(rows);
    }
    // The primary key (document_id, attribute, value) reads each document's
    // range of row facts.
    let mut parameters = vec![text(ROW_FACTS.0), text(ROW_FACTS.1)];
    parameters.extend(ids.iter().copied().map(Value::from_i64));
    let facts = driver::query(
        connection,
        &crate::sql!(
            "SELECT document_id, attribute, value FROM {exact} WHERE document_id IN ({ids}) AND attribute > ?1 AND attribute < ?2",
            exact,
            ids = derived_sorts::placeholders(3, ids.len())
        ),
        parameters,
    )?;
    let marker = document_date_facts_marker().value;
    for fact in facts {
        let id = required_i64(&fact, 0)?;
        let attribute = required_text(&fact, 1)?;
        let Some(definition) = attribute
            .strip_prefix(ROW_FACTS.0)
            .and_then(|definition| Uuid::parse_str(definition).ok())
        else {
            continue;
        };
        if definition.is_nil() {
            continue;
        }
        let value = match fact.get(2) {
            Some(Value::Blob(value)) => value.clone(),
            Some(Value::Text(value)) => value.as_str().as_bytes().to_vec(),
            _ => return Err(invariant()),
        };
        let key = (value != marker.as_bytes())
            .then(|| String::from_utf8(value).ok())
            .flatten();
        rows.entry(id)
            .or_insert_with(Vec::new)
            .push((definition, key));
    }
    Ok(rows)
}

/// The property records the cache holds under these keys.
fn property_records(
    connection: &Db,
    keys: BTreeSet<String>,
) -> Result<BTreeMap<String, Record>, TursoStorageError> {
    let keys = keys.into_iter().collect::<Vec<_>>();
    let mut records = BTreeMap::new();
    for chunk in keys.chunks(RECORD_BATCH_SIZE) {
        let record_keys = chunk
            .iter()
            .map(|key| RecordKey::from_entity(&EntityKey(key.clone().into())))
            .collect::<Result<Vec<_>, _>>()?;
        for (key, record) in chunk
            .iter()
            .zip(record_batch::read(connection, &record_keys)?)
        {
            if let Some(record) = record {
                records.insert(key.clone(), record);
            }
        }
    }
    Ok(records)
}

/// The facts a document's rows give, as the projection derives them from the
/// same records (`soup_filter_cache_adapter`'s `row_facts`), or `None` when
/// a record is missing or in a shape the projection refuses.
fn derive(rows: &[(Uuid, Option<String>)], records: &BTreeMap<String, Record>) -> Option<Derived> {
    let mut derived = Derived {
        markers: vec![document_date_facts_marker()],
        sorts: Vec::new(),
    };
    let mut definitions = BTreeSet::new();
    for (definition, key) in rows {
        let Some(key) = key else {
            continue;
        };
        // A parent has one row of a definition.
        if !definitions.insert(*definition) {
            return None;
        }
        let record = records.get(key)?;
        if identity::alias_target(record).is_some()
            || !matches!(
                record.fields.get("propertyDefinitionId"),
                Some(CacheValue::String(id)) if Uuid::parse_str(id).ok() == Some(*definition)
            )
        {
            return None;
        }
        let marker = date_facts_marker(*definition);
        let value = match record.fields.get("value")? {
            CacheValue::Null => {
                derived.markers.push(marker);
                continue;
            }
            CacheValue::Object(value) => value,
            _ => return None,
        };
        if value.get("__typename")? != &CacheValue::String("GraphqlDatePropertyValue".into()) {
            continue;
        }
        let has_time = match value.get("hasTime") {
            None | Some(CacheValue::Null) => None,
            Some(CacheValue::Bool(has_time)) => Some(*has_time),
            Some(_) => return None,
        };
        match value.get("value") {
            None => {}
            Some(CacheValue::String(date)) => {
                if let Some(fact) = date_sort_fact(*definition, date, has_time).ok()? {
                    derived.sorts.push(fact);
                    derived.markers.push(marker);
                }
            }
            Some(_) => return None,
        }
    }
    Some(derived)
}

/// Drops the facts of `documents` whose attributes sort between `range`,
/// and with `value` only those holding it.
fn delete_range(
    connection: &Db,
    table: &'static str,
    documents: &[i64],
    range: (&str, &str),
    value: Option<&[u8]>,
) -> Result<(), TursoStorageError> {
    let mut parameters = vec![text(range.0), text(range.1)];
    let mut value_clause = Sql::new();
    if let Some(value) = value {
        parameters.push(Value::from_blob(value.to_vec()));
        value_clause.push(" AND value = ?3");
    }
    let start = parameters.len() + 1;
    parameters.extend(documents.iter().copied().map(Value::from_i64));
    driver::execute(
        connection,
        &crate::sql!(
            "DELETE FROM {table} WHERE document_id IN ({documents}) AND attribute > ?1 AND attribute < ?2{value_clause}",
            table,
            documents = derived_sorts::placeholders(start, documents.len()),
            value_clause
        ),
        parameters,
    )?;
    Ok(())
}

/// Writes `facts`, a statement per [`INSERT_BATCH_SIZE`] of them.
fn insert<'a>(
    connection: &Db,
    table: &'static str,
    facts: impl Iterator<Item = (i64, &'a str, Value)>,
) -> Result<(), TursoStorageError> {
    let facts = facts.collect::<Vec<_>>();
    for chunk in facts.chunks(INSERT_BATCH_SIZE) {
        let rows = Sql::join(
            (0..chunk.len()).map(|index| {
                crate::sql!(
                    "({row})",
                    row = derived_sorts::placeholders(index * 3 + 1, 3)
                )
            }),
            ", ",
        );
        let mut parameters = Vec::with_capacity(chunk.len() * 3);
        for (document_id, attribute, value) in chunk {
            parameters.push(Value::from_i64(*document_id));
            parameters.push(text(attribute));
            parameters.push(value.clone());
        }
        driver::execute(
            connection,
            &crate::sql!(
                "INSERT INTO {table} (document_id, attribute, value) VALUES {rows} ON CONFLICT DO NOTHING",
                table,
                rows
            ),
            parameters,
        )?;
    }
    Ok(())
}
