//! Attachment facts of Mail threads (`mail-attachment`). The Mail projection
//! writes them from a thread's attachment records; a cache written before they
//! existed gets them here, from the records it already holds, so the Mail lists
//! an attachment kind filters answer locally with its other facts and its
//! records and queued mutations stay.
//!
//! The open writes only the queued writes' (bounded by the queue): the rest
//! reads the whole cache, too long to hold the first read back. The host
//! writes them between requests instead, one bounded batch per transaction
//! ([`step`]), and until the last batch the storage reports the attribute as
//! backfilling, so hosts answer the lists that read it from the server, as
//! before the facts existed. `derived_sorts`
//! records where the batches stand in its versioned list, so a later open
//! resumes there; a build without the facts drops the entry, and the next
//! open of this build starts over.
//!
//! The batches go in this order. The queued writes' Mail documents come
//! first, in the open, before an engine loads the queue: each later push for a
//! thread composes its shadow from them again, and an engine composes shadows
//! from the copy of the queue it loaded. Then the authoritative documents. A
//! document the projection writes meanwhile has its facts already, so these
//! batches need only reach the ones stored before, whose ids do not change.
//! Last, every complete Mail shadow has its kinds marked uncertain
//! ([`doubt_mail_shadow_kinds`]): one composed before then may lack them or
//! hold stale ones, and its next composition gives it the right ones. Until
//! no marked shadow is left ([`Position::Doubted`]), the lists that read the
//! kinds still read the server, and a first page decides a marked shadow's
//! thread from its stored document.
//!
//! A batch gives an authoritative document the kinds its thread record names
//! in place of any it held. A build without the facts stores a thread's new
//! attachments without rewriting its kinds, so after a rollback a document can
//! hold kinds its thread no longer has. One whose record the cache does not
//! hold, or holds without its attachments, keeps what it has. A shadow
//! composed after the batches takes the kinds of what it is composed from: a
//! queued document keeps the kinds it was written with (one may hold kinds of
//! a draft's own attachments) until the write settles, as any field of a
//! pending write does.
//!
//! The rule is the projection's (`soup_filter_cache_adapter`'s Mail module): a
//! thread's `attachments` field names its attachment records, and each record's
//! `mimeType` gives the kinds `item_filter_index::mail::attachment_kinds`
//! reads. A record the cache does not hold, or holds without a type, gives none.

use super::*;
use crate::sql::Sql;
use cache_core::identity;
use cache_core::queue::{decode_optimistic_source, encode_optimistic_source};
use cache_core::value::CacheValue;
use derived_sorts::AUTHORITATIVE;
use item_filter_index::mail;
use predicate_index::{ExactFact, IndexDocument, OptimisticProjectionMutation};

/// Threads read per batch. Each batch holds the engine while it runs: on the
/// bench p90 cache the slowest batch took 170 to 214 ms at 256 threads and
/// 71 to 82 ms at 64, for about 5% more time in all.
pub(super) const BATCH_SIZE: usize = 64;
/// Attachment records decoded at a time; only their types are kept.
const ATTACHMENT_BATCH_SIZE: usize = 512;
/// Facts written per statement.
const INSERT_BATCH_SIZE: usize = 128;

/// The batch the backfill writes next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Position {
    /// The Mail documents queued writes hold, written in the open.
    Queue,
    /// Complete authoritative documents of `mail::DOCUMENT_PROFILES[profile]`
    /// with ids after `after`.
    Documents { profile: usize, after: i64 },
    /// The Mail shadows, whose kinds become uncertain.
    Shadows,
    /// Every batch written, while a Mail shadow the last one marked is left:
    /// the thread's next composition replaces it ([`doubted`]).
    Doubted,
}

/// Where the batches stand, from `position`, the one the open read
/// (`derived_sorts::ensure_version`), once it has written the queued writes'
/// batch.
/// That batch goes in the open, before an engine loads the queue, so no
/// engine holds a queued layer a batch rewrites. An open that finds no
/// marked shadow left records the facts written.
pub(super) fn open(
    connection: &Db,
    position: Option<Position>,
) -> Result<Option<Position>, TursoStorageError> {
    match position {
        // The queued writes' batch rewrites their optimistic layers, which a
        // crash must not take back, as a tier's rewrite in `schema_store`.
        Some(Position::Queue) => {
            driver::write_transaction(connection, driver::Durability::Durable, || {
                let step = step(connection, Position::Queue)?;
                derived_sorts::save_attachment_position(connection, step.next)?;
                Ok(step.next)
            })
        }
        Some(Position::Doubted) if doubted(connection)?.is_empty() => {
            driver::write_transaction(connection, driver::Durability::Cache, || {
                derived_sorts::save_attachment_position(connection, None)
            })?;
            Ok(None)
        }
        position => Ok(position),
    }
}

impl Position {
    /// `a`, the profile's index and the id, dot-separated, `s` for the
    /// shadows, or `d` while shadows they marked are left; the queue is never
    /// recorded, since the backfill starts there.
    pub(super) fn encode(self) -> String {
        match self {
            Self::Queue => String::new(),
            Self::Documents { profile, after } => format!("a.{profile}.{after}"),
            Self::Shadows => "s".to_owned(),
            Self::Doubted => "d".to_owned(),
        }
    }

    /// The position [`Self::encode`] wrote, or `None` for anything else.
    pub(super) fn decode(encoded: &str) -> Option<Self> {
        match encoded {
            "s" => return Some(Self::Shadows),
            "d" => return Some(Self::Doubted),
            _ => {}
        }
        let mut parts = encoded.split('.');
        if parts.next()? != "a" {
            return None;
        }
        let profile = parts.next()?.parse().ok()?;
        let after = parts.next()?.parse().ok()?;
        (parts.next().is_none() && profile < mail::DOCUMENT_PROFILES.len() && after >= 0)
            .then_some(Self::Documents { profile, after })
    }
}

/// What one batch did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Step {
    /// The batch after it: `None` once the facts are written, or
    /// [`Position::Doubted`] while shadows the last batch marked are left.
    pub(super) next: Option<Position>,
    /// The Mail documents it read, or the Mail shadows it marked.
    pub(super) documents: u64,
}

/// Writes one batch at `position`, inside the caller's write transaction:
/// the queued writes' Mail documents (in the open, [`open`]), up to
/// [`BATCH_SIZE`] complete authoritative Mail documents of one profile, or
/// the Mail shadows. A document's facts, from its thread record, replace its
/// own; one they take past the attribute limit becomes incomplete. The
/// shadows go last, and only their kinds' certainty changes. At
/// [`Position::Doubted`] it writes nothing, and reports whether a shadow it
/// marked is left.
pub(super) fn step(connection: &Db, position: Position) -> Result<Step, TursoStorageError> {
    let (profile, after) = match position {
        Position::Queue => {
            conform_queue(connection)?;
            return Ok(Step {
                next: Some(Position::Documents {
                    profile: 0,
                    after: 0,
                }),
                documents: 0,
            });
        }
        Position::Shadows => {
            let marked = doubt_mail_shadow_kinds(connection)?;
            return Ok(Step {
                next: (marked > 0).then_some(Position::Doubted),
                documents: marked,
            });
        }
        Position::Doubted => {
            return Ok(Step {
                next: (!doubted(connection)?.is_empty()).then_some(Position::Doubted),
                documents: 0,
            });
        }
        Position::Documents { profile, after } => (profile, after),
    };
    let name = mail::DOCUMENT_PROFILES.get(profile).ok_or_else(invariant)?;
    let (documents, last) = backfill_batch(connection, name, after)?;
    let next = match last {
        Some(last) if documents == BATCH_SIZE => Some(Position::Documents {
            profile,
            after: last,
        }),
        _ if profile + 1 < mail::DOCUMENT_PROFILES.len() => Some(Position::Documents {
            profile: profile + 1,
            after: 0,
        }),
        _ => Some(Position::Shadows),
    };
    Ok(Step {
        next,
        documents: u64::try_from(documents).map_err(|_| invariant())?,
    })
}

/// Gives the Mail documents of queued writes their threads' attachment facts.
/// Each later push for a thread composes its shadow from them again, and a
/// write queued by a build without the facts holds none. Only such a document
/// changes: one with kinds of its own was written by a build with the facts
/// (before a rollback), and the records the cache holds may name fewer. One
/// whose thread the cache does not hold, or that the facts would take over
/// the attribute limit, stays as it is too: replay validates the payload.
fn conform_queue(connection: &Db) -> Result<(), TursoStorageError> {
    let layer_update =
        "UPDATE optimistic_layers SET optimistic_data_json = ?2 WHERE mutation_id = ?1";
    for row in driver::query(connection, QUEUE_SELECT, Vec::new())? {
        let row = parse_queue_row(&row)?;
        let layer = row.optimistic.ok_or_else(invariant)?;
        let mut source =
            decode_optimistic_source(&layer.optimistic_data_json).map_err(|_| invariant())?;
        let mut changed = false;
        for mutation in &mut source.projection_mutations {
            let OptimisticProjectionMutation::Replace(document) = mutation else {
                continue;
            };
            if !is_mail(document)
                || document
                    .exact_facts
                    .iter()
                    .any(|fact| fact.attribute.as_str() == mail::ATTACHMENT_ATTRIBUTE)
            {
                continue;
            }
            let Some(thread) = thread_record(connection, document)? else {
                continue;
            };
            let mut conformed = document.clone();
            conformed.exact_facts.extend(
                kinds_of(connection, &[Some(thread)])?
                    .into_iter()
                    .flatten()
                    .map(|kind| ExactFact {
                        attribute: mail::token(mail::ATTACHMENT_ATTRIBUTE),
                        value: mail::attachment_value(kind),
                    }),
            );
            conformed.canonicalize();
            if conformed != *document && conformed.validate().is_ok() {
                *document = conformed;
                changed = true;
            }
        }
        if !changed {
            continue;
        }
        require_changed(
            driver::execute(
                connection,
                layer_update,
                vec![
                    Value::from_i64(mutation_id_to_sql(row.id)?),
                    text(&encode_optimistic_source(&source)),
                ],
            )?,
            1,
        )?;
    }
    Ok(())
}

/// Marks the kinds of every complete Mail shadow uncertain; returns how many
/// there were. A shadow composed before the facts, or while the batches ran,
/// may have been composed over a document without its kinds, and which
/// composition wrote it last is not stored: a push composes a shadow without
/// the aliases settled creates left, a settlement with them, and the two can
/// give it different kinds. So the batch writes no kinds and changes no other
/// fact. The thread's next composition, over documents that have their kinds,
/// replaces the shadow and its uncertainty. Until none is left ([`doubted`]),
/// the lists filtered by kind read the server, as before the facts existed,
/// and a first page decides the thread from its stored document
/// (`soup_filter_cache_adapter`'s Mail reconciliation). Shadows exist only
/// for keys queued writes name, so the queue bounds them.
fn doubt_mail_shadow_kinds(connection: &Db) -> Result<u64, TursoStorageError> {
    let mut parameters = vec![
        text(mail::PARTITION),
        Value::from_i64(OptimisticIndexDocumentState::Complete as i64),
    ];
    parameters.extend(mail::DOCUMENT_PROFILES.iter().map(|profile| text(profile)));
    let shadows = driver::query(
        connection,
        &crate::sql!(
            "SELECT id FROM optimistic_index_documents WHERE partition = ?1 AND state = ?2 AND profile IN ({profiles})",
            profiles = derived_sorts::placeholders(3, mail::DOCUMENT_PROFILES.len())
        ),
        parameters,
    )?
    .iter()
    .map(|row| required_i64(row, 0))
    .collect::<Result<Vec<_>, _>>()?;
    // A shadow uncertain of every attribute but some lists those it is
    // certain of; any other lists those it is uncertain of.
    let certain = format!(
        "{UNCERTAINTY_CERTAIN_V1_PREFIX}{}",
        mail::ATTACHMENT_ATTRIBUTE
    );
    let mut forget_certainty = driver::prepare(
        connection,
        "DELETE FROM optimistic_uncertain_attributes WHERE document_id = ?1 AND attribute = ?2",
    )?;
    let mut doubt = driver::prepare(
        connection,
        "INSERT INTO optimistic_uncertain_attributes (document_id, attribute) SELECT ?1, ?2 WHERE NOT EXISTS (SELECT 1 FROM optimistic_uncertain_attributes WHERE document_id = ?1 AND attribute IN (?2, ?3))",
    )?;
    for id in &shadows {
        driver::execute_prepared(
            &mut forget_certainty,
            vec![Value::from_i64(*id), text(&certain)],
        )?;
        driver::execute_prepared(
            &mut doubt,
            vec![
                Value::from_i64(*id),
                text(mail::ATTACHMENT_ATTRIBUTE),
                text(UNCERTAINTY_ALL_V1),
            ],
        )?;
    }
    u64::try_from(shadows.len()).map_err(|_| invariant())
}

/// The keys of the complete Mail shadows uncertain of their kinds: those
/// [`doubt_mail_shadow_kinds`] marked that no composition has replaced since,
/// and any a composition left so. The queue bounds them, as it does the
/// shadows.
pub(super) fn doubted(connection: &Db) -> Result<Vec<PredicateRecordKey>, TursoStorageError> {
    let mut parameters = vec![
        text(mail::PARTITION),
        Value::from_i64(OptimisticIndexDocumentState::Complete as i64),
    ];
    parameters.extend(mail::DOCUMENT_PROFILES.iter().map(|profile| text(profile)));
    let rows = driver::query(
        connection,
        &crate::sql!(
            "SELECT d.id, d.record_key, u.attribute FROM optimistic_index_documents AS d JOIN optimistic_uncertain_attributes AS u ON u.document_id = d.id WHERE d.partition = ?1 AND d.state = ?2 AND d.profile IN ({profiles}) ORDER BY d.id",
            profiles = derived_sorts::placeholders(3, mail::DOCUMENT_PROFILES.len())
        ),
        parameters,
    )?;
    let mut shadows: BTreeMap<i64, (String, Vec<String>)> = BTreeMap::new();
    for row in &rows {
        let (_, attributes) = shadows
            .entry(required_i64(row, 0)?)
            .or_insert((required_text(row, 1)?, Vec::new()));
        attributes.push(required_text(row, 2)?);
    }
    let kinds = Token::new(mail::ATTACHMENT_ATTRIBUTE).map_err(|_| invariant())?;
    let mut doubted = Vec::new();
    for (key, attributes) in shadows.into_values() {
        if parse_optimistic_uncertainty(attributes)?.affects(&kinds) {
            doubted.push(PredicateRecordKey::new(key).map_err(|_| invariant())?);
        }
    }
    Ok(doubted)
}

/// The thread record `document` names, through the aliases a settled create
/// leaves at the local key later writes may still name; none when the cache
/// does not hold it.
fn thread_record(
    connection: &Db,
    document: &IndexDocument,
) -> Result<Option<Record>, TursoStorageError> {
    let mut key = EntityKey(document.record_key.as_str().to_owned().into());
    for _ in 0..=identity::MAX_ALIAS_CHAIN_DEPTH {
        let Some(record) = record_batch::read(connection, &[RecordKey::from_entity(&key)?])?
            .into_iter()
            .flatten()
            .next()
        else {
            return Ok(None);
        };
        match identity::alias_target(&record) {
            Some(target) => key = target.clone(),
            None => return Ok(Some(record)),
        }
    }
    Ok(None)
}

fn is_mail(document: &IndexDocument) -> bool {
    mail::DOCUMENT_PROFILES.contains(&document.profile.token().as_str())
        && document.partition.as_str() == mail::PARTITION
}

/// The attachment kinds of each of `threads`: none for a thread the cache
/// does not hold.
fn kinds_of(
    connection: &Db,
    threads: &[Option<Record>],
) -> Result<Vec<Vec<mail::AttachmentKind>>, TursoStorageError> {
    let keys = threads
        .iter()
        .map(|thread| thread.as_ref().map(attachment_keys).unwrap_or_default())
        .collect::<Vec<_>>();
    let mime_types = mime_types(connection, keys.iter().flatten().cloned().collect())?;
    Ok(keys
        .iter()
        .map(|keys| {
            mail::attachment_kinds(
                keys.iter()
                    .filter_map(|key| mime_types.get(key).map(String::as_str)),
            )
        })
        .collect())
}

/// Writes the facts of up to [`BATCH_SIZE`] complete authoritative
/// `profile` documents with ids after `after`, in place of those of each
/// whose thread record names its attachments, and returns how many it read
/// and the last id.
fn backfill_batch(
    connection: &Db,
    profile: &str,
    after: i64,
) -> Result<(usize, Option<i64>), TursoStorageError> {
    let tables = &AUTHORITATIVE;
    let (documents, exact) = (tables.documents, tables.exact);
    // Seeks the scope index (profile, partition, state, id). The thread
    // records are then read by their primary key: joining them in this
    // statement let the planner scan every thread record for each batch.
    let rows = driver::query(
        connection,
        &crate::sql!(
            "SELECT id, record_key FROM {documents} WHERE profile = ?1 AND partition = ?2 AND state = 0 AND id > ?3 ORDER BY id LIMIT ?4",
            documents
        ),
        vec![
            text(profile),
            text(mail::PARTITION),
            Value::from_i64(after),
            Value::from_i64(i64::try_from(BATCH_SIZE).map_err(|_| invariant())?),
        ],
    )?;
    let mut document_ids = Vec::with_capacity(rows.len());
    let mut thread_keys = Vec::with_capacity(rows.len());
    for row in &rows {
        document_ids.push(required_i64(row, 0)?);
        let key = EntityKey(required_text(row, 1)?.into());
        thread_keys.push(RecordKey::from_entity(&key)?);
    }
    let threads = record_batch::read(connection, &thread_keys)?;
    let rewritten = document_ids
        .iter()
        .zip(&threads)
        .filter(|(_, thread)| thread.as_ref().is_some_and(names_attachments))
        .map(|(document_id, _)| *document_id)
        .collect::<Vec<_>>();
    delete(connection, exact, &rewritten)?;
    let kinds = kinds_of(connection, &threads)?;
    let facts = document_ids
        .iter()
        .zip(kinds)
        .flat_map(|(document_id, kinds)| kinds.into_iter().map(move |kind| (*document_id, kind)))
        .collect::<Vec<_>>();
    insert(connection, exact, &facts)?;
    let with_facts = facts
        .iter()
        .map(|(document_id, _)| *document_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    derived_sorts::mark_over_limit_incomplete(
        connection,
        tables,
        exact,
        mail::ATTACHMENT_ATTRIBUTE,
        Some(&with_facts),
    )?;
    Ok((rows.len(), document_ids.last().copied()))
}

/// The type of each of these attachment records the cache holds with one.
fn mime_types(
    connection: &Db,
    keys: BTreeSet<EntityKey<'static>>,
) -> Result<BTreeMap<EntityKey<'static>, String>, TursoStorageError> {
    let keys = keys.into_iter().collect::<Vec<_>>();
    let mut mime_types = BTreeMap::new();
    for chunk in keys.chunks(ATTACHMENT_BATCH_SIZE) {
        let record_keys = chunk
            .iter()
            .map(RecordKey::from_entity)
            .collect::<Result<Vec<_>, _>>()?;
        for (key, record) in chunk
            .iter()
            .zip(record_batch::read(connection, &record_keys)?)
        {
            if let Some(mime_type) = record.as_ref().and_then(mime_type) {
                mime_types.insert(key.clone(), mime_type);
            }
        }
    }
    Ok(mime_types)
}

/// Drops the attachment facts of `documents`, at most [`BATCH_SIZE`] of them.
fn delete(
    connection: &Db,
    exact: &'static str,
    documents: &[i64],
) -> Result<(), TursoStorageError> {
    if documents.is_empty() {
        return Ok(());
    }
    let mut parameters = Vec::with_capacity(documents.len() + 1);
    parameters.push(text(mail::ATTACHMENT_ATTRIBUTE));
    parameters.extend(documents.iter().copied().map(Value::from_i64));
    driver::execute(connection, &delete_sql(exact, documents.len()), parameters)?;
    Ok(())
}

/// Drops the attachment facts of `count` documents. The primary key
/// (document_id, attribute, value) finds each row; `+attribute` keeps the
/// planner off the lookup index (attribute, value, document_id), on which it
/// read every attachment fact written so far, so each batch took longer than
/// the last.
pub(super) fn delete_sql(exact: &'static str, count: usize) -> Sql {
    crate::sql!(
        "DELETE FROM {exact} WHERE +attribute = ?1 AND document_id IN ({documents})",
        exact,
        documents = derived_sorts::placeholders(2, count)
    )
}

/// Writes `facts`, a statement per [`INSERT_BATCH_SIZE`] of them.
fn insert(
    connection: &Db,
    exact: &'static str,
    facts: &[(i64, mail::AttachmentKind)],
) -> Result<(), TursoStorageError> {
    for chunk in facts.chunks(INSERT_BATCH_SIZE) {
        let rows = Sql::join(
            (0..chunk.len()).map(|index| {
                crate::sql!(
                    "({document}, ?1, {value})",
                    document = Sql::placeholder(index * 2 + 2),
                    value = Sql::placeholder(index * 2 + 3)
                )
            }),
            ", ",
        );
        let mut parameters = Vec::with_capacity(chunk.len() * 2 + 1);
        parameters.push(text(mail::ATTACHMENT_ATTRIBUTE));
        for (document_id, kind) in chunk {
            parameters.push(Value::from_i64(*document_id));
            parameters.push(Value::from_blob(
                mail::attachment_value(*kind).as_bytes().to_vec(),
            ));
        }
        driver::execute(
            connection,
            &crate::sql!(
                "INSERT INTO {exact} (document_id, attribute, value) VALUES {rows} ON CONFLICT DO NOTHING",
                exact,
                rows
            ),
            parameters,
        )?;
    }
    Ok(())
}

/// Whether a thread record holds its `attachments` field, as one the
/// projection wrote does once a response selected them.
fn names_attachments(thread: &Record) -> bool {
    matches!(thread.fields.get("attachments"), Some(CacheValue::List(_)))
}

/// The records a thread's `attachments` field names.
fn attachment_keys(thread: &Record) -> Vec<EntityKey<'static>> {
    let Some(CacheValue::List(attachments)) = thread.fields.get("attachments") else {
        return Vec::new();
    };
    attachments
        .iter()
        .filter_map(|value| match value {
            CacheValue::Ref(key) => Some(key.clone()),
            _ => None,
        })
        .collect()
}

fn mime_type(attachment: &Record) -> Option<String> {
    match attachment.fields.get("mimeType")? {
        CacheValue::String(value) => Some(value.clone()),
        _ => None,
    }
}
