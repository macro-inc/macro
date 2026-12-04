use chrono::{DateTime, Duration, TimeZone, Utc};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use super::*;

const TIMMY: &str = "macro|timmy@example.com";
const TESS: &str = "macro|tess@example.com";
const TEAM: Uuid = Uuid::from_u128(0x7e);
const PROBLEM: Uuid = Uuid::from_u128(0xf1);

fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 4, 17, 0, 0).unwrap()
}

fn filed(id: u128, agent: &str, fingerprint: Uuid, at: DateTime<Utc>) -> Filed {
    Filed {
        id: Uuid::from_u128(id),
        fingerprint,
        agent: MacroUserIdStr::parse_from_str(agent).unwrap().into_owned(),
        team_id: TEAM,
        category: IssueCategory::EmptyOrGarbledData,
        at,
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("issue_reports"))
)]
async fn one_problem_shares_a_thread_for_a_day(pool: PgPool) {
    let repo = PgIssueReports::new(pool);

    let first = repo.file(&filed(1, TIMMY, PROBLEM, at())).await.unwrap();
    assert_eq!(
        first,
        Filing::Thread {
            thread: Uuid::from_u128(1),
            reports: 1,
            posted: false,
            replayed: false,
        }
    );
    repo.mark_posted(Uuid::from_u128(1)).await.unwrap();

    let again = repo
        .file(&filed(2, TIMMY, PROBLEM, at() + Duration::hours(23)))
        .await
        .unwrap();
    assert_eq!(
        again,
        Filing::Thread {
            thread: Uuid::from_u128(1),
            reports: 2,
            posted: true,
            replayed: false,
        }
    );

    // A retry of the latest report counts nothing.
    let retried = repo
        .file(&filed(2, TIMMY, PROBLEM, at() + Duration::hours(23)))
        .await
        .unwrap();
    assert_eq!(
        retried,
        Filing::Thread {
            thread: Uuid::from_u128(1),
            reports: 2,
            posted: true,
            replayed: true,
        }
    );

    // A day after the thread opened, the problem opens a new one.
    let next_day = repo
        .file(&filed(3, TIMMY, PROBLEM, at() + Duration::hours(25)))
        .await
        .unwrap();
    assert_eq!(
        next_day,
        Filing::Thread {
            thread: Uuid::from_u128(3),
            reports: 1,
            posted: false,
            replayed: false,
        }
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("issue_reports"))
)]
async fn new_threads_are_rate_limited_per_teammate(pool: PgPool) {
    let repo = PgIssueReports::new(pool);

    for problem in 0..MAX_THREADS_PER_TEAMMATE {
        let fingerprint = Uuid::from_u128(0x100 + u128::from(problem));
        let filing = repo
            .file(&filed(0x10 + u128::from(problem), TIMMY, fingerprint, at()))
            .await
            .unwrap();
        assert!(matches!(filing, Filing::Thread { reports: 1, .. }));
    }

    let over = repo
        .file(&filed(0x20, TIMMY, Uuid::from_u128(0x200), at()))
        .await
        .unwrap();
    assert_eq!(over, Filing::RateLimited);

    // A repeat of an open problem is not a new thread, and another teammate
    // has its own limit.
    let repeat = repo
        .file(&filed(0x21, TIMMY, Uuid::from_u128(0x100), at()))
        .await
        .unwrap();
    assert!(matches!(repeat, Filing::Thread { reports: 2, .. }));
    let tess = repo
        .file(&filed(0x22, TESS, Uuid::from_u128(0x300), at()))
        .await
        .unwrap();
    assert!(matches!(tess, Filing::Thread { reports: 1, .. }));

    // An hour on, Timmy may open threads again.
    let later = repo
        .file(&filed(
            0x23,
            TIMMY,
            Uuid::from_u128(0x200),
            at() + RATE_WINDOW + Duration::seconds(1),
        ))
        .await
        .unwrap();
    assert!(matches!(later, Filing::Thread { reports: 1, .. }));
}
