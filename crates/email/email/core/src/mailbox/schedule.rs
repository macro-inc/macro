//! When folder streams are polled.

use email_api_client_core::models::FolderRole;

/// How long a stream waits after a checkpoint before it is polled again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PollIntervals {
    /// Its mailbox has a working subscription: one of the mailbox's current
    /// generation that Graph registered, not expired, whose last renewal did
    /// not fail. Graph then notifies every message change, and the message a
    /// notification names is read at once, so the poll is only a safety net
    /// for a notification Graph dropped.
    pub subscribed: u32,
    /// Its mailbox has none, so polling is how its changes arrive.
    pub unsubscribed: u32,
}

/// The poll intervals of each kind of folder. Most folders are ones the owner
/// made, where little new mail lands: polled as often as the Inbox, they keep
/// the line of due polls longer than the interval itself.
#[derive(Debug, Clone, Copy)]
pub struct PollSchedule {
    /// The Inbox, where new mail lands, and a folder whose role is unknown.
    pub inbox: PollIntervals,
    /// Sent Items, Drafts, Archive, Deleted Items and Junk Email.
    pub system: PollIntervals,
    /// Folders the owner made.
    pub user: PollIntervals,
}

impl PollSchedule {
    /// The intervals of a folder with `role`, if it is known.
    pub fn for_role(&self, role: Option<FolderRole>) -> PollIntervals {
        match role {
            None | Some(FolderRole::Inbox) => self.inbox,
            Some(
                FolderRole::Sent
                | FolderRole::Drafts
                | FolderRole::Archive
                | FolderRole::Trash
                | FolderRole::Junk,
            ) => self.system,
            Some(FolderRole::Other) => self.user,
        }
    }
}

test_visible! {
/// Every folder of every mailbox shares the sync loops, so polling every 2
/// minutes the folders of mailboxes Graph already notifies put the polls, and
/// the notified folders waiting behind them, far past their schedule. Without
/// a subscription, polls are how new mail arrives: the Inbox is polled every 2
/// minutes, and the other folders less often, so a mailbox losing its
/// subscription, or every mailbox at once, still leaves the line shorter than
/// the loops serve.
pub(crate) const POLL_SCHEDULE: PollSchedule = PollSchedule {
    inbox: PollIntervals {
        subscribed: 10 * 60,
        unsubscribed: 2 * 60,
    },
    system: PollIntervals {
        subscribed: 60 * 60,
        unsubscribed: 30 * 60,
    },
    user: PollIntervals {
        subscribed: 6 * 60 * 60,
        unsubscribed: 4 * 60 * 60,
    },
};
}

#[cfg(test)]
mod test;
