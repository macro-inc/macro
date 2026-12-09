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

fn reminder_zones(
    setting: Option<&str>,
    primary_calendar: Option<&str>,
    event: Option<&str>,
    calendar: Option<&str>,
) -> ReminderTimeZones {
    ReminderTimeZones {
        recipient_setting: setting.map(str::to_owned),
        recipient_primary_calendar: primary_calendar.map(str::to_owned),
        event: event.map(str::to_owned),
        calendar: calendar.map(str::to_owned),
    }
}

#[test]
fn a_reminder_shows_the_recipients_setting_over_the_events_zone() {
    let zones = reminder_zones(
        Some("America/Chicago"),
        Some("America/New_York"),
        Some("Europe/Paris"),
        Some("America/New_York"),
    );

    assert_eq!(
        zones.resolve(),
        Some(ReminderTimeZone {
            time_zone: Tz::America__Chicago,
            source: ReminderTimeZoneSource::Recipient(TimeZoneSource::Setting),
        })
    );
}

#[test]
fn a_booked_event_in_the_guests_zone_shows_the_recipients_primary_calendar_zone() {
    let zones = reminder_zones(
        None,
        Some("America/New_York"),
        Some("America/Los_Angeles"),
        Some("America/Los_Angeles"),
    );

    assert_eq!(
        zones.resolve(),
        Some(ReminderTimeZone {
            time_zone: Tz::America__New_York,
            source: ReminderTimeZoneSource::Recipient(TimeZoneSource::PrimaryCalendar),
        })
    );
}

#[test]
fn without_a_recipient_zone_the_events_zone_answers() {
    let zones = reminder_zones(None, None, Some("America/Los_Angeles"), Some("Asia/Tokyo"));

    assert_eq!(
        zones.resolve(),
        Some(ReminderTimeZone {
            time_zone: Tz::America__Los_Angeles,
            source: ReminderTimeZoneSource::Event,
        })
    );
}

#[test]
fn without_a_known_event_zone_the_calendars_answers() {
    let zones = reminder_zones(
        Some("Mars/Olympus_Mons"),
        None,
        Some("Eastern Standard Time"),
        Some("Asia/Tokyo"),
    );

    assert_eq!(
        zones.resolve(),
        Some(ReminderTimeZone {
            time_zone: Tz::Asia__Tokyo,
            source: ReminderTimeZoneSource::Calendar,
        })
    );
}

#[test]
fn a_reminder_with_no_zone_anywhere_has_none() {
    assert_eq!(ReminderTimeZones::default().resolve(), None);
}
