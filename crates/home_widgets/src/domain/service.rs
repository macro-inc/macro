//! The widget use cases over their ports.

#[cfg(test)]
mod test;

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use entity_access::domain::models::EntityAccessReceipt;
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::ViewAccessLevel;

use crate::domain::api::HomeWidgetsApi;
use crate::domain::error::HomeWidgetError;
use crate::domain::models::{
    HomeWidget, MAX_HOME_WIDGETS, MAX_STORED_HOME_WIDGETS, WidgetItem, WidgetSettings,
};
use crate::domain::ports::{HomeWidgetStore, WidgetAccess};

/// The widget service over its adapters.
pub struct HomeWidgetsService<Store, Access> {
    store: Store,
    access: Access,
}

impl<Store, Access> HomeWidgetsService<Store, Access> {
    /// The service over its adapters.
    pub fn new(store: Store, access: Access) -> Self {
        Self { store, access }
    }
}

impl<Store, Access> HomeWidgetsApi for HomeWidgetsService<Store, Access>
where
    Store: HomeWidgetStore,
    Access: WidgetAccess,
{
    #[tracing::instrument(
        name = "home.widgets",
        skip_all,
        fields(stored = tracing::field::Empty, shown = tracing::field::Empty),
        err
    )]
    async fn list(
        &self,
        user: &MacroUserIdStr<'static>,
        org_id: Option<i64>,
    ) -> Result<Vec<HomeWidget>, HomeWidgetError> {
        let stored = self.store.list(user).await?;
        let span = tracing::Span::current();
        span.record("stored", stored.len());
        if stored.is_empty() {
            span.record("shown", 0);
            return Ok(stored);
        }

        // A widget stays stored when access ends and shows only while the
        // person can open its item, so it comes back with access.
        let items = stored
            .iter()
            .map(|widget| widget.item.clone())
            .collect::<Vec<_>>();
        let openable = self.access.openable(user, org_id, &items).await?;
        let shown = stored
            .into_iter()
            .filter(|widget| openable.contains(&widget.item))
            .collect::<Vec<_>>();
        span.record("shown", shown.len());
        Ok(shown)
    }

    #[tracing::instrument(
        name = "home.widget.add",
        skip_all,
        fields(
            item_type = ?receipt.entity().entity_type,
            item_id = %receipt.entity().entity_id,
            added = tracing::field::Empty,
        ),
        err
    )]
    async fn add(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        org_id: Option<i64>,
        settings: WidgetSettings,
        now: DateTime<Utc>,
    ) -> Result<(), HomeWidgetError> {
        let user = receipt
            .get_authenticated_user()
            .map_err(|_| HomeWidgetError::PersonOnly)?;
        let entity = receipt.entity();
        let item = WidgetItem::from_entity(entity.entity_type, &entity.entity_id)?;

        let shown = self.list(user, org_id).await?;
        let span = tracing::Span::current();
        if shown.iter().any(|widget| widget.item == item) {
            span.record("added", false);
            return Ok(());
        }
        if shown.len() >= MAX_HOME_WIDGETS {
            return Err(HomeWidgetError::TooMany(MAX_HOME_WIDGETS));
        }

        self.store.add(user, &item, &settings, now).await?;
        span.record("added", true);
        Ok(())
    }

    #[tracing::instrument(name = "home.widget.update", skip_all, fields(%item_id), err)]
    async fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        item_id: &str,
        settings: WidgetSettings,
    ) -> Result<(), HomeWidgetError> {
        if self.store.update(user, item_id, &settings).await? {
            Ok(())
        } else {
            Err(HomeWidgetError::NotFound)
        }
    }

    #[tracing::instrument(name = "home.widget.remove", skip_all, fields(%item_id), err)]
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        item_id: &str,
    ) -> Result<(), HomeWidgetError> {
        self.store.remove(user, item_id).await
    }

    #[tracing::instrument(
        name = "home.widget.reorder",
        skip_all,
        fields(count = item_ids.len()),
        err
    )]
    async fn reorder(
        &self,
        user: &MacroUserIdStr<'static>,
        item_ids: Vec<String>,
    ) -> Result<(), HomeWidgetError> {
        if item_ids.len() > usize::from(MAX_STORED_HOME_WIDGETS) {
            return Err(HomeWidgetError::InvalidRequest(format!(
                "an order names at most {MAX_STORED_HOME_WIDGETS} widgets"
            )));
        }
        let mut seen = HashSet::new();
        if !item_ids.iter().all(|id| seen.insert(id)) {
            return Err(HomeWidgetError::InvalidRequest(
                "an order names each widget once".to_owned(),
            ));
        }
        self.store.reorder(user, &item_ids).await
    }
}
