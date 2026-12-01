//! The work log service: who may write what, and what a reader sees.

use std::collections::HashMap;

use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use tracing::{Level, field::Empty};

use super::{
    models::{
        EntityLink, MAX_PAGE, NewWorkLog, WorkLogCursor, WorkLogError, WorkLogKind, WorkLogPage,
        WriteOutcome,
    },
    ports::{EntityVisibility, WorkLogRepo},
};

fn internal<E: std::error::Error + Send + Sync + 'static>(error: E) -> WorkLogError {
    WorkLogError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// The work log over its storage and entity visibility.
pub struct WorkLogService<R, V> {
    repo: R,
    visibility: V,
}

impl<R: WorkLogRepo, V: EntityVisibility> WorkLogService<R, V> {
    /// Compose the service.
    pub fn new(repo: R, visibility: V) -> Self {
        Self { repo, visibility }
    }

    /// Write a row the teammate's runtime sent: a note, or a CAPTCHA or
    /// sign-in its code saw. Every link and the task must be visible to the
    /// teammate; take-overs are the harness's alone.
    #[tracing::instrument(
        name = "teammate.work_log.write",
        skip_all,
        fields(kind = ?row.kind, links = row.links.len(), outcome = Empty),
        err(level = Level::INFO)
    )]
    pub async fn write_from_runtime(&self, row: NewWorkLog) -> Result<WriteOutcome, WorkLogError> {
        if matches!(row.kind, WorkLogKind::TakeOver | WorkLogKind::HandBack) {
            return Err(WorkLogError::InvalidInput(
                "take-overs are recorded by Macro, not the teammate".to_string(),
            ));
        }
        let row = row.validated()?;
        for link in row.links.iter().chain(task_link(&row).as_ref()) {
            if !self.visibility.can_view(&row.agent, link).await? {
                tracing::Span::current().record("outcome", "not_visible");
                return Err(WorkLogError::NotFound("linked entity"));
            }
        }
        self.store(&row).await
    }

    /// Write a row Macro itself observed, such as a take-over.
    #[tracing::instrument(
        name = "teammate.work_log.write_system",
        skip_all,
        fields(kind = ?row.kind, outcome = Empty),
        err
    )]
    pub async fn write_system(&self, row: NewWorkLog) -> Result<WriteOutcome, WorkLogError> {
        let row = row.validated()?;
        self.store(&row).await
    }

    async fn store(&self, row: &NewWorkLog) -> Result<WriteOutcome, WorkLogError> {
        let outcome = self
            .repo
            .insert(row)
            .await
            .map_err(internal)?
            .ok_or(WorkLogError::Conflict)?;
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }

    /// A page of the teammate's log for a reader on its team. Links and the
    /// task the reader cannot see are left out.
    #[tracing::instrument(
        name = "teammate.work_log.read",
        skip_all,
        fields(entries = Empty, hidden_links = Empty),
        err(level = Level::INFO)
    )]
    pub async fn read(
        &self,
        reader: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
        before: Option<WorkLogCursor>,
        limit: u8,
    ) -> Result<WorkLogPage, WorkLogError> {
        if limit == 0 || limit > MAX_PAGE {
            return Err(WorkLogError::InvalidInput(format!(
                "a page lists 1 to {MAX_PAGE} rows"
            )));
        }
        if self
            .repo
            .shared_team(agent, reader)
            .await
            .map_err(internal)?
            .is_none()
        {
            return Err(WorkLogError::NotFound("teammate"));
        }

        let mut entries = self
            .repo
            .page(agent, before, limit.saturating_add(1))
            .await
            .map_err(internal)?;
        let next_cursor = if entries.len() > usize::from(limit) {
            entries.truncate(usize::from(limit));
            entries.last().map(|entry| WorkLogCursor {
                occurred_at: entry.occurred_at,
                id: entry.id,
            })
        } else {
            None
        };

        let mut seen: HashMap<EntityLink, bool> = HashMap::new();
        let mut hidden = 0usize;
        for entry in &mut entries {
            let mut visible = Vec::with_capacity(entry.links.len());
            for link in std::mem::take(&mut entry.links) {
                if self.visible(reader, &link, &mut seen).await? {
                    visible.push(link);
                } else {
                    hidden += 1;
                }
            }
            entry.links = visible;
            if let Some(task_id) = entry.task_id.take() {
                let link = EntityLink {
                    entity_type: EntityType::Document,
                    entity_id: task_id,
                };
                if self.visible(reader, &link, &mut seen).await? {
                    entry.task_id = Some(link.entity_id);
                }
            }
        }
        let span = tracing::Span::current();
        span.record("entries", entries.len());
        span.record("hidden_links", hidden);
        Ok(WorkLogPage {
            entries,
            next_cursor,
        })
    }

    async fn visible(
        &self,
        reader: &MacroUserIdStr<'_>,
        link: &EntityLink,
        seen: &mut HashMap<EntityLink, bool>,
    ) -> Result<bool, WorkLogError> {
        if let Some(visible) = seen.get(link) {
            return Ok(*visible);
        }
        let visible = self.visibility.can_view(reader, link).await?;
        seen.insert(link.clone(), visible);
        Ok(visible)
    }
}

fn task_link(row: &NewWorkLog) -> Option<EntityLink> {
    row.task_id.as_ref().map(|task_id| EntityLink {
        entity_type: EntityType::Document,
        entity_id: task_id.clone(),
    })
}
