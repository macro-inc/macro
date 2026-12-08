//! One View check per email thread for all the readers of a request.

use std::{collections::HashMap, convert::Infallible, sync::Arc};

use async_graphql::dataloader::{DataLoader, Loader};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService,
};

use super::spawn_in_current_span;

/// The most threads a Soup page holds (its `limit` clamps to 500), and the
/// metadata and Mail projection loaders' batch size: each of those readers
/// asks this loader for at most one page of threads at a time.
const PAGE_THREADS: usize = 500;

/// How many distinct threads make an access batch dispatch before its delay
/// ends. A batch that dispatched on a full page would leave the next reader
/// of that page to start a second batch for the same threads, so this stays
/// above a page: every reader of one page joins one check. Raise it with
/// `PAGE_THREADS`. entity_access checks a longer batch in checks of at most
/// a page each, so no statement grows with it.
const THREAD_ACCESS_DISPATCH_KEYS: usize = 2 * PAGE_THREADS;

/// A viewer's View access to one email thread.
#[derive(Debug, Clone)]
pub(super) enum ThreadAccess {
    /// The viewer may view the thread.
    Granted(EntityAccessReceipt<ViewAccessLevel>),
    /// The viewer has no access to the thread.
    NoAccess,
    /// The access check found no such thread.
    NotFound,
    /// The access check failed; the error is logged here.
    Failed,
}

/// A thread checked for a viewer. A named type, not a tuple: the loader's
/// futures must be `Send` for any key lifetime, which a key type with a
/// lifetime parameter cannot show.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct ThreadAccessKey {
    pub(super) user_id: MacroUserIdStr<'static>,
    pub(super) thread_id: Uuid,
}

/// Checks the threads the metadata, Mail projection and content readers ask
/// for at the same time in one call, so a page's threads are checked once
/// however many of its fields need them.
pub(super) struct ThreadAccessLoader<A> {
    access: Arc<A>,
    viewer_id: Option<Uuid>,
}

/// Build the access loader for one request's readers.
///
/// `viewer_id` is the viewer's opaque account id (`macro_user.id`), recorded
/// on the batch's span instead of the email-bearing user id.
pub(super) fn thread_access_loader<A>(
    access: Arc<A>,
    viewer_id: Option<Uuid>,
) -> DataLoader<ThreadAccessLoader<A>>
where
    A: EntityAccessService,
{
    let loader = DataLoader::new(
        ThreadAccessLoader { access, viewer_id },
        spawn_in_current_span,
    )
    .max_batch_size(THREAD_ACCESS_DISPATCH_KEYS);
    // Subscription data outlives one payload, and access can change between
    // update events: coalesce concurrent fields, but keep no answers.
    loader.enable_all_cache(false);
    loader
}

impl<A: EntityAccessService> ThreadAccessLoader<A> {
    #[tracing::instrument(
        name = "email.thread_access",
        skip_all,
        fields(
            viewer_id = self.viewer_id.map(tracing::field::display),
            thread_count = thread_ids.len(),
            allowed_count = tracing::field::Empty,
            failed_count = tracing::field::Empty,
        )
    )]
    async fn check(
        &self,
        user_id: &MacroUserIdStr<'static>,
        thread_ids: &[Uuid],
    ) -> HashMap<Uuid, ThreadAccess> {
        let thread_id_strings = thread_ids.iter().map(Uuid::to_string).collect::<Vec<_>>();
        let mut receipts = self
            .access
            .generate_email_thread_view_access_receipts(user_id, None, &thread_id_strings)
            .await;

        let mut allowed = 0_usize;
        let mut failed = 0_usize;
        let mut first_error = None;
        let access = thread_ids
            .iter()
            .map(|thread_id| {
                let result = receipts.remove(&thread_id.to_string()).unwrap_or_else(|| {
                    Err(AccessError::internal(
                        "bulk access resolution missing entry",
                    ))
                });
                let access = match result {
                    Ok(receipt) => {
                        allowed += 1;
                        ThreadAccess::Granted(receipt)
                    }
                    Err(AccessError::Unauthorized | AccessError::UnauthorizedWithMessage(_)) => {
                        ThreadAccess::NoAccess
                    }
                    Err(AccessError::NotFound(_)) => ThreadAccess::NotFound,
                    Err(error) => {
                        failed += 1;
                        first_error.get_or_insert(error);
                        ThreadAccess::Failed
                    }
                };
                (*thread_id, access)
            })
            .collect();
        let span = tracing::Span::current();
        span.record("allowed_count", allowed);
        span.record("failed_count", failed);
        if let Some(error) = first_error {
            // One event per check, however many threads it failed.
            tracing::error!(
                failed_count = failed,
                error = ?error,
                "email thread access check failed"
            );
        }
        access
    }
}

impl<A: EntityAccessService> Loader<ThreadAccessKey> for ThreadAccessLoader<A> {
    type Value = ThreadAccess;
    type Error = Infallible;

    async fn load(
        &self,
        keys: &[ThreadAccessKey],
    ) -> Result<HashMap<ThreadAccessKey, ThreadAccess>, Infallible> {
        // A request's readers ask for one viewer, so this is one group.
        let mut by_user: HashMap<&MacroUserIdStr<'static>, Vec<Uuid>> = HashMap::new();
        for key in keys {
            by_user.entry(&key.user_id).or_default().push(key.thread_id);
        }
        let mut access = HashMap::with_capacity(keys.len());
        for (user_id, thread_ids) in by_user {
            access.extend(self.check(user_id, &thread_ids).await.into_iter().map(
                |(thread_id, checked)| {
                    let user_id = user_id.clone();
                    (ThreadAccessKey { user_id, thread_id }, checked)
                },
            ));
        }
        Ok(access)
    }
}
