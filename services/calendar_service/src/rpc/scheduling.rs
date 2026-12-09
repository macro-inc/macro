//! Inbound RPC adapter for `calendar_service_rpc::SchedulingAdministration`.
//!
//! Thin adapter: checks the `calendar_sync_enabled` switch, converts RPC types
//! to `calendar_scheduling_core` domain types, delegates to
//! [`DomainSchedulingAdministration`], and maps domain errors to
//! [`ErrorResponse`]. All membership, availability, and write policy stay in
//! `calendar_scheduling_core`.

use std::sync::Arc;

use calendar_scheduling_core::{
    administration::SchedulingAdministration as DomainSchedulingAdministration,
    insights::{
        BookingInsights as DomainBookingInsights, InsightCounts as DomainInsightCounts,
        InsightPeriod as DomainInsightPeriod, InsightQuery as DomainInsightQuery,
    },
    management::BookingChange as DomainBookingChange,
    models::{
        Booking as DomainBooking, BookingAttendance as DomainBookingAttendance,
        BookingStatus as DomainBookingStatus, DateOverride as DomainDateOverride,
        Error as DomainError, EventType as DomainEventType, Profile as DomainProfile,
        Question as DomainQuestion, Schedule as DomainSchedule,
        SchedulingMode as DomainSchedulingMode, Slot as DomainSlot, TimeWindow as DomainTimeWindow,
        WeeklyDay as DomainWeeklyDay,
    },
};
use calendar_service_rpc::api::{
    Booking, BookingAttendance, BookingChange, BookingEventType, BookingInsights, BookingStatus,
    DateOverride, InsightCounts, InsightPeriod, InsightQuery, MacroUserIdStr, Profile, Question,
    Schedule, SchedulingMode, Slot, TimeWindow, WeeklyDay,
};
use calendar_service_rpc::{ErrorCode, ErrorResponse, SchedulingAdministration};
use chrono::{DateTime, NaiveDate, Utc};
use tokio_util::task::TaskTracker;
use tracing::Instrument;
use uuid::Uuid;

use super::sync_disabled_error;

const VIDEO_MEETINGS_UNSUPPORTED_SUFFIX: &str =
    " can't add video meetings. Choose a Macro call or a custom location.";

/// Server implementation of [`SchedulingAdministration`] backed by the
/// scheduling domain service.
pub struct SchedulingAdministrationRpc<S> {
    calendar_sync_enabled: bool,
    scheduling: Arc<S>,
    detached_tasks: TaskTracker,
}

impl<S> SchedulingAdministrationRpc<S> {
    /// Construct the scheduling administration RPC adapter.
    ///
    /// `detached_tasks` tracks `change_booking` writes that must outlive a
    /// cancelled caller stream so server shutdown drains them within the grace
    /// window.
    pub fn new(
        calendar_sync_enabled: bool,
        scheduling: Arc<S>,
        detached_tasks: TaskTracker,
    ) -> Self {
        Self {
            calendar_sync_enabled,
            scheduling,
            detached_tasks,
        }
    }

    fn require_sync_enabled(&self) -> Result<(), ErrorResponse> {
        if !self.calendar_sync_enabled {
            return Err(sync_disabled_error());
        }
        Ok(())
    }
}

impl<S> SchedulingAdministration for SchedulingAdministrationRpc<S>
where
    S: DomainSchedulingAdministration,
{
    type Error = ErrorResponse;

    #[tracing::instrument(name = "calendar.rpc.get_settings", skip_all, fields(team_id = ?team_id))]
    async fn get_settings(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
    ) -> Result<Profile, ErrorResponse> {
        self.require_sync_enabled()?;
        let profile = self
            .scheduling
            .settings(acting_user.as_ref(), team_id)
            .await
            .map_err(scheduling_error)?;
        Ok(from_domain_profile(profile))
    }

    #[tracing::instrument(name = "calendar.rpc.save_settings", skip_all, fields(team_id = ?team_id))]
    async fn save_settings(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
        profile: Profile,
    ) -> Result<Profile, ErrorResponse> {
        self.require_sync_enabled()?;
        let saved = self
            .scheduling
            .save(acting_user.as_ref(), team_id, to_domain_profile(profile))
            .await
            .map_err(scheduling_error)?;
        Ok(from_domain_profile(saved))
    }

    #[tracing::instrument(name = "calendar.rpc.list_bookings_in_range", skip_all, fields(team_id = ?team_id))]
    async fn list_bookings_in_range(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Booking>, ErrorResponse> {
        self.require_sync_enabled()?;
        let bookings = self
            .scheduling
            .bookings_in_range(acting_user.as_ref(), team_id, from, to)
            .await
            .map_err(scheduling_error)?;
        Ok(bookings.into_iter().map(from_domain_booking).collect())
    }

    #[tracing::instrument(name = "calendar.rpc.get_booking_insights", skip_all, fields(team_id = ?team_id))]
    async fn get_booking_insights(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
        query: InsightQuery,
    ) -> Result<BookingInsights, ErrorResponse> {
        self.require_sync_enabled()?;
        let insights = self
            .scheduling
            .booking_insights(
                acting_user.as_ref(),
                team_id,
                to_domain_insight_query(query),
            )
            .await
            .map_err(scheduling_error)?;
        Ok(from_domain_insights(insights))
    }

    #[tracing::instrument(name = "calendar.rpc.change_booking", skip_all, fields(%booking_id))]
    async fn change_booking(
        &self,
        acting_user: MacroUserIdStr<'static>,
        booking_id: Uuid,
        change: BookingChange,
    ) -> Result<Booking, ErrorResponse> {
        self.require_sync_enabled()?;
        // Run to completion on its own task (matching the HTTP router's
        // `to_completion`), so a dropped gRPC client stream cannot cancel an
        // in-flight booking change mid-calendar-write.
        let scheduling = Arc::clone(&self.scheduling);
        let domain_change = to_domain_booking_change(change);
        let task = async move {
            scheduling
                .change_booking(acting_user.as_ref(), booking_id, domain_change)
                .await
        }
        .in_current_span();
        let booking = match self.detached_tasks.spawn(task).await {
            Ok(result) => result.map_err(scheduling_error)?,
            Err(error) => {
                tracing::error!(error = ?error, "scheduling rpc booking change task did not finish");
                return Err(ErrorResponse::new(
                    ErrorCode::Unavailable,
                    "Scheduling is temporarily unavailable",
                ));
            }
        };
        Ok(from_domain_booking(booking))
    }

    #[tracing::instrument(name = "calendar.rpc.list_host_replacement_slots", skip_all, fields(%booking_id))]
    async fn list_host_replacement_slots(
        &self,
        acting_user: MacroUserIdStr<'static>,
        booking_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<Slot>, ErrorResponse> {
        self.require_sync_enabled()?;
        let slots = self
            .scheduling
            .host_replacement_slots(acting_user.as_ref(), booking_id, date)
            .await
            .map_err(scheduling_error)?;
        Ok(slots.into_iter().map(from_domain_slot).collect())
    }
}

/// Map a scheduling domain error to its RPC error code and message without
/// exposing connected account email addresses in status text.
pub fn scheduling_error(error: DomainError) -> ErrorResponse {
    match error {
        DomainError::Invalid(message) => {
            let message = if message.ends_with(VIDEO_MEETINGS_UNSUPPORTED_SUFFIX) {
                "The selected account cannot add video meetings. Choose a Macro call or a custom location."
                    .to_string()
            } else {
                message
            };
            ErrorResponse::new(ErrorCode::InvalidInput, message)
        }
        DomainError::NotFound => ErrorResponse::new(ErrorCode::NotFound, error.to_string()),
        DomainError::Forbidden => ErrorResponse::new(ErrorCode::Forbidden, error.to_string()),
        DomainError::Conflict => ErrorResponse::new(ErrorCode::Conflict, error.to_string()),
        DomainError::CalendarUnavailable => {
            ErrorResponse::new(ErrorCode::CalendarUnavailable, error.to_string())
        }
        DomainError::CalendarRejected => {
            ErrorResponse::new(ErrorCode::CalendarRejected, error.to_string())
        }
        DomainError::RateLimited => ErrorResponse::new(ErrorCode::RateLimited, error.to_string()),
        DomainError::Unavailable => ErrorResponse::new(ErrorCode::Unavailable, error.to_string()),
    }
}

// RPC ↔ domain conversions

fn to_domain_time_window(w: TimeWindow) -> DomainTimeWindow {
    DomainTimeWindow {
        start: w.start,
        end: w.end,
    }
}

fn from_domain_time_window(w: DomainTimeWindow) -> TimeWindow {
    TimeWindow {
        start: w.start,
        end: w.end,
    }
}

fn to_domain_scheduling_mode(m: SchedulingMode) -> DomainSchedulingMode {
    match m {
        SchedulingMode::Individual => DomainSchedulingMode::Individual,
        SchedulingMode::Collective => DomainSchedulingMode::Collective,
        SchedulingMode::RoundRobin => DomainSchedulingMode::RoundRobin,
    }
}

fn from_domain_scheduling_mode(m: DomainSchedulingMode) -> SchedulingMode {
    match m {
        DomainSchedulingMode::Individual => SchedulingMode::Individual,
        DomainSchedulingMode::Collective => SchedulingMode::Collective,
        DomainSchedulingMode::RoundRobin => SchedulingMode::RoundRobin,
    }
}

fn to_domain_profile(p: Profile) -> DomainProfile {
    DomainProfile {
        id: p.id,
        name: p.name,
        description: p.description,
        schedules: p
            .schedules
            .into_iter()
            .map(|s| DomainSchedule {
                id: s.id,
                name: s.name,
                time_zone: s.time_zone,
                weekly: s
                    .weekly
                    .into_iter()
                    .map(|d| DomainWeeklyDay {
                        day: d.day,
                        windows: d.windows.into_iter().map(to_domain_time_window).collect(),
                    })
                    .collect(),
                overrides: s
                    .overrides
                    .into_iter()
                    .map(|o| DomainDateOverride {
                        date: o.date,
                        windows: o.windows.into_iter().map(to_domain_time_window).collect(),
                    })
                    .collect(),
            })
            .collect(),
        default_schedule_id: p.default_schedule_id,
        event_types: p
            .event_types
            .into_iter()
            .map(|e| DomainEventType {
                id: e.id,
                title: e.title,
                slug: e.slug,
                description: e.description,
                duration_minutes: e.duration_minutes,
                location: e.location,
                macro_call: e.macro_call,
                google_meet: e.google_meet,
                email_link_id: e.email_link_id,
                enabled: e.enabled,
                schedule_id: e.schedule_id,
                mode: to_domain_scheduling_mode(e.mode),
                hosts: e.hosts,
                before_minutes: e.before_minutes,
                after_minutes: e.after_minutes,
                notice_minutes: e.notice_minutes,
                horizon_days: e.horizon_days,
                interval_minutes: e.interval_minutes,
                daily_limit: e.daily_limit,
                requires_confirmation: e.requires_confirmation,
                questions: e
                    .questions
                    .into_iter()
                    .map(|q| DomainQuestion {
                        id: q.id,
                        label: q.label,
                        required: q.required,
                    })
                    .collect(),
            })
            .collect(),
        revision: p.revision,
    }
}

fn from_domain_profile(p: DomainProfile) -> Profile {
    Profile {
        id: p.id,
        name: p.name,
        description: p.description,
        schedules: p
            .schedules
            .into_iter()
            .map(|s| Schedule {
                id: s.id,
                name: s.name,
                time_zone: s.time_zone,
                weekly: s
                    .weekly
                    .into_iter()
                    .map(|d| WeeklyDay {
                        day: d.day,
                        windows: d.windows.into_iter().map(from_domain_time_window).collect(),
                    })
                    .collect(),
                overrides: s
                    .overrides
                    .into_iter()
                    .map(|o| DateOverride {
                        date: o.date,
                        windows: o.windows.into_iter().map(from_domain_time_window).collect(),
                    })
                    .collect(),
            })
            .collect(),
        default_schedule_id: p.default_schedule_id,
        event_types: p
            .event_types
            .into_iter()
            .map(|e| BookingEventType {
                id: e.id,
                title: e.title,
                slug: e.slug,
                description: e.description,
                duration_minutes: e.duration_minutes,
                location: e.location,
                macro_call: e.macro_call,
                google_meet: e.google_meet,
                email_link_id: e.email_link_id,
                enabled: e.enabled,
                schedule_id: e.schedule_id,
                mode: from_domain_scheduling_mode(e.mode),
                hosts: e.hosts,
                before_minutes: e.before_minutes,
                after_minutes: e.after_minutes,
                notice_minutes: e.notice_minutes,
                horizon_days: e.horizon_days,
                interval_minutes: e.interval_minutes,
                daily_limit: e.daily_limit,
                requires_confirmation: e.requires_confirmation,
                questions: e
                    .questions
                    .into_iter()
                    .map(|q| Question {
                        id: q.id,
                        label: q.label,
                        required: q.required,
                    })
                    .collect(),
            })
            .collect(),
        revision: p.revision,
    }
}

fn to_domain_attendance(a: BookingAttendance) -> DomainBookingAttendance {
    match a {
        BookingAttendance::Unknown => DomainBookingAttendance::Unknown,
        BookingAttendance::Attended => DomainBookingAttendance::Attended,
        BookingAttendance::GuestNoShow => DomainBookingAttendance::GuestNoShow,
        BookingAttendance::HostNoShow => DomainBookingAttendance::HostNoShow,
    }
}

fn from_domain_attendance(a: DomainBookingAttendance) -> BookingAttendance {
    match a {
        DomainBookingAttendance::Unknown => BookingAttendance::Unknown,
        DomainBookingAttendance::Attended => BookingAttendance::Attended,
        DomainBookingAttendance::GuestNoShow => BookingAttendance::GuestNoShow,
        DomainBookingAttendance::HostNoShow => BookingAttendance::HostNoShow,
    }
}

fn from_domain_booking(b: DomainBooking) -> Booking {
    Booking {
        id: b.id,
        event_type_id: b.event_type_id,
        title: b.title,
        name: b.name,
        email: b.email,
        starts_at: b.starts_at,
        ends_at: b.ends_at,
        time_zone: b.time_zone,
        hosts: b.hosts,
        status: match b.status {
            DomainBookingStatus::Pending => BookingStatus::Pending,
            DomainBookingStatus::Confirmed => BookingStatus::Confirmed,
            DomainBookingStatus::Cancelled => BookingStatus::Cancelled,
            DomainBookingStatus::Processing => BookingStatus::Processing,
            DomainBookingStatus::Failed => BookingStatus::Failed,
        },
        attendance: from_domain_attendance(b.attendance),
        reschedule_count: b.reschedule_count,
        rescheduled_at: b.rescheduled_at,
        abandoned_at: b.abandoned_at,
        location: b.location,
        answers: b.answers,
        question_labels: b.question_labels,
    }
}

fn from_domain_slot(s: DomainSlot) -> Slot {
    Slot {
        starts_at: s.starts_at,
        ends_at: s.ends_at,
    }
}

fn to_domain_insight_query(q: InsightQuery) -> DomainInsightQuery {
    DomainInsightQuery {
        from: q.from,
        to: q.to,
        time_zone: q.time_zone,
        event_type_id: q.event_type_id,
        host_id: q.host_id,
    }
}

fn from_domain_insight_counts(c: DomainInsightCounts) -> InsightCounts {
    InsightCounts {
        total: c.total,
        completed: c.completed,
        rescheduled: c.rescheduled,
        cancelled: c.cancelled,
        guest_no_show: c.guest_no_show,
        host_no_show: c.host_no_show,
    }
}

fn from_domain_insight_period(p: DomainInsightPeriod) -> InsightPeriod {
    InsightPeriod {
        counts: from_domain_insight_counts(p.counts),
        meeting_minutes: p.meeting_minutes,
        average_minutes: p.average_minutes,
        days: p
            .days
            .into_iter()
            .map(|(date, counts)| (date, from_domain_insight_counts(counts)))
            .collect(),
        hours: p.hours,
        event_counts: p.event_counts,
        host_counts: p.host_counts,
    }
}

fn from_domain_insights(i: DomainBookingInsights) -> BookingInsights {
    BookingInsights {
        as_of: i.as_of,
        previous_from: i.previous_from,
        previous_to: i.previous_to,
        current: from_domain_insight_period(i.current),
        previous: from_domain_insight_period(i.previous),
    }
}

fn to_domain_booking_change(c: BookingChange) -> DomainBookingChange {
    match c {
        BookingChange::Approve => DomainBookingChange::Approve,
        BookingChange::Cancel => DomainBookingChange::Cancel,
        BookingChange::Attendance { attendance } => DomainBookingChange::Attendance {
            attendance: to_domain_attendance(attendance),
        },
        BookingChange::Reschedule { starts_at } => DomainBookingChange::Reschedule { starts_at },
    }
}
