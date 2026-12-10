//! Removes a disconnected link's calendar-event documents from the search index
//! as a throttled background OpenSearch task, reusing [`MailboxDeletes`] so the
//! delete holds no consumer worker and never stalls the Kafka poll loop.
//!
//! Disconnecting only a link's calendar leaves its `email_links` row in place,
//! so reconnecting calendar on that same inbox reuses the same `email_link_id`
//! while minting fresh `calendar_events.id` UUIDs. Before starting the
//! background `_delete_by_query`, this adapter refreshes `calendar_events` and
//! reads any live `calendar_events.id` rows currently on primary Postgres for
//! `source_link_id = link_id`, excluding them from the delete so a delayed or
//! replayed disconnect event never wipes events synced after a reconnect.

use std::sync::Arc;

use opensearch_client::{
    OpensearchClient,
    delete::email::{EmailDeleteTask, EmailDeleteTaskId},
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::process::email::mailbox_delete::{
    DOCS_PER_SECOND, DeleteSpanKind, DeleteTasks, MailboxDeletes, TaskStart,
};

#[cfg(test)]
mod test;

/// Upper bound on live events read for a reconnected link's exclusion list.
const LIVE_EVENTS_LIMIT: i64 = 100_001;

pub(crate) type CalendarLinkDeletes<T = CalendarLinkDeleteTasks> = MailboxDeletes<T>;

pub(crate) struct CalendarLinkDeleteTasks {
    opensearch_client: Arc<OpensearchClient>,
    db: PgPool,
}

impl CalendarLinkDeleteTasks {
    pub(crate) fn new(opensearch_client: Arc<OpensearchClient>, db: PgPool) -> Self {
        Self {
            opensearch_client,
            db,
        }
    }
}

impl DeleteTasks for CalendarLinkDeleteTasks {
    const SPAN_KIND: DeleteSpanKind = DeleteSpanKind::CalendarLink;
    const RECONNECTABLE_LINK: bool = true;

    async fn start(&self, link_id: Uuid) -> anyhow::Result<TaskStart> {
        let link_id_str = link_id.to_string();
        // Check for an already-running delete task first (for example, started
        // by another pod before a reconnect + second disconnect) so adopting it
        // skips an unnecessary refresh and Postgres scan, and marks the link for
        // a post-completion follow-up pass.
        if let Some(task_id) = self
            .opensearch_client
            .running_calendar_link_delete(&link_id_str)
            .await?
        {
            return Ok(TaskStart::adopted_preexisting(task_id));
        }
        // Refresh first so documents indexed moments before the disconnect are
        // visible to `_delete_by_query`, and any live event present in that
        // refreshed OpenSearch snapshot was already committed in Postgres.
        self.opensearch_client
            .refresh_calendar_events_index()
            .await?;
        let excluded_event_ids = live_calendar_event_ids(&self.db, link_id).await?;
        let (task_id, adopted_preexisting) = self
            .opensearch_client
            .start_calendar_link_delete(&link_id_str, &excluded_event_ids, DOCS_PER_SECOND)
            .await?
            .into_parts();
        Ok(TaskStart {
            task_id,
            adopted_preexisting,
        })
    }

    async fn progress(
        &self,
        task_id: &EmailDeleteTaskId,
    ) -> anyhow::Result<Option<EmailDeleteTask>> {
        Ok(self.opensearch_client.calendar_delete_task(task_id).await?)
    }

    async fn refresh(&self) -> anyhow::Result<()> {
        Ok(self
            .opensearch_client
            .refresh_calendar_events_index()
            .await?)
    }
}

#[tracing::instrument(skip(db), fields(live_events = tracing::field::Empty), err)]
async fn live_calendar_event_ids(db: &PgPool, link_id: Uuid) -> anyhow::Result<Vec<String>> {
    let mut transaction = db.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '10s'")
        .execute(&mut *transaction)
        .await?;
    let ids = sqlx::query_scalar!(
        "SELECT id FROM calendar_events WHERE source_link_id = $1 LIMIT $2",
        link_id,
        LIVE_EVENTS_LIMIT,
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;

    let limit = usize::try_from(LIVE_EVENTS_LIMIT).unwrap_or(usize::MAX);
    if ids.len() >= limit {
        anyhow::bail!(
            "calendar link {link_id} has at least {LIVE_EVENTS_LIMIT} live events; refusing unbounded exclusion list"
        );
    }
    tracing::Span::current().record("live_events", ids.len());
    Ok(ids.into_iter().map(|id| id.to_string()).collect())
}
