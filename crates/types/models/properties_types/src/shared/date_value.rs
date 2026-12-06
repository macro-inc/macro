//! Date property value type shared across all layers.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;

/// A date property's value: an instant, and whether its time of day was set.
///
/// Without a time, a task or project date stands for a whole calendar day.
/// Written as 00:00 UTC of that day, as database date cells are, it is that
/// day for every viewer; dates stored before were held at a time within the
/// day where they were picked (its local midnight or end) and still name
/// the day by their instant. With a time, it is the exact instant. Stored as
/// `{"type": "Date", "value": <instant>}`, plus `"has_time": true` only when
/// a time was set, so a value without one keeps its old form. Database date
/// cells keep their own convention and never set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateValue {
    at: DateTime<Utc>,
    has_time: bool,
}

impl DateValue {
    /// A date without a time of day.
    pub fn new(at: DateTime<Utc>) -> Self {
        Self {
            at,
            has_time: false,
        }
    }

    /// A date whose time of day was set.
    pub fn with_time(at: DateTime<Utc>) -> Self {
        Self { at, has_time: true }
    }

    /// The stored instant.
    pub fn at(&self) -> DateTime<Utc> {
        self.at
    }

    /// Whether the instant's time of day was set.
    pub fn has_time(&self) -> bool {
        self.has_time
    }

    /// Whether this is a whole day held at 00:00 UTC, which names the same
    /// calendar day in every zone.
    pub fn is_stored_day(&self) -> bool {
        !self.has_time && self.at.time() == NaiveTime::MIN
    }

    /// The calendar day this date names for someone in `zone`: a whole day
    /// held at 00:00 UTC is that day; any other value is the day its instant
    /// falls on there.
    pub fn day_in(&self, zone: Tz) -> NaiveDate {
        if self.is_stored_day() {
            self.at.date_naive()
        } else {
            self.at.with_timezone(&zone).date_naive()
        }
    }
}

#[cfg(test)]
mod test;
