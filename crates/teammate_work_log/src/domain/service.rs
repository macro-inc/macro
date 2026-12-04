//! The work log service: who may write what, and what a reader sees.

use std::collections::HashMap;

use macro_user_id::{cowlike::CowLike as _, user_id::MacroUserIdStr};
use model_entity::EntityType;
use tracing::{Level, field::Empty};
use uuid::Uuid;

use super::{
    models::{
        EntityLink, MAX_PAGE, NewWorkLog, RefusedLink, RevertRequest, WorkLogCursor, WorkLogError,
        WorkLogEvent, WorkLogKind, WorkLogPage, WriteOutcome,
    },
    ports::{EntityVisibility, TeamMembership, WorkLogRepo},
};

fn internal<E: std::error::Error + Send + Sync + 'static>(error: E) -> WorkLogError {
    WorkLogError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// The work log over its storage, entity visibility and teams.
pub struct WorkLogService<R, V, T> {
    repo: R,
    visibility: V,
    teams: T,
}

impl<R: WorkLogRepo, V: EntityVisibility, T: TeamMembership> WorkLogService<R, V, T> {
    /// Compose the service.
    pub fn new(repo: R, visibility: V, teams: T) -> Self {
        Self {
            repo,
            visibility,
            teams,
        }
    }

    /// Write a row the teammate's runtime sent: a note, a CAPTCHA or sign-in
    /// its code saw, a self change or a landing's tests. Every link and the
    /// task must be visible to the teammate; take-overs and revert requests
    /// are the harness's alone.
    #[tracing::instrument(
        name = "teammate.work_log.write",
        skip_all,
        fields(
            kind = ?row.event.kind(),
            links = row.links.len(),
            outcome = Empty,
            refused_type = Empty
        ),
        err(level = Level::INFO)
    )]
    pub async fn write_from_runtime(&self, row: NewWorkLog) -> Result<WriteOutcome, WorkLogError> {
        if !row.event.kind().runtime_writes() {
            return Err(WorkLogError::InvalidInput(
                "take-overs and revert requests are recorded by Macro, not the teammate"
                    .to_string(),
            ));
        }
        let row = row.validated()?;
        let task = task_link(&row);
        let links = row
            .links
            .iter()
            .map(|link| (RefusedLink::Entity(link.entity_type), link))
            .chain(task.as_ref().map(|link| (RefusedLink::Task, link)));
        for (refused, link) in links {
            if !self.visibility.can_view(&row.agent, link).await? {
                let span = tracing::Span::current();
                span.record("outcome", "not_visible");
                span.record("refused_type", refused.name());
                return Err(WorkLogError::NotVisible(refused));
            }
        }
        self.store(&row).await
    }

    /// Write a row Macro itself observed, such as a take-over.
    #[tracing::instrument(
        name = "teammate.work_log.write_system",
        skip_all,
        fields(kind = ?row.event.kind(), outcome = Empty),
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

    /// Ask the teammate to revert one of its self changes, for a person on
    /// its team: never a teammate, itself or another. The change must be one
    /// of the teammate's own `self_change` rows. The request is a row of its
    /// own, with an id derived from the teammate and the change, so asking
    /// twice stores one request.
    #[tracing::instrument(
        name = "teammate.work_log.request_revert",
        skip_all,
        fields(outcome = Empty),
        err(level = Level::INFO)
    )]
    pub async fn request_revert(
        &self,
        reader: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'static>,
        change: Uuid,
    ) -> Result<WriteOutcome, WorkLogError> {
        let span = tracing::Span::current();
        let team_id = self
            .teams
            .shared_team(agent, reader)
            .await?
            .ok_or_else(|| {
                span.record("outcome", "not_on_team");
                WorkLogError::NotFound("teammate")
            })?;
        if self.teams.is_teammate(reader).await? {
            span.record("outcome", "asked_by_agent");
            return Err(WorkLogError::Forbidden(
                "only people on the teammate's team ask it to revert a change",
            ));
        }
        if self.repo.kind_of(agent, change).await.map_err(internal)?
            != Some(WorkLogKind::SelfChange)
        {
            span.record("outcome", "no_such_change");
            return Err(WorkLogError::NotFound("self change"));
        }
        let row = NewWorkLog {
            id: revert_request_id(agent, change),
            agent: agent.clone(),
            team_id,
            wake_id: None,
            task_id: None,
            event: WorkLogEvent::RevertRequested(RevertRequest {
                self_change: change,
                by: reader.clone().into_owned(),
            }),
            summary: "Asked to revert a change to how the teammate works".to_string(),
            links: Vec::new(),
            occurred_at: None,
        };
        let id = row.id;
        let outcome = self.write_system(row).await?;
        // A replay must be the request itself: a row of another kind that
        // took its id (the teammate can work the id out) would hide it.
        if outcome == WriteOutcome::Replayed
            && self.repo.kind_of(agent, id).await.map_err(internal)?
                != Some(WorkLogKind::RevertRequested)
        {
            span.record("outcome", "id_taken");
            return Err(WorkLogError::Conflict);
        }
        span.record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }

    /// A page of the revert requests the teammate has been sent, newest
    /// first: what its runtime polls for, following `next_cursor` to the
    /// end. Which ones it acted on is in its own changes log.
    #[tracing::instrument(
        name = "teammate.work_log.revert_requests",
        skip_all,
        fields(requests = Empty, more = Empty),
        err(level = Level::INFO)
    )]
    pub async fn revert_requests(
        &self,
        agent: &MacroUserIdStr<'_>,
        before: Option<WorkLogCursor>,
    ) -> Result<WorkLogPage, WorkLogError> {
        let mut entries = self
            .repo
            .revert_requests(agent, before, MAX_PAGE.saturating_add(1))
            .await
            .map_err(internal)?;
        let next_cursor = if entries.len() > usize::from(MAX_PAGE) {
            entries.truncate(usize::from(MAX_PAGE));
            entries.last().map(|entry| WorkLogCursor {
                occurred_at: entry.occurred_at,
                id: entry.id,
            })
        } else {
            None
        };
        let span = tracing::Span::current();
        span.record("requests", entries.len());
        span.record("more", next_cursor.is_some());
        Ok(WorkLogPage {
            entries,
            next_cursor,
        })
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
        if self.teams.shared_team(agent, reader).await?.is_none() {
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

/// The namespace revert request ids are derived in.
const REVERT_NAMESPACE: Uuid = Uuid::from_u128(0x6b1e_2f0a_9c3d_4e5f_8a7b_1c2d_3e4f_5a6b);

/// The id of the request to revert the teammate's `change`: the same for
/// every ask, and no other teammate's.
pub fn revert_request_id(agent: &MacroUserIdStr<'_>, change: Uuid) -> Uuid {
    let mut name = change.as_bytes().to_vec();
    name.extend_from_slice(agent.as_ref().as_bytes());
    Uuid::new_v5(&REVERT_NAMESPACE, &name)
}

fn task_link(row: &NewWorkLog) -> Option<EntityLink> {
    row.task_id.as_ref().map(|task_id| EntityLink {
        entity_type: EntityType::Document,
        entity_id: task_id.clone(),
    })
}
