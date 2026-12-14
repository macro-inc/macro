//! Postgres reads behind email search scoping.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use email_contacts_outbound::get::ThreadContactsMap;
use email_labels_core::reads::LabelReads;
use email_threads_core::attachments::ThreadAttachmentKind;
use email_threads_core::search::ThreadStateFilter;
use email_threads_core::windows::{SetWindowRows, WindowSet};
use email_threads_outbound::indexes::index_ready;
use email_threads_outbound::search_filters::{
    calendar_thread_ids, draft_thread_ids, sent_thread_ids, thread_ids_matching_states,
};
use email_threads_outbound::sender_mail;
use email_threads_outbound::sender_mail::RECEIVED_FROM_INDEX;
use email_threads_outbound::set_windows;
use email_threads_outbound::set_windows::window_index;
use email_types::service::message::MessageSenderInfo;
use entity_access_outbound::{
    get_user_source_ids, project_email_threads, project_shared_email_threads, shared_email_threads,
};
use entity_kind::EntityType;
use favorites_core::models::FavoriteFilter;
use favorites_core::ports::FavoritesRepo;
use favorites_outbound::pg_favorites_repo::PgFavoritesRepo;
use item_filters::ast::email::AttachmentKind;
use macro_user_id::user_id::MacroUserIdStr;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use properties_outbound::property_definition_queries::get_caller_tag_definitions_with_options;
use properties_types::service::tag_sets::CallerTagSets;
use readonly_pool::ReadOnlyPool;
use rootcause::Report;
use uuid::Uuid;

use search_service_core::email_search::{
    EmailSearchSource, ReceivedMail, ReceivedMessage, SetThread, SetWindowRead, SharedThread,
    TagOption, ThreadSet, ThreadStates,
};
use search_service_core::sender_narrowing::SenderSearch;
use search_service_core::set_windows::WindowedSet;

#[cfg(test)]
mod test;

pub struct EmailSearchPgSource {
    pub db: ReadOnlyPool,
    pub favorites: PgFavoritesRepo,
    pub window_indexes: WindowIndexes,
}

/// How often a missing index is looked for again.
const INDEX_RECHECK: Duration = Duration::from_secs(60);

/// Whether one index a window reads is ready on this pool. A deploy can run
/// ahead of the migration that builds it, so it is looked for until it is
/// there, at most once a [`INDEX_RECHECK`], and then trusted.
#[derive(Clone)]
pub struct IndexReadiness {
    index: &'static str,
    known: Arc<Mutex<Option<IndexCheck>>>,
}

#[derive(Clone, Copy)]
enum IndexCheck {
    Ready,
    Missing(Instant),
}

impl IndexReadiness {
    pub fn new(index: &'static str) -> Self {
        Self {
            index,
            known: Arc::default(),
        }
    }

    async fn ready(&self, db: &ReadOnlyPool) -> Result<bool, Report> {
        let known = *self.known.lock().unwrap_or_else(PoisonError::into_inner);
        match known {
            Some(IndexCheck::Ready) => return Ok(true),
            Some(IndexCheck::Missing(at)) if at.elapsed() < INDEX_RECHECK => return Ok(false),
            _ => {}
        }
        let ready = index_ready(db, self.index)
            .await
            .map_err(|error| rootcause::report!("{error:#}"))?;
        *self.known.lock().unwrap_or_else(PoisonError::into_inner) = Some(if ready {
            IndexCheck::Ready
        } else {
            IndexCheck::Missing(Instant::now())
        });
        Ok(ready)
    }
}

/// Whether each index a window walks is ready on this pool: a sender's
/// received mail, and the Sent and Calendar threads by their newest message.
#[derive(Clone)]
pub struct WindowIndexes {
    received_from: IndexReadiness,
    sent: IndexReadiness,
    calendar: IndexReadiness,
}

impl Default for WindowIndexes {
    fn default() -> Self {
        Self {
            received_from: IndexReadiness::new(RECEIVED_FROM_INDEX),
            sent: IndexReadiness::new(window_index(WindowSet::Sent)),
            calendar: IndexReadiness::new(window_index(WindowSet::Calendar)),
        }
    }
}

fn window_set(set: WindowedSet) -> WindowSet {
    match set {
        WindowedSet::Sent => WindowSet::Sent,
        WindowedSet::Calendar => WindowSet::Calendar,
    }
}

fn limit(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

fn shared_thread(thread: entity_access_outbound::SharedEmailThread) -> SharedThread {
    SharedThread {
        thread_id: thread.thread_id,
        link_id: thread.link_id,
    }
}

fn attachment_kind(kind: AttachmentKind) -> ThreadAttachmentKind {
    match kind {
        AttachmentKind::Pdf => ThreadAttachmentKind::Pdf,
        AttachmentKind::Image => ThreadAttachmentKind::Image,
        AttachmentKind::Document => ThreadAttachmentKind::Document,
    }
}

/// The tag options `user` can see, from every tag set they can use.
pub(crate) async fn caller_tag_options(
    db: &ReadOnlyPool,
    user: &MacroUserId<Lowercase<'_>>,
) -> Result<Vec<TagOption>, Report> {
    let definitions = get_caller_tag_definitions_with_options(db, user.as_ref())
        .await
        .map_err(|error| rootcause::report!("{error:#}"))?;
    Ok(CallerTagSets::new(definitions)
        .options()
        .iter()
        .map(|option| TagOption {
            label: option.label.clone(),
            option_id: option.option_id,
        })
        .collect())
}

impl EmailSearchSource for EmailSearchPgSource {
    async fn shared_threads(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        own_link_ids: &[Uuid],
        requested: &[Uuid],
        max: usize,
    ) -> Result<Vec<SharedThread>, Report> {
        let sources = get_user_source_ids(&self.db, Some(user))
            .await
            .map_err(|error| rootcause::report!("{error:#}"))?;
        let threads =
            shared_email_threads(&self.db, &sources, own_link_ids, requested, limit(max)).await?;
        Ok(threads.into_iter().map(shared_thread).collect())
    }

    async fn project_threads(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        own_link_ids: &[Uuid],
        project_ids: &[String],
        requested: &[Uuid],
        include_own: bool,
        include_thread_shares: bool,
        max: usize,
    ) -> Result<Vec<SharedThread>, Report> {
        let sources = get_user_source_ids(&self.db, Some(user))
            .await
            .map_err(|error| rootcause::report!("{error:#}"))?;
        let threads = project_email_threads(
            &self.db,
            &sources,
            own_link_ids,
            project_ids,
            requested,
            include_own,
            include_thread_shares,
            limit(max),
        )
        .await?;
        Ok(threads.into_iter().map(shared_thread).collect())
    }

    async fn project_shared_threads(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        own_link_ids: &[Uuid],
        thread_ids: &[Uuid],
    ) -> Result<Vec<SharedThread>, Report> {
        let sources = get_user_source_ids(&self.db, Some(user))
            .await
            .map_err(|error| rootcause::report!("{error:#}"))?;
        let threads =
            project_shared_email_threads(&self.db, &sources, own_link_ids, thread_ids).await?;
        Ok(threads.into_iter().map(shared_thread).collect())
    }

    async fn set_window(
        &self,
        link_ids: &[Uuid],
        set: WindowedSet,
        before: Option<DateTime<Utc>>,
        newer_limit: Option<usize>,
        max: usize,
    ) -> Result<SetWindowRead, Report> {
        let index = match set {
            WindowedSet::Sent => &self.window_indexes.sent,
            WindowedSet::Calendar => &self.window_indexes.calendar,
        };
        if !index.ready(&self.db).await? {
            return Ok(SetWindowRead::IndexMissing);
        }
        let rows = set_windows::set_window(
            &self.db,
            window_set(set),
            link_ids,
            before,
            newer_limit,
            max,
        )
        .await
        .map_err(|error| rootcause::report!("{error:#}"))?;
        Ok(match rows {
            SetWindowRows::TooManyNewer => SetWindowRead::TooManyNewer,
            SetWindowRows::Threads {
                undated,
                newer,
                window,
            } => SetWindowRead::Threads {
                undated,
                newer,
                window: window
                    .into_iter()
                    .map(|thread| SetThread {
                        thread_id: thread.id,
                        latest_at: thread.latest_at,
                    })
                    .collect(),
            },
        })
    }

    async fn threads_in_set(
        &self,
        link_ids: &[Uuid],
        set: ThreadSet,
        max: usize,
    ) -> Result<Vec<Uuid>, Report> {
        let ids = match set {
            ThreadSet::Calendar => calendar_thread_ids(&self.db, link_ids, limit(max)).await,
            ThreadSet::Sent => sent_thread_ids(&self.db, link_ids, limit(max)).await,
            ThreadSet::Drafts => draft_thread_ids(&self.db, link_ids, limit(max)).await,
        };
        ids.map_err(|error| rootcause::report!("{error:#}"))
    }

    async fn threads_in_states(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        thread_ids: &[Uuid],
        states: &ThreadStates,
    ) -> Result<HashSet<Uuid>, Report> {
        let filter = ThreadStateFilter {
            is_read: states.is_read,
            inbox_visible: states.done.map(|done| !done),
            calendar_only: states.calendar_only,
            notification_states: states
                .notification_states
                .iter()
                .map(|state| state.as_str().to_string())
                .collect(),
            sent: states.sent,
            has_draft: states.has_draft,
            attachment_kinds: if states.has_attachment {
                vec![ThreadAttachmentKind::Any]
            } else {
                states
                    .attachments
                    .iter()
                    .copied()
                    .map(attachment_kind)
                    .collect()
            },
        };
        let ids = thread_ids_matching_states(&self.db, thread_ids, user.as_ref(), &filter)
            .await
            .map_err(|error| rootcause::report!("{error:#}"))?;
        Ok(ids.into_iter().collect())
    }

    async fn favorite_threads(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        max: usize,
    ) -> Result<Vec<Uuid>, Report> {
        let user = MacroUserIdStr::parse_from_str(user.as_ref())
            .map_err(|error| rootcause::report!("{error:#}"))?;
        let filter = FavoriteFilter {
            entity_types: vec![EntityType::EmailThread],
            ..FavoriteFilter::default()
        };
        let favorites = self
            .favorites
            .list_favorites(&user, &filter)
            .await
            .map_err(|error| rootcause::report!("{error:?}"))?;
        Ok(favorites
            .iter()
            .filter_map(|favorite| Uuid::parse_str(&favorite.entity_id).ok())
            .take(max)
            .collect())
    }

    async fn tag_options(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<TagOption>, Report> {
        caller_tag_options(&self.db, user).await
    }

    async fn received_from(
        &self,
        sender: &SenderSearch,
        before: Option<DateTime<Utc>>,
        count: usize,
    ) -> Result<ReceivedMail, Report> {
        let own = sender_mail::is_inbox_address(&self.db, &sender.inbox_link_ids, &sender.address)
            .await
            .map_err(|error| rootcause::report!("{error:#}"))?;
        if own {
            return Ok(ReceivedMail::OwnInbox);
        }
        if !self.window_indexes.received_from.ready(&self.db).await? {
            return Ok(ReceivedMail::IndexMissing);
        }
        let messages = sender_mail::received_from(
            &self.db,
            &sender.link_ids,
            &sender.address,
            before,
            limit(count),
        )
        .await
        .map_err(|error| rootcause::report!("{error:#}"))?;
        Ok(ReceivedMail::Messages(
            messages
                .into_iter()
                .map(|message| ReceivedMessage {
                    thread_id: message.thread_id,
                    received_at: message.received_at,
                })
                .collect(),
        ))
    }

    async fn own_mail_threads(
        &self,
        sender: &SenderSearch,
        after: DateTime<Utc>,
        before: Option<DateTime<Utc>>,
        count: usize,
    ) -> Result<Option<Vec<Uuid>>, Report> {
        sender_mail::own_mail_threads(
            &self.db,
            &sender.link_ids,
            &sender.address,
            after,
            before,
            count,
        )
        .await
        .map_err(|error| rootcause::report!("{error:#}"))
    }

    async fn inbox_labels(&self, link_ids: &[Uuid]) -> Result<Vec<String>, Report> {
        let mut names = Vec::new();
        for link_id in link_ids {
            let labels = email_labels_outbound::PgLabelCatalog(&self.db)
                .labels_by_link_id(*link_id)
                .await
                .map_err(|error| rootcause::report!("{error:#}"))?;
            names.extend(labels.into_iter().filter_map(|label| label.name));
        }
        Ok(names)
    }

    async fn thread_senders(&self, thread_ids: &[Uuid]) -> Result<ThreadContactsMap, Report> {
        email_contacts_outbound::get::fetch_contacts_by_thread_ids(&self.db, thread_ids)
            .await
            .map_err(|error| rootcause::report!("{error:#}"))
    }

    async fn message_senders(
        &self,
        link_ids: &[Uuid],
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, MessageSenderInfo>, Report> {
        email_messages_outbound::get::get_message_sender_and_pretty_sender(
            &self.db,
            link_ids,
            message_ids,
        )
        .await
        .map_err(|error| rootcause::report!("{error:#}"))
    }
}
