use super::*;
use crate::domain::{AiFeature, CompletionUsage, Usage, UsageAmount, UsageRepo};
use crate::outbound::PgUsageRepo;
use chrono::Utc;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::postgres::PgListener;

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(email).unwrap()
}

fn completion(user: MacroUserIdStr<'static>) -> CompletionUsage {
    CompletionUsage {
        feature: AiFeature::Chat,
        user,
        entity: None,
        agent_api_key_id: None,
        agent_session_id: None,
        agent_user_id: None,
        routine: None,
        cost: Usage {
            amount: UsageAmount::Tokens {
                input: 1_000,
                output: 100,
                cache_read: 0,
                cache_write: 0,
            },
            model: "claude-opus-5-5".to_string(),
            price: None,
            created_at: Utc::now(),
        },
    }
}

#[test]
fn notice_wire_shape() {
    let notice = UsageChangeNotice {
        change: UsageChange::Payer(user("payer@example.com")),
        traceparent: Some("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01".into()),
    };
    let json = serde_json::to_value(&notice).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "scope": "payer",
            "account": "macro|payer@example.com",
            "traceparent": "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
        })
    );
    assert_eq!(
        serde_json::from_value::<UsageChangeNotice>(json).unwrap(),
        notice
    );
    let untraced = UsageChangeNotice {
        change: UsageChange::Seat(user("seat@example.com")),
        traceparent: None,
    };
    assert_eq!(
        serde_json::to_value(&untraced).unwrap(),
        serde_json::json!({ "scope": "seat", "account": "macro|seat@example.com" })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_counted_row_announces_its_user_and_an_uncounted_one_does_not(pool: PgPool) {
    let mut listener = PgListener::connect_with(&pool).await.unwrap();
    listener.listen(USAGE_CHANGED_CHANNEL).await.unwrap();
    let repo = PgUsageRepo::new(pool);

    repo.insert_usage(&completion(user("uncounted@example.com")), false)
        .await
        .unwrap();
    repo.insert_usage(&completion(user("counted@example.com")), true)
        .await
        .unwrap();

    // Notifications arrive in commit order: the first is the counted row's.
    let notification = listener.recv().await.unwrap();
    let notice: UsageChangeNotice = serde_json::from_str(notification.payload()).unwrap();
    assert_eq!(
        notice.change,
        UsageChange::Seat(user("counted@example.com"))
    );
}

#[test]
fn a_burst_of_rows_is_announced_once_now_and_once_after_its_last_row() {
    let start = Instant::now();
    assert_eq!(plan(None, start), Announce::Now);
    let sent = SeatAnnouncement {
        sent: start,
        pending: false,
    };
    // Within the gap: one announcement after it, covering the rest.
    let later = start + Duration::from_millis(300);
    assert_eq!(
        plan(Some(sent), later),
        Announce::After(Duration::from_millis(700))
    );
    let waiting = SeatAnnouncement {
        sent: start + SEAT_ANNOUNCE_GAP,
        pending: true,
    };
    assert_eq!(plan(Some(waiting), later), Announce::Covered);
    // Past the gap: at once again.
    assert_eq!(plan(Some(sent), start + SEAT_ANNOUNCE_GAP), Announce::Now);
}
