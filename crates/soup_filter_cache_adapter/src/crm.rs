//! CRM companies and contacts in the Soup snapshot and patch paths.
//!
//! GraphQL never sends a CRM `cacheProjection`, so a record whose selection
//! carries every field below is complete, and any other selection patches the
//! facts it carries. A selection that changes a sort key without the field it
//! is derived with cannot be patched and leaves the record dirty.

use super::*;
use item_filter_index::crm;
use predicate_index::{ExactFact, IntegerFact, utc_timestamp_micros};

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
