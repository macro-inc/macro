//! Attachment facts of Mail threads (`mail-attachment`). The Mail projection
//! writes them from a thread's attachment records; a cache written before they
//! existed gets them here, from the records it already holds, so the Mail lists
//! an attachment kind filters answer locally with its other facts and its
//! records and queued mutations stay.
//!
//! The open does not write them: it reads the whole cache, too long to hold
//! the first read back. The host writes them between requests instead, one
//! bounded batch per transaction ([`step`]), and until the last batch the
//! storage reports the attribute as backfilling, so hosts answer the lists
//! that read it from the server, as before the facts existed. `derived_sorts`
//! records where the batches stand in its versioned list, so a later open
//! resumes there; a build without the facts drops the entry, and the next
//! open of this build starts over.
//!
//! The batches go in this order. The queued writes' Mail documents come first,
//! since each later push for a thread composes its shadow from them again.
//! Then the authoritative documents, then the optimistic ones, which are
//! composed from both: a shadow composed before then may lack the kinds, one
//! composed after holds them. A document the projection writes meanwhile has
//! its facts already, so the batches need only reach the ones stored before,
//! whose ids do not change.
//!
//! A batch gives an authoritative document the kinds its thread record names
//! in place of any it held. A build without the facts stores a thread's new
//! attachments without rewriting its kinds, so after a rollback a document can
//! hold kinds its thread no longer has. One whose record the cache does not
//! hold, or holds without its attachments, keeps what it has. An optimistic
//! document only gains kinds: each push composes its shadow from the queued
//! writes again, and a queued document keeps the kinds it was written with
//! (one may hold kinds of a draft's own attachments), so a kind dropped from
//! the shadow alone would come back on the next push. A stale kind there
//! lasts until the write settles, as any field of a pending write does.
//!
//! The rule is the projection's (`soup_filter_cache_adapter`'s Mail module): a
//! thread's `attachments` field names its attachment records, and each record's
//! `mimeType` gives the kinds `item_filter_index::mail::attachment_kinds`
//! reads. A record the cache does not hold, or holds without a type, gives none.

use super::*;
use cache_core::identity;
use cache_core::queue::{decode_optimistic_source, encode_optimistic_source};
use cache_core::value::CacheValue;
use derived_sorts::{AUTHORITATIVE, OPTIMISTIC, Tables};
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
    /// The Mail documents queued writes hold.
    Queue,
    /// Complete documents of `mail::DOCUMENT_PROFILES[profile]` with ids
    /// after `after`, authoritative or optimistic.
    Documents {
        optimistic: bool,
        profile: usize,
        after: i64,
    },
}

impl Position {
    /// `a` or `o`, the profile's index and the id, dot-separated; the queue
    /// is never recorded, since the backfill starts there.
    pub(super) fn encode(self) -> String {
        match self {
            Self::Queue => String::new(),
            Self::Documents {
                optimistic,
                profile,
                after,
            } => format!("{}.{profile}.{after}", if optimistic { 'o' } else { 'a' }),
        }
    }

    /// The position [`Self::encode`] wrote, or `None` for anything else.
    pub(super) fn decode(encoded: &str) -> Option<Self> {
        let mut parts = encoded.split('.');
        let optimistic = match parts.next()? {
            "a" => false,
            "o" => true,
            _ => return None,
        };
        let profile = parts.next()?.parse().ok()?;
        let after = parts.next()?.parse().ok()?;
        (parts.next().is_none() && profile < mail::DOCUMENT_PROFILES.len() && after >= 0).then_some(
            Self::Documents {
                optimistic,
                profile,
                after,
            },
        )
    }
}

/// What one batch did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Step {
    /// The batch after it, `None` when it was the last.
    pub(super) next: Option<Position>,
    /// The Mail documents it read.
    pub(super) documents: u64,
}

/// Writes one batch at `position`, inside the caller's write transaction:
/// the queued writes' Mail documents, or up to [`BATCH_SIZE`] complete Mail
/// documents of one profile and layer. A document takes its facts from the
/// authoritative thread record, an optimistic one too: no queued Mail write
/// changes a thread's attachments, and its reply re-projects the thread. An
/// authoritative document's facts replace its own; an optimistic document's
/// are added to its own. A document the facts take past the attribute limit
/// becomes incomplete.
pub(super) fn step(connection: &Db, position: Position) -> Result<Step, TursoStorageError> {
    let (optimistic, profile, after) = match position {
        Position::Queue => {
            conform_queue(connection)?;
            return Ok(Step {
                next: Some(Position::Documents {
                    optimistic: false,
                    profile: 0,
                    after: 0,
                }),
                documents: 0,
            });
        }
        Position::Documents {
            optimistic,
            profile,
            after,
        } => (optimistic, profile, after),
    };
    let tables = if optimistic {
        OPTIMISTIC
    } else {
        AUTHORITATIVE
    };
    let name = mail::DOCUMENT_PROFILES.get(profile).ok_or_else(invariant)?;
    let (documents, last) = backfill_batch(connection, &tables, name, after, !optimistic)?;
    let next = match last {
        Some(last) if documents == BATCH_SIZE => Some(Position::Documents {
            optimistic,
            profile,
            after: last,
        }),
        _ if profile + 1 < mail::DOCUMENT_PROFILES.len() => Some(Position::Documents {
            optimistic,
            profile: profile + 1,
            after: 0,
        }),
        _ if !optimistic => Some(Position::Documents {
            optimistic: true,
            profile: 0,
            after: 0,
        }),
        _ => None,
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

/// Writes the facts of up to [`BATCH_SIZE`] complete `profile` documents
/// with ids after `after`, with `replace` in place of those of each whose
/// thread record names its attachments, and returns how many it read and the
/// last id.
fn backfill_batch(
    connection: &Db,
    tables: &Tables,
    profile: &str,
    after: i64,
    replace: bool,
) -> Result<(usize, Option<i64>), TursoStorageError> {
    let Tables {
        documents, exact, ..
    } = tables;
    // Seeks the scope index (profile, partition, state, id). The thread
    // records are then read by their primary key: joining them in this
    // statement let the planner scan every thread record for each batch.
    let rows = driver::query(
        connection,
        &format!(
            "SELECT id, record_key FROM {documents} WHERE profile = ?1 AND partition = ?2 AND state = 0 AND id > ?3 ORDER BY id LIMIT ?4"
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
    if replace {
        let rewritten = document_ids
            .iter()
            .zip(&threads)
            .filter(|(_, thread)| thread.as_ref().is_some_and(names_attachments))
            .map(|(document_id, _)| *document_id)
            .collect::<Vec<_>>();
        delete(connection, exact, &rewritten)?;
    }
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
fn delete(connection: &Db, exact: &str, documents: &[i64]) -> Result<(), TursoStorageError> {
    if documents.is_empty() {
        return Ok(());
    }
    let mut parameters = Vec::with_capacity(documents.len() + 1);
    parameters.push(text(mail::ATTACHMENT_ATTRIBUTE));
    parameters.extend(documents.iter().copied().map(Value::from_i64));
    // The primary key (document_id, attribute, value) finds each row.
    driver::execute(
        connection,
        &format!(
            "DELETE FROM {exact} WHERE attribute = ?1 AND document_id IN ({})",
            derived_sorts::placeholders(2, documents.len())
        ),
        parameters,
    )?;
    Ok(())
}

/// Writes `facts`, a statement per [`INSERT_BATCH_SIZE`] of them.
fn insert(
    connection: &Db,
    exact: &str,
    facts: &[(i64, mail::AttachmentKind)],
) -> Result<(), TursoStorageError> {
    for chunk in facts.chunks(INSERT_BATCH_SIZE) {
        let rows = (0..chunk.len())
            .map(|index| format!("(?{}, ?1, ?{})", index * 2 + 2, index * 2 + 3))
            .collect::<Vec<_>>()
            .join(", ");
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
            &format!(
                "INSERT INTO {exact} (document_id, attribute, value) VALUES {rows} ON CONFLICT DO NOTHING"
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
