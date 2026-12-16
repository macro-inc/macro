use super::*;

#[test]
fn weekday_abbreviations_name_their_day() {
    for (words, day) in [
        (&["monday", "mon"][..], Weekday::Mon),
        (&["tuesday", "tue", "tues", "tu"], Weekday::Tue),
        (
            &["wednesday", "wed", "weds", "wensday", "wendsday"],
            Weekday::Wed,
        ),
        (
            &["thursday", "thu", "thur", "thurs", "thr", "thrs"],
            Weekday::Thu,
        ),
        (&["friday", "fri"], Weekday::Fri),
        (&["saturday", "sat"], Weekday::Sat),
        (&["sunday", "sun"], Weekday::Sun),
    ] {
        for word in words {
            assert_eq!(weekday(word), Some(day), "{word}");
        }
    }
}

#[test]
fn one_typo_in_a_long_name_still_reads() {
    for (word, day) in [
        ("thrusday", Weekday::Thu),
        ("thurday", Weekday::Thu),
        ("tuseday", Weekday::Tue),
        ("wednsday", Weekday::Wed),
        ("saterday", Weekday::Sat),
        ("monady", Weekday::Mon),
        ("frday", Weekday::Fri),
        ("fridya", Weekday::Fri),
    ] {
        assert_eq!(weekday(word), Some(day), "{word}");
    }
    for (word, month_number) in [
        ("febuary", 2),
        ("feburary", 2),
        ("janury", 1),
        ("agust", 8),
        ("septmber", 9),
        ("decmber", 12),
    ] {
        assert_eq!(month(word), Some(month_number), "{word}");
    }
    assert_eq!(relative("tomorow"), Some(RelativeWord::Tomorrow));
    assert_eq!(relative("yesterdy"), Some(RelativeWord::Yesterday));
    assert_eq!(daypart("afternon"), Some(Daypart::Afternoon));
}

#[test]
fn short_names_and_ambiguous_typos_are_not_guessed() {
    // One letter from both Sunday and Monday.
    assert_eq!(weekday("munday"), None);
    // March, April, May, June and July are too short to guess at.
    assert_eq!(month("mrach"), None);
    assert_eq!(month("match"), None);
    assert_eq!(month("jule"), None);
    // Too short to be a typo of anything.
    assert_eq!(weekday("fry"), None);
}

#[test]
fn month_abbreviations_name_their_month() {
    for (word, number) in [
        ("jan", 1),
        ("feb", 2),
        ("mar", 3),
        ("apr", 4),
        ("may", 5),
        ("jun", 6),
        ("jul", 7),
        ("aug", 8),
        ("sep", 9),
        ("sept", 9),
        ("oct", 10),
        ("nov", 11),
        ("dec", 12),
        ("november", 11),
    ] {
        assert_eq!(month(word), Some(number), "{word}");
    }
}

#[test]
fn plural_day_names_mark_a_repeat() {
    assert_eq!(plural_weekday("mondays"), Some(Weekday::Mon));
    assert_eq!(plural_weekday("fridays"), Some(Weekday::Fri));
    assert_eq!(plural_weekday("monday"), None);
    assert_eq!(plural_weekday("mons"), None);
}

#[test]
fn long_names_tolerate_two_typos() {
    for (word, day) in [
        ("thrsdy", Weekday::Thu),
        ("wednsdy", Weekday::Wed),
        ("wensday", Weekday::Wed),
        ("wendsday", Weekday::Wed),
        ("satrdy", Weekday::Sat),
    ] {
        assert_eq!(weekday(word), Some(day), "{word}");
    }
    assert_eq!(month("febuwary"), Some(2));
    assert_eq!(month("novembre"), Some(11));
    for word in ["tommorow", "tommorrow", "tmorow"] {
        assert_eq!(relative(word), Some(RelativeWord::Tomorrow), "{word}");
    }
    assert_eq!(relative("yestrdy"), Some(RelativeWord::Yesterday));
    // Six- and seven-letter names still allow only one.
    assert_eq!(weekday("frdya"), None);
    assert_eq!(weekday("mndya"), None);
    // Three typos is too many even for a long name.
    assert_eq!(weekday("thsdy"), None);
}

#[test]
fn the_closest_name_wins_and_a_tie_is_not_guessed() {
    // One typo from Thursday, two from Tuesday.
    assert_eq!(weekday("thusday"), Some(Weekday::Thu));
    // One typo from both Tuesday and Thursday.
    assert_eq!(weekday("tursday"), None);
}

#[test]
fn each_kind_of_typo_counts_once() {
    for word in ["fridday", "frday", "frixay", "firday"] {
        assert_eq!(weekday(word), Some(Weekday::Fri), "{word}");
    }
    assert_eq!(weekday("fdiray"), None);
}

/// Every spelling a table reads exactly: names, their prefixes down to the
/// shortest allowed, and aliases.
fn spellings<T>(names: &Names<T>) -> Vec<(&'static str, &T)> {
    names
        .iter()
        .flat_map(|(value, name, shortest, aliases)| {
            (*shortest..=name.len())
                .map(|len| &name[..len])
                .chain(aliases.iter().copied())
                .map(move |spelling| (spelling, value))
        })
        .collect()
}

fn reads_each_spelling<T: Copy + PartialEq + std::fmt::Debug>(names: &Names<T>) {
    for (spelling, value) in spellings(names) {
        assert_eq!(named(spelling, names), Some(*value), "{spelling}");
    }
}

#[test]
fn every_prefix_and_alias_reads_as_its_value() {
    reads_each_spelling(WEEKDAYS);
    reads_each_spelling(MONTHS);
    reads_each_spelling(RELATIVE);
    reads_each_spelling(RELATIONS);
    reads_each_spelling(DAYPARTS);
    reads_each_spelling(UNITS);
}

#[test]
fn no_spelling_belongs_to_two_values_or_two_tables() {
    fn words<T: PartialEq>(names: &Names<T>) -> Vec<&'static str> {
        let spellings = spellings(names);
        for (spelling, value) in &spellings {
            let other = spellings
                .iter()
                .find(|(other, them)| other == spelling && them != value);
            assert!(other.is_none(), "{spelling} reads as two values");
        }
        spellings
            .into_iter()
            .map(|(spelling, _)| spelling)
            .collect()
    }
    let tables = [
        ("weekday", words(WEEKDAYS)),
        ("month", words(MONTHS)),
        ("relative day", words(RELATIVE)),
        ("relation", words(RELATIONS)),
        ("daypart", words(DAYPARTS)),
        ("unit", words(UNITS)),
    ];
    for (index, (class, spellings)) in tables.iter().enumerate() {
        for (other_class, others) in &tables[index + 1..] {
            for spelling in spellings {
                assert!(
                    !others.contains(spelling),
                    "{spelling} is both a {class} and a {other_class}"
                );
            }
        }
    }
}

#[test]
fn truncated_names_read_down_to_their_shortest_prefix() {
    for (word, day) in [
        ("mond", Weekday::Mon),
        ("monda", Weekday::Mon),
        ("wedn", Weekday::Wed),
        ("wednes", Weekday::Wed),
        ("thursd", Weekday::Thu),
        ("frid", Weekday::Fri),
        ("satur", Weekday::Sat),
        ("sund", Weekday::Sun),
    ] {
        assert_eq!(weekday(word), Some(day), "{word}");
    }
    assert_eq!(month("septem"), Some(9));
    assert_eq!(month("novem"), Some(11));
    assert_eq!(relative("tomor"), Some(RelativeWord::Tomorrow));
    assert_eq!(relative("yester"), Some(RelativeWord::Yesterday));
    assert_eq!(relation("nex"), Some(Relation::Next));
    assert_eq!(relation("prev"), Some(Relation::Previous));
    assert_eq!(unit("minute"), Some((Unit::Minute, 1)));
    assert_eq!(unit("hou"), Some((Unit::Hour, 1)));
    assert_eq!(unit("mont"), Some((Unit::Month, 1)));
}

#[test]
fn short_prefixes_that_are_other_words_are_not_read() {
    assert_eq!(weekday("mo"), None);
    assert_eq!(month("ma"), None);
    assert_eq!(month("ju"), None);
    assert_eq!(relative("to"), None);
    assert_eq!(relative("ton"), None);
    assert_eq!(relative("yes"), None);
    assert_eq!(relation("ne"), None);
    assert_eq!(relation("las"), None);
    assert_eq!(daypart("after"), None);
    assert_eq!(daypart("mid"), None);
    assert_eq!(daypart("even"), None);
    assert_eq!(unit("mon"), None);
    assert_eq!(unit("mi"), None);
}

#[test]
fn relations_and_units_take_typos_like_names() {
    assert_eq!(relation("folowing"), Some(Relation::Following));
    assert_eq!(relation("previus"), Some(Relation::Previous));
    assert_eq!(relation("upcomming"), Some(Relation::Coming));
    assert_eq!(unit("minuts"), Some((Unit::Minute, 1)));
    assert_eq!(unit("monts"), Some((Unit::Month, 1)));
    // Four letters or fewer take none.
    assert_eq!(relation("nexy"), None);
    assert_eq!(unit("hors"), None);
}
