use chrono_tz::Tz;

use super::*;

#[test]
fn the_setting_outranks_the_primary_calendar() {
    let facts = TimeZoneFacts {
        setting: Some("Europe/London".to_owned()),
        primary_calendar: Some("America/New_York".to_owned()),
        ask_to_update: true,
    };

    assert_eq!(
        facts.resolve(),
        Some(ResolvedTimeZone {
            time_zone: Tz::Europe__London,
            source: TimeZoneSource::Setting,
        })
    );
}

#[test]
fn without_a_setting_the_primary_calendar_answers() {
    let facts = TimeZoneFacts {
        setting: None,
        primary_calendar: Some("America/New_York".to_owned()),
        ask_to_update: true,
    };

    assert_eq!(
        facts.resolve(),
        Some(ResolvedTimeZone {
            time_zone: Tz::America__New_York,
            source: TimeZoneSource::PrimaryCalendar,
        })
    );
}

#[test]
fn a_stored_name_no_longer_known_counts_as_unset() {
    let facts = TimeZoneFacts {
        setting: Some("Mars/Olympus_Mons".to_owned()),
        primary_calendar: Some("America/New_York".to_owned()),
        ask_to_update: true,
    };

    assert_eq!(
        facts.resolve(),
        Some(ResolvedTimeZone {
            time_zone: Tz::America__New_York,
            source: TimeZoneSource::PrimaryCalendar,
        })
    );
}

#[test]
fn neither_leaves_the_zone_unknown() {
    assert_eq!(TimeZoneFacts::default().resolve(), None);
}

#[test]
fn a_calendar_zone_that_is_not_iana_is_unknown() {
    let facts = TimeZoneFacts {
        setting: None,
        primary_calendar: Some("Eastern Standard Time".to_owned()),
        ask_to_update: true,
    };

    assert_eq!(facts.resolve(), None);
}

#[test]
fn settings_carry_the_resolved_zone_and_the_ask_switch() {
    let facts = TimeZoneFacts {
        setting: None,
        primary_calendar: Some("Asia/Tokyo".to_owned()),
        ask_to_update: false,
    };

    assert_eq!(
        facts.settings(),
        TimeZoneSettings {
            time_zone: Some(ResolvedTimeZone {
                time_zone: Tz::Asia__Tokyo,
                source: TimeZoneSource::PrimaryCalendar,
            }),
            ask_to_update: false,
        }
    );
}

#[test]
fn only_iana_names_parse() {
    assert_eq!(
        parse_time_zone("America/Edmonton"),
        Ok(Tz::America__Edmonton)
    );
    assert_eq!(parse_time_zone("Asia/Calcutta"), Ok(Tz::Asia__Calcutta));
    assert_eq!(parse_time_zone("Pacific Time"), Err(InvalidTimeZone));
    assert_eq!(parse_time_zone("UTC+2"), Err(InvalidTimeZone));
    assert_eq!(parse_time_zone(""), Err(InvalidTimeZone));
}

#[test]
fn settings_serialize_as_the_web_reads_them() {
    let settings = TimeZoneSettings {
        time_zone: Some(ResolvedTimeZone {
            time_zone: Tz::America__New_York,
            source: TimeZoneSource::PrimaryCalendar,
        }),
        ask_to_update: true,
    };

    assert_eq!(
        serde_json::to_value(settings).unwrap(),
        serde_json::json!({
            "timeZone": { "timeZone": "America/New_York", "source": "primaryCalendar" },
            "askToUpdate": true,
        })
    );
}
