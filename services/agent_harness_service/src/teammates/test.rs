use axum::http::HeaderValue;
use chrono::TimeZone;
use macro_user_id::cowlike::CowLike;

use super::*;

fn brain() -> BrainCaller {
    BrainCaller {
        user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com")
            .unwrap()
            .into_owned(),
        team_id: Uuid::from_u128(7),
    }
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, 12, 0, 0)
        .single()
        .unwrap()
}

fn v7(at: DateTime<Utc>) -> Uuid {
    let ms = u64::try_from(at.timestamp_millis()).unwrap();
    Uuid::new_v7(uuid::Timestamp::from_unix_time(ms / 1000, 0, 0, 0))
}

#[test]
fn a_brain_call_names_its_wake() {
    let wake = v7(now());
    let mut headers = HeaderMap::new();
    headers.insert(
        WAKE_HEADER,
        HeaderValue::from_str(&wake.to_string()).unwrap(),
    );
    let stamp = stamp_of(&headers, &brain(), now());
    assert_eq!(stamp.wake, WakeId(wake));
    assert_eq!(stamp.team_id, Uuid::from_u128(7));
}

#[test]
fn a_call_naming_no_wake_goes_on_the_hours_wake() {
    let mut headers = HeaderMap::new();
    headers.insert(WAKE_HEADER, HeaderValue::from_static("not-a-uuid"));
    let stamp = stamp_of(&headers, &brain(), now());
    assert_eq!(stamp.wake, WakeId::unattributed(&brain().user_id, now()));
}

/// A cap that answers `answer` and keeps the wakes it was asked about.
struct FixedCap {
    answer: fn() -> Budgeted,
    asked: std::sync::Mutex<Vec<Option<WakeId>>>,
}

impl BudgetCheck for FixedCap {
    fn check<'a>(
        &'a self,
        _agent: &'a MacroUserIdStr<'static>,
        wake: Option<WakeId>,
    ) -> Pin<Box<dyn Future<Output = Budgeted> + Send + 'a>> {
        self.asked.lock().unwrap().push(wake);
        let answer = (self.answer)();
        Box::pin(async move { answer })
    }
}

/// Keeps every stamp.
#[derive(Default)]
struct Stamps(std::sync::Mutex<Vec<WakeStamp>>);

impl WakeStamper for Stamps {
    fn stamp(&self, stamp: WakeStamp) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        self.0.lock().unwrap().push(stamp);
        Box::pin(async {})
    }
}

fn pi_caller() -> brain_gateway::domain::models::BrainCaller {
    brain_gateway::domain::models::BrainCaller {
        agent: brain().user_id,
        team_id: brain().team_id,
        telemetry_id: "agent".to_owned(),
    }
}

#[tokio::test]
async fn the_openai_and_gemini_cap_is_the_same_check_and_stamps_the_wake_first() {
    use brain_gateway::domain::ports::{CapRefusal, SpendingCap};
    let stamps = Arc::new(Stamps::default());
    for (answer, expected) in [
        ((|| Budgeted::Open) as fn() -> Budgeted, Ok(())),
        (|| Budgeted::Reached, Err(CapRefusal::Reached)),
        (|| Budgeted::Unknown, Err(CapRefusal::Unavailable)),
    ] {
        let cap = Arc::new(FixedCap {
            answer,
            asked: std::sync::Mutex::default(),
        });
        let brain_cap = BrainCap {
            budgets: cap.clone(),
            wakes: stamps.clone(),
        };
        let wake = Uuid::now_v7();
        assert_eq!(brain_cap.check(&pi_caller(), Some(wake)).await, expected);
        assert_eq!(*cap.asked.lock().unwrap(), vec![Some(WakeId(wake))]);
        // An id that names no wake (not a recent UUIDv7) is no wake.
        assert_eq!(
            brain_cap.check(&pi_caller(), Some(Uuid::nil())).await,
            expected
        );
        assert_eq!(cap.asked.lock().unwrap()[1], None);
    }
    let stamped = stamps.0.lock().unwrap();
    assert_eq!(stamped.len(), 3);
    assert!(
        stamped
            .iter()
            .all(|stamp| stamp.agent == brain().user_id && stamp.team_id == brain().team_id)
    );
}
