use chrono::{TimeZone, Utc};
use macro_user_id::cowlike::CowLike;

use super::*;

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn drive(end: Option<DriveEnd>) -> AgentDrive {
    let at = Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).single().unwrap();
    AgentDrive {
        id: Uuid::from_u128(1),
        agent: user("macro|agent@example.com"),
        driver: user("macro|owner@example.com"),
        started_at: at,
        ended_at: end.map(|_| at + chrono::TimeDelta::minutes(5)),
        end,
    }
}

#[test]
fn a_drive_logs_its_take_over_and_how_it_went_back() {
    let team = Uuid::from_u128(7);
    assert_eq!(rows_of(&drive(None), team).len(), 1);
    let rows = rows_of(&drive(Some(DriveEnd::Lapsed)), team);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[1].event,
        WorkLogEvent::HandBack(HandBack {
            driver_user_id: user("macro|owner@example.com"),
            reason: HandBackReason::Lapsed,
        })
    );
    assert!(rows_of(&drive(Some(DriveEnd::Refused)), team).is_empty());
}
