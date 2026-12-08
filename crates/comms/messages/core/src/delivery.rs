use super::{models::*, notification::*, ports::*};
use crate::block_reactions::{BlockReactionEvents, DocumentBlockReactionsChanged};
use std::collections::HashSet;

#[cfg(test)]
mod test;

/// Parent and thread facts used when delivering a discussion event.
#[derive(Debug, Clone)]
pub struct DiscussionContext {
    /// Parent display name.
    pub name: String,
    /// Who owns the parent: a document's or project's owner, or the owners
    /// of a CRM record's deals, of which there may be none.
    pub owners: Vec<String>,
    /// Optional document extension.
    pub file_type: Option<String>,
    /// Whether the document is a task.
    pub is_task: bool,
    /// Prior authors in this thread.
    pub participants: Vec<String>,
    /// Current task or initiative assignees.
    pub assignees: Vec<String>,
    /// Optional sender avatar used by push notification attachments.
    pub sender_profile_picture: Option<String>,
    /// Current PUBLIC or TEAM document link access, if enabled.
    pub link_share_access: Option<entity_access_core::models::AccessLevel>,
}

/// Reads facts without deciding notification or access policy.
pub trait DiscussionContextReader: Send + Sync + 'static {
    /// Read the sender avatar, independently of notification policy.
    fn sender_profile_picture(
        &self,
        _actor: &str,
    ) -> impl Future<Output = Result<Option<String>, rootcause::Report>> + Send {
        async { Ok(None) }
    }
    /// Load parent metadata, authors, and assignments.
    fn context(
        &self,
        parent: &MessageParent,
        root: uuid::Uuid,
    ) -> impl Future<Output = Result<DiscussionContext, rootcause::Report>> + Send;
}

/// Current parent access, rechecked before any content is delivered.
pub trait MessageAudienceAccess: Send + Sync + 'static {
    /// Return only candidates who can currently view this parent.
    fn viewers(
        &self,
        parent: &MessageParent,
        candidates: HashSet<String>,
    ) -> impl Future<Output = Result<HashSet<String>, rootcause::Report>> + Send;
}

/// Live subscriptions and targeted event transport.
pub trait MessageRealtime: Send + Sync + 'static {
    /// Users watching the parent; these are candidates, not authorization evidence.
    fn subscribers(
        &self,
        parent: &MessageParent,
    ) -> impl Future<Output = Result<HashSet<String>, rootcause::Report>> + Send;
    /// Send a change only to the verified users.
    fn send(
        &self,
        event: &MessageEvent,
        users: HashSet<String>,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// The block reaction payload on the document discussion realtime transport.
pub trait BlockReactionRealtime: MessageRealtime {
    /// Send an invalidation only to verified viewers.
    fn send_block_reactions_changed(
        &self,
        event: DocumentBlockReactionsChanged,
        users: HashSet<String>,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// A notification whose semantic reason and audience have been selected.
pub struct DiscussionNotification<'a> {
    /// Committed message event.
    pub event: &'a MessageEvent,
    /// Message being announced.
    pub message: &'a Message,
    /// Parent display metadata.
    pub context: &'a DiscussionContext,
    /// Recipient with current view access.
    pub recipient: String,
    /// Contextual wording and routing.
    pub reason: CommentNotificationReason,
}

/// Notification transport; it cannot grant access to mentioned users.
pub trait DiscussionNotifier: Send + Sync + 'static {
    /// Deliver an already-selected notification.
    fn send(
        &self,
        notification: DiscussionNotification<'_>,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// Persists document visibility selected by the discussion mention policy.
pub trait DiscussionMentionSharing: Send + Sync + 'static {
    /// Record explicit access without lowering existing grants. The adapter must
    /// recheck the observed link level before writing if it may have changed.
    fn grant(
        &self,
        document: uuid::Uuid,
        users: Vec<String>,
        level: entity_access_core::models::AccessLevel,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// Delivery compositions without document sharing.
#[derive(Clone)]
pub struct NoDiscussionSharing;
impl DiscussionMentionSharing for NoDiscussionSharing {
    async fn grant(
        &self,
        _: uuid::Uuid,
        _: Vec<String>,
        _: entity_access_core::models::AccessLevel,
    ) -> Result<(), rootcause::Report> {
        Ok(())
    }
}

/// Discussion delivery policy for comments on documents and initiatives.
#[derive(Clone)]
pub struct DiscussionDelivery<C, A, R, N, S = NoDiscussionSharing> {
    context: C,
    access: A,
    realtime: R,
    notifications: N,
    sharing: S,
}

impl<C, A, R, N> DiscussionDelivery<C, A, R, N> {
    /// Compose delivery using fact, authorization, and transport ports.
    pub fn new(context: C, access: A, realtime: R, notifications: N) -> Self {
        Self {
            context,
            access,
            realtime,
            notifications,
            sharing: NoDiscussionSharing,
        }
    }

    /// Preserve explicit visibility for mentions on link-shared documents.
    pub fn with_sharing<S: DiscussionMentionSharing>(
        self,
        sharing: S,
    ) -> DiscussionDelivery<C, A, R, N, S> {
        DiscussionDelivery {
            context: self.context,
            access: self.access,
            realtime: self.realtime,
            notifications: self.notifications,
            sharing,
        }
    }
}

impl<C, A: MessageAudienceAccess, R: MessageRealtime, N, S> DiscussionDelivery<C, A, R, N, S> {
    async fn live_viewers(
        &self,
        parent: &MessageParent,
    ) -> Result<HashSet<String>, rootcause::Report> {
        let candidates = self.realtime.subscribers(parent).await?;
        self.access.viewers(parent, candidates).await
    }
}

impl<C, A, R, N, S> BlockReactionEvents for DiscussionDelivery<C, A, R, N, S>
where
    C: Send + Sync + 'static,
    A: MessageAudienceAccess,
    R: BlockReactionRealtime,
    N: Send + Sync + 'static,
    S: Send + Sync + 'static,
{
    #[tracing::instrument(name = "discussion.deliver_block_reactions", skip_all, fields(document_id = %event.document_id, block_id = %event.block_id))]
    async fn changed(
        &self,
        parent: &MessageParent,
        event: DocumentBlockReactionsChanged,
    ) -> Result<(), rootcause::Report> {
        let viewers = self.live_viewers(parent).await?;
        self.realtime
            .send_block_reactions_changed(event, viewers)
            .await
    }
}

impl<
    C: DiscussionContextReader,
    A: MessageAudienceAccess,
    R: MessageRealtime,
    N: DiscussionNotifier,
    S: DiscussionMentionSharing,
> MessageEventPublisher for DiscussionDelivery<C, A, R, N, S>
{
    async fn publish(&self, event: MessageEvent) -> Result<(), rootcause::Report> {
        if matches!(event.parent, MessageParent::Channel(_)) {
            return Err(rootcause::report!(
                "discussion delivery requires an entity parent"
            ));
        }
        // Run notification delivery even if the transient transport is unavailable.
        let realtime = async {
            let viewers = self.live_viewers(&event.parent).await?;
            self.realtime.send(&event, viewers).await
        }
        .await;
        // Call chat is delivered in the live sidebar, without document comment notifications.
        if matches!(event.parent, MessageParent::Call(_)) {
            return realtime;
        }
        let posted = match &event.change {
            MessageChange::Posted {
                message,
                mentions,
                notification_policy,
            } => Some((message, mentions, *notification_policy)),
            MessageChange::Edited {
                message,
                mentions,
                notification_policy: PatchMessageNotificationPolicy::NotifyAsPostedMessage,
                ..
            } => Some((message, mentions, PostMessageNotificationPolicy::Default)),
            _ => None,
        };
        let Some((message, mentions, policy)) = posted else {
            return realtime;
        };
        let mentioned: Vec<String> = mentions
            .iter()
            .filter(|m| m.entity_type == "user")
            .map(|m| m.entity_id.clone())
            .collect();
        // A silent post only has to grant a mention's link access, which only
        // a document confers.
        let silent = policy == PostMessageNotificationPolicy::Silent;
        let may_grant_access =
            matches!(event.parent, MessageParent::Document(_)) && !mentioned.is_empty();
        if silent && !may_grant_access {
            return realtime;
        }
        let mut context = self
            .context
            .context(&event.parent, message.root_id())
            .await?;
        // Only document link sharing confers explicit visibility on mention.
        // A silent post still confers it: the policy narrows who hears about
        // a message, never who can open what it mentions them in.
        if may_grant_access && let Some(level) = context.link_share_access {
            match uuid::Uuid::parse_str(&event.parent.entity_id()) {
                Ok(document) => {
                    self.sharing
                        .grant(document, mentioned.clone(), level)
                        .await?;
                }
                Err(_) => tracing::warn!(
                    document = %event.parent.entity_id(),
                    "mention access is not granted on a legacy document id"
                ),
            }
        }
        if silent {
            return realtime;
        }
        context.sender_profile_picture = self
            .context
            .sender_profile_picture(&event.actor)
            .await
            .unwrap_or(None);
        let mut audience = CommentAudience {
            mentioned,
            participants: context.participants.clone(),
            assignees: context.assignees.clone(),
            owners: context.owners.clone(),
            ..Default::default()
        };
        if policy == PostMessageNotificationPolicy::MentionsOnly {
            audience.participants.clear();
            audience.assignees.clear();
            audience.owners.clear();
        }
        let candidates = audience
            .mentioned
            .iter()
            .chain(&audience.participants)
            .chain(&audience.assignees)
            .chain(&audience.owners)
            .cloned()
            .collect();
        audience.authorized = self.access.viewers(&event.parent, candidates).await?;
        let recipients = comment_recipients(
            &event.parent,
            &event.actor,
            message.thread_id.is_some(),
            &audience,
        );
        let mut delivery_error = None;
        for (recipient, reason) in recipients {
            if let Err(error) = self
                .notifications
                .send(DiscussionNotification {
                    event: &event,
                    message,
                    context: &context,
                    recipient,
                    reason,
                })
                .await
            {
                delivery_error = Some(error);
            }
        }
        if let Some(error) = delivery_error {
            return Err(error);
        }
        realtime
    }
}

/// Routes a committed event using its persisted parent, never client metadata.
#[derive(Clone)]
pub struct ParentMessagePublisher<C, D> {
    channels: C,
    discussions: D,
}

impl<C, D> ParentMessagePublisher<C, D> {
    /// Compose channel behavior with entity discussion behavior.
    pub fn new(channels: C, discussions: D) -> Self {
        Self {
            channels,
            discussions,
        }
    }
}

impl<C: MessageEventPublisher, D: MessageEventPublisher> MessageEventPublisher
    for ParentMessagePublisher<C, D>
{
    async fn publish(&self, event: MessageEvent) -> Result<(), rootcause::Report> {
        match event.parent {
            MessageParent::Channel(_) => self.channels.publish(event).await,
            _ => self.discussions.publish(event).await,
        }
    }
}
