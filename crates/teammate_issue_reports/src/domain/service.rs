//! The issue report service: file a report, then tell the engineers once per
//! problem, with fewer replies the more often it repeats.

use chrono::{DateTime, Utc};
use tracing::field::Empty;

use super::{
    message::{repeat_message, root_message},
    models::{Filed, Filing, IssueReport, IssueReportError, ReportOutcome},
    ports::{IssueReportRepo, ReportChannel},
};

fn internal<E: std::error::Error + Send + Sync + 'static>(error: E) -> IssueReportError {
    IssueReportError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// Reports over their storage and, where this environment has one, the
/// engineers' channel.
pub struct IssueReports<R, C> {
    repo: R,
    channel: Option<C>,
}

impl<R: IssueReportRepo, C: ReportChannel> IssueReports<R, C> {
    /// Compose the service. With no channel, reports are filed and traced
    /// but posted nowhere.
    pub fn new(repo: R, channel: Option<C>) -> Self {
        Self { repo, channel }
    }

    /// File `report`, received `at`, and post it: a new problem as a thread,
    /// a repeat as a reply when its count reaches a power of two (2, 4, 8,
    /// ...), so a teammate stuck in a loop adds a handful of replies, not
    /// one per try. A retry of the same report posts nothing new.
    #[tracing::instrument(
        name = "teammate.issue_report.file",
        skip_all,
        fields(
            report.id = %report.id,
            report.category = <&'static str>::from(report.category),
            report.fingerprint = Empty,
            report.thread = Empty,
            report.reports = Empty,
            report.deduped = Empty,
            report.replayed = Empty,
            report.posted = Empty,
            outcome = Empty,
        ),
        err(level = tracing::Level::INFO)
    )]
    pub async fn report(
        &self,
        report: IssueReport,
        at: DateTime<Utc>,
    ) -> Result<ReportOutcome, IssueReportError> {
        let span = tracing::Span::current();
        let report = report.validated()?;
        let fingerprint = report.fingerprint();
        span.record("report.fingerprint", tracing::field::display(fingerprint));
        let filing = self
            .repo
            .file(&Filed {
                id: report.id,
                fingerprint,
                agent: report.agent.clone(),
                team_id: report.team_id,
                category: report.category,
                at,
            })
            .await
            .map_err(internal)?;
        let outcome = self.post(&report, filing).await?;
        span.record("outcome", <&'static str>::from(outcome));
        Ok(outcome)
    }

    async fn post(
        &self,
        report: &IssueReport,
        filing: Filing,
    ) -> Result<ReportOutcome, IssueReportError> {
        let span = tracing::Span::current();
        let Filing::Thread {
            thread,
            reports,
            posted,
            replayed,
        } = filing
        else {
            return Ok(ReportOutcome::RateLimited);
        };
        span.record("report.thread", tracing::field::display(thread));
        span.record("report.reports", reports);
        span.record("report.deduped", thread != report.id);
        span.record("report.replayed", replayed);
        let Some(channel) = &self.channel else {
            span.record("report.posted", false);
            return Ok(ReportOutcome::Recorded);
        };

        // A thread whose root never went out (its post failed, or this is
        // its retry) is posted now, from whichever report got here; the
        // root's id is the thread's, so posting it twice posts it once.
        if !posted {
            channel
                .post(thread, None, root_message(report))
                .await
                .map_err(IssueReportError::Internal)?;
            self.repo.mark_posted(thread).await.map_err(internal)?;
            span.record("report.posted", true);
            return Ok(ReportOutcome::Posted);
        }
        if thread == report.id {
            span.record("report.posted", false);
            return Ok(ReportOutcome::Posted);
        }
        let reply = reports.is_power_of_two();
        if reply {
            channel
                .post(report.id, Some(thread), repeat_message(report, reports))
                .await
                .map_err(IssueReportError::Internal)?;
        }
        span.record("report.posted", reply);
        Ok(ReportOutcome::Repeated { reports })
    }
}

impl From<ReportOutcome> for &'static str {
    fn from(outcome: ReportOutcome) -> Self {
        match outcome {
            ReportOutcome::Posted => "posted",
            ReportOutcome::Repeated { .. } => "repeated",
            ReportOutcome::Recorded => "recorded",
            ReportOutcome::RateLimited => "rate_limited",
        }
    }
}
