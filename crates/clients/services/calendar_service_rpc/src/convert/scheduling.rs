//! Proto ↔ API conversions for `SchedulingAdministration`.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use macro_rpc::convert::{
    ConversionError, date_time, enumeration, narrow, optional_date_time, required, required_into,
    timestamp,
};
use uuid::Uuid;

use crate::api::{
    Booking, BookingAttendance, BookingChange, BookingEventType, BookingInsights, BookingStatus,
    DateOverride, InsightCounts, InsightPeriod, InsightQuery, MacroUserIdStr, Profile, Question,
    Schedule, SchedulingMode, Slot, TimeWindow, WeeklyDay,
};
use crate::convert::{
    finite_f64, format_naive_date, macro_user_id, naive_date, optional_uuid, time_zone, uuid,
};
use crate::generated as proto;

// Request builders and parsers

pub(crate) fn get_settings_request(
    acting_user: &MacroUserIdStr<'_>,
    team_id: Option<Uuid>,
) -> proto::GetSettingsRequest {
    proto::GetSettingsRequest {
        acting_user: acting_user.as_ref().to_owned(),
        team_id: team_id.map(|id| id.to_string()),
    }
}

pub(crate) fn parse_get_settings_request(
    request: proto::GetSettingsRequest,
) -> Result<(MacroUserIdStr<'static>, Option<Uuid>), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let team_id = optional_uuid(request.team_id, "team_id")?;
    Ok((acting_user, team_id))
}

pub(crate) fn save_settings_request(
    acting_user: &MacroUserIdStr<'_>,
    team_id: Option<Uuid>,
    profile: Profile,
) -> proto::SaveSettingsRequest {
    proto::SaveSettingsRequest {
        acting_user: acting_user.as_ref().to_owned(),
        team_id: team_id.map(|id| id.to_string()),
        profile: Some(profile.into()),
    }
}

pub(crate) fn parse_save_settings_request(
    request: proto::SaveSettingsRequest,
) -> Result<(MacroUserIdStr<'static>, Option<Uuid>, Profile), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let team_id = optional_uuid(request.team_id, "team_id")?;
    let profile = required_into(request.profile, "profile")?;
    Ok((acting_user, team_id, profile))
}

pub(crate) fn list_bookings_in_range_request(
    acting_user: &MacroUserIdStr<'_>,
    team_id: Option<Uuid>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> proto::ListBookingsInRangeRequest {
    proto::ListBookingsInRangeRequest {
        acting_user: acting_user.as_ref().to_owned(),
        team_id: team_id.map(|id| id.to_string()),
        from: Some(timestamp(from)),
        to: Some(timestamp(to)),
    }
}

pub(crate) struct ParsedBookingsInRange {
    pub(crate) acting_user: MacroUserIdStr<'static>,
    pub(crate) team_id: Option<Uuid>,
    pub(crate) from: DateTime<Utc>,
    pub(crate) to: DateTime<Utc>,
}

pub(crate) fn parse_list_bookings_in_range_request(
    request: proto::ListBookingsInRangeRequest,
) -> Result<ParsedBookingsInRange, ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let team_id = optional_uuid(request.team_id, "team_id")?;
    let from = date_time(request.from, "from")?;
    let to = date_time(request.to, "to")?;
    Ok(ParsedBookingsInRange {
        acting_user,
        team_id,
        from,
        to,
    })
}

pub(crate) fn get_booking_insights_request(
    acting_user: &MacroUserIdStr<'_>,
    team_id: Option<Uuid>,
    query: InsightQuery,
) -> proto::GetBookingInsightsRequest {
    proto::GetBookingInsightsRequest {
        acting_user: acting_user.as_ref().to_owned(),
        team_id: team_id.map(|id| id.to_string()),
        query: Some(query.into()),
    }
}

pub(crate) fn parse_get_booking_insights_request(
    request: proto::GetBookingInsightsRequest,
) -> Result<(MacroUserIdStr<'static>, Option<Uuid>, InsightQuery), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let team_id = optional_uuid(request.team_id, "team_id")?;
    let query = required_into(request.query, "query")?;
    Ok((acting_user, team_id, query))
}

pub(crate) fn change_booking_request(
    acting_user: &MacroUserIdStr<'_>,
    booking_id: Uuid,
    change: BookingChange,
) -> proto::ChangeBookingRequest {
    proto::ChangeBookingRequest {
        acting_user: acting_user.as_ref().to_owned(),
        booking_id: booking_id.to_string(),
        change: Some(change.into()),
    }
}

pub(crate) fn parse_change_booking_request(
    request: proto::ChangeBookingRequest,
) -> Result<(MacroUserIdStr<'static>, Uuid, BookingChange), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let booking_id = uuid(&request.booking_id, "booking_id")?;
    let change = required_into(request.change, "change")?;
    Ok((acting_user, booking_id, change))
}

pub(crate) fn list_host_replacement_slots_request(
    acting_user: &MacroUserIdStr<'_>,
    booking_id: Uuid,
    date: NaiveDate,
) -> proto::ListHostReplacementSlotsRequest {
    proto::ListHostReplacementSlotsRequest {
        acting_user: acting_user.as_ref().to_owned(),
        booking_id: booking_id.to_string(),
        date: format_naive_date(date),
    }
}

pub(crate) fn parse_list_host_replacement_slots_request(
    request: proto::ListHostReplacementSlotsRequest,
) -> Result<(MacroUserIdStr<'static>, Uuid, NaiveDate), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let booking_id = uuid(&request.booking_id, "booking_id")?;
    let date = naive_date(&request.date, "date")?;
    Ok((acting_user, booking_id, date))
}

// Value objects and enums

impl From<TimeWindow> for proto::TimeWindow {
    fn from(window: TimeWindow) -> Self {
        Self {
            start: window.start,
            end: window.end,
        }
    }
}

impl From<proto::TimeWindow> for TimeWindow {
    fn from(window: proto::TimeWindow) -> Self {
        Self {
            start: window.start,
            end: window.end,
        }
    }
}

impl From<WeeklyDay> for proto::WeeklyDay {
    fn from(day: WeeklyDay) -> Self {
        Self {
            day: day.day.into(),
            windows: day.windows.into_iter().map(Into::into).collect(),
        }
    }
}

impl TryFrom<proto::WeeklyDay> for WeeklyDay {
    type Error = ConversionError;

    fn try_from(day: proto::WeeklyDay) -> Result<Self, ConversionError> {
        Ok(Self {
            day: narrow(day.day, "day")?,
            windows: day.windows.into_iter().map(Into::into).collect(),
        })
    }
}

impl From<DateOverride> for proto::DateOverride {
    fn from(date_override: DateOverride) -> Self {
        Self {
            date: format_naive_date(date_override.date),
            windows: date_override.windows.into_iter().map(Into::into).collect(),
        }
    }
}

impl TryFrom<proto::DateOverride> for DateOverride {
    type Error = ConversionError;

    fn try_from(date_override: proto::DateOverride) -> Result<Self, ConversionError> {
        Ok(Self {
            date: naive_date(&date_override.date, "date")?,
            windows: date_override.windows.into_iter().map(Into::into).collect(),
        })
    }
}

impl From<Schedule> for proto::Schedule {
    fn from(schedule: Schedule) -> Self {
        Self {
            id: schedule.id.to_string(),
            name: schedule.name,
            time_zone: schedule.time_zone.name().to_owned(),
            weekly: schedule.weekly.into_iter().map(Into::into).collect(),
            overrides: schedule.overrides.into_iter().map(Into::into).collect(),
        }
    }
}

impl TryFrom<proto::Schedule> for Schedule {
    type Error = ConversionError;

    fn try_from(schedule: proto::Schedule) -> Result<Self, ConversionError> {
        Ok(Self {
            id: uuid(&schedule.id, "id")?,
            name: schedule.name,
            time_zone: time_zone(&schedule.time_zone, "time_zone")?,
            weekly: schedule
                .weekly
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            overrides: schedule
                .overrides
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

fn proto_scheduling_mode(mode: SchedulingMode) -> proto::SchedulingMode {
    match mode {
        SchedulingMode::Individual => proto::SchedulingMode::Individual,
        SchedulingMode::Collective => proto::SchedulingMode::Collective,
        SchedulingMode::RoundRobin => proto::SchedulingMode::RoundRobin,
    }
}

fn parse_scheduling_mode(
    value: i32,
    field: &'static str,
) -> Result<SchedulingMode, ConversionError> {
    enumeration(value, field, |mode| match mode {
        proto::SchedulingMode::Unspecified => None,
        proto::SchedulingMode::Individual => Some(SchedulingMode::Individual),
        proto::SchedulingMode::Collective => Some(SchedulingMode::Collective),
        proto::SchedulingMode::RoundRobin => Some(SchedulingMode::RoundRobin),
    })
}

impl From<Question> for proto::Question {
    fn from(question: Question) -> Self {
        Self {
            id: question.id.to_string(),
            label: question.label,
            required: question.required,
        }
    }
}

impl TryFrom<proto::Question> for Question {
    type Error = ConversionError;

    fn try_from(question: proto::Question) -> Result<Self, ConversionError> {
        Ok(Self {
            id: uuid(&question.id, "id")?,
            label: question.label,
            required: question.required,
        })
    }
}

impl From<BookingEventType> for proto::BookingEventType {
    fn from(event_type: BookingEventType) -> Self {
        Self {
            id: event_type.id.to_string(),
            title: event_type.title,
            slug: event_type.slug,
            description: event_type.description,
            duration_minutes: event_type.duration_minutes.into(),
            location: event_type.location,
            macro_call: event_type.macro_call,
            google_meet: event_type.google_meet,
            email_link_id: event_type.email_link_id.map(|id| id.to_string()),
            enabled: event_type.enabled,
            schedule_id: event_type.schedule_id.to_string(),
            mode: proto_scheduling_mode(event_type.mode).into(),
            hosts: event_type.hosts,
            before_minutes: event_type.before_minutes.into(),
            after_minutes: event_type.after_minutes.into(),
            notice_minutes: event_type.notice_minutes.into(),
            horizon_days: event_type.horizon_days.into(),
            interval_minutes: event_type.interval_minutes.into(),
            daily_limit: event_type.daily_limit.map(Into::into),
            requires_confirmation: event_type.requires_confirmation,
            questions: event_type.questions.into_iter().map(Into::into).collect(),
        }
    }
}

impl TryFrom<proto::BookingEventType> for BookingEventType {
    type Error = ConversionError;

    fn try_from(event_type: proto::BookingEventType) -> Result<Self, ConversionError> {
        Ok(Self {
            id: uuid(&event_type.id, "id")?,
            title: event_type.title,
            slug: event_type.slug,
            description: event_type.description,
            duration_minutes: narrow(event_type.duration_minutes, "duration_minutes")?,
            location: event_type.location,
            macro_call: event_type.macro_call,
            google_meet: event_type.google_meet,
            email_link_id: optional_uuid(event_type.email_link_id, "email_link_id")?,
            enabled: event_type.enabled,
            schedule_id: uuid(&event_type.schedule_id, "schedule_id")?,
            mode: parse_scheduling_mode(event_type.mode, "mode")?,
            hosts: event_type.hosts,
            before_minutes: narrow(event_type.before_minutes, "before_minutes")?,
            after_minutes: narrow(event_type.after_minutes, "after_minutes")?,
            notice_minutes: narrow(event_type.notice_minutes, "notice_minutes")?,
            horizon_days: narrow(event_type.horizon_days, "horizon_days")?,
            interval_minutes: narrow(event_type.interval_minutes, "interval_minutes")?,
            daily_limit: event_type
                .daily_limit
                .map(|limit| narrow(limit, "daily_limit"))
                .transpose()?,
            requires_confirmation: event_type.requires_confirmation,
            questions: event_type
                .questions
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

impl From<Profile> for proto::Profile {
    fn from(profile: Profile) -> Self {
        Self {
            id: profile.id.to_string(),
            name: profile.name,
            description: profile.description,
            schedules: profile.schedules.into_iter().map(Into::into).collect(),
            default_schedule_id: profile.default_schedule_id.map(|id| id.to_string()),
            event_types: profile.event_types.into_iter().map(Into::into).collect(),
            revision: profile.revision,
        }
    }
}

impl TryFrom<proto::Profile> for Profile {
    type Error = ConversionError;

    fn try_from(profile: proto::Profile) -> Result<Self, ConversionError> {
        Ok(Self {
            id: uuid(&profile.id, "id")?,
            name: profile.name,
            description: profile.description,
            schedules: profile
                .schedules
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            default_schedule_id: optional_uuid(profile.default_schedule_id, "default_schedule_id")?,
            event_types: profile
                .event_types
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            revision: profile.revision,
        })
    }
}

fn proto_booking_status(status: BookingStatus) -> proto::BookingStatus {
    match status {
        BookingStatus::Pending => proto::BookingStatus::Pending,
        BookingStatus::Confirmed => proto::BookingStatus::Confirmed,
        BookingStatus::Cancelled => proto::BookingStatus::Cancelled,
        BookingStatus::Processing => proto::BookingStatus::Processing,
        BookingStatus::Failed => proto::BookingStatus::Failed,
    }
}

fn parse_booking_status(value: i32, field: &'static str) -> Result<BookingStatus, ConversionError> {
    enumeration(value, field, |status| match status {
        proto::BookingStatus::Unspecified => None,
        proto::BookingStatus::Pending => Some(BookingStatus::Pending),
        proto::BookingStatus::Confirmed => Some(BookingStatus::Confirmed),
        proto::BookingStatus::Cancelled => Some(BookingStatus::Cancelled),
        proto::BookingStatus::Processing => Some(BookingStatus::Processing),
        proto::BookingStatus::Failed => Some(BookingStatus::Failed),
    })
}

fn proto_booking_attendance(attendance: BookingAttendance) -> proto::BookingAttendance {
    match attendance {
        BookingAttendance::Unknown => proto::BookingAttendance::Unknown,
        BookingAttendance::Attended => proto::BookingAttendance::Attended,
        BookingAttendance::GuestNoShow => proto::BookingAttendance::GuestNoShow,
        BookingAttendance::HostNoShow => proto::BookingAttendance::HostNoShow,
    }
}

fn parse_booking_attendance(
    value: i32,
    field: &'static str,
) -> Result<BookingAttendance, ConversionError> {
    enumeration(value, field, |attendance| match attendance {
        proto::BookingAttendance::Unspecified => None,
        proto::BookingAttendance::Unknown => Some(BookingAttendance::Unknown),
        proto::BookingAttendance::Attended => Some(BookingAttendance::Attended),
        proto::BookingAttendance::GuestNoShow => Some(BookingAttendance::GuestNoShow),
        proto::BookingAttendance::HostNoShow => Some(BookingAttendance::HostNoShow),
    })
}

impl From<Booking> for proto::Booking {
    fn from(booking: Booking) -> Self {
        Self {
            id: booking.id.to_string(),
            event_type_id: booking.event_type_id.to_string(),
            title: booking.title,
            name: booking.name,
            email: booking.email,
            starts_at: Some(timestamp(booking.starts_at)),
            ends_at: Some(timestamp(booking.ends_at)),
            time_zone: booking.time_zone.name().to_owned(),
            hosts: booking.hosts,
            status: proto_booking_status(booking.status).into(),
            attendance: proto_booking_attendance(booking.attendance).into(),
            reschedule_count: booking.reschedule_count.into(),
            rescheduled_at: booking.rescheduled_at.map(timestamp),
            abandoned_at: booking.abandoned_at.map(timestamp),
            location: booking.location,
            answers: booking
                .answers
                .into_iter()
                .map(|(question_id, answer)| proto::QuestionAnswer {
                    question_id: question_id.to_string(),
                    answer,
                })
                .collect(),
            question_labels: booking
                .question_labels
                .into_iter()
                .map(|(question_id, label)| proto::QuestionLabel {
                    question_id: question_id.to_string(),
                    label,
                })
                .collect(),
        }
    }
}

impl TryFrom<proto::Booking> for Booking {
    type Error = ConversionError;

    fn try_from(booking: proto::Booking) -> Result<Self, ConversionError> {
        let mut answers = BTreeMap::new();
        for entry in booking.answers {
            answers.insert(uuid(&entry.question_id, "question_id")?, entry.answer);
        }
        let mut question_labels = BTreeMap::new();
        for entry in booking.question_labels {
            question_labels.insert(uuid(&entry.question_id, "question_id")?, entry.label);
        }
        Ok(Self {
            id: uuid(&booking.id, "id")?,
            event_type_id: uuid(&booking.event_type_id, "event_type_id")?,
            title: booking.title,
            name: booking.name,
            email: booking.email,
            starts_at: date_time(booking.starts_at, "starts_at")?,
            ends_at: date_time(booking.ends_at, "ends_at")?,
            time_zone: time_zone(&booking.time_zone, "time_zone")?,
            hosts: booking.hosts,
            status: parse_booking_status(booking.status, "status")?,
            attendance: parse_booking_attendance(booking.attendance, "attendance")?,
            reschedule_count: narrow(booking.reschedule_count, "reschedule_count")?,
            rescheduled_at: optional_date_time(booking.rescheduled_at, "rescheduled_at")?,
            abandoned_at: optional_date_time(booking.abandoned_at, "abandoned_at")?,
            location: booking.location,
            answers,
            question_labels,
        })
    }
}

impl From<Slot> for proto::Slot {
    fn from(slot: Slot) -> Self {
        Self {
            starts_at: Some(timestamp(slot.starts_at)),
            ends_at: Some(timestamp(slot.ends_at)),
        }
    }
}

impl TryFrom<proto::Slot> for Slot {
    type Error = ConversionError;

    fn try_from(slot: proto::Slot) -> Result<Self, ConversionError> {
        Ok(Self {
            starts_at: date_time(slot.starts_at, "starts_at")?,
            ends_at: date_time(slot.ends_at, "ends_at")?,
        })
    }
}

impl From<InsightQuery> for proto::InsightQuery {
    fn from(query: InsightQuery) -> Self {
        Self {
            from: format_naive_date(query.from),
            to: format_naive_date(query.to),
            time_zone: query.time_zone.name().to_owned(),
            event_type_id: query.event_type_id.map(|id| id.to_string()),
            host_id: query.host_id,
        }
    }
}

impl TryFrom<proto::InsightQuery> for InsightQuery {
    type Error = ConversionError;

    fn try_from(query: proto::InsightQuery) -> Result<Self, ConversionError> {
        Ok(Self {
            from: naive_date(&query.from, "from")?,
            to: naive_date(&query.to, "to")?,
            time_zone: time_zone(&query.time_zone, "time_zone")?,
            event_type_id: optional_uuid(query.event_type_id, "event_type_id")?,
            host_id: query.host_id,
        })
    }
}

impl From<InsightCounts> for proto::InsightCounts {
    fn from(counts: InsightCounts) -> Self {
        Self {
            total: counts.total,
            completed: counts.completed,
            rescheduled: counts.rescheduled,
            cancelled: counts.cancelled,
            guest_no_show: counts.guest_no_show,
            host_no_show: counts.host_no_show,
        }
    }
}

impl From<proto::InsightCounts> for InsightCounts {
    fn from(counts: proto::InsightCounts) -> Self {
        Self {
            total: counts.total,
            completed: counts.completed,
            rescheduled: counts.rescheduled,
            cancelled: counts.cancelled,
            guest_no_show: counts.guest_no_show,
            host_no_show: counts.host_no_show,
        }
    }
}

impl From<InsightPeriod> for proto::InsightPeriod {
    fn from(period: InsightPeriod) -> Self {
        Self {
            counts: Some(period.counts.into()),
            meeting_minutes: period.meeting_minutes,
            average_minutes: period.average_minutes,
            days: period
                .days
                .into_iter()
                .map(|(date, counts)| proto::InsightDayCount {
                    date: format_naive_date(date),
                    counts: Some(counts.into()),
                })
                .collect(),
            hours: period.hours,
            event_counts: period
                .event_counts
                .into_iter()
                .map(|(event_type_id, count)| proto::EventCount {
                    event_type_id: event_type_id.to_string(),
                    count,
                })
                .collect(),
            host_counts: period
                .host_counts
                .into_iter()
                .map(|(host_id, count)| proto::HostCount { host_id, count })
                .collect(),
        }
    }
}

impl TryFrom<proto::InsightPeriod> for InsightPeriod {
    type Error = ConversionError;

    fn try_from(period: proto::InsightPeriod) -> Result<Self, ConversionError> {
        let mut days = BTreeMap::new();
        for entry in period.days {
            let date = naive_date(&entry.date, "date")?;
            let counts = required(entry.counts, "counts")?.into();
            days.insert(date, counts);
        }
        let mut event_counts = BTreeMap::new();
        for entry in period.event_counts {
            event_counts.insert(uuid(&entry.event_type_id, "event_type_id")?, entry.count);
        }
        let mut host_counts = BTreeMap::new();
        for entry in period.host_counts {
            host_counts.insert(entry.host_id, entry.count);
        }
        Ok(Self {
            counts: required(period.counts, "counts")?.into(),
            meeting_minutes: finite_f64(period.meeting_minutes, "meeting_minutes")?,
            average_minutes: finite_f64(period.average_minutes, "average_minutes")?,
            days,
            hours: period.hours,
            event_counts,
            host_counts,
        })
    }
}

impl From<BookingInsights> for proto::BookingInsights {
    fn from(insights: BookingInsights) -> Self {
        Self {
            as_of: Some(timestamp(insights.as_of)),
            previous_from: format_naive_date(insights.previous_from),
            previous_to: format_naive_date(insights.previous_to),
            current: Some(insights.current.into()),
            previous: Some(insights.previous.into()),
        }
    }
}

impl TryFrom<proto::BookingInsights> for BookingInsights {
    type Error = ConversionError;

    fn try_from(insights: proto::BookingInsights) -> Result<Self, ConversionError> {
        Ok(Self {
            as_of: date_time(insights.as_of, "as_of")?,
            previous_from: naive_date(&insights.previous_from, "previous_from")?,
            previous_to: naive_date(&insights.previous_to, "previous_to")?,
            current: required_into(insights.current, "current")?,
            previous: required_into(insights.previous, "previous")?,
        })
    }
}

impl From<BookingChange> for proto::BookingChange {
    fn from(change: BookingChange) -> Self {
        use proto::booking_change::Change;
        Self {
            change: Some(match change {
                BookingChange::Approve => Change::Approve(proto::ApproveBooking {}),
                BookingChange::Cancel => Change::Cancel(proto::CancelBooking {}),
                BookingChange::Attendance { attendance } => {
                    Change::Attendance(proto::RecordAttendance {
                        attendance: proto_booking_attendance(attendance).into(),
                    })
                }
                BookingChange::Reschedule { starts_at } => {
                    Change::Reschedule(proto::RescheduleBooking {
                        starts_at: Some(timestamp(starts_at)),
                    })
                }
            }),
        }
    }
}

impl TryFrom<proto::BookingChange> for BookingChange {
    type Error = ConversionError;

    fn try_from(change: proto::BookingChange) -> Result<Self, ConversionError> {
        use proto::booking_change::Change;
        match required(change.change, "change")? {
            Change::Approve(_) => Ok(Self::Approve),
            Change::Cancel(_) => Ok(Self::Cancel),
            Change::Attendance(record) => Ok(Self::Attendance {
                attendance: parse_booking_attendance(record.attendance, "attendance")?,
            }),
            Change::Reschedule(reschedule) => Ok(Self::Reschedule {
                starts_at: date_time(reschedule.starts_at, "starts_at")?,
            }),
        }
    }
}
