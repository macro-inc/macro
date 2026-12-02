use super::*;
use task_templates::domain::PropertyDefault;

#[test]
fn starter_task_uses_initiative_property_without_a_drive_folder() {
    let project = Uuid::now_v7();
    let day = NaiveDate::from_ymd_opt(2026, 7, 10).expect("valid day");
    let blank = Uuid::now_v7();
    let task = PreparedTask {
        id: Uuid::now_v7(),
        project_id: project,
        configuration: TaskTemplateConfiguration {
            title: Some("Task".into()),
            share_with_team: None,
            dates: None,
            property_ids: vec![blank],
            defaults: vec![
                PropertyDefault {
                    property_id: SystemPropertyKey::PROJECT_UUID,
                    value: SetPropertyValue::String {
                        value: "stale".into(),
                    },
                },
                PropertyDefault {
                    property_id: SystemPropertyKey::START_DATE_UUID,
                    value: SetPropertyValue::String {
                        value: "stale".into(),
                    },
                },
            ],
            description_markdown: String::new(),
        },
        assignee: project_templates::domain::StarterAssignee::Unassigned,
        start: Some(day),
        due: None,
    };
    let values = task_properties(&task, chrono_tz::America::Los_Angeles).expect("properties");
    assert_eq!(values.len(), 3);
    assert_eq!(
        values[0].property_id,
        SystemPropertyKey::PROJECT_UUID.to_string()
    );
    assert_eq!(
        values[0].value,
        SetPropertyValue::EntityReference {
            reference: EntityReference {
                entity_id: project.to_string(),
                entity_type: EntityType::Initiative,
                specific_message_id: None,
            }
        }
    );
    assert_eq!(
        values[1].value,
        SetPropertyValue::MultiEntityReference { references: vec![] }
    );
    assert_eq!(
        values[2].value,
        SetPropertyValue::Date {
            value: chrono::DateTime::parse_from_rfc3339("2026-07-10T07:00:00Z")
                .expect("instant")
                .with_timezone(&Utc),
            has_time: false,
        }
    );
}

#[test]
fn legacy_starter_dates_preserve_instants_and_time_precision() {
    for has_time in [false, true] {
        let start = SetPropertyValue::Date {
            value: chrono::DateTime::parse_from_rfc3339("2026-03-07T23:45:00Z")
                .expect("start instant")
                .with_timezone(&Utc),
            has_time,
        };
        let due = SetPropertyValue::Date {
            value: chrono::DateTime::parse_from_rfc3339("2026-03-09T16:30:00Z")
                .expect("due instant")
                .with_timezone(&Utc),
            has_time,
        };
        let task = PreparedTask {
            id: Uuid::now_v7(),
            project_id: Uuid::now_v7(),
            configuration: TaskTemplateConfiguration {
                title: Some("Task".into()),
                share_with_team: None,
                dates: None,
                property_ids: vec![
                    SystemPropertyKey::START_DATE_UUID,
                    SystemPropertyKey::DUE_DATE_UUID,
                ],
                defaults: vec![
                    PropertyDefault {
                        property_id: SystemPropertyKey::START_DATE_UUID,
                        value: start.clone(),
                    },
                    PropertyDefault {
                        property_id: SystemPropertyKey::DUE_DATE_UUID,
                        value: due.clone(),
                    },
                ],
                description_markdown: String::new(),
            },
            assignee: project_templates::domain::StarterAssignee::Unassigned,
            start: NaiveDate::from_ymd_opt(2026, 3, 7),
            due: NaiveDate::from_ymd_opt(2026, 3, 9),
        };
        let values = task_properties(&task, chrono_tz::America::Los_Angeles).expect("properties");
        assert_eq!(
            values
                .iter()
                .find(|value| value.property_id == SystemPropertyKey::START_DATE_UUID.to_string())
                .expect("start")
                .value,
            start
        );
        assert_eq!(
            values
                .iter()
                .find(|value| value.property_id == SystemPropertyKey::DUE_DATE_UUID.to_string())
                .expect("due")
                .value,
            due
        );
    }
}

#[test]
fn tagged_starter_dates_override_and_clear_legacy_defaults() {
    use entity_templates::dates::{TemplateDate, TemplateDates};

    let day = NaiveDate::from_ymd_opt(2026, 3, 9).expect("day");
    for (rule, due) in [
        (Some(TemplateDate::Fixed { date: day }), Some(day)),
        (Some(TemplateDate::Relative { days: 2 }), Some(day)),
        (None, None),
    ] {
        let legacy = SetPropertyValue::Date {
            value: chrono::DateTime::parse_from_rfc3339("2026-01-15T16:30:00Z")
                .expect("legacy instant")
                .with_timezone(&Utc),
            has_time: true,
        };
        let task = PreparedTask {
            id: Uuid::now_v7(),
            project_id: Uuid::now_v7(),
            configuration: TaskTemplateConfiguration {
                title: Some("Task".into()),
                share_with_team: None,
                dates: Some(TemplateDates {
                    start: None,
                    due: rule,
                }),
                property_ids: vec![
                    SystemPropertyKey::START_DATE_UUID,
                    SystemPropertyKey::DUE_DATE_UUID,
                ],
                defaults: vec![
                    PropertyDefault {
                        property_id: SystemPropertyKey::START_DATE_UUID,
                        value: legacy.clone(),
                    },
                    PropertyDefault {
                        property_id: SystemPropertyKey::DUE_DATE_UUID,
                        value: legacy,
                    },
                ],
                description_markdown: String::new(),
            },
            assignee: project_templates::domain::StarterAssignee::Unassigned,
            start: None,
            due,
        };
        let values = task_properties(&task, chrono_tz::America::Los_Angeles).expect("properties");
        assert!(
            !values
                .iter()
                .any(|value| value.property_id == SystemPropertyKey::START_DATE_UUID.to_string())
        );
        let actual = values
            .iter()
            .find(|value| value.property_id == SystemPropertyKey::DUE_DATE_UUID.to_string())
            .map(|value| value.value.clone());
        assert_eq!(
            actual,
            due.map(
                |day| calendar_date(day, chrono_tz::America::Los_Angeles).expect("calendar date")
            )
        );
    }
}
