use chrono_tz::Tz;

use super::*;

#[test]
fn the_wire_carries_the_zone_and_its_source_or_null() {
    let known = serde_json::to_value(OwnerTimeZone {
        time_zone: Some(ResolvedTimeZone {
            time_zone: Tz::America__New_York,
            source: TimeZoneSource::PrimaryCalendar,
        }),
    })
    .unwrap();
    assert_eq!(
        known,
        serde_json::json!({
            "timeZone": { "timeZone": "America/New_York", "source": "primaryCalendar" }
        })
    );

    let unknown = serde_json::to_value(OwnerTimeZone { time_zone: None }).unwrap();
    assert_eq!(unknown, serde_json::json!({ "timeZone": null }));
}
