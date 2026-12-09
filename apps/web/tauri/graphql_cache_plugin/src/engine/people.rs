//! Native person-policy calls retain the shared engine lock through admission.
use super::{EngineHandle, EngineParts, WriteResultWire, wire_write_result};
use cache_core::{
    engine::HydrationScope,
    people::{
        ContextState, ContextUpdate, PeopleReferenceRequest, PeopleReferenceResult, PeopleSearch,
        PeopleSearchResult,
    },
};

impl EngineHandle {
    /// Capture contact-write admission and a bounded optional cached-ID page.
    pub async fn contact_snapshot(
        &self,
        request: cache_core::people::sync::ContactSnapshotRequest,
    ) -> Result<cache_core::people::sync::ContactSnapshot, String> {
        self.ready_read()
            .await?
            .engine_mut()?
            .contact_snapshot(&request)
            .await
            .map_err(|error| error.to_string())
    }
    /// Remove only requested nonmembers, guarded against intervening authority.
    /// Only the contact backfill verifies, so it runs as a background command:
    /// a contact write that goes first changes the fence, and the backfill
    /// verifies that window again.
    pub async fn contact_reconcile(
        &self,
        request: cache_core::people::sync::ContactReconcile,
    ) -> Result<WriteResultWire, String> {
        let mut state = self.snapshot_background_write().await?;
        let EngineParts { engine, ops, .. } = state.parts_mut()?;
        let result = engine
            .reconcile_contacts(&request)
            .await
            .map_err(|error| error.to_string())?;
        Ok(wire_write_result(ops, result))
    }
    /// Execute bounded local SQL without allowing account rebinding or remote fallback.
    pub async fn people_read_sql(
        &self,
        request: cache_core::people::sql::PeopleSqlRequest,
    ) -> Result<cache_core::people::sql::PeopleSqlResult, String> {
        self.ready_read()
            .await?
            .engine_mut()?
            .read_people_sql(&request)
            .await
            .map_err(|error| error.to_string())
    }

    /// Resolve full-directory label evidence while retaining only bounded witnesses.
    pub async fn people_resolve_references(
        &self,
        request: PeopleReferenceRequest,
    ) -> Result<PeopleReferenceResult, String> {
        self.ready_read()
            .await?
            .engine_mut()?
            .resolve_people_references(&request)
            .await
            .map_err(|error| error.to_string())
    }

    /// Inspect the local context publication state without materializing people.
    pub async fn people_context(&self, scope: HydrationScope) -> Result<ContextState, String> {
        self.ready_read()
            .await?
            .engine_mut()?
            .people_context_state(&scope)
            .await
            .map_err(|error| error.to_string())
    }
    /// Apply one bounded context operation under the same account/generation lock.
    pub async fn people_update(&self, update: ContextUpdate) -> Result<WriteResultWire, String> {
        let mut state = self.snapshot_write().await?;
        let EngineParts {
            engine,
            ops,
            commits,
            ..
        } = state.parts_mut()?;
        let result = engine
            .update_people_context(&update)
            .await
            .map_err(|error| error.to_string())?;
        self.commits.settle(commits, || None);
        self.publish_bound_generation(engine);
        Ok(wire_write_result(ops, result))
    }
    /// Stream contacts into the shared core's bounded ranked result.
    pub async fn people_search(&self, request: PeopleSearch) -> Result<PeopleSearchResult, String> {
        self.ready_read()
            .await?
            .engine_mut()?
            .search_people(&request)
            .await
            .map_err(|error| error.to_string())
    }
}
