//! Planned sessions: who may plan, see, move, remove and log them.
//!
//! - Planning takes edit access to the task, as logging time does.
//! - A session is its planner's alone: to anyone else it does not exist.
//! - Seeing, moving and removing one's own session takes view access to its
//!   task, as changing one's own entry does.
//! - Logging one takes edit access, and only once it has started.
//! - Writes are refused while the rollout is off for the caller; reads are not.

#[cfg(test)]
mod test;

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use entity_access::domain::{
    models::{AccessError, EditAccessLevel, EntityType, RequiredPermission, ViewAccessLevel},
    ports::EntityAccessService,
};
use macro_user_id::user_id::MacroUserIdStr;
use tracing::{Level, field::Empty};
use uuid::Uuid;

use super::{
    TaskEditReceipt, TaskViewReceipt, TimeTrackingServiceImpl, WRITE_ATTEMPTS, authenticated,
    internal, repository,
};
use crate::domain::{
    events::TimeEntryEventPublisher,
    models::{DEFAULT_PAGE_LIMIT, LoggedTime, MAX_PAGE_LIMIT, TimeTrackingError},
    planned::{
        DayRange, LogPlannedSession, LoggedEntries, MAX_RANGE_ENTRIES, MAX_RANGE_SESSIONS,
        MISSING_SESSION, NewPlannedSession, NewSessionRow, PlannedSession, PlannedSessionCursor,
        PlannedSessionPage, PlannedSessionPageRequest, PlannedSessions, SessionRange, SessionSpan,
        may_change_session, session_entry,
    },
    ports::{
        Clock, InsertSessionOutcome, LogSessionOutcome, MoveSessionOutcome,
        PlannedSessionRepository, RemoveSessionOutcome, TimeTrackingChange, TimeTrackingRepository,
        TimeTrackingUpdates,
    },
};

/// The planned session use cases, called by the HTTP and GraphQL adapters.
pub trait PlannedSessionService: Send + Sync + 'static {
    /// Plan work on the task. Replaying the same id returns the stored session.
    fn plan_session(
        &self,
        receipt: &TaskEditReceipt,
        session: NewPlannedSession,
    ) -> impl Future<Output = Result<PlannedSession, TimeTrackingError>> + Send;

    /// A page of the caller's sessions on the task, earliest start first.
    fn task_sessions(
        &self,
        receipt: &TaskViewReceipt,
        page: PlannedSessionPageRequest,
    ) -> impl Future<Output = Result<PlannedSessionPage, TimeTrackingError>> + Send;

    /// The caller's sessions overlapping the span, on tasks they can see and
    /// out of the Trash, earliest start first.
    fn sessions_between(
        &self,
        user_id: &MacroUserIdStr<'static>,
        range: SessionRange,
    ) -> impl Future<Output = Result<PlannedSessions, TimeTrackingError>> + Send;

    /// The caller's own entries on the days, on tasks they can see and out
    /// of the Trash, oldest day first.
    fn logged_between(
        &self,
        user_id: &MacroUserIdStr<'static>,
        days: DayRange,
    ) -> impl Future<Output = Result<LoggedEntries, TimeTrackingError>> + Send;

    /// One of the caller's sessions.
    fn session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
    ) -> impl Future<Output = Result<PlannedSession, TimeTrackingError>> + Send;

    /// Move or resize the caller's session to a new span.
    fn move_session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<PlannedSession, TimeTrackingError>> + Send;

    /// Remove the caller's session.
    fn remove_session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
    ) -> impl Future<Output = Result<(), TimeTrackingError>> + Send;

    /// Turn the caller's started session into an entry of the same span, in
    /// one step: the session goes and the entry, under the session's id,
    /// takes its place. Logging a session already logged returns its entry.
    fn log_session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
        log: LogPlannedSession,
    ) -> impl Future<Output = Result<LoggedTime, TimeTrackingError>> + Send;

    /// A task closed at `closed_at` (Completed or Canceled): remove its
    /// sessions that had not started by then, everyone's, and tell each
    /// person. Time logged on it stays. Returns how many people had one.
    /// Applying a close twice removes nothing more.
    fn release_task_sessions(
        &self,
        task_id: &str,
        closed_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<usize, TimeTrackingError>> + Send;
}

/// Whether an access check let the caller through, said no, or failed.
fn granted<T: RequiredPermission>(
    access: Result<entity_access::domain::models::EntityAccessReceipt<T>, AccessError>,
    denied: TimeTrackingError,
    missing: TimeTrackingError,
) -> Result<(), TimeTrackingError> {
    match access {
        Ok(_) => Ok(()),
        Err(AccessError::Unauthorized | AccessError::UnauthorizedWithMessage(_)) => Err(denied),
        Err(AccessError::NotFound(_) | AccessError::BadRequest(_)) => Err(missing),
        Err(error @ (AccessError::Unavailable(_) | AccessError::Internal(_))) => {
            Err(internal(error))
        }
    }
}

impl<R, A, P, U, C> TimeTrackingServiceImpl<R, A, P, U, C>
where
    R: TimeTrackingRepository + PlannedSessionRepository,
    A: EntityAccessService,
    P: TimeEntryEventPublisher,
    U: TimeTrackingUpdates,
    C: Clock,
{
    /// The session, when the caller planned it and can still see its task.
    async fn own_session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
    ) -> Result<PlannedSession, TimeTrackingError> {
        let session = PlannedSessionRepository::session(&self.repo, session_id)
            .await
            .map_err(repository)?
            .filter(|session| may_change_session(session, user_id))
            .ok_or(TimeTrackingError::NotFound(MISSING_SESSION))?;
        let access = self
            .access
            .generate_entity_access_receipt::<ViewAccessLevel>(
                user_id,
                None,
                &session.task_id,
                EntityType::Document,
            )
            .await;
        granted(
            access,
            TimeTrackingError::NotFound(MISSING_SESSION),
            TimeTrackingError::NotFound(MISSING_SESSION),
        )?;
        Ok(session)
    }

    /// The task ids among `task_ids` the caller can see.
    async fn visible_tasks<'a>(
        &self,
        user_id: &MacroUserIdStr<'static>,
        task_ids: impl Iterator<Item = &'a String>,
    ) -> Result<HashSet<String>, TimeTrackingError> {
        let mut task_ids: Vec<String> = task_ids.cloned().collect();
        task_ids.sort_unstable();
        task_ids.dedup();
        if task_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let receipts = self
            .access
            .generate_document_view_access_receipts(user_id, &task_ids)
            .await
            .map_err(internal)?;
        Ok(receipts.into_keys().collect())
    }

    /// The entry a session became, when the caller already logged it and can
    /// still see its task.
    async fn logged_session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
    ) -> Result<LoggedTime, TimeTrackingError> {
        let logged = self
            .repo
            .entry(session_id)
            .await
            .map_err(repository)?
            .filter(|entry| entry.user_id == *user_id)
            .ok_or(TimeTrackingError::NotFound(MISSING_SESSION))?;
        let access = self
            .access
            .generate_entity_access_receipt::<ViewAccessLevel>(
                user_id,
                None,
                &logged.task_id,
                EntityType::Document,
            )
            .await;
        granted(
            access,
            TimeTrackingError::NotFound(MISSING_SESSION),
            TimeTrackingError::NotFound(MISSING_SESSION),
        )?;
        tracing::Span::current().record("outcome", "replayed");
        self.total_with(logged).await
    }

    fn sessions_changed(&self, user_id: &MacroUserIdStr<'static>, task_id: &str) {
        self.updates.changed(
            user_id,
            TimeTrackingChange {
                timer: false,
                task_id: Some(task_id.to_owned()),
                planned_sessions: true,
            },
        );
    }
}

impl<R, A, P, U, C> PlannedSessionService for TimeTrackingServiceImpl<R, A, P, U, C>
where
    R: TimeTrackingRepository + PlannedSessionRepository,
    A: EntityAccessService,
    P: TimeEntryEventPublisher,
    U: TimeTrackingUpdates,
    C: Clock,
{
    #[tracing::instrument(
        name = "time.plan_session",
        skip_all,
        fields(
            task_id = %receipt.entity().entity_id,
            session_id = Empty,
            minutes = Empty,
            outcome = Empty,
        ),
        err(level = Level::INFO)
    )]
    async fn plan_session(
        &self,
        receipt: &TaskEditReceipt,
        session: NewPlannedSession,
    ) -> Result<PlannedSession, TimeTrackingError> {
        let user_id = authenticated(receipt)?;
        self.require_enabled(user_id).await?;

        let span = SessionSpan::new(session.starts_at, session.ends_at, self.clock.now())?;
        let row = NewSessionRow {
            id: session.id.unwrap_or_else(Uuid::now_v7),
            task_id: receipt.entity().entity_id.clone(),
            user_id: user_id.clone(),
            span,
        };
        let current = tracing::Span::current();
        current.record("session_id", tracing::field::display(row.id));
        current.record("minutes", i64::from(span.minutes()));

        match self.repo.insert_session(&row).await.map_err(repository)? {
            InsertSessionOutcome::Inserted(stored) => {
                current.record("outcome", "created");
                self.sessions_changed(user_id, &stored.task_id);
                Ok(stored)
            }
            InsertSessionOutcome::Existing(stored)
                if stored.user_id == row.user_id && stored.task_id == row.task_id =>
            {
                current.record("outcome", "replayed");
                Ok(stored)
            }
            InsertSessionOutcome::Existing(_) => {
                current.record("outcome", "id_taken");
                Err(TimeTrackingError::Conflict(
                    "that session id belongs to another session",
                ))
            }
            InsertSessionOutcome::TaskUnavailable => {
                current.record("outcome", "task_unavailable");
                Err(TimeTrackingError::NotFound("task"))
            }
            InsertSessionOutcome::Logged => {
                current.record("outcome", "logged");
                Err(TimeTrackingError::Conflict(
                    "that session was logged; plan a new one",
                ))
            }
        }
    }

    #[tracing::instrument(
        name = "time.list_task_sessions",
        skip_all,
        fields(task_id = %receipt.entity().entity_id, sessions = Empty),
        err(level = Level::INFO)
    )]
    async fn task_sessions(
        &self,
        receipt: &TaskViewReceipt,
        page: PlannedSessionPageRequest,
    ) -> Result<PlannedSessionPage, TimeTrackingError> {
        let user_id = authenticated(receipt)?;
        let limit = page.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
        if limit == 0 || limit > MAX_PAGE_LIMIT {
            return Err(TimeTrackingError::InvalidInput(format!(
                "a page lists 1 to {MAX_PAGE_LIMIT} sessions"
            )));
        }

        // One more than the page tells whether another page follows.
        let mut sessions = self
            .repo
            .task_sessions(
                &receipt.entity().entity_id,
                user_id,
                u16::from(limit) + 1,
                page.after,
                page.from,
            )
            .await
            .map_err(repository)?;
        let next_cursor = if sessions.len() > usize::from(limit) {
            sessions.truncate(usize::from(limit));
            sessions.last().map(|session| PlannedSessionCursor {
                starts_at: session.starts_at,
                id: session.id,
            })
        } else {
            None
        };

        tracing::Span::current().record("sessions", sessions.len());
        Ok(PlannedSessionPage {
            sessions,
            next_cursor,
        })
    }

    #[tracing::instrument(
        name = "time.list_planned_sessions",
        skip_all,
        fields(
            from = %range.from(),
            to = %range.to(),
            sessions = Empty,
            complete = Empty,
        ),
        err(level = Level::INFO)
    )]
    async fn sessions_between(
        &self,
        user_id: &MacroUserIdStr<'static>,
        range: SessionRange,
    ) -> Result<PlannedSessions, TimeTrackingError> {
        let mut sessions = self
            .repo
            .sessions_between(user_id, range, MAX_RANGE_SESSIONS + 1)
            .await
            .map_err(repository)?;
        let complete = sessions.len() <= usize::from(MAX_RANGE_SESSIONS);
        sessions.truncate(usize::from(MAX_RANGE_SESSIONS));

        let visible = self
            .visible_tasks(user_id, sessions.iter().map(|session| &session.task_id))
            .await?;
        sessions.retain(|session| visible.contains(&session.task_id));

        let current = tracing::Span::current();
        current.record("sessions", sessions.len());
        current.record("complete", complete);
        Ok(PlannedSessions { sessions, complete })
    }

    #[tracing::instrument(
        name = "time.list_logged_entries",
        skip_all,
        fields(
            from = %days.from(),
            to = %days.to(),
            entries = Empty,
            complete = Empty,
        ),
        err(level = Level::INFO)
    )]
    async fn logged_between(
        &self,
        user_id: &MacroUserIdStr<'static>,
        days: DayRange,
    ) -> Result<LoggedEntries, TimeTrackingError> {
        let mut entries = self
            .repo
            .entries_between(user_id, days, MAX_RANGE_ENTRIES + 1)
            .await
            .map_err(repository)?;
        let complete = entries.len() <= usize::from(MAX_RANGE_ENTRIES);
        entries.truncate(usize::from(MAX_RANGE_ENTRIES));

        let visible = self
            .visible_tasks(user_id, entries.iter().map(|entry| &entry.task_id))
            .await?;
        entries.retain(|entry| visible.contains(&entry.task_id));

        let current = tracing::Span::current();
        current.record("entries", entries.len());
        current.record("complete", complete);
        Ok(LoggedEntries { entries, complete })
    }

    #[tracing::instrument(
        name = "time.read_session",
        skip_all,
        fields(session_id = %session_id),
        err(level = Level::INFO)
    )]
    async fn session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
    ) -> Result<PlannedSession, TimeTrackingError> {
        self.own_session(user_id, session_id).await
    }

    #[tracing::instrument(
        name = "time.move_session",
        skip_all,
        fields(session_id = %session_id, task_id = Empty, minutes = Empty, outcome = Empty),
        err(level = Level::INFO)
    )]
    async fn move_session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
    ) -> Result<PlannedSession, TimeTrackingError> {
        self.require_enabled(user_id).await?;
        let session = self.own_session(user_id, session_id).await?;
        let current = tracing::Span::current();
        current.record("task_id", session.task_id.as_str());

        let span = SessionSpan::new(starts_at, ends_at, self.clock.now())?;
        current.record("minutes", i64::from(span.minutes()));
        match self
            .repo
            .move_session(session_id, user_id, span)
            .await
            .map_err(repository)?
        {
            MoveSessionOutcome::Moved(moved) => {
                current.record("outcome", "moved");
                self.sessions_changed(user_id, &moved.task_id);
                Ok(moved)
            }
            MoveSessionOutcome::SessionMissing => {
                current.record("outcome", "missing");
                Err(TimeTrackingError::NotFound(MISSING_SESSION))
            }
            MoveSessionOutcome::TaskUnavailable => {
                current.record("outcome", "task_unavailable");
                Err(TimeTrackingError::NotFound("task"))
            }
        }
    }

    #[tracing::instrument(
        name = "time.remove_session",
        skip_all,
        fields(session_id = %session_id, task_id = Empty, outcome = Empty),
        err(level = Level::INFO)
    )]
    async fn remove_session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
    ) -> Result<(), TimeTrackingError> {
        self.require_enabled(user_id).await?;
        let session = self.own_session(user_id, session_id).await?;
        let current = tracing::Span::current();
        current.record("task_id", session.task_id.as_str());

        match self
            .repo
            .remove_session(session_id, user_id)
            .await
            .map_err(repository)?
        {
            RemoveSessionOutcome::Removed => {
                current.record("outcome", "removed");
                self.sessions_changed(user_id, &session.task_id);
                Ok(())
            }
            RemoveSessionOutcome::SessionMissing => {
                current.record("outcome", "missing");
                Err(TimeTrackingError::NotFound(MISSING_SESSION))
            }
            RemoveSessionOutcome::TaskUnavailable => {
                current.record("outcome", "task_unavailable");
                Err(TimeTrackingError::NotFound("task"))
            }
        }
    }

    #[tracing::instrument(
        name = "time.log_session",
        skip_all,
        fields(session_id = %session_id, task_id = Empty, minutes = Empty, outcome = Empty),
        err(level = Level::INFO)
    )]
    async fn log_session(
        &self,
        user_id: &MacroUserIdStr<'static>,
        session_id: Uuid,
        log: LogPlannedSession,
    ) -> Result<LoggedTime, TimeTrackingError> {
        self.require_enabled(user_id).await?;
        let current = tracing::Span::current();

        // The entry takes the session's span as read; when the session moves
        // before the log commits, the repository refuses and the next attempt
        // logs the span it moved to.
        for _ in 0..WRITE_ATTEMPTS {
            let session = PlannedSessionRepository::session(&self.repo, session_id)
                .await
                .map_err(repository)?
                .filter(|session| may_change_session(session, user_id));
            let Some(session) = session else {
                return self.logged_session(user_id, session_id).await;
            };
            current.record("task_id", session.task_id.as_str());

            let access = self
                .access
                .generate_entity_access_receipt::<EditAccessLevel>(
                    user_id,
                    None,
                    &session.task_id,
                    EntityType::Document,
                )
                .await;
            granted(
                access,
                TimeTrackingError::Forbidden,
                TimeTrackingError::NotFound(MISSING_SESSION),
            )?;

            let row = session_entry(&session, &log, self.clock.now())?;
            current.record("minutes", i64::from(row.values.minutes));
            match self
                .repo
                .log_session(&session, &row)
                .await
                .map_err(repository)?
            {
                LogSessionOutcome::Logged(logged) => {
                    current.record("outcome", "logged");
                    self.publish_logged(&logged);
                    self.sessions_changed(user_id, &logged.entry.task_id);
                    return Ok(logged);
                }
                LogSessionOutcome::Changed => {}
                LogSessionOutcome::SessionMissing => {
                    return self.logged_session(user_id, session_id).await;
                }
                LogSessionOutcome::TaskUnavailable => {
                    current.record("outcome", "task_unavailable");
                    return Err(TimeTrackingError::NotFound("task"));
                }
                LogSessionOutcome::IdTaken => {
                    current.record("outcome", "id_taken");
                    return Err(TimeTrackingError::Conflict(
                        "that session id belongs to another entry",
                    ));
                }
            }
        }

        current.record("outcome", "contended");
        Err(TimeTrackingError::Conflict(
            "the session moved on another device while logging it; try again",
        ))
    }

    #[tracing::instrument(
        name = "time.release_sessions",
        skip(self),
        fields(people = Empty),
        err(level = Level::INFO)
    )]
    async fn release_task_sessions(
        &self,
        task_id: &str,
        closed_at: DateTime<Utc>,
    ) -> Result<usize, TimeTrackingError> {
        let people = self
            .repo
            .release_sessions(task_id, closed_at)
            .await
            .map_err(repository)?;
        tracing::Span::current().record("people", people.len());
        for person in &people {
            self.sessions_changed(person, task_id);
        }
        Ok(people.len())
    }
}
