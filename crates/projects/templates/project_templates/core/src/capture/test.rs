use super::*;
use chrono::DateTime;
use properties_types::shared::DateValue;

const LOS_ANGELES: Tz = chrono_tz::America::Los_Angeles;
const DUE: Uuid = SystemPropertyKey::DUE_DATE_UUID;

fn due(value: DateValue) -> Vec<CapturedProperty> {
    vec![CapturedProperty {
        id: DUE,
        multi: false,
        metadata: false,
        data_type: properties_types::DataType::Date,
        owner: properties_types::PropertyOwner::System,
        value: Some(PropertyValue::Date(value)),
        status_category: None,
    }]
}

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn on(text: &str) -> Option<NaiveDate> {
    Some(text.parse().unwrap())
}

#[test]
fn a_captured_whole_day_names_the_day_it_is_read_as() {
    let stored_day = due(DateValue::new(at("2026-12-11T00:00:00Z")));
    assert_eq!(day(&stored_day, DUE, LOS_ANGELES), on("2026-12-11"));
    let local_midnight = due(DateValue::new(at("2026-12-11T08:00:00Z")));
    assert_eq!(day(&local_midnight, DUE, LOS_ANGELES), on("2026-12-11"));
    let timed = due(DateValue::with_time(at("2026-12-11T00:00:00Z")));
    assert_eq!(day(&timed, DUE, LOS_ANGELES), on("2026-12-10"));
}
