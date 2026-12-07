//! Admission of background responses without changing their account or data scope.

use super::*;

/// Scope captured before starting a background request. Guarded hydration never
/// switches identity or restores a response into a different storage generation.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub struct HydrationScope {
    /// Durable data generation observed before the network request.
    pub storage_generation: Uuid,
    /// Expected authenticated response identity, not a record identifier.
    pub identity: String,
    /// Captured before a contact fetch. Missing fences cannot write contacts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_fence: Option<Uuid>,
}

impl<S: Storage> Engine<S> {
    /// Rejects obsolete background responses before normalization or persistence.
    /// Hosts must retain their engine lock throughout this call. An unbound fresh
    /// cache may bind to this identity; a bound cache may never switch accounts.
    pub async fn hydrate_query_in_scope(
        &mut self,
        write: NetworkWrite<'_>,
        scope: &HydrationScope,
        projections: Vec<ProjectionMutation>,
    ) -> Result<HydrationWriteResult, EngineError<S::Error>> {
        self.hydrate_in_scope(write, Normalization::Pending(None), scope, projections)
            .await
    }

    /// [`Self::hydrate_query_in_scope`] for a response [`Self::normalize_network`]
    /// normalized without a registration.
    pub async fn hydrate_normalized_query_in_scope(
        &mut self,
        write: NetworkWrite<'_>,
        normalized: NormalizedResponse,
        scope: &HydrationScope,
        projections: Vec<ProjectionMutation>,
    ) -> Result<HydrationWriteResult, EngineError<S::Error>> {
        self.hydrate_in_scope(write, Normalization::Done(normalized), scope, projections)
            .await
    }

    async fn hydrate_in_scope(
        &mut self,
        write: NetworkWrite<'_>,
        normalization: Normalization<'_>,
        scope: &HydrationScope,
        projections: Vec<ProjectionMutation>,
    ) -> Result<HydrationWriteResult, EngineError<S::Error>> {
        if !self.admits_hydration_scope(write.identity, scope).await? {
            return Err(EngineError::StaleHydrationScope);
        }
        self.hydrate_query_fenced(write, normalization, projections, scope.contact_fence)
            .await
    }

    /// Whether a hydrate in `scope` answered for `identity` would be written
    /// now, rather than rejected as stale. It writes nothing.
    pub async fn admits_hydration_scope(
        &mut self,
        identity: Option<&str>,
        scope: &HydrationScope,
    ) -> Result<bool, EngineError<S::Error>> {
        Ok(!scope.identity.is_empty()
            && identity == Some(scope.identity.as_str())
            && self.stored_storage_generation().await? == Some(scope.storage_generation)
            && self
                .current_identity()
                .await?
                .is_none_or(|identity| identity == scope.identity))
    }
}
