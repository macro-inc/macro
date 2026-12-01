//! The runtime's use cases over their ports.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use entity_access::domain::models::{EntityAccessReceipt, EntityPermission};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::ViewAccessLevel;

use crate::domain::error::ArtifactError;
use crate::domain::runtime_api::ArtifactRuntimeApi;
use crate::domain::runtime_models::{
    Admission, CREDENTIAL_LIFETIME, MAX_RAIL_PINS, PageCredential, RailPin, ViewerConsent,
    ViewerLevel,
};
use crate::domain::runtime_ports::{
    ArtifactAccess, CredentialIssuer, CredentialLimiter, RailPins, ViewerConsents,
};

/// The runtime service over its adapters.
pub struct ArtifactRuntimeService<Issuer, Limiter, Consents, Pins, Access> {
    issuer: Issuer,
    limiter: Limiter,
    consents: Consents,
    pins: Pins,
    access: Access,
}

impl<Issuer, Limiter, Consents, Pins, Access>
    ArtifactRuntimeService<Issuer, Limiter, Consents, Pins, Access>
{
    /// The service over its adapters.
    pub fn new(
        issuer: Issuer,
        limiter: Limiter,
        consents: Consents,
        pins: Pins,
        access: Access,
    ) -> Self {
        Self {
            issuer,
            limiter,
            consents,
            pins,
            access,
        }
    }
}

/// The signed-in person a receipt is for. A bot, an internal caller or a
/// visitor has no access of their own to lend a page.
fn person(
    receipt: &EntityAccessReceipt<ViewAccessLevel>,
) -> Result<&MacroUserIdStr<'static>, ArtifactError> {
    receipt
        .get_authenticated_user()
        .map_err(|_| ArtifactError::NoActingUser)
}

/// The receipt's level on the artifact document.
fn level(receipt: &EntityAccessReceipt<ViewAccessLevel>) -> Result<ViewerLevel, ArtifactError> {
    match receipt.entity_permission() {
        EntityPermission::AccessLevel { access_level } => {
            Ok(ViewerLevel::from_access(*access_level))
        }
        _ => Err(ArtifactError::NotFound),
    }
}

impl<Issuer, Limiter, Consents, Pins, Access> ArtifactRuntimeApi
    for ArtifactRuntimeService<Issuer, Limiter, Consents, Pins, Access>
where
    Issuer: CredentialIssuer,
    Limiter: CredentialLimiter,
    Consents: ViewerConsents,
    Pins: RailPins,
    Access: ArtifactAccess,
{
    #[tracing::instrument(
        name = "artifact.credential",
        skip_all,
        fields(
            document_id = %receipt.entity().entity_id,
            level = tracing::field::Empty,
            scope = tracing::field::Empty,
            limited = tracing::field::Empty,
            consented = tracing::field::Empty,
        ),
        err
    )]
    async fn credential(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<PageCredential, ArtifactError> {
        let span = tracing::Span::current();
        let document_id = &receipt.entity().entity_id;
        let user = person(receipt)?;
        let level = level(receipt)?;
        let scope = level.scope();
        span.record("level", level.as_str());
        span.record("scope", scope.as_str());
        let artifact_id =
            uuid::Uuid::parse_str(document_id).map_err(|_| ArtifactError::NotFound)?;

        let admission = self.limiter.admit(document_id, user).await?;
        span.record("limited", matches!(admission, Admission::Limited { .. }));
        if let Admission::Limited { retry_after } = admission {
            return Err(ArtifactError::RateLimited {
                retry_after_seconds: retry_after.as_secs().max(1),
            });
        }

        let consent = self.consents.live(document_id, user).await?;
        let credential = self
            .issuer
            .issue(user, artifact_id, scope, CREDENTIAL_LIFETIME)
            .await?;
        span.record("consented", consent.is_some());
        Ok(PageCredential {
            credential,
            scope,
            level,
            consent,
        })
    }

    #[tracing::instrument(
        name = "artifact.consent.read",
        skip_all,
        fields(document_id = %receipt.entity().entity_id),
        err
    )]
    async fn consent(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Option<ViewerConsent>, ArtifactError> {
        let user = person(receipt)?;
        self.consents.live(&receipt.entity().entity_id, user).await
    }

    #[tracing::instrument(
        name = "artifact.consent.grant",
        skip_all,
        fields(document_id = %receipt.entity().entity_id),
        err
    )]
    async fn grant_consent(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        now: DateTime<Utc>,
    ) -> Result<ViewerConsent, ArtifactError> {
        let user = person(receipt)?;
        self.consents
            .grant(&receipt.entity().entity_id, user, now)
            .await
    }

    #[tracing::instrument(
        name = "artifact.consent.revoke",
        skip_all,
        fields(document_id = %receipt.entity().entity_id),
        err
    )]
    async fn revoke_consent(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        let user = person(receipt)?;
        self.consents
            .revoke(&receipt.entity().entity_id, user, now)
            .await
    }

    #[tracing::instrument(
        name = "artifact.pins",
        skip_all,
        fields(stored = tracing::field::Empty, shown = tracing::field::Empty),
        err
    )]
    async fn pins(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<RailPin>, ArtifactError> {
        let stored = self.pins.list(user).await?;
        let span = tracing::Span::current();
        span.record("stored", stored.len());
        if stored.is_empty() {
            span.record("shown", 0);
            return Ok(stored);
        }
        // A pin stays stored when access ends, so it comes back if access
        // does; it shows only while the person can open the artifact.
        let ids = stored
            .iter()
            .map(|pin| pin.document_id.clone())
            .collect::<Vec<_>>();
        let openable = self.access.openable(user, &ids).await?;
        let shown = stored
            .into_iter()
            .filter(|pin| openable.contains(&pin.document_id))
            .collect::<Vec<_>>();
        span.record("shown", shown.len());
        Ok(shown)
    }

    #[tracing::instrument(
        name = "artifact.pin",
        skip_all,
        fields(document_id = %receipt.entity().entity_id),
        err
    )]
    async fn pin(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        let user = person(receipt)?;
        let document_id = &receipt.entity().entity_id;
        let shown = self.pins(user).await?;
        if shown.iter().any(|pin| &pin.document_id == document_id) {
            return Ok(());
        }
        if shown.len() >= MAX_RAIL_PINS {
            return Err(ArtifactError::TooManyPins(MAX_RAIL_PINS));
        }
        self.pins.pin(user, document_id, now).await
    }

    #[tracing::instrument(name = "artifact.unpin", skip_all, fields(%document_id), err)]
    async fn unpin(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> Result<(), ArtifactError> {
        self.pins.unpin(user, document_id).await
    }
}
