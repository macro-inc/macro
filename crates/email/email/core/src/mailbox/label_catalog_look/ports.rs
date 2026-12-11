use macro_user_id::user_id::MacroUserIdStr;
use std::time::Duration;
use uuid::Uuid;

pub trait LookedAtInboxes: Send + Sync + 'static {
    type Err: std::error::Error + Send + Sync + 'static;
    /// The syncing Gmail inboxes `viewer` owns or is a delegate of.
    fn gmail_inboxes(
        &self,
        viewer: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send;
}

pub trait LabelCatalogWindow: Send + Sync + 'static {
    type Err: std::error::Error + Send + Sync + 'static;
    /// Whether this look should ask for a read of the mailbox: its label
    /// catalog was last read more than `every` ago, and no other look asked
    /// within the last `every`. Inbox sync claims the refresh window itself
    /// when it reads, so this only keeps looks from queueing duplicates.
    fn reserve(
        &self,
        link_id: Uuid,
        every: Duration,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Gives back a reservation whose read could not be queued, so the next
    /// look asks again instead of waiting out the window.
    fn release(&self, link_id: Uuid) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

pub trait LabelCatalogRequests: Send + Sync + 'static {
    type Err: std::error::Error + Send + Sync + 'static;
    /// Queues a label catalog read of the mailbox for inbox sync.
    fn request(&self, link_id: Uuid) -> impl Future<Output = Result<(), Self::Err>> + Send;
}
