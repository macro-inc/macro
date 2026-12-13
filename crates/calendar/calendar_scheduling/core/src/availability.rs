//! Deterministic, timezone-aware slot generation and configuration validation.
use super::models::*;
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Offset, TimeZone, Utc};
use chrono_tz::{GapInfo, Tz};
use std::collections::HashSet;

/// When `date` begins in `zone`: its earliest midnight, or the first instant
/// after a transition that skips midnight.
pub fn day_start(date: NaiveDate, zone: Tz) -> Option<DateTime<Utc>> {
    let midnight = date.and_time(NaiveTime::MIN);
    zone.from_local_datetime(&midnight)
        .earliest()
        .or_else(|| GapInfo::new(&midnight, &zone).and_then(|gap| gap.end))
        .map(|instant| instant.with_timezone(&Utc))
}

/// Validate all persisted scheduling rules before accepting configuration.
pub fn validate_profile(profile: &Profile, team: bool) -> Result<(), Error> {
    if profile.name.chars().count() > 200 {
        return Err(SettingsRule::PageName.into());
    }
    if profile.description.chars().count() > 4000 {
        return Err(SettingsRule::PageDescription.into());
    }
    if profile.schedules.len() > 30 {
        return Err(SettingsRule::ScheduleCount.into());
    }
    if profile.event_types.len() > 100 {
        return Err(SettingsRule::LinkCount.into());
    }
    let mut schedule_ids = HashSet::new();
    for schedule in &profile.schedules {
        if schedule.name.trim().is_empty() || schedule.name.chars().count() > 100 {
            return Err(SettingsRule::ScheduleName.into());
        }
        if !schedule_ids.insert(schedule.id)
            || schedule.weekly.len() != 7
            || schedule.overrides.len() > 366
        {
            return Err(SettingsRule::Schedule.into());
        }
        let mut days = HashSet::new();
        for day in &schedule.weekly {
            if day.day > 6 || !days.insert(day.day) {
                return Err(SettingsRule::Weekdays.into());
            }
            validate_windows(&day.windows)?;
        }
        let mut dates = HashSet::new();
        for date in &schedule.overrides {
            if !dates.insert(date.date) {
                return Err(SettingsRule::Overrides.into());
            }
            validate_windows(&date.windows)?;
        }
    }
    if profile
        .default_schedule_id
        .is_some_and(|id| !schedule_ids.contains(&id))
    {
        return Err(SettingsRule::DefaultSchedule.into());
    }
    let mut ids = HashSet::new();
    let mut slugs = HashSet::new();
    for event in &profile.event_types {
        if !ids.insert(event.id)
            || !slugs.insert(&event.slug)
            || event.slug.is_empty()
            || event.slug.len() > 80
            || event.slug.starts_with('-')
            || event.slug.ends_with('-')
            || event.slug.contains("--")
            || !event
                .slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(SettingsRule::Slug.into());
        }
        if event.title.trim().is_empty() || event.title.chars().count() > 200 {
            return Err(SettingsRule::Title.into());
        }
        if event.description.chars().count() > 4000 {
            return Err(SettingsRule::Description.into());
        }
        if event.location.chars().count() > 2000 {
            return Err(SettingsRule::Location.into());
        }
        if !(5..=480).contains(&event.duration_minutes) {
            return Err(SettingsRule::DurationMinutes.into());
        }
        if !(5..=480).contains(&event.interval_minutes) {
            return Err(SettingsRule::IntervalMinutes.into());
        }
        if !(1..=365).contains(&event.horizon_days) {
            return Err(SettingsRule::HorizonDays.into());
        }
        if event.before_minutes > 10080 {
            return Err(SettingsRule::BeforeMinutes.into());
        }
        if event.after_minutes > 10080 {
            return Err(SettingsRule::AfterMinutes.into());
        }
        if event.notice_minutes > 10080 {
            return Err(SettingsRule::NoticeMinutes.into());
        }
        if event.daily_limit.is_some_and(|n| !(1..=100).contains(&n)) {
            return Err(SettingsRule::DailyLimit.into());
        }
        if !schedule_ids.contains(&event.schedule_id) {
            return Err(SettingsRule::ScheduleId.into());
        }
        if event.hosts.is_empty()
            || event.hosts.len() > 30
            || event.hosts.iter().collect::<HashSet<_>>().len() != event.hosts.len()
        {
            return Err(SettingsRule::Hosts.into());
        }
        if (!team && (event.mode != SchedulingMode::Individual || event.hosts.len() != 1))
            || (team && event.mode == SchedulingMode::Individual)
        {
            return Err(SettingsRule::Mode.into());
        }
        if event.macro_call && event.google_meet {
            return Err(SettingsRule::MeetingType.into());
        }
        if team && event.email_link_id.is_some() {
            return Err(SettingsRule::TeamAccount.into());
        }
        if event.questions.len() > 20
            || event
                .questions
                .iter()
                .any(|q| q.label.trim().is_empty() || q.label.chars().count() > 500)
            || event
                .questions
                .iter()
                .map(|q| q.id)
                .collect::<HashSet<_>>()
                .len()
                != event.questions.len()
        {
            return Err(SettingsRule::Questions.into());
        }
    }
    Ok(())
}
fn parse_time(value: &str) -> Result<NaiveTime, Error> {
    if value.len() != 5 {
        return Err(SettingsRule::TimeFormat.into());
    }
    NaiveTime::parse_from_str(value, "%H:%M").map_err(|_| SettingsRule::Time.into())
}
fn validate_windows(windows: &[TimeWindow]) -> Result<(), Error> {
    if windows.len() > 8 {
        return Err(SettingsRule::WindowCount.into());
    }
    let mut intervals = windows
        .iter()
        .map(|w| Ok((parse_time(&w.start)?, parse_time(&w.end)?)))
        .collect::<Result<Vec<_>, Error>>()?;
    intervals.sort();
    for (index, (start, end)) in intervals.iter().enumerate() {
        if start >= end || (index > 0 && intervals[index - 1].1 > *start) {
            return Err(SettingsRule::Overlap.into());
        }
    }
    Ok(())
}

fn windows_for_date(schedule: &Schedule, date: NaiveDate) -> Option<&[TimeWindow]> {
    schedule
        .overrides
        .iter()
        .find(|o| o.date == date)
        .map(|o| o.windows.as_slice())
        .or_else(|| {
            schedule
                .weekly
                .iter()
                .find(|d| u32::from(d.day) == date.weekday().num_days_from_sunday())
                .map(|d| d.windows.as_slice())
        })
}

/// Check a team slot against a host's own hours and date overrides in their local zone.
pub fn schedule_contains(
    schedule: &Schedule,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
) -> Result<bool, Error> {
    let start = starts_at.with_timezone(&schedule.time_zone);
    let end = ends_at.with_timezone(&schedule.time_zone);
    if start.date_naive() != end.date_naive() {
        return Ok(false);
    }
    for window in windows_for_date(schedule, start.date_naive()).unwrap_or_default() {
        let window_start = parse_time(&window.start)?;
        let window_end = parse_time(&window.end)?;
        if start.time() < window_start || end.time() > window_end {
            continue;
        }
        if start.offset().fix() == end.offset().fix() {
            return Ok(true);
        }
        // A repeated DST hour can leave a window between two apparently valid endpoints.
        // Scheduling starts and durations have minute precision, so inspect the transition.
        let mut instant = starts_at;
        let mut contained = true;
        while instant < ends_at {
            let local = instant.with_timezone(&schedule.time_zone).time();
            if local < window_start || local >= window_end {
                contained = false;
                break;
            }
            instant += Duration::minutes(1);
        }
        if contained {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Offer starts for one date; ambiguous/nonexistent DST wall-clock starts are skipped.
pub fn slots_for_date(
    event: &EventType,
    schedule: &Schedule,
    date: NaiveDate,
    now: DateTime<Utc>,
    busy: &[BusyRange],
) -> Result<Vec<Slot>, Error> {
    if busy.iter().any(|interval| interval.end < interval.start) {
        return Err(Error::CalendarUnavailable);
    }
    if !event.enabled {
        return Ok(vec![]);
    }
    let windows = windows_for_date(schedule, date);
    let Some(windows) = windows else {
        return Ok(vec![]);
    };
    let mut slots = vec![];
    for window in windows {
        let mut local = date.and_time(parse_time(&window.start)?);
        let local_end = date.and_time(parse_time(&window.end)?);
        while local < local_end {
            let instant = schedule.time_zone.from_local_datetime(&local).single();
            local += Duration::minutes(i64::from(event.interval_minutes));
            let Some(start) = instant.map(|t| t.with_timezone(&Utc)) else {
                continue;
            };
            let end = start + Duration::minutes(i64::from(event.duration_minutes));
            if !schedule_contains(schedule, start, end)?
                || start < now + Duration::minutes(i64::from(event.notice_minutes))
                || start > now + Duration::days(i64::from(event.horizon_days))
            {
                continue;
            }
            let occupied_start = start - Duration::minutes(i64::from(event.before_minutes));
            let occupied_end = end + Duration::minutes(i64::from(event.after_minutes));
            let hosts: Vec<_> = event
                .hosts
                .iter()
                .filter(|host| {
                    !busy.iter().any(|b| {
                        &b.host == *host
                            && b.start < b.end
                            && b.start < occupied_end
                            && b.end > occupied_start
                    })
                })
                .cloned()
                .collect();
            let available = match event.mode {
                SchedulingMode::Individual | SchedulingMode::Collective => {
                    hosts.len() == event.hosts.len()
                }
                SchedulingMode::RoundRobin => !hosts.is_empty(),
            };
            if available {
                slots.push(Slot {
                    starts_at: start,
                    ends_at: end,
                    hosts,
                });
            }
        }
    }
    slots.sort_by_key(|s| s.starts_at);
    Ok(slots)
}

/// Keep the team slots each host's own hours allow, assigned to the hosts
/// they allow. A host without personal hours follows the link's schedule.
pub fn within_host_hours(
    event: &EventType,
    host_schedules: &[(String, Schedule)],
    slots: Vec<Slot>,
) -> Result<Vec<Slot>, Error> {
    if host_schedules.is_empty() {
        return Ok(slots);
    }
    let mut available = vec![];
    for mut slot in slots {
        let mut hosts = vec![];
        for host in &slot.hosts {
            let personal = host_schedules.iter().find(|(id, _)| id == host);
            if let Some((_, schedule)) = personal
                && !schedule_contains(schedule, slot.starts_at, slot.ends_at)?
            {
                continue;
            }
            hosts.push(host.clone());
        }
        let bookable = match event.mode {
            SchedulingMode::Individual | SchedulingMode::Collective => {
                hosts.len() == event.hosts.len()
            }
            SchedulingMode::RoundRobin => !hosts.is_empty(),
        };
        if bookable {
            slot.hosts = hosts;
            available.push(slot);
        }
    }
    Ok(available)
}

#[cfg(test)]
mod test;
