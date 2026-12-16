//! Repeats: `every other tuesday`, `monthly on the 15th`, `5 times`, and the
//! counted weekdays and day lists that only a repeat or a month reads.
use chrono::Weekday;
use nom::{
    Parser,
    branch::alt,
    character::complete::char,
    combinator::{map, map_opt, not, opt, peek, recognize, value, verify},
    multi::many0,
    sequence::{preceded, terminated},
};

use super::{
    Item, Res, boundary, date, day_number, digits, kw, kws, month_name, one, ordinal_day, quantity,
    relation, sp, spaced, suffix, word,
};
use crate::Frequency;
use crate::phrase::{DayRef, Days, Rule};
use crate::words::{self, Unit};

fn rule(frequency: Frequency, interval: u32) -> Item {
    Item::Repeat(Rule::every(frequency, interval))
}

fn days_rule(days: Days) -> Item {
    Item::Repeat(Rule {
        days,
        ..Rule::every(Frequency::Weekly, 1)
    })
}

/// A repeat: `every ...`, `daily`, `once a week`, `tuesdays and thursdays`.
pub(super) fn repeat(i: &str) -> Res<'_, Vec<Item>> {
    alt((
        one(unsupported_repeat),
        one(repeat_marker),
        every,
        one(repeat_word),
        one(plural_days),
    ))
    .parse(i)
}

/// `repeating`, `forever`: words that only say a repeat is meant, or that
/// it never ends. A phrase with them and no repeat isn't read as a date.
fn repeat_marker(i: &str) -> Res<'_, Item> {
    alt((
        value(
            Item::RepeatWord,
            kws(&["repeat", "repeats", "repeating", "recurring", "recurs"]),
        ),
        value(Item::Forever, kws(&["forever", "indefinitely"])),
    ))
    .parse(i)
}

/// `hourly`, `every 30 minutes`, `twice a week`: nothing a calendar repeat holds.
fn unsupported_repeat(i: &str) -> Res<'_, Item> {
    value(
        Item::Unsupported,
        alt((
            kws(&[
                "hourly",
                "bimonthly",
                "semimonthly",
                "biannually",
                "semiannually",
            ]),
            recognize((
                kws(&["every", "each"]),
                sp,
                opt(spaced(interval)),
                kws(&[
                    "hour", "hours", "hr", "hrs", "minute", "minutes", "min", "mins",
                ]),
            )),
            // "every 4th thursday of november": a counted weekday once a
            // year, which a repeat can't hold.
            recognize((
                kws(&["every", "each"]),
                sp,
                nth_day,
                sp,
                kws(&["of", "in"]),
                sp,
                month_name,
            )),
            // "every 30min", "every 2 h": any spelling a length takes.
            recognize((
                kws(&["every", "each"]),
                sp,
                verify(quantity, |quantity: &[(f64, Unit)]| {
                    quantity
                        .iter()
                        .all(|(_, unit)| matches!(unit, Unit::Minute | Unit::Hour))
                }),
            )),
            recognize((
                alt((
                    kws(&["twice", "thrice"]),
                    recognize((count_number, sp, kw("times"))),
                )),
                sp,
                kws(&["a", "an", "per"]),
                sp,
                kws(&["day", "week", "month", "year"]),
            )),
        )),
    )
    .parse(i)
}

/// `daily`, `biweekly`, `quarterly`, `once a month`, `weekdays`.
fn repeat_word(i: &str) -> Res<'_, Item> {
    alt((
        value(
            rule(Frequency::Daily, 1),
            kws(&["daily", "everyday", "nightly"]),
        ),
        value(rule(Frequency::Weekly, 1), kw("weekly")),
        value(
            rule(Frequency::Weekly, 2),
            kws(&["biweekly", "fortnightly"]),
        ),
        value(rule(Frequency::Monthly, 1), kw("monthly")),
        value(rule(Frequency::Monthly, 3), kw("quarterly")),
        value(rule(Frequency::Yearly, 1), kws(&["yearly", "annually"])),
        value(days_rule(Days::WEEKDAYS), kw("weekdays")),
        value(days_rule(Days::WEEKEND), kw("weekends")),
        map(
            preceded(
                (kw("once"), sp, kws(&["a", "an", "per"]), sp),
                frequency_unit,
            ),
            |frequency| rule(frequency, 1),
        ),
    ))
    .parse(i)
}

fn frequency_unit(i: &str) -> Res<'_, Frequency> {
    alt((
        value(Frequency::Daily, kws(&["day", "days"])),
        value(Frequency::Weekly, kws(&["week", "weeks", "wk", "wks"])),
        value(Frequency::Monthly, kws(&["month", "months", "mo", "mos"])),
        value(Frequency::Yearly, kws(&["year", "years", "yr", "yrs"])),
    ))
    .parse(i)
}

/// A count written as digits or a word: `3`, `three`.
fn count_number(i: &str) -> Res<'_, u32> {
    alt((
        map(
            verify(terminated(digits, boundary), |(n, _)| *n >= 1),
            |(n, _)| n,
        ),
        map_opt(word, |w| words::count(w).filter(|n| *n >= 1)),
    ))
    .parse(i)
}

/// How many units apart a repeat comes round: `other`, `2`, `two`, `third`.
fn interval(i: &str) -> Res<'_, u32> {
    alt((
        value(2, kw("other")),
        map(
            verify(terminated(digits, (opt(suffix), boundary)), |(n, _)| {
                *n >= 1
            }),
            |(n, _)| n,
        ),
        map_opt(word, |w| words::count(w).filter(|n| *n >= 1)),
        map_opt(word, words::ordinal),
    ))
    .parse(i)
}

/// `every day`, `every other week`, `every tue and thu`, `every first monday`,
/// `every 15th`, `every dec 25`, `every morning`.
fn every(i: &str) -> Res<'_, Vec<Item>> {
    preceded(
        (kws(&["every", "each"]), sp),
        alt((
            // "every first monday", "every last friday of the month"
            map(terminated(nth_day, opt(month_tail)), |(nth, weekday)| {
                vec![Item::Repeat(Rule {
                    nth: Some((nth, weekday)),
                    ..Rule::every(Frequency::Monthly, 1)
                })]
            }),
            // "every 4th of july", "every 25 dec": before an interval, so
            // "every 25 dec 9" isn't December 9 every 25 years.
            map_opt(
                (day_number, sp, opt(spaced(kw("of"))), month_name),
                |(day, _, _, month)| {
                    Some(vec![rule(Frequency::Yearly, 1), date(month, day, None)?])
                },
            ),
            map(
                (opt(spaced(interval)), every_unit),
                |(interval, mut items)| {
                    for item in &mut items {
                        if let Item::Repeat(rule) = item {
                            rule.interval = interval.unwrap_or(1);
                        }
                    }
                    items
                },
            ),
            // "every 15th", "every 1st of the month"
            map(terminated(ordinal_day, opt(month_tail)), |day| {
                vec![
                    rule(Frequency::Monthly, 1),
                    Item::Day(DayRef::DayOfMonth(day)),
                ]
            }),
        )),
    )
    .parse(i)
}

/// What follows `every` and an interval. A day of the month comes after
/// the interval branch in [`every`], so `every 15th at 9am` doesn't read
/// `15th` as an interval.
fn every_unit(i: &str) -> Res<'_, Vec<Item>> {
    alt((
        map(frequency_unit, |frequency| vec![rule(frequency, 1)]),
        value(
            vec![days_rule(Days::WEEKDAYS)],
            kws(&["weekday", "weekdays"]),
        ),
        value(
            vec![days_rule(Days::WEEKEND)],
            kws(&["weekend", "weekends"]),
        ),
        map(day_range, |days| vec![days_rule(days)]),
        map(day_names, |(days, _)| vec![days_rule(days)]),
        map(map_opt(word, words::daypart), |part| {
            vec![rule(Frequency::Daily, 1), Item::Daypart(part)]
        }),
        map_opt((month_name, sp, day_number), |(month, _, day)| {
            Some(vec![rule(Frequency::Yearly, 1), date(month, day, None)?])
        }),
    ))
    .parse(i)
}

/// A weekday name, and whether it was written in the plural.
fn day_name(i: &str) -> Res<'_, (Weekday, bool)> {
    map_opt(word, |w| {
        words::plural_weekday(w)
            .map(|day| (day, true))
            .or_else(|| words::weekday(w).map(|day| (day, false)))
    })
    .parse(i)
}

/// `mon wed and fri`, `tue/thu`, `tuesdays or thursdays`: the days, and
/// whether any was plural.
/// `mon-fri`, `friday to monday`: every day from one weekday to the other.
fn day_range(i: &str) -> Res<'_, Days> {
    map(
        (
            day_name,
            alt((
                recognize((opt(sp), char('-'), opt(sp))),
                recognize((sp, kws(&["to", "through", "thru"]), sp)),
            )),
            // "every tuesday through fri nov 13" ends on a date.
            terminated(
                day_name,
                not(peek((sp, alt((super::numeric_date, super::named_date))))),
            ),
        ),
        |((from, _), _, (to, _))| {
            let mut days = Days::of(from);
            let mut day = from;
            while day != to {
                day = day.succ();
                days = days.with(Days::of(day));
            }
            days
        },
    )
    .parse(i)
}

fn day_names(i: &str) -> Res<'_, (Days, bool)> {
    let separator = (
        opt(sp),
        opt(char('/')),
        opt(sp),
        opt(spaced(kws(&["and", "or"]))),
    );
    map(
        (day_name, many0(preceded(separator, day_name))),
        |(first, rest)| {
            std::iter::once(first)
                .chain(rest)
                .fold((Days::default(), false), |(days, plural), (day, is)| {
                    (days.with(Days::of(day)), plural || is)
                })
        },
    )
    .parse(i)
}

/// `tuesdays`, `mondays and wednesdays`: a plural day repeats weekly.
fn plural_days(i: &str) -> Res<'_, Item> {
    map_opt(day_names, |(days, plural)| plural.then(|| days_rule(days))).parse(i)
}

/// `mon wed and fri`: two or more days, which only a repeat reads.
pub(super) fn day_list(i: &str) -> Res<'_, Item> {
    map_opt(day_names, |(days, _)| {
        (days.iter().count() >= 2).then_some(Item::DayList(days))
    })
    .parse(i)
}

/// `first`, `2nd`, `last`: a weekday's place within its month.
fn nth(i: &str) -> Res<'_, i8> {
    alt((
        value(1, kws(&["first", "1st"])),
        value(2, kws(&["second", "2nd"])),
        value(3, kws(&["third", "3rd"])),
        value(4, kws(&["fourth", "4th"])),
        value(5, kws(&["fifth", "5th"])),
        value(-1, kw("last")),
    ))
    .parse(i)
}

/// `of the month`, `of every month`, `in each month` after a counted weekday.
fn month_tail(i: &str) -> Res<'_, ()> {
    value(
        (),
        (
            sp,
            kws(&["of", "in"]),
            sp,
            opt(spaced(kws(&["the", "this", "every", "each"]))),
            kws(&["month", "mo"]),
            boundary,
        ),
    )
    .parse(i)
}

fn nth_day(i: &str) -> Res<'_, (i8, Weekday)> {
    map((nth, sp, map_opt(word, words::weekday)), |(nth, _, day)| {
        (nth, day)
    })
    .parse(i)
}

/// `the first monday`, `2nd tuesday of the month`, `last friday of december`.
/// "last friday" alone is the most recent Friday, and "last friday in the
/// morning" is too, so a counted last needs its month written.
/// `of the month` is the next month that still has the day ahead; `of this
/// month` is left for [`period`](super::period) to read as this month.
pub(super) fn nth_weekday(i: &str) -> Res<'_, Item> {
    let of_month = (
        sp,
        kws(&["of", "in"]),
        sp,
        opt(spaced(alt((
            kws(&["the", "every", "each"]),
            recognize(relation),
        )))),
        alt((recognize(month_name), kws(&["month", "mo"]))),
        boundary,
    );
    let the_month = (
        sp,
        kws(&["of", "in"]),
        sp,
        opt(spaced(kw("the"))),
        kws(&["month", "mo"]),
        boundary,
    );
    map(
        preceded(
            opt(spaced(kw("the"))),
            alt((
                terminated(verify(nth_day, |(nth, _)| *nth == -1), peek(of_month)),
                verify(nth_day, |(nth, _)| *nth != -1),
            )),
        ),
        |(nth, day)| Item::Nth(nth, day),
    )
    .and(opt(the_month))
    .map(|(item, _)| item)
    .parse(i)
}

/// `5 times`, `for 10 occurrences`.
pub(super) fn count(i: &str) -> Res<'_, Item> {
    map(
        preceded(
            opt(spaced(kw("for"))),
            terminated(
                count_number,
                (sp, kws(&["times", "occurrences", "occurences", "sessions"])),
            ),
        ),
        Item::Count,
    )
    .parse(i)
}
