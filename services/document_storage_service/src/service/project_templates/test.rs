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
