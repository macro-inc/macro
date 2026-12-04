//! Hand-written doubles of the domain's ports, shared by the service and
//! router tests.

use std::{
    collections::{HashMap, HashSet},
    convert::Infallible,
    sync::{Arc, Mutex},
};

use chrono::{DateTime, TimeZone, Utc};
use entity_access::domain::{
    models::{
        AccessError, AccessLevel, BotAccessScope, BotId, CallChannelInfo, Entity,
        EntityAccessReceipt, EntityPermission, EntityType, RequiredPermission, TeamRole,
        UserTeamInfo, ViewAccessLevel,
    },
    ports::EntityAccessService,
};
use macro_user_id::{
    cowlike::CowLike, lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr,
};
use uuid::Uuid;

use crate::domain::{
    events::{TimeEntryEventPublisher, TimeEntryMacroEvent, TimeEntryTopicEvent},
    models::{EntryValues, LoggedTime, NewEntryRow, RunningTimer, TimeEntry, TimeEntryCursor},
    planned::{
        DayRange, NewSessionRow, PlannedSession, PlannedSessionCursor, ReplacedSession,
        SessionRange, SessionSpan,
    },
    ports::{
        Clock, DeleteEntryOutcome, InsertEntryOutcome, InsertSessionOutcome, LogSessionOutcome,
        MoveSessionOutcome, PlannedSessionRepository, PreviousTimer, RemoveSessionOutcome,
        StartTimerOutcome, StopTimerOutcome, TimeTrackingChange, TimeTrackingRepository,
        TimeTrackingRollout, TimeTrackingUpdates, UpdateEntryOutcome,
    },
};

pub(crate) const AUTHOR: &str = "macro|author@example.com";
pub(crate) const EDITOR: &str = "macro|editor@example.com";
pub(crate) const VIEWER: &str = "macro|viewer@example.com";
pub(crate) const OUTSIDER: &str = "macro|outsider@example.com";
pub(crate) const TASK: &str = "00000000-0000-0000-0000-0000000000a1";
pub(crate) const OTHER_TASK: &str = "00000000-0000-0000-0000-0000000000a2";

pub(crate) fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

pub(crate) fn noon() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, 12, 0, 0)
        .single()
        .unwrap()
}

#[derive(Default)]
struct RepoState {
    entries: HashMap<Uuid, TimeEntry>,
    sessions: HashMap<Uuid, PlannedSession>,
    timers: HashMap<String, RunningTimer>,
    live_tasks: HashSet<String>,
    closed_tasks: HashMap<String, DateTime<Utc>>,
    timer_changes_before_start: u8,
    edit_before_next_update: Option<u16>,
    stop_elsewhere_before_next_discard: Option<NewEntryRow>,
    move_before_next_logs: u8,
}

/// An in-memory repository that keeps each task's total as the sum of its entries.
#[derive(Clone, Default)]
pub(crate) struct FakeRepo(Arc<Mutex<RepoState>>);

impl FakeRepo {
    pub(crate) fn with_live_tasks(tasks: &[&str]) -> Self {
        let repo = Self::default();
        repo.0
            .lock()
            .unwrap()
            .live_tasks
            .extend(tasks.iter().map(|task| task.to_string()));
        repo
    }

    pub(crate) fn trash(&self, task_id: &str) {
        self.0.lock().unwrap().live_tasks.remove(task_id);
    }

    /// The task's Status became Completed or Canceled at `at`.
    pub(crate) fn close(&self, task_id: &str, at: DateTime<Utc>) {
        self.0
            .lock()
            .unwrap()
            .closed_tasks
            .insert(task_id.to_string(), at);
    }

    pub(crate) fn put_timer(&self, user_id: &str, timer: RunningTimer) {
        self.0
            .lock()
            .unwrap()
            .timers
            .insert(user_id.to_string(), timer);
    }

    /// Another device sets the entry's minutes just before the next update.
    pub(crate) fn edit_elsewhere_before_next_update(&self, minutes: u16) {
        self.0.lock().unwrap().edit_before_next_update = Some(minutes);
    }

    /// The next `count` starts find the person's timer changed.
    pub(crate) fn change_timer_before_next_starts(&self, count: u8) {
        self.0.lock().unwrap().timer_changes_before_start = count;
    }

    /// Another device stops the timer and saves `row` as its entry just
    /// before the next discard reaches the store.
    pub(crate) fn stop_elsewhere_before_next_discard(&self, row: NewEntryRow) {
        self.0.lock().unwrap().stop_elsewhere_before_next_discard = Some(row);
    }

    /// Another device moves the session a minute later just before each of
    /// the next `count` logs reaches the store.
    pub(crate) fn move_elsewhere_before_next_logs(&self, count: u8) {
        self.0.lock().unwrap().move_before_next_logs = count;
    }

    pub(crate) fn stored_session(&self, id: Uuid) -> Option<PlannedSession> {
        self.0.lock().unwrap().sessions.get(&id).cloned()
    }

    pub(crate) fn stored_entry(&self, id: Uuid) -> Option<TimeEntry> {
        self.0.lock().unwrap().entries.get(&id).cloned()
    }

    pub(crate) fn put_entry(&self, row: &NewEntryRow) {
        store(&mut self.0.lock().unwrap(), row);
    }

    pub(crate) fn stored_timer(&self, user_id: &str) -> Option<RunningTimer> {
        self.0.lock().unwrap().timers.get(user_id).cloned()
    }

    pub(crate) fn entry_count(&self) -> usize {
        self.0.lock().unwrap().entries.len()
    }

    pub(crate) fn total(&self, task_id: &str) -> u32 {
        total_of(&self.0.lock().unwrap(), task_id)
    }
}

fn total_of(state: &RepoState, task_id: &str) -> u32 {
    state
        .entries
        .values()
        .filter(|entry| entry.task_id == task_id)
        .map(|entry| u32::from(entry.minutes))
        .sum()
}

fn entry_from(row: &NewEntryRow) -> TimeEntry {
    TimeEntry {
        id: row.id,
        task_id: row.task_id.clone(),
        user_id: row.user_id.clone(),
        date: row.values.date,
        minutes: row.values.minutes,
        note: row.values.note.clone(),
        started_at: row.values.span.map(|span| span.started_at),
        ended_at: row.values.span.map(|span| span.ended_at),
        source: row.source,
        created_at: noon(),
        updated_at: noon(),
    }
}

fn store(state: &mut RepoState, row: &NewEntryRow) -> LoggedTime {
    let entry = entry_from(row);
    state.entries.insert(entry.id, entry.clone());
    LoggedTime {
        total_minutes: total_of(state, &row.task_id),
        entry,
    }
}

impl TimeTrackingRepository for FakeRepo {
    type Err = Infallible;

    async fn entries(
        &self,
        task_id: &str,
        limit: u16,
        after: Option<TimeEntryCursor>,
    ) -> Result<Vec<TimeEntry>, Infallible> {
        let state = self.0.lock().unwrap();
        let mut entries: Vec<TimeEntry> = state
            .entries
            .values()
            .filter(|entry| entry.task_id == task_id)
            .filter(|entry| {
                after.is_none_or(|cursor| (entry.date, entry.id) < (cursor.date, cursor.id))
            })
            .cloned()
            .collect();
        entries.sort_by(|a, b| (b.date, b.id).cmp(&(a.date, a.id)));
        entries.truncate(usize::from(limit));
        Ok(entries)
    }

    async fn task_total(&self, task_id: &str) -> Result<u32, Infallible> {
        Ok(self.total(task_id))
    }

    async fn entry(&self, id: Uuid) -> Result<Option<TimeEntry>, Infallible> {
        Ok(self.0.lock().unwrap().entries.get(&id).cloned())
    }

    async fn insert_entry(&self, row: &NewEntryRow) -> Result<InsertEntryOutcome, Infallible> {
        let mut state = self.0.lock().unwrap();
        if !state.live_tasks.contains(&row.task_id) {
            return Ok(InsertEntryOutcome::TaskUnavailable);
        }
        if let Some(existing) = state.entries.get(&row.id) {
            return Ok(InsertEntryOutcome::Existing(existing.clone()));
        }
        Ok(InsertEntryOutcome::Inserted(store(&mut state, row)))
    }

    async fn update_entry(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        values: &EntryValues,
        read_updated_at: DateTime<Utc>,
    ) -> Result<UpdateEntryOutcome, Infallible> {
        let mut state = self.0.lock().unwrap();
        if let Some(minutes) = state.edit_before_next_update.take()
            && let Some(entry) = state.entries.get_mut(&id)
        {
            entry.minutes = minutes;
            entry.updated_at += chrono::TimeDelta::seconds(1);
        }
        let Some(entry) = state
            .entries
            .get(&id)
            .filter(|entry| entry.user_id.as_ref() == user_id.as_ref())
            .cloned()
        else {
            return Ok(UpdateEntryOutcome::EntryMissing);
        };
        if !state.live_tasks.contains(&entry.task_id) {
            return Ok(UpdateEntryOutcome::TaskUnavailable);
        }
        if entry.updated_at != read_updated_at {
            return Ok(UpdateEntryOutcome::Changed);
        }
        let updated = TimeEntry {
            date: values.date,
            minutes: values.minutes,
            note: values.note.clone(),
            started_at: values.span.map(|span| span.started_at),
            ended_at: values.span.map(|span| span.ended_at),
            updated_at: entry.updated_at + chrono::TimeDelta::seconds(1),
            ..entry
        };
        state.entries.insert(id, updated.clone());
        Ok(UpdateEntryOutcome::Written(LoggedTime {
            total_minutes: total_of(&state, &updated.task_id),
            entry: updated,
        }))
    }

    async fn delete_entry(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<DeleteEntryOutcome, Infallible> {
        let mut state = self.0.lock().unwrap();
        let Some(task_id) = state
            .entries
            .get(&id)
            .filter(|entry| entry.user_id.as_ref() == user_id.as_ref())
            .map(|entry| entry.task_id.clone())
        else {
            return Ok(DeleteEntryOutcome::EntryMissing);
        };
        if !state.live_tasks.contains(&task_id) {
            return Ok(DeleteEntryOutcome::TaskUnavailable);
        }
        state.entries.remove(&id);
        Ok(DeleteEntryOutcome::Deleted(total_of(&state, &task_id)))
    }

    async fn timer(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<RunningTimer>, Infallible> {
        Ok(self.stored_timer(user_id.as_ref()))
    }

    async fn start_timer(
        &self,
        user_id: &MacroUserIdStr<'_>,
        timer: &RunningTimer,
        previous: Option<PreviousTimer<'_>>,
        restore: Option<SessionSpan>,
    ) -> Result<StartTimerOutcome, Infallible> {
        let mut state = self.0.lock().unwrap();
        if state.timer_changes_before_start > 0 {
            state.timer_changes_before_start -= 1;
            return Ok(StartTimerOutcome::TimerChanged);
        }
        if !state.live_tasks.contains(&timer.task_id) {
            return Ok(StartTimerOutcome::TaskUnavailable);
        }
        if state.entries.contains_key(&timer.id) {
            return Ok(StartTimerOutcome::IdTaken);
        }
        let current = state.timers.get(user_id.as_ref()).map(|timer| timer.id);
        if current != previous.map(|previous| previous.timer_id()) {
            return Ok(StartTimerOutcome::TimerChanged);
        }
        let previous_session = state
            .timers
            .get(user_id.as_ref())
            .and_then(|timer| timer.planned_session_id);
        let (stopped, replaced_session) = match previous {
            Some(PreviousTimer::Stop(row)) => (
                Some(store(&mut state, row)),
                replace_session(&mut state, previous_session),
            ),
            Some(PreviousTimer::Drop(_)) | None => (None, None),
        };
        if let (Some(session_id), Some(span)) = (timer.planned_session_id, restore)
            && !state.sessions.contains_key(&session_id)
        {
            if state.entries.contains_key(&session_id) {
                return Ok(StartTimerOutcome::SessionUnavailable);
            }
            let restored = PlannedSession {
                id: session_id,
                task_id: timer.task_id.clone(),
                user_id: user_id.clone().into_owned(),
                starts_at: span.starts_at(),
                ends_at: span.ends_at(),
                minutes: span.minutes(),
                created_at: timer.started_at,
                updated_at: timer.started_at,
            };
            state.sessions.insert(session_id, restored);
        }
        if let Some(session_id) = timer.planned_session_id {
            let usable = state.sessions.get(&session_id).is_some_and(|session| {
                session.user_id.as_ref() == user_id.as_ref() && session.task_id == timer.task_id
            });
            if !usable {
                return Ok(StartTimerOutcome::SessionUnavailable);
            }
        }
        state
            .timers
            .insert(user_id.as_ref().to_string(), timer.clone());
        Ok(StartTimerOutcome::Started {
            stopped,
            replaced_session,
        })
    }

    async fn stop_timer(&self, row: &NewEntryRow) -> Result<StopTimerOutcome, Infallible> {
        let mut state = self.0.lock().unwrap();
        let running = state
            .timers
            .get(row.user_id.as_ref())
            .is_some_and(|timer| timer.id == row.id);
        if !running {
            return Ok(StopTimerOutcome::TimerGone);
        }
        let session_id = state
            .timers
            .remove(row.user_id.as_ref())
            .and_then(|timer| timer.planned_session_id);
        let logged = store(&mut state, row);
        Ok(StopTimerOutcome::Stopped {
            logged,
            replaced_session_id: replace_session(&mut state, session_id)
                .map(|replaced| replaced.id),
        })
    }

    async fn discard_timer(
        &self,
        user_id: &MacroUserIdStr<'_>,
        timer_id: Uuid,
    ) -> Result<bool, Infallible> {
        let mut state = self.0.lock().unwrap();
        if let Some(row) = state.stop_elsewhere_before_next_discard.take() {
            state.timers.remove(row.user_id.as_ref());
            store(&mut state, &row);
        }
        let running = state
            .timers
            .get(user_id.as_ref())
            .is_some_and(|timer| timer.id == timer_id);
        if running {
            state.timers.remove(user_id.as_ref());
        }
        Ok(running)
    }
}

fn session_from(row: &NewSessionRow) -> PlannedSession {
    PlannedSession {
        id: row.id,
        task_id: row.task_id.clone(),
        user_id: row.user_id.clone(),
        starts_at: row.span.starts_at(),
        ends_at: row.span.ends_at(),
        minutes: row.span.minutes(),
        created_at: noon(),
        updated_at: noon(),
    }
}

/// The session a stopped timer's entry replaces, removed.
fn replace_session(state: &mut RepoState, session_id: Option<Uuid>) -> Option<ReplacedSession> {
    let removed = delete_session(state, session_id?)?;
    Some(ReplacedSession {
        id: removed.id,
        starts_at: removed.starts_at,
        ends_at: removed.ends_at,
    })
}

/// Remove a session, unlinking timers started from it as the foreign key does.
fn delete_session(state: &mut RepoState, session_id: Uuid) -> Option<PlannedSession> {
    for timer in state.timers.values_mut() {
        if timer.planned_session_id == Some(session_id) {
            timer.planned_session_id = None;
        }
    }
    state.sessions.remove(&session_id)
}

fn sorted_sessions(mut sessions: Vec<PlannedSession>, limit: u16) -> Vec<PlannedSession> {
    sessions.sort_by_key(|session| (session.starts_at, session.id));
    sessions.truncate(usize::from(limit));
    sessions
}

impl PlannedSessionRepository for FakeRepo {
    type Err = Infallible;

    async fn session(&self, id: Uuid) -> Result<Option<PlannedSession>, Infallible> {
        Ok(self.stored_session(id))
    }

    async fn task_sessions(
        &self,
        task_id: &str,
        user_id: &MacroUserIdStr<'_>,
        limit: u16,
        after: Option<PlannedSessionCursor>,
        from: Option<DateTime<Utc>>,
    ) -> Result<Vec<PlannedSession>, Infallible> {
        let state = self.0.lock().unwrap();
        let sessions = state
            .sessions
            .values()
            .filter(|session| {
                session.task_id == task_id && session.user_id.as_ref() == user_id.as_ref()
            })
            .filter(|session| {
                after.is_none_or(|cursor| {
                    (session.starts_at, session.id) > (cursor.starts_at, cursor.id)
                })
            })
            .filter(|session| from.is_none_or(|from| session.ends_at > from))
            .cloned()
            .collect();
        Ok(sorted_sessions(sessions, limit))
    }

    async fn sessions_between(
        &self,
        user_id: &MacroUserIdStr<'_>,
        range: SessionRange,
        limit: u16,
    ) -> Result<Vec<PlannedSession>, Infallible> {
        let state = self.0.lock().unwrap();
        let sessions = state
            .sessions
            .values()
            .filter(|session| {
                session.user_id.as_ref() == user_id.as_ref()
                    && state.live_tasks.contains(&session.task_id)
                    && session.starts_at < range.to()
                    && session.ends_at > range.from()
            })
            .cloned()
            .collect();
        Ok(sorted_sessions(sessions, limit))
    }

    async fn entries_between(
        &self,
        user_id: &MacroUserIdStr<'_>,
        days: DayRange,
        limit: u16,
    ) -> Result<Vec<TimeEntry>, Infallible> {
        let state = self.0.lock().unwrap();
        let mut entries: Vec<TimeEntry> = state
            .entries
            .values()
            .filter(|entry| {
                entry.user_id.as_ref() == user_id.as_ref()
                    && state.live_tasks.contains(&entry.task_id)
                    && (days.from()..=days.to()).contains(&entry.date)
            })
            .cloned()
            .collect();
        entries.sort_by_key(|entry| (entry.date, entry.id));
        entries.truncate(usize::from(limit));
        Ok(entries)
    }

    async fn insert_session(
        &self,
        row: &NewSessionRow,
    ) -> Result<InsertSessionOutcome, Infallible> {
        let mut state = self.0.lock().unwrap();
        if !state.live_tasks.contains(&row.task_id) {
            return Ok(InsertSessionOutcome::TaskUnavailable);
        }
        if let Some(existing) = state.sessions.get(&row.id) {
            return Ok(InsertSessionOutcome::Existing(existing.clone()));
        }
        if state.entries.contains_key(&row.id) {
            return Ok(InsertSessionOutcome::Logged);
        }
        let session = session_from(row);
        state.sessions.insert(session.id, session.clone());
        Ok(InsertSessionOutcome::Inserted(session))
    }

    async fn move_session(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        span: SessionSpan,
    ) -> Result<MoveSessionOutcome, Infallible> {
        let mut state = self.0.lock().unwrap();
        let Some(session) = state
            .sessions
            .get(&id)
            .filter(|session| session.user_id.as_ref() == user_id.as_ref())
            .cloned()
        else {
            return Ok(MoveSessionOutcome::SessionMissing);
        };
        if !state.live_tasks.contains(&session.task_id) {
            return Ok(MoveSessionOutcome::TaskUnavailable);
        }
        let moved = PlannedSession {
            starts_at: span.starts_at(),
            ends_at: span.ends_at(),
            minutes: span.minutes(),
            updated_at: session.updated_at + chrono::TimeDelta::seconds(1),
            ..session
        };
        state.sessions.insert(id, moved.clone());
        Ok(MoveSessionOutcome::Moved(moved))
    }

    async fn remove_session(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<RemoveSessionOutcome, Infallible> {
        let mut state = self.0.lock().unwrap();
        let Some(task_id) = state
            .sessions
            .get(&id)
            .filter(|session| session.user_id.as_ref() == user_id.as_ref())
            .map(|session| session.task_id.clone())
        else {
            return Ok(RemoveSessionOutcome::SessionMissing);
        };
        if !state.live_tasks.contains(&task_id) {
            return Ok(RemoveSessionOutcome::TaskUnavailable);
        }
        delete_session(&mut state, id);
        Ok(RemoveSessionOutcome::Removed)
    }

    async fn log_session(
        &self,
        session: &PlannedSession,
        row: &NewEntryRow,
    ) -> Result<LogSessionOutcome, Infallible> {
        let mut state = self.0.lock().unwrap();
        if state.move_before_next_logs > 0 {
            state.move_before_next_logs -= 1;
            if let Some(stored) = state.sessions.get_mut(&session.id) {
                stored.starts_at += chrono::TimeDelta::minutes(1);
                stored.ends_at += chrono::TimeDelta::minutes(1);
                stored.updated_at += chrono::TimeDelta::seconds(1);
            }
        }
        if !state.live_tasks.contains(&session.task_id) {
            return Ok(LogSessionOutcome::TaskUnavailable);
        }
        let Some(stored) = state
            .sessions
            .get(&session.id)
            .filter(|stored| stored.user_id == session.user_id)
        else {
            return Ok(LogSessionOutcome::SessionMissing);
        };
        if stored.updated_at != session.updated_at {
            return Ok(LogSessionOutcome::Changed);
        }
        if state.entries.contains_key(&row.id) {
            return Ok(LogSessionOutcome::IdTaken);
        }
        delete_session(&mut state, session.id);
        Ok(LogSessionOutcome::Logged(store(&mut state, row)))
    }

    async fn release_sessions(
        &self,
        task_id: &str,
        after: DateTime<Utc>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Infallible> {
        let mut state = self.0.lock().unwrap();
        let Some(&closed_since) = state.closed_tasks.get(task_id) else {
            return Ok(Vec::new());
        };
        let after = after.max(closed_since);
        let released: Vec<Uuid> = state
            .sessions
            .values()
            .filter(|session| session.task_id == task_id && session.starts_at > after)
            .map(|session| session.id)
            .collect();
        let mut people: Vec<MacroUserIdStr<'static>> = Vec::new();
        for id in released {
            if let Some(session) = delete_session(&mut state, id)
                && !people.contains(&session.user_id)
            {
                people.push(session.user_id);
            }
        }
        Ok(people)
    }
}

/// Access levels per (user, task); anything else is not found. Records the
/// documents of each bulk view check.
#[derive(Clone, Default)]
pub(crate) struct FakeAccess {
    grants: Arc<Mutex<HashMap<(String, String), AccessLevel>>>,
    bulk_checks: Arc<Mutex<Vec<Vec<String>>>>,
}

impl FakeAccess {
    pub(crate) fn grant(self, user_id: &str, task_id: &str, level: AccessLevel) -> Self {
        self.grants
            .lock()
            .unwrap()
            .insert((user_id.to_string(), task_id.to_string()), level);
        self
    }

    /// Author and editor edit both tasks, the viewer views them, the outsider has nothing.
    pub(crate) fn team() -> Self {
        let mut access = Self::default();
        for task in [TASK, OTHER_TASK] {
            access = access
                .grant(AUTHOR, task, AccessLevel::Edit)
                .grant(EDITOR, task, AccessLevel::Edit)
                .grant(VIEWER, task, AccessLevel::View);
        }
        access
    }

    /// The documents of each bulk view check, in call order.
    pub(crate) fn bulk_checks(&self) -> Vec<Vec<String>> {
        self.bulk_checks.lock().unwrap().clone()
    }
}

impl EntityAccessService for FakeAccess {
    async fn generate_document_view_access_receipts(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        document_ids: &[String],
    ) -> Result<HashMap<String, EntityAccessReceipt<ViewAccessLevel>>, AccessError> {
        self.bulk_checks.lock().unwrap().push(document_ids.to_vec());
        let mut receipts = HashMap::new();
        for document_id in document_ids {
            if let Ok(receipt) = self
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    user_id,
                    None,
                    document_id,
                    EntityType::Document,
                )
                .await
            {
                receipts.insert(document_id.clone(), receipt);
            }
        }
        Ok(receipts)
    }

    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let level = self
            .grants
            .lock()
            .unwrap()
            .get(&(user_id.as_ref().to_string(), entity_id.to_string()))
            .copied()
            .ok_or(AccessError::NotFound("document"))?;
        EntityAccessReceipt::try_new_authenticated_user(
            user(user_id.as_ref()),
            Entity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            EntityPermission::AccessLevel {
                access_level: level,
            },
        )
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unimplemented!("time tracking mints no bot receipts")
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        unimplemented!("time tracking mints receipts")
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unimplemented!("time tracking mints receipts")
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unimplemented!("time tracking mints receipts")
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        unimplemented!("time tracking mints receipts")
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        unimplemented!("time tracking reads no CRM records")
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        unimplemented!("time tracking lists no audiences")
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        unimplemented!("time tracking reads no calls")
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        unimplemented!("time tracking reads no calls")
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        unimplemented!("time tracking reads no teams")
    }
}

/// A fixed rollout answer.
pub(crate) struct FixedRollout(pub(crate) bool);

#[async_trait::async_trait]
impl TimeTrackingRollout for FixedRollout {
    async fn enabled_for(&self, _user_id: &MacroUserIdStr<'_>) -> bool {
        self.0
    }
}

/// Every published event, in order.
#[derive(Clone, Default)]
pub(crate) struct RecordingPublisher(Arc<Mutex<Vec<(String, TimeEntryTopicEvent)>>>);

impl RecordingPublisher {
    pub(crate) fn published(&self) -> Vec<(String, TimeEntryTopicEvent)> {
        self.0.lock().unwrap().clone()
    }
}

impl TimeEntryEventPublisher for RecordingPublisher {
    fn publish(&self, event: TimeEntryMacroEvent) {
        use macro_event_broker::MacroEvent;
        self.0
            .lock()
            .unwrap()
            .push((event.key().to_string(), event.event().event.clone()));
    }
}

/// Every session update sent, in order, with the person it went to.
#[derive(Clone, Default)]
pub(crate) struct RecordingUpdates(Arc<Mutex<Vec<(String, TimeTrackingChange)>>>);

impl RecordingUpdates {
    pub(crate) fn sent(&self) -> Vec<(String, TimeTrackingChange)> {
        self.0.lock().unwrap().clone()
    }
}

impl TimeTrackingUpdates for RecordingUpdates {
    fn changed(&self, user_id: &MacroUserIdStr<'static>, change: TimeTrackingChange) {
        self.0
            .lock()
            .unwrap()
            .push((user_id.as_ref().to_string(), change));
    }
}

/// A clock the test moves.
#[derive(Clone)]
pub(crate) struct TestClock(Arc<Mutex<DateTime<Utc>>>);

impl TestClock {
    pub(crate) fn at(now: DateTime<Utc>) -> Self {
        Self(Arc::new(Mutex::new(now)))
    }

    pub(crate) fn advance(&self, by: chrono::TimeDelta) {
        let mut now = self.0.lock().unwrap();
        *now += by;
    }
}

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

/// A bearer token is the user id it stands for.
#[cfg(feature = "inbound")]
#[derive(Clone)]
pub(crate) struct BearerIsUser;

#[cfg(feature = "inbound")]
impl macro_authorization::MacroAuthorizationService for BearerIsUser {
    async fn authorize(
        &self,
        jwt: &str,
    ) -> Result<
        model_user::UserContext,
        rootcause::Report<macro_authorization::MacroAuthorizationError>,
    > {
        if !jwt.starts_with("macro|") {
            return Err(rootcause::Report::new(
                macro_authorization::MacroAuthorizationError::InvalidCredentials,
            ));
        }
        Ok(model_user::UserContext {
            user_id: jwt.to_string(),
            fusion_user_id: "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_string(),
            permissions: None,
            organization_id: None,
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization::ValidatedCredential,
        rootcause::Report<macro_authorization::MacroAuthorizationError>,
    > {
        self.authorize(jwt)
            .await
            .map(macro_authorization::ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: macro_authorization::InternalIdentityClaims,
    ) -> Result<
        Option<model_user::UserContext>,
        rootcause::Report<macro_authorization::MacroAuthorizationError>,
    > {
        Err(rootcause::Report::new(
            macro_authorization::MacroAuthorizationError::InvalidCredentials,
        ))
    }
}
