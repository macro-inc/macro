//! The property date facts a cache stored before it had them are written in
//! batches from its property records.

use super::*;
use crate::storage::property_dates::{BATCH_SIZE, Position};
use cache_core::predicate::ProjectionState;
use cache_core::value::CacheValue;
use item_filter_index::properties::{
    date_day_attribute, date_facts_marker, date_instant_attribute, document_date_facts_marker,
    row_attribute, select_attribute,
};
use item_filter_index::vocabulary;
use predicate_index::{
    ExactFact, ExactValue, IndexDocument, IntegerFact, RecordKey as DocumentKey,
};
use uuid::Uuid;

/// 2026-11-18T00:00:00Z in microseconds.
const NOV_18: i64 = 1_794_960_000_000_000;
const HOUR: i64 = 3_600_000_000;

fn definition(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn property_key(n: u128) -> String {
    format!("GraphqlProperty:{}", Uuid::from_u128(n))
}

/// A property record holding `value` for `definition`.
fn property(definition: u128, value: CacheValue) -> Record {
    let mut record = Record::default();
    record.fields.insert(
        "propertyDefinitionId".into(),
        CacheValue::String(Uuid::from_u128(definition).to_string()),
    );
    record.fields.insert("value".into(), value);
    record
}

fn date(value: &str, has_time: Option<bool>) -> CacheValue {
    let mut fields = vec![
        (
            "__typename".to_owned(),
            CacheValue::String("GraphqlDatePropertyValue".into()),
        ),
        ("value".to_owned(), CacheValue::String(value.into())),
    ];
    if let Some(has_time) = has_time {
        fields.push(("hasTime".to_owned(), CacheValue::Bool(has_time)));
    }
    CacheValue::Object(fields.into_iter().collect())
}

fn select(option: u128) -> CacheValue {
    CacheValue::Object(
        [
            (
                "__typename".to_owned(),
                CacheValue::String("GraphqlSelectOptionPropertyValue".into()),
            ),
            (
                "optionIds".to_owned(),
                CacheValue::List(vec![CacheValue::String(
                    Uuid::from_u128(option).to_string(),
                )]),
            ),
        ]
        .into_iter()
        .collect(),
    )
}

fn row(definition: u128, property: u128) -> ExactFact {
    ExactFact {
        attribute: row_attribute(Uuid::from_u128(definition)),
        value: ExactValue::utf8(property_key(property)).unwrap(),
    }
}

/// A Soup document as a build without the date facts wrote it: its row
/// facts, the given other facts, and none of the markers.
fn document(
    key: &str,
    partition: Token,
    exact: Vec<ExactFact>,
    sorts: Vec<IntegerFact>,
) -> IndexDocument {
    let mut sort_facts = vec![IntegerFact {
        attribute: vocabulary::updated_at(),
        value: 1,
    }];
    sort_facts.extend(sorts);
    let mut document = IndexDocument {
        record_key: DocumentKey::new(key).unwrap(),
        profile: vocabulary::profile_v6(),
        partition,
        exact_facts: exact,
        integer_facts: vec![],
        sort_facts,
    };
    document.canonicalize();
    document
}

fn instant(definition: u128, value: i64) -> IntegerFact {
    IntegerFact {
        attribute: date_instant_attribute(Uuid::from_u128(definition)),
        value,
    }
}

fn day(definition: u128, value: i64) -> IntegerFact {
    IntegerFact {
        attribute: date_day_attribute(Uuid::from_u128(definition)),
        value,
    }
}

fn task(n: u128) -> String {
    format!("GraphqlSoupDocument:{}", Uuid::from_u128(n))
}

/// Stores the documents and the property records, then drops the list's
/// date facts entry, as an open by a build without them does.
fn seed(storage: &mut TursoStorage, records: Vec<(u128, Record)>, documents: Vec<IndexDocument>) {
    block_on(async {
        storage
            .put_batch_with_projections(
                records
                    .into_iter()
                    .map(|(n, record)| {
                        (
                            EntityKey::entity(
                                "GraphqlProperty",
                                &[&Uuid::from_u128(n).to_string()],
                            ),
                            record,
                        )
                    })
                    .collect(),
                documents
                    .into_iter()
                    .map(ProjectionMutation::Replace)
                    .collect(),
            )
            .await
            .unwrap();
    });
    forget(storage);
}

/// What an open by a build without the date facts leaves: the list without
/// their entry.
fn forget(storage: &TursoStorage) {
    let list = driver::query(
        &storage.connection(),
        "SELECT value FROM meta WHERE key = 'sort_fact_derivations'",
        vec![],
    )
    .unwrap();
    let older = required_text(&list[0], 0)
        .unwrap()
        .split(';')
        .filter(|entry| !entry.starts_with("property-date-facts"))
        .collect::<Vec<_>>()
        .join(";");
    raw_execute(
        storage,
        "UPDATE meta SET value = ?1 WHERE key = 'sort_fact_derivations'",
        vec![text(&older)],
    );
}

/// The date facts entry of the list.
fn entry(storage: &TursoStorage) -> Option<String> {
    let list = driver::query(
        &storage.connection(),
        "SELECT value FROM meta WHERE key = 'sort_fact_derivations'",
        vec![],
    )
    .unwrap();
    required_text(&list[0], 0)
        .unwrap()
        .split(';')
        .find(|entry| entry.starts_with("property-date-facts"))
        .map(str::to_owned)
}

/// An open of this build: the storage then holds the batch it found.
fn reopen(storage: &TursoStorage) -> Option<Position> {
    let backfills = crate::storage::derived_sorts::ensure_version(&storage.connection()).unwrap();
    *storage.date_facts.lock().unwrap() = backfills.dates;
    backfills.dates
}

fn stored(storage: &TursoStorage, key: &str) -> IndexDocument {
    match block_on(storage.load_projection_states(&[DocumentKey::new(key).unwrap()]))
        .unwrap()
        .pop()
        .flatten()
    {
        Some(ProjectionState::Complete(document)) => document,
        state => panic!("complete document expected, got {state:?}"),
    }
}

fn date_facts(document: &IndexDocument) -> Vec<IntegerFact> {
    document
        .sort_facts
        .iter()
        .filter(|fact| item_filter_index::properties::is_property_sort_attribute(&fact.attribute))
        .cloned()
        .collect()
}

fn markers(document: &IndexDocument) -> Vec<ExactFact> {
    let marker = document_date_facts_marker().value;
    document
        .exact_facts
        .iter()
        .filter(|fact| fact.value == marker)
        .cloned()
        .collect()
}

fn date_token() -> Token {
    date_day_attribute(Uuid::from_u128(3))
}

#[test]
fn an_older_cache_gets_its_date_facts_from_its_property_records() {
    let mut storage = TursoStorage::open_in_memory("property-dates-backfill").unwrap();
    seed(
        &mut storage,
        vec![
            (31, property(3, date("2026-11-18T00:00:00Z", Some(false)))),
            (41, property(4, date("2026-11-18T09:00:00Z", Some(true)))),
            (11, property(1, select(12))),
            (32, property(3, CacheValue::Null)),
            (34, property(3, date("2026-11-18T00:00:00Z", None))),
            (35, property(3, date("2026-11-19T10:00:00Z", Some(true)))),
            (36, property(3, date("not a date", Some(false)))),
        ],
        vec![
            document(
                &task(1),
                vocabulary::document_partition(),
                vec![
                    row(3, 31),
                    row(4, 41),
                    row(1, 11),
                    ExactFact {
                        attribute: select_attribute(definition(1)),
                        value: ExactValue::new(Uuid::from_u128(12).as_bytes()).unwrap(),
                    },
                ],
                vec![],
            ),
            document(
                "GraphqlSoupProject:00000000-0000-0000-0000-000000000002",
                vocabulary::project_partition(),
                vec![row(3, 32)],
                vec![],
            ),
            // Its record is not in the cache.
            document(
                &task(3),
                vocabulary::document_partition(),
                vec![row(3, 33)],
                vec![],
            ),
            // At midnight, without saying whether it has a time.
            document(
                &task(4),
                vocabulary::document_partition(),
                vec![row(3, 34)],
                vec![],
            ),
            // A stale whole day a build without the facts left behind.
            document(
                &task(5),
                vocabulary::document_partition(),
                vec![row(3, 35)],
                vec![day(3, NOV_18)],
            ),
            document(
                &task(6),
                vocabulary::document_partition(),
                vec![row(3, 36)],
                vec![],
            ),
            document(&task(7), vocabulary::document_partition(), vec![], vec![]),
        ],
    );
    assert_eq!(reopen(&storage), Some(Position::START));
    assert!(storage.backfilling(&date_token()));
    assert!(!storage.backfilling(&Token::new("updated-at").unwrap()));
    assert!(storage.attachment_facts_pending());
    let mut batches = 0;
    while storage.attachment_facts_pending() {
        storage.write_attachment_facts().unwrap();
        batches += 1;
        assert!(batches < 100);
    }
    assert!(!storage.backfilling(&date_token()));
    assert_eq!(entry(&storage).as_deref(), Some("property-date-facts:2"));

    let first = stored(&storage, &task(1));
    assert_eq!(
        date_facts(&first),
        vec![instant(4, NOV_18 + 9 * HOUR), day(3, NOV_18)]
    );
    assert_eq!(
        markers(&first),
        vec![
            document_date_facts_marker(),
            date_facts_marker(definition(3)),
            date_facts_marker(definition(4)),
        ]
    );
    let project = stored(
        &storage,
        "GraphqlSoupProject:00000000-0000-0000-0000-000000000002",
    );
    assert!(date_facts(&project).is_empty());
    assert_eq!(
        markers(&project),
        vec![
            document_date_facts_marker(),
            date_facts_marker(definition(3))
        ]
    );
    // A missing or malformed record leaves the document as it was.
    for key in [task(3), task(6)] {
        let document = stored(&storage, &key);
        assert!(markers(&document).is_empty(), "{key}");
    }
    let unsure = stored(&storage, &task(4));
    assert!(date_facts(&unsure).is_empty());
    assert_eq!(markers(&unsure), vec![document_date_facts_marker()]);
    let stale = stored(&storage, &task(5));
    assert_eq!(date_facts(&stale), vec![instant(3, NOV_18 + 34 * HOUR)]);
    assert_eq!(
        markers(&stored(&storage, &task(7))),
        vec![document_date_facts_marker()]
    );
}

#[test]
fn the_batches_resume_where_they_stopped_and_start_over_after_a_build_without_them() {
    let mut storage = TursoStorage::open_in_memory("property-dates-resume").unwrap();
    let count = u128::try_from(BATCH_SIZE).unwrap() + 6;
    seed(
        &mut storage,
        (1..=count)
            .map(|n| (n, property(3, date("2026-11-18T00:00:00Z", Some(false)))))
            .collect(),
        (1..=count)
            .map(|n| {
                document(
                    &task(n),
                    vocabulary::document_partition(),
                    vec![row(3, n)],
                    vec![],
                )
            })
            .collect(),
    );
    assert_eq!(reopen(&storage), Some(Position::START));
    let step = storage.write_attachment_facts().unwrap();
    assert_eq!(step.documents, BATCH_SIZE as u64);
    assert!(!step.done);
    let resumed = entry(&storage).unwrap();
    assert!(resumed.starts_with("property-date-facts:2@0."), "{resumed}");
    // A reopen goes on from the recorded batch.
    let position = reopen(&storage).unwrap();
    assert_ne!(position, Position::START);
    assert!(storage.backfilling(&date_token()));
    assert_eq!(
        PredicateIndexStorage::finish_backfill(&storage, &date_token()).unwrap(),
        5,
        "the rest of the documents, then one empty batch per other partition"
    );
    assert!(!storage.backfilling(&date_token()));
    assert_eq!(markers(&stored(&storage, &task(count))).len(), 2);

    // A build without the facts drops the entry and may replace a document
    // without them; the next open writes them again.
    forget(&storage);
    block_on(storage.put_batch_with_projections(
        vec![],
        vec![ProjectionMutation::Replace(document(
            &task(1),
            vocabulary::document_partition(),
            vec![row(3, 1)],
            vec![],
        ))],
    ))
    .unwrap();
    assert!(markers(&stored(&storage, &task(1))).is_empty());
    assert_eq!(reopen(&storage), Some(Position::START));
    PredicateIndexStorage::finish_backfill(&storage, &date_token()).unwrap();
    assert_eq!(markers(&stored(&storage, &task(1))).len(), 2);
    assert_eq!(
        date_facts(&stored(&storage, &task(1))),
        vec![day(3, NOV_18)]
    );
}

#[test]
fn a_new_cache_has_no_date_facts_to_write() {
    let storage = TursoStorage::open_in_memory("property-dates-fresh").unwrap();
    assert!(!storage.backfilling(&date_token()));
    assert_eq!(entry(&storage).as_deref(), Some("property-date-facts:2"));
}

/// The batches give tasks the sort index facts their dates and options now
/// give, stale ones a build without them left behind included, so the due
/// date's index is ready once they finish; a build without them makes this
/// one write them again.
#[test]
fn the_batches_write_the_task_sort_index() {
    use item_filter_index::properties::{
        DUE_DATE, STATUS, sort_index_date_attribute, sort_index_option_attribute,
        sort_index_unproven,
    };
    let due = DUE_DATE.as_u128();
    let mut storage = TursoStorage::open_in_memory("property-dates-sort-index").unwrap();
    let task_fact = ExactFact {
        attribute: vocabulary::document_sub_type(),
        value: ExactValue::utf8("task").unwrap(),
    };
    let status = ExactFact {
        attribute: select_attribute(STATUS),
        value: ExactValue::new(Uuid::from_u128(7).as_bytes().to_vec()).unwrap(),
    };
    seed(
        &mut storage,
        vec![(1, property(due, date("2026-11-18T09:00:00Z", Some(true))))],
        vec![document(
            &task(1),
            vocabulary::document_partition(),
            vec![task_fact.clone(), status.clone(), row(due, 1)],
            vec![],
        )],
    );
    // Composed without its markers, the task holds the unproven fact and no
    // date index facts.
    let before = stored(&storage, &task(1));
    assert!(before.exact_facts.contains(&sort_index_unproven(DUE_DATE)));
    assert!(!storage.sort_index_ready(DUE_DATE).unwrap());
    assert_eq!(reopen(&storage), Some(Position::START));
    let ascending = sort_index_date_attribute(DUE_DATE, predicate_index::SortDirection::Asc);
    assert!(storage.backfilling(&ascending));
    PredicateIndexStorage::finish_backfill(&storage, &ascending).unwrap();
    assert!(!storage.backfilling(&ascending));
    let after = stored(&storage, &task(1));
    assert!(!after.exact_facts.contains(&sort_index_unproven(DUE_DATE)));
    let minutes = (NOV_18 + 9 * HOUR) / 60_000_000;
    assert_eq!(
        after
            .sort_facts
            .iter()
            .find(|fact| fact.attribute == ascending)
            .map(|fact| fact.value),
        Some(predicate_index::pack_sort_key(
            Some(minutes),
            predicate_index::SortDirection::Asc,
            Some(1)
        ))
    );
    assert!(
        after
            .sort_facts
            .iter()
            .any(|fact| fact.attribute == sort_index_option_attribute(STATUS, Uuid::from_u128(7)))
    );
    assert!(storage.sort_index_ready(DUE_DATE).unwrap());

    // A build without the index rewrites the task without its facts and
    // drops the list's entry; the next open writes them again, and until
    // then the index reports itself backfilling.
    forget(&storage);
    raw_execute(
        &storage,
        "DELETE FROM sort_facts WHERE attribute > 'psort-' AND attribute < 'psort.'",
        vec![],
    );
    assert_eq!(reopen(&storage), Some(Position::START));
    assert!(storage.backfilling(&ascending));
    assert!(!storage.sort_index_ready(DUE_DATE).unwrap());
    PredicateIndexStorage::finish_backfill(&storage, &ascending).unwrap();
    assert!(
        stored(&storage, &task(1))
            .sort_facts
            .iter()
            .any(|fact| fact.attribute == ascending)
    );
    assert!(storage.sort_index_ready(DUE_DATE).unwrap());
}
