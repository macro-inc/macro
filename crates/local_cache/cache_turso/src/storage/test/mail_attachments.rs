use super::*;
use crate::storage::mail_attachments::{BATCH_SIZE, Position, delete_sql};
use cache_core::value::CacheValue;
use item_filter_index::mail::{
    ATTACHMENT_ATTRIBUTE, AttachmentKind, DOCUMENT_PROFILES, attachment_kinds, attachment_value,
};
use proptest::prelude::*;

const THREAD: &str = "GraphqlSoupEmailThread";
const ATTACHMENT: &str = "GraphqlSoupEmailAttachment";

/// One stored attachment: `None` leaves the record out of the cache, and a
/// record of `Some(None)` holds no MIME type.
type Stored = Option<Option<&'static str>>;

/// One Mail thread document as an older build left it.
#[derive(Debug, Clone)]
struct Shape {
    profile: &'static str,
    /// Any state but complete keeps its facts out.
    complete: bool,
    /// The cache holds the thread's record.
    record: bool,
    attachments: Vec<Stored>,
}

const MIME_TYPES: [&str; 6] = [
    "application/pdf",
    "image/png",
    "image/svg+xml",
    "text/csv",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/zip",
];

fn shape() -> impl Strategy<Value = Shape> {
    let stored = prop_oneof![
        8 => prop::sample::select(MIME_TYPES.to_vec()).prop_map(|mime| Some(Some(mime))),
        1 => Just(Some(None)),
        1 => Just(None),
    ];
    (
        prop::sample::select(vec![
            DOCUMENT_PROFILES[0],
            DOCUMENT_PROFILES[1],
            "soup-mail-v4",
        ]),
        prop::bool::weighted(0.9),
        prop::bool::weighted(0.9),
        prop::collection::vec(stored, 0..4),
    )
        .prop_map(|(profile, complete, record, attachments)| Shape {
            profile,
            complete,
            record,
            attachments,
        })
}

fn attachment_key(document: usize, index: usize) -> EntityKey<'static> {
    EntityKey::entity(ATTACHMENT, &[&format!("a-{document}-{index}")])
}

fn put_record(storage: &TursoStorage, key: &EntityKey<'static>, fields: Vec<(&str, CacheValue)>) {
    let (typename, id) = key.as_ref().split_once(':').unwrap();
    let record = Record {
        fields: fields
            .into_iter()
            .map(|(field, value)| (field.to_owned(), value))
            .collect(),
    };
    raw_execute(
        storage,
        "INSERT INTO records (__typename, id, value) VALUES (?1, ?2, ?3) ON CONFLICT (__typename, id) DO UPDATE SET value = excluded.value",
        vec![
            text(typename),
            text(id),
            Value::from_blob(encode_record(&record)),
        ],
    );
}

/// Writes the shapes as a build without attachment facts left them: thread
/// and attachment records, and documents holding one other fact each.
fn store(storage: &TursoStorage, shapes: &[Shape], optimistic_owner: Option<i64>) {
    let (documents, exact) = match optimistic_owner {
        Some(_) => ("optimistic_index_documents", "optimistic_exact_facts"),
        None => ("index_documents", "exact_facts"),
    };
    for (index, shape) in shapes.iter().enumerate() {
        let id = i64::try_from(index).unwrap() + 1;
        let thread = EntityKey::entity(THREAD, &[&format!("t-{index}")]);
        let state = if shape.complete { 0 } else { 1 };
        match optimistic_owner {
            Some(owner) => raw_execute(
                storage,
                &format!(
                    "INSERT INTO {documents} (id, owner_mutation_id, record_key, profile, partition, state) VALUES (?1, ?2, ?3, ?4, 'email', ?5)"
                ),
                vec![
                    Value::from_i64(id),
                    Value::from_i64(owner),
                    text(thread.as_ref()),
                    text(shape.profile),
                    Value::from_i64(if shape.complete { 0 } else { 2 }),
                ],
            ),
            None => raw_execute(
                storage,
                &format!(
                    "INSERT INTO {documents} (id, record_key, profile, partition, state) VALUES (?1, ?2, ?3, 'email', ?4)"
                ),
                vec![
                    Value::from_i64(id),
                    text(thread.as_ref()),
                    text(shape.profile),
                    Value::from_i64(state),
                ],
            ),
        };
        raw_execute(
            storage,
            &format!(
                "INSERT INTO {exact} (document_id, attribute, value) VALUES (?1, 'mail-read', X'00')"
            ),
            vec![Value::from_i64(id)],
        );
        if optimistic_owner.is_some() {
            continue;
        }
        for (attachment, stored) in shape.attachments.iter().enumerate() {
            if let Some(mime_type) = stored {
                put_record(
                    storage,
                    &attachment_key(index, attachment),
                    vec![(
                        "mimeType",
                        mime_type.map_or(CacheValue::Null, |mime| CacheValue::String(mime.into())),
                    )],
                );
            }
        }
        if shape.record {
            let refs = (0..shape.attachments.len())
                .map(|attachment| CacheValue::Ref(attachment_key(index, attachment)))
                .collect();
            put_record(
                storage,
                &thread,
                vec![
                    ("__typename", CacheValue::String(THREAD.into())),
                    ("attachments", CacheValue::List(refs)),
                ],
            );
        }
    }
}

/// Each document's attachment facts, by document id.
fn facts(storage: &TursoStorage, exact: &str) -> Vec<(i64, Vec<u8>)> {
    driver::query(
        &storage.connection(),
        &format!(
            "SELECT document_id, value FROM {exact} WHERE attribute = ?1 ORDER BY document_id, value"
        ),
        vec![text(ATTACHMENT_ATTRIBUTE)],
    )
    .unwrap()
    .iter()
    .map(|row| (required_i64(row, 0).unwrap(), required_blob(row, 1).unwrap()))
    .collect()
}

/// What the Mail projection writes for the shapes, by the shared rule.
fn expected(shapes: &[Shape]) -> Vec<(i64, Vec<u8>)> {
    let mut expected = Vec::new();
    for (index, shape) in shapes.iter().enumerate() {
        if !shape.complete || !shape.record || !DOCUMENT_PROFILES.contains(&shape.profile) {
            continue;
        }
        let id = i64::try_from(index).unwrap() + 1;
        let kinds = attachment_kinds(shape.attachments.iter().filter_map(|stored| (*stored)?));
        let mut values = kinds
            .into_iter()
            .map(|kind| attachment_value(kind).as_bytes().to_vec())
            .collect::<Vec<_>>();
        values.sort();
        expected.extend(values.into_iter().map(|value| (id, value)));
    }
    expected
}

/// What an open by a build without the attachment facts leaves: the sort rule
/// list it writes, which lacks their entry.
fn forget_version(storage: &TursoStorage) {
    let list = driver::query(
        &storage.connection(),
        "SELECT value FROM meta WHERE key = 'sort_fact_derivations'",
        vec![],
    )
    .unwrap();
    let older = required_text(&list[0], 0)
        .unwrap()
        .split(';')
        .filter(|entry| !entry.starts_with("mail-attachment-facts"))
        .collect::<Vec<_>>()
        .join(";");
    raw_execute(
        storage,
        "UPDATE meta SET value = ?1 WHERE key = 'sort_fact_derivations'",
        vec![text(&older)],
    );
}

/// What an open of this build does with the attachment facts: the storage
/// then holds the batch it found, as after a reopen.
fn reopen(storage: &TursoStorage) -> Option<Position> {
    let backfills = crate::storage::derived_sorts::ensure_version(&storage.connection()).unwrap();
    let position =
        crate::storage::mail_attachments::open(&storage.connection(), backfills.attachments)
            .unwrap();
    *storage.attachment_facts.lock().unwrap() = position;
    *storage.date_facts.lock().unwrap() = backfills.dates;
    position
}

/// Writes every batch left, as a host that stays idle long enough does, and
/// returns how many there were.
fn finish(storage: &TursoStorage) -> usize {
    let mut batches = 0;
    while storage.attachment_facts_pending() {
        let step = storage.write_attachment_facts().unwrap();
        assert!(
            step.documents <= BATCH_SIZE as u64,
            "a batch reads at most BATCH_SIZE threads"
        );
        batches += 1;
        assert!(batches < 100_000);
    }
    batches
}

/// An open of this build, then every batch.
fn ensure(storage: &TursoStorage) {
    reopen(storage);
    finish(storage);
}

fn backfilling(storage: &TursoStorage) -> bool {
    storage.backfilling(&Token::new(ATTACHMENT_ATTRIBUTE).unwrap())
}

fn doubted(storage: &TursoStorage) -> Vec<predicate_index::RecordKey> {
    storage
        .doubted_shadows(&Token::new(ATTACHMENT_ATTRIBUTE).unwrap())
        .unwrap()
}

/// The derived-sort rule list's attachment entry.
fn attachment_entry(storage: &TursoStorage) -> Option<String> {
    let list = driver::query(
        &storage.connection(),
        "SELECT value FROM meta WHERE key = 'sort_fact_derivations'",
        vec![],
    )
    .unwrap();
    required_text(&list[0], 0)
        .unwrap()
        .split(';')
        .find(|entry| entry.starts_with("mail-attachment-facts"))
        .map(str::to_owned)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Storage writes the attachment facts the projection's rule gives, to
    /// complete Mail documents only, from the records the cache holds.
    #[test]
    fn stored_threads_get_the_attachment_facts_the_projection_writes(
        shapes in prop::collection::vec(shape(), 0..24),
    ) {
        let storage = TursoStorage::open_in_memory("mail-attachments").unwrap();
        store(&storage, &shapes, None);
        forget_version(&storage);
        ensure(&storage);
        assert_eq!(facts(&storage, "exact_facts"), expected(&shapes));
        // Once recorded, a reopen changes nothing.
        raw_execute(&storage, "DELETE FROM exact_facts WHERE attribute = ?1", vec![text(ATTACHMENT_ATTRIBUTE)]);
        ensure(&storage);
        assert_eq!(facts(&storage, "exact_facts"), vec![]);
    }
}

#[test]
fn every_batch_of_threads_is_read() {
    // More threads than one statement reads, so the walk crosses batches.
    let shapes = (0..600)
        .map(|index| Shape {
            profile: DOCUMENT_PROFILES[index % 2],
            complete: true,
            record: true,
            attachments: vec![Some(Some(MIME_TYPES[index % MIME_TYPES.len()]))],
        })
        .collect::<Vec<_>>();
    block_on(async {
        let storage = TursoStorage::open_in_memory("mail-attachments-batches").unwrap();
        store(&storage, &shapes, None);
        forget_version(&storage);
        ensure(&storage);
        let facts = facts(&storage, "exact_facts");
        assert_eq!(facts, expected(&shapes));
        assert_eq!(facts.len(), 500, "every thread but the zip ones");
    });
}

/// The open writes only the queued writes' facts, so an engine loads the
/// queue with them: until the host has written every other batch, the
/// storage reports the attribute as backfilling, so attachment lists read the
/// server. Queued writes stay throughout.
#[test]
fn reopening_an_older_cache_leaves_the_facts_to_the_batches_and_keeps_queued_writes() {
    let database = TursoMemoryDatabase::new("mail-attachments-reopen.db");
    let shapes = [
        Shape {
            profile: DOCUMENT_PROFILES[1],
            complete: true,
            record: true,
            attachments: vec![Some(Some("application/pdf")), Some(Some("image/png"))],
        },
        Shape {
            profile: DOCUMENT_PROFILES[1],
            complete: true,
            record: true,
            attachments: vec![],
        },
    ];
    block_on(async {
        let mut storage = database.open("mail-attachments-reopen").unwrap();
        storage.enqueue_mutation(queued("Kept")).await.unwrap();
        store(&storage, &shapes, None);
        queue(
            &mut storage,
            vec![predicate_index::OptimisticProjectionMutation::Replace(
                mail_document("queued", &[]),
            )],
        )
        .await;
        forget_version(&storage);
        storage.try_close().unwrap();

        let storage = database.open("mail-attachments-reopen").unwrap();
        assert_eq!(facts(&storage, "exact_facts"), vec![]);
        assert_eq!(
            queued_documents(&storage),
            vec![mail_document(
                "queued",
                &[AttachmentKind::Pdf, AttachmentKind::Image]
            )],
            "the open gave the queued write its thread's kinds"
        );
        assert!(backfilling(&storage));
        assert!(!storage.backfilling(&Token::new("mail-read").unwrap()));
        assert_eq!(finish(&storage), 3, "both profiles, then the shadows");
        assert!(!backfilling(&storage));
        assert_eq!(
            facts(&storage, "exact_facts"),
            [AttachmentKind::Pdf, AttachmentKind::Image]
                .map(|kind| (1, attachment_value(kind).as_bytes().to_vec()))
                .to_vec()
        );
        assert_eq!(storage.queue_diagnostics().await.unwrap().depth, 2);
        storage.try_close().unwrap();

        let storage = database.open("mail-attachments-reopen").unwrap();
        assert!(!backfilling(&storage), "a later open finds them written");
        storage.try_close().unwrap();
    });
}

/// On the browser's connection, whose COMMITs do not flush, the open flushes
/// its rewrite of the queued writes' layers before it returns: a power loss
/// right after it keeps the rewrite.
#[test]
fn the_open_flushes_the_queued_writes_batch_on_the_browser_s_connection() {
    use super::durability::{PowerIo, connect_browser_like, counted_flush, open_browser_like};

    let io = PowerIo::new("mail-attachments-power.db");
    let (mut storage, _) = open_browser_like(&io, true);
    store(
        &storage,
        &[Shape {
            profile: DOCUMENT_PROFILES[1],
            complete: true,
            record: true,
            attachments: vec![Some(Some("application/pdf"))],
        }],
        None,
    );
    forget_version(&storage);
    // Queuing the write flushes it with what the older build left before it.
    block_on(queue(
        &mut storage,
        vec![predicate_index::OptimisticProjectionMutation::Replace(
            mail_document("queued", &[]),
        )],
    ));
    drop(storage);

    let (flush, flushes) = counted_flush(&io);
    let connection = connect_browser_like(&io);
    let initialized = initialize_deferred(connection.clone(), flush, "scope", false).unwrap();
    assert_eq!(
        initialized.attachment_facts,
        Some(Position::Documents {
            profile: 0,
            after: 0
        })
    );
    assert_eq!(flushes.load(Ordering::SeqCst), 1, "the batch flushed once");
    drop(connection);

    let io = io.after_power_loss();
    let after = Db::uncached(connect_browser_like(&io));
    assert_eq!(
        queued_documents_in(&after),
        vec![mail_document("queued", &[AttachmentKind::Pdf])],
        "a power loss took back the open's rewrite"
    );
}

#[test]
fn a_new_cache_records_that_it_needs_no_attachment_facts() {
    let storage = TursoStorage::open_in_memory("mail-attachments-fresh").unwrap();
    assert!(!backfilling(&storage));
    assert_eq!(
        raw_scalar(
            &storage,
            "SELECT COUNT(*) FROM meta WHERE key = 'sort_fact_derivations' AND value LIKE '%;mail-attachment-facts:1;property-date-facts:1'"
        ),
        1
    );
}

/// A build without the facts rewrites the sort rule list when it opens the
/// cache, and its Mail writes replace documents without them; the next open
/// of this build writes them again.
#[test]
fn an_open_by_a_build_without_the_facts_makes_the_next_open_write_them_again() {
    let shapes = [Shape {
        profile: DOCUMENT_PROFILES[0],
        complete: true,
        record: true,
        attachments: vec![Some(Some("application/pdf"))],
    }];
    block_on(async {
        let storage = TursoStorage::open_in_memory("mail-attachments-older-writer").unwrap();
        store(&storage, &shapes, None);
        forget_version(&storage);
        ensure(&storage);
        assert_eq!(facts(&storage, "exact_facts"), expected(&shapes));
        forget_version(&storage);
        raw_execute(
            &storage,
            "DELETE FROM exact_facts WHERE attribute = ?1",
            vec![text(ATTACHMENT_ATTRIBUTE)],
        );
        ensure(&storage);
        assert_eq!(facts(&storage, "exact_facts"), expected(&shapes));
    });
}

/// The batches record where they stand, so the next open resumes there and
/// writes the rest.
#[test]
fn an_open_resumes_the_batches_where_the_last_stopped() {
    let database = TursoMemoryDatabase::new("mail-attachments-resume.db");
    let shapes = (0..600)
        .map(|_| Shape {
            profile: DOCUMENT_PROFILES[1],
            complete: true,
            record: true,
            attachments: vec![Some(Some("application/pdf"))],
        })
        .collect::<Vec<_>>();
    block_on(async {
        let storage = database.open("mail-attachments-resume").unwrap();
        store(&storage, &shapes, None);
        forget_version(&storage);
        storage.try_close().unwrap();

        let storage = database.open("mail-attachments-resume").unwrap();
        assert_eq!(
            attachment_entry(&storage),
            Some("mail-attachment-facts:1@a.0.0".to_owned()),
            "the open wrote the queue's"
        );
        // The first profile's (empty), then a batch of threads.
        for _ in 0..2 {
            assert!(!storage.write_attachment_facts().unwrap().done);
        }
        assert_eq!(facts(&storage, "exact_facts").len(), BATCH_SIZE);
        assert_eq!(
            attachment_entry(&storage),
            Some(format!("mail-attachment-facts:1@a.1.{BATCH_SIZE}"))
        );
        storage.try_close().unwrap();

        let storage = database.open("mail-attachments-resume").unwrap();
        assert!(backfilling(&storage));
        assert_eq!(
            storage.write_attachment_facts().unwrap().documents,
            BATCH_SIZE as u64,
            "the next batch, not the first again"
        );
        finish(&storage);
        assert_eq!(facts(&storage, "exact_facts"), expected(&shapes));
        assert_eq!(
            attachment_entry(&storage).as_deref(),
            Some("mail-attachment-facts:1")
        );
        storage.try_close().unwrap();
    });
}

/// A build without the facts that opens the cache between two batches drops
/// where they stood, and its Mail writes replace documents the batches had
/// done; the next open of this build starts the batches over.
#[test]
fn a_build_without_the_facts_opening_between_batches_starts_them_over() {
    let shapes = (0..300)
        .map(|_| Shape {
            profile: DOCUMENT_PROFILES[0],
            complete: true,
            record: true,
            attachments: vec![Some(Some("image/png"))],
        })
        .collect::<Vec<_>>();
    block_on(async {
        let storage = TursoStorage::open_in_memory("mail-attachments-rollback").unwrap();
        store(&storage, &shapes, None);
        forget_version(&storage);
        reopen(&storage);
        storage.write_attachment_facts().unwrap();
        assert_eq!(facts(&storage, "exact_facts").len(), BATCH_SIZE);
        forget_version(&storage);
        raw_execute(
            &storage,
            "DELETE FROM exact_facts WHERE attribute = ?1 AND document_id = 1",
            vec![text(ATTACHMENT_ATTRIBUTE)],
        );
        assert_eq!(
            reopen(&storage),
            Some(Position::Documents {
                profile: 0,
                after: 0
            }),
            "past the queue, which the open wrote again"
        );
        finish(&storage);
        assert_eq!(facts(&storage, "exact_facts"), expected(&shapes));
    });
}

/// A build without the facts stores a thread's new attachments without
/// rewriting its kinds, so after a rollback a document can hold kinds its
/// thread no longer has. The next batches give each authoritative document
/// its thread record's kinds; one whose record the cache does not hold keeps
/// its own.
#[test]
fn the_batches_drop_kinds_a_build_without_the_facts_left_behind() {
    let shapes = (0..3)
        .map(|_| Shape {
            profile: DOCUMENT_PROFILES[0],
            complete: true,
            record: true,
            attachments: vec![Some(Some("application/pdf"))],
        })
        .collect::<Vec<_>>();
    {
        let storage = TursoStorage::open_in_memory("mail-attachments-stale").unwrap();
        store(&storage, &shapes, None);
        forget_version(&storage);
        ensure(&storage);
        assert_eq!(facts(&storage, "exact_facts"), expected(&shapes));

        // What the older build left: thread 0's PDF is now a PNG, thread 1
        // has lost its only attachment, and the cache no longer holds
        // thread 2. It wrote no attachment fact.
        forget_version(&storage);
        put_record(
            &storage,
            &attachment_key(0, 1),
            vec![("mimeType", CacheValue::String("image/png".into()))],
        );
        for (thread, attachments) in [
            (0, vec![CacheValue::Ref(attachment_key(0, 1))]),
            (1, vec![]),
        ] {
            put_record(
                &storage,
                &EntityKey::entity(THREAD, &[&format!("t-{thread}")]),
                vec![
                    ("__typename", CacheValue::String(THREAD.into())),
                    ("attachments", CacheValue::List(attachments)),
                ],
            );
        }
        raw_execute(
            &storage,
            "DELETE FROM records WHERE __typename = ?1 AND id = 't-2'",
            vec![text(THREAD)],
        );
        ensure(&storage);
        let value = |kind| attachment_value(kind).as_bytes().to_vec();
        assert_eq!(
            facts(&storage, "exact_facts"),
            vec![
                (1, value(AttachmentKind::Image)),
                (3, value(AttachmentKind::Pdf))
            ]
        );
    }
}

/// A batch drops its documents' kinds through the primary key. On the lookup
/// index the delete read every attachment fact the batches before it had
/// written, so each batch took longer than the last: 10 s of batches at
/// 30,000 threads instead of 0.8.
#[test]
fn a_batch_drops_kinds_through_the_primary_key() {
    let storage = TursoStorage::open_in_memory("mail-attachments-delete-plan").unwrap();
    let mut parameters = vec![text(ATTACHMENT_ATTRIBUTE)];
    parameters.extend((1..=i64::try_from(BATCH_SIZE).unwrap()).map(Value::from_i64));
    let details = driver::query(
        &storage.connection(),
        &format!(
            "EXPLAIN QUERY PLAN {}",
            delete_sql(
                crate::storage::derived_sorts::AUTHORITATIVE.exact,
                BATCH_SIZE
            )
        ),
        parameters,
    )
    .unwrap()
    .iter()
    .map(|row| required_text(row, 3).unwrap())
    .collect::<Vec<_>>();
    assert_eq!(
        details,
        ["SEARCH exact_facts USING INDEX sqlite_autoindex_exact_facts_1 (document_id=?)"]
    );
}

/// A write queued before a rollback holds the PDF its thread had then, and an
/// older build has since stored the thread with a PNG in its place. The
/// batches give the authoritative document the PNG, and the shadow stays the
/// queued document, as every push composes it from that document again:
/// before and after a push the shadow reads the same.
#[test]
fn a_shadow_keeps_its_queued_kinds_through_a_push() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("mail-attachments-queued-stale").unwrap();
        let key = predicate_index::RecordKey::new(format!("{THREAD}:t-0")).unwrap();
        store(
            &storage,
            &[Shape {
                profile: DOCUMENT_PROFILES[1],
                complete: true,
                record: true,
                attachments: vec![Some(Some("application/pdf"))],
            }],
            None,
        );
        let queued = mail_document("queued", &[AttachmentKind::Pdf]);
        queue_and_open(&mut storage, vec![queued.clone()]).await;
        push_server_document(&mut storage).await;
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(queued.clone()))
        );

        // An older build stores the thread with a PNG for its PDF.
        forget_version(&storage);
        put_record(
            &storage,
            &attachment_key(0, 1),
            vec![("mimeType", CacheValue::String("image/png".into()))],
        );
        put_record(
            &storage,
            &EntityKey::entity(THREAD, &["t-0"]),
            vec![
                ("__typename", CacheValue::String(THREAD.into())),
                (
                    "attachments",
                    CacheValue::List(vec![CacheValue::Ref(attachment_key(0, 1))]),
                ),
            ],
        );
        ensure(&storage);
        let document = raw_scalar(
            &storage,
            "SELECT id FROM index_documents WHERE record_key = 'GraphqlSoupEmailThread:t-0'",
        );
        assert_eq!(
            facts(&storage, "exact_facts"),
            vec![(
                document,
                attachment_value(AttachmentKind::Image).as_bytes().to_vec()
            )]
        );
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(queued.clone()))
        );
        assert!(kinds_uncertain(&storage, &key).await);
        push_server_document(&mut storage).await;
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(queued))
        );
        assert!(!kinds_uncertain(&storage, &key).await);
    });
}

/// A write queued before the facts that patches another field of the thread
/// has a shadow composed over the server document as it was then, without
/// kinds. The last batch leaves its facts and marks its kinds uncertain, and
/// the next push composes it over the document the batches gave its kinds.
/// Until then no batch is left, but storage reports the shadow doubted, after
/// a reopen too; an open after records the facts written.
#[test]
fn a_shadow_composed_before_the_batches_takes_its_kinds_from_the_next_push() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("mail-attachments-patched").unwrap();
        let key = predicate_index::RecordKey::new(format!("{THREAD}:t-0")).unwrap();
        store(
            &storage,
            &[Shape {
                profile: DOCUMENT_PROFILES[1],
                complete: true,
                record: true,
                attachments: vec![Some(Some("application/pdf"))],
            }],
            None,
        );
        let server = mail_document("server", &[]);
        queue(
            &mut storage,
            vec![predicate_index::OptimisticProjectionMutation::Patch {
                record_key: key.clone(),
                profile: server.profile.clone(),
                partition: server.partition.clone(),
                exact: vec![predicate_index::ExactAttributePatch {
                    attribute: Token::new("owner").unwrap(),
                    values: vec![predicate_index::ExactValue::utf8("patched").unwrap()],
                }],
                integers: Vec::new(),
                sorts: Vec::new(),
            }],
        )
        .await;
        push_server_document(&mut storage).await;
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(mail_document(
                "patched",
                &[]
            )))
        );

        forget_version(&storage);
        ensure(&storage);
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(mail_document(
                "patched",
                &[]
            )))
        );
        assert!(kinds_uncertain(&storage, &key).await);
        assert!(!backfilling(&storage));
        assert_eq!(doubted(&storage), vec![key.clone()]);
        assert_eq!(
            attachment_entry(&storage).as_deref(),
            Some("mail-attachment-facts:1@d")
        );
        assert_eq!(reopen(&storage), Some(Position::Doubted));
        assert_eq!(doubted(&storage), vec![key.clone()]);
        let patched = mail_document("patched", &[AttachmentKind::Pdf]);
        storage
            .put_batch_with_projections(
                Vec::new(),
                vec![ProjectionMutation::Replace(mail_document(
                    "server",
                    &[AttachmentKind::Pdf],
                ))],
            )
            .await
            .unwrap();
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(patched))
        );
        assert!(!kinds_uncertain(&storage, &key).await);
        assert_eq!(doubted(&storage), Vec::new());
        assert_eq!(reopen(&storage), None);
        assert_eq!(
            attachment_entry(&storage).as_deref(),
            Some("mail-attachment-facts:1")
        );
    });
}

/// A push composes a shadow without the aliases settled creates left, so it
/// drops a write still queued under the created thread's local key, which a
/// settlement keeps. The batches write none of a shadow's facts, so they
/// leave what that push left.
#[test]
fn the_batches_leave_a_shadow_s_facts_as_its_last_composition_left_them() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("mail-attachments-alias-push").unwrap();
        let key = predicate_index::RecordKey::new(format!("{THREAD}:t-0")).unwrap();
        store(
            &storage,
            &[Shape {
                profile: DOCUMENT_PROFILES[1],
                complete: true,
                record: true,
                attachments: vec![Some(Some("application/pdf"))],
            }],
            None,
        );
        let alias = cache_core::identity::alias_record(&EntityKey::entity(THREAD, &["t-0"]));
        put_record(
            &storage,
            &EntityKey::entity(THREAD, &["local-0"]),
            alias
                .fields
                .iter()
                .map(|(field, value)| (field.as_str(), value.clone()))
                .collect(),
        );
        let server = mail_document("server", &[]);
        let patch = |record_key: predicate_index::RecordKey,
                     exact: Vec<predicate_index::ExactAttributePatch>,
                     sorts: Vec<predicate_index::IntegerFact>| {
            predicate_index::OptimisticProjectionMutation::Patch {
                record_key,
                profile: server.profile.clone(),
                partition: server.partition.clone(),
                exact,
                integers: Vec::new(),
                sorts,
            }
        };
        // A draft edit still under the local key, then a write under the
        // server's.
        queue(
            &mut storage,
            vec![patch(
                predicate_index::RecordKey::new(format!("{THREAD}:local-0")).unwrap(),
                Vec::new(),
                vec![predicate_index::IntegerFact {
                    attribute: Token::new("updated-at").unwrap(),
                    value: 9,
                }],
            )],
        )
        .await;
        queue(
            &mut storage,
            vec![patch(
                key.clone(),
                vec![predicate_index::ExactAttributePatch {
                    attribute: Token::new("owner").unwrap(),
                    values: vec![predicate_index::ExactValue::utf8("read").unwrap()],
                }],
                Vec::new(),
            )],
        )
        .await;
        forget_version(&storage);
        reopen(&storage);
        push_server_document(&mut storage).await;
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(mail_document(
                "read",
                &[]
            ))),
            "the push dropped the draft edit"
        );
        finish(&storage);
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(mail_document(
                "read",
                &[]
            )))
        );
        assert!(kinds_uncertain(&storage, &key).await);
    });
}

/// A draft queued under the local key with a PDF, and a write under the
/// server's key: a push of the thread with a PNG composes its shadow without
/// the draft, so with the PNG. The batches keep that, and the thread takes
/// no kind-filtered list's membership from the shadow until the next push.
#[test]
fn the_batches_keep_the_kinds_a_push_gave_a_shadow() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("mail-attachments-alias-kinds").unwrap();
        let key = predicate_index::RecordKey::new(format!("{THREAD}:t-0")).unwrap();
        store(
            &storage,
            &[Shape {
                profile: DOCUMENT_PROFILES[1],
                complete: true,
                record: true,
                attachments: vec![Some(Some("application/pdf"))],
            }],
            None,
        );
        let alias = cache_core::identity::alias_record(&EntityKey::entity(THREAD, &["t-0"]));
        put_record(
            &storage,
            &EntityKey::entity(THREAD, &["local-0"]),
            alias
                .fields
                .iter()
                .map(|(field, value)| (field.as_str(), value.clone()))
                .collect(),
        );
        queue(
            &mut storage,
            vec![predicate_index::OptimisticProjectionMutation::Replace(
                thread_document("local-0", "draft", &[AttachmentKind::Pdf]),
            )],
        )
        .await;
        let server = mail_document("server", &[AttachmentKind::Image]);
        queue(
            &mut storage,
            vec![predicate_index::OptimisticProjectionMutation::Patch {
                record_key: key.clone(),
                profile: server.profile.clone(),
                partition: server.partition.clone(),
                exact: vec![predicate_index::ExactAttributePatch {
                    attribute: Token::new("owner").unwrap(),
                    values: vec![predicate_index::ExactValue::utf8("read").unwrap()],
                }],
                integers: Vec::new(),
                sorts: Vec::new(),
            }],
        )
        .await;
        forget_version(&storage);
        reopen(&storage);
        // The thread's PDF became a PNG on the server.
        put_record(
            &storage,
            &attachment_key(0, 0),
            vec![("mimeType", CacheValue::String("image/png".into()))],
        );
        let push = || vec![ProjectionMutation::Replace(server.clone())];
        storage
            .put_batch_with_projections(Vec::new(), push())
            .await
            .unwrap();
        let pushed = Some(OptimisticProjectionState::Complete(mail_document(
            "read",
            &[AttachmentKind::Image],
        )));
        assert_eq!(shadow_state(&storage, &key).await, pushed);
        finish(&storage);
        assert_eq!(shadow_state(&storage, &key).await, pushed);
        assert!(kinds_uncertain(&storage, &key).await);
        storage
            .put_batch_with_projections(Vec::new(), push())
            .await
            .unwrap();
        assert_eq!(shadow_state(&storage, &key).await, pushed);
        assert!(!kinds_uncertain(&storage, &key).await);
    });
}

/// A thread at the attribute limit whose kinds the batches cannot add becomes
/// incomplete; its shadow, composed before over the document without them,
/// stays complete. A PDF page that lists the thread keeps it, as it does an
/// incomplete one, instead of dropping it for lacking the kind.
#[test]
fn a_shadow_over_a_document_the_kinds_take_past_the_limit_keeps_the_server_s_row() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("mail-attachments-limit-shadow").unwrap();
        let key = predicate_index::RecordKey::new(format!("{THREAD}:t-0")).unwrap();
        store(
            &storage,
            &[Shape {
                profile: DOCUMENT_PROFILES[1],
                complete: true,
                record: true,
                attachments: vec![Some(Some("application/pdf"))],
            }],
            None,
        );
        // Owner, server relation and updated-at, then more to the limit.
        let mut full = mail_document("server", &[]);
        full.exact_facts.extend(
            (3..predicate_index::MAX_ATTRIBUTES_PER_DOCUMENT).map(|index| {
                predicate_index::ExactFact {
                    attribute: Token::new(format!("extra-{index}")).unwrap(),
                    value: attachment_value(AttachmentKind::Pdf),
                }
            }),
        );
        full.canonicalize();
        full.validate().unwrap();
        queue(
            &mut storage,
            vec![predicate_index::OptimisticProjectionMutation::Patch {
                record_key: key.clone(),
                profile: full.profile.clone(),
                partition: full.partition.clone(),
                exact: vec![predicate_index::ExactAttributePatch {
                    attribute: Token::new("owner").unwrap(),
                    values: vec![predicate_index::ExactValue::utf8("read").unwrap()],
                }],
                integers: Vec::new(),
                sorts: Vec::new(),
            }],
        )
        .await;
        storage
            .put_batch_with_projections(Vec::new(), vec![ProjectionMutation::Replace(full.clone())])
            .await
            .unwrap();
        forget_version(&storage);
        ensure(&storage);
        assert!(matches!(
            storage
                .load_projection_states(std::slice::from_ref(&key))
                .await
                .unwrap()[0],
            Some(ProjectionState::Incomplete {
                kind: ProjectionIncompleteKind::Missing,
                ..
            })
        ));
        assert!(matches!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(_))
        ));
        let query = attachment_query(AttachmentKind::Pdf);
        let reconciliation = storage
            .reconcile_predicate_index(
                &query,
                &[
                    cache_core::predicate::reconciliation::PredicateBaselineEntry {
                        record_key: key.clone(),
                        sort_value: 1,
                    },
                ],
            )
            .await
            .unwrap();
        assert_eq!(reconciliation.keys, vec![key.clone()]);
        assert_eq!(reconciliation.retained_keys, vec![key]);
        assert_eq!(
            storage.query_predicate_index(&query).await.unwrap(),
            PredicateQueryResult::Incomplete
        );
    });
}

/// A Mail query for threads with `kind`, as the Soup filter compiles one.
fn attachment_query(kind: AttachmentKind) -> ValidatedIndexQuery {
    ValidatedIndexQuery::new(predicate_index::IndexQuery {
        profile: Profile::new(Token::new(DOCUMENT_PROFILES[1]).unwrap()),
        partitions: vec![predicate_index::PartitionPredicate {
            partition: Token::new(item_filter_index::mail::PARTITION).unwrap(),
            predicate: PredicateExpr::Exact {
                attribute: Token::new(ATTACHMENT_ATTRIBUTE).unwrap(),
                value: attachment_value(kind),
            },
        }],
        sort_attribute: Token::new("updated-at").unwrap(),
        sort_direction: SortDirection::Desc,
        tie_break_direction: SortDirection::Desc,
        limit: 50,
        sort_key: None,
    })
    .unwrap()
}

/// Whether the shadow of `key` holds its kinds as uncertain.
async fn kinds_uncertain(storage: &TursoStorage, key: &predicate_index::RecordKey) -> bool {
    storage
        .load_optimistic_projections(std::slice::from_ref(key))
        .await
        .unwrap()
        .remove(0)
        .is_some_and(|shadow| {
            shadow
                .uncertainty
                .affects(&Token::new(ATTACHMENT_ATTRIBUTE).unwrap())
        })
}

/// A push of thread 0's server document, without attachment kinds.
async fn push_server_document(storage: &mut TursoStorage) {
    storage
        .put_batch_with_projections(
            Vec::new(),
            vec![ProjectionMutation::Replace(mail_document("server", &[]))],
        )
        .await
        .unwrap();
}

/// A document already holding the most distinct attributes a document may
/// have cannot take the fact: it becomes incomplete, as a fresh projection
/// makes it, instead of a document every later load refuses.
#[test]
fn a_document_at_the_attribute_limit_becomes_incomplete() {
    let shape = Shape {
        profile: DOCUMENT_PROFILES[1],
        complete: true,
        record: true,
        attachments: vec![Some(Some("application/pdf"))],
    };
    block_on(async {
        let storage = TursoStorage::open_in_memory("mail-attachments-limit").unwrap();
        let shapes = [shape.clone(), shape];
        store(&storage, &shapes, None);
        // One attribute of its own: document 1 reaches the limit, 2 stays one
        // below it.
        let limit = predicate_index::MAX_ATTRIBUTES_PER_DOCUMENT;
        for (document_id, extra) in [(1, limit - 1), (2, limit - 2)] {
            for index in 0..extra {
                raw_execute(
                    &storage,
                    "INSERT INTO exact_facts (document_id, attribute, value) VALUES (?1, ?2, X'01')",
                    vec![Value::from_i64(document_id), text(&format!("prop-{index}"))],
                );
            }
        }
        forget_version(&storage);
        ensure(&storage);

        let pdf = attachment_value(AttachmentKind::Pdf).as_bytes().to_vec();
        assert_eq!(facts(&storage, "exact_facts"), vec![(2, pdf)]);
        let keys = [0, 1]
            .map(|index| predicate_index::RecordKey::new(format!("{THREAD}:t-{index}")).unwrap());
        let states = storage.load_projection_states(&keys).await.unwrap();
        assert!(matches!(
            states[0],
            Some(ProjectionState::Incomplete {
                kind: ProjectionIncompleteKind::Missing,
                ..
            })
        ));
        assert!(matches!(states[1], Some(ProjectionState::Complete(_))));
    });
}

/// The open-time cost of the step on caches of `threads` Mail threads with
/// one to three attachments each, at N and 2N. Not a regular test: run in
/// release with `--ignored --nocapture`.
#[test]
#[ignore = "a measurement: run in release with --ignored --nocapture"]
fn open_cost_at_n_and_2n() {
    // The bench generator's p90 cache holds 15,000 Mail threads and its p50
    // cache 600 (`cache-bench`'s `dataset.rs`).
    let sizes = std::env::var_os("MAIL_ATTACHMENT_THREADS").map_or_else(
        || vec![15_000, 30_000],
        |sizes| {
            sizes
                .to_str()
                .unwrap()
                .split(',')
                .map(|size| size.parse().unwrap())
                .collect()
        },
    );
    for threads in sizes {
        let shapes = (0..threads)
            .map(|index| Shape {
                profile: DOCUMENT_PROFILES[1],
                complete: true,
                record: true,
                attachments: (0..=index % 3)
                    .map(|attachment| {
                        Some(Some(MIME_TYPES[(index + attachment) % MIME_TYPES.len()]))
                    })
                    .collect(),
            })
            .collect::<Vec<_>>();
        let storage = TursoStorage::open_in_memory("mail-attachments-cost").unwrap();
        let started = std::time::Instant::now();
        store(&storage, &shapes, None);
        let stored = started.elapsed();
        forget_version(&storage);
        for row in driver::query(
            &storage.connection(),
            "EXPLAIN QUERY PLAN SELECT id, record_key FROM index_documents WHERE profile = ?1 AND partition = ?2 AND state = 0 AND id > ?3 ORDER BY id LIMIT ?4",
            vec![
                text(DOCUMENT_PROFILES[1]),
                text("email"),
                Value::from_i64(0),
                Value::from_i64(BATCH_SIZE as i64),
            ],
        )
        .unwrap()
        {
            println!("plan: {row:?}");
        }
        let started = std::time::Instant::now();
        reopen(&storage);
        let open = started.elapsed();
        let (batches, backfill, slowest) = timed_batches(&storage);
        let facts = facts(&storage, "exact_facts").len();
        let started = std::time::Instant::now();
        ensure(&storage);
        let again = started.elapsed();
        println!(
            "threads={threads} facts={facts} store_ms={:.1} first_open_ms={:.3} batches={batches} backfill_ms={backfill:.1} slowest_batch_ms={slowest:.2} later_open_ms={:.3}",
            stored.as_secs_f64() * 1000.0,
            open.as_secs_f64() * 1000.0,
            again.as_secs_f64() * 1000.0
        );
    }
}

/// The open's queue step, the batches and the read of the shadows they
/// doubt, with no queued Mail writes, then N and 2N
/// (`MAIL_ATTACHMENT_QUEUED`, default 250 and 500), on a cache of the bench
/// p90 cache's 15,000 threads. Each write replaces one thread's document, and
/// a push of every queued thread composes its shadow: the most an open and the
/// batches do per queued write. Not a regular test: run in release with
/// `--ignored --nocapture`.
#[test]
#[ignore = "a measurement: run in release with --ignored --nocapture"]
fn queue_cost_at_n_and_2n() {
    let sizes = std::env::var_os("MAIL_ATTACHMENT_QUEUED").map_or_else(
        || vec![0, 250, 500],
        |sizes| {
            sizes
                .to_str()
                .unwrap()
                .split(',')
                .map(|size| size.parse().unwrap())
                .collect()
        },
    );
    let shapes = (0..15_000)
        .map(|index| Shape {
            profile: DOCUMENT_PROFILES[1],
            complete: true,
            record: true,
            attachments: (0..=index % 3)
                .map(|attachment| Some(Some(MIME_TYPES[(index + attachment) % MIME_TYPES.len()])))
                .collect(),
        })
        .collect::<Vec<_>>();
    for queued in sizes {
        block_on(async {
            let mut storage = TursoStorage::open_in_memory("mail-attachments-queue-cost").unwrap();
            store(&storage, &shapes, None);
            let thread = |index: usize| format!("t-{index}");
            for index in 0..queued {
                queue(
                    &mut storage,
                    vec![predicate_index::OptimisticProjectionMutation::Replace(
                        thread_document(&thread(index), "queued", &[]),
                    )],
                )
                .await;
            }
            storage
                .put_batch_with_projections(
                    Vec::new(),
                    (0..queued)
                        .map(|index| {
                            ProjectionMutation::Replace(thread_document(
                                &thread(index),
                                "server",
                                &[],
                            ))
                        })
                        .collect(),
                )
                .await
                .unwrap();
            forget_version(&storage);
            let started = std::time::Instant::now();
            reopen(&storage);
            let open = started.elapsed().as_secs_f64() * 1000.0;
            let (mut batches, mut documents, mut shadows, mut marked) = (0, 0.0, 0.0, 0);
            while storage.attachment_facts_pending() {
                let started = std::time::Instant::now();
                let step = storage.write_attachment_facts().unwrap();
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                batches += 1;
                if step.done {
                    shadows = ms;
                    marked = step.documents;
                } else {
                    documents += ms;
                }
            }
            let started = std::time::Instant::now();
            let doubted = doubted(&storage).len();
            let doubted_ms = started.elapsed().as_secs_f64() * 1000.0;
            println!(
                "queued={queued} first_open_ms={open:.2} batches={batches} documents_ms={documents:.1} shadow_batch_ms={shadows:.2} marked={marked} doubted={doubted} doubted_read_ms={doubted_ms:.2}"
            );
        });
    }
}

/// Every batch left, timed: how many, their total and the slowest, in ms.
fn timed_batches(storage: &TursoStorage) -> (usize, f64, f64) {
    let (mut batches, mut total, mut slowest) = (0, 0.0, 0.0_f64);
    while storage.attachment_facts_pending() {
        let started = std::time::Instant::now();
        storage.write_attachment_facts().unwrap();
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        batches += 1;
        total += ms;
        slowest = slowest.max(ms);
    }
    (batches, total, slowest)
}

/// The open and the batches on a retained cache-bench database
/// (`MAIL_ATTACHMENT_DB`, a storage-13 file such as the bench p90 cache), on
/// disk: the first open of a copy, then every batch; the next open, which
/// finds the facts written; and an open after the version is forgotten, with
/// its batches, with the file warm. Not a regular test: run in release with
/// `--ignored --nocapture`.
#[test]
#[ignore = "needs MAIL_ATTACHMENT_DB=<a cache-bench database>; run in release with --ignored --nocapture"]
fn open_cost_on_a_retained_cache() {
    let Some(source) = std::env::var_os("MAIL_ATTACHMENT_DB").map(std::path::PathBuf::from) else {
        return;
    };
    let directory = tempfile::tempdir_in(source.parent().unwrap()).unwrap();
    let copy = directory.path().join("copy.turso");
    for suffix in COMPANION_SUFFIXES {
        let from = companion_path(&source, suffix);
        if from.exists() {
            std::fs::copy(from, companion_path(&copy, suffix)).unwrap();
        }
    }
    let open = || {
        let started = std::time::Instant::now();
        let storage = TursoFileDatabase::new(&copy)
            .unwrap()
            .open("cache-bench")
            .unwrap();
        (storage, started.elapsed().as_secs_f64() * 1000.0)
    };
    let (storage, first) = open();
    let (batches, backfill, slowest) = timed_batches(&storage);
    let count = |sql: &'static str| {
        required_i64(
            &driver::query(&storage.connection(), sql, vec![]).unwrap()[0],
            0,
        )
        .unwrap()
    };
    let threads =
        count("SELECT count(*) FROM index_documents WHERE partition = 'email' AND state = 0");
    let attachments =
        count("SELECT count(*) FROM records WHERE __typename = 'GraphqlSoupEmailAttachment'");
    let facts = facts(&storage, "exact_facts").len();
    storage.try_close().unwrap();
    let (storage, plain) = open();
    forget_version(&storage);
    storage.try_close().unwrap();
    let (storage, warm) = open();
    let (_, warm_backfill, warm_slowest) = timed_batches(&storage);
    storage.try_close().unwrap();
    let (storage, plain_again) = open();
    storage.try_close().unwrap();
    println!(
        "documents={threads} attachment_records={attachments} facts={facts} first_open_ms={first:.1} batches={batches} backfill_ms={backfill:.1} slowest_batch_ms={slowest:.2} open_ms={plain:.1} warm_open_ms={warm:.1} warm_backfill_ms={warm_backfill:.1} warm_slowest_batch_ms={warm_slowest:.2} open_again_ms={plain_again:.1}"
    );
}

/// A Mail document of thread `t-0` with `owner` as a fact of its own and these
/// attachment kinds.
fn mail_document(owner: &str, kinds: &[AttachmentKind]) -> predicate_index::IndexDocument {
    thread_document("t-0", owner, kinds)
}

fn thread_document(
    thread: &str,
    owner: &str,
    kinds: &[AttachmentKind],
) -> predicate_index::IndexDocument {
    let mut document = authoritative_projection(&format!("{THREAD}:{thread}"), owner);
    document.profile = Profile::new(Token::new(DOCUMENT_PROFILES[1]).unwrap());
    document.partition = Token::new(item_filter_index::mail::PARTITION).unwrap();
    document
        .exact_facts
        .extend(kinds.iter().map(|kind| predicate_index::ExactFact {
            attribute: Token::new(ATTACHMENT_ATTRIBUTE).unwrap(),
            value: attachment_value(*kind),
        }));
    document.canonicalize();
    document
}

async fn shadow_state(
    storage: &TursoStorage,
    key: &predicate_index::RecordKey,
) -> Option<OptimisticProjectionState> {
    storage
        .load_optimistic_projections(std::slice::from_ref(key))
        .await
        .unwrap()
        .remove(0)
        .map(|shadow| shadow.state)
}

/// The Mail documents the queued writes hold.
fn queued_documents(storage: &TursoStorage) -> Vec<predicate_index::IndexDocument> {
    queued_documents_in(&storage.connection())
}

/// The Mail documents the queued writes on `connection` hold.
fn queued_documents_in(connection: &Db) -> Vec<predicate_index::IndexDocument> {
    driver::query(
        connection,
        "SELECT optimistic_data_json FROM optimistic_layers ORDER BY mutation_id",
        Vec::new(),
    )
    .unwrap()
    .iter()
    .flat_map(|row| {
        cache_core::queue::decode_optimistic_source(&required_text(row, 0).unwrap())
            .unwrap()
            .projection_mutations
    })
    .filter_map(|mutation| match mutation {
        predicate_index::OptimisticProjectionMutation::Replace(document) => Some(document),
        _ => None,
    })
    .collect()
}

/// Queues one write holding these Mail documents, as a build without the
/// facts did, and opens the cache with this build, which writes every batch.
async fn queue_and_open(
    storage: &mut TursoStorage,
    documents: Vec<predicate_index::IndexDocument>,
) {
    queue(
        storage,
        documents
            .into_iter()
            .map(predicate_index::OptimisticProjectionMutation::Replace)
            .collect(),
    )
    .await;
    forget_version(storage);
    ensure(storage);
}

/// Queues one write with these projection mutations.
async fn queue(
    storage: &mut TursoStorage,
    projection_mutations: Vec<predicate_index::OptimisticProjectionMutation>,
) {
    let mut mutation = queued("Draft");
    mutation.optimistic.optimistic_data_json =
        cache_core::queue::encode_optimistic_source(&cache_core::queue::OptimisticSource {
            client_metadata: None,
            identity_bindings: Vec::new(),
            mutation_data: serde_json::json!({}),
            link_patches: Vec::new(),
            task_dependency_recipe: None,
            revalidations: Vec::new(),
            projection_mutations,
            uncertain_calendar_event_keys: Vec::new(),
        });
    storage.enqueue_mutation(mutation).await.unwrap();
}

/// A later save of a created draft can still name the thread's local key,
/// which the create's settlement made an alias of the server's: the rewrite
/// reads the thread through it. A document with kinds of its own keeps them,
/// whatever the records the cache holds name, as does one whose thread the
/// cache does not hold; one the facts would take over the attribute limit
/// stays as it is, since replay validates it.
#[test]
fn the_queue_rewrite_follows_aliases_and_keeps_what_it_cannot_improve() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("mail-attachments-queue-edges").unwrap();
        store(
            &storage,
            &[Shape {
                profile: DOCUMENT_PROFILES[1],
                complete: true,
                record: true,
                attachments: vec![Some(Some("application/pdf"))],
            }],
            None,
        );
        let alias = cache_core::identity::alias_record(&EntityKey::entity(THREAD, &["t-0"]));
        put_record(
            &storage,
            &EntityKey::entity(THREAD, &["local-0"]),
            alias
                .fields
                .iter()
                .map(|(field, value)| (field.as_str(), value.clone()))
                .collect(),
        );
        // Three attributes of its own (owner, server relation, updated-at)
        // and enough more to reach the limit.
        let missing = thread_document("t-missing", "queued", &[]);
        let own = thread_document("t-0", "own", &[AttachmentKind::Image]);
        let mut full = thread_document("t-0", "queued", &[]);
        let attributes = 3;
        full.exact_facts.extend(
            (attributes..predicate_index::MAX_ATTRIBUTES_PER_DOCUMENT).map(|index| {
                predicate_index::ExactFact {
                    attribute: Token::new(format!("extra-{index}")).unwrap(),
                    value: attachment_value(AttachmentKind::Pdf),
                }
            }),
        );
        full.canonicalize();
        full.validate().unwrap();
        queue_and_open(
            &mut storage,
            vec![
                thread_document("local-0", "queued", &[]),
                missing.clone(),
                own.clone(),
                full.clone(),
            ],
        )
        .await;
        assert_eq!(
            queued_documents(&storage),
            vec![
                thread_document("local-0", "queued", &[AttachmentKind::Pdf]),
                missing,
                own,
                full,
            ]
        );
    });
}

/// A write queued by a build without the facts holds a Mail document with
/// none, and each push composes the thread's shadow from it again. The open
/// gives it the thread's kinds, so the shadow keeps them through a push
/// and over an incomplete server document.
#[test]
fn a_write_queued_before_the_facts_gets_them_first() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("mail-attachments-queued").unwrap();
        let key = predicate_index::RecordKey::new(format!("{THREAD}:t-0")).unwrap();
        store(
            &storage,
            &[Shape {
                profile: DOCUMENT_PROFILES[1],
                complete: true,
                record: true,
                attachments: vec![Some(Some("application/pdf"))],
            }],
            None,
        );
        queue_and_open(&mut storage, vec![mail_document("queued", &[])]).await;
        let queued = mail_document("queued", &[AttachmentKind::Pdf]);
        assert_eq!(queued_documents(&storage), vec![queued.clone()]);

        // A push composes the shadow from the queued document.
        storage
            .put_batch_with_projections(
                Vec::new(),
                vec![ProjectionMutation::Replace(mail_document(
                    "server",
                    &[AttachmentKind::Pdf],
                ))],
            )
            .await
            .unwrap();
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(queued.clone()))
        );
        // So does one that leaves the server document incomplete.
        storage
            .put_batch_with_projections(
                Vec::new(),
                vec![ProjectionMutation::MarkIncomplete {
                    record_key: key.clone(),
                    profile: queued.profile.clone(),
                    partition: queued.partition.clone(),
                    kind: ProjectionIncompleteKind::Dirty,
                }],
            )
            .await
            .unwrap();
        assert_eq!(
            shadow_state(&storage, &key).await,
            Some(OptimisticProjectionState::Complete(queued))
        );
    });
}
