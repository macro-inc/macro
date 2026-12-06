//! Demand-driven application replay using the preceding effective record layers.

use super::*;
use crate::replay::{OptimisticReplay, ReplayContext, ReplayRead, ReplayStep};

impl<S: Storage> Engine<S> {
    async fn load_replay_record(
        &mut self,
        read: &ReplayRead,
        layers: &[OptimisticLayer],
        staged: &RecordUpdates,
    ) -> Result<Option<Json>, EngineError<S::Error>> {
        let mut keys = BTreeSet::from([read.key.clone()]);
        loop {
            let mut bases = self.load_bases(&keys).await?;
            for key in &keys {
                if let Some(record) = staged.get(key) {
                    bases.insert(key.clone(), record.clone());
                }
            }
            let effective = present_records(effective_records(&bases, layers, &keys));
            let mut deps = BTreeSet::new();
            match crate::denormalize::denormalize_record(
                &self.schema,
                &read.key,
                &read.type_name,
                &read.selections,
                &serde_json::Map::new(),
                &effective,
                &mut deps,
            )? {
                ReadOutcome::Complete(record) => return Ok(Some(record)),
                ReadOutcome::NeedRecords(missing) => {
                    let before = keys.len();
                    keys.extend(missing);
                    if before == keys.len() {
                        return Ok(None);
                    }
                }
                ReadOutcome::Miss { .. } => return Ok(None),
            }
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "replay evaluates a queued operation against preceding staged layers"
    )]
    pub(super) async fn replay_optimistic(
        &mut self,
        hook: OptimisticReplay,
        recipe: &Json,
        authored: &Json,
        query: &str,
        operation_name: Option<&str>,
        variables: &serde_json::Map<String, Json>,
        layers: &[OptimisticLayer],
        staged: &RecordUpdates,
    ) -> Result<(Json, bool), EngineError<S::Error>> {
        let operation = Self::document(&mut self.docs, query)?
            .operation(operation_name)?
            .prepare(variables)?;
        let mut records = BTreeMap::new();
        loop {
            match hook(ReplayContext {
                recipe,
                authored,
                selections: &operation.selection_set,
                records: &records,
            })
            .map_err(EngineError::InvalidOptimisticProjection)?
            {
                ReplayStep::Complete {
                    data,
                    allow_missing_parents,
                } => {
                    return Ok((data, allow_missing_parents));
                }
                ReplayStep::Read(reads) => {
                    let before = records.len();
                    for read in reads {
                        if records.contains_key(&read.key) {
                            continue;
                        }
                        let record = self.load_replay_record(&read, layers, staged).await?;
                        records.insert(read.key, record);
                    }
                    if records.len() == before {
                        return Err(EngineError::InvalidOptimisticProjection(
                            "replay requested no new record identities".into(),
                        ));
                    }
                }
            }
        }
    }
}

/// Only an application replay adapter can make missing explicit parents repairable.
pub(super) fn apply_replayed_links(
    schema: &crate::meta::Schema,
    effective: &mut HashMap<EntityKey<'static>, Record>,
    updates: &mut RecordUpdates,
    patches: &[OptimisticLinkPatch],
    skip_not_applicable: bool,
    allow_missing_parents: bool,
) -> Result<(), LinkPatchError> {
    if !allow_missing_parents {
        apply_link_patches(schema, effective, updates, patches, skip_not_applicable)?;
        return Ok(());
    }
    for patch in patches {
        match apply_link_patches(
            schema,
            effective,
            updates,
            std::slice::from_ref(patch),
            skip_not_applicable,
        ) {
            Err(LinkPatchError::MissingParent(_) | LinkPatchError::MissingField { .. }) => {}
            result => {
                result?;
            }
        }
    }
    Ok(())
}
