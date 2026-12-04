//! The review card's Drive section.

use super::*;

/// The review card's Drive section, from the current plan's rows and the
/// totals its run recorded (`plan_summary`).
pub(in crate::domain::service) fn report<'a>(
    rows: impl IntoIterator<Item = &'a ImportEntity>,
    plan_summary: Option<&serde_json::Value>,
) -> Option<DriveReport> {
    let mut report = DriveReport {
        file_limit: FILE_LIMIT,
        ..DriveReport::default()
    };
    let mut losses: HashMap<DriveLoss, u32> = HashMap::new();
    let mut any = false;
    for row in rows {
        let Ok(meta) = serde_json::from_value::<DriveMeta>(row.metadata.clone()) else {
            continue;
        };
        any = true;
        for loss in &meta.losses {
            *losses.entry(*loss).or_default() += 1;
        }
        if row.status == ImportStatus::Discarded {
            continue;
        }
        match &meta.object {
            DriveObject::Folder => report.folders += 1,
            DriveObject::Document => report.documents += 1,
            DriveObject::File { size, export, .. } => {
                report.files += 1;
                match (export, size) {
                    (Some(_), _) => report.exports += 1,
                    (None, size) => report.bytes = report.bytes.saturating_add(size.unwrap_or(0)),
                }
            }
            DriveObject::Skipped => {}
        }
    }
    // This run's plan's totals; a run that has not staged a plan yet has none.
    let summary = plan_summary
        .and_then(|summary| serde_json::from_value::<PlanSummary>(summary.clone()).ok());
    if let Some(summary) = summary {
        any = true;
        report.outside_my_drive = summary.outside_my_drive;
        report.already_imported = summary.already_imported;
    }
    report.losses = DriveLoss::iter()
        .filter_map(|loss| {
            Some(DriveLossCount {
                loss,
                count: *losses.get(&loss)?,
            })
        })
        .collect();
    any.then_some(report)
}
