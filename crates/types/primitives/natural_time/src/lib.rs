//! Reads English date and time phrases, such as "next friday at 3",
//! "end of month", "in 2 hours" or "nov 5-7", into calendar dates, with no
//! model or network.
//!
//! [`read`] takes the phrase, the reader's local wall-clock time, which part
//! of a longer phrase to [`Pick`], and an optional time for dates written
//! without one. Callers turn the result into an instant in their own time
//! zone, so the crate carries no time zone database and builds for the
//! browser.
//!
//! # How phrases are read
//!
//! - Weeks run Monday to Sunday. A bare or `this` weekday is its next
//!   occurrence, today included. `next friday` is the Friday of next week;
//!   `last friday` is the most recent Friday before today.
//! - A week, weekend, month or year is a range. [`Pick::End`] takes its end:
//!   a week's Friday (its Sunday once that Friday has passed), a weekend's
//!   Sunday, a month's or year's last day. [`Pick::Start`] and [`Pick::Span`]
//!   take its start, or today when the range has already begun.
//! - A month and day without a year is this year's, unless it passed more
//!   than a month ago; then it is next year's. `the 12th` is the next 12th.
//! - Numeric dates are month first: `11/12` is November 12.
//! - A time without am/pm guesses business hours: 1–7 is pm, 8–11 am and 12
//!   noon. In a range, the side that says am or pm settles the other, so
//!   `2-3pm` is 2pm to 3pm. [`read_other_meridiem`] reads a guessed hour in
//!   the other half of the day, for callers that offer both.
//! - Parts of the day: morning 9am, noon and lunch 12pm, afternoon 1pm, end
//!   of day 5pm, evening 6pm, night and tonight 8pm. Midnight ends its day.
//! - A time alone, or on a bare weekday, that has already passed today moves
//!   to its next occurrence.
//! - A date with no time is at the caller's default time when one is given,
//!   and otherwise a whole day.
//! - A time range that ends earlier than it starts runs past midnight
//!   (`10pm-1am`); one that ends when it starts (`3pm-3pm`) isn't read.
//! - A range end or a length (`for 45 min`) is kept by [`Pick::Span`];
//!   [`Pick::End`] takes the end and [`Pick::Start`] the start. `in 2 hours`
//!   is elapsed time from now, so `in 2 hours for 30 min` ends 150 minutes
//!   from now.
//! - A quantity with neither `in` nor `for` says when if nothing else in
//!   the phrase does: `2 days` is in two days, `2 hours` two hours from now.
//!   Beside a date, or an hour count beside a time, it says how long:
//!   `next monday 2 days`, `3pm 2 hours`. One counted from something else
//!   (`2 days before friday`, `2 days from monday`, `2 weeks after next`),
//!   weeks beside a weekday (`friday 2 weeks`), and hours after `at`
//!   (`at 9 h`) aren't read.
//! - Names of days, months, units and relations (`next`, `last`) may be cut
//!   short down to a few letters (`mond`, `tomor`, `nex`, `hou`), and take
//!   common abbreviations (`thrs`, `tmrw`, `nxt`, `wk`) and typos: one in a
//!   name of six or seven letters (`fridya`), two from eight letters up
//!   (`thrsdy`). The closest name wins; a word that could be two isn't read.
//! - Filler such as `by`, `due`, `on`, `at` and `the` is ignored.
//! - A repeat reads as its first occurrence plus a [`Repeat`]:
//!   - how often: `daily`, `every other week`, `biweekly`, `quarterly`,
//!     `once a month`, `yearly`;
//!   - on which days: `every tue and thu`, `every mon-fri`, `mondays`,
//!     `weekdays`, `weekends`;
//!   - or on which weekday of the month: `every first monday`,
//!     `monthly on the last friday`, `every 2nd tuesday`;
//!   - or on which date: `monthly on the 15th`, `every year on dec 25`;
//!   - and until when: `until dec 1`, `for 10 weeks`, `for 6 months`,
//!     `5 times`. A length in the unit the repeat comes round once in
//!     (`weekly for 5 weeks`) counts occurrences; any other
//!     (`every other week for 4 weeks`, `weekdays for 2 weeks`) ends on a
//!     date. A monthly repeat skips months without its day, so on the 29th
//!     to 31st (or a yearly one on February 29) a length ends on a date
//!     too. Days named in the ending (`weekly until friday`) are the
//!     ending's, not the repeat's, and an ending with a time of day
//!     (`until dec 1 at 5pm`) isn't read.
//!
//!   The first occurrence is the first selected day on or after the start
//!   of the phrase's date (`starting next week`), or today, skipping today
//!   once its time has passed. A yearless date in a repeat is its next one
//!   (`every nov 5` on November 6 is next year's); one written with its
//!   year stays, and so does a yearless end the repeat hasn't reached
//!   (`daily starting dec 1 until the 15th` ends December 15). A repeat's
//!   end before its first occurrence isn't read.
//!   A repeat's `start` is its first occurrence's start for every
//!   [`Pick`]; [`Pick::Span`] adds its end.
//!   A bare count of minutes or hours beside a repeat is each occurrence's
//!   length (`every thu 2pm 1h`); one of days or weeks (`weekly 5 weeks`)
//!   isn't read, since it could also say how long the repeat runs.
//! - `every hour`, `twice a week`, `every 4th thursday of november` and
//!   other repeats a calendar can't hold
//!   aren't read, nor is a repeat word that doesn't say how often
//!   (`recurring friday`).
//! - A counted weekday is in the month written after it (`the last friday
//!   of next month`), or the next month that has it ahead (`the first
//!   monday`). `last friday` alone, `last friday in the morning` too, is
//!   the most recent Friday.
#![deny(missing_docs)]

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Weekday};

mod grammar;
mod phrase;
mod resolve;
mod words;

#[cfg(target_arch = "wasm32")]
pub mod wasm;

#[cfg(test)]
mod test;

/// Which part to read of a phrase that covers more than a moment: a week, a
/// month, or a range such as "2-3pm".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// The first day or time, as when a reminder shows up. A week or month
    /// that has already begun starts today.
    Start,
    /// The last day or time, as a due date. A week ends on its Friday, or on
    /// its Sunday once that Friday has passed; a weekend on its Sunday; a
    /// month or year on its last day.
    End,
    /// The start, and the end when the phrase writes one: a range such as
    /// "nov 12-14" or "2-3pm", or a length such as "for 45 min", as for a
    /// calendar event. A week or month alone gives only its start.
    Span,
}

/// A point a phrase names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// A whole day: a date with no time, or an all-day event.
    Day(NaiveDate),
    /// A local wall-clock time.
    At(NaiveDateTime),
    /// Elapsed time from now, as in "in 2 hours"; add it to the current
    /// instant rather than to the wall clock.
    After(TimeDelta),
}

/// Parts of a reading that were guessed rather than written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", derive(serde::Serialize))]
pub struct Assumed {
    /// am or pm was guessed from business hours.
    pub meridiem: bool,
    /// The year wasn't written, and the date is past or not in this year.
    pub year: bool,
    /// The time is the caller's default, because the phrase wrote none.
    pub time: bool,
}

/// Where a phrase lands on the calendar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// The date or time picked; for a repeat, its first occurrence.
    pub start: Moment,
    /// With [`Pick::Span`], the end the phrase writes as a range or a length.
    pub end: Option<Moment>,
    /// How the phrase repeats, if it does.
    pub repeat: Option<Repeat>,
    /// What was guessed.
    pub assumed: Assumed,
}

/// How often a repeat comes round, in units of [`Repeat::interval`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    target_arch = "wasm32",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub enum Frequency {
    /// Every day.
    Daily,
    /// Every week.
    Weekly,
    /// Every month.
    Monthly,
    /// Every year.
    Yearly,
}

/// A weekday counted within its month: the first Monday, the last Friday.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NthWeekday {
    /// 1 to 5 from the start of the month, or -1 for the last.
    pub nth: i8,
    /// The weekday counted.
    pub weekday: Weekday,
}

/// When a repeat stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatEnd {
    /// It doesn't.
    Never,
    /// After this many occurrences.
    After(u32),
    /// After the occurrence on or before this day.
    On(NaiveDate),
}

/// A repeat, in the shape a calendar's repeat setting holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeat {
    /// The unit it repeats in.
    pub frequency: Frequency,
    /// Every this many units: 2 for every other week.
    pub interval: u32,
    /// For a weekly repeat, the days it falls on, Monday first. Empty means
    /// the first occurrence's weekday.
    pub weekdays: Vec<Weekday>,
    /// For a monthly repeat, the weekday of the month it falls on. None
    /// means the first occurrence's day of the month.
    pub nth_weekday: Option<NthWeekday>,
    /// When it stops.
    pub ends: RepeatEnd,
}

/// Why a phrase couldn't be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[cfg_attr(
    target_arch = "wasm32",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub enum Error {
    /// The phrase isn't a date or time this can read.
    #[error("not a date or time this can read")]
    Unrecognized,
    /// A repeat a calendar can't hold, as in "every hour" or "twice a week".
    #[error("a calendar can't repeat that way")]
    UnsupportedRepeat,
    /// Two dates or two times where one belongs, as in "tomorrow friday 3pm 4pm".
    #[error("two dates or times where one belongs")]
    Conflict,
    /// No such day, as in "feb 30".
    #[error("no such date")]
    InvalidDate,
    /// No such time, as in "13pm" or "3:75".
    #[error("no such time")]
    InvalidTime,
    /// A weekday written beside a date it doesn't fall on.
    #[error("the weekday doesn't fall on that date")]
    WeekdayMismatch,
    /// A length in hours or minutes on a day with no start time.
    #[error("a length in hours or minutes needs a start time")]
    DurationWithoutTime,
    /// A range whose end comes before its start.
    #[error("the range ends before it starts")]
    EndBeforeStart,
    /// A date beyond what the calendar can represent.
    #[error("the date is out of range")]
    OutOfRange,
}

/// Reads `phrase` at `now`, the reader's local wall-clock time, taking the
/// part of it that `pick` names. A date written without a time is at
/// `default_time` when one is given, and otherwise a whole day.
pub fn read(
    phrase: &str,
    now: NaiveDateTime,
    pick: Pick,
    default_time: Option<NaiveTime>,
) -> Result<Reading, Error> {
    read_with(
        phrase,
        now,
        pick,
        default_time,
        resolve::Guess::BusinessHours,
    )
}

/// Reads `phrase` like [`read`], with a guessed am or pm the other way
/// round: `at 3` is 3am rather than 3pm, `at 9` 9pm rather than 9am, and
/// `at 12` midnight rather than noon. It reads the same as [`read`] when
/// nothing was guessed, so offer it only beside a reading whose
/// [`Assumed::meridiem`] is set.
pub fn read_other_meridiem(
    phrase: &str,
    now: NaiveDateTime,
    pick: Pick,
    default_time: Option<NaiveTime>,
) -> Result<Reading, Error> {
    read_with(phrase, now, pick, default_time, resolve::Guess::Opposite)
}

fn read_with(
    phrase: &str,
    now: NaiveDateTime,
    pick: Pick,
    default_time: Option<NaiveTime>,
    guess: resolve::Guess,
) -> Result<Reading, Error> {
    let items = grammar::items(&grammar::normalize(phrase))?;
    let phrase = phrase::Phrase::from_items(&items)?;
    resolve::resolve(&phrase, now, pick, default_time, guess)
}
