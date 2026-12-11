//! Task-specific reciprocal relationships and derived blocked-state replay.

use cache_core::document::Selection;
use cache_core::replay::{ReplayContext, ReplayRead, ReplayStep};
use cache_core::task_dependency::{TaskDependencyChange, TaskDependencyRecipe};
use cache_core::value::EntityKey;
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

const DEPENDS_ON: &str = "00000001-0000-0000-0000-000000000007";
const BLOCKING: &str = "00000001-0000-0000-0000-000000000017";
const STATUS: &str = "00000001-0000-0000-0000-000000000002";
const COMPLETED: &str = "00000001-0000-0000-0002-000000000004";
const CANCELED: &str = "00000001-0000-0000-0002-000000000005";
const STATE_TYPE: &str = "GraphqlTaskDependencyState";

fn field<'a>(
    selections: &'a [Selection],
    name: &str,
) -> Option<&'a cache_core::document::FieldNode> {
    selections.iter().find_map(|selection| match selection {
        Selection::Field(node) if node.name == name => Some(node),
        Selection::Fragment { selection_set, .. } => field(selection_set, name),
        _ => None,
    })
}

fn property<'a>(state: &'a Json, definition: &str) -> Option<&'a Json> {
    state
        .get("properties")?
        .as_array()?
        .iter()
        .find(|property| {
            property.get("propertyDefinitionId").and_then(Json::as_str) == Some(definition)
        })
}

fn references(state: &Json, definition: &str) -> Vec<String> {
    property(state, definition)
        .and_then(|property| property["value"]["references"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|reference| reference["entityId"].as_str().map(str::to_owned))
        .collect()
}

fn replace_property(state: &mut Json, new: Json) {
    if let Some(properties) = state["properties"].as_array_mut() {
        properties
            .retain(|property| property["propertyDefinitionId"] != new["propertyDefinitionId"]);
        properties.push(new);
    }
}

fn relationship(state: &Json, definition: &str, ids: &[String]) -> Json {
    let id = property(state, definition)
        .and_then(|property| property["id"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            format!(
                "optimistic-property:DOCUMENT:{}:{definition}",
                state["id"].as_str().unwrap_or_default()
            )
        });
    let value = if ids.is_empty() {
        Json::Null
    } else {
        json!({"__typename":"GraphqlEntityReferencePropertyValue", "references":ids.iter().map(|id| json!({
            "entityId":id,"entityType":"TASK","specificMessageId":null
        })).collect::<Vec<_>>()})
    };
    json!({"id":id,"propertyDefinitionId":definition,
        "displayName":if definition == DEPENDS_ON { "Blocked by" } else { "Blocking" },
        "dataType":"ENTITY","isMultiSelect":true,"isSystem":true,"isMetadata":false,
        "specificEntityType":"TASK","value":value})
}

/// Closed by the group of the selected Status options the value carries; a
/// value cached without them falls back to the system Completed and Canceled
/// options.
fn closed(state: &Json) -> bool {
    let Some(value) = property(state, STATUS).map(|property| &property["value"]) else {
        return false;
    };
    let groups = value["selectedOptions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|option| option["group"].as_str())
        .collect::<Vec<_>>();
    if !groups.is_empty() {
        return groups
            .iter()
            .any(|group| matches!(*group, "completed" | "canceled"));
    }
    value["optionIds"].as_array().is_some_and(|ids| {
        ids.iter()
            .any(|id| matches!(id.as_str(), Some(COMPLETED | CANCELED)))
    })
}

fn definition(change: &TaskDependencyChange) -> &'static str {
    match change {
        TaskDependencyChange::DependsOn { .. } | TaskDependencyChange::DependsOnDelta { .. } => {
            DEPENDS_ON
        }
        TaskDependencyChange::Blocking { .. } | TaskDependencyChange::BlockingDelta { .. } => {
            BLOCKING
        }
        TaskDependencyChange::Status { .. } => STATUS,
    }
}

fn desired_targets(primary: &Json, change: &TaskDependencyChange) -> Vec<String> {
    match change {
        TaskDependencyChange::DependsOn { target_ids }
        | TaskDependencyChange::Blocking { target_ids } => target_ids.clone(),
        TaskDependencyChange::DependsOnDelta {
            add_ids,
            remove_ids,
        }
        | TaskDependencyChange::BlockingDelta {
            add_ids,
            remove_ids,
        } => references(primary, definition(change))
            .into_iter()
            .chain(add_ids.iter().cloned())
            .filter(|id| !remove_ids.contains(id))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        TaskDependencyChange::Status { .. } => vec![],
    }
}

fn read(id: &str, selections: &[Selection]) -> ReplayRead {
    ReplayRead {
        key: EntityKey::entity(STATE_TYPE, &[id]),
        type_name: STATE_TYPE.into(),
        selections: selections.to_vec(),
    }
}
// Policy metadata does not participate in reciprocal graph replay. Retained caches
// can lack newly selected policy fields; replay must neither require nor invent them.
fn graph_selections(selections: &[Selection]) -> Vec<Selection> {
    selections
        .iter()
        .filter_map(|selection| match selection {
            Selection::Field(node) => matches!(
                node.name.as_str(),
                "__typename"
                    | "id"
                    | "isBlocked"
                    | "visibleBlockerIds"
                    | "openBlockerIds"
                    | "properties"
            )
            .then(|| selection.clone()),
            Selection::Fragment {
                type_condition,
                conditions,
                selection_set,
            } => Some(Selection::Fragment {
                type_condition: type_condition.clone(),
                conditions: conditions.clone(),
                selection_set: graph_selections(selection_set).into(),
            }),
        })
        .collect()
}

/// Replay authored task intent against canonical facts plus surviving earlier layers.
/// Only authoritative visibility evidence permits exposing individual blocker facts.
pub fn replay(context: ReplayContext<'_>) -> Result<ReplayStep, String> {
    let recipe: TaskDependencyRecipe =
        serde_json::from_value(context.recipe.clone()).map_err(|error| error.to_string())?;
    let selections = field(context.selections, "setTaskProperty")
        .and_then(|node| field(&node.selection_set, "tasks"))
        .map(|node| graph_selections(&node.selection_set))
        .ok_or_else(|| "task recipe requires setTaskProperty.tasks".to_owned())?;
    let primary_read = read(&recipe.task_id, &selections);
    let Some(primary) = context.records.get(&primary_read.key) else {
        return Ok(ReplayStep::Read(vec![primary_read]));
    };
    let Some(primary) = primary else {
        return Ok(ReplayStep::Complete {
            data: json!({"setTaskProperty":{"property":context.authored["setTaskProperty"]["property"]}}),
            allow_missing_parents: true,
        });
    };
    let definition = definition(&recipe.change);
    let targets = desired_targets(primary, &recipe.change);
    let mut authored_property = context.authored["setTaskProperty"]["property"].clone();
    if authored_property["propertyDefinitionId"].as_str() != Some(definition) {
        return Err("task recipe property does not match authored response".into());
    }
    authored_property["value"] = match &recipe.change {
        TaskDependencyChange::Status { option_ids } => {
            let mut value =
                json!({"__typename":"GraphqlSelectOptionPropertyValue","optionIds":option_ids});
            // Keep the option rows (group, owner, source) the client authored.
            if let Some(options) = authored_property["value"].get("selectedOptions") {
                value["selectedOptions"] = options.clone();
            }
            value
        }
        _ => relationship(primary, definition, &targets)["value"].clone(),
    };
    let mut ids = BTreeSet::from([recipe.task_id.clone()]);
    ids.extend(references(primary, DEPENDS_ON));
    ids.extend(references(primary, BLOCKING));
    ids.extend(targets.iter().cloned());
    let missing = ids
        .iter()
        .map(|id| read(id, &selections))
        .filter(|read| !context.records.contains_key(&read.key))
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Ok(ReplayStep::Read(missing));
    }
    let mut states = ids
        .iter()
        .filter_map(|id| {
            context
                .records
                .get(&EntityKey::entity(STATE_TYPE, &[id.as_str()]))?
                .clone()
                .map(|state| (id.clone(), state))
        })
        .collect::<BTreeMap<_, _>>();
    let before = states.clone();
    let old_targets = references(primary, definition);
    if let Some(primary) = states.get_mut(&recipe.task_id) {
        replace_property(primary, authored_property.clone());
    }
    if definition != STATUS {
        let inverse = if definition == DEPENDS_ON {
            BLOCKING
        } else {
            DEPENDS_ON
        };
        for id in old_targets
            .iter()
            .chain(targets.iter())
            .collect::<BTreeSet<_>>()
        {
            if let Some(target) = states.get_mut(id) {
                let mut links = references(target, inverse);
                links.retain(|id| id != &recipe.task_id);
                if targets.contains(id) {
                    links.push(recipe.task_id.clone());
                }
                let property = relationship(target, inverse, &links);
                replace_property(target, property);
            }
        }
    }
    let tasks = ids
        .into_iter()
        .filter_map(|id| {
            let mut state = states.get(&id)?.clone();
            let old = &before[&id];
            let old_blockers = references(old, DEPENDS_ON);
            let blockers = references(&state, DEPENDS_ON);
            let visible = blockers
                .iter()
                .filter(|blocker| {
                    old["visibleBlockerIds"]
                        .as_array()
                        .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(blocker)))
                })
                .cloned()
                .collect::<BTreeSet<_>>();
            let mut uncertain = false;
            let open = blockers
                .iter()
                .filter(|blocker| {
                    if !visible.contains(*blocker) {
                        uncertain |= !old_blockers.contains(blocker)
                            || old["isBlocked"].as_bool() != Some(false);
                        return false;
                    }
                    // Only the authored status supersedes server facts about completion/deletion.
                    if definition == STATUS
                        && *blocker == &recipe.task_id
                        && let Some(state) = states.get(*blocker)
                    {
                        return !closed(state);
                    }
                    old["openBlockerIds"]
                        .as_array()
                        .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(blocker)))
                })
                .cloned()
                .collect::<Vec<_>>();
            state["isBlocked"] = json!(uncertain || !open.is_empty());
            state["openBlockerIds"] = json!(open);
            state["visibleBlockerIds"] = json!(visible);
            Some(state)
        })
        .collect::<Vec<_>>();
    Ok(ReplayStep::Complete {
        data: json!({"setTaskProperty":{"property":authored_property,"tasks":tasks}}),
        allow_missing_parents: true,
    })
}
