//! A network query write computed while it only reads, and written in a
//! short step after.
//!
//! The write of a query's network answer does what a hydrate does, then
//! registers the query's dependencies and reports the operations it changed.
//! [`Engine::stage_write`] does the reading and merging, and writes nothing,
//! so a host can run reads between it and [`Engine::commit_staged_write`],
//! which only writes. As for [`super::StagedHydrate`], a staged write holds
//! while nothing was written: the host checks its storage did not change,
//! and [`Engine::staged_write_current`] checks the engine did not.

use super::*;

/// A query write, computed from storage as it stood when staged.
pub struct StagedWrite {
    plan: PersistPlan,
    /// The operation the response was normalized for, with the records it
    /// read, installed when it commits.
    registered: Option<OpId>,
    dependencies: QueryDependencies,
    completeness: DependencyCompleteness,
    identity: Option<String>,
    revision: CacheRevision,
    /// Installing a schema changes neither revision nor storage, so the
    /// staged write also holds only for the schema it was computed with.
    schema: std::sync::Arc<crate::meta::Schema>,
}

impl<S: Storage> Engine<S> {
    /// Reads and computes everything [`Self::write_normalized_query`] would
    /// write for `normalized`, and writes nothing. It takes `normalized` once
    /// it stages, and leaves it for the whole write otherwise. `Ok(None)`
    /// means the write runs whole at commit: it is not a query, it would bind
    /// or switch the account, optimistic layers compose with it, or the
    /// response was normalized under another schema. An error is one the
    /// whole write would meet too, in the same order; a host should run
    /// nothing before the commit, which then reports it, since a failed read
    /// may already have marked storage for reset.
    pub async fn stage_write(
        &mut self,
        write: NetworkWrite<'_>,
        normalized: &mut Option<NormalizedResponse>,
        projections: &[ProjectionMutation],
    ) -> Result<Option<StagedWrite>, EngineError<S::Error>> {
        let Some(current) = normalized.as_ref() else {
            return Ok(None);
        };
        if !std::sync::Arc::ptr_eq(&current.schema, &self.schema) {
            return Ok(None);
        }
        // Normalizing parsed the document, so this reads no storage either.
        if Self::document(&mut self.docs, write.query)?
            .operation(write.operation_name)?
            .kind
            != OperationKind::Query
        {
            return Ok(None);
        }
        self.ensure_revision_can_advance()?;
        self.hydrate_optimistic().await?;
        if !self.optimistic.is_empty() {
            return Ok(None);
        }
        if let Some(observed) = write.identity
            && self.bound_identity().await? != IdentityState::Bound(observed.to_owned())
        {
            return Ok(None);
        }
        let Some(normalized) = normalized.take() else {
            return Ok(None);
        };
        let NormalizedResponse {
            result, registered, ..
        } = normalized;
        let NormalizeResult {
            mut updates,
            dependencies,
            completeness,
        } = result;
        let doc = Self::document(&mut self.docs, write.query)?;
        let op = doc.operation(write.operation_name)?;
        Self::complete_network_records(
            &self.schema,
            self.response_records,
            op,
            (write.variables, write.data),
            &mut updates,
            true,
            false,
        )?;
        let plan = self.plan_persist(updates, projections).await?;
        Ok(Some(StagedWrite {
            plan,
            registered,
            dependencies,
            completeness,
            identity: write.identity.map(str::to_owned),
            revision: self.revision,
            schema: std::sync::Arc::clone(&self.schema),
        }))
    }

    /// Whether nothing the engine holds changed since `staged` was staged.
    /// The host checks storage itself; together they let the staged write
    /// commit as the whole write would have now.
    pub fn staged_write_current(&self, staged: &StagedWrite) -> bool {
        self.revision == staged.revision
            && std::sync::Arc::ptr_eq(&self.schema, &staged.schema)
            && self.optimistic_hydrated
            && self.optimistic.is_empty()
            && staged.identity.as_ref().is_none_or(|observed| {
                matches!(&self.identity, IdentityState::Bound(bound) if bound == observed)
            })
            && self.revision.checked_successor().is_some()
    }

    /// Writes a staged write with the same `projections` it was staged with,
    /// and registers its query as the whole write does. Call it only while
    /// [`Self::staged_write_current`] holds and storage is as it was when
    /// staged. The operations it reports are those registered now, so a
    /// read that registered one between the halves hears of the write.
    pub async fn commit_staged_write(
        &mut self,
        staged: StagedWrite,
        origin_op: Option<OpId>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<WriteResult, EngineError<S::Error>> {
        debug_assert!(self.staged_write_current(&staged));
        let StagedWrite {
            plan,
            registered,
            dependencies,
            completeness,
            ..
        } = staged;
        let PersistedChanges {
            field_changes,
            changed,
            revision,
            revision_advanced,
            search_changed_buckets,
            viewer_fields,
        } = self.apply_persist(plan, projections).await?;
        let mut affected_ops = self.deps.ops_for_changes(&changed, &viewer_fields);
        if let Some(origin) = origin_op {
            affected_ops.remove(&origin);
        }
        if let Some(op_id) = registered {
            if completeness == DependencyCompleteness::Exact {
                self.deps.set_query_deps(op_id, dependencies);
            } else {
                self.deps.set_op_broad(op_id);
            }
        }
        Ok(WriteResult {
            field_changes: Some(field_changes),
            identity_errors: Vec::new(),
            unwritable_response: None,
            mutation_uuid: None,
            revision,
            revision_advanced,
            search_changed_buckets: Some(search_changed_buckets),
            changed,
            affected_ops,
            reset: false,
            revalidations: Vec::new(),
        })
    }
}
