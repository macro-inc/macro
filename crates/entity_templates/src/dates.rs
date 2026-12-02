//! Additive date defaults and calendar arithmetic for Macro entity templates.
#[cfg(test)]
mod test;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// A date offset cannot fit the calendar range or exceeds the capture interval.
#[derive(Debug, thiserror::Error)]
#[error("invalid template date")]
pub struct InvalidDate;

/// Maximum relative interval accepted by template editors (ten years).
pub const MAX_DATE_OFFSET_DAYS: i32 = 3660;

/// A calendar-day offset, or an explicitly retained fixed date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TemplateDate {
    /// Whole calendar days, never elapsed 24-hour periods.
    Relative {
        /// Days from the apply date for start, or the start date for due.
        #[schema(minimum = -3660, maximum = 3660)]
        days: i32,
    },
    /// A fixed calendar date, independent of the date the template is applied.
    Fixed {
        /// Calendar label in the applying user's time zone (`YYYY-MM-DD`).
        date: NaiveDate,
    },
}

/// Start and due defaults. Absence of this object preserves legacy date properties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateDates {
    /// Start relative to the apply date. `null` explicitly leaves start unset.
    pub start: Option<TemplateDate>,
    /// Due relative to start, or the apply date when start is unset.
    pub due: Option<TemplateDate>,
}

/// Resolve a tagged default against a host-selected calendar day.
///
/// Hosts select apply day, entity start, or parent start before calling this function.
pub fn resolve_date(
    value: Option<&TemplateDate>,
    base: NaiveDate,
) -> Result<Option<NaiveDate>, InvalidDate> {
    match value {
        None => Ok(None),
        Some(TemplateDate::Fixed { date }) => Ok(Some(*date)),
        Some(TemplateDate::Relative { days }) => base
            .checked_add_signed(chrono::Duration::days(i64::from(*days)))
            .map(Some)
            .ok_or(InvalidDate),
    }
}

/// Capture calendar dates as bounded offsets from the host-selected anchors.
pub fn capture_dates(
    start: Option<NaiveDate>,
    due: Option<NaiveDate>,
    start_anchor: NaiveDate,
    due_anchor: NaiveDate,
) -> Result<TemplateDates, InvalidDate> {
    let relative = |date: NaiveDate, base: NaiveDate| -> Result<TemplateDate, InvalidDate> {
        let days: i32 = date
            .signed_duration_since(base)
            .num_days()
            .try_into()
            .map_err(|_| InvalidDate)?;
        if !(-MAX_DATE_OFFSET_DAYS..=MAX_DATE_OFFSET_DAYS).contains(&days) {
            return Err(InvalidDate);
        }
        Ok(TemplateDate::Relative { days })
    };
    Ok(TemplateDates {
        start: start.map(|date| relative(date, start_anchor)).transpose()?,
        due: due.map(|date| relative(date, due_anchor)).transpose()?,
    })
}

impl TemplateDates {
    /// Reject intervals outside the supported calendar range.
    pub fn is_valid(&self) -> bool {
        [&self.start, &self.due].into_iter().all(|date| match date {
            Some(TemplateDate::Relative { days }) => {
                (-MAX_DATE_OFFSET_DAYS..=MAX_DATE_OFFSET_DAYS).contains(days)
            }
            Some(TemplateDate::Fixed { .. }) | None => true,
        })
    }
}
