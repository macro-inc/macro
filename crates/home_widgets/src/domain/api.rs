//! The widget use cases, as the routes call them.

use std::future::Future;

use chrono::{DateTime, Utc};
use entity_access::domain::models::EntityAccessReceipt;
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::ViewAccessLevel;

use crate::domain::error::HomeWidgetError;
use crate::domain::models::{HomeWidget, WidgetSettings};

/// A person's Home widgets. Every use case is the person's own: nothing adds,
/// changes or removes a widget for anyone else.
pub trait HomeWidgetsApi: Send + Sync + 'static {
    /// `user`'s widgets of items they can still open, in order.
    fn list(
        &self,
        user: &MacroUserIdStr<'static>,
        org_id: Option<i64>,
    ) -> impl Future<Output = Result<Vec<HomeWidget>, HomeWidgetError>> + Send;

    /// Add the receipt's item last on its person's Home. Adding one already
    /// there keeps it as it is.
    fn add(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        org_id: Option<i64>,
        settings: WidgetSettings,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), HomeWidgetError>> + Send;

    /// Replace the settings of `user`'s widget of `item_id`. Needs no access:
    /// it is their own widget. [`HomeWidgetError::NotFound`] when they have
    /// none, so a late save never brings back a removed widget.
    fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        item_id: &str,
        settings: WidgetSettings,
    ) -> impl Future<Output = Result<(), HomeWidgetError>> + Send;

    /// Remove `item_id` from `user`'s Home. Needs no access.
    fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        item_id: &str,
    ) -> impl Future<Output = Result<(), HomeWidgetError>> + Send;

    /// Put `user`'s widgets in the order of `item_ids`.
    fn reorder(
        &self,
        user: &MacroUserIdStr<'static>,
        item_ids: Vec<String>,
    ) -> impl Future<Output = Result<(), HomeWidgetError>> + Send;
}
