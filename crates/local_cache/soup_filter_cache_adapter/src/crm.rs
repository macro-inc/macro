//! CRM companies and contacts in the Soup snapshot and patch paths.
//!
//! GraphQL never sends a CRM `cacheProjection`, so a record whose selection
//! carries every field below is complete, and any other selection patches the
//! facts it carries. A selection that changes a sort key without the field it
//! is derived with cannot be patched and leaves the record dirty.

use super::*;
use crate::mail::ProjectionError;
use cache_core::predicate::PredicateIndexStorage;
use cache_core::predicate::reconciliation::{
    MAX_RECONCILIATION_BASELINE, PredicateMembership, predicate_membership,
};
use cache_core::store::{DurableRead, Storage};
use cache_core::sync::{SyncJudgment, UnrecordedListing, UnrecordedRecords};
use cache_core::value::{CacheValue, EntityKey};
use item_filter_index::crm;
use predicate_index::{ExactFact, IntegerFact, PredicateExpr, utc_timestamp_micros};
use std::collections::HashMap;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod test;

type Object = serde_json::Map<String, serde_json::Value>;

/// GraphQL type of a CRM company record.
pub(super) const COMPANY: &str = "GraphqlSoupCrmCompany";
/// GraphQL type of a CRM contact record.
pub(super) const CONTACT: &str = "GraphqlSoupCrmContact";

/// The fields of a company record its projection and patch read.
pub(super) const COMPANY_INPUTS: &[&str] = &["id", "hidden", "createdAt", "updatedAt", "viewedAt"];

/// The fields of a contact record its projection and patch read.
pub(super) const CONTACT_INPUTS: &[&str] = &[
    "id",
    "hidden",
    "teamId",
    "parentCompanyId",
    "firstInteraction",
    "lastInteraction",
    "viewedAt",
];

/// Whether `partition` holds CRM records.
pub(super) fn is_partition(partition: &Token) -> bool {
    partition == &crm::company_partition() || partition == &crm::contact_partition()
}

/// The sort fields of a partition: created-at, updated-at, and the update
/// field `VIEWED_UPDATED` falls back to when the viewer has no view.
fn sort_fields(partition: &Token) -> Result<(&'static str, &'static str), ()> {
    if partition == &crm::company_partition() {
        Ok(("createdAt", "updatedAt"))
    } else if partition == &crm::contact_partition() {
        // The server sorts contacts by interaction, not by record lifecycle.
        Ok(("firstInteraction", "lastInteraction"))
    } else {
        Err(())
    }
}

fn inputs(partition: &Token) -> &'static [&'static str] {
    if partition == &crm::company_partition() {
        COMPANY_INPUTS
    } else {
        CONTACT_INPUTS
    }
}

fn uuid(value: &serde_json::Value) -> Result<uuid::Uuid, ()> {
    uuid::Uuid::parse_str(value.as_str().ok_or(())?).map_err(|_| ())
}

fn micros(value: &serde_json::Value) -> Result<i64, ()> {
    Ok(utc_timestamp_micros(graphql_timestamp(value).ok_or(())?))
}

fn flag(value: &serde_json::Value) -> Result<ExactValue, ()> {
    ExactValue::new([u8::from(value.as_bool().ok_or(())?)]).map_err(|_| ())
}

fn optional_id(value: &serde_json::Value) -> Result<Vec<ExactValue>, ()> {
    optional_uuid(value)
        .ok_or(())?
        .map(|id| ExactValue::new(id.as_bytes()))
        .transpose()
        .map(|value| value.into_iter().collect())
        .map_err(|_| ())
}

/// The CRM mutation for a selected object: a replacement when the selection
/// carries every input, otherwise a patch of the facts it carries.
pub(super) fn authoritative(
    record_key: RecordKey,
    partition: Token,
    object: &Object,
) -> Result<ProjectionMutation, ()> {
    if inputs(&partition)
        .iter()
        .all(|field| object.contains_key(*field))
    {
        return complete(record_key, partition, object).map(ProjectionMutation::Replace);
    }
    let OptimisticProjectionMutation::Patch {
        record_key,
        profile,
        partition,
        exact,
        integers,
        sorts,
    } = patch(record_key, partition, object)?
    else {
        return Err(());
    };
    Ok(ProjectionMutation::Patch {
        record_key,
        profile,
        partition,
        exact,
        integers,
        sorts,
    })
}

fn complete(record_key: RecordKey, partition: Token, object: &Object) -> Result<IndexDocument, ()> {
    let field = |name: &str| object.get(name).ok_or(());
    let mut exact_facts = vec![
        ExactFact {
            attribute: vocabulary::id(),
            value: ExactValue::new(uuid(field("id")?)?.as_bytes()).map_err(|_| ())?,
        },
        ExactFact {
            attribute: crm::hidden(),
            value: flag(field("hidden")?)?,
        },
    ];
    if partition == crm::contact_partition() {
        exact_facts.push(ExactFact {
            attribute: crm::team_id(),
            value: ExactValue::new(uuid(field("teamId")?)?.as_bytes()).map_err(|_| ())?,
        });
        exact_facts.extend(
            optional_id(field("parentCompanyId")?)?
                .into_iter()
                .map(|value| ExactFact {
                    attribute: crm::company_id(),
                    value,
                }),
        );
    }
    let (created, updated) = sort_fields(&partition)?;
    let created = micros(field(created)?)?;
    let updated = micros(field(updated)?)?;
    let viewed = match field("viewedAt")? {
        serde_json::Value::Null => updated,
        value => micros(value)?,
    };
    let mut document = IndexDocument {
        record_key,
        profile: vocabulary::profile_v4(),
        partition,
        exact_facts,
        integer_facts: Vec::new(),
        sort_facts: vec![
            IntegerFact {
                attribute: vocabulary::created_at(),
                value: created,
            },
            IntegerFact {
                attribute: vocabulary::updated_at(),
                value: updated,
            },
            IntegerFact {
                attribute: crm::viewed_updated(),
                value: viewed,
            },
        ],
    };
    document.canonicalize();
    document.validate().map_err(|_| ())?;
    Ok(document)
}

/// Patch the facts `object` carries. Optimism uses it alone, so it never
/// fabricates a record the server has not listed.
pub(super) fn patch(
    record_key: RecordKey,
    partition: Token,
    object: &Object,
) -> Result<OptimisticProjectionMutation, ()> {
    let mut exact = Vec::new();
    if let Some(value) = object.get("hidden") {
        exact.push(ExactAttributePatch {
            attribute: crm::hidden(),
            values: vec![flag(value)?],
        });
    }
    if partition == crm::contact_partition() {
        // Optimistic payloads keep the aliases of the generated Soup fragment;
        // the selected authoritative path has already resolved them.
        if let Some(value) = object.get("teamId").or_else(|| object.get("contactTeamId")) {
            exact.push(ExactAttributePatch {
                attribute: crm::team_id(),
                values: vec![ExactValue::new(uuid(value)?.as_bytes()).map_err(|_| ())?],
            });
        }
        if let Some(value) = object
            .get("parentCompanyId")
            .or_else(|| object.get("contactCompanyId"))
        {
            exact.push(ExactAttributePatch {
                attribute: crm::company_id(),
                values: optional_id(value)?,
            });
        }
    }
    let (created, updated) = sort_fields(&partition)?;
    let mut sorts = Vec::new();
    if let Some(value) = object.get(created) {
        sorts.push(IntegerFact {
            attribute: vocabulary::created_at(),
            value: micros(value)?,
        });
    }
    let updated = object.get(updated).map(micros).transpose()?;
    if let Some(value) = updated {
        sorts.push(IntegerFact {
            attribute: vocabulary::updated_at(),
            value,
        });
    }
    // `VIEWED_UPDATED` is the view, else the update key: a patch must carry
    // whichever side decides it.
    match (object.get("viewedAt"), updated) {
        (None, None) => {}
        (Some(serde_json::Value::Null), Some(value)) => sorts.push(IntegerFact {
            attribute: crm::viewed_updated(),
            value,
        }),
        (Some(serde_json::Value::Null), None) | (None, Some(_)) => return Err(()),
        (Some(value), _) => sorts.push(IntegerFact {
            attribute: crm::viewed_updated(),
            value: micros(value)?,
        }),
    }
    Ok(OptimisticProjectionMutation::Patch {
        record_key,
        profile: vocabulary::profile_v4(),
        partition,
        exact,
        integers: Vec::new(),
        sorts,
    })
}

/// Negative membership evidence from a complete first page of a CRM-only Soup
/// list, as `mail::reconciliation::first_page_updates` takes it for Mail. A
/// cached record the local list would place inside the page's range that the
/// server left out is marked dirty: its cached visibility is stale. A contact
/// that sorts after a listed one with its email (or, its cached email unknown,
/// after any listed one with an email) is not: the server hides it behind that
/// one, and it must still enter when that one leaves. Records with queued
/// writes keep their pending state. Called only for first pages; cursor pages
/// are not evidence.
pub(crate) async fn first_page_updates<S: DurableRead>(
    storage: &S,
    variables: &Object,
    data: &serde_json::Value,
    incoming: &[ProjectionMutation],
) -> Result<Vec<ProjectionMutation>, ProjectionError<S::Error>> {
    let Some(query) = first_page_query(variables) else {
        return Ok(vec![]);
    };
    let Some(soup) = data.get("user").and_then(|user| user.get("soup")) else {
        return Ok(vec![]);
    };
    let Some(items) = soup.get("items").and_then(serde_json::Value::as_array) else {
        return Ok(vec![]);
    };
    let exhausted = match soup.get("nextCursor") {
        Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::String(_)) if !items.is_empty() => false,
        _ => return Ok(vec![]),
    };
    let documents: HashMap<_, _> = incoming
        .iter()
        .filter_map(|mutation| match mutation {
            ProjectionMutation::Replace(document) if is_partition(&document.partition) => {
                Some((&document.record_key, document))
            }
            _ => None,
        })
        .collect();
    // Every server row must be a complete CRM record in server order; any
    // other page cannot establish a safe boundary.
    let Some(positions) = items
        .iter()
        .map(|item| {
            let typename = item.get("__typename")?.as_str()?;
            let id = uuid(item.get("id")?).ok()?;
            let key = RecordKey::new(format!("{typename}:{id}")).ok()?;
            let document = documents.get(&key)?;
            let value = document
                .sort_facts
                .iter()
                .find(|fact| fact.attribute == query.as_query().sort_attribute)?
                .value;
            Some((value, key))
        })
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(vec![]);
    };
    if positions
        .windows(2)
        .any(|pair| !query.sorts_after((pair[1].0, &pair[1].1), (pair[0].0, &pair[0].1)))
    {
        return Ok(vec![]);
    }
    let mut bounded = query.as_query().clone();
    if !exhausted && let Some((value, key)) = positions.last() {
        for partition in &mut bounded.partitions {
            partition.predicate = PredicateExpr::And(
                Box::new(partition.predicate.clone()),
                Box::new(PredicateExpr::Not(Box::new(PredicateExpr::After {
                    attribute: bounded.sort_attribute.clone(),
                    value: *value,
                    key: key.clone(),
                    direction: bounded.sort_direction,
                    tie_direction: bounded.tie_break_direction,
                }))),
            );
        }
    }
    let Ok(bounded) = ValidatedIndexQuery::new(bounded) else {
        return Ok(vec![]);
    };
    // Index pages up to the reconciliation baseline's cap bound the work; a
    // cache staler than that converges over later first pages.
    let mut local = Vec::new();
    let mut page = bounded.clone();
    for _ in 0..MAX_RECONCILIATION_BASELINE / usize::from(predicate_index::MAX_QUERY_LIMIT) {
        let found = storage
            .storage()
            .reconcile_predicate_index(&page, &[])
            .await
            .map_err(ProjectionError::Storage)?;
        let full = found.keys.len() >= usize::from(page.as_query().limit);
        local.extend(found.keys.into_iter().zip(found.sort_values));
        let Some((key, value)) = local.last().filter(|_| full) else {
            break;
        };
        let Ok(next) = bounded.after(*value, key.clone()) else {
            break;
        };
        page = next;
    }
    let returned: HashSet<_> = positions.iter().map(|(_, key)| key).collect();
    let missing: Vec<_> = local
        .into_iter()
        .filter(|(key, _)| !returned.contains(key))
        .collect();
    // The first listed contact of each email, and the first with any email.
    let mut listed: HashMap<String, (i64, &RecordKey)> = HashMap::new();
    let mut first_listed = None;
    for ((value, key), item) in positions.iter().zip(items) {
        // The web aliases the field; an unaliased selection names it.
        let Some(email) = item
            .get("emailAddress")
            .or_else(|| item.get("contactEmail"))
            .and_then(email_key)
        else {
            continue;
        };
        first_listed.get_or_insert((*value, key));
        listed.entry(email).or_insert((*value, key));
    }
    let keys: Vec<_> = missing.iter().map(|(key, _)| key.clone()).collect();
    let emails = cached_contact_emails(storage, &keys).await?;
    let pending = storage
        .storage()
        .load_optimistic_projections(&keys)
        .await
        .map_err(ProjectionError::Storage)?;
    Ok(missing
        .into_iter()
        .zip(pending)
        .filter(|((key, value), pending)| {
            let behind = match emails.get(key) {
                Some(CachedEmail::Known(email)) => listed.get(email).copied(),
                Some(CachedEmail::Unknown) => first_listed,
                Some(CachedEmail::None) | None => None,
            };
            // The server keeps the first contact of an email and hides the
            // rest; one that would sort before it contradicts the page.
            let hidden = behind.is_some_and(|boundary| query.sorts_after((*value, key), boundary));
            pending.is_none() && !hidden
        })
        .filter_map(|((record_key, _), _)| {
            let partition = if record_key.as_str().starts_with(COMPANY) {
                crm::company_partition()
            } else if record_key.as_str().starts_with(CONTACT) {
                crm::contact_partition()
            } else {
                return None;
            };
            Some(ProjectionMutation::MarkIncomplete {
                record_key,
                profile: vocabulary::profile_v6(),
                partition,
                kind: ProjectionIncompleteKind::Dirty,
            })
        })
        .collect())
}

/// The server's key of a contact email: trimmed of spaces and lower-cased,
/// None for a contact without one.
fn email_key(value: &serde_json::Value) -> Option<String> {
    Some(value.as_str()?.trim_matches(' ').to_lowercase())
}

/// A cached contact email field, as the server keys it.
fn cached_email_key(value: &CacheValue) -> Option<String> {
    match value {
        CacheValue::String(email) => Some(email.trim_matches(' ').to_lowercase()),
        _ => None,
    }
}

/// A cached contact's email, as the server keys it.
enum CachedEmail {
    Known(String),
    None,
    Unknown,
}

/// The cached email of each contact among `keys`.
async fn cached_contact_emails<S: DurableRead>(
    storage: &S,
    keys: &[RecordKey],
) -> Result<HashMap<RecordKey, CachedEmail>, ProjectionError<S::Error>> {
    let contacts: Vec<_> = keys
        .iter()
        .filter_map(|key| Some((key, key.as_str().strip_prefix(CONTACT)?.strip_prefix(':')?)))
        .collect();
    if contacts.is_empty() {
        return Ok(HashMap::new());
    }
    let entities: Vec<_> = contacts
        .iter()
        .map(|(_, id)| EntityKey::entity(CONTACT, &[id]))
        .collect();
    let records = storage
        .read_records(&entities)
        .await
        .map_err(ProjectionError::Storage)?;
    Ok(contacts
        .into_iter()
        .zip(records)
        .map(|((key, _), record)| {
            let email = match record
                .as_ref()
                .and_then(|record| record.fields.get("emailAddress"))
            {
                Some(CacheValue::Null) => CachedEmail::None,
                Some(CacheValue::String(email)) => {
                    CachedEmail::Known(email.trim_matches(' ').to_lowercase())
                }
                _ => CachedEmail::Unknown,
            };
            (key.clone(), email)
        })
        .collect())
}

/// Cached records of one type read per storage call while judging a listing.
const JUDGE_BATCH: usize = 500;

/// The server's catch-up overlap (`CATCH_UP_OVERLAP` in `soup_sync_stream`):
/// a record changed this close to a listing's pass may be missing from the
/// replica it read.
const CATCH_UP_OVERLAP: chrono::TimeDelta = chrono::TimeDelta::minutes(10);

/// The cached CRM records a complete CRM listing (`crm-companies-ids`,
/// `crm-contacts-ids`) judges besides its scopes' members, the first time it
/// runs whole on this cache: records cached before the listing existed, or
/// read elsewhere, whose loss of access no scope lane could record. Each is
/// judged by the listing's own query over the local index. A record its
/// cached facts place outside the filter (an archived company) stays, as do
/// records with a queued write, records changed close to the listing's pass,
/// and contacts that share a cached email with a listed one, which the
/// server lists in their place. The rest the listing leaves out are the
/// viewer's no longer. `None` for any other listing.
#[tracing::instrument(
    name = "crm.sync.judge_unrecorded",
    skip_all,
    fields(
        crm.sync.judged = tracing::field::Empty,
        crm.sync.unlisted = tracing::field::Empty,
    ),
    err(Debug)
)]
pub(crate) async fn judge_unrecorded<S: Storage>(
    storage: &S,
    listing: &UnrecordedListing<'_>,
) -> Result<Option<UnrecordedRecords>, S::Error> {
    let Some(query) = filter_query(listing.variables) else {
        return Ok(None);
    };
    let members = listing.members().iter().collect::<HashSet<_>>();
    let changed_since = listing.pass_started_at - CATCH_UP_OVERLAP;
    let mut judgment = SyncJudgment::default();
    let mut unlisted = Vec::new();
    let mut emailed = Vec::new();
    for (typename, partition) in [
        (COMPANY, crm::company_partition()),
        (CONTACT, crm::contact_partition()),
    ] {
        if !query
            .as_query()
            .partitions
            .iter()
            .any(|scope| scope.partition == partition)
        {
            continue;
        }
        let mut after = None;
        loop {
            let page = storage
                .record_keys(typename, after.as_deref(), JUDGE_BATCH)
                .await?;
            let full = page.len() >= JUDGE_BATCH;
            after = page.last().and_then(|key| {
                Some(
                    key.as_ref()
                        .strip_prefix(typename)?
                        .strip_prefix(':')?
                        .to_owned(),
                )
            });
            let mut unrecorded = page
                .into_iter()
                .filter(|key| !members.contains(key))
                .collect::<Vec<_>>();
            judgment.judged += unrecorded.len() as u64;
            let before = unrecorded.len();
            unrecorded.retain(|key| !listing.lists(key));
            judgment.kept_listed += (before - unrecorded.len()) as u64;
            let (keys, record_keys): (Vec<_>, Vec<_>) = unrecorded
                .into_iter()
                .filter_map(|key| {
                    let record_key = RecordKey::new(key.to_string()).ok()?;
                    Some((key, record_key))
                })
                .unzip();
            if !keys.is_empty() {
                let states = storage.load_projection_states(&record_keys).await?;
                let shadows = storage.load_optimistic_projections(&record_keys).await?;
                let records = storage.get_batch(&keys).await?;
                for (((key, state), shadow), record) in
                    keys.into_iter().zip(states).zip(shadows).zip(records)
                {
                    if shadow.is_some() {
                        judgment.kept_queued_write += 1;
                        continue;
                    }
                    let field =
                        |name: &str| record.as_ref().and_then(|record| record.fields.get(name));
                    if field("updatedAt")
                        .and_then(cached_time)
                        .is_none_or(|updated| updated >= changed_since)
                    {
                        judgment.kept_recent += 1;
                        continue;
                    }
                    let outside = match predicate_membership(&query, state.as_ref(), None, true) {
                        PredicateMembership::Match(_) => false,
                        PredicateMembership::NonMatch => true,
                        // Facts the index cannot place (a record marked
                        // stale, or never projected) still keep an archived
                        // one.
                        PredicateMembership::Unknown => {
                            field("hidden") == Some(&CacheValue::Bool(true))
                        }
                    };
                    if outside {
                        judgment.kept_outside_filter += 1;
                        continue;
                    }
                    if typename != CONTACT {
                        unlisted.push(key);
                        continue;
                    }
                    match field("emailAddress") {
                        None => judgment.kept_shared_email += 1,
                        Some(email) => match cached_email_key(email) {
                            Some(email) => emailed.push((key, email)),
                            None => unlisted.push(key),
                        },
                    }
                }
            }
            if !full || after.is_none() {
                break;
            }
        }
    }
    if !emailed.is_empty() {
        let listed_emails = listed_contact_emails(storage, listing).await?;
        for (key, email) in emailed {
            if listed_emails.contains(&email) {
                judgment.kept_shared_email += 1;
            } else {
                unlisted.push(key);
            }
        }
    }
    let span = tracing::Span::current();
    span.record("crm.sync.judged", judgment.judged);
    span.record("crm.sync.unlisted", unlisted.len());
    Ok(Some(UnrecordedRecords { unlisted, judgment }))
}

/// A listing's filter as a local query. A listing sorts by creation, which
/// the index cannot for contacts (it orders them by interaction); whether a
/// record matches the filter does not depend on the order, so the filter is
/// read under the update order.
fn filter_query(listing: &Object) -> Option<ValidatedIndexQuery> {
    let mut listing = listing.clone();
    let initial = listing
        .get_mut("input")?
        .get_mut("initial")?
        .as_object_mut()?;
    initial.insert("sortMethod".to_owned(), "UPDATED_AT".into());
    first_page_query(&listing)
}

/// A cached timestamp, as the server writes them (RFC 3339).
fn cached_time(value: &CacheValue) -> Option<chrono::DateTime<chrono::Utc>> {
    let CacheValue::String(time) = value else {
        return None;
    };
    Some(chrono::DateTime::parse_from_rfc3339(time).ok()?.to_utc())
}

/// The cached emails of the listed contacts.
async fn listed_contact_emails<S: Storage>(
    storage: &S,
    listing: &UnrecordedListing<'_>,
) -> Result<HashSet<String>, S::Error> {
    let contacts = listing
        .listed()
        .filter(|key| {
            key.as_ref()
                .strip_prefix(CONTACT)
                .is_some_and(|id| id.starts_with(':'))
        })
        .cloned()
        .collect::<Vec<_>>();
    let mut emails = HashSet::new();
    for chunk in contacts.chunks(JUDGE_BATCH) {
        for record in storage.get_batch(chunk).await?.into_iter().flatten() {
            if let Some(email) = record.fields.get("emailAddress").and_then(cached_email_key) {
                emails.insert(email);
            }
        }
    }
    Ok(emails)
}

/// The full local query of a first page's CRM-only list, or None for any
/// other request.
fn first_page_query(variables: &Object) -> Option<ValidatedIndexQuery> {
    let initial = variables.get("input")?.get("initial")?;
    let sort = match initial.get("sortMethod")?.as_str()? {
        "CREATED_AT" => SoupIndexSort::CreatedAt,
        "UPDATED_AT" => SoupIndexSort::UpdatedAt,
        "VIEWED_UPDATED" => SoupIndexSort::ViewedUpdated,
        _ => return None,
    };
    let direction = match initial
        .get("sortDirection")
        .and_then(serde_json::Value::as_str)
    {
        Some("ASC") => SortDirection::Asc,
        Some("DESC") | None => SortDirection::Desc,
        _ => return None,
    };
    let ast = materialize_graphql_filter(
        initial
            .get("filters")
            .cloned()
            .unwrap_or_else(|| serde_json::Value::Object(Object::new())),
    )
    .ok()?;
    match crm::compile(
        &ast,
        SoupFlatRequest {
            sort,
            direction,
            limit: predicate_index::MAX_QUERY_LIMIT,
            has_cursor: false,
        },
    ) {
        Ok(Some(LocalCompileOutcome::Supported(query))) => Some(query),
        _ => None,
    }
}
