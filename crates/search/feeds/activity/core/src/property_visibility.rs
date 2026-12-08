//! Definition access for values retained in activity history.

use std::{collections::HashSet, future::Future, pin::Pin};

use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use model_owner::Owner;
use uuid::Uuid;

use super::models::{Action, ActivityRecord, RecordedAction};

/// A failed current definition-access lookup.
#[derive(Debug, thiserror::Error)]
pub enum PropertyVisibilityError {
    /// The owning properties service could not resolve current access.
    #[error("activity property definition access is unavailable")]
    Internal(rootcause::Report),
}

/// An object-safe definition lookup supplied by the properties domain.
pub type PropertyVisibilityFuture<'a> =
    Pin<Box<dyn Future<Output = Result<HashSet<Uuid>, PropertyVisibilityError>> + Send + 'a>>;

/// Current access to the definitions named by stored property changes.
pub trait ActivityPropertyVisibility: Send + Sync + 'static {
    /// Return readable definitions for a user or team principal. An absent
    /// principal has only public definition access; it is never internal access.
    fn visible_properties<'a>(
        &'a self,
        viewer: Option<&'a Owner>,
        property_ids: &'a [Uuid],
    ) -> PropertyVisibilityFuture<'a>;
}

/// No configured definitions are readable. Useful for schema-only hosts.
pub struct NoActivityPropertyVisibility;

impl ActivityPropertyVisibility for NoActivityPropertyVisibility {
    fn visible_properties<'a>(
        &'a self,
        _: Option<&'a Owner>,
        _: &'a [Uuid],
    ) -> PropertyVisibilityFuture<'a> {
        Box::pin(async { Ok(HashSet::new()) })
    }
}

/// Collect distinct definition IDs from a bounded set of activity rows.
pub fn property_ids<'a>(records: impl IntoIterator<Item = &'a ActivityRecord>) -> Vec<Uuid> {
    let mut ids = records
        .into_iter()
        .filter_map(|record| match &record.action {
            RecordedAction::Known(Action::PropertyChanged(change)) => {
                Uuid::parse_str(&change.property).ok()
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Malformed or inaccessible property changes are omitted in their entirety.
pub fn property_is_visible(record: &ActivityRecord, visible: &HashSet<Uuid>) -> bool {
    match &record.action {
        RecordedAction::Known(Action::PropertyChanged(change)) => {
            Uuid::parse_str(&change.property).is_ok_and(|id| visible.contains(&id))
        }
        RecordedAction::Unknown { tag, .. } if tag == "property_changed" => false,
        _ => true,
    }
}

/// Filter a history page without changing its caller-owned raw cursor.
pub async fn filter_property_records<V: ActivityPropertyVisibility + ?Sized>(
    visibility: &V,
    viewer: Option<&Owner>,
    mut records: Vec<ActivityRecord>,
) -> Result<Vec<ActivityRecord>, PropertyVisibilityError> {
    let ids = property_ids(&records);
    let visible = if ids.is_empty() {
        HashSet::new()
    } else {
        visibility.visible_properties(viewer, &ids).await?
    };
    records.retain(|record| property_is_visible(record, &visible));
    Ok(records)
}

/// Recheck one queued row immediately before emitting it to a signed-in user.
pub async fn property_visible_to_user<V: ActivityPropertyVisibility + ?Sized>(
    visibility: &V,
    viewer: &MacroUserIdStr<'_>,
    record: &ActivityRecord,
) -> Result<bool, PropertyVisibilityError> {
    let ids = property_ids(std::iter::once(record));
    let visible = if ids.is_empty() {
        HashSet::new()
    } else {
        visibility
            .visible_properties(Some(&Owner::User(viewer.copied().into_owned())), &ids)
            .await?
    };
    Ok(property_is_visible(record, &visible))
}
