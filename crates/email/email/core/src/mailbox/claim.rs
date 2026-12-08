//! Claims of due mailbox work: a bounded window can make progress without a
//! lease (`SyncClaim`), and which due folder stream a sync loop's turn takes
//! (`StreamClaim`).

use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Debug)]
pub enum SyncClaim<T> {
    Acquired(T),
    Progress,
    Idle,
}

impl<T> SyncClaim<T> {
    /// Extract the lease when inspecting a single claim; runners must distinguish
    /// Progress from Idle so maintenance never inserts an idle sleep.
    pub fn into_lease(self) -> Option<T> {
        match self {
            Self::Acquired(lease) => Some(lease),
            Self::Progress | Self::Idle => None,
        }
    }
}

/// Which due folder stream a claim takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamClaim {
    /// The longest-due live pass beside an import round.
    LivePass,
    /// The longest-due mail folder: a finished folder's poll or an import
    /// round, whichever came due first.
    LongestDue,
    /// The longest-due import round, or the longest-due mail folder when no
    /// round is due.
    ImportFirst,
}

impl StreamClaim {
    /// The enumerate span's `outlook.claim`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LivePass => "live_pass",
            Self::LongestDue => "longest_due",
            Self::ImportFirst => "import_first",
        }
    }
}

/// One mail folder claim in this many takes import rounds first. Polls of
/// every finished folder of every mailbox share the sync loops and run
/// minutes late, so a round that waited behind them read a page only every
/// few minutes while its import sat empty. Taking a round first on every
/// other claim keeps an import reading as soon as its mailbox has room,
/// whatever the line's length; on the other claims rounds compete with polls
/// by how long they have been due, so their head start is capped: without
/// the cap, a mailbox with hundreds of rounds due again every 10 s would
/// take every claim. It matches the loop's one folder claim per message read.
const IMPORT_FIRST_EVERY: u32 = 2;

/// One sync loop's mail folder claims, for which rule each one follows.
#[derive(Debug, Default)]
pub struct ClaimTurns(AtomicU32);

impl ClaimTurns {
    /// The rule of the loop's next mail folder claim; the first takes import
    /// rounds first.
    pub fn next(&self) -> StreamClaim {
        let turn = self.0.fetch_add(1, Ordering::Relaxed);
        if turn.is_multiple_of(IMPORT_FIRST_EVERY) {
            StreamClaim::ImportFirst
        } else {
            StreamClaim::LongestDue
        }
    }
}

/// How long after its import run starts a mailbox's import messages are read
/// ahead of every older import's. Import messages are otherwise read in the
/// order they came due, so a new mailbox's first page waited behind every
/// page queued before it, about an hour with dozens of imports running.
/// Within the window the new import reads as fast as its own request gate
/// allows, its newest mail first while the live pass is on; past it, the
/// import joins the line, so imports that keep starting can't hold older
/// ones back for longer than the window.
pub const NEW_IMPORT_FIRST_SECONDS: f64 = 15.0 * 60.0;

/// Which line a message read was claimed from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageClaim {
    /// New mail, ahead of every import.
    Live,
    /// The longest-due message of an import that started within
    /// `NEW_IMPORT_FIRST_SECONDS`.
    NewImport,
    /// The longest-due import message of a mailbox with a free import slot.
    Import,
}

impl MessageClaim {
    /// The reconcile span's `outlook.claim`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::NewImport => "new_import",
            Self::Import => "import",
        }
    }
}
