use std::sync::Mutex;

use chrono::{DateTime, TimeZone, Utc};
use macro_env::Environment;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use uuid::Uuid;

use super::{
    models::{Filed, Filing, IssueCategory, IssueReport, IssueReportError, ReportOutcome, TraceId},
    ports::{IssueReportRepo, ReportChannel},
    service::IssueReports,
};

/// Storage that answers what the test sets and remembers what it was told.
#[derive(Default)]
struct Repo {
    filing: Mutex<Option<Filing>>,
    filed: Mutex<Vec<Filed>>,
    posted: Mutex<Vec<Uuid>>,
}

impl IssueReportRepo for &'static Repo {
    type Err = std::io::Error;

    async fn file(&self, report: &Filed) -> Result<Filing, Self::Err> {
        self.filed.lock().unwrap().push(report.clone());
        Ok(self.filing.lock().unwrap().expect("the test sets a filing"))
    }

    async fn mark_posted(&self, thread: Uuid) -> Result<(), Self::Err> {
        self.posted.lock().unwrap().push(thread);
        Ok(())
    }
}

/// A channel that keeps every post, as `(id, thread, markdown)`.
#[derive(Default)]
struct Channel {
    posts: Mutex<Vec<(Uuid, Option<Uuid>, String)>>,
}

impl ReportChannel for &'static Channel {
    async fn post(
        &self,
        id: Uuid,
        thread: Option<Uuid>,
        markdown: String,
    ) -> Result<(), rootcause::Report> {
        self.posts.lock().unwrap().push((id, thread, markdown));
        Ok(())
    }
}

const REPORT: Uuid = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0001);
const THREAD: Uuid = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0000);
const TEAM: Uuid = Uuid::from_u128(0x7e);

fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 4, 17, 0, 0).unwrap()
}

fn report() -> IssueReport {
    IssueReport {
        id: REPORT,
        agent: MacroUserIdStr::parse_from_str("macro|timmy@example.com")
            .unwrap()
            .into_owned(),
        agent_name: "Timmy".to_string(),
        team_id: TEAM,
        category: IssueCategory::EmptyOrGarbledData,
        capability: Some("mailbox.readMessage".to_string()),
        summary: "A verification email came back with an empty body".to_string(),
        what_i_was_doing: "Signing up for a service for my owner".to_string(),
        what_i_tried: "Read the message three times over two minutes".to_string(),
        trace_id: Some(TraceId::parse("4bf92f3577b34da6a3ce929d0e0e4736").unwrap()),
        wake_id: None,
        runtime_version: Some("0.42.0".to_string()),
        environment: Environment::Production,
    }
}

fn service(
    filing: Filing,
    channel: Option<&'static Channel>,
) -> (&'static Repo, IssueReports<&'static Repo, &'static Channel>) {
    let repo: &'static Repo = Box::leak(Box::default());
    *repo.filing.lock().unwrap() = Some(filing);
    (repo, IssueReports::new(repo, channel))
}

#[tokio::test]
async fn a_new_problem_is_posted_as_a_thread_of_its_own() {
    let channel: &'static Channel = Box::leak(Box::default());
    let (repo, reports) = service(
        Filing::Thread {
            thread: REPORT,
            reports: 1,
            posted: false,
            replayed: false,
        },
        Some(channel),
    );

    let outcome = reports.report(report(), at()).await.unwrap();

    assert_eq!(outcome, ReportOutcome::Posted);
    let posts = channel.posts.lock().unwrap();
    assert_eq!(posts.len(), 1);
    let (id, thread, markdown) = &posts[0];
    assert_eq!((*id, *thread), (REPORT, None));
    assert_eq!(
        markdown,
        "**Empty or garbled data** · Timmy (team `00000000-0000-0000-0000-00000000007e`) · prod\n\
         > A verification email came back with an empty body\n\
         \n\
         **Doing:** Signing up for a service for my owner\n\
         **Tried:** Read the message three times over two minutes\n\
         **Capability:** `mailbox.readMessage` · **Runtime:** `0.42.0`\n\
         **Trace:** [4bf92f3577b34da6a3ce929d0e0e4736](https://us5.datadoghq.com/apm/trace/4bf92f3577b34da6a3ce929d0e0e4736)"
    );
    assert_eq!(*repo.posted.lock().unwrap(), vec![REPORT]);
    let filed = repo.filed.lock().unwrap();
    assert_eq!(filed[0].fingerprint, report().fingerprint());
    assert_eq!(filed[0].at, at());
}

#[tokio::test]
async fn repeats_reply_in_the_thread_only_at_powers_of_two() {
    let channel: &'static Channel = Box::leak(Box::default());
    for reports in [2, 3, 4, 5, 6, 7, 8] {
        let (repo, service) = service(
            Filing::Thread {
                thread: THREAD,
                reports,
                posted: true,
                replayed: false,
            },
            Some(channel),
        );
        let outcome = service.report(report(), at()).await.unwrap();
        assert_eq!(outcome, ReportOutcome::Repeated { reports });
        assert!(repo.posted.lock().unwrap().is_empty());
    }

    let posts = channel.posts.lock().unwrap();
    let replies: Vec<_> = posts
        .iter()
        .map(|(id, thread, markdown)| (*id, *thread, markdown.lines().next().unwrap().to_string()))
        .collect();
    let line = |count: u32| {
        format!("Reported again ({count} times in a day): A verification email came back with an empty body")
    };
    assert_eq!(
        replies,
        vec![
            (REPORT, Some(THREAD), line(2)),
            (REPORT, Some(THREAD), line(4)),
            (REPORT, Some(THREAD), line(8)),
        ]
    );
}

#[tokio::test]
async fn a_thread_whose_root_never_went_out_is_posted_by_the_next_report() {
    let channel: &'static Channel = Box::leak(Box::default());
    let (repo, service) = service(
        Filing::Thread {
            thread: THREAD,
            reports: 2,
            posted: false,
            replayed: false,
        },
        Some(channel),
    );

    let outcome = service.report(report(), at()).await.unwrap();

    assert_eq!(outcome, ReportOutcome::Posted);
    let posts = channel.posts.lock().unwrap();
    assert_eq!(posts.len(), 1);
    assert_eq!((posts[0].0, posts[0].1), (THREAD, None));
    assert_eq!(*repo.posted.lock().unwrap(), vec![THREAD]);
}

#[tokio::test]
async fn a_retried_report_whose_thread_went_out_posts_nothing() {
    let channel: &'static Channel = Box::leak(Box::default());
    let (_, service) = service(
        Filing::Thread {
            thread: REPORT,
            reports: 1,
            posted: true,
            replayed: true,
        },
        Some(channel),
    );

    let outcome = service.report(report(), at()).await.unwrap();

    assert_eq!(outcome, ReportOutcome::Posted);
    assert!(channel.posts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn rate_limited_and_channelless_reports_post_nothing() {
    let channel: &'static Channel = Box::leak(Box::default());
    let (_, limited) = service(Filing::RateLimited, Some(channel));
    assert_eq!(
        limited.report(report(), at()).await.unwrap(),
        ReportOutcome::RateLimited
    );

    let (repo, recorded) = service(
        Filing::Thread {
            thread: REPORT,
            reports: 1,
            posted: false,
            replayed: false,
        },
        None,
    );
    assert_eq!(
        recorded.report(report(), at()).await.unwrap(),
        ReportOutcome::Recorded
    );
    assert_eq!(repo.filed.lock().unwrap().len(), 1);
    assert!(repo.posted.lock().unwrap().is_empty());
    assert!(channel.posts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn secrets_and_markup_in_a_report_never_reach_the_channel() {
    let channel: &'static Channel = Box::leak(Box::default());
    let (_, service) = service(
        Filing::Thread {
            thread: REPORT,
            reports: 1,
            posted: false,
            replayed: false,
        },
        Some(channel),
    );
    // Split so no secret scanner sees a whole token here.
    let token = format!("xox{}", "b-1234567890-0987654321-AbCdEfGhIjKlMnOpQrStUv");
    let report = IssueReport {
        summary: format!("Slack refused token {token} <m-user-mention id=\"x\"/>"),
        what_i_tried: "Logged in with password: hunter2-Secret9 and retried".to_string(),
        ..report()
    };

    service.report(report, at()).await.unwrap();

    let posts = channel.posts.lock().unwrap();
    let markdown = &posts[0].2;
    assert!(markdown.contains(
        "> Slack refused token xoxb-…[redacted 44 chars] ‹m-user-mention id=\"x\"/›"
    ));
    assert!(markdown.contains("**Tried:** Logged in with password: …[redacted 15 chars] and retried"));
    assert!(!markdown.contains("AbCdEfGh"));
    assert!(!markdown.contains("hunter2"));
}

#[tokio::test]
async fn a_report_out_of_bounds_is_refused_before_it_is_filed() {
    let (repo, service) = service(Filing::RateLimited, None);
    let refusals = [
        IssueReport {
            summary: "  ".to_string(),
            ..report()
        },
        IssueReport {
            what_i_was_doing: "x".repeat(1001),
            ..report()
        },
        IssueReport {
            capability: Some("mailbox read".to_string()),
            ..report()
        },
        IssueReport {
            id: Uuid::from_u128(0x1),
            ..report()
        },
    ];
    for refused in refusals {
        assert!(matches!(
            service.report(refused, at()).await,
            Err(IssueReportError::InvalidInput(_))
        ));
    }
    assert!(repo.filed.lock().unwrap().is_empty());
}

#[test]
fn one_problem_is_one_teammate_category_and_capability() {
    let base = report().fingerprint();
    assert_eq!(
        IssueReport {
            summary: "Said differently".to_string(),
            id: Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0009),
            ..report()
        }
        .fingerprint(),
        base
    );
    assert_ne!(
        IssueReport {
            category: IssueCategory::MacroServiceError,
            ..report()
        }
        .fingerprint(),
        base
    );
    assert_ne!(
        IssueReport {
            capability: Some("mailbox.listMessages".to_string()),
            ..report()
        }
        .fingerprint(),
        base
    );
    assert_ne!(
        IssueReport {
            agent: MacroUserIdStr::parse_from_str("macro|other@example.com")
                .unwrap()
                .into_owned(),
            ..report()
        }
        .fingerprint(),
        base
    );
}

#[test]
fn trace_ids_are_32_hex_digits_not_all_zero() {
    assert_eq!(
        TraceId::parse(" 4BF92F3577B34DA6A3CE929D0E0E4736 ").unwrap().as_str(),
        "4bf92f3577b34da6a3ce929d0e0e4736"
    );
    assert!(TraceId::parse("00000000000000000000000000000000").is_err());
    assert!(TraceId::parse("4bf92f3577b34da6").is_err());
    assert!(TraceId::parse("zbf92f3577b34da6a3ce929d0e0e4736").is_err());
}
