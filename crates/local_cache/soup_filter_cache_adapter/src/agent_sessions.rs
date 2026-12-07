//! Agent sessions in the Soup snapshot and patch paths.
//!
//! GraphQL sends no `cacheProjection` for a session, so its selected fields
//! decide, as for CRM records: a selection carrying every input replaces the
//! document, any other patches the facts it carries. A hidden session's
//! membership depends on `ownerFollows`, so a session first seen without it
//! stays incomplete and lists keep their server rows for it. No fact here is
//! about the viewer: a record's arrival is its access, and the lists that
//! compile are scoped to the viewer as owner (`item_filter_index`'s
//! `agent_sessions`). Optimism only patches: a session
//! enters a list from an authoritative read (its row read, a Soup page or a
//! pushed patch), never from a local guess.

use super::*;
use crate::mail::ProjectionError;
use cache_core::predicate::PredicateIndexStorage;
use cache_core::store::DurableRead;
use item_filter_index::agent_sessions as facts;
use predicate_index::{ExactFact, IntegerFact, PredicateExpr, utc_timestamp_micros};
use serde_json::{Map, Value};

#[cfg(all(test, not(target_arch = "wasm32")))]
mod test;

type Object = Map<String, Value>;

/// GraphQL type of an agent session record.
pub(super) const TYPE: &str = "GraphqlSoupAgentSession";

/// The fields of a session record its projection and patch read.
pub(super) const INPUTS: &[&str] = &[
    "id",
    "ownerId",
    "source",
    "visibility",
    "ownerFollows",
    "createdAt",
    "updatedAt",
];

fn enum_value(value: &Value, allowed: &[&str]) -> Result<ExactValue, ()> {
    let value = value
        .as_str()
        .filter(|value| allowed.contains(value))
        .ok_or(())?;
    ExactValue::utf8(value).map_err(|_| ())
}

fn source(value: &Value) -> Result<ExactValue, ()> {
    enum_value(value, &["USER", "AGENT", "ROUTINE"])
}

fn visibility(value: &Value) -> Result<ExactValue, ()> {
    enum_value(value, &["LISTED", "UNLISTED", "HIDDEN"])
}

fn flag(value: &Value) -> Result<ExactValue, ()> {
    ExactValue::new([u8::from(value.as_bool().ok_or(())?)]).map_err(|_| ())
}

/// The session mutation for a selected object: a replacement when the
/// selection carries every input, otherwise a patch of the facts it carries.
pub(super) fn authoritative(
    record_key: RecordKey,
    object: &Object,
) -> Result<ProjectionMutation, ()> {
    if INPUTS.iter().all(|field| object.contains_key(*field)) {
        return complete(record_key, object).map(ProjectionMutation::Replace);
    }
    let OptimisticProjectionMutation::Patch {
        record_key,
        profile,
        partition,
        exact,
        integers,
        sorts,
    } = patch(record_key, object)?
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

fn complete(record_key: RecordKey, object: &Object) -> Result<IndexDocument, ()> {
    let field = |name: &str| object.get(name).ok_or(());
    let id = uuid::Uuid::parse_str(field("id")?.as_str().ok_or(())?).map_err(|_| ())?;
    let owner = field("ownerId")?
        .as_str()
        .filter(|owner| !owner.is_empty())
        .ok_or(())?;
    let created = utc_timestamp_micros(graphql_timestamp(field("createdAt")?).ok_or(())?);
    let updated = utc_timestamp_micros(graphql_timestamp(field("updatedAt")?).ok_or(())?);
    let mut document = IndexDocument {
        record_key,
        // The property pass upgrades it to the current profile, the only one
        // that compiles sessions, as it does every other kind.
        profile: vocabulary::profile_v4(),
        partition: facts::partition(),
        exact_facts: vec![
            ExactFact {
                attribute: vocabulary::id(),
                value: ExactValue::new(id.as_bytes()).map_err(|_| ())?,
            },
            ExactFact {
                attribute: vocabulary::owner(),
                value: ExactValue::utf8(owner).map_err(|_| ())?,
            },
            ExactFact {
                attribute: facts::source(),
                value: source(field("source")?)?,
            },
            ExactFact {
                attribute: facts::visibility(),
                value: visibility(field("visibility")?)?,
            },
            ExactFact {
                attribute: facts::owner_follows(),
                value: flag(field("ownerFollows")?)?,
            },
        ],
        integer_facts: vec![
            IntegerFact {
                attribute: vocabulary::created_at(),
                value: created,
            },
            IntegerFact {
                attribute: vocabulary::updated_at(),
                value: updated,
            },
        ],
        sort_facts: vec![
            IntegerFact {
                attribute: vocabulary::created_at(),
                value: created,
            },
            IntegerFact {
                attribute: vocabulary::updated_at(),
                value: updated,
            },
        ],
    };
    document.canonicalize();
    document.validate().map_err(|_| ())?;
    Ok(document)
}

/// Patch the facts `object` carries. Optimism uses it alone, so it never
/// fabricates a session the server has not listed, and an optimistic archive
/// or rename (no fact it reads) leaves a matched session where it is.
pub(super) fn patch(
    record_key: RecordKey,
    object: &Object,
) -> Result<OptimisticProjectionMutation, ()> {
    let mut exact: Vec<_> = direct_patch::owner(object)?.into_iter().collect();
    for (field, attribute, value) in [
        (
            "source",
            facts::source(),
            source as fn(&Value) -> Result<ExactValue, ()>,
        ),
        ("visibility", facts::visibility(), visibility),
        ("ownerFollows", facts::owner_follows(), flag),
    ] {
        if let Some(field) = object.get(field) {
            exact.push(ExactAttributePatch {
                attribute,
                values: vec![value(field)?],
            });
        }
    }
    let (integers, sorts) = direct_patch::timestamps(object, None)?;
    Ok(OptimisticProjectionMutation::Patch {
        record_key,
        profile: vocabulary::profile_v4(),
        partition: facts::partition(),
        exact,
        integers,
        sorts,
    })
}

/// Negative membership evidence from a complete first page of a Soup list
/// with a session leg: a cached session the list would place inside the
/// page's range that the server left out is marked dirty (a missed delete,
/// lost access or visibility change), so the list stops showing it
/// until a read says otherwise. Other kinds in the page only bound the range.
/// Nothing is marked while an optimistic shadow touches the range, nor a
/// session newer than the page's newest row (a page from a lagging replica).
pub(super) async fn first_page_updates<S: DurableRead>(
    storage: &S,
    variables: &Map<String, Value>,
    data: &Value,
) -> Result<Vec<ProjectionMutation>, ProjectionError<S::Error>> {
    let Some(initial) = variables
        .get("input")
        .and_then(|input| input.get("initial"))
    else {
        return Ok(Vec::new());
    };
    // An unexpanded or zero-row request cannot prove a session is absent.
    if initial.get("expand").and_then(Value::as_bool) == Some(false)
        || initial.get("limit").and_then(Value::as_u64) == Some(0)
        || !matches!(
            initial.get("sortDirection").and_then(Value::as_str),
            None | Some("DESC")
        )
    {
        return Ok(Vec::new());
    }
    let (sort, sort_field) = match initial.get("sortMethod").and_then(Value::as_str) {
        Some("CREATED_AT") => (SoupIndexSort::CreatedAt, "createdAt"),
        Some("UPDATED_AT") => (SoupIndexSort::UpdatedAt, "updatedAt"),
        _ => return Ok(Vec::new()),
    };
    let Some(page) = data.get("user").and_then(|user| user.get("soup")) else {
        return Ok(Vec::new());
    };
    let Some(items) = page.get("items").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let exhausted = match page.get("nextCursor") {
        Some(Value::Null) => true,
        Some(Value::String(_)) if !items.is_empty() => false,
        _ => return Ok(Vec::new()),
    };
    let Some(filters) = initial.get("filters") else {
        return Ok(Vec::new());
    };
    let Ok(ast) = materialize_graphql_filter(filters.clone()) else {
        return Ok(Vec::new());
    };
    let Ok(LocalCompileOutcome::Supported(query)) = item_filter_index::properties::compile_soup(
        &ast,
        SoupFlatRequest {
            sort,
            direction: SortDirection::Desc,
            limit: predicate_index::MAX_QUERY_LIMIT,
            has_cursor: false,
        },
    ) else {
        return Ok(Vec::new());
    };
    let has_sessions = query.as_query().partitions.iter().any(|partition| {
        partition.partition == facts::partition() && partition.predicate != PredicateExpr::None
    });
    if !has_sessions {
        return Ok(Vec::new());
    }

    // Every row's position, by the field the page sorts on; a row without
    // one, or a page out of order, proves nothing.
    let Some(positions) = items
        .iter()
        .map(|item| {
            let typename = item.get("__typename")?.as_str()?;
            let id = item.get("id")?.as_str()?;
            let key = RecordKey::new(format!("{typename}:{id}")).ok()?;
            let value = utc_timestamp_micros(graphql_timestamp(item.get(sort_field)?)?);
            Some((value, key))
        })
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(Vec::new());
    };
    if positions
        .windows(2)
        .any(|pair| !query.sorts_after((pair[1].0, &pair[1].1), (pair[0].0, &pair[0].1)))
    {
        return Ok(Vec::new());
    }

    // The session leg alone, cut at the page's last row unless the page is
    // the whole list.
    let mut window = query.as_query().clone();
    window
        .partitions
        .retain(|partition| partition.partition == facts::partition());
    if !exhausted && let Some((value, key)) = positions.last() {
        let partition = &mut window.partitions[0];
        partition.predicate = PredicateExpr::And(
            Box::new(partition.predicate.clone()),
            Box::new(PredicateExpr::Not(Box::new(PredicateExpr::After {
                attribute: window.sort_attribute.clone(),
                value: *value,
                key: key.clone(),
                direction: window.sort_direction,
                tie_direction: window.tie_break_direction,
            }))),
        );
    }
    let window = ValidatedIndexQuery::new(window)
        .map_err(|error| SoupFilterCacheAdapterError(error.to_string()))?;
    let local = storage
        .storage()
        .reconcile_predicate_index(&window, &[])
        .await
        .map_err(ProjectionError::Storage)?;
    if local.optimistic {
        return Ok(Vec::new());
    }
    // Pages come from a replica, which can lag the primary that pushes and
    // row reads come from. A session that sorts after the page's newest row
    // is newer than anything the page saw, so its absence proves nothing; an
    // empty page has no newest row and proves nothing either.
    let Some(newest) = positions.first().map(|(value, _)| *value) else {
        return Ok(Vec::new());
    };
    let returned: HashSet<_> = positions.into_iter().map(|(_, key)| key).collect();
    Ok(local
        .keys
        .into_iter()
        .zip(local.sort_values)
        .filter(|(key, value)| *value <= newest && !returned.contains(key))
        .map(|(record_key, _)| ProjectionMutation::MarkIncomplete {
            record_key,
            profile: vocabulary::profile_v6(),
            partition: facts::partition(),
            kind: ProjectionIncompleteKind::Dirty,
        })
        .collect())
}
