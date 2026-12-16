//! [`read`](crate::read) and [`read_other_meridiem`](crate::read_other_meridiem),
//! as the browser calls them.
//!
//! The browser passes its own local wall-clock time as `now`
//! (`2026-11-06T10:00:00`), a pick (`start`, `end` or `span`) and an optional
//! default time (`09:00`). Each call returns a plain object, `{ outcome:
//! "read", start, end, repeat, assumed }` or `{ outcome: "unread", error }`, which
//! `apps/web/src/lib/core/natural-time/wasm-module.ts` types. A phrase that
//! can't be read is an outcome, not a throw; only a malformed `now`, pick or
//! default time throws.
//!
//! Only the wasm-bindgen glue lives here; the reader knows nothing of it.

use chrono::{NaiveDateTime, NaiveTime, Weekday};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::{Assumed, Error, Frequency, Moment, NthWeekday, Pick, Reading, Repeat, RepeatEnd};

/// Reads `phrase` at `now`, taking the part `pick` names.
///
/// # Errors
///
/// Throws when `now`, `pick` or `default_time` is malformed.
#[wasm_bindgen]
pub fn read(
    phrase: &str,
    now: &str,
    pick: &str,
    default_time: Option<String>,
) -> Result<JsValue, JsError> {
    let (now, pick, default_time) = inputs(now, pick, default_time.as_deref())?;
    outcome(crate::read(phrase, now, pick, default_time))
}

/// Reads `phrase` like [`read`], with a guessed am or pm the other way round.
///
/// # Errors
///
/// Throws when `now`, `pick` or `default_time` is malformed.
#[wasm_bindgen(js_name = readOtherMeridiem)]
pub fn read_other_meridiem(
    phrase: &str,
    now: &str,
    pick: &str,
    default_time: Option<String>,
) -> Result<JsValue, JsError> {
    let (now, pick, default_time) = inputs(now, pick, default_time.as_deref())?;
    outcome(crate::read_other_meridiem(phrase, now, pick, default_time))
}

fn inputs(
    now: &str,
    pick: &str,
    default_time: Option<&str>,
) -> Result<(NaiveDateTime, Pick, Option<NaiveTime>), JsError> {
    let now = NaiveDateTime::parse_from_str(now, "%Y-%m-%dT%H:%M:%S")?;
    let pick = match pick {
        "start" => Pick::Start,
        "end" => Pick::End,
        "span" => Pick::Span,
        other => return Err(JsError::new(&format!("unknown pick {other:?}"))),
    };
    let default_time = default_time
        .map(|time| NaiveTime::parse_from_str(time, "%H:%M"))
        .transpose()?;
    Ok((now, pick, default_time))
}

fn outcome(result: Result<Reading, Error>) -> Result<JsValue, JsError> {
    let outcome = match result {
        Ok(reading) => Outcome::Read {
            start: reading.start.into(),
            end: reading.end.map(Into::into),
            repeat: reading.repeat.map(Into::into),
            assumed: reading.assumed,
        },
        Err(error) => Outcome::Unread { error },
    };
    serde_wasm_bindgen::to_value(&outcome).map_err(|error| JsError::new(&error.to_string()))
}

#[derive(Serialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
enum Outcome {
    Read {
        start: MomentValue,
        end: Option<MomentValue>,
        repeat: Option<RepeatValue>,
        assumed: Assumed,
    },
    Unread {
        error: Error,
    },
}

/// A [`Moment`] as the browser reads it: a date (`2026-11-13`), a local wall
/// time (`2026-11-13T15:00:00`) or elapsed minutes. Its own type because
/// [`chrono::TimeDelta`] has no serde form and an internally tagged enum can't
/// hold a bare date.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum MomentValue {
    Day { date: String },
    At { local: String },
    After { minutes: i64 },
}

impl From<Moment> for MomentValue {
    fn from(moment: Moment) -> Self {
        match moment {
            Moment::Day(date) => Self::Day {
                date: date.format("%Y-%m-%d").to_string(),
            },
            Moment::At(at) => Self::At {
                local: at.format("%Y-%m-%dT%H:%M:%S").to_string(),
            },
            Moment::After(delta) => Self::After {
                minutes: delta.num_minutes(),
            },
        }
    }
}

/// A [`Repeat`] as the browser reads it. Its own type because chrono's
/// weekdays and dates have no serde form without a feature the wasm build
/// leaves out.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RepeatValue {
    frequency: Frequency,
    interval: u32,
    weekdays: Vec<WeekdayValue>,
    nth_weekday: Option<NthWeekdayValue>,
    ends: RepeatEndValue,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NthWeekdayValue {
    nth: i8,
    weekday: WeekdayValue,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum WeekdayValue {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

/// A [`RepeatEnd`]; a date is `2026-12-01`.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum RepeatEndValue {
    Never,
    After { count: u32 },
    On { date: String },
}

impl From<Repeat> for RepeatValue {
    fn from(repeat: Repeat) -> Self {
        Self {
            frequency: repeat.frequency,
            interval: repeat.interval,
            weekdays: repeat.weekdays.into_iter().map(Into::into).collect(),
            nth_weekday: repeat
                .nth_weekday
                .map(|NthWeekday { nth, weekday }| NthWeekdayValue {
                    nth,
                    weekday: weekday.into(),
                }),
            ends: match repeat.ends {
                RepeatEnd::Never => RepeatEndValue::Never,
                RepeatEnd::After(count) => RepeatEndValue::After { count },
                RepeatEnd::On(date) => RepeatEndValue::On {
                    date: date.format("%Y-%m-%d").to_string(),
                },
            },
        }
    }
}

impl From<Weekday> for WeekdayValue {
    fn from(weekday: Weekday) -> Self {
        match weekday {
            Weekday::Mon => Self::Mon,
            Weekday::Tue => Self::Tue,
            Weekday::Wed => Self::Wed,
            Weekday::Thu => Self::Thu,
            Weekday::Fri => Self::Fri,
            Weekday::Sat => Self::Sat,
            Weekday::Sun => Self::Sun,
        }
    }
}
