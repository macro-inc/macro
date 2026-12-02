use super::*;

#[test]
fn calendar_offsets_use_local_days_and_project_start() {
    let today = NaiveDate::from_ymd_opt(2025, 3, 8).expect("valid day");
    let project_start = NaiveDate::from_ymd_opt(2025, 3, 10).expect("valid day");
    let project_due = NaiveDate::from_ymd_opt(2025, 3, 13).expect("valid day");
    assert_eq!(
        dates(Some(project_start), Some(project_due), today, project_start).expect("valid offsets"),
        Some(TemplateDates {
            start: Some(TemplateDate::Relative { days: 2 }),
            due: Some(TemplateDate::Relative { days: 3 }),
        })
    );
    assert_eq!(
        dates(None, Some(project_due), project_start, project_start).expect("valid offsets"),
        Some(TemplateDates {
            start: None,
            due: Some(TemplateDate::Relative { days: 3 }),
        })
    );
}

#[test]
fn offsets_outside_supported_range_fail_instead_of_becoming_fixed() {
    let today = NaiveDate::from_ymd_opt(2025, 1, 1).expect("valid day");
    assert!(
        dates(
            Some(today + chrono::Duration::days(3661)),
            None,
            today,
            today
        )
        .is_err()
    );
}

#[test]
fn starter_due_offsets_use_project_start_not_task_start() {
    let project = NaiveDate::from_ymd_opt(2025, 3, 8).expect("valid day");
    let task_start = NaiveDate::from_ymd_opt(2025, 3, 10).expect("valid day");
    let task_due = NaiveDate::from_ymd_opt(2025, 3, 15).expect("valid day");
    assert_eq!(
        dates(Some(task_start), Some(task_due), project, project).expect("valid offsets"),
        Some(TemplateDates {
            start: Some(TemplateDate::Relative { days: 2 }),
            due: Some(TemplateDate::Relative { days: 7 }),
        })
    );
}

#[test]
fn capture_keeps_blank_date_pins_but_excludes_read_only_metadata() {
    let writable = CapturedProperty {
        id: SystemPropertyKey::START_DATE_UUID,
        multi: false,
        metadata: false,
        data_type: models_properties::DataType::Date,
        owner: models_properties::PropertyOwner::System,
        value: None,
    };
    let metadata = CapturedProperty {
        id: Uuid::from_u128(1),
        metadata: true,
        ..writable.clone()
    };
    let (ids, defaults) = values(&[writable, metadata], true);
    assert_eq!(ids, vec![SystemPropertyKey::START_DATE_UUID]);
    assert!(defaults.is_empty());
}

#[test]
fn capture_distinguishes_no_dates_from_legacy_defaults() {
    let today = NaiveDate::from_ymd_opt(2025, 3, 8).unwrap();
    assert_eq!(
        dates(None, None, today, today).unwrap(),
        Some(TemplateDates {
            start: None,
            due: None
        })
    );
}
