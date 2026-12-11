//! Which of a visitor's dates have times, for a booking page's month.
use super::Service;
use crate::{
    availability::{day_start, slots_for_date, within_host_hours},
    models::*,
    ports::*,
};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use std::collections::BTreeSet;
use uuid::Uuid;

/// The most dates one request may ask about: a month grid's six weeks.
const MAX_AVAILABLE_DAYS: i64 = 42;

impl<R: Repository, C: Calendars, D: Directory> Service<R, C, D> {
    /// The visitor's dates from `from` through `to` in `zone` that have at
    /// least one start time. One public availability unit and one read of
    /// the hosts' busy time cover the whole range.
    #[tracing::instrument(
        name = "scheduling.available_days",
        skip_all,
        fields(
            profile_id = %profile_id,
            event_type_id = %event_id,
            from = %from,
            to = %to,
            time_zone = %zone,
            days_requested = (to - from).num_days() + 1,
            days_available = tracing::field::Empty,
            outcome = tracing::field::Empty,
        ),
        err(level = tracing::Level::DEBUG)
    )]
    pub async fn available_days(
        &self,
        profile_id: Uuid,
        event_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
        zone: Tz,
    ) -> Result<AvailableDays, Error> {
        let result = self
            .available_days_at(profile_id, event_id, from, to, zone, Utc::now())
            .await;
        let span = tracing::Span::current();
        match &result {
            Ok(available) => {
                span.record("days_available", available.days.len());
                span.record("outcome", "served");
            }
            Err(error) => {
                span.record("outcome", <&'static str>::from(error));
            }
        }
        result
    }

    pub(crate) async fn available_days_at(
        &self,
        profile_id: Uuid,
        event_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
        zone: Tz,
        now: DateTime<Utc>,
    ) -> Result<AvailableDays, Error> {
        if to < from || (to - from).num_days() >= MAX_AVAILABLE_DAYS {
            return Err(Error::Invalid(format!(
                "Ask about 1 to {MAX_AVAILABLE_DAYS} days at a time"
            )));
        }
        let owner = self
            .repository
            .profile(profile_id)
            .await?
            .ok_or(Error::NotFound)?;
        self.repository
            .consume_budget(profile_id, PublicBudget::Availability)
            .await?;
        let (event, schedule) = self.bookable_link(&owner, event_id).await?;
        let horizon = now + Duration::days(i64::from(event.horizon_days));
        let bookable_through = horizon.with_timezone(&zone).date_naive();
        let range_start = day_start(from, zone).ok_or(Error::Conflict)?;
        let range_end =
            day_start(to.succ_opt().ok_or(Error::Conflict)?, zone).ok_or(Error::Conflict)?;

        // Only starts after the notice and up to the horizon are offered, so
        // busy time outside them can't change the answer and is never read.
        let first_start = range_start.max(now + Duration::minutes(i64::from(event.notice_minutes)));
        let starts_end = range_end.min(horizon + Duration::nanoseconds(1));
        if first_start >= starts_end {
            return Ok(AvailableDays {
                days: vec![],
                bookable_through,
            });
        }
        let busy_start = first_start - Duration::minutes(i64::from(event.before_minutes));
        let busy_end = starts_end
            + Duration::minutes(i64::from(event.duration_minutes))
            + Duration::minutes(i64::from(event.after_minutes));
        let mut busy = self
            .calendars
            .busy(
                &event.hosts,
                busy_start,
                busy_end,
                None,
                event.email_link_id,
            )
            .await?;
        busy.extend(
            self.repository
                .busy(&event.hosts, busy_start, busy_end, None)
                .await?,
        );
        let host_schedules = self.host_schedules(&owner, event).await?;

        // Walk the schedule's own dates that overlap the range: a visitor's
        // date can take times from two of them, and one of them can spread
        // over two of the visitor's dates.
        let mut days = BTreeSet::new();
        let mut date = first_start.with_timezone(&schedule.time_zone).date_naive();
        let last = (starts_end - Duration::nanoseconds(1))
            .with_timezone(&schedule.time_zone)
            .date_naive();
        while date <= last {
            let slots = slots_for_date(event, schedule, date, now, &busy)?
                .into_iter()
                .filter(|slot| slot.starts_at >= range_start && slot.starts_at < range_end)
                .collect();
            let slots = within_host_hours(event, &host_schedules, slots)?;
            if !slots.is_empty()
                && !self
                    .day_is_full(owner.profile.id, event, schedule, date)
                    .await?
            {
                days.extend(
                    slots
                        .iter()
                        .map(|slot| slot.starts_at.with_timezone(&zone).date_naive()),
                );
            }
            date = date.succ_opt().ok_or(Error::Conflict)?;
        }
        Ok(AvailableDays {
            days: days.into_iter().collect(),
            bookable_through,
        })
    }
}
