//! The runtime's use cases over their ports.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use entity_access::domain::models::{EntityAccessReceipt, EntityPermission};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::{AccessLevel, ViewAccessLevel};

use crate::domain::error::ArtifactError;
use crate::domain::runtime_api::ArtifactRuntimeApi;
use crate::domain::runtime_models::{
    Admission, CREDENTIAL_LIFETIME, HomeWidget, MAX_HOME_WIDGETS, MAX_RAIL_PINS,
    MAX_STORED_HOME_WIDGETS, PageCredential, RailPin, ViewerConsent, ViewerLevel, WidgetSettings,
};
use crate::domain::runtime_ports::{
    ArtifactAccess, CredentialIssuer, CredentialLimiter, HomeWidgets, RailPins, ViewerConsents,
};

/// The runtime service over its adapters.
pub struct ArtifactRuntimeService<Issuer, Limiter, Consents, Pins, Widgets, Access> {
    issuer: Issuer,
    limiter: Limiter,
    consents: Consents,
    pins: Pins,
    widgets: Widgets,
    access: Access,
}

impl<Issuer, Limiter, Consents, Pins, Widgets, Access>
    ArtifactRuntimeService<Issuer, Limiter, Consents, Pins, Widgets, Access>
{
    /// The service over its adapters.
    pub fn new(
        issuer: Issuer,
        limiter: Limiter,
        consents: Consents,
        pins: Pins,
        widgets: Widgets,
        access: Access,
    ) -> Self {
        Self {
            issuer,
            limiter,
            consents,
            pins,
            widgets,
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

/// The level a signed-in person opens a page at, the one rule for who gets
/// their own view and who is a visitor:
///
/// - A grant (to them, a channel or a team) gives its level, capped at the
///   level they opened the artifact with.
/// - A person whom only the artifact's link lets in gets "Can view" when
///   they are in the owner's organization, and never "Can use".
/// - Anyone else the link lets in is a visitor: no credential, shared reads
///   only ([`ArtifactError::LinkOnly`]).
///
/// `in_owner_organization` is read only when there is no grant.
pub fn page_level(
    opened: AccessLevel,
    granted: Option<AccessLevel>,
    in_owner_organization: bool,
) -> Result<AccessLevel, ArtifactError> {
    match granted {
        Some(granted) => Ok(granted.min(opened)),
        None if in_owner_organization => Ok(AccessLevel::View),
        None => Err(ArtifactError::LinkOnly),
    }
}

/// The receipt's level on the artifact document.
fn receipt_level(
    receipt: &EntityAccessReceipt<ViewAccessLevel>,
) -> Result<AccessLevel, ArtifactError> {
    match receipt.entity_permission() {
        EntityPermission::AccessLevel { access_level } => Ok(*access_level),
        _ => Err(ArtifactError::NotFound),
    }
}

impl<Issuer, Limiter, Consents, Pins, Widgets, Access>
    ArtifactRuntimeService<Issuer, Limiter, Consents, Pins, Widgets, Access>
where
    Access: ArtifactAccess,
{
    /// The receipt's person's level for the page.
    ///
    /// - A grant (to them, a channel or a team) gives its level.
    /// - A person whom only the artifact's link lets in gets "Can view" when
    ///   they are in the owner's organization, and never "Can use".
    /// - Anyone else the link lets in is a visitor: no credential, shared
    ///   reads only ([`ArtifactError::LinkOnly`]).
    async fn viewer_level(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        user: &MacroUserIdStr<'static>,
    ) -> Result<ViewerLevel, ArtifactError> {
        let opened = receipt_level(receipt)?;
        let document_id = &receipt.entity().entity_id;
        let granted = self.access.granted_level(user, document_id).await?;
        let in_organization =
            granted.is_none() && self.access.in_owner_organization(user, document_id).await?;
        let level = page_level(opened, granted, in_organization)?;
        Ok(ViewerLevel::from_access(level))
    }
}

impl<Issuer, Limiter, Consents, Pins, Widgets, Access> ArtifactRuntimeApi
    for ArtifactRuntimeService<Issuer, Limiter, Consents, Pins, Widgets, Access>
where
    Issuer: CredentialIssuer,
    Limiter: CredentialLimiter,
    Consents: ViewerConsents,
    Pins: RailPins,
    Widgets: HomeWidgets,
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
        let level = self.viewer_level(receipt, user).await?;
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
        // Consent lends the page a person's access; a visitor has none.
        self.viewer_level(receipt, user).await?;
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

    #[tracing::instrument(
        name = "artifact.home_widgets",
        skip_all,
        fields(stored = tracing::field::Empty, shown = tracing::field::Empty),
        err
    )]
    async fn home_widgets(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<HomeWidget>, ArtifactError> {
        let stored = self.widgets.list(user).await?;
        let span = tracing::Span::current();
        span.record("stored", stored.len());
        if stored.is_empty() {
            span.record("shown", 0);
            return Ok(stored);
        }

        // As for pins, a widget stays stored when access ends and shows only
        // while the person can open the artifact.
        let ids = stored
            .iter()
            .map(|widget| widget.document_id.clone())
            .collect::<Vec<_>>();
        let openable = self.access.openable(user, &ids).await?;
        let shown = stored
            .into_iter()
            .filter(|widget| openable.contains(&widget.document_id))
            .collect::<Vec<_>>();
        span.record("shown", shown.len());
        Ok(shown)
    }

    #[tracing::instrument(
        name = "artifact.home_widget.add",
        skip_all,
        fields(
            document_id = %receipt.entity().entity_id,
            added = tracing::field::Empty,
        ),
        err
    )]
    async fn add_home_widget(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        settings: WidgetSettings,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        let user = person(receipt)?;
        let document_id = &receipt.entity().entity_id;
        let shown = self.home_widgets(user).await?;
        let span = tracing::Span::current();
        if shown
            .iter()
            .any(|widget| &widget.document_id == document_id)
        {
            span.record("added", false);
            return Ok(());
        }
        if shown.len() >= MAX_HOME_WIDGETS {
            return Err(ArtifactError::TooManyHomeWidgets(MAX_HOME_WIDGETS));
        }
        self.widgets.add(user, document_id, &settings, now).await?;
        span.record("added", true);
        Ok(())
    }

    #[tracing::instrument(name = "artifact.home_widget.update", skip_all, fields(%document_id), err)]
    async fn update_home_widget(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
        settings: WidgetSettings,
    ) -> Result<(), ArtifactError> {
        if self.widgets.update(user, document_id, &settings).await? {
            Ok(())
        } else {
            Err(ArtifactError::NotFound)
        }
    }

    #[tracing::instrument(name = "artifact.home_widget.remove", skip_all, fields(%document_id), err)]
    async fn remove_home_widget(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> Result<(), ArtifactError> {
        self.widgets.remove(user, document_id).await
    }

    #[tracing::instrument(
        name = "artifact.home_widget.reorder",
        skip_all,
        fields(count = document_ids.len()),
        err
    )]
    async fn reorder_home_widgets(
        &self,
        user: &MacroUserIdStr<'static>,
        document_ids: Vec<String>,
    ) -> Result<(), ArtifactError> {
        if document_ids.len() > usize::from(MAX_STORED_HOME_WIDGETS) {
            return Err(ArtifactError::InvalidRequest(format!(
                "an order names at most {MAX_STORED_HOME_WIDGETS} widgets"
            )));
        }
        let mut seen = std::collections::HashSet::new();
        if !document_ids.iter().all(|id| seen.insert(id)) {
            return Err(ArtifactError::InvalidRequest(
                "an order names each widget once".to_owned(),
            ));
        }
        self.widgets.reorder(user, &document_ids).await
    }
}
