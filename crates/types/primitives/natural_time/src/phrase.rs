//! What a phrase says, before it is placed on the calendar: each side of a
//! range with its date and time, plus a length, an elapsed offset, or a repeat.
use chrono::{Datelike, NaiveDate, Weekday};

use crate::grammar::{Item, Quantity, When};
use crate::words::Unit;
use crate::{Error, Frequency};

/// Which occurrence of a weekday.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WeekRef {
    /// Bare or `this`: the next occurrence, today included.
    Upcoming,
    /// `next`: in the following Monday–Sunday week.
    Next,
    /// `last`: the most recent occurrence before today.
    Last,
    /// In the week this many weeks from the current one: `friday next week`.
    Week(i32),
}

/// The first or last day of a period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Period {
    Week,
    Month,
    Year,
}

/// A single day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DayRef {
    /// Days from today: `tomorrow`, `in 3 days`, `2 weeks ago`.
    Relative(i64),
    /// Calendar months from today: `in a month`.
    Months(i32),
    Weekday(Weekday, WeekRef),
    /// A month and day, with the year when written.
    Date {
        month: u32,
        day: u32,
        year: Option<i32>,
    },
    /// `the 12th`: the next such day of a month.
    DayOfMonth(u32),
    /// `end of next month`: an edge of the period this many periods away.
    Edge(Edge, Period, i32),
    /// `the first monday of december`: a weekday counted within a month.
    Nth {
        nth: i8,
        weekday: Weekday,
        month: MonthRef,
    },
}

/// Which month a counted weekday is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MonthRef {
    /// The next one that still has it ahead: `the first monday`.
    Upcoming,
    /// `of december`, with the year when written.
    Named { month: u32, year: Option<i32> },
    /// `of next month`: this many months from the current one.
    Relative(i32),
}

/// A set of weekdays, one bit each from Monday.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Days(u8);

impl Days {
    pub(crate) const WEEKDAYS: Self = Self(0b001_1111);
    pub(crate) const WEEKEND: Self = Self(0b110_0000);

    pub(crate) fn of(day: Weekday) -> Self {
        Self(1 << day.num_days_from_monday())
    }

    pub(crate) fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) fn contains(self, day: Weekday) -> bool {
        self.0 & Self::of(day).0 != 0
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The days in the set, Monday first.
    pub(crate) fn iter(self) -> impl Iterator<Item = Weekday> {
        [
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
            Weekday::Sat,
            Weekday::Sun,
        ]
        .into_iter()
        .filter(move |day| self.contains(*day))
    }
}

/// How a phrase repeats, before its first occurrence is found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rule {
    pub(crate) frequency: Frequency,
    pub(crate) interval: u32,
    /// Weekly selectors: `every tue and thu`.
    pub(crate) days: Days,
    /// A monthly selector: `every first monday`.
    pub(crate) nth: Option<(i8, Weekday)>,
}

impl Rule {
    pub(crate) fn every(frequency: Frequency, interval: u32) -> Self {
        Self {
            frequency,
            interval,
            days: Days::default(),
            nth: None,
        }
    }

    /// Whether a repeat starting on `first` comes round once in every
    /// `unit`, so `weekly for 5 weeks` counts occurrences. `every other
    /// week for 4 weeks` and `weekdays for 2 weeks` don't, and neither does
    /// `monthly on the 31st` or `every 5th monday` (months without one are
    /// skipped) or a February 29 each year: those end on a date instead.
    pub(crate) fn counts_in(self, unit: Unit, first: NaiveDate) -> bool {
        let once_a_unit = match (self.frequency, unit) {
            (Frequency::Daily, Unit::Day) | (Frequency::Weekly, Unit::Week) => true,
            // Most months have no fifth monday.
            (Frequency::Monthly, Unit::Month) => match self.nth {
                Some((nth, _)) => nth != 5,
                None => first.day() <= 28,
            },
            (Frequency::Yearly, Unit::Year) => !(first.month() == 2 && first.day() == 29),
            _ => false,
        };
        once_a_unit && self.interval == 1 && self.days.iter().nth(1).is_none()
    }
}

/// When a repeat stops, as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ending {
    /// `5 times`, `weekly for 5 weeks`.
    Count(u32),
    /// `until dec 1`, with a weekday the date must fall on.
    Until(Side),
    /// `daily for 1 week 2 days`: this many days from the first occurrence.
    For(i64),
    /// `weekly for 5 weeks`, `daily for 2 months`: this many days, weeks,
    /// months or years, counted as occurrences when the repeat comes round
    /// once in each.
    Lasting { count: u32, unit: Unit },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Repeat {
    pub(crate) rule: Rule,
    pub(crate) ending: Option<Ending>,
}

/// A run of days, counted in periods from the current one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Span {
    Week(i32),
    Weekend(i32),
    Month(i32),
    NamedMonth { month: u32, year: Option<i32> },
    Year(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DateRef {
    Day(DayRef),
    Span(Span),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Meridiem {
    Am,
    Pm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Daypart {
    Morning,
    Noon,
    Afternoon,
    EndOfDay,
    Evening,
    Night,
    Midnight,
}

/// A written clock time, before am/pm is settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Clock {
    pub(crate) hour: u32,
    pub(crate) minute: u32,
    pub(crate) meridiem: Option<Meridiem>,
    /// Written as a 24-hour time: with a leading zero, as hour 0, or 13 and up.
    pub(crate) exact: bool,
    /// A lone number, which a range may read as a day of the month instead.
    pub(crate) bare: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Time {
    pub(crate) clock: Option<Clock>,
    pub(crate) daypart: Option<Daypart>,
}

/// How long an event lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Length {
    Minutes(i64),
    Days(i64),
}

/// One side of a range, or the whole phrase when it has no range.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Side {
    pub(crate) date: Option<DateRef>,
    /// A weekday written beside a date, which the date must fall on.
    pub(crate) weekday: Option<Weekday>,
    pub(crate) time: Option<Time>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Phrase {
    pub(crate) start: Side,
    pub(crate) end: Option<Side>,
    pub(crate) length: Option<Length>,
    /// Elapsed minutes from now: `in 2 hours`.
    pub(crate) offset: Option<i64>,
    pub(crate) repeat: Option<Repeat>,
}

impl Phrase {
    /// Combines items written in any order into the sides of a range.
    pub(crate) fn from_items(items: &[Item]) -> Result<Self, Error> {
        if items.contains(&Item::Unsupported) {
            return Err(Error::UnsupportedRepeat);
        }
        let repeats = items.iter().any(|item| matches!(item, Item::Repeat(_)));
        // "repeating friday" says it repeats, but not how often.
        if !repeats && items.contains(&Item::RepeatWord) {
            return Err(Error::UnsupportedRepeat);
        }
        let forever = items.contains(&Item::Forever);
        if !repeats && forever {
            return Err(Error::Conflict);
        }
        let mut items: Vec<Item> = items
            .iter()
            .copied()
            .filter(|item| !matches!(item, Item::RepeatWord | Item::Forever))
            .collect();
        // A leading "until" or "to" only introduces the date. Before a
        // repeat ("until dec 1 every friday") it would end the repeat,
        // which isn't read.
        if items.first() == Some(&Item::To) {
            if repeats {
                return Err(Error::Conflict);
            }
            items.remove(0);
        }
        // The ending comes off first, so the days it names aren't taken as
        // the repeat's: "weekly until friday".
        let ending = if repeats {
            take_until(&mut items)?
        } else {
            None
        };
        let mut repeat = take_repeat(&mut items)?;
        if let Some(repeat) = &mut repeat {
            repeat.ending = ending;
        }

        let mut sides = items.split(|item| *item == Item::To);
        let first = sides.next().unwrap_or_default();
        let second = sides.next();
        if sides.next().is_some() {
            return Err(Error::Conflict);
        }

        let mut phrase = Self {
            start: Side::default(),
            end: None,
            length: None,
            offset: None,
            repeat,
        };
        let mut quantity = None;
        for item in first {
            match *item {
                Item::Lasting { length, count } => phrase.lasting(length, count)?,
                Item::Count(count) => phrase.end_repeat(Ending::Count(count))?,
                Item::Offset(minutes) if phrase.offset.is_none() => phrase.offset = Some(minutes),
                Item::Quantity(found) if quantity.is_none() => quantity = Some(found),
                item => phrase.start.add(item)?,
            }
        }
        if let Some(items) = second {
            let mut end = Side::default();
            for item in items {
                match *item {
                    // "3-5pm 2 days": the quantity belongs to the whole range.
                    Item::Quantity(found) if quantity.is_none() => quantity = Some(found),
                    // "every tuesday 2-3pm 5 times": the repeat's ending.
                    Item::Count(count) => phrase.end_repeat(Ending::Count(count))?,
                    Item::Lasting { length, count } if phrase.repeat.is_some() => {
                        phrase.lasting(length, count)?;
                    }
                    item => end.add(item)?,
                }
            }
            phrase.end = Some(end);
        }
        if let Some(quantity) = quantity {
            phrase.place(quantity)?;
        }
        phrase.settle_range()?;
        if forever && phrase.repeat.is_some_and(|repeat| repeat.ending.is_some()) {
            return Err(Error::Conflict);
        }

        let has_start = phrase.start.date.is_some() || phrase.start.time.is_some();
        match (phrase.offset, phrase.repeat) {
            (Some(_), _) if has_start || phrase.end.is_some() || phrase.repeat.is_some() => {
                Err(Error::Conflict)
            }
            (None, None) if !has_start => Err(Error::Unrecognized),
            _ => Ok(phrase),
        }
    }

    /// A quantity alone says when if nothing else does: `2 days` is in two
    /// days, `2 hours` two hours from now. Beside a date on either side of a
    /// range, or an hour count beside a time, it says how long: `next monday
    /// 2 days`, `3pm 2 hours`.
    /// Weeks beside a weekday (`friday 2 weeks`) would mean that weekday
    /// weeks out, which isn't read.
    /// Beside a repeat, a count of minutes or hours is how long each
    /// occurrence lasts (`every thu 2pm 1h`); days or weeks (`weekly 5
    /// weeks`) could also be how long the repeat runs, so they aren't read.
    fn place(&mut self, quantity: Quantity) -> Result<(), Error> {
        if self.repeat.is_some() {
            // Only minutes and hours are elapsed time; `1 day 1 hour` isn't.
            let hours_only = matches!(quantity.when, Some(When::Offset(_)));
            return match (quantity.length, self.length) {
                (Some(length @ Length::Minutes(_)), None) if hours_only => {
                    self.length = Some(length);
                    Ok(())
                }
                _ => Err(Error::Conflict),
            };
        }
        let says_when = self.start.date.is_some() || self.start.time.is_some();
        let on_weekday = matches!(self.start.date, Some(DateRef::Day(DayRef::Weekday(..))));
        let dated =
            self.start.date.is_some() || self.end.as_ref().is_some_and(|end| end.date.is_some());
        match quantity.when {
            Some(When::Day(day)) if !dated => self.start.add(Item::Day(day)),
            Some(When::Offset(minutes)) if !says_when && self.offset.is_none() => {
                self.offset = Some(minutes);
                Ok(())
            }
            _ if quantity.weeks && on_weekday => Err(Error::Conflict),
            _ => match (quantity.length, self.length) {
                (Some(length), None) => {
                    self.length = Some(length);
                    Ok(())
                }
                _ => Err(Error::Conflict),
            },
        }
    }

    /// `for 45 minutes` is how long an event lasts; with a repeat, `for 10
    /// weeks` is how long the repeat runs. Without a repeat, months and
    /// years (`for 6 months`) aren't a length.
    fn lasting(&mut self, length: Option<Length>, count: Option<(u32, Unit)>) -> Result<(), Error> {
        match (self.repeat, length, count) {
            (
                Some(_),
                _,
                Some((count, unit @ (Unit::Day | Unit::Week | Unit::Month | Unit::Year))),
            ) => self.end_repeat(Ending::Lasting { count, unit }),
            (Some(_), Some(Length::Days(days)), _) => self.end_repeat(Ending::For(days)),
            (None, None, _) => Err(Error::Unrecognized),
            (_, Some(length), _) if self.length.is_none() => {
                self.length = Some(length);
                Ok(())
            }
            _ => Err(Error::Conflict),
        }
    }

    fn end_repeat(&mut self, ending: Ending) -> Result<(), Error> {
        match &mut self.repeat {
            Some(Repeat {
                ending: slot @ None,
                ..
            }) => {
                *slot = Some(ending);
                Ok(())
            }
            _ => Err(Error::Conflict),
        }
    }

    /// Lets each side of a range borrow what only the other side wrote.
    fn settle_range(&mut self) -> Result<(), Error> {
        let Some(end) = &mut self.end else {
            return Ok(());
        };
        if self.length.is_some() {
            return Err(Error::Conflict);
        }
        // "nov 5-7", "5-7 nov", "nov 5th-7th": a lone number on one side is a
        // day in the other side's month.
        if let (Some((month, year)), Some(day)) = (month_of(&self.start), lone_day(end)) {
            end.date = Some(DateRef::Day(DayRef::Date { month, day, year }));
            end.time = None;
        } else if let (Some(day), Some((month, year))) = (lone_day(&self.start), month_of(end)) {
            self.start.date = Some(DateRef::Day(DayRef::Date { month, day, year }));
            self.start.time = None;
        }
        // "2 to 3pm friday": a date written after a time range covers both.
        // A repeat's own days place the start, so "every friday 5pm to
        // sunday 6pm" ends on the Sunday after.
        let repeat_placed = self
            .repeat
            .is_some_and(|repeat| !repeat.rule.days.is_empty() || repeat.rule.nth.is_some());
        let end_weekday = matches!(end.date, Some(DateRef::Day(DayRef::Weekday(..))));
        if self.start.date.is_none()
            && self.start.time.is_some()
            && end.time.is_some()
            && !(repeat_placed && end_weekday)
        {
            self.start.date = end.date.take();
            self.start.weekday = end.weekday.take();
        }
        if end.date.is_none() && end.time.is_none() {
            return Err(Error::Unrecognized);
        }
        Ok(())
    }
}

impl Side {
    fn add(&mut self, item: Item) -> Result<(), Error> {
        match item {
            Item::Day(day) => self.set_date(DateRef::Day(day)),
            Item::Span(span) => self.set_date(DateRef::Span(span)),
            Item::Clock(clock) => {
                let time = self.time.get_or_insert_default();
                match time.clock.replace(clock) {
                    None => Ok(()),
                    Some(_) => Err(Error::Conflict),
                }
            }
            Item::Daypart(part) => {
                let time = self.time.get_or_insert_default();
                match time.daypart.replace(part) {
                    None => Ok(()),
                    Some(_) => Err(Error::Conflict),
                }
            }
            Item::Nth(nth, weekday) => self.set_date(DateRef::Day(DayRef::Nth {
                nth,
                weekday,
                month: MonthRef::Upcoming,
            })),
            Item::Lasting { .. }
            | Item::Offset(_)
            | Item::Quantity(_)
            | Item::To
            | Item::Repeat(_)
            | Item::DayList(_)
            | Item::Count(_)
            | Item::Unsupported
            | Item::RepeatWord
            | Item::Forever => Err(Error::Conflict),
        }
    }

    fn set_date(&mut self, date: DateRef) -> Result<(), Error> {
        use DateRef::{Day, Span as Run};
        self.date = Some(match (self.date, date) {
            (None, date) => date,
            // "friday next week", "next week on friday"
            (Some(Day(DayRef::Weekday(day, WeekRef::Upcoming))), Run(Span::Week(weeks)))
            | (Some(Run(Span::Week(weeks))), Day(DayRef::Weekday(day, WeekRef::Upcoming))) => {
                Day(DayRef::Weekday(day, WeekRef::Week(weeks)))
            }
            // "the first monday of december", "the last friday of next month"
            (
                Some(Day(DayRef::Nth {
                    nth,
                    weekday,
                    month: MonthRef::Upcoming,
                })),
                Run(month @ (Span::NamedMonth { .. } | Span::Month(_))),
            )
            | (
                Some(Run(month @ (Span::NamedMonth { .. } | Span::Month(_)))),
                Day(DayRef::Nth {
                    nth,
                    weekday,
                    month: MonthRef::Upcoming,
                }),
            ) => Day(DayRef::Nth {
                nth,
                weekday,
                month: match month {
                    Span::NamedMonth { month, year } => MonthRef::Named { month, year },
                    Span::Month(months) => MonthRef::Relative(months),
                    Span::Week(_) | Span::Weekend(_) | Span::Year(_) => MonthRef::Upcoming,
                },
            }),
            // "friday november 13": the date must fall on that weekday.
            (Some(Day(DayRef::Weekday(day, WeekRef::Upcoming))), Day(other))
                if self.weekday.is_none() =>
            {
                self.weekday = Some(day);
                Day(other)
            }
            (Some(Day(other)), Day(DayRef::Weekday(day, WeekRef::Upcoming)))
                if self.weekday.is_none() =>
            {
                self.weekday = Some(day);
                Day(other)
            }
            _ => return Err(Error::Conflict),
        });
        Ok(())
    }
}

/// The month of a side that is only a month and day.
fn month_of(side: &Side) -> Option<(u32, Option<i32>)> {
    match (side.date, side.time) {
        (Some(DateRef::Day(DayRef::Date { month, year, .. })), None) => Some((month, year)),
        _ => None,
    }
}

/// A side that is only a day of the month, or a lone number that could be one.
fn lone_day(side: &Side) -> Option<u32> {
    match (side.date, side.time, side.weekday) {
        (Some(DateRef::Day(DayRef::DayOfMonth(day))), None, None) => Some(day),
        (
            None,
            Some(Time {
                clock: Some(Clock {
                    hour, bare: true, ..
                }),
                daypart: None,
            }),
            None,
        ) if (1..=31).contains(&hour) => Some(hour),
        _ => None,
    }
}

/// Takes the phrase's repeat out of `items`, folding in the days written
/// beside it: `weekly on tue and thu`, `monthly on the last friday`.
fn take_repeat(items: &mut Vec<Item>) -> Result<Option<Repeat>, Error> {
    let mut rules = items.iter().filter_map(|item| match item {
        Item::Repeat(rule) => Some(*rule),
        _ => None,
    });
    let weekly_open = |rule: Rule| {
        rule.frequency == Frequency::Weekly && rule.days.is_empty() && rule.nth.is_none()
    };
    // Days that repeat weekly on their own: `mondays`, `weekdays`.
    let weekly_days = |rule: Rule| {
        rule.frequency == Frequency::Weekly && rule.interval == 1 && !rule.days.is_empty()
    };
    let mut rule = match (rules.next(), rules.next(), rules.next()) {
        // A list of days only reads as a repeat's days.
        (None, ..) if items.iter().any(|item| matches!(item, Item::DayList(_))) => {
            return Err(Error::Conflict);
        }
        (None, ..) => return Ok(None),
        (Some(rule), None, _) => rule,
        // "every other week on mondays": the days the open repeat falls on.
        (Some(open), Some(days), None) | (Some(days), Some(open), None)
            if weekly_open(open) && weekly_days(days) =>
        {
            Rule {
                days: days.days,
                ..open
            }
        }
        _ => return Err(Error::Conflict),
    };
    let monthly_open = |rule: Rule| {
        rule.frequency == Frequency::Monthly && rule.days.is_empty() && rule.nth.is_none()
    };
    // Once a range's start names a date, a day after its `to` is the
    // range's end ("weekly on nov 6 5pm to sunday 6pm"), not the repeat's.
    let ends_range = items.iter().position(|item| *item == Item::To).map(|to| {
        let dated_start = items
            .iter()
            .take(to)
            .any(|item| matches!(item, Item::Day(_) | Item::Span(_) | Item::Nth(..)));
        (to, dated_start)
    });
    let mut folded = Vec::with_capacity(items.len());
    for (at, item) in std::mem::take(items).into_iter().enumerate() {
        let selects = !ends_range.is_some_and(|(to, ends)| ends && at > to);
        match item {
            Item::Repeat(_) => {}
            Item::DayList(days) if selects && weekly_open(rule) => rule.days = days,
            Item::Day(DayRef::Weekday(day, WeekRef::Upcoming)) if selects && weekly_open(rule) => {
                rule.days = Days::of(day);
            }
            Item::Nth(nth, weekday) if selects && monthly_open(rule) => {
                rule.nth = Some((nth, weekday));
            }
            Item::Day(DayRef::Weekday(weekday, WeekRef::Last)) if selects && monthly_open(rule) => {
                rule.nth = Some((-1, weekday));
            }
            Item::DayList(_) => return Err(Error::Conflict),
            item => folded.push(item),
        }
    }
    *items = folded;
    Ok(Some(Repeat { rule, ending: None }))
}

/// `every tuesday 2-3pm until dec 15`: a date after the last separator ends
/// the repeat rather than the event.
fn take_until(items: &mut Vec<Item>) -> Result<Option<Ending>, Error> {
    let Some(at) = items.iter().rposition(|item| *item == Item::To) else {
        return Ok(None);
    };
    let after = items.get(at + 1..).unwrap_or_default();
    let dates_only = !after.is_empty()
        && after
            .iter()
            .all(|item| matches!(item, Item::Day(_) | Item::Span(_) | Item::Nth(..)));
    // "9am-5pm every 15th": a range written before the repeat, not its end.
    let ranged = items
        .iter()
        .take(at)
        .any(|item| !matches!(item, Item::Repeat(_)));
    if ranged && after.iter().any(|item| matches!(item, Item::Repeat(_))) {
        return Ok(None);
    }
    if !dates_only {
        // "every tuesday at 9am until dec 1 at 5pm": an ending with a time
        // of day, which a repeat's end can't hold. A weekday with a time
        // ("every friday 5pm to sunday 6pm") still ends the occurrence.
        let dated = after.iter().any(|item| match item {
            Item::Span(_) | Item::Nth(..) => true,
            Item::Day(day) => !matches!(day, DayRef::Weekday(..)),
            _ => false,
        });
        return if dated {
            Err(Error::Conflict)
        } else {
            Ok(None)
        };
    }
    let mut until = Side::default();
    for item in items.split_off(at + 1) {
        until.add(item)?;
    }
    items.truncate(at);
    Ok(until.date.is_some().then_some(Ending::Until(until)))
}
