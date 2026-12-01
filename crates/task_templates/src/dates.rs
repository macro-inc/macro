//! Additive date defaults shared by task and initiative templates.
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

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
