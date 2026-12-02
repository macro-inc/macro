use super::*;

#[test]
fn calendar_offsets_use_local_days_and_project_start() {
    let today = NaiveDate::from_ymd_opt(2025, 3, 8).expect("valid day");
    let project_start = NaiveDate::from_ymd_opt(2025, 3, 10).expect("valid day");
    let project_due = NaiveDate::from_ymd_opt(2025, 3, 13).expect("valid day");
    assert_eq!(
        capture_dates(Some(project_start), Some(project_due), today, project_start)
            .expect("valid offsets"),
        TemplateDates {
            start: Some(TemplateDate::Relative { days: 2 }),
            due: Some(TemplateDate::Relative { days: 3 }),
        }
    );
    assert_eq!(
        capture_dates(None, Some(project_due), project_start, project_start)
            .expect("valid offsets"),
        TemplateDates {
            start: None,
            due: Some(TemplateDate::Relative { days: 3 }),
        }
    );
}

#[test]
fn offsets_outside_supported_range_fail_instead_of_becoming_fixed() {
    let today = NaiveDate::from_ymd_opt(2025, 1, 1).expect("valid day");
    assert!(
        capture_dates(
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
        capture_dates(Some(task_start), Some(task_due), project, project).expect("valid offsets"),
        TemplateDates {
            start: Some(TemplateDate::Relative { days: 2 }),
            due: Some(TemplateDate::Relative { days: 7 }),
        }
    );
}

#[test]
fn capture_distinguishes_no_dates_from_legacy_defaults() {
    let today = NaiveDate::from_ymd_opt(2025, 3, 8).unwrap();
    assert_eq!(
        capture_dates(None, None, today, today).unwrap(),
        TemplateDates {
            start: None,
            due: None
        }
    );
}

#[test]
fn fixed_relative_and_absent_dates_use_calendar_days() {
    let base = NaiveDate::from_ymd_opt(2025, 3, 8).unwrap();
    let fixed = TemplateDate::Fixed {
        date: NaiveDate::from_ymd_opt(2025, 4, 1).unwrap(),
    };
    assert_eq!(
        resolve_date(Some(&fixed), base).unwrap(),
        Some(NaiveDate::from_ymd_opt(2025, 4, 1).unwrap())
    );
    assert_eq!(
        resolve_date(Some(&TemplateDate::Relative { days: 2 }), base).unwrap(),
        Some(NaiveDate::from_ymd_opt(2025, 3, 10).unwrap())
    );
    assert_eq!(
        resolve_date(Some(&TemplateDate::Relative { days: -1 }), base).unwrap(),
        Some(NaiveDate::from_ymd_opt(2025, 3, 7).unwrap())
    );
    assert_eq!(resolve_date(None, base).unwrap(), None);
}

#[test]
fn calendar_overflow_is_an_error() {
    assert!(resolve_date(Some(&TemplateDate::Relative { days: 1 }), NaiveDate::MAX).is_err());
}
