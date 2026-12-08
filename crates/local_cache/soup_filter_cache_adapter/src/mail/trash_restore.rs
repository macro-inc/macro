//! Bounded pre-Trash state captured in the host's existing enqueue turn.

use crate::parsed_document::parsed_document;
use cache_core::{
    document::{OperationKind, Selection, resolve_arg},
    engine::{Engine, EngineError},
    record_selection::{SelectedRecord, cache::RecordSelectionCache},
    store::Storage,
    value::EntityKey,
};
use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

const MAX_THREADS: usize = 32;
pub(super) const SELECTION: &str = include_str!("trash_restore.graphql");

/// Complete Mail membership read before a newly queued Trash installs its
/// optimistic layer. Hosts publish it only for a newly inserted queue UUID.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailTrashRestoreSnapshot {
    /// Owner generation that admitted the read and the Trash together.
    pub generation: Uuid,
    /// Only complete email records with existing Mail membership.
    pub records: Vec<SelectedRecord>,
}

fn thread_keys(
    query: &str,
    operation: Option<&str>,
    variables: &Map<String, Value>,
) -> Option<Vec<EntityKey<'static>>> {
    let document = parsed_document(query).ok()?;
    let operation = document.operation(operation).ok()?;
    if operation.kind != OperationKind::Mutation
        || operation.name.as_deref() != Some("SetEmailThreadFolderStates")
    {
        return None;
    }
    // Only the ordinary single-field mailbox mutation opts in. Other shapes
    // keep the existing Undo fallback without broadening the capture.
    let [Selection::Field(field)] = operation.selection_set.as_ref() else {
        return None;
    };
    if field.name != "setEmailThreadFolderStates" || !field.conditions.is_empty() {
        return None;
    }
    let (_, argument) = field.arguments.iter().find(|(name, _)| name == "input")?;
    let input = resolve_arg(argument, variables).ok()?;
    if input.get("field")?.as_str()? != "TRASHED" || !input.get("value")?.as_bool()? {
        return None;
    }
    let ids = input.get("threadIds")?.as_array()?;
    if ids.is_empty() || ids.len() > MAX_THREADS {
        return None;
    }
    ids.iter()
        .map(|id| {
            let id = id.as_str()?;
            Uuid::parse_str(id).ok()?;
            Some(EntityKey::entity(super::TYPE, &[id]))
        })
        .collect()
}

/// Read at most one mailbox batch while the caller still owns the engine
/// lock, after accepting `generation` and before enqueueing the Trash.
/// Unsupported shapes omit this optimization. Hosts may ignore recoverable
/// read failures, but must preserve their physical-reset error handling.
pub async fn capture<S: Storage>(
    engine: &mut Engine<S>,
    selections: &mut RecordSelectionCache,
    generation: Uuid,
    query: &str,
    operation: Option<&str>,
    variables: &Map<String, Value>,
) -> Result<Option<EmailTrashRestoreSnapshot>, EngineError<S::Error>> {
    let Some(keys) = thread_keys(query, operation, variables) else {
        return Ok(None);
    };
    let selection = selections.get(
        engine.schema(),
        SELECTION.to_owned(),
        "EmailTrashRestoreFields".to_owned(),
    )?;
    let selected = engine.read_records_by_keys(&selection, &keys).await?;
    // A repeated Trash after the earlier queue entry settled can look like a
    // new UUID insertion. Already-empty Mail state is never an Undo snapshot.
    let records: Vec<_> = selected
        .value
        .into_iter()
        .filter(|row| {
            ["mailAllPreview", "mailDraftPreview", "mailSentPreview"]
                .iter()
                .any(|field| {
                    row.record
                        .get(*field)
                        .and_then(|preview| preview.get("id"))
                        .and_then(Value::as_str)
                        .is_some()
                })
        })
        .collect();
    Ok((!records.is_empty()).then_some(EmailTrashRestoreSnapshot {
        generation,
        records,
    }))
}
