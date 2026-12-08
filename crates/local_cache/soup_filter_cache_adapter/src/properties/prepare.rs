use super::*;
use crate::parsed_document::parsed_document;
use cache_core::store::DurableRead;
use cache_core::{
    document::{OperationKind, resolve_args},
    predicate::PredicateIndexStorage,
    value::{CacheValue, EntityKey, Record},
};
use predicate_index::{
    ExactAttributePatch, ExactValue, IndexQuery, IntegerFact, PartitionPredicate, PredicateExpr,
    SortDirection, ValidatedIndexQuery,
};
use std::collections::BTreeSet;
use uuid::Uuid;

/// A parent's property facts: exact postings, and the date sort facts
/// (`item_filter_index::properties::date_sort_fact`) date sorts read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PropertyFacts {
    pub(super) exact: Vec<ExactFact>,
    pub(super) sorts: Vec<IntegerFact>,
}

impl PropertyFacts {
    fn remove_definition(&mut self, definition: Uuid) {
        let exact = attributes(definition);
        self.exact.retain(|fact| !exact.contains(&fact.attribute));
        let sorts = sort_attributes(definition);
        self.sorts.retain(|fact| !sorts.contains(&fact.attribute));
    }

    fn extend(&mut self, other: &Self) {
        self.exact.extend(other.exact.iter().cloned());
        self.sorts.extend(other.sorts.iter().cloned());
    }
}

/// What an optimistic write does to a parent's property facts.
pub(super) struct PropertyPatches {
    pub(super) exact: Vec<ExactAttributePatch>,
    pub(super) sorts: Vec<IntegerFact>,
}

#[derive(Default)]
pub(super) struct Changes {
    favorite: Option<bool>,
    snapshot: Option<Result<PropertyFacts, ()>>,
    values: BTreeMap<Uuid, Result<PropertyFacts, ()>>,
}
impl Changes {
    pub(super) fn apply(&self, base: Option<PropertyFacts>) -> Option<PropertyFacts> {
        let favorite = self.favorite.map(favorite_fact).or_else(|| {
            base.as_ref()?
                .exact
                .iter()
                .find(|fact| fact.attribute.as_str() == "is-favorited")
                .cloned()
        });
        let mut result = match &self.snapshot {
            // A complete snapshot derives every date fact the document holds.
            Some(snapshot) => {
                let mut snapshot = snapshot.clone().ok()?;
                snapshot.exact.push(facts::document_date_facts_marker());
                snapshot
            }
            None => base?,
        };
        result
            .exact
            .retain(|fact| fact.attribute.as_str() != "is-favorited");
        result.exact.extend(favorite);
        for (definition, value) in &self.values {
            let value = value.as_ref().ok()?;
            result.remove_definition(*definition);
            result.extend(value);
        }
        Some(result)
    }
    pub(super) fn patches(&self, base: &PropertyFacts) -> Option<PropertyPatches> {
        let mut selected = BTreeSet::new();
        let mut values = Vec::new();
        let mut sorts = Vec::new();
        if let Some(snapshot) = &self.snapshot {
            // Without the document marker: the effective document may hold
            // date facts of definitions the snapshot no longer lists, which a
            // patch cannot remove, so date sorts leave it to the server until
            // the write settles.
            values = snapshot.as_ref().ok()?.exact.clone();
            selected.extend(
                base.exact
                    .iter()
                    .filter(|fact| facts::is_property_attribute(&fact.attribute))
                    .map(|fact| fact.attribute.clone()),
            );
            selected.extend(values.iter().map(|fact| fact.attribute.clone()));
            selected.insert(facts::document_date_facts_marker().attribute);
        }
        if let Some(favorite) = self.favorite {
            let fact = favorite_fact(favorite);
            selected.insert(fact.attribute.clone());
            values.push(fact);
        }
        for (definition, value) in &self.values {
            let value = value.as_ref().ok()?;
            let attributes = attributes(*definition);
            values.retain(|fact| !attributes.contains(&fact.attribute));
            selected.extend(attributes);
            values.extend(value.exact.iter().cloned());
            // A patch only replaces sort facts, and an earlier optimistic
            // write may hold one the stored document does not. A timed value
            // is read before any whole day, so replacing the instant is
            // exact. Any other date value may leave a fact behind: without
            // its marker, date sorts on it read the server until the write
            // settles.
            let instant = facts::date_instant_attribute(*definition);
            match value.sorts.as_slice() {
                [fact] if fact.attribute == instant => sorts.push(fact.clone()),
                _ => {
                    let marker = facts::date_facts_marker(*definition);
                    values.retain(|fact| fact != &marker);
                }
            }
        }
        Some(PropertyPatches {
            exact: selected
                .into_iter()
                .map(|attribute| ExactAttributePatch {
                    values: values
                        .iter()
                        .filter(|fact| fact.attribute == attribute)
                        .map(|fact| fact.value.clone())
                        .collect(),
                    attribute,
                })
                .collect(),
            sorts,
        })
    }
}
fn favorite_fact(value: bool) -> ExactFact {
    ExactFact {
        attribute: item_filter_index::mail::token("is-favorited"),
        value: ExactValue::new([u8::from(value)]).expect("boolean fact is bounded"),
    }
}
fn attributes(definition: Uuid) -> [Token; 3] {
    [
        facts::select_attribute(definition),
        facts::entity_attribute(definition),
        facts::row_attribute(definition),
    ]
}
fn sort_attributes(definition: Uuid) -> [Token; 2] {
    [
        facts::date_instant_attribute(definition),
        facts::date_day_attribute(definition),
    ]
}
fn string(record: &Record, field: &str) -> Option<String> {
    match record.fields.get(field)? {
        CacheValue::String(value) => Some(value.clone()),
        _ => None,
    }
}
fn definition(record: &Record) -> Option<Uuid> {
    Uuid::parse_str(&string(record, "propertyDefinitionId")?).ok()
}
fn parent_key(kind: &str, id: &str) -> Option<RecordKey> {
    Uuid::parse_str(id).ok()?;
    let kind = match kind {
        "DOCUMENT" | "TASK" => "GraphqlSoupDocument",
        "PROJECT" => "GraphqlSoupProject",
        "CHAT" => "GraphqlSoupChat",
        "THREAD" => "GraphqlSoupEmailThread",
        "DATABASE_ROW" => "GraphqlSoupDatabaseRow",
        _ => return None,
    };
    RecordKey::new(format!("{kind}:{id}")).ok()
}
/// The record types whose documents hold favorite and property facts.
pub(crate) const PARENTS: &[&str] = &[
    "GraphqlSoupDocument",
    "GraphqlSoupProject",
    "GraphqlSoupChat",
    "GraphqlSoupEmailThread",
    "GraphqlSoupChannel",
    "GraphqlSoupDatabaseRow",
];

/// The fields of a parent record its favorite and property facts read.
pub(crate) const PARENT_INPUTS: &[&str] = &["isFavorited", "properties"];

/// The fields of a property record its parents' facts read.
pub(crate) const PROPERTY_INPUTS: &[&str] = &["id", "propertyDefinitionId", "value"];

fn is_parent(key: &EntityKey<'_>) -> bool {
    PARENTS.iter().any(|typename| {
        key.as_ref()
            .strip_prefix(typename)
            .is_some_and(|rest| rest.starts_with(':'))
    })
}
pub(super) fn row_facts(key: &EntityKey<'_>, record: &Record) -> Result<(Uuid, PropertyFacts), ()> {
    let definition = definition(record).ok_or(())?;
    let mut result = PropertyFacts {
        exact: vec![ExactFact {
            attribute: facts::row_attribute(definition),
            value: ExactValue::utf8(key.as_ref()).map_err(|_| ())?,
        }],
        sorts: Vec::new(),
    };
    let value = record.fields.get("value").ok_or(())?;
    let CacheValue::Object(value) = value else {
        return if value == &CacheValue::Null {
            // An empty value has no date to sort by: its facts are known.
            result.exact.push(facts::date_facts_marker(definition));
            Ok((definition, result))
        } else {
            Err(())
        };
    };
    let Some(CacheValue::String(typename)) = value.get("__typename") else {
        return Err(());
    };
    match typename.as_str() {
        "GraphqlSelectOptionPropertyValue" => {
            let Some(CacheValue::List(options)) = value.get("optionIds") else {
                return Err(());
            };
            for option in options {
                let CacheValue::String(option) = option else {
                    return Err(());
                };
                let id = Uuid::parse_str(option).map_err(|_| ())?;
                result.exact.push(ExactFact {
                    attribute: facts::select_attribute(definition),
                    value: ExactValue::new(id.as_bytes()).map_err(|_| ())?,
                });
            }
        }
        "GraphqlEntityReferencePropertyValue" => {
            let Some(CacheValue::List(references)) = value.get("references") else {
                return Err(());
            };
            for reference in references {
                let CacheValue::Object(reference) = reference else {
                    return Err(());
                };
                let Some(CacheValue::String(id)) = reference.get("entityId") else {
                    return Err(());
                };
                result.exact.push(ExactFact {
                    attribute: facts::entity_attribute(definition),
                    value: ExactValue::utf8(id).map_err(|_| ())?,
                });
            }
        }
        "GraphqlDatePropertyValue" => {
            let has_time = match value.get("hasTime") {
                None | Some(CacheValue::Null) => None,
                Some(CacheValue::Bool(has_time)) => Some(*has_time),
                Some(_) => return Err(()),
            };
            match value.get("value") {
                // A selection without the date leaves its facts unknown: no
                // marker, so date sorts on it read the server.
                None => {}
                Some(CacheValue::String(date)) => {
                    if let Some(fact) =
                        facts::date_sort_fact(definition, date, has_time).map_err(|_| ())?
                    {
                        result.sorts.push(fact);
                        result.exact.push(facts::date_facts_marker(definition));
                    }
                }
                Some(_) => return Err(()),
            }
        }
        "GraphqlBooleanPropertyValue"
        | "GraphqlNumberPropertyValue"
        | "GraphqlStringPropertyValue"
        | "GraphqlLinkPropertyValue" => {}
        _ => return Err(()),
    }
    Ok((definition, result))
}

fn snapshot(
    value: &CacheValue,
    updates: &BTreeMap<EntityKey<'static>, Record>,
) -> Result<PropertyFacts, ()> {
    let CacheValue::List(properties) = value else {
        return Err(());
    };
    let mut definitions = BTreeSet::new();
    let mut result = PropertyFacts::default();
    for property in properties {
        let CacheValue::Ref(key) = property else {
            return Err(());
        };
        // New completeness comes only from values selected in this response,
        // never a truncated fragment merged with older stored property values.
        let (definition, facts) = row_facts(key, updates.get(key).ok_or(())?)?;
        if !definitions.insert(definition) {
            return Err(());
        }
        result.extend(&facts);
    }
    Ok(result)
}

fn mutation_owners(
    schema: &cache_core::meta::Schema,
    query: &str,
    operation: Option<&str>,
    variables: &Map<String, Value>,
    data: &Value,
) -> Result<BTreeMap<EntityKey<'static>, RecordKey>, SoupFilterCacheAdapterError> {
    let doc = parsed_document(query).map_err(error)?;
    let op = doc.operation(operation).map_err(error)?;
    let mut owners = BTreeMap::new();
    if op.kind != OperationKind::Mutation {
        return Ok(owners);
    }
    let mut fields = Vec::new();
    crate::collect_applicable_fields(
        schema,
        &op.selection_set,
        schema.mutation_root().unwrap_or(""),
        &mut fields,
    );
    for field in fields {
        if field.name != "setEntityProperty" {
            continue;
        }
        let args = resolve_args(field, variables).map_err(error)?;
        let Some(input) = args.get("input").and_then(Value::as_object) else {
            continue;
        };
        let Some((kind, id)) = input
            .get("entityType")
            .and_then(Value::as_str)
            .zip(input.get("entityId").and_then(Value::as_str))
        else {
            continue;
        };
        let Some(parent) = parent_key(kind, id) else {
            continue;
        };
        let Some(value) = data.get(&field.response_key) else {
            continue;
        };
        let mut selections = Vec::new();
        crate::collect_applicable_fields(
            schema,
            &field.selection_set,
            "GraphqlProperty",
            &mut selections,
        );
        let Some(id) = selections
            .iter()
            .find(|f| f.name == "id")
            .and_then(|f| value.get(&f.response_key))
            .and_then(Value::as_str)
        else {
            continue;
        };
        owners.insert(EntityKey(format!("GraphqlProperty:{id}").into()), parent);
    }
    Ok(owners)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    /// Owner lookups on this thread, which tests read to pin how many a write
    /// runs: each reads the sort index of every profile.
    pub(super) static OWNER_LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

async fn owners<S: DurableRead>(
    storage: &S,
    property: &EntityKey<'_>,
    definition: Uuid,
) -> Result<Vec<RecordKey>, ProjectionError<S::Error>> {
    #[cfg(all(test, not(target_arch = "wasm32")))]
    OWNER_LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
    let mut result = Vec::new();
    for (profile, partitions, sort) in [
        (
            vocabulary::profile_v6(),
            vec![
                vocabulary::document_partition(),
                vocabulary::project_partition(),
                vocabulary::chat_partition(),
                vocabulary::database_row_partition(),
            ],
            vocabulary::updated_at(),
        ),
        (
            facts::mail_profile(),
            vec![item_filter_index::mail::partition()],
            item_filter_index::mail::token("mail-all-ts"),
        ),
    ] {
        let predicate = PredicateExpr::Exact {
            attribute: facts::row_attribute(definition),
            value: ExactValue::utf8(property.as_ref()).map_err(error)?,
        };
        let query = ValidatedIndexQuery::new(IndexQuery {
            profile,
            partitions: partitions
                .into_iter()
                .map(|partition| PartitionPredicate {
                    partition,
                    predicate: predicate.clone(),
                })
                .collect(),
            sort_attribute: sort,
            sort_direction: SortDirection::Asc,
            tie_break_direction: SortDirection::Asc,
            limit: 2,
            sort_key: None,
        })
        .map_err(error)?;
        result.extend(
            storage
                .storage()
                .reconcile_predicate_index(&query, &[])
                .await
                .map_err(ProjectionError::Storage)?
                .keys,
        );
    }
    // A property row has one canonical owning entity. Refuse contradictory
    // ownership instead of scanning or updating a truncated owner set.
    if result.len() > 1 {
        return Err(error("property projection has multiple owners").into());
    }
    Ok(result)
}

pub(super) async fn prepare<S: DurableRead>(
    storage: &S,
    response: &WriteResponse<'_>,
    reuse: bool,
) -> Result<BTreeMap<RecordKey, Changes>, ProjectionError<S::Error>> {
    let (schema, query, operation, variables, data) = (
        response.schema(),
        response.query(),
        response.operation(),
        response.variables(),
        response.data(),
    );
    let updates = response.updates()?;
    let mut result: BTreeMap<RecordKey, Changes> = BTreeMap::new();
    let mut snapshot_children = BTreeSet::new();
    // Every `properties` field lists its own entity's properties, so a
    // property listed under any other entity (an initiative, an agent session)
    // belongs to that entity, which has no index document to update. Looking
    // its owner up in the index would find none, after walking the sort index.
    let mut unindexed_children = BTreeSet::new();
    for (key, record) in updates {
        if !is_parent(key) {
            if let Some(CacheValue::List(properties)) = record.fields.get("properties") {
                unindexed_children.extend(properties.iter().filter_map(|v| {
                    if let CacheValue::Ref(key) = v {
                        Some(key.clone())
                    } else {
                        None
                    }
                }));
            }
            continue;
        }
        if let Some(CacheValue::Bool(favorite)) = record.fields.get("isFavorited") {
            let change = result
                .entry(RecordKey::new(key.to_string()).map_err(error)?)
                .or_default();
            change.favorite = Some(*favorite);
            if key.as_ref().starts_with("GraphqlSoupChannel:") {
                change.snapshot = Some(Ok(PropertyFacts::default()));
            }
        }
        if let Some(properties) = record.fields.get("properties") {
            if let CacheValue::List(properties) = properties {
                snapshot_children.extend(properties.iter().filter_map(|v| {
                    if let CacheValue::Ref(key) = v {
                        Some(key.clone())
                    } else {
                        None
                    }
                }));
            }
            result
                .entry(RecordKey::new(key.to_string()).map_err(error)?)
                .or_default()
                .snapshot = Some(snapshot(properties, updates));
        }
    }
    let routed = mutation_owners(schema, query, operation, variables, data)?;
    for (key, parent) in &routed {
        if updates
            .get(key)
            .is_none_or(|record| !record.fields.contains_key("value"))
        {
            // A successful explicit property mutation with an ID-only response
            // is not evidence that the old value survived unchanged.
            result.entry(parent.clone()).or_default().snapshot = Some(Err(()));
        }
    }
    for (key, update) in updates {
        if !key.as_ref().starts_with("GraphqlProperty:")
            || !update.fields.contains_key("value")
            || snapshot_children.contains(key)
            || (unindexed_children.contains(key) && !routed.contains_key(key))
        {
            continue;
        }
        let mut record = if reuse {
            storage
                .read_records(std::slice::from_ref(key))
                .await
                .map_err(ProjectionError::Storage)?
                .pop()
                .flatten()
                .unwrap_or_default()
        } else {
            Record::default()
        };
        record.merge(update.clone());
        let Some(definition) = definition(&record) else {
            if let Some(parent) = routed.get(key) {
                result.entry(parent.clone()).or_default().snapshot = Some(Err(()));
            }
            continue;
        };
        let parents = if let Some(parent) = routed.get(key) {
            vec![parent.clone()]
        } else if reuse {
            owners(storage, key, definition).await?
        } else {
            vec![]
        };
        for parent in parents {
            result
                .entry(parent)
                .or_default()
                .values
                .insert(definition, row_facts(key, &record).map(|(_, facts)| facts));
        }
    }
    Ok(result)
}

pub(super) async fn deletion_updates<S: DurableRead>(
    storage: &S,
    keys: &[String],
) -> Result<Vec<ProjectionMutation>, ProjectionError<S::Error>> {
    let mut result = Vec::new();
    for key in keys
        .iter()
        .filter(|key| key.starts_with("GraphqlProperty:"))
    {
        let key = EntityKey(key.clone().into());
        let Some(record) = storage
            .read_records(std::slice::from_ref(&key))
            .await
            .map_err(ProjectionError::Storage)?
            .pop()
            .flatten()
        else {
            continue;
        };
        let Some(definition) = definition(&record) else {
            continue;
        };
        for parent in owners(storage, &key, definition).await? {
            let Some(state) = storage
                .read_projection_states(std::slice::from_ref(&parent))
                .await
                .map_err(ProjectionError::Storage)?
                .pop()
                .flatten()
            else {
                continue;
            };
            result.push(incomplete(
                parent,
                state.profile().clone(),
                state.partition().clone(),
            ));
        }
    }
    Ok(result)
}
