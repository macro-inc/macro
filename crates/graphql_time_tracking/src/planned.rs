//! Planned sessions: the viewer's plans to work on tasks, listed over a span
//! for the calendar and per task for its Time panel, and the viewer's logged
//! time over days for the calendar's logged blocks.
//!
//! A session is private to the person who planned it, so every read here is
//! the viewer's own: there is no session edge on a task document.

use std::{collections::HashSet, marker::PhantomData};

use async_graphql::{Context, ID, InputObject, Object};
use chrono::{DateTime, Utc};
use futures::future::try_join_all;
use graphql_common::parse_id;
use graphql_soup::{GraphqlSoupDocument, SoupEntityEdges};
use macro_user_id::user_id::MacroUserIdStr;
use time_tracking::domain::{
    models::{DEFAULT_PAGE_LIMIT, MAX_PAGE_LIMIT, TimeEntry, parse_time_zone},
    planned::{
        DayRange, LogPlannedSession, NewPlannedSession, PlannedSession, PlannedSessionCursor,
        PlannedSessionPageRequest, SessionRange,
    },
};
use uuid::Uuid;

use crate::{
    GraphqlTimeEntry, TimeTrackingGraphqlContext, bad_input, graphql_error,
    inputs::{parse_date, parse_instant, parse_optional_instant},
    objects::load_task,
};

/// A span of instants, `[from, to)`, whose overlapping sessions to list.
#[derive(InputObject)]
pub struct PlannedSessionsInput {
    /// The span's first instant, RFC 3339.
    pub from: String,
    /// The instant after its last, RFC 3339; at most 62 days after `from`.
    pub to: String,
}

/// Days in the viewer's own calendar whose logged time to list.
#[derive(InputObject)]
pub struct LoggedTimeInput {
    /// The first day, `YYYY-MM-DD`.
    pub from: String,
    /// The last day, `YYYY-MM-DD`, included; at most 62 days in all.
    pub to: String,
}

/// Work to plan on a task.
#[derive(InputObject)]
pub struct PlanTimeInput {
    /// A UUIDv7 the client chose, so a replayed request plans once.
    pub id: ID,
    /// The task document the work is planned on.
    pub task_id: ID,
    /// When the work is to start, RFC 3339; kept to the minute.
    pub starts_at: String,
    /// When it is to end, RFC 3339, 1 minute to 24 hours after the start.
    pub ends_at: String,
}

/// A planned session's new span, as the block now stands.
#[derive(InputObject)]
pub struct UpdatePlannedSessionInput {
    /// The session to move or resize.
    pub id: ID,
    /// The new start, RFC 3339.
    pub starts_at: String,
    /// The new end, RFC 3339.
    pub ends_at: String,
}

/// One's own session to remove, and the task it was planned on.
#[derive(InputObject)]
pub struct DeletePlannedSessionInput {
    /// The session to remove.
    pub id: ID,
    /// Its task, returned by the reply even when the session is already gone.
    pub task_id: ID,
}

/// One's own started session to log.
#[derive(InputObject)]
pub struct LogPlannedSessionInput {
    /// The session to log; the entry keeps its id.
    pub id: ID,
    /// The IANA zone whose calendar day the entry takes, from the session's
    /// start; UTC when omitted.
    pub time_zone: Option<String>,
    /// What the time was spent on, up to 2000 characters.
    pub note: Option<String>,
}

impl PlanTimeInput {
    /// The task id and the session to plan.
    pub(crate) fn into_domain(self) -> async_graphql::Result<(String, NewPlannedSession)> {
        Ok((
            self.task_id.to_string(),
            NewPlannedSession {
                id: Some(parse_id(self.id, "id")?),
                starts_at: parse_instant(&self.starts_at, "startsAt")?,
                ends_at: parse_instant(&self.ends_at, "endsAt")?,
            },
        ))
    }
}

impl UpdatePlannedSessionInput {
    /// The session id and its new start and end.
    pub(crate) fn into_domain(self) -> async_graphql::Result<(Uuid, DateTime<Utc>, DateTime<Utc>)> {
        Ok((
            parse_id(self.id, "id")?,
            parse_instant(&self.starts_at, "startsAt")?,
            parse_instant(&self.ends_at, "endsAt")?,
        ))
    }
}

impl DeletePlannedSessionInput {
    /// The session id and the task id.
    pub(crate) fn into_domain(self) -> async_graphql::Result<(Uuid, String)> {
        Ok((parse_id(self.id, "id")?, self.task_id.to_string()))
    }
}

impl LogPlannedSessionInput {
    /// The session id and how to log it.
    pub(crate) fn into_domain(self) -> async_graphql::Result<(Uuid, LogPlannedSession)> {
        Ok((
            parse_id(self.id, "id")?,
            LogPlannedSession {
                time_zone: parse_time_zone(self.time_zone.as_deref())
                    .map_err(|error| bad_input(error.to_string()))?,
                note: self.note,
            },
        ))
    }
}

fn session_page_request(
    limit: Option<i32>,
    after: Option<&str>,
    from: Option<&str>,
) -> async_graphql::Result<PlannedSessionPageRequest> {
    let limit = graphql_common::parse_limit(
        limit,
        i32::from(DEFAULT_PAGE_LIMIT),
        i32::from(MAX_PAGE_LIMIT),
    )?;
    Ok(PlannedSessionPageRequest {
        limit: Some(u8::try_from(limit).map_err(|_| bad_input("limit is out of range"))?),
        after: after
            .map(|cursor| {
                serde_json::from_str::<PlannedSessionCursor>(cursor)
                    .map_err(|_| bad_input("after is not a cursor this field returned"))
            })
            .transpose()?,
        from: parse_optional_instant(from, "from")?,
    })
}

fn encode_session_cursor(cursor: PlannedSessionCursor) -> async_graphql::Result<String> {
    serde_json::to_string(&cursor).map_err(|error| {
        tracing::error!(error = ?error, "planned session cursor did not serialize");
        async_graphql::Error::new("internal server error")
    })
}

/// A person's plan to work on a task over a span. Only that person sees it;
/// it is never logged time.
pub struct GraphqlPlannedSession<E> {
    pub(crate) session: PlannedSession,
    _edges: PhantomData<fn() -> E>,
}

impl<E> GraphqlPlannedSession<E> {
    pub(crate) fn new(session: PlannedSession) -> Self {
        Self {
            session,
            _edges: PhantomData,
        }
    }
}

fn sessions<E>(sessions: Vec<PlannedSession>) -> Vec<GraphqlPlannedSession<E>> {
    sessions
        .into_iter()
        .map(GraphqlPlannedSession::new)
        .collect()
}

/// A person's plan to work on a task over a span.
#[Object(name = "GraphqlPlannedSession")]
impl<E: SoupEntityEdges> GraphqlPlannedSession<E> {
    /// The session's id; the entry it becomes when logged keeps it.
    async fn id(&self) -> ID {
        ID(self.session.id.to_string())
    }

    /// The task document the work is planned on.
    async fn task_id(&self) -> ID {
        ID(self.session.task_id.clone())
    }

    /// When the work is to start, RFC 3339, to the minute.
    async fn starts_at(&self) -> String {
        self.session.starts_at.to_rfc3339()
    }

    /// When it is to end, RFC 3339, after `startsAt` and at most 24 hours later.
    async fn ends_at(&self) -> String {
        self.session.ends_at.to_rfc3339()
    }

    /// Length in whole minutes.
    async fn minutes(&self) -> u16 {
        self.session.minutes
    }

    /// When it was planned, RFC 3339.
    async fn created_at(&self) -> String {
        self.session.created_at.to_rfc3339()
    }

    /// When it last moved, RFC 3339.
    async fn updated_at(&self) -> String {
        self.session.updated_at.to_rfc3339()
    }

    /// The task, with its title, status, dates and every other field, read
    /// in one batch for all sessions of a reply; null when the viewer can no
    /// longer see it.
    async fn task(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlSoupDocument<E>>> {
        load_task(ctx, &self.session.task_id).await
    }
}

/// A page of the viewer's sessions on one task, earliest start first.
pub struct GraphqlPlannedSessionPage<E> {
    sessions: Vec<GraphqlPlannedSession<E>>,
    next_cursor: Option<String>,
}

/// A page of the viewer's sessions on one task, earliest start first.
#[Object(name = "GraphqlPlannedSessionPage")]
impl<E: SoupEntityEdges> GraphqlPlannedSessionPage<E> {
    /// Sessions of this page.
    async fn sessions(&self) -> &[GraphqlPlannedSession<E>] {
        &self.sessions
    }

    /// Pass as `after` for the next page; null on the last page.
    async fn next_cursor(&self) -> Option<&str> {
        self.next_cursor.as_deref()
    }
}

/// The viewer's sessions overlapping a span, earliest start first.
pub struct GraphqlPlannedSessionList<E> {
    sessions: Vec<GraphqlPlannedSession<E>>,
    complete: bool,
}

/// The viewer's sessions overlapping a span, earliest start first.
#[Object(name = "GraphqlPlannedSessionList")]
impl<E: SoupEntityEdges> GraphqlPlannedSessionList<E> {
    /// The sessions, on tasks the viewer can see and out of the Trash.
    async fn sessions(&self) -> &[GraphqlPlannedSession<E>] {
        &self.sessions
    }

    /// False when more than 500 overlapped the span; ask for a shorter one.
    async fn complete(&self) -> bool {
        self.complete
    }
}

/// The viewer's own time entries over a run of days, oldest day first, and
/// their tasks.
pub struct GraphqlLoggedTime<E> {
    entries: Vec<TimeEntry>,
    viewer: MacroUserIdStr<'static>,
    complete: bool,
    _edges: PhantomData<fn() -> E>,
}

/// The viewer's own time entries over a run of days, and their tasks.
#[Object(name = "GraphqlLoggedTime")]
impl<E: SoupEntityEdges> GraphqlLoggedTime<E> {
    /// The entries, on tasks the viewer can see and out of the Trash.
    async fn entries(&self) -> Vec<GraphqlTimeEntry> {
        self.entries
            .iter()
            .cloned()
            .map(|entry| GraphqlTimeEntry::new(entry, &self.viewer))
            .collect()
    }

    /// The entries' tasks, each once, read in one batch; match an entry to
    /// its task by `taskId`.
    async fn tasks(&self, ctx: &Context<'_>) -> async_graphql::Result<Vec<GraphqlSoupDocument<E>>> {
        let mut seen = HashSet::new();
        let task_ids: Vec<&str> = self
            .entries
            .iter()
            .map(|entry| entry.task_id.as_str())
            .filter(|task_id| seen.insert(*task_id))
            .collect();
        let tasks = try_join_all(
            task_ids
                .into_iter()
                .map(|task_id| load_task::<E>(ctx, task_id)),
        )
        .await?;
        Ok(tasks.into_iter().flatten().collect())
    }

    /// False when more than 1,000 entries fell in the days.
    async fn complete(&self) -> bool {
        self.complete
    }
}

/// The viewer's sessions overlapping a span, for the calendar.
#[tracing::instrument(skip_all, err(Debug))]
pub async fn resolve_planned_sessions<E: SoupEntityEdges>(
    ctx: &Context<'_>,
    user_id: &MacroUserIdStr<'static>,
    input: PlannedSessionsInput,
) -> async_graphql::Result<GraphqlPlannedSessionList<E>> {
    let range = SessionRange::new(
        parse_instant(&input.from, "from")?,
        parse_instant(&input.to, "to")?,
    )
    .map_err(|error| bad_input(error.to_string()))?;
    let listed = ctx
        .data::<TimeTrackingGraphqlContext>()?
        .0
        .sessions_between(user_id.clone(), range)
        .await
        .map_err(graphql_error)?;
    Ok(GraphqlPlannedSessionList {
        sessions: sessions(listed.sessions),
        complete: listed.complete,
    })
}

/// A page of the viewer's sessions on a task they can see, for its Time panel.
#[tracing::instrument(skip_all, err(Debug))]
pub async fn resolve_task_planned_sessions<E: SoupEntityEdges>(
    ctx: &Context<'_>,
    user_id: &MacroUserIdStr<'static>,
    task_id: ID,
    limit: Option<i32>,
    after: Option<String>,
    from: Option<String>,
) -> async_graphql::Result<GraphqlPlannedSessionPage<E>> {
    let page = session_page_request(limit, after.as_deref(), from.as_deref())?;
    let listed = ctx
        .data::<TimeTrackingGraphqlContext>()?
        .0
        .task_sessions(user_id.clone(), task_id.to_string(), page)
        .await
        .map_err(graphql_error)?;
    Ok(GraphqlPlannedSessionPage {
        sessions: sessions(listed.sessions),
        next_cursor: listed.next_cursor.map(encode_session_cursor).transpose()?,
    })
}

/// The viewer's own time entries over a run of days, for the calendar.
#[tracing::instrument(skip_all, err(Debug))]
pub async fn resolve_logged_time<E: SoupEntityEdges>(
    ctx: &Context<'_>,
    user_id: &MacroUserIdStr<'static>,
    input: LoggedTimeInput,
) -> async_graphql::Result<GraphqlLoggedTime<E>> {
    let days = DayRange::new(
        parse_date(&input.from, "from")?,
        parse_date(&input.to, "to")?,
    )
    .map_err(|error| bad_input(error.to_string()))?;
    let listed = ctx
        .data::<TimeTrackingGraphqlContext>()?
        .0
        .logged_between(user_id.clone(), days)
        .await
        .map_err(graphql_error)?;
    Ok(GraphqlLoggedTime {
        entries: listed.entries,
        viewer: user_id.clone(),
        complete: listed.complete,
        _edges: PhantomData,
    })
}

/// A planned session and its task.
pub struct PlanTimePayload<E> {
    pub(crate) session: GraphqlPlannedSession<E>,
}

/// The reply to `planTime`.
#[Object(name = "PlanTimePayload")]
impl<E: SoupEntityEdges> PlanTimePayload<E> {
    /// The session as stored; a replay returns the session the first request stored.
    async fn session(&self) -> &GraphqlPlannedSession<E> {
        &self.session
    }

    /// The session's task; null when the viewer can no longer see it.
    async fn task(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlSoupDocument<E>>> {
        load_task(ctx, &self.session.session.task_id).await
    }
}

/// A moved session and its task.
pub struct UpdatePlannedSessionPayload<E> {
    pub(crate) session: GraphqlPlannedSession<E>,
}

/// The reply to `updatePlannedSession`.
#[Object(name = "UpdatePlannedSessionPayload")]
impl<E: SoupEntityEdges> UpdatePlannedSessionPayload<E> {
    /// The session as stored.
    async fn session(&self) -> &GraphqlPlannedSession<E> {
        &self.session
    }

    /// The session's task; null when the viewer can no longer see it.
    async fn task(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlSoupDocument<E>>> {
        load_task(ctx, &self.session.session.task_id).await
    }
}

/// A removed session and its task.
pub struct DeletePlannedSessionPayload<E> {
    pub(crate) deleted_session_id: ID,
    pub(crate) task_id: String,
    pub(crate) _edges: PhantomData<fn() -> E>,
}

/// The reply to `deletePlannedSession`.
#[Object(name = "DeletePlannedSessionPayload")]
impl<E: SoupEntityEdges> DeletePlannedSessionPayload<E> {
    /// The session that no longer exists.
    async fn deleted_session_id(&self) -> &ID {
        &self.deleted_session_id
    }

    /// The task it was planned on; null when the viewer can no longer see it.
    async fn task(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlSoupDocument<E>>> {
        load_task(ctx, &self.task_id).await
    }
}

/// A logged session's entry and its task.
pub struct LogPlannedSessionPayload<E> {
    pub(crate) entry: GraphqlTimeEntry,
    pub(crate) replaced_session_id: ID,
    pub(crate) task_id: String,
    pub(crate) _edges: PhantomData<fn() -> E>,
}

/// The reply to `logPlannedSession`.
#[Object(name = "LogPlannedSessionPayload")]
impl<E: SoupEntityEdges> LogPlannedSessionPayload<E> {
    /// The entry, which keeps the session's id; logging again returns it.
    async fn entry(&self) -> &GraphqlTimeEntry {
        &self.entry
    }

    /// The session the entry replaced, which no longer exists.
    async fn replaced_session_id(&self) -> &ID {
        &self.replaced_session_id
    }

    /// The task with its new Time logged; null when the viewer can no longer see it.
    async fn task(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlSoupDocument<E>>> {
        load_task(ctx, &self.task_id).await
    }
}
