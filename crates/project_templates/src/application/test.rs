use super::*;
use entity_templates::dates::TemplateDate;
use initiative::domain::models::InitialPropertyValue;

const LOS_ANGELES: Tz = chrono_tz::America::Los_Angeles;
const AUCKLAND: Tz = chrono_tz::Pacific::Auckland;
const START: Uuid = SystemPropertyKey::START_DATE_UUID;
const DUE: Uuid = SystemPropertyKey::DUE_DATE_UUID;

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn whole(text: &str) -> SetPropertyValue {
    SetPropertyValue::Date {
        value: at(text),
        has_time: false,
        time_zone: None,
    }
}

fn written(input: &CreateInitiativeRequest, id: Uuid) -> Option<DateTime<Utc>> {
    input
        .property_values
        .iter()
        .find(|value| value.property_definition_id == id)
        .and_then(|value| match &value.value {
            SetPropertyValue::Date { value, .. } => Some(*value),
            _ => None,
        })
}

fn plan(
    input: &mut CreateInitiativeRequest,
    rules: &TemplateDates,
    zone: Tz,
    calendar_days: bool,
) -> (Option<NaiveDate>, Option<NaiveDate>) {
    let explicit = input
        .property_values
        .iter()
        .map(|value| value.property_definition_id)
        .collect();
    project_dates(
        input,
        Some(rules),
        day("2026-12-04"),
        zone,
        calendar_days,
        &explicit,
        &HashSet::new(),
    )
    .unwrap()
}

#[test]
fn a_whole_day_is_written_at_utc_midnight_with_the_rollout() {
    for zone in [LOS_ANGELES, AUCKLAND] {
        assert_eq!(
            whole_day(day("2026-12-11"), zone, true).unwrap(),
            at("2026-12-11T00:00:00Z")
        );
    }
}

#[test]
fn a_whole_day_is_written_at_local_midnight_without_the_rollout() {
    assert_eq!(
        whole_day(day("2026-12-11"), LOS_ANGELES, false).unwrap(),
        at("2026-12-11T08:00:00Z")
    );
    assert_eq!(
        whole_day(day("2026-12-11"), AUCKLAND, false).unwrap(),
        at("2026-12-10T11:00:00Z")
    );
}

#[test]
fn template_project_dates_follow_the_appliers_rollout() {
    let rules = TemplateDates {
        start: Some(TemplateDate::Fixed {
            date: day("2026-12-07"),
        }),
        due: Some(TemplateDate::Relative { days: 4 }),
    };
    for (calendar_days, start, due) in [
        (true, "2026-12-07T00:00:00Z", "2026-12-11T00:00:00Z"),
        (false, "2026-12-07T08:00:00Z", "2026-12-11T08:00:00Z"),
    ] {
        let mut input = CreateInitiativeRequest::default();
        let days = plan(&mut input, &rules, LOS_ANGELES, calendar_days);
        assert_eq!(days, (Some(day("2026-12-07")), Some(day("2026-12-11"))));
        assert_eq!(written(&input, START), Some(at(start)));
        assert_eq!(written(&input, DUE), Some(at(due)));
    }
}

#[test]
fn an_explicit_start_held_at_utc_midnight_anchors_the_due_on_its_own_day() {
    let rules = TemplateDates {
        start: None,
        due: Some(TemplateDate::Relative { days: 4 }),
    };
    let mut input = CreateInitiativeRequest {
        property_values: vec![InitialPropertyValue {
            property_definition_id: START,
            value: whole("2026-12-07T00:00:00Z"),
        }],
        ..Default::default()
    };
    let days = plan(&mut input, &rules, LOS_ANGELES, true);
    assert_eq!(days, (Some(day("2026-12-07")), Some(day("2026-12-11"))));
    assert_eq!(written(&input, START), Some(at("2026-12-07T00:00:00Z")));
    assert_eq!(written(&input, DUE), Some(at("2026-12-11T00:00:00Z")));
}

#[test]
fn an_explicit_date_names_the_day_it_is_read_as() {
    assert_eq!(
        property_day(DUE, &whole("2026-12-11T00:00:00Z"), DUE, LOS_ANGELES),
        Some(day("2026-12-11"))
    );
    assert_eq!(
        property_day(DUE, &whole("2026-12-11T08:00:00Z"), DUE, LOS_ANGELES),
        Some(day("2026-12-11"))
    );
    let timed = SetPropertyValue::Date {
        value: at("2026-12-11T00:00:00Z"),
        has_time: true,
        time_zone: None,
    };
    assert_eq!(
        property_day(DUE, &timed, DUE, LOS_ANGELES),
        Some(day("2026-12-10"))
    );
}

#[test]
fn an_explicit_local_midnight_start_is_kept_and_anchors_the_due() {
    let rules = TemplateDates {
        start: None,
        due: Some(TemplateDate::Relative { days: 4 }),
    };
    let mut input = CreateInitiativeRequest {
        property_values: vec![InitialPropertyValue {
            property_definition_id: START,
            value: whole("2026-12-07T08:00:00Z"),
        }],
        ..Default::default()
    };
    let days = plan(&mut input, &rules, LOS_ANGELES, true);
    assert_eq!(days, (Some(day("2026-12-07")), Some(day("2026-12-11"))));
    assert_eq!(written(&input, START), Some(at("2026-12-07T08:00:00Z")));
    assert_eq!(written(&input, DUE), Some(at("2026-12-11T00:00:00Z")));
}

#[test]
fn a_task_planned_before_the_rollout_keeps_local_midnight() {
    let task = PreparedTask {
        id: Uuid::nil(),
        project_id: Uuid::nil(),
        configuration: TaskTemplateConfiguration {
            title: Some("Kickoff".into()),
            share_with_team: None,
            dates: None,
            property_ids: Vec::new(),
            defaults: Vec::new(),
            description_markdown: String::new(),
        },
        assignee: StarterAssignee::Unassigned,
        start: None,
        due: Some(day("2026-12-11")),
        calendar_days: true,
    };
    let mut stored = serde_json::to_value(&task).unwrap();
    stored.as_object_mut().unwrap().remove("calendar_days");
    let read: PreparedTask = serde_json::from_value(stored).unwrap();
    assert!(!read.calendar_days);
}
