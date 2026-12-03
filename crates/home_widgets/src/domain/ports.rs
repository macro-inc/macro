//! What the widget use cases need from outside.

use std::collections::HashSet;
use std::future::Future;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::error::HomeWidgetError;
use crate::domain::models::{HomeWidget, WidgetItem, WidgetSettings};

/// The widgets people keep on their Home.
pub trait HomeWidgetStore: Send + Sync + 'static {
    /// `user`'s widgets of items that still exist and are not in the trash,
    /// in their order on Home.
    fn list(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<HomeWidget>, HomeWidgetError>> + Send;

    /// Add `item` last on `user`'s Home with `settings`; adding it again
    /// changes nothing.
    fn add(
        &self,
        user: &MacroUserIdStr<'static>,
        item: &WidgetItem,
        settings: &WidgetSettings,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), HomeWidgetError>> + Send;

    /// Replace the settings of `user`'s widget of `item_id`. `false` when
    /// there is none: it never adds one.
    fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        item_id: &str,
        settings: &WidgetSettings,
    ) -> impl Future<Output = Result<bool, HomeWidgetError>> + Send;

    /// Remove `user`'s widget of `item_id`, if there is one.
    fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        item_id: &str,
    ) -> impl Future<Output = Result<(), HomeWidgetError>> + Send;

    /// Put `user`'s widgets of `item_ids` in that order, ahead of any not
    /// named. Ids of no widget of theirs are ignored.
    fn reorder(
        &self,
        user: &MacroUserIdStr<'static>,
        item_ids: &[String],
    ) -> impl Future<Output = Result<(), HomeWidgetError>> + Send;
}

/// Which items a person can open now.
pub trait WidgetAccess: Send + Sync + 'static {
    /// The items among `items` that `user` (in organization `org_id`) can
    /// open.
    fn openable(
        &self,
        user: &MacroUserIdStr<'static>,
        org_id: Option<i64>,
        items: &[WidgetItem],
    ) -> impl Future<Output = Result<HashSet<WidgetItem>, HomeWidgetError>> + Send;
}
