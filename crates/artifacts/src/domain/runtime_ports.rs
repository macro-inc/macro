//! What the runtime's use cases need from the outside.

use std::collections::HashSet;
use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::AccessLevel;

use crate::domain::error::ArtifactError;
use crate::domain::runtime_models::{
    Admission, CredentialScope, HomeWidget, IssuedCredential, RailPin, ViewerConsent,
    WidgetSettings,
};

/// Signs a page's credential. It signs whatever it is asked: the caller
/// checks the person's access first.
pub trait CredentialIssuer: Send + Sync + 'static {
    /// A credential for `user` using `artifact_id`'s page, signing `scope`,
    /// lasting `lifetime`.
    fn issue(
        &self,
        user: &MacroUserIdStr<'static>,
        artifact_id: uuid::Uuid,
        scope: CredentialScope,
        lifetime: Duration,
    ) -> impl Future<Output = Result<IssuedCredential, ArtifactError>> + Send;
}

/// Limits how often one person's page on one artifact gets a credential.
pub trait CredentialLimiter: Send + Sync + 'static {
    /// Count one credential for `user` on `document_id`.
    fn admit(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Admission, ArtifactError>> + Send;
}

/// People's consents to artifact pages acting as them.
pub trait ViewerConsents: Send + Sync + 'static {
    /// `user`'s live consent on `document_id`.
    fn live(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<ViewerConsent>, ArtifactError>> + Send;

    /// Record `user`'s consent on `document_id` unless one is live, and
    /// return the live one.
    fn grant(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<ViewerConsent, ArtifactError>> + Send;

    /// End `user`'s live consent on `document_id`, if there is one.
    fn revoke(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;
}

/// The artifacts people pinned to the rail.
pub trait RailPins: Send + Sync + 'static {
    /// `user`'s pins to artifacts that still exist and are not in the trash,
    /// oldest first.
    fn list(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<RailPin>, ArtifactError>> + Send;

    /// Pin `document_id` for `user`; pinning it again changes nothing.
    fn pin(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Remove `user`'s pin of `document_id`, if there is one.
    fn unpin(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;
}

/// The artifacts people show on their Home.
pub trait HomeWidgets: Send + Sync + 'static {
    /// `user`'s widgets of artifacts that still exist and are not in the
    /// trash, in their order on Home.
    fn list(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<HomeWidget>, ArtifactError>> + Send;

    /// Add `document_id` last on `user`'s Home with `settings`; adding it
    /// again changes nothing.
    fn add(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
        settings: &WidgetSettings,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Replace the settings of `user`'s widget of `document_id`. `false` when
    /// there is none: it never adds one.
    fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
        settings: &WidgetSettings,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// Remove `user`'s widget of `document_id`, if there is one.
    fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Put `user`'s widgets of `document_ids` in that order, ahead of any
    /// not named. Ids of no widget of theirs are ignored.
    fn reorder(
        &self,
        user: &MacroUserIdStr<'static>,
        document_ids: &[String],
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;
}

/// Which documents a person can open now.
pub trait ArtifactAccess: Send + Sync + 'static {
    /// The ids among `document_ids` that `user` can open.
    fn openable(
        &self,
        user: &MacroUserIdStr<'static>,
        document_ids: &[String],
    ) -> impl Future<Output = Result<HashSet<String>, ArtifactError>> + Send;

    /// The highest level `user` holds on `document_id` from grants alone: to
    /// them, a channel or a team they are in. A link-share policy counts for
    /// nothing, so someone who can open it only by its link has `None`.
    fn granted_level(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<AccessLevel>, ArtifactError>> + Send;

    /// Whether `user` is in the organization of `document_id`'s owner: the
    /// owner's team, as a team link finds it (`owner_team`).
    fn in_owner_organization(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;
}
