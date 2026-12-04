//! In-memory ports for the schedule's and the sweep's tests. The repository
//! keeps the same rules as `task_date_firings`: a write never replaces a row
//! set later, and a claim fences the sweep's writes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use uuid::Uuid;

use super::models::{
    ClaimedFiring, CurrentTask, ScheduledDate, TaskDate, TaskDateFiring, TaskDateKind,
};
use super::ports::{CurrentTasks, FiringHandler, FiringRepo, OwnerZones};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub date: TaskDate,
    pub set_at: DateTime<Utc>,
    pub wake_at: DateTime<Utc>,
    pub claim: Option<(Uuid, DateTime<Utc>)>,
}

type Key = (Uuid, TaskDateKind, u32);

#[derive(Clone, Default)]
pub struct MemoryRepo {
    pub rows: Arc<Mutex<HashMap<Key, Row>>>,
}

impl MemoryRepo {
    pub fn row(&self, task_id: Uuid, kind: TaskDateKind) -> Option<Row> {
        self.rows.lock().unwrap().get(&(task_id, kind, 0)).copied()
    }

    pub fn insert(&self, task_id: Uuid, kind: TaskDateKind, row: Row) {
        self.rows.lock().unwrap().insert((task_id, kind, 0), row);
    }
}

impl FiringRepo for MemoryRepo {
    async fn upsert(&self, date: &ScheduledDate) -> Result<bool, Report> {
        let mut rows = self.rows.lock().unwrap();
        let key = (date.task_id, date.kind, 0);
        if rows.get(&key).is_some_and(|row| row.set_at >= date.set_at) {
            return Ok(false);
        }
        rows.insert(
            key,
            Row {
                date: date.date,
                set_at: date.set_at,
                wake_at: date.date.wake_at(),
                claim: None,
            },
        );
        Ok(true)
    }

    async fn remove(
        &self,
        task_id: Uuid,
        kind: TaskDateKind,
        set_before: DateTime<Utc>,
    ) -> Result<(), Report> {
        self.rows
            .lock()
            .unwrap()
            .retain(|(task, date_kind, _), row| {
                *task != task_id || *date_kind != kind || row.set_at > set_before
            });
        Ok(())
    }

    async fn recheck(
        &self,
        task_id: Uuid,
        kind: Option<TaskDateKind>,
        now: DateTime<Utc>,
    ) -> Result<(), Report> {
        for ((task, date_kind, _), row) in self.rows.lock().unwrap().iter_mut() {
            if *task == task_id && kind.is_none_or(|kind| kind == *date_kind) {
                row.wake_at = row.wake_at.min(now);
            }
        }
        Ok(())
    }

    async fn claim_due(
        &self,
        now: DateTime<Utc>,
        limit: u16,
        lease_expired_before: DateTime<Utc>,
    ) -> Result<Vec<ClaimedFiring>, Report> {
        let claim = Uuid::now_v7();
        let mut rows = self.rows.lock().unwrap();
        let mut due: Vec<_> = rows
            .iter()
            .filter(|(_, row)| {
                row.wake_at <= now
                    && row
                        .claim
                        .is_none_or(|(_, claimed_at)| claimed_at < lease_expired_before)
            })
            .map(|(key, row)| (*key, row.wake_at))
            .collect();
        due.sort_by_key(|(_, wake_at)| *wake_at);
        due.truncate(usize::from(limit));
        Ok(due
            .into_iter()
            .map(|((task_id, kind, minutes_before), _)| {
                let row = rows
                    .get_mut(&(task_id, kind, minutes_before))
                    .expect("due row");
                let retry = row.claim.is_some();
                row.claim = Some((claim, now));
                ClaimedFiring {
                    task_id,
                    kind,
                    minutes_before,
                    date: row.date,
                    set_at: row.set_at,
                    wake_at: row.wake_at,
                    retry,
                    claim,
                }
            })
            .collect())
    }

    async fn reschedule(
        &self,
        firing: &ClaimedFiring,
        date: TaskDate,
        set_at: DateTime<Utc>,
        wake_at: DateTime<Utc>,
    ) -> Result<(), Report> {
        let mut rows = self.rows.lock().unwrap();
        let key = (firing.task_id, firing.kind, firing.minutes_before);
        if let Some(row) = rows.get_mut(&key)
            && row.claim.map(|(claim, _)| claim) == Some(firing.claim)
        {
            *row = Row {
                date,
                set_at,
                wake_at,
                claim: None,
            };
        }
        Ok(())
    }

    async fn hold(&self, firing: &ClaimedFiring, claimed_at: DateTime<Utc>) -> Result<(), Report> {
        let mut rows = self.rows.lock().unwrap();
        let key = (firing.task_id, firing.kind, firing.minutes_before);
        if let Some(row) = rows.get_mut(&key)
            && row.claim.map(|(claim, _)| claim) == Some(firing.claim)
        {
            row.claim = Some((firing.claim, claimed_at));
        }
        Ok(())
    }

    async fn pin(&self, firing: &ClaimedFiring, wake_at: DateTime<Utc>) -> Result<bool, Report> {
        let mut rows = self.rows.lock().unwrap();
        let key = (firing.task_id, firing.kind, firing.minutes_before);
        match rows.get_mut(&key) {
            Some(row) if row.claim.map(|(claim, _)| claim) == Some(firing.claim) => {
                row.wake_at = wake_at;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    async fn finish(&self, firing: &ClaimedFiring) -> Result<(), Report> {
        let mut rows = self.rows.lock().unwrap();
        let key = (firing.task_id, firing.kind, firing.minutes_before);
        if rows
            .get(&key)
            .is_some_and(|row| row.claim.map(|(claim, _)| claim) == Some(firing.claim))
        {
            rows.remove(&key);
        }
        Ok(())
    }

    async fn next_wake(&self) -> Result<Option<DateTime<Utc>>, Report> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .values()
            .filter(|row| row.claim.is_none())
            .map(|row| row.wake_at)
            .min())
    }
}

#[derive(Clone, Default)]
pub struct MemoryTasks {
    pub tasks: Arc<Mutex<HashMap<Uuid, CurrentTask>>>,
}

impl MemoryTasks {
    pub fn set(&self, task_id: Uuid, task: CurrentTask) {
        self.tasks.lock().unwrap().insert(task_id, task);
    }
}

impl CurrentTasks for MemoryTasks {
    async fn current(
        &self,
        task_id: Uuid,
        _kind: TaskDateKind,
    ) -> Result<Option<CurrentTask>, Report> {
        Ok(self.tasks.lock().unwrap().get(&task_id).cloned())
    }
}

/// Every owner's zone, which a test can change between rounds.
#[derive(Clone, Default)]
pub struct OwnersZone(Arc<Mutex<Option<Tz>>>);

impl OwnersZone {
    pub fn new(zone: Option<Tz>) -> Self {
        Self(Arc::new(Mutex::new(zone)))
    }

    pub fn set(&self, zone: Option<Tz>) {
        *self.0.lock().unwrap() = zone;
    }
}

impl OwnerZones for OwnersZone {
    async fn zone(&self, _owner: &MacroUserIdStr<'static>) -> Option<Tz> {
        *self.0.lock().unwrap()
    }
}

#[derive(Clone, Default)]
pub struct RecordingHandler {
    pub fired: Arc<Mutex<Vec<TaskDateFiring>>>,
    pub failing: Arc<Mutex<bool>>,
}

impl RecordingHandler {
    pub fn fired(&self) -> Vec<TaskDateFiring> {
        self.fired.lock().unwrap().clone()
    }

    pub fn fail(&self, failing: bool) {
        *self.failing.lock().unwrap() = failing;
    }
}

impl FiringHandler for RecordingHandler {
    async fn fired(&self, firing: &TaskDateFiring) -> Result<(), Report> {
        if *self.failing.lock().unwrap() {
            return Err(rootcause::report!("handler unavailable"));
        }
        self.fired.lock().unwrap().push(firing.clone());
        Ok(())
    }
}
