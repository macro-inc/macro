//! Which found items a batch preview may describe to its caller.
//!
//! A preview carries an item's name and owner, so it follows the item's read
//! policy: an internal service with no acting user sees every item, a user
//! sees what they own or may view, and a caller with no credential sees only
//! what is public by link.

use std::collections::HashSet;

use futures::{StreamExt, TryStreamExt, stream};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr};
use model_owner::Owner;

use crate::models::{AccessError, EntityType};
use crate::ports::EntityAccessService;

#[cfg(test)]
mod test;

/// The most ids one batch preview request may name. Each found item may cost
/// an access lookup, so a route refuses a larger request before any lookup.
pub const MAX_PREVIEW_IDS: usize = 100;

/// Access lookups one preview batch runs at once.
const CONCURRENT_ACCESS_LOOKUPS: usize = 8;

/// Who asks for a batch preview.
#[derive(Debug, Clone, Copy)]
pub enum PreviewViewer<'a> {
    /// An internal service with no acting user: it sees every item.
    Internal,
    /// A signed-in user, or an internal service acting for one.
    User(&'a MacroUserIdStr<'static>),
    /// A caller with no credential: it sees only items public by link.
    Anonymous,
}

impl PreviewViewer<'_> {
    /// Whether the viewer may tell a missing item from one it may not view.
    ///
    /// A caller with no credential may not, so a preview never confirms to it
    /// that an id exists.
    pub fn sees_missing_items(&self) -> bool {
        !matches!(self, Self::Anonymous)
    }
}

/// A found item a preview would describe.
#[derive(Debug, Clone)]
pub struct PreviewCandidate<'a> {
    /// The item's id.
    pub entity_id: &'a str,
    /// The item's recorded owner, when it parses.
    pub owner: Option<Owner>,
}

/// The ids among `candidates` the viewer may preview.
///
/// Recorded owners see their items, as in the item extractors. Other users get
/// the access level the read routes check; documents are checked in one batch.
/// A refused, missing or malformed item is left out; a failed check fails the
/// call.
#[tracing::instrument(
    skip_all,
    fields(entity_type = ?entity_type, candidates = candidates.len(), viewable = tracing::field::Empty)
)]
pub async fn viewable_preview_ids<S: EntityAccessService>(
    service: &S,
    viewer: PreviewViewer<'_>,
    entity_type: EntityType,
    candidates: &[PreviewCandidate<'_>],
) -> Result<HashSet<String>, AccessError> {
    let user = match viewer {
        PreviewViewer::Internal => {
            return Ok(candidates
                .iter()
                .map(|candidate| candidate.entity_id.to_owned())
                .collect());
        }
        PreviewViewer::User(user) => Some(user),
        PreviewViewer::Anonymous => None,
    };

    let mut viewable = HashSet::with_capacity(candidates.len());
    let mut unresolved = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let owns = user.is_some_and(|user| {
            candidate
                .owner
                .as_ref()
                .is_some_and(|owner| owner.is_user(user))
        });
        if owns {
            viewable.insert(candidate.entity_id.to_owned());
        } else {
            unresolved.push(candidate.entity_id);
        }
    }

    match (user, entity_type) {
        (Some(user), EntityType::Document) if !unresolved.is_empty() => {
            let document_ids: Vec<String> = unresolved.iter().map(|id| (*id).to_owned()).collect();
            let receipts = service
                .generate_document_view_access_receipts(user, &document_ids)
                .await?;
            viewable.extend(receipts.into_keys());
        }
        _ => {
            let user_id: Option<&MacroUserId<Lowercase<'_>>> = user.map(|user| &**user);
            // Clone the ids: a stream closure taking `&str` makes the
            // handler's future fail the `Send` check axum needs
            // (rust-lang/rust#102211).
            let found: Vec<Option<String>> =
                stream::iter(unresolved.into_iter().map(str::to_owned))
                    .map(|entity_id: String| async move {
                        may_view(service, user_id, &entity_id, entity_type)
                            .await
                            .map(|may_view| may_view.then_some(entity_id))
                    })
                    .buffer_unordered(CONCURRENT_ACCESS_LOOKUPS)
                    .try_collect()
                    .await?;
            viewable.extend(found.into_iter().flatten());
        }
    }

    tracing::Span::current().record("viewable", viewable.len());
    Ok(viewable)
}

/// Whether the read routes would let the viewer see the item.
async fn may_view<S: EntityAccessService>(
    service: &S,
    user_id: Option<&MacroUserId<Lowercase<'_>>>,
    entity_id: &str,
    entity_type: EntityType,
) -> Result<bool, AccessError> {
    match service
        .get_access_level(user_id, entity_id, entity_type)
        .await
    {
        Ok(access_level) => Ok(access_level.is_some()),
        Err(
            AccessError::Unauthorized
            | AccessError::UnauthorizedWithMessage(_)
            | AccessError::NotFound(_)
            | AccessError::BadRequest(_),
        ) => Ok(false),
        Err(error) => Err(error),
    }
}
