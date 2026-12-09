use std::{
    convert::Infallible,
    sync::{Arc, Mutex},
};

use chrono::NaiveDate;
use entity_access_core::models::{AccessLevel, Entity, EntityAccessReceipt, EntityPermission};

use super::*;
use crate::test_support::{FakeAccess, user};
use crate::{
    ports::ReportFilter,
    report::{ExportEntry, ReportTask, SummarySum, TimeGrouping},
};

const VIEWER: &str = "macro|viewer@example.com";
const BRIEF: &str = "00000000-0000-0000-0000-0000000000a1";
const PROJECT: &str = "01a1fa5b-0000-7000-8000-000000000001";

/// A project's tasks as a fixed list.
#[derive(Clone, Default)]
struct FakeProjects(Vec<String>);

impl ProjectTasks for FakeProjects {
    type Err = Infallible;

    async fn project_task_ids(
        &self,
        _project_id: Uuid,
        limit: u16,
    ) -> Result<Vec<String>, Self::Err> {
        Ok(self.0.iter().take(usize::from(limit)).cloned().collect())
    }
}

fn day(date: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, date).unwrap()
}

fn november() -> TimePeriod {
    TimePeriod::new(day(1), day(30)).unwrap()
}

fn by_person() -> TimeBreakdown {
    TimeBreakdown::new(TimeGrouping::Person, Some(TimeGrouping::Task)).unwrap()
}

fn project_receipt(viewer: &str, entity_type: EntityType) -> TimeScope {
    TimeScope::Project(
        EntityAccessReceipt::try_new_authenticated_user(
            user(viewer),
            Entity {
                entity_id: PROJECT.to_string(),
                entity_type,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        )
        .unwrap(),
    )
}

/// Records which copy each read asked for; holds no time.
#[derive(Clone, Default)]
struct RecordingReports(Arc<Mutex<Vec<ReportRead>>>);

impl RecordingReports {
    fn reads(&self) -> Vec<ReportRead> {
        self.0.lock().unwrap().clone()
    }

    fn record(&self, read: ReportRead) {
        self.0.lock().unwrap().push(read);
    }
}

impl TimeReportRepository for RecordingReports {
    type Err = Infallible;

    async fn team_members(
        &self,
        user_id: &MacroUserIdStr<'static>,
        read: ReportRead,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        self.record(read);
        Ok(vec![user_id.clone()])
    }

    async fn people_task_ids(
        &self,
        _people: &[MacroUserIdStr<'static>],
        _period: TimePeriod,
        _limit: u16,
        read: ReportRead,
    ) -> Result<Vec<String>, Self::Err> {
        self.record(read);
        Ok(vec![BRIEF.to_string()])
    }

    async fn live_tasks(
        &self,
        task_ids: &[String],
        read: ReportRead,
    ) -> Result<Vec<ReportTask>, Self::Err> {
        self.record(read);
        Ok(task_ids
            .iter()
            .map(|id| ReportTask {
                id: id.clone(),
                name: "Task".to_string(),
            })
            .collect())
    }

    async fn summary_sums(
        &self,
        _filter: ReportFilter<'_>,
        _breakdown: TimeBreakdown,
        read: ReportRead,
    ) -> Result<Vec<SummarySum>, Self::Err> {
        self.record(read);
        Ok(Vec::new())
    }

    async fn export_entries(
        &self,
        _filter: ReportFilter<'_>,
        _limit: u16,
        read: ReportRead,
    ) -> Result<Vec<ExportEntry>, Self::Err> {
        self.record(read);
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn summaries_read_the_latest_writes_and_exports_may_lag() {
    let repo = RecordingReports::default();
    let reports = TimeReportServiceImpl::new(
        repo.clone(),
        Arc::new(FakeAccess::default().grant(VIEWER, BRIEF, AccessLevel::View)),
        FakeProjects(vec![BRIEF.to_string()]),
    );

    reports
        .summary(&user(VIEWER), TimeScope::Team, november(), by_person())
        .await
        .unwrap();
    reports
        .summary(
            &user(VIEWER),
            project_receipt(VIEWER, EntityType::Initiative),
            november(),
            by_person(),
        )
        .await
        .unwrap();
    assert!(repo.reads().iter().all(|read| *read == ReportRead::Latest));

    let before = repo.reads().len();
    reports
        .export(&user(VIEWER), TimeScope::Team, november())
        .await
        .unwrap();
    assert!(
        repo.reads()[before..]
            .iter()
            .all(|read| *read == ReportRead::MayLag)
    );
}
