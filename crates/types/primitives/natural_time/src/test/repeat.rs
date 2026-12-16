//! Repeats, their endings, and counted weekdays of a month.
use super::{Caller, FRIDAY, check};

#[test]
fn repeats_by_day_and_week() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            ("daily", "2026-11-06 ↻ daily"),
            ("every day", "2026-11-06 ↻ daily"),
            ("everyday", "2026-11-06 ↻ daily"),
            ("each day", "2026-11-06 ↻ daily"),
            ("repeat daily", "2026-11-06 ↻ daily"),
            // 9am today has passed, so the first is tomorrow's.
            ("every day at 9am", "2026-11-07 09:00 ↻ daily"),
            ("every morning", "2026-11-07 09:00 ↻ daily"),
            ("every evening", "2026-11-06 18:00 ↻ daily"),
            ("every night at 11", "2026-11-06 23:00 ↻ daily"),
            ("nightly at 10pm", "2026-11-06 22:00 ↻ daily"),
            ("every other day", "2026-11-06 ↻ daily/2"),
            ("every 3 days", "2026-11-06 ↻ daily/3"),
            ("every three days", "2026-11-06 ↻ daily/3"),
            ("weekly", "2026-11-06 ↻ weekly"),
            ("every week", "2026-11-06 ↻ weekly"),
            ("once a week", "2026-11-06 ↻ weekly"),
            ("repeat weekly", "2026-11-06 ↻ weekly"),
            ("every other week", "2026-11-06 ↻ weekly/2"),
            ("every second week", "2026-11-06 ↻ weekly/2"),
            ("biweekly", "2026-11-06 ↻ weekly/2"),
            ("fortnightly", "2026-11-06 ↻ weekly/2"),
        ],
    );
}

#[test]
fn repeats_on_weekdays() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            ("every tuesday", "2026-11-10 ↻ weekly tu"),
            ("every tues at 2pm", "2026-11-10 14:00 ↻ weekly tu"),
            ("each thursday", "2026-11-12 ↻ weekly th"),
            ("tuesdays", "2026-11-10 ↻ weekly tu"),
            ("on tuesdays and thursdays", "2026-11-10 ↻ weekly tu,th"),
            ("mondays at 9", "2026-11-09 09:00 ↻ weekly mo [meridiem]"),
            ("every week on tuesday", "2026-11-10 ↻ weekly tu"),
            ("weekly on tue and thu", "2026-11-10 ↻ weekly tu,th"),
            ("weekly starting monday", "2026-11-09 ↻ weekly mo"),
            (
                "every mon wed and fri at 8am",
                "2026-11-09 08:00 ↻ weekly mo,we,fr",
            ),
            ("every mon/wed/fri", "2026-11-06 ↻ weekly mo,we,fr"),
            (
                "every monday, wednesday, and friday",
                "2026-11-06 ↻ weekly mo,we,fr",
            ),
            // Today is Friday: 3pm is still ahead, 9am has passed.
            ("every friday at 3pm", "2026-11-06 15:00 ↻ weekly fr"),
            ("every friday at 9am", "2026-11-13 09:00 ↻ weekly fr"),
            ("every other tuesday", "2026-11-10 ↻ weekly/2 tu"),
            ("every 2 weeks on monday", "2026-11-09 ↻ weekly/2 mo"),
            ("every weekday", "2026-11-06 ↻ weekly mo,tu,we,th,fr"),
            (
                "weekdays at 9:30",
                "2026-11-09 09:30 ↻ weekly mo,tu,we,th,fr [meridiem]",
            ),
            ("every weekend", "2026-11-07 ↻ weekly sa,su"),
            ("weekends", "2026-11-07 ↻ weekly sa,su"),
            ("every thrusday", "2026-11-12 ↻ weekly th"),
        ],
    );
}

#[test]
fn repeats_by_month_and_year() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            ("monthly", "2026-11-06 ↻ monthly"),
            ("every month", "2026-11-06 ↻ monthly"),
            ("once a month", "2026-11-06 ↻ monthly"),
            ("every 3 months", "2026-11-06 ↻ monthly/3"),
            ("quarterly", "2026-11-06 ↻ monthly/3"),
            ("monthly on the 15th", "2026-11-15 ↻ monthly"),
            ("on the 15th of every month", "2026-11-15 ↻ monthly"),
            ("every 15th", "2026-11-15 ↻ monthly"),
            ("the 1st of each month", "2026-12-01 ↻ monthly"),
            // November's first Monday has passed.
            ("every first monday", "2026-12-07 ↻ monthly 1st mo"),
            (
                "the first monday of every month",
                "2026-12-07 ↻ monthly 1st mo",
            ),
            ("monthly on the first monday", "2026-12-07 ↻ monthly 1st mo"),
            ("every 2nd tuesday", "2026-11-10 ↻ monthly 2nd tu"),
            ("monthly on the last friday", "2026-11-27 ↻ monthly last fr"),
            (
                "every last friday of the month",
                "2026-11-27 ↻ monthly last fr",
            ),
            ("yearly", "2026-11-06 ↻ yearly"),
            ("annually", "2026-11-06 ↻ yearly"),
            ("every year on dec 25", "2026-12-25 ↻ yearly"),
            ("annually on march 1", "2027-03-01 ↻ yearly [year]"),
            ("every nov 12", "2026-11-12 ↻ yearly"),
        ],
    );
}

#[test]
fn repeats_end_on_a_date_or_count() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            (
                "every tuesday until dec 1",
                "2026-11-10 ↻ weekly tu until 2026-12-01",
            ),
            (
                "every tuesday until december",
                "2026-11-10 ↻ weekly tu until 2026-12-31",
            ),
            (
                "every tuesday through dec 1",
                "2026-11-10 ↻ weekly tu until 2026-12-01",
            ),
            (
                "every tuesday ending dec 1",
                "2026-11-10 ↻ weekly tu until 2026-12-01",
            ),
            (
                "daily until next friday",
                "2026-11-06 ↻ daily until 2026-11-13",
            ),
            // A length in the repeat's own unit counts; another ends on a date.
            ("weekly for 5 weeks", "2026-11-06 ↻ weekly ×5"),
            ("every tuesday for 10 weeks", "2026-11-10 ↻ weekly tu ×10"),
            ("monthly for 6 months", "2026-11-06 ↻ monthly ×6"),
            ("daily for 2 weeks", "2026-11-06 ↻ daily until 2026-11-19"),
            ("every monday 5 times", "2026-11-09 ↻ weekly mo ×5"),
            (
                "every monday for 5 occurrences",
                "2026-11-09 ↻ weekly mo ×5",
            ),
            ("daily forever", "2026-11-06 ↻ daily"),
            (
                "every weekday at 9:30 until the end of the year",
                "2026-11-09 09:30 ↻ weekly mo,tu,we,th,fr until 2026-12-31 [meridiem]",
            ),
            ("every tuesday until nov 1", "error: EndBeforeStart"),
            (
                "daily starting dec 15 until dec 1",
                "2026-12-15 ↻ daily until 2027-12-01 [year]",
            ),
            (
                "every tuesday through fri nov 13",
                "2026-11-10 ↻ weekly tu until 2026-11-13",
            ),
            (
                "every tuesday through fri 11/13",
                "2026-11-10 ↻ weekly tu until 2026-11-13",
            ),
            ("every tuesday through thu nov 13", "error: WeekdayMismatch"),
            ("weekly until dec 1 on mondays", "error: Conflict"),
        ],
    );
}

#[test]
fn repeats_with_a_start_and_times() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            ("every tuesday starting next week", "2026-11-10 ↻ weekly tu"),
            ("every tuesday starting nov 17", "2026-11-17 ↻ weekly tu"),
            ("every tuesday from nov 17", "2026-11-17 ↻ weekly tu"),
            (
                "every tuesday from 2 to 3pm",
                "2026-11-10 14:00 → 2026-11-10 15:00 ↻ weekly tu",
            ),
            (
                "every tuesday 2-3pm until dec 15",
                "2026-11-10 14:00 → 2026-11-10 15:00 ↻ weekly tu until 2026-12-15",
            ),
            (
                "every tuesday at 2 for an hour",
                "2026-11-10 14:00 → 2026-11-10 15:00 ↻ weekly tu [meridiem]",
            ),
        ],
    );
    check(
        FRIDAY,
        Caller::TaskDue,
        &[("every friday", "2026-11-06 ↻ weekly fr")],
    );
    check(
        FRIDAY,
        Caller::Reminder,
        &[
            ("every monday", "2026-11-09 09:00 ↻ weekly mo [time]"),
            // 9am today has passed.
            ("every day", "2026-11-07 09:00 ↻ daily [time]"),
        ],
    );
}

#[test]
fn counted_weekdays_of_a_month() {
    check(
        FRIDAY,
        Caller::TaskDue,
        &[
            ("first monday of december", "2026-12-07"),
            ("the first monday of december", "2026-12-07"),
            ("first monday", "2026-12-07"),
            ("3rd thursday of the month", "2026-11-19"),
            ("last friday of the month", "2026-11-27"),
            ("the last friday of next month", "2026-12-25"),
            ("second tuesday in january", "2027-01-12 [year]"),
            ("fifth monday of november", "2026-11-30"),
            ("fifth friday of february", "error: InvalidDate"),
        ],
    );
}

#[test]
fn repeats_read_shorthand_and_bare_lengths() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            ("every 2 wk on mon", "2026-11-09 ↻ weekly/2 mo"),
            ("every mond at 9am", "2026-11-09 09:00 ↻ weekly mo"),
            ("tues and thurs every week", "2026-11-10 ↻ weekly tu,th"),
            (
                "every thurs 2pm 1h",
                "2026-11-12 14:00 → 2026-11-12 15:00 ↻ weekly th",
            ),
            (
                "every thurs 2pm 2 hours",
                "2026-11-12 14:00 → 2026-11-12 16:00 ↻ weekly th",
            ),
            ("every monday 1h", "error: DurationWithoutTime"),
            ("every tue 3pm-3pm", "error: EndBeforeStart"),
            // Days or weeks beside a repeat could be how long it runs.
            ("weekly 5 weeks", "error: Conflict"),
            ("mondays 2 weeks", "error: Conflict"),
            ("daily 2 days", "error: Conflict"),
            // Next week's Monday comes before the first Tuesday.
            ("every tuesday until next mon", "error: EndBeforeStart"),
            ("daily until nxt fri", "2026-11-06 ↻ daily until 2026-11-13"),
        ],
    );
}

#[test]
fn repeat_endings_keep_their_own_days() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            // The ending's days aren't the repeat's.
            (
                "weekly until friday",
                "2026-11-06 ↻ weekly until 2026-11-06",
            ),
            ("weekly until thu nov 13", "error: WeekdayMismatch"),
            (
                "monthly until the first monday of december",
                "2026-11-06 ↻ monthly until 2026-12-07",
            ),
            ("monthly until last friday", "error: EndBeforeStart"),
            ("every tuesday until thu nov 13", "error: WeekdayMismatch"),
            ("until dec 1 every friday", "error: Conflict"),
            // Only a repeat that comes round once a unit counts in it.
            (
                "weekdays for 2 weeks",
                "2026-11-06 ↻ weekly mo,tu,we,th,fr until 2026-11-19",
            ),
            (
                "every tue and thu for 4 weeks",
                "2026-11-10 ↻ weekly tu,th until 2026-12-07",
            ),
            (
                "every other week for 4 weeks",
                "2026-11-06 ↻ weekly/2 until 2026-12-03",
            ),
            (
                "every other day for 4 days",
                "2026-11-06 ↻ daily/2 until 2026-11-09",
            ),
            (
                "quarterly for 6 months",
                "2026-11-06 ↻ monthly/3 until 2027-05-05",
            ),
            ("daily for 2 months", "2026-11-06 ↻ daily until 2027-01-05"),
            (
                "every tuesday for a year",
                "2026-11-10 ↻ weekly tu until 2027-11-09",
            ),
            ("for 6 months", "error: Unrecognized"),
            ("tomorrow for 6 months", "error: Unrecognized"),
            // An ending after a time range.
            (
                "every tuesday 2-3pm 5 times",
                "2026-11-10 14:00 → 2026-11-10 15:00 ↻ weekly tu ×5",
            ),
            (
                "every tuesday 2-3pm for 10 weeks",
                "2026-11-10 14:00 → 2026-11-10 15:00 ↻ weekly tu ×10",
            ),
            ("daily forever until dec 1", "error: Conflict"),
        ],
    );
}

#[test]
fn repeat_words_without_a_repeat_are_not_dates() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            ("repeat daily", "2026-11-06 ↻ daily"),
            ("recurring friday", "error: UnsupportedRepeat"),
            ("repeating friday at 3pm", "error: UnsupportedRepeat"),
            ("tomorrow forever", "error: Conflict"),
        ],
    );
}

#[test]
fn a_repeat_starts_on_its_next_date() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            // 9am today has passed.
            ("every 6th at 9am", "2026-12-06 09:00 ↻ monthly"),
            ("monthly on the 6th at 9am", "2026-12-06 09:00 ↻ monthly"),
            ("every nov 6 at 9am", "2027-11-06 09:00 ↻ yearly [year]"),
            ("every 15th at 9am", "2026-11-15 09:00 ↻ monthly"),
            ("every 15th of the month", "2026-11-15 ↻ monthly"),
            ("every 31st", "2026-12-31 ↻ monthly"),
            // Already past this year.
            ("every nov 5", "2027-11-05 ↻ yearly [year]"),
            ("every year on oct 10", "2027-10-10 ↻ yearly [year]"),
            ("every 4th of july", "2027-07-04 ↻ yearly [year]"),
            ("daily starting oct 25", "2027-10-25 ↻ daily [year]"),
            // A start written with its year stays where it is.
            ("every other day starting 11/1/26", "2026-11-01 ↻ daily/2"),
            ("monthly starting 1/1/26", "2026-01-01 ↻ monthly"),
        ],
    );
    // A due date takes a week's end, but a repeat starts at its start.
    check(
        FRIDAY,
        Caller::TaskDue,
        &[
            ("every tuesday starting next week", "2026-11-10 ↻ weekly tu"),
            (
                "every first monday starting next month",
                "2026-12-07 ↻ monthly 1st mo",
            ),
        ],
    );
}

#[test]
fn a_counted_last_weekday_needs_its_month() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            ("last friday in the morning", "2026-10-30 09:00"),
            ("last friday of next month", "2026-12-25"),
            ("first monday of this month", "2026-11-02"),
            ("fifth friday of this month", "error: InvalidDate"),
        ],
    );
}

#[test]
fn repeats_read_lengths_days_and_cutoffs_as_written() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            // Any spelling of minutes or hours is a repeat a calendar can't hold.
            ("every 30min", "error: UnsupportedRepeat"),
            ("every 30m", "error: UnsupportedRepeat"),
            ("every 2 h", "error: UnsupportedRepeat"),
            // Plural days beside an open weekly repeat are its days.
            ("weekly on mondays", "2026-11-09 ↻ weekly mo"),
            ("every other week on mondays", "2026-11-09 ↻ weekly/2 mo"),
            ("weekdays weekly", "2026-11-06 ↻ weekly mo,tu,we,th,fr"),
            ("weekly monthly", "error: Conflict"),
            // Months without the day are skipped, so a window ends on a date.
            (
                "monthly on the 31st for 2 months",
                "2026-12-31 ↻ monthly until 2027-02-28",
            ),
            ("monthly on the 6th for 2 months", "2026-11-06 ↻ monthly ×2"),
            (
                "every first monday for 3 months",
                "2026-12-07 ↻ monthly 1st mo ×3",
            ),
            (
                "every feb 29 for 2 years",
                "2028-02-29 ↻ yearly until 2030-02-28 [year]",
            ),
            ("every year on dec 25 for 3 years", "2026-12-25 ↻ yearly ×3"),
            // A bare length beside a repeat is minutes and hours only.
            ("daily 9am 1 day 1 hour", "error: Conflict"),
            (
                "daily 9am 1h30m",
                "2026-11-07 09:00 → 2026-11-07 10:30 ↻ daily",
            ),
            // A repeat's end can't hold a time of day.
            ("every tuesday at 9am until dec 1 at 5pm", "error: Conflict"),
            (
                "every friday 5pm to sunday 6pm",
                "2026-11-06 17:00 → 2026-11-08 18:00 ↻ weekly fr",
            ),
        ],
    );
    // A repeat's start is its first occurrence's, even for the end pick.
    check(
        FRIDAY,
        Caller::TaskDue,
        &[("every thu 2pm 1h", "2026-11-12 14:00 ↻ weekly th")],
    );
}

#[test]
fn repeats_keep_ranges_dates_and_endings_apart() {
    check(
        FRIDAY,
        Caller::Event,
        &[
            // A day before the month is the date, not an interval.
            ("every 25 dec 9", "2026-12-25 09:00 ↻ yearly [meridiem]"),
            ("every 4th july 3 pm", "2027-07-04 15:00 ↻ yearly [year]"),
            (
                "every 15th nov 2-3pm",
                "2026-11-15 14:00 → 2026-11-15 15:00 ↻ yearly",
            ),
            ("every other dec 25", "2026-12-25 ↻ yearly/2"),
            // Once the range's start has a date, a day after `to` ends it.
            (
                "weekly on nov 6 5pm to sunday 6pm",
                "2026-11-06 17:00 → 2026-11-08 18:00 ↻ weekly",
            ),
            (
                "2pm nov 6 to 6pm sunday every week",
                "2026-11-06 14:00 → 2026-11-08 18:00 ↻ weekly",
            ),
            (
                "9am to 5pm every week on monday",
                "2026-11-09 09:00 → 2026-11-09 17:00 ↻ weekly mo",
            ),
            // A counted weekday of a named month comes once a year.
            ("every 4th thursday of november", "error: UnsupportedRepeat"),
            ("every last monday of may", "error: UnsupportedRepeat"),
            // A range written before the repeat isn't its end.
            (
                "9am-5pm every 15th",
                "2026-11-15 09:00 → 2026-11-15 17:00 ↻ monthly",
            ),
            (
                "2-3pm the first monday of every month",
                "2026-12-07 14:00 → 2026-12-07 15:00 ↻ monthly 1st mo",
            ),
            (
                "2-3pm every tuesday starting nov 17",
                "2026-11-17 14:00 → 2026-11-17 15:00 ↻ weekly tu",
            ),
            // Most months have no fifth monday.
            (
                "every 5th monday for 3 months",
                "2026-11-30 ↻ monthly 5th mo until 2027-02-28",
            ),
            // A run of weekdays.
            ("every mon-fri", "2026-11-06 ↻ weekly mo,tu,we,th,fr"),
            (
                "every mon-fri 2-3pm",
                "2026-11-06 14:00 → 2026-11-06 15:00 ↻ weekly mo,tu,we,th,fr",
            ),
            (
                "every monday to friday 9-5",
                "2026-11-09 09:00 → 2026-11-09 17:00 ↻ weekly mo,tu,we,th,fr [meridiem]",
            ),
            (
                "every monday to friday 9am",
                "2026-11-09 09:00 ↻ weekly mo,tu,we,th,fr",
            ),
            ("every fri-mon", "2026-11-06 ↻ weekly mo,fr,sa,su"),
            // A yearless end the repeat hasn't reached is its next one.
            (
                "daily starting dec 1 until the 15th",
                "2026-12-01 ↻ daily until 2026-12-15",
            ),
            (
                "every monday starting jan 5 until dec 1",
                "2027-01-11 ↻ weekly mo until 2027-12-01 [year]",
            ),
            ("every tuesday until nov 1", "error: EndBeforeStart"),
            (
                "daily starting dec 1 until next monday",
                "error: EndBeforeStart",
            ),
        ],
    );
}
