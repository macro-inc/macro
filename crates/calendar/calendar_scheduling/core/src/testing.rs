//! In-memory scheduling doubles, shared by the core's service tests and the
//! family's adapter contract tests in `tests/`.

use crate::{models::*, ports::*, service::Service};
use chrono::{DateTime, Duration, Utc};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
use uuid::Uuid;

#[derive(Default)]
pub struct Memory {
    pub fail_completion: AtomicBool,
    /// Request lookups that miss, as a resend's does when it reads before its
    /// first attempt has reserved.
    pub missed_request_lookups: AtomicUsize,
    pub reserve_barrier: Option<tokio::sync::Barrier>,
    pub reserve_calls: AtomicUsize,
    pub profiles: Mutex<HashMap<Uuid, OwnedProfile>>,
    pub bookings: Mutex<HashMap<Uuid, BookingRecord>>,
}
impl Repository for Arc<Memory> {
    async fn consume_budget(&self, _: Uuid, _: PublicBudget) -> Result<(), Error> {
        Ok(())
    }
    async fn claim_recovery(&self) -> Result<Option<BookingRecord>, Error> {
        let mut data = self.bookings.lock().unwrap();
        let Some(record) = data.values_mut().find(|r| {
            matches!(
                r.booking.status,
                BookingStatus::Processing | BookingStatus::Failed
            ) && r
                .operation
                .as_ref()
                .is_some_and(|o| o.abandoned_at.is_none() && o.retry_at <= Utc::now())
        }) else {
            return Ok(None);
        };
        let operation = record.operation.as_mut().unwrap();
        operation.attempt += 1;
        record.revision += 1;
        operation.retry_at = Utc::now() + Duration::minutes(5);
        record.booking.status = BookingStatus::Processing;
        Ok(Some(record.clone()))
    }
    async fn profile(&self, id: Uuid) -> Result<Option<OwnedProfile>, Error> {
        Ok(self.profiles.lock().unwrap().get(&id).cloned())
    }
    async fn save_profile(&self, mut p: OwnedProfile) -> Result<Profile, Error> {
        let mut data = self.profiles.lock().unwrap();
        if data
            .get(&p.profile.id)
            .is_some_and(|old| old.profile.revision != p.profile.revision)
        {
            return Err(Error::Conflict);
        }
        p.profile.revision += 1;
        let out = p.profile.clone();
        data.insert(p.profile.id, p);
        Ok(out)
    }
    async fn bookings(
        &self,
        p: Uuid,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<Vec<BookingRecord>, Error> {
        Ok(self
            .bookings
            .lock()
            .unwrap()
            .values()
            .filter(|r| {
                r.profile_id == p && r.booking.starts_at >= start && r.booking.starts_at < end
            })
            .cloned()
            .collect())
    }
    async fn daily_bookings(
        &self,
        profile: Uuid,
        event_type: Uuid,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        exclude: Option<Uuid>,
    ) -> Result<i64, Error> {
        let on_day = |time: DateTime<Utc>| time >= start && time < end;
        Ok(self
            .bookings
            .lock()
            .unwrap()
            .values()
            .filter(|r| {
                r.profile_id == profile
                    && Some(r.booking.id) != exclude
                    && r.booking.event_type_id == event_type
                    && r.booking.status != BookingStatus::Cancelled
                    && (on_day(r.booking.starts_at)
                        || r.booking.status == BookingStatus::Processing
                            && r.operation.as_ref().is_some_and(|o| {
                                o.attempt == 0
                                    && matches!(o.kind, CalendarOperationKind::Move { original_start, .. } if on_day(original_start))
                            }))
            })
            .count() as i64)
    }
    async fn host_booking_counts(
        &self,
        profile: Uuid,
        hosts: &[String],
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<std::collections::BTreeMap<String, i64>, Error> {
        let bookings = self.bookings(profile, start, end).await?;
        Ok(hosts
            .iter()
            .map(|host| {
                (
                    host.clone(),
                    bookings
                        .iter()
                        .filter(|r| {
                            r.booking.status != BookingStatus::Cancelled
                                && r.booking.hosts.contains(host)
                        })
                        .count() as i64,
                )
            })
            .collect())
    }
    async fn busy(
        &self,
        hosts: &[String],
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        exclude: Option<Uuid>,
    ) -> Result<Vec<BusyRange>, Error> {
        Ok(self
            .bookings
            .lock()
            .unwrap()
            .values()
            .filter(|r| {
                Some(r.booking.id) != exclude
                    && r.booking.status != BookingStatus::Cancelled
                    && r.busy_start < end
                    && r.busy_end > start
            })
            .flat_map(|r| {
                r.booking
                    .hosts
                    .iter()
                    .filter(|h| hosts.contains(h))
                    .map(|h| BusyRange {
                        host: h.clone(),
                        start: r.busy_start,
                        end: r.busy_end,
                    })
            })
            .collect())
    }
    async fn reserve(
        &self,
        r: BookingRecord,
        _: Option<u16>,
        _: DateTime<Utc>,
        _: DateTime<Utc>,
    ) -> Result<BookingRecord, Error> {
        if let Some(barrier) = &self.reserve_barrier
            && self.reserve_calls.fetch_add(1, Ordering::SeqCst) < 2
        {
            barrier.wait().await;
        }
        let mut data = self.bookings.lock().unwrap();
        if data.values().any(|b| {
            b.booking.status != BookingStatus::Cancelled
                && b.busy_start < r.busy_end
                && b.busy_end > r.busy_start
                && b.booking.hosts.iter().any(|h| r.booking.hosts.contains(h))
        }) {
            return Err(Error::Conflict);
        }
        data.insert(r.booking.id, r.clone());
        Ok(r)
    }
    async fn booking(&self, id: Uuid) -> Result<Option<BookingRecord>, Error> {
        Ok(self.bookings.lock().unwrap().get(&id).cloned())
    }
    async fn booking_request(&self, id: Uuid) -> Result<Option<BookingRecord>, Error> {
        if self
            .missed_request_lookups
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Ok(None);
        }
        Ok(self
            .bookings
            .lock()
            .unwrap()
            .values()
            .find(|r| r.request_id == id)
            .cloned())
    }
    async fn update_booking(
        &self,
        mut r: BookingRecord,
        expected: BookingStatus,
    ) -> Result<BookingRecord, Error> {
        if expected == BookingStatus::Processing
            && self.fail_completion.swap(false, Ordering::SeqCst)
        {
            return Err(Error::Unavailable);
        }
        let mut data = self.bookings.lock().unwrap();
        if data.get(&r.booking.id).is_none_or(|old| {
            old.revision != r.revision
                || old.booking.status != expected
                || (expected == BookingStatus::Processing
                    && old.operation.as_ref().map(|o| (o.id, o.attempt))
                        != r.operation.as_ref().map(|o| (o.id, o.attempt)))
        }) {
            return Err(Error::Conflict);
        }
        r.revision += 1;
        data.insert(r.booking.id, r.clone());
        Ok(r)
    }
    async fn move_booking(
        &self,
        r: BookingRecord,
        expected: BookingStatus,
        _: DateTime<Utc>,
        _: DateTime<Utc>,
    ) -> Result<BookingRecord, Error> {
        self.update_booking(r, expected).await
    }
}
#[derive(Default)]
pub struct Calendar {
    pub creates: AtomicUsize,
    pub create_attempts: AtomicUsize,
    pub reject_creates: AtomicBool,
    pub reject_cancels: AtomicBool,
    pub reject_moves: AtomicBool,
    pub fail_creates: AtomicBool,
    pub lose_create_response: AtomicBool,
    pub lose_move_response: AtomicBool,
    pub lose_cancel_response: AtomicBool,
    pub events: Mutex<HashMap<Uuid, Uuid>>,
    pub busy: Mutex<Vec<BusyRange>>,
    /// The inbox each availability read was told the booking lands on.
    pub busy_inboxes: Mutex<Vec<Option<Uuid>>>,
    /// The host has connected no calendar that can take bookings.
    pub no_accounts: AtomicBool,
}
/// The calendar the fake pins for a host's booking: one per host, or one per
/// connected inbox when the link names one.
pub fn pinned_calendar(host: &str, inbox: Option<Uuid>) -> Uuid {
    match inbox {
        Some(inbox) => Uuid::new_v5(&Uuid::NAMESPACE_OID, inbox.as_bytes()),
        None => Uuid::new_v5(&Uuid::NAMESPACE_OID, host.as_bytes()),
    }
}
impl Calendars for Arc<Calendar> {
    async fn creation_calendar(&self, host: &str, inbox: Option<Uuid>) -> Result<Uuid, Error> {
        Ok(pinned_calendar(host, inbox))
    }
    async fn busy(
        &self,
        _: &[String],
        _: DateTime<Utc>,
        _: DateTime<Utc>,
        _: Option<Uuid>,
        inbox: Option<Uuid>,
    ) -> Result<Vec<BusyRange>, Error> {
        self.busy_inboxes.lock().unwrap().push(inbox);
        Ok(self.busy.lock().unwrap().clone())
    }
    async fn create(&self, record: &BookingRecord, _: &EventType) -> Result<(Uuid, String), Error> {
        self.create_attempts.fetch_add(1, Ordering::SeqCst);
        if self.reject_creates.load(Ordering::SeqCst) {
            return Err(Error::CalendarRejected);
        }
        if self.fail_creates.load(Ordering::SeqCst) {
            return Err(Error::CalendarUnavailable);
        }
        let id = *self
            .events
            .lock()
            .unwrap()
            .entry(record.booking.id)
            .or_insert_with(|| {
                self.creates.fetch_add(1, Ordering::SeqCst);
                Uuid::now_v7()
            });
        if self.lose_create_response.swap(false, Ordering::SeqCst) {
            return Err(Error::CalendarUnavailable);
        }
        Ok((id, "https://meet.google.com/test".into()))
    }
    async fn cancel(&self, _: &BookingRecord) -> Result<(), Error> {
        if self.reject_cancels.load(Ordering::SeqCst) {
            return Err(Error::CalendarRejected);
        }
        if self.lose_cancel_response.swap(false, Ordering::SeqCst) {
            return Err(Error::CalendarUnavailable);
        }
        Ok(())
    }
    async fn reschedule(&self, _: &BookingRecord) -> Result<(), Error> {
        if self.reject_moves.load(Ordering::SeqCst) {
            return Err(Error::CalendarRejected);
        }
        if self.lose_move_response.swap(false, Ordering::SeqCst) {
            return Err(Error::CalendarUnavailable);
        }
        Ok(())
    }
}
pub struct Members;
impl Directory for Members {
    async fn user_teams(&self, _: &str) -> Result<Vec<Uuid>, Error> {
        Ok(vec![])
    }
    async fn members(&self, _: Uuid) -> Result<Vec<TeamMember>, Error> {
        Ok(vec![
            TeamMember {
                user_id: "admin".into(),
                admin: true,
            },
            TeamMember {
                user_id: "member".into(),
                admin: false,
            },
        ])
    }
    async fn user_name(&self, user: &str) -> Result<Option<String>, Error> {
        Ok((user == "admin").then(|| "Ada Lovelace".into()))
    }
    async fn team_name(&self, _: Uuid) -> Result<Option<String>, Error> {
        Ok(Some("Analytical Engines".into()))
    }
}
pub type TestService = Service<Arc<Memory>, Arc<Calendar>, Members>;
pub fn profile(team: Option<Uuid>) -> Profile {
    let schedule = Schedule {
        id: Uuid::new_v4(),
        name: "Work".into(),
        time_zone: chrono_tz::UTC,
        weekly: (0..7)
            .map(|day| WeeklyDay {
                day,
                windows: vec![TimeWindow {
                    start: "09:00".into(),
                    end: "17:00".into(),
                }],
            })
            .collect(),
        overrides: vec![],
    };
    let event = EventType {
        id: Uuid::new_v4(),
        title: "Meeting".into(),
        slug: "meeting".into(),
        description: String::new(),
        duration_minutes: 30,
        location: String::new(),
        macro_call: false,
        google_meet: false,
        email_link_id: None,
        enabled: true,
        schedule_id: schedule.id,
        mode: if team.is_some() {
            SchedulingMode::RoundRobin
        } else {
            SchedulingMode::Individual
        },
        hosts: if team.is_some() {
            vec!["admin".into(), "member".into()]
        } else {
            vec!["admin".into()]
        },
        before_minutes: 0,
        after_minutes: 0,
        notice_minutes: 0,
        horizon_days: 30,
        interval_minutes: 30,
        daily_limit: None,
        requires_confirmation: false,
        questions: vec![],
    };
    Profile {
        id: TestService::profile_id("admin", team),
        name: "Calendar".into(),
        description: String::new(),
        default_schedule_id: Some(schedule.id),
        schedules: vec![schedule],
        event_types: vec![event],
        revision: 0,
    }
}
pub fn request() -> BookingRequest {
    BookingRequest {
        starts_at: (Utc::now().date_naive() + Duration::days(2))
            .and_hms_opt(10, 0, 0)
            .unwrap()
            .and_utc(),
        name: "Booker".into(),
        email: "guest@example.com".into(),
        time_zone: chrono_tz::UTC,
        answers: Default::default(),
        request_id: Uuid::new_v4(),
        form_response_row_id: None,
        language: None,
    }
}

impl AttachmentReadiness for Arc<Calendar> {
    async fn ready(&self, _: &str, _: Option<Uuid>) -> Result<(), Error> {
        Ok(())
    }
}
impl BookingAccounts for Arc<Calendar> {
    async fn booking_accounts(
        &self,
        _: &str,
    ) -> Result<Vec<crate::booking_link_models::BookingAccount>, Error> {
        if self.no_accounts.load(Ordering::SeqCst) {
            return Ok(vec![]);
        }
        Ok(vec![
            crate::booking_link_models::BookingAccount {
                email_link_id: WORK_INBOX,
                email_address: "work@example.com".into(),
                video_meetings: true,
            },
            crate::booking_link_models::BookingAccount {
                email_link_id: SIDE_INBOX,
                email_address: "side@example.com".into(),
                video_meetings: false,
            },
        ])
    }
}
/// A connected inbox other than the host's primary one.
pub const WORK_INBOX: Uuid = Uuid::from_u128(0x7);
/// Another connected inbox, whose calendar cannot add video meetings.
pub const SIDE_INBOX: Uuid = Uuid::from_u128(0x8);
