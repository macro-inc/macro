use async_graphql::{Enum, ID, Object, SimpleObject, Union};
use graphql_notification::GraphqlNotification;
use graphql_soup::{GraphqlSoupEntity, SoupEntityEdges};
use soup_core::models::SoupProjectionHydration;
use {
    notification_inbox_core::models::ClearAction, notification_inbox_core::models::ClearStatus,
    notification_inbox_core::models::InboxActor, notification_inbox_core::models::InboxChange,
    notification_inbox_core::models::InboxEntry, notification_inbox_core::models::InboxPage,
    notification_inbox_core::models::InboxRow, notification_inbox_core::models::InboxRowAction,
    notification_inbox_core::models::InboxRowActionKind,
    notification_inbox_core::models::UnreadRows,
};

use crate::inputs::GraphqlNotificationInboxRowType;

/// Notifications one row returns when no limit is given.
const DEFAULT_ROW_NOTIFICATION_LIMIT: i32 = 20;
/// Most notifications one row may return.
const MAX_ROW_NOTIFICATION_LIMIT: i32 = 100;

/// The kind of principal a row is from. Values may be added; present one
/// you do not know without an author.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
#[graphql(name = "NotificationInboxActorKind")]
pub enum GraphqlNotificationInboxActorKind {
    /// A Macro user.
    User,
    /// An agent.
    Agent,
    /// Macro itself.
    Macro,
}

/// Who a row is from: a person, an agent, or Macro itself.
#[derive(SimpleObject)]
#[graphql(name = "NotificationInboxActor")]
pub struct GraphqlNotificationInboxActor {
    /// The kind of principal.
    kind: GraphqlNotificationInboxActorKind,
    /// The user id for a user, the bot id for an agent; absent for Macro.
    /// Not `id`: the client cache reads an `id` field as entity identity.
    principal_id: Option<String>,
    /// The display name when the row carries it (an agent's bot name);
    /// users are looked up by id.
    name: Option<String>,
}

impl From<InboxActor> for GraphqlNotificationInboxActor {
    fn from(actor: InboxActor) -> Self {
        match actor {
            InboxActor::User(user) => Self {
                kind: GraphqlNotificationInboxActorKind::User,
                principal_id: Some(user.as_ref().to_string()),
                name: None,
            },
            InboxActor::Agent { bot_id, name } => Self {
                kind: GraphqlNotificationInboxActorKind::Agent,
                principal_id: Some(bot_id.to_string()),
                name: Some(name),
            },
            InboxActor::Macro => Self {
                kind: GraphqlNotificationInboxActorKind::Macro,
                principal_id: None,
                name: None,
            },
        }
    }
}

/// What the viewer can do from a row. Values are added with the row types
/// that offer them; skip one you do not know.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
#[graphql(name = "NotificationInboxRowActionKind")]
pub enum GraphqlNotificationInboxRowActionKind {
    /// Open what the row is about.
    Open,
    /// Answer the agent that is waiting for the viewer.
    Answer,
    /// Review the pull request at `url`.
    Review,
    /// Grant the access request `targetId`.
    Approve,
    /// Refuse the access request `targetId`.
    Deny,
    /// Accept the join request `targetId`.
    Accept,
    /// Decline the join request `targetId`.
    Decline,
}

impl From<InboxRowActionKind> for GraphqlNotificationInboxRowActionKind {
    fn from(kind: InboxRowActionKind) -> Self {
        match kind {
            InboxRowActionKind::Open => Self::Open,
            InboxRowActionKind::Answer => Self::Answer,
            InboxRowActionKind::Review => Self::Review,
            InboxRowActionKind::Approve => Self::Approve,
            InboxRowActionKind::Deny => Self::Deny,
            InboxRowActionKind::Accept => Self::Accept,
            InboxRowActionKind::Decline => Self::Decline,
        }
    }
}

/// One thing the viewer can do from a row, described as data. Perform it
/// through the API of the thing it acts on; the inbox only says it is
/// available.
#[derive(SimpleObject)]
#[graphql(name = "NotificationInboxRowAction")]
pub struct GraphqlNotificationInboxRowAction {
    /// What the action does.
    kind: GraphqlNotificationInboxRowActionKind,
    /// What the action acts on when it is not the row's group: an access or
    /// join request.
    target_id: Option<ID>,
    /// The page the action opens outside Macro, such as a pull request.
    url: Option<String>,
}

impl From<InboxRowAction> for GraphqlNotificationInboxRowAction {
    fn from(action: InboxRowAction) -> Self {
        Self {
            kind: action.kind.into(),
            target_id: action.target_id.map(ID),
            url: action.url,
        }
    }
}

/// One inbox row.
pub struct GraphqlNotificationInboxRow(InboxRow);

/// One inbox row: the notifications shown together for one thread, a
/// channel's top level, an email thread, a task, a request or a review. A
/// row's contents depend only on the viewer's notifications, so one id is
/// one row in every scope.
#[Object(name = "NotificationInboxRow")]
impl GraphqlNotificationInboxRow {
    /// Stable per-viewer row id: `<groupId>#<slot>`. Opaque.
    async fn id(&self) -> ID {
        ID(self.0.id.id())
    }

    /// The row's kind.
    async fn row_type(&self) -> GraphqlNotificationInboxRowType {
        self.0.row_type.into()
    }

    /// Other kinds an inbox scope lists the row under, because what it shows
    /// is that too: a thread whose reply mentions the viewer is listed under
    /// mentions as well. A clear of any of these kinds takes the row.
    async fn also_listed_as(&self) -> Vec<GraphqlNotificationInboxRowType> {
        self.0
            .also_listed_as
            .iter()
            .copied()
            .map(Into::into)
            .collect()
    }

    /// For a thread row, the channel root message or discussion root
    /// comment it is about.
    async fn thread_id(&self) -> Option<&str> {
        self.0.thread_id.as_deref()
    }

    /// When the row's newest shown notification was created, in RFC 3339.
    async fn latest_at(&self) -> String {
        self.0.latest().created_at.to_rfc3339()
    }

    /// Who the row is from, per its newest shown notification; absent when
    /// that is no one in Macro (outside email senders, GitHub users).
    async fn actor(&self) -> Option<GraphqlNotificationInboxActor> {
        self.0.actor.clone().map(Into::into)
    }

    /// What the viewer can do from the row, in presentation order; empty
    /// when the row only opens.
    async fn actions(&self) -> Vec<GraphqlNotificationInboxRowAction> {
        self.0.actions.iter().cloned().map(Into::into).collect()
    }

    /// Whether the row is unread.
    async fn unseen(&self) -> bool {
        self.0.unseen
    }

    /// How many notifications the row shows.
    async fn count(&self) -> i32 {
        i32::try_from(self.0.notifications.len()).unwrap_or(i32::MAX)
    }

    /// Opaque token of what the row stands for; send it with done so
    /// notifications that arrive later stay active.
    async fn revision(&self) -> String {
        self.0.revision().encode()
    }

    /// The row's shown notifications, newest first. Defaults to 20, capped
    /// at 100; `count` is the full size.
    async fn notifications(
        &self,
        limit: Option<i32>,
    ) -> async_graphql::Result<Vec<GraphqlNotification>> {
        let limit = graphql_common::parse_limit(
            limit,
            DEFAULT_ROW_NOTIFICATION_LIMIT,
            MAX_ROW_NOTIFICATION_LIMIT,
        )?;
        Ok(self
            .0
            .notifications
            .iter()
            .take(limit as usize)
            .cloned()
            .map(GraphqlNotification::from)
            .collect())
    }
}

/// One group of the inbox in one scope.
pub struct GraphqlNotificationInboxEntry<E: SoupEntityEdges> {
    /// The group's id.
    group_id: String,
    /// The entity the rows are filed under.
    entity: GraphqlSoupEntity<E>,
    /// The entry's sort time.
    sort_at: String,
    /// The matching rows.
    rows: Vec<GraphqlNotificationInboxRow>,
}

/// The matching rows of the notifications filed under one entity. Entries
/// belong to one inbox scope and have no id of their own; rows are shared.
#[Object(name = "NotificationInboxEntry")]
impl<E: SoupEntityEdges> GraphqlNotificationInboxEntry<E> {
    /// The group the rows are filed under: `<entity type>:<entity id>`.
    async fn group_id(&self) -> ID {
        ID(self.group_id.clone())
    }

    /// The entity the rows are filed under.
    async fn entity(&self) -> &GraphqlSoupEntity<E> {
        &self.entity
    }

    /// Where the entry sits, in RFC 3339: the group's newest pending
    /// notification.
    async fn sort_at(&self) -> &str {
        &self.sort_at
    }

    /// The matching rows, newest first; never empty.
    async fn rows(&self) -> &[GraphqlNotificationInboxRow] {
        &self.rows
    }
}

impl<E: SoupEntityEdges> GraphqlNotificationInboxEntry<E> {
    /// Build the GraphQL entry for a domain entry.
    pub fn new(entry: InboxEntry<SoupProjectionHydration>) -> Self {
        Self {
            group_id: entry.group.id(),
            entity: GraphqlSoupEntity::new_with_projection(entry.entity),
            sort_at: entry.sort_at.to_rfc3339(),
            rows: entry
                .rows
                .into_iter()
                .map(GraphqlNotificationInboxRow)
                .collect(),
        }
    }
}

/// A place in the inbox's order: newest `sortAt` first, then entity id
/// descending.
#[derive(SimpleObject)]
#[graphql(name = "NotificationInboxPosition")]
pub struct GraphqlNotificationInboxPosition {
    /// The sort time, RFC 3339.
    sort_at: String,
    /// The entity id that breaks ties at `sortAt`.
    entity_id: String,
}

/// One page of the viewer's notification inbox, newest group first.
#[derive(SimpleObject)]
#[graphql(name = "NotificationInboxPage")]
pub struct GraphqlNotificationInboxPage<E: SoupEntityEdges> {
    /// The page's entries.
    entries: Vec<GraphqlNotificationInboxEntry<E>>,
    /// Cursor for the next page; absent once the inbox is exhausted.
    next_cursor: Option<String>,
    /// Where this page's read stopped, the position `nextCursor` resumes
    /// after; absent once the inbox is exhausted. A filtered page can read
    /// past its last entry, so a live change placed after that entry but not
    /// after this position belongs to this page rather than a later one.
    next_position: Option<GraphqlNotificationInboxPosition>,
}

impl<E: SoupEntityEdges> GraphqlNotificationInboxPage<E> {
    /// Build the GraphQL page for a domain page.
    pub fn new(page: InboxPage<SoupProjectionHydration>) -> Self {
        Self {
            entries: page
                .entries
                .into_iter()
                .map(GraphqlNotificationInboxEntry::new)
                .collect(),
            next_cursor: page.next.as_ref().map(|next| next.encode()),
            next_position: page.next.map(|next| GraphqlNotificationInboxPosition {
                sort_at: next.sort_at.to_rfc3339(),
                entity_id: next.entity_id,
            }),
        }
    }
}

/// A group that belongs in the subscribed inbox, with its current rows and
/// placement. Insert it, or move it to its new `sortAt`.
#[derive(SimpleObject)]
#[graphql(name = "NotificationInboxEntryUpserted")]
pub struct GraphqlNotificationInboxEntryUpserted<E: SoupEntityEdges> {
    /// The entry.
    entry: GraphqlNotificationInboxEntry<E>,
}

/// A group with no matching row left in the subscribed inbox: done,
/// filtered out or inaccessible. The entity itself is not necessarily
/// deleted.
#[derive(SimpleObject)]
#[graphql(name = "NotificationInboxEntryRemoved")]
pub struct GraphqlNotificationInboxEntryRemoved {
    /// The removed group's id.
    group_id: ID,
}

/// Changes may have been missed: refetch the inbox.
#[derive(SimpleObject)]
#[graphql(name = "NotificationInboxInvalidated")]
pub struct GraphqlNotificationInboxInvalidated {
    /// Always true.
    refresh: bool,
}

/// One change to an inbox's membership, placement or rows.
#[expect(
    clippy::large_enum_variant,
    reason = "upserts dominate and carry hydrated entries"
)]
#[derive(Union)]
#[graphql(name = "NotificationInboxPatch")]
pub enum GraphqlNotificationInboxPatch<E: SoupEntityEdges> {
    /// A group belongs in the inbox with these rows and this placement.
    Upserted(GraphqlNotificationInboxEntryUpserted<E>),
    /// A group no longer belongs in the inbox.
    Removed(GraphqlNotificationInboxEntryRemoved),
    /// The inbox must be refetched.
    Invalidated(GraphqlNotificationInboxInvalidated),
}

impl<E: SoupEntityEdges> GraphqlNotificationInboxPatch<E> {
    /// The patch announcing that changes may have been missed.
    pub fn invalidated() -> Self {
        Self::Invalidated(GraphqlNotificationInboxInvalidated { refresh: true })
    }
}

impl<E: SoupEntityEdges> From<InboxChange<SoupProjectionHydration>>
    for GraphqlNotificationInboxPatch<E>
{
    fn from(change: InboxChange<SoupProjectionHydration>) -> Self {
        match change {
            InboxChange::Upserted(entry) => Self::Upserted(GraphqlNotificationInboxEntryUpserted {
                entry: GraphqlNotificationInboxEntry::new(entry),
            }),
            InboxChange::Removed(group) => Self::Removed(GraphqlNotificationInboxEntryRemoved {
                group_id: ID(group.id()),
            }),
        }
    }
}

/// How many unread rows of one kind the viewer's inbox holds.
#[derive(SimpleObject, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "NotificationInboxUnreadCount")]
pub struct GraphqlNotificationInboxUnreadCount {
    /// The kind of row.
    row_type: GraphqlNotificationInboxRowType,
    /// Its unread rows across the whole inbox. Counting stops soon after
    /// 100, so present a total of 100 or more as "99+".
    count: i32,
    /// How many of `count` Chat shows as unread: channel rows holding an
    /// unseen top-level message or a mention. Replies, reactions and pings
    /// are unread in the inbox alone. Counting stops as `count`'s does.
    chat_count: i32,
}

impl GraphqlNotificationInboxUnreadCount {
    /// The counts of every kind with an unread row, in the kinds' declared
    /// order.
    pub fn list(unread: &UnreadRows) -> Vec<Self> {
        let chat_counts = unread.chat_counts();
        let to_i32 = |count: u32| i32::try_from(count).unwrap_or(i32::MAX);
        let mut counts: Vec<Self> = unread
            .counts()
            .into_iter()
            .map(|(row_type, count)| Self {
                row_type: row_type.into(),
                count: to_i32(count),
                chat_count: to_i32(chat_counts.get(&row_type).copied().unwrap_or(0)),
            })
            .collect();
        counts.sort_by_key(|count| count.row_type as usize);
        counts
    }
}

/// What the navigation shows as unread beside Notifications, Channels and
/// Mail. Each number is the row count of the unread list its view shows.
/// Counting stops soon after 100, so present 100 or more as "99+".
#[derive(SimpleObject, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "NavigationUnread")]
pub struct GraphqlNavigationUnread {
    /// The inbox's unread rows by kind. Their `count`s add up to the number
    /// beside Notifications, less any kind the client does not list.
    inbox: Vec<GraphqlNotificationInboxUnreadCount>,
    /// The conversations Chat lists as unread: channels with an unseen
    /// top-level message or a mention of the viewer.
    channels: i32,
    /// The threads Mail lists as unread Important, across every inbox the
    /// viewer reads. Null while Mail could not be counted: the other numbers
    /// still hold, and a payload with the count follows.
    mail: Option<i32>,
}

impl GraphqlNavigationUnread {
    /// The payload for the inbox's unread rows and Mail's count.
    pub(crate) fn new(inbox: &UnreadRows, mail: Option<u32>) -> Self {
        let to_i32 = |count: u32| i32::try_from(count).unwrap_or(i32::MAX);
        Self {
            inbox: GraphqlNotificationInboxUnreadCount::list(inbox),
            channels: to_i32(inbox.chat_conversations()),
            mail: mail.map(to_i32),
        }
    }
}

/// Where a clear of the inbox is in its life. Values may be added; treat one
/// you do not know as still running.
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
#[graphql(name = "NotificationInboxClearStatus")]
pub enum GraphqlNotificationInboxClearStatus {
    /// Rows are still being cleared.
    Applying,
    /// Every matching row is cleared.
    Done,
    /// An undo is restoring what the clear changed.
    Undoing,
    /// The undo finished.
    Undone,
    /// The clear stopped partway and was given up; what it cleared can still
    /// be undone.
    Failed,
}

impl From<ClearStatus> for GraphqlNotificationInboxClearStatus {
    fn from(status: ClearStatus) -> Self {
        match status {
            ClearStatus::Applying => Self::Applying,
            ClearStatus::Done => Self::Done,
            ClearStatus::Undoing => Self::Undoing,
            ClearStatus::Undone => Self::Undone,
            ClearStatus::Failed => Self::Failed,
        }
    }
}

/// A clear of the notification inbox: what it covers, frozen when it
/// started, and how far it has got. While it is applying, hide every row it
/// covers; once it is undone, show them again.
#[derive(SimpleObject)]
#[graphql(name = "NotificationInboxClear")]
pub struct GraphqlNotificationInboxClear {
    /// The clear's id. Not `id`: the client cache reads an `id` field as
    /// entity identity.
    clear_id: ID,
    /// Where the clear is in its life.
    status: GraphqlNotificationInboxClearStatus,
    /// The row kinds it clears; never empty.
    row_types: Vec<GraphqlNotificationInboxRowType>,
    /// Whether it clears unread rows only.
    unread_only: bool,
    /// RFC 3339 time; it clears only rows whose newest notification arrived
    /// at or after it. Absent when it clears rows of any age.
    since: Option<String>,
    /// RFC 3339 time the clear started. Notifications that arrived later
    /// are not cleared.
    as_of: String,
    /// Rows cleared so far.
    row_count: i32,
    /// Notifications an undo has reopened so far.
    restored_count: i32,
    /// Grows with every change to the clear; drop a copy older than one you
    /// already have.
    revision: i32,
}

impl From<ClearAction> for GraphqlNotificationInboxClear {
    fn from(action: ClearAction) -> Self {
        Self {
            clear_id: ID(action.id.to_string()),
            status: action.status.into(),
            row_types: action.scope.row_types.into_iter().map(Into::into).collect(),
            unread_only: action.scope.unread_only,
            since: action.since.map(|since| since.to_rfc3339()),
            as_of: action.as_of.to_rfc3339(),
            row_count: i32::try_from(action.rows).unwrap_or(i32::MAX),
            restored_count: i32::try_from(action.restored).unwrap_or(i32::MAX),
            revision: i32::try_from(action.revision).unwrap_or(i32::MAX),
        }
    }
}
