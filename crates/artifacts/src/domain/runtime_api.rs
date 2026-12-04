//! The runtime's use cases: a page's credential, the viewer's consent, and
//! the viewer's rail pins and Home widgets.

use std::future::Future;

use chrono::{DateTime, Utc};
use entity_access::domain::models::EntityAccessReceipt;
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::ViewAccessLevel;

use crate::domain::error::ArtifactError;
use crate::domain::runtime_models::{
    HomeWidget, PageCredential, RailPin, ViewerConsent, WidgetSettings,
};

/// What Macro's frame and the app's rail ask of the server.
pub trait ArtifactRuntimeApi: Send + Sync + 'static {
    /// A short-lived credential for the receipt's person to use the
    /// artifact's page, scoped by their level on it, with their consent.
    /// Only a signed-in person gets one: a bot, a visitor or an internal
    /// caller is refused.
    fn credential(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<PageCredential, ArtifactError>> + Send;

    /// The receipt's person's live consent on the artifact.
    fn consent(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<Option<ViewerConsent>, ArtifactError>> + Send;

    /// Record that the receipt's person lets the page act as them.
    fn grant_consent(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<ViewerConsent, ArtifactError>> + Send;

    /// Withdraw the receipt's person's consent.
    fn revoke_consent(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// `user`'s rail pins to artifacts they can still open, oldest first.
    fn pins(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<RailPin>, ArtifactError>> + Send;

    /// Pin the artifact to the receipt's person's rail.
    fn pin(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Remove `document_id` from `user`'s rail. Needs no access: it is their
    /// own pin.
    fn unpin(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// `user`'s Home widgets of artifacts they can still open, in order.
    fn home_widgets(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<HomeWidget>, ArtifactError>> + Send;

    /// Add the artifact last on the receipt's person's Home. Adding one
    /// already there keeps it as it is.
    fn add_home_widget(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        settings: WidgetSettings,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Replace the settings of `user`'s widget of `document_id`. Needs no
    /// access: it is their own widget. [`ArtifactError::NotFound`] when they
    /// have none, so a late save never brings back a removed widget.
    fn update_home_widget(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
        settings: WidgetSettings,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Remove `document_id` from `user`'s Home. Needs no access.
    fn remove_home_widget(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Put `user`'s widgets in the order of `document_ids`.
    fn reorder_home_widgets(
        &self,
        user: &MacroUserIdStr<'static>,
        document_ids: Vec<String>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;
}
